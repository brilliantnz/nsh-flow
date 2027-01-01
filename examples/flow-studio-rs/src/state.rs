//! The studio's store: one `Controller` owns the graph, signals mirror it
//! for the UI, and every mutation goes through a method here.
//!
//! Subscription, adapted (see `PARITY.md`): the TSX studio mirrors through
//! `flow.onNodesChange` and friends. A Rust host cannot make the
//! `Callback` those class listeners take (its constructor is private to
//! `nsh-core`, and the native Rust listeners are `pub(crate)` in
//! `nsh-flow`), and widening the library is not this example's call. So
//! the store refreshes its mirrors from the controller after every write
//! it makes itself, and the canvas's `on_nodes_change` /
//! `on_edges_change` / `on_viewport_change` view events refresh them after
//! gesture commits the view writes. App-driven writes never wait for the
//! view to echo them.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use nsh_core::JsonValue;
use nsh_core::element::Instance;
use nsh_core::prelude::*;
use nsh_flow::bridge::{ControllerEdgeUpdate, ControllerNodeUpdate};
use nsh_flow::{
    BackgroundVariant, ConnectEndEvent, ConnectStartEvent, Connection, ConnectionMode, Controller,
    ControllerConfig, ControllerEdge, ControllerEdgePatch, ControllerNode, ControllerNodePatch,
    DefaultEdgeOptions, DeleteSet, EdgeIdFormat, EdgeKind, EdgeMarker, EdgeRender, FitViewOptions,
    Geometry, HandleSide, LabelCollision, MarkerType, NodeExtent, NodeRender, PanOnScrollMode,
    PanelPosition, PatchField, Point, ReconnectEvent, ReconnectOptions, Rect, ResizeControlVariant,
    ResizeDirection, ResizePosition, SelectionMode, Snapshot, ToolbarAlign, Viewport, ZIndexMode,
};

use crate::catalog::{NodeKind, StudioNodeData, controller_node, kind_spec, node_kind};
use crate::events::{EventCategory, WireEvent, WireFilter, record_event};
use crate::run::{RunGraph, RunMode, RunStatus};
use crate::seed::{seed_edges, seed_nodes};
use crate::theme::{ThemeName, ThemeTuning, apply_theme};

/// The store: one signal per piece of studio state, private behind the
/// mutation methods below. It is a `global` (one per surface, so each
/// headless test gets its own) — the Rust form of the TSX module-level
/// signals.
#[derive(Clone)]
pub(crate) struct Store {
    /// The one controller instance: every graph write goes through it.
    pub(crate) controller: Instance<Controller>,

    /// Mirror of the controller's nodes, for bindings.
    pub(crate) nodes: Signal<Vec<ControllerNode>>,
    /// Mirror of the controller's edges, for bindings.
    pub(crate) edges: Signal<Vec<ControllerEdge>>,
    /// Mirror of the controller's viewport, for bindings.
    pub(crate) viewport: Signal<Viewport>,
    /// The canvas wrapper's laid-out size, from `onLayout`.
    pub(crate) canvas_size: Signal<CanvasSize>,
    /// The node a running drag last reported.
    pub(crate) live_drag: Signal<Option<LiveDrag>>,
    /// The palette item being dragged onto the canvas, if any.
    pub(crate) palette_drag: Signal<Option<PaletteDrag>>,
    /// Set for 300 ms after a palette drop, so the row's own trailing
    /// press does not place a second node.
    suppress_palette_press: Stored<bool>,
    /// Whether the seed document has loaded (the canvas init loads it once).
    seed_loaded: Stored<bool>,

    /// Every recorded wiretap event, newest first.
    pub(crate) wire_entries: Signal<Vec<WireEvent>>,
    /// Whether recording is paused.
    pub(crate) wire_paused: Signal<bool>,
    /// The wiretap's category filter.
    pub(crate) wire_filter: Signal<WireFilter>,
    /// Whether the wiretap strip is folded.
    pub(crate) wire_collapsed: Signal<bool>,
    /// The next wiretap sequence number (keeps counting across clears).
    next_wire_seq: Stored<u64>,

    /// The run simulator's status.
    pub(crate) run_status: Signal<RunStatus>,
    /// Whether the run advances on the timer or by hand.
    pub(crate) run_mode: Signal<RunMode>,
    /// The current run's node order.
    pub(crate) run_order: Signal<Vec<String>>,
    /// How many steps the current run has taken.
    pub(crate) run_step: Signal<u32>,
    /// The node the run is marking right now.
    pub(crate) run_current: Signal<Option<String>>,
    /// Milliseconds between automatic steps.
    pub(crate) run_speed: Signal<u64>,
    /// The scheduled next step's task handle.
    pub(crate) run_task: Stored<Option<Spawned<()>>>,
    /// The current run's adjacency plan (plain state, no binding reads it).
    pub(crate) run_graph: Stored<RunGraph>,
    /// Each edge's `animated` flag before the run touched it.
    pub(crate) run_original_animated: Stored<HashMap<String, bool>>,
    /// The run generation: bumped whenever a run begins or stops, so a
    /// timer task scheduled by an older run can tell it is stale and
    /// stand down instead of advancing the new run.
    pub(crate) run_generation: Stored<u64>,

    /// Whether the canvas accepts input.
    pub(crate) interactive: Signal<bool>,
    /// Whether nodes may drag.
    pub(crate) nodes_draggable: Signal<bool>,
    /// Whether handles may start connections.
    pub(crate) nodes_connectable: Signal<bool>,
    /// Whether presses may select.
    pub(crate) elements_selectable: Signal<bool>,
    /// Whether_committed drags snap to the grid.
    pub(crate) snap_enabled: Signal<bool>,
    /// Whether dragged nodes stay inside the node extent.
    pub(crate) extent_enabled: Signal<bool>,
    /// Whether only visible elements render.
    pub(crate) culling: Signal<bool>,
    /// Whether a background drag pans.
    pub(crate) pan_on_drag: Signal<bool>,
    /// Whether the wheel pans.
    pub(crate) pan_on_scroll: Signal<bool>,
    /// The animated-dash replay cap in frames per second (0: uncapped).
    pub(crate) dash_frame_rate: Signal<f64>,
    /// Whether built-in edge labels avoid overlaps: `None` keeps the midpoint
    /// look, `Hide` moves or drops colliding labels along the route, `Dodge`
    /// also offsets them beside it. Off by default so the common canvas pays
    /// no collision pass cost.
    pub(crate) label_collision: Signal<Option<LabelCollision>>,
    /// Whether the wheel zooms.
    pub(crate) zoom_on_scroll: Signal<bool>,
    /// Whether a double press zooms.
    pub(crate) zoom_on_double_click: Signal<bool>,
    /// Whether a background drag selects a box instead of panning.
    pub(crate) selection_on_drag: Signal<bool>,
    /// How a box selection counts a node.
    pub(crate) selection_mode: Signal<SelectionMode>,
    /// How paint order is computed.
    pub(crate) z_index_mode: Signal<ZIndexMode>,
    /// How handles may pair.
    pub(crate) connection_mode: Signal<ConnectionMode>,
    /// Whether pressing two handles connects without a drag.
    pub(crate) connect_on_click: Signal<bool>,
    /// Whether edge endpoints may be dragged to another handle.
    pub(crate) edges_reconnectable: Signal<bool>,
    /// Whether gestures track the pointer live.
    pub(crate) live_tracking: Signal<bool>,
    /// Whether a node drag near the edge pans the view.
    pub(crate) auto_pan_on_node_drag: Signal<bool>,
    /// Whether a connection gesture near the edge pans the view.
    pub(crate) auto_pan_on_connect: Signal<bool>,
    /// Whether a selection drag near the edge pans the view.
    pub(crate) auto_pan_on_selection: Signal<bool>,
    /// Whether selected nodes paint above the others.
    pub(crate) elevate_nodes: Signal<bool>,
    /// Whether selected edges paint above the others.
    pub(crate) elevate_edges: Signal<bool>,
    /// The background pattern variant.
    pub(crate) grid_variant: Signal<BackgroundVariant>,
    /// How the in-progress connection line is drawn.
    pub(crate) connection_line_kind: Signal<EdgeKind>,
    /// Whether the minimap draws edges.
    pub(crate) show_minimap_edges: Signal<bool>,
    /// Whether the start node is protected from delete.
    pub(crate) protect_start: Signal<bool>,
    /// Whether high-frequency pointer events reach the wiretap.
    pub(crate) verbose_events: Signal<bool>,
    /// Whether the controls' zoom buttons show.
    pub(crate) show_zoom_buttons: Signal<bool>,
    /// Whether the controls' fit button shows.
    pub(crate) show_fit_button: Signal<bool>,
    /// Whether the controls' lock button shows.
    pub(crate) show_interactive_button: Signal<bool>,
    /// The hit radius around a target handle.
    pub(crate) connection_radius: Signal<f64>,
    /// The hit radius around a reconnect endpoint.
    pub(crate) reconnect_radius: Signal<f64>,
    /// Whether a connection may close a cycle.
    pub(crate) allow_cycles: Signal<bool>,
    /// The most connections one handle may have.
    pub(crate) max_connections: Signal<f64>,
    /// Whether the custom dotted preview line replaces the built-in one.
    pub(crate) custom_connection_line: Signal<bool>,
    /// Whether a resize control follows the selected node.
    pub(crate) show_resize_controls: Signal<bool>,
    /// Whether a minimap drag pans the opposite way.
    pub(crate) minimap_inverse_pan: Signal<bool>,
    /// The minimap wheel's zoom step scale.
    pub(crate) minimap_zoom_step: Signal<f64>,
    /// Where the canvas status panel sits.
    pub(crate) status_panel_position: Signal<PanelPosition>,
    /// Whether panning is limited to the node extent.
    pub(crate) translate_extent_on: Signal<bool>,
    /// Which axes the wheel pans on.
    pub(crate) pan_on_scroll_mode: Signal<PanOnScrollMode>,
    /// The delete key's code; empty is the library default.
    pub(crate) delete_key_code: Signal<String>,
    /// The box-selection key's code; empty is the library default.
    pub(crate) selection_key_code: Signal<String>,
    /// The multi-select key's code; empty is the library default.
    pub(crate) multi_selection_key_code: Signal<String>,
    /// The uncontrolled demos canvas's viewport.
    pub(crate) demo_viewport: Signal<Viewport>,
    /// How fast the wheel pans (`panOnScrollSpeed`; default 1).
    pub(crate) pan_on_scroll_speed: Signal<f64>,
    /// Whether pinch gestures zoom.
    pub(crate) zoom_on_pinch: Signal<bool>,
    /// Whether programmatic viewport changes animate.
    pub(crate) animate_viewport: Signal<bool>,
    /// Whether a node drag also selects the dragged node.
    pub(crate) select_nodes_on_drag: Signal<bool>,
    /// How fast the view auto-pans near an edge (default 15).
    pub(crate) auto_pan_speed: Signal<f64>,
    /// The edge hit width in flow points (default 10).
    pub(crate) edge_interaction_width: Signal<f64>,
    /// Whether nodes are keyboard focus stops.
    pub(crate) nodes_focusable: Signal<bool>,
    /// Whether edges are keyboard focus stops.
    pub(crate) edges_focusable: Signal<bool>,
    /// Whether keyboard accessibility is turned off entirely.
    pub(crate) disable_keyboard_a11y: Signal<bool>,
    /// Whether focusing a node auto-pans it into view.
    pub(crate) auto_pan_on_node_focus: Signal<bool>,
    /// The zoom activation key's code; empty is the library default.
    pub(crate) zoom_activation_key_code: Signal<String>,
    /// The pan activation key's code; empty is the library default.
    pub(crate) pan_activation_key_code: Signal<String>,
    /// The default marker color; empty falls back to the token ink.
    pub(crate) default_marker_color: Signal<String>,
    /// Extra class for the connection-line container; empty is unset.
    pub(crate) connection_line_container_class: Signal<String>,
    /// Where the built-in attribution sits.
    pub(crate) attribution_position: Signal<PanelPosition>,
    /// Whether the built-in attribution shows instead of the custom one.
    pub(crate) built_in_attribution: Signal<bool>,
    /// The background pattern gap; `None` falls back to the grid token.
    pub(crate) background_gap: Signal<Option<f64>>,
    /// The background pattern size; `None` falls back to the grid token.
    pub(crate) background_size: Signal<Option<f64>>,
    /// The background pattern's offset x.
    pub(crate) background_offset_x: Signal<f64>,
    /// The background pattern's offset y.
    pub(crate) background_offset_y: Signal<f64>,
    /// The background pattern color; empty falls back to the token ink.
    pub(crate) background_color: Signal<String>,
    /// The background canvas color; empty falls back to the token.
    pub(crate) background_bg_color: Signal<String>,
    /// The minimap node fill; empty falls back to the minimap token.
    pub(crate) minimap_node_color: Signal<String>,
    /// The minimap node stroke color; empty falls back to the token.
    pub(crate) minimap_node_stroke_color: Signal<String>,
    /// The minimap node stroke width; `None` falls back to the default.
    pub(crate) minimap_node_stroke_width: Signal<Option<f64>>,
    /// The minimap background color; empty falls back to the token.
    pub(crate) minimap_bg_color: Signal<String>,
    /// The minimap mask color; empty falls back to the token.
    pub(crate) minimap_mask_color: Signal<String>,
    /// The minimap mask stroke color; empty falls back to the token.
    pub(crate) minimap_mask_stroke_color: Signal<String>,
    /// The minimap mask stroke width; `None` falls back to the default.
    pub(crate) minimap_mask_stroke_width: Signal<Option<f64>>,
    /// Whether the controls' custom button is disabled.
    pub(crate) custom_button_disabled: Signal<bool>,
    /// Whether the controls' custom button is selected.
    pub(crate) custom_button_selected: Signal<bool>,
    /// Whether every handle in the node views participates in connections.
    pub(crate) handle_connectable: Signal<bool>,
    /// Whether connections may start at those handles.
    pub(crate) handle_connectable_start: Signal<bool>,
    /// Whether connections may drop at those handles.
    pub(crate) handle_connectable_end: Signal<bool>,
    /// Where the node toolbar slides along its side.
    pub(crate) node_toolbar_align: Signal<ToolbarAlign>,
    /// Whether the node toolbar shows.
    pub(crate) node_toolbar_visible: Signal<bool>,
    /// Which selection the node toolbar anchors to.
    pub(crate) node_toolbar_anchor: Signal<NodeToolbarAnchor>,
    /// Where the edge toolbar slides along its side.
    pub(crate) edge_toolbar_align: Signal<ToolbarAlign>,
    /// Whether the edge toolbar shows.
    pub(crate) edge_toolbar_visible: Signal<bool>,
    /// Which selection the edge toolbar anchors to.
    pub(crate) edge_toolbar_anchor: Signal<EdgeToolbarAnchor>,
    /// The resizer control color; empty falls back to the resizer token.
    pub(crate) resize_color: Signal<String>,
    /// Whether the node resizer shows.
    pub(crate) resizer_visible: Signal<bool>,
    /// Whether the node resize control shows.
    pub(crate) resize_control_visible: Signal<bool>,
    /// The most width a resize may produce; `None` is unbounded.
    pub(crate) resize_max_width: Signal<Option<f64>>,
    /// The most height a resize may produce; `None` is unbounded.
    pub(crate) resize_max_height: Signal<Option<f64>>,
    /// Whether a resize keeps the node's aspect ratio.
    pub(crate) resize_keep_aspect: Signal<bool>,
    /// Whether a resize control scales with the viewport zoom.
    pub(crate) resize_auto_scale: Signal<bool>,
    /// Whether resizing is allowed at all.
    pub(crate) resize_allowed: Signal<bool>,
    /// Where the resize control sits on the node box.
    pub(crate) resize_control_position: Signal<ResizePosition>,
    /// How the resize control is drawn.
    pub(crate) resize_control_variant: Signal<ResizeControlVariant>,
    /// The axis the resize control may move; `None` allows both.
    pub(crate) resize_control_direction: Signal<Option<ResizeDirection>>,
    /// The demo edge-text label's flow x.
    pub(crate) edge_text_x: Signal<f64>,
    /// The demo edge-text label's flow y.
    pub(crate) edge_text_y: Signal<f64>,
    /// The demo edge-text label's text.
    pub(crate) edge_text_label: Signal<String>,
    /// Whether the demo edge-text label paints its background.
    pub(crate) edge_text_show_bg: Signal<bool>,
    /// The demo edge-text background padding.
    pub(crate) edge_text_bg_padding: Signal<f64>,
    /// The demo edge-text background corner radius.
    pub(crate) edge_text_bg_radius: Signal<f64>,
    /// The demo edge-text color; empty falls back to the token ink.
    pub(crate) edge_text_color: Signal<String>,
    /// The viewport portal demo's accessible label.
    pub(crate) portal_label: Signal<String>,
    /// The props-only demo canvas's controlled nodes.
    pub(crate) prop_nodes: Signal<Vec<NodeRender>>,
    /// The props-only demo canvas's controlled edges.
    pub(crate) prop_edges: Signal<Vec<EdgeRender>>,
    /// The props-only demo canvas's default viewport.
    pub(crate) prop_viewport: Signal<Viewport>,

    /// The selected theme preset.
    pub(crate) theme_name: Signal<ThemeName>,
    /// The compact corner radius length.
    pub(crate) theme_radius: Signal<SharedString>,
    /// The compact edge width length.
    pub(crate) theme_edge_width: Signal<SharedString>,
    /// The compact grid gap length.
    pub(crate) theme_grid_gap: Signal<SharedString>,

    /// The inspector's open tab.
    pub(crate) inspector_tab: Signal<InspectorTab>,
    /// The saved snapshot's summary line.
    pub(crate) snapshot_text: Signal<String>,
    /// The last captured snapshot, kept in memory.
    saved_snapshot: Stored<Option<Snapshot>>,
    /// The last Controller/Geometry probe's result.
    pub(crate) probe_text: Signal<String>,

    /// The next generated node id's number (the seed ends at 14; new nodes
    /// start at 20, as in the TSX studio).
    next_node_id: Stored<u64>,
    /// Where the running connection drag began.
    connect_start: Stored<Option<ConnectStartEvent>>,
    /// Whether the user has moved the viewport yet (the startup refit
    /// stops at the first gesture; an app-level override for the restored
    /// window frame, since the canvas's fitView only frames the seed once).
    viewport_pristine: Stored<bool>,
    /// The pending startup-settle refit's task handle.
    settle_task: Stored<Option<Spawned<()>>>,
}

/// The canvas wrapper's laid-out size in points.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct CanvasSize {
    /// Its width.
    pub(crate) width: f64,
    /// Its height.
    pub(crate) height: f64,
}

/// The node a running drag last reported, so the inspector tracks the gesture.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LiveDrag {
    /// The dragged node's id.
    pub(crate) id: SharedString,
    /// Its live flow x.
    pub(crate) x: f64,
    /// Its live flow y.
    pub(crate) y: f64,
}

/// A palette drag in flight: the kind, where it started, where the pointer
/// is, and whether it moved past the press slop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PaletteDrag {
    /// The kind being dragged.
    pub(crate) kind: NodeKind,
    /// Where the press started, in window points.
    pub(crate) start: Point,
    /// Where the pointer is now, in window points.
    pub(crate) point: Point,
    /// Whether it moved past the press slop.
    pub(crate) moved: bool,
}

/// The inspector's tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum InspectorTab {
    /// Selection details and the graph summary.
    Inspect,
    /// Every canvas option.
    Canvas,
    /// Presets, tuning and swatches.
    Theme,
    /// Capability demos.
    Demos,
}

/// Which end of a node a handle-position read or write targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HandlePositionKind {
    /// The source handle.
    Source,
    /// The target handle.
    Target,
}

/// Which end of an edge a marker write targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MarkerEnd {
    /// The source marker.
    Start,
    /// The target marker.
    End,
}

/// One marker dimension an inspector field writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MarkerDimension {
    /// The marker viewport width.
    Width,
    /// The marker viewport height.
    Height,
    /// The marker outline stroke width.
    StrokeWidth,
}

/// One edge path option an inspector field writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PathOptionKey {
    /// Bézier curvature.
    Curvature,
    /// How far a step leaves a handle.
    Offset,
    /// Smoothstep corner radius.
    BorderRadius,
    /// Where a smoothstep bends.
    StepPosition,
}

/// Which selection the node toolbar anchors to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NodeToolbarAnchor {
    /// The current selection.
    Selection,
    /// The single `start` node.
    Node,
    /// The `start` and `filter` nodes together.
    Nodes,
}

/// Which selection the edge toolbar anchors to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EdgeToolbarAnchor {
    /// The current selection.
    Selection,
    /// The `notify-merge` edge.
    Edge,
}

/// A read-only Controller or Geometry probe for the inspector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProbeKind {
    /// The nodes' bounds.
    Bounds,
    /// The selected node's measured box.
    Measure,
    /// One node's connections.
    Connections,
    /// The viewport's initialized flag and value.
    Viewport,
    /// The nodes intersecting the selected node's box.
    Intersect,
    /// The nodes intersecting the fixed probe rect.
    IntersectRect,
    /// Whether the selected node intersects the fixed probe rect.
    NodeIntersect,
    /// The edge id for a sample connection, controller and geometry.
    EdgeId,
    /// The current zoom.
    Zoom,
    /// The canvas center through `flowToScreen`.
    FlowToScreen,
    /// A zoom around the canvas center through `zoomAroundPoint`.
    ZoomAround,
    /// The pure `Geometry::add_edge` result for a sample connection.
    GeomEdge,
    /// The pure `Geometry::reconnectEdge` result for the first edge.
    GeomReconnect,
    /// The canvas center through `screenToFlow`.
    Geometry,
}

/// Graph counts for the summary metrics (the viewport deliberately stays
/// out, so a per-frame viewport write never rescans the graph).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct GraphStats {
    /// How many nodes there are.
    pub(crate) nodes: usize,
    /// How many edges there are.
    pub(crate) edges: usize,
    /// How many groups there are.
    pub(crate) groups: usize,
    /// How many items are selected.
    pub(crate) selected: usize,
}

/// The palette's width in points.
pub(crate) const PALETTE_WIDTH: f64 = 184.0;
/// The inspector's width in points.
pub(crate) const INSPECTOR_WIDTH: f64 = 252.0;
/// The top bar's height in points.
pub(crate) const TOPBAR_HEIGHT: f64 = 36.0;
/// The wiretap's height in points (28 folded).
pub(crate) const WIRETAP_HEIGHT: f64 = 116.0;
/// The one fit padding for the mount fit and `fit_graph`.
pub(crate) const FIT_PADDING: f64 = 0.08;
/// The flow-space rectangle dragged nodes stay inside.
pub(crate) const NODE_EXTENT: Rect = Rect {
    x: -200.0,
    y: -200.0,
    width: 1800.0,
    height: 1400.0,
};

const NODE_MIN_WIDTH: f64 = 132.0;
const NODE_MAX_WIDTH: f64 = 420.0;
const NODE_LABEL_CHAR_WIDTH: f64 = 7.0;
const NODE_NOTE_CHAR_WIDTH: f64 = 7.8;
// Icon tile (20) + gaps (12) + frame padding (12) + the running
// spinner's slot (14), so a running node never truncates its note.
const NODE_CHROME_WIDTH: f64 = 58.0;

/// The width a node's label and note lines need, within the bounds.
///
/// A node's box follows its content: the library has no DOM measurement
/// pass, so the app estimates the text lines and writes an explicit
/// width. The per-character estimates match the studio chrome text sizes
/// (11px label, 11px muted note). Overlong text truncates in the card
/// instead of stretching the box without bound.
pub(crate) fn fitted_node_width(label: &str, note: &str) -> f64 {
    let text = f64::max(
        label.chars().count() as f64 * NODE_LABEL_CHAR_WIDTH,
        note.chars().count() as f64 * NODE_NOTE_CHAR_WIDTH,
    );

    (text + NODE_CHROME_WIDTH)
        .round()
        .clamp(NODE_MIN_WIDTH, NODE_MAX_WIDTH)
}

/// Formats a viewport as the studio readouts show it.
pub(crate) fn format_viewport(value: &Viewport) -> String {
    fn offset(raw: f64) -> f64 {
        let rounded = raw.round();
        if rounded == 0.0 { 0.0 } else { rounded }
    }

    format!(
        "x {} · y {} · {:.2}×",
        offset(value.x),
        offset(value.y),
        value.zoom
    )
}

impl Default for Store {
    fn default() -> Self {
        Self {
            controller: Instance::new(Controller::new(ControllerConfig {
                initial_nodes: Vec::new(),
                initial_edges: Vec::new(),
                viewport: None,
                min_zoom: Some(0.2),
                max_zoom: Some(2.5),
                translate_extent: None,
                node_origin: None,
                edge_id_format: EdgeIdFormat::Injective,
            })),
            nodes: signal(Vec::new()),
            edges: signal(Vec::new()),
            viewport: signal(Viewport::default()),
            canvas_size: signal(CanvasSize::default()),
            live_drag: signal(None),
            palette_drag: signal(None),
            suppress_palette_press: stored(false),
            seed_loaded: stored(false),
            wire_entries: signal(Vec::new()),
            wire_paused: signal(false),
            wire_filter: signal(WireFilter::All),
            wire_collapsed: signal(false),
            next_wire_seq: stored(1),
            run_status: signal(RunStatus::Idle),
            run_mode: signal(RunMode::Auto),
            run_order: signal(Vec::new()),
            run_step: signal(0),
            run_current: signal(None),
            run_speed: signal(380),
            run_task: stored(None),
            run_graph: stored(RunGraph::default()),
            run_original_animated: stored(HashMap::new()),
            run_generation: stored(0),
            interactive: signal(true),
            nodes_draggable: signal(true),
            nodes_connectable: signal(true),
            elements_selectable: signal(true),
            snap_enabled: signal(true),
            extent_enabled: signal(true),
            culling: signal(false),
            pan_on_drag: signal(true),
            pan_on_scroll: signal(false),
            dash_frame_rate: signal(30.0),
            label_collision: signal(None),
            zoom_on_scroll: signal(true),
            zoom_on_double_click: signal(true),
            selection_on_drag: signal(false),
            selection_mode: signal(SelectionMode::Partial),
            z_index_mode: signal(ZIndexMode::Auto),
            connection_mode: signal(ConnectionMode::Strict),
            connect_on_click: signal(true),
            edges_reconnectable: signal(true),
            live_tracking: signal(true),
            auto_pan_on_node_drag: signal(true),
            auto_pan_on_connect: signal(true),
            auto_pan_on_selection: signal(true),
            elevate_nodes: signal(true),
            elevate_edges: signal(true),
            grid_variant: signal(BackgroundVariant::Dots),
            connection_line_kind: signal(EdgeKind::Bezier),
            show_minimap_edges: signal(true),
            protect_start: signal(true),
            verbose_events: signal(false),
            show_zoom_buttons: signal(true),
            show_fit_button: signal(true),
            show_interactive_button: signal(true),
            connection_radius: signal(20.0),
            reconnect_radius: signal(10.0),
            allow_cycles: signal(false),
            max_connections: signal(3.0),
            custom_connection_line: signal(false),
            show_resize_controls: signal(false),
            minimap_inverse_pan: signal(false),
            minimap_zoom_step: signal(0.1),
            status_panel_position: signal(PanelPosition::TopLeft),
            translate_extent_on: signal(false),
            pan_on_scroll_mode: signal(PanOnScrollMode::Free),
            delete_key_code: signal(String::new()),
            selection_key_code: signal(String::new()),
            multi_selection_key_code: signal(String::new()),
            demo_viewport: signal(Viewport::default()),
            pan_on_scroll_speed: signal(1.0),
            zoom_on_pinch: signal(true),
            animate_viewport: signal(true),
            select_nodes_on_drag: signal(true),
            auto_pan_speed: signal(15.0),
            edge_interaction_width: signal(10.0),
            nodes_focusable: signal(true),
            edges_focusable: signal(true),
            disable_keyboard_a11y: signal(false),
            auto_pan_on_node_focus: signal(true),
            zoom_activation_key_code: signal(String::new()),
            pan_activation_key_code: signal(String::new()),
            default_marker_color: signal(String::new()),
            connection_line_container_class: signal(String::new()),
            attribution_position: signal(PanelPosition::BottomLeft),
            built_in_attribution: signal(false),
            background_gap: signal(None),
            background_size: signal(None),
            background_offset_x: signal(0.0),
            background_offset_y: signal(0.0),
            background_color: signal(String::new()),
            background_bg_color: signal(String::new()),
            minimap_node_color: signal(String::new()),
            minimap_node_stroke_color: signal(String::new()),
            minimap_node_stroke_width: signal(None),
            minimap_bg_color: signal(String::new()),
            minimap_mask_color: signal(String::new()),
            minimap_mask_stroke_color: signal(String::new()),
            minimap_mask_stroke_width: signal(None),
            custom_button_disabled: signal(false),
            custom_button_selected: signal(false),
            handle_connectable: signal(true),
            handle_connectable_start: signal(true),
            handle_connectable_end: signal(true),
            node_toolbar_align: signal(Align::Center),
            node_toolbar_visible: signal(true),
            node_toolbar_anchor: signal(NodeToolbarAnchor::Selection),
            edge_toolbar_align: signal(Align::Center),
            edge_toolbar_visible: signal(true),
            edge_toolbar_anchor: signal(EdgeToolbarAnchor::Selection),
            resize_color: signal(String::new()),
            resizer_visible: signal(true),
            resize_control_visible: signal(true),
            resize_max_width: signal(None),
            resize_max_height: signal(None),
            resize_keep_aspect: signal(false),
            resize_auto_scale: signal(true),
            resize_allowed: signal(true),
            resize_control_position: signal(ResizePosition::BottomRight),
            resize_control_variant: signal(ResizeControlVariant::Handle),
            resize_control_direction: signal(None),
            edge_text_x: signal(50.0),
            edge_text_y: signal(214.0),
            edge_text_label: signal("Edge text".to_owned()),
            edge_text_show_bg: signal(true),
            edge_text_bg_padding: signal(4.0),
            edge_text_bg_radius: signal(2.0),
            edge_text_color: signal(String::new()),
            portal_label: signal("Viewport annotations".to_owned()),
            prop_nodes: signal(vec![
                NodeRender {
                    width: Some(132.0),
                    height: Some(44.0),
                    ..NodeRender::new("prop-a", 12.0, 16.0, "Props A")
                },
                NodeRender {
                    width: Some(132.0),
                    height: Some(44.0),
                    ..NodeRender::new("prop-b", 12.0, 84.0, "Props B")
                },
            ]),
            prop_edges: signal(vec![EdgeRender {
                id: "prop-ab".to_owned(),
                source: "prop-a".to_owned(),
                target: "prop-b".to_owned(),
                data: JsonValue::Null,
                ..EdgeRender::default()
            }]),
            prop_viewport: signal(Viewport {
                x: 12.0,
                y: 8.0,
                zoom: 1.0,
            }),
            theme_name: signal(ThemeName::Studio),
            theme_radius: signal(SharedString::from("0.375rem")),
            theme_edge_width: signal(SharedString::from("1.5px")),
            theme_grid_gap: signal(SharedString::from("24px")),
            inspector_tab: signal(InspectorTab::Inspect),
            snapshot_text: signal("none saved".to_owned()),
            saved_snapshot: stored(None),
            probe_text: signal("ready".to_owned()),
            next_node_id: stored(20),
            connect_start: stored(None),
            viewport_pristine: stored(true),
            settle_task: stored(None),
        }
    }
}

/// The one store of this surface.
pub(crate) fn store() -> Store {
    global::<Store>().with(|store| store.clone())
}

impl Store {
    /// Refreshes the mirror signals from the controller — the subscription
    /// the TSX listeners provide, adapted (see the module docs).
    pub(crate) fn sync_mirrors(&self) {
        let (nodes, edges, viewport) = self.controller.with(|controller| {
            (
                controller.get_nodes(),
                controller.get_edges(),
                controller.get_viewport(),
            )
        });

        self.nodes.set(nodes);
        self.edges.set(edges);
        self.viewport.set(viewport);
    }

    /// Runs one controller write, then refreshes the mirrors.
    fn mutate<R>(&self, write: impl FnOnce(&mut Controller) -> R) -> R {
        let result = self.controller.with_mut(write);
        self.sync_mirrors();
        result
    }

    /// Every node, read fresh from the controller.
    pub(crate) fn get_nodes(&self) -> Vec<ControllerNode> {
        self.controller.with(Controller::get_nodes)
    }

    /// Every edge, read fresh from the controller.
    pub(crate) fn get_edges(&self) -> Vec<ControllerEdge> {
        self.controller.with(Controller::get_edges)
    }

    /// The node with `id`, read fresh, when there is one.
    pub(crate) fn get_node(&self, id: &str) -> Option<ControllerNode> {
        self.controller
            .with(|controller| controller.get_node(id.to_owned()))
    }

    /// The edge with `id`, read fresh, when there is one.
    pub(crate) fn get_edge(&self, id: &str) -> Option<ControllerEdge> {
        self.controller
            .with(|controller| controller.get_edge(id.to_owned()))
    }

    /// One node from the mirror, or `None` (tracked where it is read).
    pub(crate) fn node_by_id(&self, id: &str) -> Option<ControllerNode> {
        self.nodes
            .with(|nodes| nodes.iter().find(|node| node.id == id).cloned())
    }

    /// The selected nodes, from the mirror.
    pub(crate) fn selected_nodes(&self) -> Vec<ControllerNode> {
        self.nodes
            .with(|nodes| nodes.iter().filter(|node| node.selected).cloned().collect())
    }

    /// The selected edges, from the mirror.
    pub(crate) fn selected_edges(&self) -> Vec<ControllerEdge> {
        self.edges
            .with(|edges| edges.iter().filter(|edge| edge.selected).cloned().collect())
    }

    /// The first selected node, when one is selected.
    pub(crate) fn selected_node(&self) -> Option<ControllerNode> {
        self.selected_nodes().into_iter().next()
    }

    /// The first selected edge, when one is selected.
    pub(crate) fn selected_edge(&self) -> Option<ControllerEdge> {
        self.selected_edges().into_iter().next()
    }

    /// The selected node when it is a group.
    pub(crate) fn selected_group_id(&self) -> Option<String> {
        self.selected_node()
            .filter(|node| node_kind(node) == NodeKind::Group)
            .map(|node| node.id)
    }

    /// The selection summary line.
    pub(crate) fn selection_text(&self) -> String {
        let node_count = self.selected_nodes().len();
        let edge_count = self.selected_edges().len();

        if node_count == 0 && edge_count == 0 {
            return "nothing selected".to_owned();
        }

        format!(
            "{node_count} node{} · {edge_count} edge{}",
            if node_count == 1 { "" } else { "s" },
            if edge_count == 1 { "" } else { "s" },
        )
    }

    /// Graph counts for the summary metrics.
    pub(crate) fn stats(&self) -> GraphStats {
        GraphStats {
            nodes: self.nodes.with(|nodes| nodes.len()),
            edges: self.edges.with(|edges| edges.len()),
            groups: self.nodes.with(|nodes| {
                nodes
                    .iter()
                    .filter(|node| node_kind(node) == NodeKind::Group)
                    .count()
            }),
            selected: self.selected_nodes().len() + self.selected_edges().len(),
        }
    }

    /// The next wiretap sequence number.
    pub(crate) fn next_wire_seq(&self) -> u64 {
        self.next_wire_seq.with(|seq| {
            let next = *seq;
            *seq += 1;
            next
        })
    }

    /// Records a high-frequency event only when the Canvas tab asks for it.
    pub(crate) fn record_verbose(&self, category: EventCategory, name: &str, detail: &str) {
        if self.verbose_events.get_untracked() {
            record_event(category, name, detail);
        }
    }

    /// Mirrors a live drag report without touching the node list.
    pub(crate) fn note_node_drag(&self, event: &nsh_flow::NodeDragEvent) {
        self.live_drag.set(Some(LiveDrag {
            id: SharedString::from(event.node.id.clone()),
            x: event.node.x,
            y: event.node.y,
        }));
        self.record_verbose(
            EventCategory::Node,
            "drag",
            &format!(
                "{} {},{}",
                event.node.id,
                event.node.x.round(),
                event.node.y.round()
            ),
        );
    }

    // -- The document ----------------------------------------------------

    /// Loads the seed graph (once, from the canvas's init; the kind
    /// registries exist by then, before the first node is painted).
    pub(crate) fn load_seed(&self) {
        if self.seed_loaded.replace(true) {
            return;
        }

        let nodes: Vec<ControllerNode> = seed_nodes()
            .into_iter()
            .map(|mut node| {
                if node_kind(&node) != NodeKind::Group {
                    let data = StudioNodeData::decode(&node.data);
                    node.width = Some(fitted_node_width(
                        node.label.as_deref().unwrap_or(""),
                        data.note.as_deref().unwrap_or(""),
                    ));
                }
                node
            })
            .collect();
        let edges = seed_edges();
        let (node_count, edge_count) = (nodes.len(), edges.len());

        self.mutate(|controller| {
            controller.set_nodes(nodes);
            controller.set_edges(edges);
        });
        record_event(
            EventCategory::App,
            "load document",
            &format!("{node_count} nodes · {edge_count} edges"),
        );
    }

    /// Writes the viewport outright (the inspector's Identity button).
    pub(crate) fn set_viewport(&self, viewport: Viewport) {
        self.mutate(|controller| controller.set_viewport(viewport));
    }

    /// Centers the view on a flow point (the minimap's node press).
    pub(crate) fn set_center(&self, x: f64, y: f64) {
        self.mutate(|controller| controller.set_center(x, y, None));
    }

    /// Fits the graph into the view.
    #[expect(
        clippy::field_reassign_with_default,
        reason = "FitViewOptions is non-exhaustive; its fields are set on the default"
    )]
    pub(crate) fn fit_graph(&self) {
        let mut options = FitViewOptions::default();
        options.padding = Some(FIT_PADDING);
        options.max_zoom = Some(1.2);

        self.mutate(|controller| controller.fit_view(Some(options)));
    }

    /// Reloads the seed graph and fits it.
    pub(crate) fn reset_graph(&self) {
        self.seed_loaded.replace(false);
        self.load_seed();
        self.fit_graph();
        record_event(EventCategory::App, "reset graph", "seed restored");
    }

    /// Stops the startup refit: the user owns the viewport from here on.
    pub(crate) fn note_viewport_gesture(&self) {
        self.viewport_pristine.replace(false);
        self.cancel_settle_fit();
    }

    fn cancel_settle_fit(&self) {
        let pending = self.settle_task.with(|task| task.take());

        if let Some(task) = pending {
            task.cancel();
        }
    }

    /// Refits once the platform has delivered the new layout to the
    /// controller (one settle fit, re-armed by every pristine resize).
    fn schedule_settle_fit(&self) {
        self.cancel_settle_fit();

        let store = self.clone();
        // Detached owner, as in run.rs: this is spawned from the canvas's
        // on_layout listener, and the stored handle (cancelled on the
        // next gesture or re-arm) is the cancellation authority — a
        // canvas remount inside the settle window must not strand it.
        let task = Owner::detached().run(|| {
            spawn(async move {
                timer(Duration::from_millis(320)).await;

                if store.viewport_pristine.with(|pristine| *pristine) {
                    store.fit_graph();
                }
            })
        });

        self.settle_task.replace(Some(task));
    }

    /// Records the canvas wrapper's laid-out size.
    pub(crate) fn set_canvas_size(&self, width: f64, height: f64) {
        let previous = self.canvas_size.get_untracked();
        self.canvas_size.set(CanvasSize { width, height });

        if !self.viewport_pristine.with(|pristine| *pristine) || width <= 0.0 || height <= 0.0 {
            return;
        }

        if previous.width == width && previous.height == height {
            return;
        }

        self.schedule_settle_fit();
    }

    /// The canvas size to plan geometry against: the measured wrapper when
    /// it has reported, else the window minus the fixed studio regions.
    fn effective_canvas_size(&self) -> CanvasSize {
        let measured = self.canvas_size.get_untracked();

        if measured.width > 0.0 && measured.height > 0.0 {
            return measured;
        }

        let window = window();

        CanvasSize {
            width: f64::max(
                0.0,
                f64::from(window.width.0) - PALETTE_WIDTH - INSPECTOR_WIDTH,
            ),
            height: f64::max(
                0.0,
                f64::from(window.height.0) - TOPBAR_HEIGHT - WIRETAP_HEIGHT,
            ),
        }
    }

    /// The flow point at the middle of the canvas.
    fn canvas_center(&self) -> Point {
        let size = self.effective_canvas_size();

        if size.width <= 0.0 || size.height <= 0.0 {
            return Point { x: 520.0, y: 320.0 };
        }

        Geometry::screen_to_flow(
            self.viewport.get_untracked(),
            size.width / 2.0,
            size.height / 2.0,
        )
    }

    /// The flow point at the canvas center, as text.
    pub(crate) fn canvas_center_text(&self) -> String {
        let size = self.effective_canvas_size();

        if size.width <= 0.0 || size.height <= 0.0 {
            return "not laid out".to_owned();
        }

        let point = Geometry::screen_to_flow(
            self.viewport.get_untracked(),
            size.width / 2.0,
            size.height / 2.0,
        );

        format!("{}, {}", point.x.round(), point.y.round())
    }

    /// The canvas's frame in root (window) points, from the fixed layout.
    pub(crate) fn canvas_page_rect(&self) -> Rect {
        let window = window();
        let width = if window.width.0 > 0.0 {
            f64::from(window.width.0)
        } else {
            1360.0
        };
        let height = if window.height.0 > 0.0 {
            f64::from(window.height.0)
        } else {
            860.0
        };
        let wiretap = if self.wire_collapsed.get() {
            28.0
        } else {
            WIRETAP_HEIGHT
        };

        Rect {
            x: PALETTE_WIDTH,
            y: TOPBAR_HEIGHT,
            width: f64::max(0.0, width - PALETTE_WIDTH - INSPECTOR_WIDTH),
            height: f64::max(0.0, height - TOPBAR_HEIGHT - wiretap),
        }
    }

    /// The next generated node id for a kind.
    fn new_node_id(&self, kind: NodeKind) -> String {
        let next = self.next_node_id.with(|next| {
            let current = *next;
            *next += 1;
            current
        });

        format!("{}-{next}", kind.as_str())
    }

    /// Rewrites one node's width from its current label and note.
    pub(crate) fn fit_node_width(&self, id: &str) {
        let Some(node) = self.get_node(id) else {
            return;
        };

        if node_kind(&node) == NodeKind::Group {
            return;
        }

        let data = StudioNodeData::decode(&node.data);
        let width = fitted_node_width(
            node.label.as_deref().unwrap_or(""),
            data.note.as_deref().unwrap_or(""),
        );

        if node.width != Some(width) {
            let patch = ControllerNodePatch {
                width: width.into(),
                ..Default::default()
            };
            self.update_node_field(id, patch);
        }
    }

    // -- Nodes, edges, selection ------------------------------------------

    /// Clears every selected node and edge.
    pub(crate) fn deselect_all(&self) {
        let nodes = self.get_nodes();
        let edges = self.get_edges();
        let clear_nodes = nodes.iter().any(|node| node.selected);
        let clear_edges = edges.iter().any(|edge| edge.selected);

        if !clear_nodes && !clear_edges {
            return;
        }

        self.mutate(|controller| {
            if clear_nodes {
                controller.set_nodes(
                    nodes
                        .into_iter()
                        .map(|mut node| {
                            node.selected = false;
                            node
                        })
                        .collect(),
                );
            }
            if clear_edges {
                controller.set_edges(
                    edges
                        .into_iter()
                        .map(|mut edge| {
                            edge.selected = false;
                            edge
                        })
                        .collect(),
                );
            }
        });
    }

    /// Selects one edge from the data, clearing every other selection: the
    /// path to an edge the canvas does not paint (and so cannot be clicked),
    /// so it can still be inspected, reversed or deleted.
    pub(crate) fn select_edge(&self, id: &str) {
        let nodes = self.get_nodes();
        let edges = self.get_edges();

        self.mutate(|controller| {
            if nodes.iter().any(|node| node.selected) {
                controller.set_nodes(
                    nodes
                        .into_iter()
                        .map(|mut node| {
                            node.selected = false;
                            node
                        })
                        .collect(),
                );
            }
            controller.set_edges(
                edges
                    .into_iter()
                    .map(|mut edge| {
                        edge.selected = edge.id == id;
                        edge
                    })
                    .collect(),
            );
        });
    }

    /// A node's flow-space box, with every parent offset resolved.
    fn absolute_box(&self, node: &ControllerNode) -> Rect {
        let mut x = node.x;
        let mut y = node.y;
        let mut parent_id = node.parent_id.clone();
        let mut seen: HashSet<String> = HashSet::new();

        while let Some(parent) = parent_id {
            if !seen.insert(parent.clone()) {
                break;
            }

            let Some(parent_node) = self.node_by_id(&parent) else {
                break;
            };

            x += parent_node.x;
            y += parent_node.y;
            parent_id = parent_node.parent_id;
        }

        Rect {
            x,
            y,
            width: node.width.unwrap_or(150.0),
            height: node.height.unwrap_or(56.0),
        }
    }

    /// Adds a node of `kind`, centered on `at` or the canvas center.
    pub(crate) fn add_node(&self, kind: NodeKind, at: Option<Point>) -> String {
        let spec = kind_spec(kind);
        let center = at.unwrap_or_else(|| self.canvas_center());
        let id = self.new_node_id(kind);
        let width = if kind == NodeKind::Group {
            spec.width
        } else {
            fitted_node_width(spec.label, spec.hint)
        };

        let mut node = controller_node(
            id.clone(),
            (center.x - width / 2.0).round(),
            (center.y - spec.height / 2.0).round(),
            Some(width),
            Some(spec.height),
            spec.label,
            true,
            StudioNodeData {
                studio_kind: Some(kind),
                note: Some(spec.hint.to_owned()),
                ..StudioNodeData::default()
            }
            .encode(),
        );
        if kind == NodeKind::Badge {
            node.kind = Some("badge".to_owned());
        }

        self.deselect_all();
        self.mutate(|controller| controller.add_nodes(vec![node]));
        record_event(
            EventCategory::App,
            "add node",
            &format!("{} {id}", kind.as_str()),
        );

        id
    }

    /// Adds the node a connection dropped on empty canvas creates: the drop
    /// point is the new edge's connection point, so the new node's target
    /// (a `source` origin) or source (a `target` origin) handle lands exactly
    /// on the pointer. A drop from a node inside a sub-flow parents the new
    /// node to the same container.
    pub(crate) fn add_connected_node(
        &self,
        kind: NodeKind,
        at: Point,
        origin_is_source: bool,
        parent_id: Option<&str>,
    ) -> String {
        let spec = kind_spec(kind);
        let width = fitted_node_width(spec.label, spec.hint);
        let height = spec.height;
        // A source drag lands on the new node's target (left), a target drag
        // on its source (right); both are at the side's midpoint.
        let x = if origin_is_source { at.x } else { at.x - width };
        let y = at.y - height / 2.0;
        let parent_box = parent_id
            .and_then(|id| self.node_by_id(id))
            .map(|parent| self.absolute_box(&parent));
        let id = self.new_node_id(kind);

        let mut node = controller_node(
            id.clone(),
            (x - parent_box.map_or(0.0, |rect| rect.x)).round(),
            (y - parent_box.map_or(0.0, |rect| rect.y)).round(),
            Some(width),
            Some(height),
            spec.label,
            true,
            StudioNodeData {
                studio_kind: Some(kind),
                note: Some(spec.hint.to_owned()),
                ..StudioNodeData::default()
            }
            .encode(),
        );
        node.kind = (kind == NodeKind::Badge).then(|| "badge".to_owned());
        node.parent_id = parent_id.map(str::to_owned);
        node.expand_parent = parent_id.is_some();

        self.deselect_all();
        self.mutate(|controller| controller.add_nodes(vec![node]));
        record_event(
            EventCategory::App,
            "add node",
            &format!("{} {id}", kind.as_str()),
        );

        id
    }

    // -- Palette drag ------------------------------------------------------

    /// Starts a palette drag; the first pointer move supplies its real point.
    pub(crate) fn start_palette_drag(&self, kind: NodeKind, start: Point) {
        self.palette_drag.set(Some(PaletteDrag {
            kind,
            start,
            point: start,
            moved: false,
        }));
        record_event(EventCategory::App, "palette drag", kind.as_str());
    }

    /// Follows the pointer, marking the drag as moved past the press slop.
    pub(crate) fn move_palette_drag(&self, point: Point) {
        self.palette_drag.update(|drag| {
            if let Some(drag) = drag {
                let moved = drag.moved
                    || (point.x - drag.start.x).abs() > 4.0
                    || (point.y - drag.start.y).abs() > 4.0;
                *drag = PaletteDrag {
                    point,
                    moved,
                    ..*drag
                };
            }
        });
    }

    /// Ends a palette drag: a drop on the canvas places there, a plain press
    /// places at the canvas center, and a drag outside cancels.
    pub(crate) fn drop_palette_drag(&self, point: Point) {
        let drag = self.palette_drag.get_untracked();
        self.palette_drag.set(None);
        let Some(drag) = drag else {
            return;
        };

        // The row's own press may still arrive after this release.
        self.suppress_palette_press.replace(true);
        let store = self.clone();
        // Detached, as in run.rs: on the overlay-drop path this runs
        // under the drag layer's branch owner, which the drop itself
        // disposes (palette_drag clears above) — an owner-bound timer
        // would be cancelled with it and the flag would never clear.
        Owner::detached().run(|| {
            set_timeout(Duration::from_millis(300), move || {
                store.suppress_palette_press.replace(false);
            });
        });

        let rect = self.canvas_page_rect();
        let inside = point.x >= rect.x
            && point.x <= rect.x + rect.width
            && point.y >= rect.y
            && point.y <= rect.y + rect.height;

        if inside {
            let flow_point = Geometry::screen_to_flow(
                self.viewport.get_untracked(),
                point.x - rect.x,
                point.y - rect.y,
            );
            self.add_node(drag.kind, Some(flow_point));
            record_event(
                EventCategory::App,
                "drop node",
                &format!(
                    "{} @ {},{}",
                    drag.kind.as_str(),
                    flow_point.x.round(),
                    flow_point.y.round()
                ),
            );
            return;
        }

        if !drag.moved {
            self.add_node(drag.kind, None);
        }
    }

    /// Whether the row's press is the tail of a palette drag.
    pub(crate) fn palette_press_suppressed(&self) -> bool {
        self.suppress_palette_press.with(|suppressed| *suppressed)
    }

    /// Ends the drag at its last tracked point, when the row got the release.
    pub(crate) fn finish_palette_drag_here(&self) {
        if let Some(drag) = self.palette_drag.get_untracked() {
            self.drop_palette_drag(drag.point);
        }
    }

    // -- Grouping, duplication, deletion ----------------------------------

    /// Whether the protected start node is among `ids` and the toggle is on.
    fn start_is_protected(&self, ids: impl IntoIterator<Item = String>) -> bool {
        self.protect_start.get_untracked() && ids.into_iter().any(|id| id == "start")
    }

    /// The canvas's delete guard: allows everything unless the start node
    /// is protected.
    pub(crate) fn decide_delete(&self, set: &DeleteSet) -> bool {
        !self.start_is_protected(set.nodes.iter().map(|node| node.id.clone()))
    }

    /// Removes the selected nodes and edges through the controller, through
    /// the same guard the keyboard path uses: non-deletable items stay, a
    /// deleted group's descendants go with it, and the protected start node
    /// vetoes the whole delete.
    pub(crate) fn delete_selected(&self) {
        let nodes = self.nodes.get();
        let mut included: HashSet<String> = self
            .selected_nodes()
            .into_iter()
            .filter(|node| node.deletable.unwrap_or(true))
            .map(|node| node.id)
            .collect();

        let mut grew = true;

        while grew {
            grew = false;
            for node in &nodes {
                if let Some(parent) = &node.parent_id
                    && included.contains(parent)
                    && !included.contains(&node.id)
                {
                    included.insert(node.id.clone());
                    grew = true;
                }
            }
        }

        if included.is_empty() && self.selected_edges().is_empty() {
            return;
        }

        if self.start_is_protected(included.iter().cloned()) {
            record_event(EventCategory::App, "delete blocked", "start protected");
            return;
        }

        let node_ids: Vec<String> = nodes
            .iter()
            .filter(|node| included.contains(&node.id))
            .map(|node| node.id.clone())
            .collect();
        let edge_ids: Vec<String> = self
            .selected_edges()
            .into_iter()
            .filter(|edge| edge.deletable.unwrap_or(true))
            .map(|edge| edge.id)
            .collect();

        self.mutate(|controller| {
            controller.delete_elements(node_ids.clone(), edge_ids.clone());
        });
        record_event(
            EventCategory::App,
            "delete selection",
            &format!("{} nodes · {} edges", node_ids.len(), edge_ids.len()),
        );
    }

    /// Copies the selected nodes (and edges between them) a little to the side.
    pub(crate) fn duplicate_selected(&self) {
        let selected = self.selected_nodes();

        if selected.is_empty() {
            return;
        }

        let mut id_map: HashMap<String, String> = HashMap::new();
        for node in &selected {
            id_map.insert(node.id.clone(), self.new_node_id(node_kind(node)));
        }

        let copies: Vec<ControllerNode> = selected
            .iter()
            .map(|node| {
                let mut copy = node.clone();
                copy.id = id_map[&node.id].clone();
                copy.x += 28.0;
                copy.y += 28.0;
                copy.selected = true;
                if let Some(parent) = &node.parent_id {
                    copy.parent_id = Some(
                        id_map
                            .get(parent)
                            .cloned()
                            .unwrap_or_else(|| parent.clone()),
                    );
                }
                copy
            })
            .collect();

        let mut edge_copies: Vec<ControllerEdge> = Vec::new();
        for (index, edge) in self.edges.get().iter().enumerate() {
            if id_map.contains_key(&edge.source) && id_map.contains_key(&edge.target) {
                let mut copy = edge.clone();
                copy.id = format!(
                    "{}-copy-{}-{index}",
                    edge.id,
                    self.next_node_id.with(|next| {
                        let current = *next;
                        *next += 1;
                        current
                    })
                );
                copy.source = id_map[&edge.source].clone();
                copy.target = id_map[&edge.target].clone();
                copy.selected = false;
                edge_copies.push(copy);
            }
        }

        let copy_count = copies.len();
        let edge_count = edge_copies.len();

        self.deselect_all();
        self.mutate(|controller| {
            controller.add_nodes(copies);
            if !edge_copies.is_empty() {
                controller.add_edges(std::mem::take(&mut edge_copies));
            }
        });
        record_event(
            EventCategory::App,
            "duplicate",
            &format!("{copy_count} nodes · {edge_count} edges"),
        );
    }

    /// Wraps the selected top-level nodes in a resizable group.
    pub(crate) fn group_selected(&self) {
        let candidates: Vec<ControllerNode> = self
            .selected_nodes()
            .into_iter()
            .filter(|node| node_kind(node) != NodeKind::Group && node.parent_id.is_none())
            .collect();
        let ids: Vec<String> = candidates.iter().map(|node| node.id.clone()).collect();

        if ids.is_empty() {
            return;
        }

        let boxes = self
            .controller
            .with(|controller| controller.measure(ids.clone()));

        if boxes.is_empty() {
            return;
        }

        let padding = 24.0;
        let left = boxes
            .iter()
            .map(|box_| box_.x)
            .fold(f64::INFINITY, f64::min)
            - padding;
        let top = boxes
            .iter()
            .map(|box_| box_.y)
            .fold(f64::INFINITY, f64::min)
            - padding
            - 8.0;
        let right = boxes
            .iter()
            .map(|box_| box_.x + box_.width)
            .fold(f64::NEG_INFINITY, f64::max)
            + padding;
        let bottom = boxes
            .iter()
            .map(|box_| box_.y + box_.height)
            .fold(f64::NEG_INFINITY, f64::max)
            + padding;

        let group_id = self.new_node_id(NodeKind::Group);
        let group = controller_node(
            group_id.clone(),
            left,
            top,
            Some(f64::max(160.0, right - left)),
            Some(f64::max(96.0, bottom - top)),
            "Group",
            true,
            StudioNodeData {
                studio_kind: Some(NodeKind::Group),
                note: Some(format!("{} nodes", ids.len())),
                ..StudioNodeData::default()
            }
            .encode(),
        );

        self.deselect_all();
        self.mutate(|controller| controller.add_nodes(vec![group]));

        for id in &ids {
            if let Some(node) = self.get_node(id) {
                let patch = ControllerNodePatch {
                    parent_id: Some(group_id.clone()).into(),
                    extent: NodeExtent::Parent.into(),
                    expand_parent: true.into(),
                    x: (node.x - left).into(),
                    y: (node.y - top).into(),
                    ..Default::default()
                };
                self.update_node_field(id, patch);
            }
        }

        record_event(
            EventCategory::App,
            "group selection",
            &format!("{} nodes in {group_id}", ids.len()),
        );
    }

    // -- Connections --------------------------------------------------------

    /// Adds the connection as an edge with the studio's defaults.
    pub(crate) fn connect_edge(&self, connection: Connection) {
        let edges = Geometry::add_edge_with_defaults(
            connection.clone(),
            self.get_edges(),
            DefaultEdgeOptions {
                kind: Some(EdgeKind::Bezier),
                marker_end: Some(closed_arrow()),
                ..DefaultEdgeOptions::default()
            },
        );

        self.mutate(|controller| controller.set_edges(edges));
        record_event(
            EventCategory::Connect,
            "connect",
            &format!("{} → {}", connection.source, connection.target),
        );
    }

    /// Remembers where a connection drag began, for a drop on empty canvas.
    pub(crate) fn note_connect_start(&self, event: &ConnectStartEvent) {
        self.connect_start.replace(Some(event.clone()));
        record_event(
            EventCategory::Connect,
            "connect start",
            &format!(
                "{}:{} {}",
                event.node,
                event.handle.as_deref().unwrap_or("-"),
                match event.kind {
                    nsh_flow::HandleType::Source => "source",
                    _ => "target",
                }
            ),
        );
    }

    fn point_in_node(&self, point: Point, node: &ControllerNode) -> bool {
        let rect = self.absolute_box(node);

        point.x >= rect.x
            && point.x <= rect.x + rect.width
            && point.y >= rect.y
            && point.y <= rect.y + rect.height
    }

    /// Ends a connection drag: a drop on empty canvas creates and connects
    /// a node.
    pub(crate) fn finish_connect(&self, event: &ConnectEndEvent) {
        let origin = self.connect_start.replace(None);

        record_event(
            EventCategory::Connect,
            "connect end",
            &match &event.connection {
                Some(connection) => format!("{} → {}", connection.source, connection.target),
                None => format!(
                    "none @ {},{}",
                    event.position.x.round(),
                    event.position.y.round()
                ),
            },
        );

        let Some(origin) = origin else {
            return;
        };

        if event.connection.is_some() {
            return;
        }

        let landed_on_node = self.nodes.get().iter().any(|node| {
            node.id != origin.node
                && node_kind(node) != NodeKind::Group
                && self.point_in_node(event.position, node)
        });

        if landed_on_node {
            return;
        }

        let origin_is_source = origin.kind == nsh_flow::HandleType::Source;
        let kind = if origin_is_source {
            NodeKind::Action
        } else {
            NodeKind::Trigger
        };
        let parent_id = self
            .node_by_id(&origin.node)
            .and_then(|node| node.parent_id);
        let id =
            self.add_connected_node(kind, event.position, origin_is_source, parent_id.as_deref());

        let connection = if origin_is_source {
            Connection {
                source: origin.node.clone(),
                source_handle: origin.handle.clone(),
                target: id.clone(),
                target_handle: Some("in".to_owned()),
            }
        } else {
            Connection {
                source: id.clone(),
                source_handle: Some("out".to_owned()),
                target: origin.node.clone(),
                target_handle: origin.handle.clone(),
            }
        };

        let edges = Geometry::add_edge_with_defaults(
            connection,
            self.get_edges(),
            DefaultEdgeOptions {
                kind: Some(EdgeKind::Bezier),
                marker_end: Some(closed_arrow()),
                ..DefaultEdgeOptions::default()
            },
        );
        self.mutate(|controller| controller.set_edges(edges));
        record_event(
            EventCategory::Connect,
            "auto node",
            &format!("{} {id}", kind.as_str()),
        );
    }

    /// Rewrites a reconnected edge through the controller's id format.
    pub(crate) fn reconnect_edge(&self, event: &ReconnectEvent) {
        let changed = self.mutate(|controller| {
            controller.reconnect_edge(
                event.old_edge.id.clone(),
                event.connection.clone(),
                ReconnectOptions::default(),
            )
        });
        record_event(
            EventCategory::Connect,
            "reconnect",
            if changed {
                event.connection.target.as_str()
            } else {
                "unchanged"
            },
        );
    }

    /// Writes a full node replacement (`edit` mutates the node's clone):
    /// the path for fields a patch cannot clear.
    pub(crate) fn replace_node_with(&self, id: &str, edit: impl FnOnce(&mut ControllerNode)) {
        let mut nodes = self.get_nodes();

        if let Some(node) = nodes.iter_mut().find(|node| node.id == id) {
            edit(node);
        }

        self.mutate(|controller| controller.set_nodes(nodes));
    }

    /// Writes a full edge replacement, for fields a patch cannot clear.
    pub(crate) fn replace_edge_with(&self, id: &str, edit: impl FnOnce(&mut ControllerEdge)) {
        let mut edges = self.get_edges();

        if let Some(edge) = edges.iter_mut().find(|edge| edge.id == id) {
            edit(edge);
        }

        self.mutate(|controller| controller.set_edges(edges));
    }

    /// The handle side a node's views draw, from `sourcePosition` /
    /// `targetPosition` in its data (falling back to the node's own field,
    /// then the catalog defaults: source right, target left). Note the
    /// order differs from the catalog resolvers (payload field first):
    /// the inspector edits through this one, the node views draw through
    /// the other, and the TSX studio keeps both.
    pub(crate) fn node_handle_position(
        node: Option<&ControllerNode>,
        kind: HandlePositionKind,
    ) -> HandleSide {
        let fallback = match kind {
            HandlePositionKind::Source => HandleSide::Right,
            HandlePositionKind::Target => HandleSide::Left,
        };
        let Some(node) = node else {
            return fallback;
        };

        let data = StudioNodeData::decode(&node.data);
        let written = match kind {
            HandlePositionKind::Source => data.source_position.or(node.source_position),
            HandlePositionKind::Target => data.target_position.or(node.target_position),
        };

        written.unwrap_or(fallback)
    }

    /// Writes a handle side into the node's data through a full
    /// replacement, so a duplicated node (which copies the data wholesale)
    /// keeps the position.
    pub(crate) fn set_node_handle_position(
        &self,
        id: &str,
        kind: HandlePositionKind,
        value: HandleSide,
    ) {
        self.replace_node_with(id, |node| {
            let mut data = StudioNodeData::decode(&node.data);
            match kind {
                HandlePositionKind::Source => data.source_position = Some(value),
                HandlePositionKind::Target => data.target_position = Some(value),
            }
            // Preserve any other keys (including the controller's label
            // mirror) by merging into the existing object.
            let encoded = data.encode();
            node.data = merge_json_objects(&node.data, &encoded);
        });
    }

    /// Reverses an edge's endpoints, clearing its handles.
    pub(crate) fn reverse_edge(&self, id: &str) {
        let Some(edge) = self.get_edge(id) else {
            return;
        };

        // Handles are not swapped: the old target handle names a target-kind
        // handle, which the library will not resolve on the new source end
        // (and vice versa), so the reversed edge would not render. Null
        // anchors each end on its first eligible handle instead.
        if let Some(old_source) = self.node_by_id(&edge.source)
            && node_kind(&old_source) == NodeKind::Trigger
            && self.connection_mode.get_untracked() == ConnectionMode::Strict
        {
            record_event(EventCategory::App, "reverse edge unavailable", id);
            return;
        }

        let patch = ControllerEdgePatch {
            source: edge.target.clone().into(),
            target: edge.source.clone().into(),
            source_handle: nsh_flow::PatchField::Clear,
            target_handle: nsh_flow::PatchField::Clear,
            ..Default::default()
        };
        self.update_edge_field(id, patch);
        record_event(EventCategory::App, "reverse edge", id);
    }

    /// Moves a marker between arrow and closed arrow, or adds one.
    pub(crate) fn cycle_marker(&self, id: &str, end: MarkerEnd) {
        let Some(edge) = self.get_edge(id) else {
            return;
        };

        let current = match end {
            MarkerEnd::Start => edge.marker_start.clone(),
            MarkerEnd::End => edge.marker_end.clone(),
        };
        let next = match current.as_ref().map(|marker| marker.kind) {
            Some(MarkerType::Arrow) => MarkerType::ArrowClosed,
            Some(MarkerType::ArrowClosed) => MarkerType::Arrow,
            _ => MarkerType::ArrowClosed,
        };
        let marker = EdgeMarker {
            kind: next,
            ..current.unwrap_or(EdgeMarker {
                kind: next,
                color: None,
                width: None,
                height: None,
                stroke_width: None,
            })
        };

        let mut patch = ControllerEdgePatch::default();
        match end {
            MarkerEnd::Start => patch.marker_start = marker.into(),
            MarkerEnd::End => patch.marker_end = marker.into(),
        }
        self.update_edge_field(id, patch);
    }

    /// Removes both markers, which a patch cannot clear.
    pub(crate) fn clear_markers(&self, id: &str) {
        self.replace_edge_with(id, |edge| {
            edge.marker_start = None;
            edge.marker_end = None;
        });
    }

    /// Writes one marker dimension through a full replacement, keeping the
    /// marker's kind and other dimensions. `None` restores the unset field
    /// the library defaults; editing a dimension with no marker adds a
    /// closed-arrow marker with that dimension.
    pub(crate) fn set_marker_dimension(
        &self,
        id: &str,
        end: MarkerEnd,
        field: MarkerDimension,
        value: Option<f64>,
    ) {
        let Some(edge) = self.get_edge(id) else {
            return;
        };
        let current = match end {
            MarkerEnd::Start => edge.marker_start.clone(),
            MarkerEnd::End => edge.marker_end.clone(),
        };

        if current.is_none() && value.is_none() {
            return;
        }

        let mut marker = current.unwrap_or(EdgeMarker {
            kind: MarkerType::ArrowClosed,
            color: None,
            width: None,
            height: None,
            stroke_width: None,
        });
        match field {
            MarkerDimension::Width => marker.width = value,
            MarkerDimension::Height => marker.height = value,
            MarkerDimension::StrokeWidth => marker.stroke_width = value,
        }

        self.replace_edge_with(id, |edge| match end {
            MarkerEnd::Start => edge.marker_start = Some(marker.clone()),
            MarkerEnd::End => edge.marker_end = Some(marker),
        });
    }

    /// Writes one marker's color through a full replacement, keeping its
    /// kind and dimensions. An empty value restores the unset
    /// (token/default) ink; coloring a markerless edge adds a closed-arrow
    /// marker.
    pub(crate) fn set_marker_color(&self, id: &str, end: MarkerEnd, value: Option<&str>) {
        let Some(edge) = self.get_edge(id) else {
            return;
        };
        let current = match end {
            MarkerEnd::Start => edge.marker_start.clone(),
            MarkerEnd::End => edge.marker_end.clone(),
        };
        let color = value
            .map(str::trim)
            .filter(|color| !color.is_empty())
            .map(str::to_owned);

        if current.is_none() && color.is_none() {
            return;
        }

        let mut marker = current.unwrap_or(EdgeMarker {
            kind: MarkerType::ArrowClosed,
            color: None,
            width: None,
            height: None,
            stroke_width: None,
        });
        marker.color = color;

        self.replace_edge_with(id, |edge| match end {
            MarkerEnd::Start => edge.marker_start = Some(marker.clone()),
            MarkerEnd::End => edge.marker_end = Some(marker),
        });
    }

    /// Writes one axis of the route's center override through a full
    /// replacement. Clearing either axis clears the whole center (the
    /// override needs both coordinates or neither); setting one axis keeps
    /// the other's current value, defaulting it to 0.
    pub(crate) fn set_edge_center_axis(&self, id: &str, axis_is_x: bool, value: Option<f64>) {
        let Some(edge) = self.get_edge(id) else {
            return;
        };

        let options = edge.path_options.clone().unwrap_or_default();
        let center = options.center;

        self.replace_edge_with(id, |edge| {
            let mut options = edge.path_options.clone().unwrap_or_default();
            options.center = value.map(|axis_value| Point {
                x: if axis_is_x {
                    axis_value
                } else {
                    center.map_or(0.0, |point| point.x)
                },
                y: if axis_is_x {
                    center.map_or(0.0, |point| point.y)
                } else {
                    axis_value
                },
            });
            edge.path_options = Some(options);
        });
    }

    /// Writes one path option, keeping the edge's other options.
    pub(crate) fn set_edge_path_option(&self, id: &str, key: PathOptionKey, value: f64) {
        let Some(edge) = self.get_edge(id) else {
            return;
        };

        let mut options = edge.path_options.clone().unwrap_or_default();
        match key {
            PathOptionKey::Curvature => options.curvature = Some(value),
            PathOptionKey::Offset => options.offset = Some(value),
            PathOptionKey::BorderRadius => options.border_radius = Some(value),
            PathOptionKey::StepPosition => options.step_position = Some(value),
        }

        let patch = ControllerEdgePatch {
            path_options: options.into(),
            ..Default::default()
        };
        self.update_edge_field(id, patch);
    }

    // -- Field writes -------------------------------------------------------

    /// Updates one node field through the controller's patch.
    pub(crate) fn update_node_field(&self, id: &str, patch: ControllerNodePatch) {
        self.mutate(|controller| controller.update_node(id.to_owned(), patch));
    }

    /// Updates one edge field through the controller's patch.
    pub(crate) fn update_edge_field(&self, id: &str, patch: ControllerEdgePatch) {
        self.mutate(|controller| controller.update_edge(id.to_owned(), patch));
    }

    /// Merges one key into a node's data payload.
    pub(crate) fn update_node_data(&self, id: &str, key: &str, value: &JsonValue) {
        let data = StudioNodeData::patch_value(key, value);
        self.mutate(|controller| controller.update_node_data(id.to_owned(), data, Some(false)));
    }

    /// Merges several keys into a node's data payload in one write (the
    /// run simulator's `{running, runs}` pair). `Some(false)` is the
    /// controller's merge: an object patch merges key-wise over the
    /// existing payload (`update_node_data`'s docs), so marking a node
    /// running never drops its note or kind; `Some(true)` would replace
    /// the whole payload.
    pub(crate) fn update_node_data_multi(&self, id: &str, pairs: &[(&str, JsonValue)]) {
        let data = json_object(pairs);
        self.mutate(|controller| controller.update_node_data(id.to_owned(), data, Some(false)));
    }

    // -- Snapshot, probes, demos ---------------------------------------------

    /// Captures the graph and viewport, and summarizes them.
    pub(crate) fn capture_snapshot(&self) {
        let snapshot = self.controller.with(Controller::to_snapshot);
        let text = format!(
            "{} nodes · {} edges · {:.2}×",
            snapshot.nodes.len(),
            snapshot.edges.len(),
            snapshot.viewport.zoom
        );
        self.saved_snapshot.replace(Some(snapshot));
        self.snapshot_text.set(text);
        record_event(
            EventCategory::App,
            "snapshot",
            &self.snapshot_text.get_untracked(),
        );
    }

    /// Restores the last captured snapshot.
    pub(crate) fn restore_snapshot(&self) {
        let Some(snapshot) = self.saved_snapshot.with(|saved| saved.clone()) else {
            return;
        };

        self.mutate(|controller| {
            controller.set_nodes(snapshot.nodes.clone());
            controller.set_edges(snapshot.edges.clone());
            controller.set_viewport(snapshot.viewport);
        });
        record_event(
            EventCategory::App,
            "restore snapshot",
            &self.snapshot_text.get_untracked(),
        );
    }

    /// Runs one read-only Controller or Geometry probe and shows its result.
    pub(crate) fn probe_controller(&self, kind: ProbeKind) {
        // The fixed rect the intersection probes test against: it covers the
        // seeded graph, so the selected node and most of its neighbours hit it.
        let probe_rect = Rect {
            x: 0.0,
            y: 0.0,
            width: 1200.0,
            height: 700.0,
        };
        let text = match kind {
            ProbeKind::Bounds => {
                let bounds = self.controller.with(Controller::get_nodes_bounds);
                format!(
                    "nodes bounds {},{} {}×{}",
                    bounds.x.round(),
                    bounds.y.round(),
                    bounds.width.round(),
                    bounds.height.round()
                )
            }
            ProbeKind::Measure => match self.selected_node().map(|node| node.id) {
                None => "measure: select a node first".to_owned(),
                Some(id) => {
                    let measured = self
                        .controller
                        .with(|controller| controller.measure(vec![id.clone()]));
                    match measured.first() {
                        Some(box_) => format!(
                            "measure {id} {},{} {}×{}",
                            box_.x.round(),
                            box_.y.round(),
                            box_.width.round(),
                            box_.height.round()
                        ),
                        None => format!("measure {id}: none"),
                    }
                }
            },
            ProbeKind::Connections => {
                let id = self
                    .selected_node()
                    .map_or_else(|| "branch".to_owned(), |node| node.id);
                let links: Vec<String> = self
                    .controller
                    .with(|controller| controller.get_node_connections(id.clone(), None, None))
                    .into_iter()
                    .map(|connection| connection.edge_id)
                    .collect();
                format!(
                    "connections {id}: {}",
                    if links.is_empty() {
                        "none".to_owned()
                    } else {
                        links.join(",")
                    }
                )
            }
            ProbeKind::Viewport => {
                let (initialized, viewport) = self.controller.with(|controller| {
                    (controller.viewport_initialized(), controller.get_viewport())
                });
                format!(
                    "viewport initialized {initialized} · {}",
                    format_viewport(&viewport)
                )
            }
            ProbeKind::Intersect => {
                let id = self
                    .selected_node()
                    .map_or_else(|| "branch".to_owned(), |node| node.id);
                let ids: Vec<String> = self
                    .controller
                    .with(|controller| controller.get_intersecting_nodes(id.clone(), None))
                    .into_iter()
                    .map(|node| node.id)
                    .collect();
                format!(
                    "intersect {id}: {}",
                    if ids.is_empty() {
                        "none".to_owned()
                    } else {
                        ids.join(",")
                    }
                )
            }
            ProbeKind::IntersectRect => {
                let ids: Vec<String> = self
                    .controller
                    .with(|controller| controller.get_intersecting_nodes_in(probe_rect, None))
                    .into_iter()
                    .map(|node| node.id)
                    .collect();
                format!(
                    "intersectRect {}×{}: {}",
                    probe_rect.width,
                    probe_rect.height,
                    if ids.is_empty() {
                        "none".to_owned()
                    } else {
                        ids.join(",")
                    }
                )
            }
            ProbeKind::NodeIntersect => {
                let id = self
                    .selected_node()
                    .map_or_else(|| "branch".to_owned(), |node| node.id);
                let intersecting = self.controller.with(|controller| {
                    controller.is_node_intersecting(id.clone(), probe_rect, None)
                });
                format!("nodeIntersect {id}: {intersecting}")
            }
            ProbeKind::EdgeId => {
                let connection = Connection {
                    source: "start".to_owned(),
                    source_handle: None,
                    target: "filter".to_owned(),
                    target_handle: None,
                };
                let controller_id = self
                    .controller
                    .with(|controller| controller.edge_id(connection.clone()));
                let geometry_id = Geometry::edge_id(connection);
                format!("edgeId controller {controller_id} · geometry {geometry_id}")
            }
            ProbeKind::Zoom => {
                let zoom = self.controller.with(Controller::get_zoom);
                format!("zoom {zoom:.2}×")
            }
            ProbeKind::FlowToScreen => {
                let center = self.canvas_center();
                let point =
                    Geometry::flow_to_screen(self.viewport.get_untracked(), center.x, center.y);
                format!(
                    "flowToScreen center → {},{}",
                    point.x.round(),
                    point.y.round()
                )
            }
            ProbeKind::ZoomAround => {
                let size = self.effective_canvas_size();
                let zoom = f64::min(2.5, self.controller.with(Controller::get_zoom) * 1.1);
                let result = Geometry::zoom_around_point(
                    self.viewport.get_untracked(),
                    size.width / 2.0,
                    size.height / 2.0,
                    zoom,
                    Some(0.2),
                    Some(2.5),
                );
                format!(
                    "zoomAround → x {}, y {}, {:.2}×",
                    result.x.round(),
                    result.y.round(),
                    result.zoom
                )
            }
            ProbeKind::GeomEdge => {
                let connection = Connection {
                    source: "start".to_owned(),
                    source_handle: None,
                    target: "done".to_owned(),
                    target_handle: None,
                };
                let edges = self.get_edges();
                let before = edges.len();
                let added_id = Geometry::edge_id(connection.clone());
                let result = Geometry::add_edge(connection, edges);
                let added = result.len() > before && result.iter().any(|edge| edge.id == added_id);
                format!("geomEdge length {} · added {added}", result.len())
            }
            ProbeKind::GeomReconnect => {
                let edges = self.get_edges();
                match edges.first().cloned() {
                    None => "geomReconnect: no edges".to_owned(),
                    Some(first) => {
                        let connection = Connection {
                            source: "start".to_owned(),
                            source_handle: None,
                            target: "filter".to_owned(),
                            target_handle: None,
                        };
                        let result = Geometry::reconnect_edge(
                            first,
                            connection,
                            edges,
                            ReconnectOptions::default(),
                        );
                        let first_id = result.first().map_or("none", |edge| edge.id.as_str());
                        let reconnected = result.last().map_or("none", |edge| edge.id.as_str());
                        format!(
                            "geomReconnect first {first_id} · length {} · reconnected {reconnected}",
                            result.len()
                        )
                    }
                }
            }
            ProbeKind::Geometry => {
                let size = self.effective_canvas_size();
                let point = Geometry::screen_to_flow(
                    self.viewport.get_untracked(),
                    size.width / 2.0,
                    size.height / 2.0,
                );
                format!(
                    "screenToFlow center → {},{}",
                    point.x.round(),
                    point.y.round()
                )
            }
        };

        self.probe_text.set(text);
    }

    /// Zooms the controller's viewport in one step around the view center.
    pub(crate) fn zoom_in_viewport(&self) {
        self.note_viewport_gesture();
        self.mutate(|controller| controller.zoom_in());
    }

    /// Zooms the controller's viewport out one step around the view center.
    pub(crate) fn zoom_out_viewport(&self) {
        self.note_viewport_gesture();
        self.mutate(|controller| controller.zoom_out());
    }

    /// Zooms the controller's viewport to 1.5× around the view center.
    pub(crate) fn zoom_to_viewport(&self) {
        self.note_viewport_gesture();
        self.mutate(|controller| controller.zoom_to(1.5));
    }

    /// Centers the view on the selected node's box (the start node when
    /// nothing is selected).
    pub(crate) fn center_view_selection(&self) {
        self.note_viewport_gesture();

        let node = self.selected_node().or_else(|| self.node_by_id("start"));
        let width = node.as_ref().and_then(|node| node.width).unwrap_or(150.0);
        let height = node.as_ref().and_then(|node| node.height).unwrap_or(56.0);
        let center_x = node.as_ref().map_or(0.0, |node| node.x) + width / 2.0;
        let center_y = node.as_ref().map_or(0.0, |node| node.y) + height / 2.0;
        let zoom = self.controller.with(Controller::get_zoom);

        self.mutate(|controller| controller.set_center(center_x, center_y, Some(zoom)));
    }

    /// Fits the fixed 1200×700 flow rect into the view.
    pub(crate) fn fit_bounds_view(&self) {
        self.note_viewport_gesture();
        self.mutate(|controller| {
            controller.fit_bounds(
                Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 1200.0,
                    height: 700.0,
                },
                None,
            );
        });
    }

    /// Reports the effective canvas size to the controller and shows
    /// whether it took.
    pub(crate) fn report_view_size(&self) {
        let size = self.effective_canvas_size();

        self.mutate(|controller| controller.set_view_size(size.width, size.height));
        let initialized = self
            .controller
            .with(|controller| controller.viewport_initialized());
        self.probe_text.set(format!(
            "view size {}×{} · initialized {initialized}",
            size.width, size.height
        ));
    }

    /// Exercises the batched `update_nodes` path. A label patch writes the
    /// node's `label` data key, so patching each label back onto itself
    /// keeps every other field (and the picture) unchanged while the batch
    /// still lands in one notification.
    pub(crate) fn batch_update_nodes(&self) {
        let start_label = self
            .node_by_id("start")
            .and_then(|node| node.label)
            .unwrap_or_else(|| "Webhook".to_owned());
        let filter_label = self
            .node_by_id("filter")
            .and_then(|node| node.label)
            .unwrap_or_else(|| "Rate limit".to_owned());

        self.mutate(|controller| {
            controller.update_nodes(vec![
                ControllerNodeUpdate {
                    id: "start".to_owned(),
                    patch: ControllerNodePatch {
                        label: PatchField::Set(start_label),
                        ..Default::default()
                    },
                },
                ControllerNodeUpdate {
                    id: "filter".to_owned(),
                    patch: ControllerNodePatch {
                        label: PatchField::Set(filter_label),
                        ..Default::default()
                    },
                },
            ]);
        });
        self.probe_text.set("updateNodes 2".to_owned());
    }

    /// Exercises the batched `update_edges` path. Each patch rewrites the
    /// edge's current selection flag, so the batch changes nothing visually
    /// whichever edge the user has selected, but still goes through
    /// `update_edges` once.
    pub(crate) fn batch_update_edges(&self) {
        let notify_selected = self
            .get_edge("notify-merge")
            .is_some_and(|edge| edge.selected);
        let ticket_selected = self
            .get_edge("ticket-merge")
            .is_some_and(|edge| edge.selected);

        self.mutate(|controller| {
            controller.update_edges(vec![
                ControllerEdgeUpdate {
                    id: "notify-merge".to_owned(),
                    patch: ControllerEdgePatch {
                        selected: PatchField::Set(notify_selected),
                        ..Default::default()
                    },
                },
                ControllerEdgeUpdate {
                    id: "ticket-merge".to_owned(),
                    patch: ControllerEdgePatch {
                        selected: PatchField::Set(ticket_selected),
                        ..Default::default()
                    },
                },
            ]);
        });
        self.probe_text.set("updateEdges 2".to_owned());
    }

    /// Merges a probe key into the selected edge's data (`notify-merge`
    /// when none is selected).
    pub(crate) fn patch_selected_edge_data(&self) {
        let id = self
            .selected_edge()
            .map_or_else(|| "notify-merge".to_owned(), |edge| edge.id);
        let data = json_object(&[("probe", JsonValue::from("edge data"))]);

        self.mutate(|controller| controller.update_edge_data(id.clone(), data, None));
        self.probe_text.set(format!("updateEdgeData {id} · probe"));
    }

    /// Toggles a third node (and its edge) in the props-only demo graph.
    pub(crate) fn toggle_prop_node(&self) {
        let mut nodes = self.prop_nodes.get_untracked();

        if nodes.iter().any(|node| node.id == "prop-c") {
            nodes.retain(|node| node.id != "prop-c");
            self.prop_nodes.set(nodes);

            let mut edges = self.prop_edges.get_untracked();
            edges.retain(|edge| edge.id != "prop-bc");
            self.prop_edges.set(edges);
            return;
        }

        let mut node = NodeRender::new("prop-c", 12.0, 152.0, "Props C");
        node.width = Some(132.0);
        node.height = Some(44.0);
        nodes.push(node);
        self.prop_nodes.set(nodes);

        let mut edges = self.prop_edges.get_untracked();
        edges.push(EdgeRender {
            id: "prop-bc".to_owned(),
            source: "prop-b".to_owned(),
            target: "prop-c".to_owned(),
            data: JsonValue::Null,
            ..EdgeRender::default()
        });
        self.prop_edges.set(edges);
    }

    /// Spreads the five edge routes across the graph.
    pub(crate) fn spread_edge_routes(&self) {
        let order = [
            EdgeKind::Bezier,
            EdgeKind::Straight,
            EdgeKind::Step,
            EdgeKind::SmoothStep,
            EdgeKind::SimpleBezier,
        ];
        let edges: Vec<ControllerEdge> = self
            .get_edges()
            .into_iter()
            .enumerate()
            .map(|(index, mut edge)| {
                edge.kind = Some(order[index % order.len()]);
                edge
            })
            .collect();

        self.mutate(|controller| controller.set_edges(edges));
        record_event(EventCategory::App, "spread routes", "all five");
    }

    /// Adds a group with one child inside its extent, centered on the canvas.
    pub(crate) fn seed_subflow(&self) {
        let at = self.canvas_center();
        let group_id = self.new_node_id(NodeKind::Group);
        let child_id = self.new_node_id(NodeKind::Action);

        let group = controller_node(
            group_id.clone(),
            (at.x - 130.0).round(),
            (at.y - 70.0).round(),
            Some(260.0),
            Some(140.0),
            "New group",
            true,
            StudioNodeData {
                studio_kind: Some(NodeKind::Group),
                note: Some("subflow container".to_owned()),
                ..StudioNodeData::default()
            }
            .encode(),
        );

        let mut child = controller_node(
            child_id.clone(),
            24.0,
            40.0,
            Some(fitted_node_width("Inside", "child node")),
            Some(44.0),
            "Inside",
            false,
            StudioNodeData {
                studio_kind: Some(NodeKind::Action),
                note: Some("child node".to_owned()),
                ..StudioNodeData::default()
            }
            .encode(),
        );
        child.parent_id = Some(group_id.clone());
        child.extent = Some(NodeExtent::Parent);
        child.expand_parent = true;

        self.deselect_all();
        self.mutate(|controller| {
            controller.add_nodes(vec![group]);
            controller.add_nodes(vec![child]);
        });
        record_event(
            EventCategory::App,
            "add subflow",
            &format!("{group_id} + {child_id}"),
        );
    }

    /// Places one node of every palette kind around the canvas center.
    pub(crate) fn add_all_kinds(&self) {
        let at = self.canvas_center();
        let kinds: Vec<NodeKind> = crate::catalog::NODE_KINDS
            .iter()
            .filter(|spec| spec.kind != NodeKind::Group)
            .map(|spec| spec.kind)
            .collect();

        for (index, kind) in kinds.iter().enumerate() {
            self.add_node(
                *kind,
                Some(Point {
                    x: at.x + ((index % 3) as f64 - 1.0) * 190.0,
                    y: at.y + ((index / 3) as f64 - 0.5) * 120.0,
                }),
            );
        }

        record_event(
            EventCategory::App,
            "add kinds",
            &format!("{} kinds", kinds.len()),
        );
    }

    /// Adds two nodes joined by four labelled straight edges and turns on
    /// Hide collision, so the Canvas tab can compare Off, Hide and Dodge: all
    /// four labels share one midpoint, Hide spreads three along the route and
    /// drops the rest, and Dodge also offsets the extras beside it. Kept in
    /// the Demos tab so the seeded workflow graph stays clean.
    pub(crate) fn crowded_labels(&self) {
        let at = self.canvas_center();
        let bottom = self
            .get_nodes()
            .iter()
            .map(|node| node.y + node.height.unwrap_or(56.0))
            .fold(0.0_f64, f64::max);
        let left_id = self.new_node_id(NodeKind::Action);
        let right_id = self.new_node_id(NodeKind::Action);
        let y = (bottom + 120.0).round();
        let node = |id: &str, x: f64, label: &str| {
            controller_node(
                id.to_owned(),
                x.round(),
                y,
                Some(150.0),
                Some(44.0),
                label.to_owned(),
                false,
                StudioNodeData {
                    studio_kind: Some(NodeKind::Action),
                    note: Some("crowded label demo".to_owned()),
                    ..StudioNodeData::default()
                }
                .encode(),
            )
        };
        let labels = ["priority", "primary", "fallback", "overflow"];
        let edges: Vec<ControllerEdge> = labels
            .iter()
            .enumerate()
            .map(|(index, label)| ControllerEdge {
                id: format!("{left_id}-{right_id}-{}", index + 1),
                source: left_id.clone(),
                target: right_id.clone(),
                label: Some((*label).to_owned()),
                kind: Some(EdgeKind::Straight),
                ..ControllerEdge::default()
            })
            .collect();
        let left = node(&left_id, at.x - 330.0, "Source");
        let right = node(&right_id, at.x + 330.0, "Target");

        self.deselect_all();
        self.mutate(|controller| {
            controller.add_nodes(vec![left, right]);
            controller.add_edges(edges);
        });
        self.label_collision.set(Some(LabelCollision::Hide));
        self.fit_graph();
        record_event(EventCategory::App, "crowded labels", "4 labels");
    }

    /// Adds a demo edge with the registered `wire` edge type.
    pub(crate) fn add_wire_edge(&self) {
        let before = self.get_edges();
        let after = Geometry::add_edge_with_defaults(
            Connection {
                source: "branch".to_owned(),
                source_handle: Some("yes".to_owned()),
                target: "done".to_owned(),
                target_handle: Some("in".to_owned()),
            },
            before.clone(),
            DefaultEdgeOptions {
                kind: Some(EdgeKind::Bezier),
                ..DefaultEdgeOptions::default()
            },
        );

        if after.len() == before.len() {
            record_event(EventCategory::App, "wire edge", "already exists");
            return;
        }

        let added_id = after
            .last()
            .map_or_else(String::new, |edge| edge.id.clone());
        let edges: Vec<ControllerEdge> = after
            .into_iter()
            .map(|mut edge| {
                if edge.id == added_id {
                    edge.edge_type = Some("wire".to_owned());
                    edge.label = Some("wire tag".to_owned());
                }
                edge
            })
            .collect();

        self.mutate(|controller| controller.set_edges(edges));
        record_event(EventCategory::App, "wire edge", &added_id);
    }

    // -- Theme ---------------------------------------------------------------

    /// The current compact tuning, as the theme applier reads it.
    pub(crate) fn theme_tuning(&self) -> ThemeTuning {
        ThemeTuning {
            radius: self.theme_radius.get_untracked().to_string(),
            edge_width: self.theme_edge_width.get_untracked().to_string(),
            grid_gap: self.theme_grid_gap.get_untracked().to_string(),
        }
    }

    /// Chooses a theme preset and applies it at runtime.
    pub(crate) fn choose_theme(&self, name: ThemeName) {
        self.theme_name.set(name);
        apply_theme(name, self.theme_tuning());
        record_event(EventCategory::App, "theme", name.as_str());
    }

    /// Which compact tuning part a Theme-pane select writes.
    pub(crate) fn tune_theme(&self, part: ThemePart, value: &str) {
        match part {
            ThemePart::Radius => self.theme_radius.set(SharedString::from(value.to_owned())),
            ThemePart::Edge => self
                .theme_edge_width
                .set(SharedString::from(value.to_owned())),
            ThemePart::Gap => self
                .theme_grid_gap
                .set(SharedString::from(value.to_owned())),
        }
        apply_theme(self.theme_name.get_untracked(), self.theme_tuning());
    }
}

/// Which compact tuning part a Theme-pane select writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ThemePart {
    /// The corner radius.
    Radius,
    /// The edge width.
    Edge,
    /// The grid gap.
    Gap,
}

/// The closed-arrow marker the studio's own connections carry.
fn closed_arrow() -> EdgeMarker {
    EdgeMarker {
        kind: MarkerType::ArrowClosed,
        color: None,
        width: None,
        height: None,
        stroke_width: None,
    }
}

/// A JSON object from key/value pairs (the run simulator's data merges).
pub(crate) fn json_object(pairs: &[(&str, JsonValue)]) -> JsonValue {
    let mut value = JsonValue::Object(Default::default());

    if let Some(object) = value.as_object_mut() {
        for (key, item) in pairs {
            object.insert((*key).to_owned(), item.clone());
        }
    }

    value
}

/// `base` object with `patch`'s keys written over it (a non-object base
/// reads as empty, as the TSX seed of `{}` did).
fn merge_json_objects(base: &JsonValue, patch: &JsonValue) -> JsonValue {
    let mut value = match base {
        JsonValue::Object(object) => JsonValue::Object(object.clone()),
        _ => JsonValue::Object(Default::default()),
    };

    if let (Some(target), Some(source)) = (value.as_object_mut(), patch.as_object()) {
        for (key, item) in source {
            target.insert(key.clone(), item.clone());
        }
    }

    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::kind_spec;

    #[test]
    fn fitted_widths_stay_in_bounds_and_grow_with_text() {
        assert_eq!(fitted_node_width("", ""), NODE_MIN_WIDTH);
        assert!(fitted_node_width("Webhook", "POST /hooks/orders") > NODE_MIN_WIDTH);
        assert_eq!(fitted_node_width(&"x".repeat(200), ""), NODE_MAX_WIDTH);
    }

    #[test]
    fn the_seed_has_the_studio_shape() {
        let nodes = seed_nodes();
        let edges = seed_edges();

        assert_eq!(nodes.len(), 15);
        assert_eq!(edges.len(), 14);
        assert!(nodes.iter().any(|node| node.id == "start"));
        assert!(
            nodes
                .iter()
                .any(|node| node.parent_id.as_deref() == Some("group-1"))
        );
        assert!(
            kind_spec(NodeKind::Trigger).label == "Trigger",
            "unknown kinds fall back through the caller, known ones resolve"
        );
    }

    #[test]
    fn viewport_formatting_avoids_negative_zero() {
        let viewport = Viewport {
            x: -0.2,
            y: 12.4,
            zoom: 1.0,
        };
        assert_eq!(format_viewport(&viewport), "x 0 · y 12 · 1.00×");
    }
}
