//! `NshFlowView`: one canvas component used from TSX and Rust.
//!
//! Two layers share the same animated pan and zoom values: a canvas paints
//! the edges, and a view layer holds the nodes and their handles. Because
//! both read the same values, an edge stays on its handles at any zoom or
//! translation with no JavaScript per frame.
//!
//! Input follows the reference implementation: dragging pans natively
//! (`pan_values`), a wheel zooms around the pointer, and a pinch zooms around
//! the pointer before it settles around the viewport center. A drag that
//! starts on a draggable node moves the node box natively and commits its
//! flow position through the controller when the gesture ends.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use nsh_base::theme;
use nsh_core::JsonValue;
use nsh_core::WheelDelta;
use nsh_core::element::{CanvasArg, Color as Ink, EdgeInsets};
use nsh_core::prelude::*;

use crate::bridge::{
    AriaLabelConfig, BeforeDelete, BeforeDeleteInner, ConnectEndEvent, ConnectionLineKind,
    ConnectionLineRender, ConnectionLineStyle, ConnectionRule, ControllerEdge, ControllerNode,
    DefaultEdgeOptions, DeleteEvent, DeleteSet, EdgeMarker, EdgeRender, ErrorHandler,
    ErrorHandlerInner, Extent, FALLBACK_NODE_SIZE, FitViewOptions, FlowError, KeySpec, MarkerType,
    MoveEvent, NodeDragEvent, NodeRender, NodeResizeEvent, PanOnScrollMode, PaneEvent,
    PanelPosition, SelectionEvent, SelectionMode, ZIndexMode, flow_side, node_bounds,
};
use crate::components::background::BackgroundSpec;
use crate::components::connect::{
    ActiveConnection, ConnectionContext, DEFAULT_RECONNECT_RADIUS, HandleRegistry,
};
use crate::components::resizer::ResizeSpec;
use crate::components::tokens;
use crate::components::types::{EdgeTypeSpec, NodeTypeSpec};
use crate::controller::{Controller, ControllerHandle};
use crate::core::changes::{EdgeChangeset, EdgePatch, NodeChangeset, NodePatch};
use crate::core::edges::{
    EdgeEndpoint, FlowPosition, PathKind, PathOptions, RoutedPath, marker_triangle, routed_path,
};
use crate::core::elements::{Edge, Node, NodeExtent, Size};
use crate::core::graph::{
    IntersectionMode, get_bounds_of_rects, get_overlapping_area, is_node_intersecting,
};
use crate::core::hit::{HandleKind, RegisteredHandle, handle_anchor};
use crate::core::select::{EdgeHit, distance_to_edge};
use crate::core::subflows::{Placement, absolute_boxes};
use crate::core::viewport::{
    DEFAULT_AUTO_PAN_SPEED, DEFAULT_MAX_ZOOM, DEFAULT_MIN_ZOOM, Point, Rect, Viewport, ZoomRange,
};

mod a11y;
mod changes;
mod delete;
mod drag;
mod emit;
mod focus;
mod hit;
mod input;
mod paint;
mod payload;
mod placement;
mod selection;
mod viewport_ops;

mod view;

use drag::payload_position;
use emit::deferred_seq;
use input::{DEFAULT_SELECTION_KEY, input_gate};
use payload::{render_controller_node, selected_node_ids};
use placement::{EdgePaint, placed_size};

/// The reference implementation's default snap grid, in flow points.
const DEFAULT_SNAP_GRID: Point = Point { x: 15.0, y: 15.0 };

/// How long a controller-originated viewport change animates, in ms.
const VIEWPORT_ANIMATION_MS: f32 = 180.0;

/// The easing of an animated viewport change: fast start, slow end.
const VIEWPORT_EASING: Easing = Easing::Curve(Curve::Cubic, EaseMode::Out);

/// How long a wheel burst stays open after its last event, in ms.
const WHEEL_END_DEBOUNCE: Duration = Duration::from_millis(150);

/// The reference's wheel-delta normalization for line-mode events, in points
/// per line.
const WHEEL_LINE_POINTS: f64 = 20.0;

/// How near a press must be to a painted edge to select it, in points.
const DEFAULT_EDGE_INTERACTION_WIDTH: f64 = 20.0;

/// The dash pattern of the selection marquee's border, in points.
/// The marquee's dotted border: one point of ink, two of gap.
const SELECTION_DASH: Points = Points(1.0);
const SELECTION_GAP: Points = Points(2.0);

/// The in-progress line's dash and gap when `dashed` is on, in flow points.
const CONNECTION_DASH: Points = Points(6.0);
const CONNECTION_GAP: Points = Points(4.0);

/// Width of an open marker's arms, in screen points.
const MARKER_ARM_WIDTH: f32 = 2.0_f32;

/// Dash pattern of an animated edge, in flow points.
const ANIMATED_DASH: Points = Points(6.0);
const ANIMATED_DASH_GAP: Points = Points(4.0);

/// How far one dash tick moves the pattern, and its wrap length.
const ANIMATED_DASH_SHIFT: f64 = 1.0;
const ANIMATED_DASH_PERIOD: f64 = 10.0;

/// How often an animated edge advances its dash phase.
const ANIMATED_DASH_STEP_MS: u64 = 50;

/// Fraction of the live pointer offset used for the in-progress line's control
/// points. Animation arithmetic has no square root; committed edges use the
/// exact reference curvature instead.
const CONNECTION_CURVATURE_FRACTION: f32 = 0.25_f32;

/// How opaque the selection marquee's fill is, as a fraction of the theme's
/// primary color.
const SELECTION_FILL_OPACITY: f32 = 0.12;

/// The key that deletes the selection unless an app overrides it.
const DEFAULT_DELETE_KEY: &str = "Backspace";

/// The props of [`NshFlowView`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct NshFlowViewProps {
    /// The controller that owns the graph. When present it is the source of
    /// truth: the view mirrors its nodes, edges and viewport, reports its
    /// layout size, and writes gestures and fits back through it.
    pub controller: Prop<Option<ControllerHandle>>,

    /// The nodes to draw when no controller is given; empty when left out.
    #[prop(default)]
    pub nodes: Prop<Vec<NodeRender>>,

    /// The edges to draw when no controller is given; empty when left out.
    #[prop(default)]
    pub edges: Prop<Vec<EdgeRender>>,

    /// The viewport to show when no controller is given. Changing it moves
    /// both layers; gestures report their result through `onViewportChange`.
    pub viewport: Prop<Option<Viewport>>,

    /// Nodes an uncontrolled canvas starts with. Ignored when `nodes` is
    /// non-empty or a controller is given; the canvas then owns the list.
    #[prop(default)]
    pub default_nodes: Prop<Vec<NodeRender>>,

    /// Edges an uncontrolled canvas starts with. Ignored when `edges` is
    /// non-empty or a controller is given.
    #[prop(default)]
    pub default_edges: Prop<Vec<EdgeRender>>,

    /// The viewport an uncontrolled canvas starts with, when `viewport` names
    /// none. Read once at mount.
    pub default_viewport: Prop<Option<Viewport>>,

    /// Smallest zoom a gesture may reach. Read once at mount; an invalid
    /// range (min above max, non-finite) falls back to the default 0.5–2.
    pub min_zoom: Prop<Option<f64>>,

    /// Largest zoom a gesture may reach. Read once at mount; an invalid
    /// range falls back to the default 0.5–2.
    pub max_zoom: Prop<Option<f64>>,

    /// Fits the nodes into the view once, on the first layout with content.
    #[prop(default)]
    pub fit_view: Prop<bool>,

    /// Padding, zoom bounds and hidden-node handling for that fit.
    pub fit_view_options: Prop<Option<FitViewOptions>>,

    /// Whether the wheel pans the view instead of zooming it (default: false).
    ///
    /// A Control-wheel still zooms: macOS reports a trackpad pinch as
    /// Control-wheel on some platforms, and it stays a pinch here.
    #[prop(default)]
    pub pan_on_scroll: Prop<bool>,

    /// Which axes the wheel pans on when `pan_on_scroll` is on (default:
    /// both).
    #[prop(default)]
    pub pan_on_scroll_mode: Prop<PanOnScrollMode>,

    /// How far a wheel pans per unit of its delta, when `pan_on_scroll` is on
    /// (default: 1).
    #[prop(default = 1.0)]
    pub pan_on_scroll_speed: Prop<f64>,

    /// Whether the wheel zooms the view (default: true).
    #[prop(default = true)]
    pub zoom_on_scroll: Prop<bool>,

    /// Whether a touchpad pinch zooms the view (default: true).
    #[prop(default = true)]
    pub zoom_on_pinch: Prop<bool>,

    /// Whether a double press zooms the view around the pointer (default:
    /// true).
    #[prop(default = true)]
    pub zoom_on_double_click: Prop<bool>,

    /// Whether the canvas accepts pointer and gesture input (default: true).
    ///
    /// Locking (false) turns off pan, wheel and pinch zoom, box selection,
    /// selection presses and node drags. The delete key, keyboard focus, and
    /// the app's own controller writes stay active.
    #[prop(default = true)]
    pub interactive: Prop<bool>,

    /// Whether a background drag pans the view (default: true).
    ///
    /// The platform has no portable right-button drag, so this is one switch
    /// for the primary button; a right press reports
    /// [`NshFlowViewEvent::PaneContextMenu`] instead of panning.
    #[prop(default = true)]
    pub pan_on_drag: Prop<bool>,

    /// The flow-space extent the visible view stays inside, as a rectangle or
    /// two corners; absent means no limit.
    ///
    /// The controller's own configured extent, when it has one, constrains
    /// the same writes first, so both apply and the tighter result wins.
    pub translate_extent: Prop<Option<Extent>>,

    /// Whether nodes and edges outside the visible flow rectangle are left
    /// out of the view (default: false).
    ///
    /// The set refreshes when the viewport and nodes commit, never per frame:
    /// a native gesture moves the layers without rebuilding them, and the
    /// visible set follows the committed viewport.
    #[prop(default)]
    pub only_render_visible_elements: Prop<bool>,

    /// Whether controller-originated viewport changes animate (default:
    /// true). Gesture writes stay direct, and reduced motion is handled by
    /// the animated system.
    #[prop(default = true)]
    pub animate_viewport: Prop<bool>,

    /// Whether presses on nodes may drag them. A node's own `draggable`
    /// override wins over this global switch.
    #[prop(default = true)]
    pub nodes_draggable: Prop<bool>,

    /// Whether handles may start connections (default: true). A node's own
    /// `connectable` override wins over this global switch.
    #[prop(default = true)]
    pub nodes_connectable: Prop<bool>,

    /// Whether pressing an unselected node selects it before dragging it.
    #[prop(default = true)]
    pub select_nodes_on_drag: Prop<bool>,

    /// Whether a committed drag rounds both coordinates to `snap_grid`.
    #[prop(default)]
    pub snap_to_grid: Prop<bool>,

    /// The grid a committed node position snaps to; 15 × 15 when unset.
    pub snap_grid: Prop<Option<Point>>,

    /// The flow-space rectangle every dragged node box stays inside.
    ///
    /// The whole node box is clamped: a node stops when its right or bottom
    /// edge reaches the extent's right or bottom edge. The extent is a
    /// rectangle or two corners. A node with a parent is also clamped inside
    /// the parent's box.
    pub node_extent: Prop<Option<Extent>>,

    /// The fraction of a node's own size its `x` and `y` refer to; `{ x: 0,
    /// y: 0 }` (the top-left corner) when unset. A node's own `origin`
    /// overrides it. Read once at mount, like the canvas's zoom limits.
    pub node_origin: Prop<Option<Point>>,

    /// Whether a node drag near the canvas edge pans the view (default:
    /// true).
    ///
    /// The pointer pans the view while it rests within 40 points of an edge,
    /// and the drag keeps the node under the pointer. The pan commits with
    /// the drag, inside `translate_extent`.
    #[prop(default = true)]
    pub auto_pan_on_node_drag: Prop<bool>,

    /// Whether a connection gesture near the canvas edge pans the view
    /// (default: true).
    #[prop(default = true)]
    pub auto_pan_on_connect: Prop<bool>,

    /// Whether a selection box near the canvas edge pans the view (default:
    /// true).
    #[prop(default = true)]
    pub auto_pan_on_selection: Prop<bool>,

    /// The auto-pan speed in screen points per frame; 15 when unset.
    pub auto_pan_speed: Prop<Option<f64>>,

    /// Whether gestures track the pointer live (default: true).
    ///
    /// Turning it off keeps every gesture's commit, its events, and its
    /// native follow, and stops the auto-pan loop and the live connection
    /// target resolution.
    #[prop(default = true)]
    pub live_tracking: Prop<bool>,

    /// The rule every connection on the canvas must pass (default: strict
    /// pairing, no cap, no cycle).
    pub connection_rule: Prop<Option<ConnectionRule>>,

    /// How the in-progress connection line is drawn (default: bezier).
    #[prop(default)]
    pub connection_line_kind: Prop<ConnectionLineKind>,

    /// Defaults every edge falls back to when it sets no `kind`,
    /// `path_options`, or marker itself. Absent leaves the built-in bezier
    /// route and no markers.
    pub default_edge_options: Prop<Option<DefaultEdgeOptions>>,

    /// The ink for markers without their own color; the `border` role when
    /// absent.
    pub default_marker_color: Prop<Option<String>>,

    /// The in-progress line's ink, width and dash pattern; absent keeps the
    /// `primary` 2-point solid line.
    pub connection_line_style: Prop<Option<ConnectionLineStyle>>,

    /// An app renderer for the in-progress line layer. When present the
    /// built-in line and end dot are not drawn; the renderer draws in flow
    /// coordinates inside the canvas transform.
    pub connection_line_component: Prop<Option<Renderer<ConnectionLineRender>>>,

    /// Tailwind classes for the custom connection line's container.
    pub connection_line_container_class: Prop<Option<String>>,

    /// The hit radius around a target handle in points (default: 20).
    pub connection_radius: Prop<Option<f64>>,

    /// Whether pressing a source handle and then another handle connects
    /// them, without a drag (default: false).
    #[prop(default)]
    pub connect_on_click: Prop<bool>,

    /// Whether pressing a selected edge's endpoints may drag them to another
    /// handle (default: true).
    #[prop(default = true)]
    pub edges_reconnectable: Prop<bool>,

    /// The hit radius around a reconnect endpoint in points (default: 10).
    pub reconnect_radius: Prop<Option<f64>>,

    /// Whether a background drag selects a box of nodes instead of panning
    /// the view (default: false).
    ///
    /// While it is on, a background drag that starts on the pane draws the
    /// selection marquee, and viewport panning stays available through the
    /// wheel and `panOnScroll`. A drag that starts on a node that does not
    /// drag still pans the view. Toggles take effect without remounting.
    #[prop(default)]
    pub selection_on_drag: Prop<bool>,

    /// The key that turns a background drag into a box selection while it is
    /// held at the press (default: `"Shift"`). `None` turns the key off.
    #[prop(default = Some(KeySpec::single(DEFAULT_SELECTION_KEY)))]
    pub selection_key_code: Prop<Option<KeySpec>>,

    /// The modifier that toggles membership instead of replacing it (default:
    /// Meta on Apple platforms, Control elsewhere; an empty string disables
    /// it). It applies to node and edge presses and to box selection.
    pub multi_selection_key_code: Prop<Option<KeySpec>>,

    /// When set, the wheel only zooms while this modifier is held. Unset
    /// leaves zooming always available.
    pub zoom_activation_key_code: Prop<Option<KeySpec>>,

    /// When set, the wheel only pans while this modifier is held. Unset
    /// leaves panning always available.
    pub pan_activation_key_code: Prop<Option<KeySpec>>,

    /// Whether nodes are focusable stops for the keyboard and assistive
    /// technologies (default: true).
    #[prop(default = true)]
    pub nodes_focusable: Prop<bool>,

    /// Whether edges are focusable stops for the keyboard and assistive
    /// technologies (default: true).
    #[prop(default = true)]
    pub edges_focusable: Prop<bool>,

    /// Whether the canvas keeps keyboard accessibility off: no focus stops,
    /// no arrow navigation, and no announcements (default: false).
    ///
    /// The name follows the reference's prop; the negative spelling is the
    /// API contract, not a local convention (the delete key stays active).
    #[prop(default)]
    pub disable_keyboard_a11y: Prop<bool>,

    /// Whether focusing a node that lies outside the view pans it in
    /// (default: true).
    #[prop(default = true)]
    pub auto_pan_on_node_focus: Prop<bool>,

    /// The strings assistive technologies read. Absent fields keep their
    /// English defaults.
    pub aria_label_config: Prop<Option<AriaLabelConfig>>,

    /// Whether the canvas shows its default `nsh-flow` attribution (default:
    /// true). Turn it off to place a custom [`NshFlowAttribution`](crate::NshFlowAttribution)
    /// child instead.
    ///
    /// The default mark sits bottom-right, behind a default
    /// [`NshFlowMiniMap`](crate::NshFlowMiniMap) there: move one of them when both show.
    #[prop(default = true)]
    pub attribution: Prop<bool>,

    /// The corner or edge the built-in attribution sits in; bottom-right when
    /// unset.
    pub attribution_position: Prop<Option<PanelPosition>>,

    /// Receives development diagnostics, once per case and kind: an unknown
    /// node or edge type, or a parent extent on a parentless node.
    pub on_error: Prop<Option<ErrorHandler>>,

    /// How a box selection counts a node (default: partial).
    #[prop(default)]
    pub selection_mode: Prop<SelectionMode>,

    /// Whether presses may change the selection (default: true).
    ///
    /// It gates every selection interaction: node and edge presses, the pane's
    /// clearing press, box selection, and the delete key. An app-driven
    /// selection change through the controller still reports
    /// `onSelectionChange`.
    #[prop(default = true)]
    pub elements_selectable: Prop<bool>,

    /// Whether selected nodes draw above the others (default: true).
    #[prop(default = true)]
    pub elevate_nodes_on_select: Prop<bool>,

    /// How node and edge paint order is computed: `auto`, `basic` (default),
    /// or `manual`.
    #[prop(default)]
    pub z_index_mode: Prop<ZIndexMode>,

    /// Whether selected edges paint above the others (default: true).
    #[prop(default = true)]
    pub elevate_edges_on_select: Prop<bool>,

    /// The key that deletes the selected nodes and edges (default:
    /// `"Backspace"`; `"Delete"` is accepted too). `None` turns the key off.
    #[prop(default = Some(KeySpec::single(DEFAULT_DELETE_KEY)))]
    pub delete_key_code: Prop<Option<KeySpec>>,

    /// A guard asked before the delete key removes the selection; absent
    /// allows every delete. A JSX app returns `false` to veto; a Rust host
    /// uses [`BeforeDelete::native`].
    pub before_delete: Prop<Option<BeforeDelete>>,

    /// How near a press must land to a painted edge to select it, in points
    /// (default: 20).
    pub edge_interaction_width: Prop<Option<f64>>,

    /// Content the app draws for each node. Without it the fallback box
    /// shows the node's label.
    pub render_node: Prop<Option<Renderer<NodeRender>>>,

    /// The app's overlay content (controls, a minimap, a panel) above the
    /// canvas.
    pub children: Prop<Children>,
}

/// What [`NshFlowView`] provides to the overlay components it holds.
///
/// A background, controls, minimap or panel reads the canvas through this
/// context instead of a prop: the values are the canvas's own signals and
/// animated transforms, so a gesture moves an overlay the same way it moves
/// the nodes.
#[derive(Clone)]
pub(crate) struct NshFlowViewScope {
    /// The committed viewport.
    pub(crate) viewport: Signal<Viewport>,

    /// The live horizontal translation.
    pub(crate) pan_x: AnimatedValue,

    /// The live vertical translation.
    pub(crate) pan_y: AnimatedValue,

    /// The live zoom.
    pub(crate) zoom: AnimatedValue,

    /// The canvas's size in points.
    pub(crate) size: Signal<(f64, f64)>,

    /// The same nodes placed in flow coordinates: parent positions resolved,
    /// origins applied, expanding parents grown. Painting, routing, hit
    /// testing and culling read this.
    pub(crate) placed: Memo<Vec<NodeRender>>,

    /// The edges the canvas draws.
    pub(crate) edges: Signal<Vec<EdgeRender>>,

    /// The selected node ids.
    pub(crate) selection: Signal<BTreeSet<String>>,

    /// The grids mounted [`NshFlowBackground`](crate::NshFlowBackground)s ask for,
    /// oldest first: the newest wins, so a background that unmounts leaves a
    /// sibling's registration in place.
    pub(crate) background: Signal<Vec<BackgroundSpec>>,

    /// The resize controls the mounted resizers register, oldest first.
    pub(crate) resize: Signal<Vec<Rc<ResizeSpec>>>,

    /// The node kinds the mounted node types register, oldest first: the
    /// newest registration for a kind wins.
    pub(crate) node_types: Signal<Vec<NodeTypeSpec>>,

    /// The edge kinds the mounted edge types register, oldest first.
    pub(crate) edge_types: Signal<Vec<EdgeTypeSpec>>,

    /// Whether the canvas accepts input; the controls' lock toggles it.
    pub(crate) interactive: Signal<bool>,

    /// Whether gestures actually run: the lock and the app's `interactive`
    /// prop together. A lock button reads this, not the lock alone.
    pub(crate) input_enabled: Signal<bool>,

    /// The app's own input switch. A lock control cannot change it, so it
    /// hides itself while the app holds the gate shut.
    pub(crate) input_prop: Prop<bool>,

    /// The accessible strings.
    pub(crate) labels: Signal<AriaStrings>,

    /// The controller, when the canvas has one.
    pub(crate) controller: Option<ControllerHandle>,

    /// Moves the viewport with the canvas's animation and constraints.
    pub(crate) set_viewport: Rc<dyn Fn(Viewport)>,

    /// Fits the nodes into the view.
    pub(crate) fit_view: Rc<dyn Fn()>,

    /// The smallest zoom, read once at mount like the canvas's own limit.
    pub(crate) min_zoom: f64,

    /// The largest zoom, read once at mount like the canvas's own limit.
    pub(crate) max_zoom: f64,
}

/// The events of [`NshFlowView`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Event)]
pub enum NshFlowViewEvent {
    /// The viewport changed because of a pan, a wheel, a pinch, or the
    /// initial fit.
    #[args(viewport)]
    ViewportChange(Viewport),

    /// A background pan, a wheel burst, or a pinch started moving the view.
    #[args(event)]
    MoveStart(MoveEvent),

    /// A background pan, a wheel event, or a pinch moved the view. A drag
    /// reports one per committed step, never per frame.
    #[args(event)]
    Move(MoveEvent),

    /// The move gesture settled, carrying its final viewport.
    #[args(event)]
    MoveEnd(MoveEvent),

    /// A press landed on the pane, away from nodes and handles.
    #[args(event)]
    PanePress(PaneEvent),

    /// A context menu was asked for over the pane.
    #[args(event)]
    PaneContextMenu(PaneEvent),

    /// The wheel moved over the pane.
    #[args(event)]
    PaneScroll(crate::bridge::PaneScrollEvent),

    /// A press landed on a node.
    #[args(event)]
    NodeClick(crate::bridge::NodePointerEvent),

    /// A double press landed on a node.
    #[args(event)]
    NodeDoubleClick(crate::bridge::NodePointerEvent),

    /// A context menu was asked for over a node.
    #[args(event)]
    NodeContextMenu(crate::bridge::NodeContextMenuEvent),

    /// A press landed on an edge.
    #[args(event)]
    EdgeClick(crate::bridge::EdgePointerEvent),

    /// A double press landed on an edge.
    #[args(event)]
    EdgeDoubleClick(crate::bridge::EdgePointerEvent),

    /// A context menu was asked for over an edge.
    #[args(event)]
    EdgeContextMenu(crate::bridge::EdgeContextMenuEvent),

    /// A selection box started.
    #[args(event)]
    SelectionStart(PaneEvent),

    /// A selection box ended.
    #[args(event)]
    SelectionEnd(PaneEvent),

    /// Dragging a multi-node selection started.
    #[args(event)]
    SelectionDragStart(crate::bridge::SelectionDragEvent),

    /// A multi-node drag moved the selection.
    #[args(event)]
    SelectionDrag(crate::bridge::SelectionDragEvent),

    /// Dragging a multi-node selection stopped.
    #[args(event)]
    SelectionDragStop(crate::bridge::SelectionDragEvent),

    /// A context menu was asked for over the selection.
    #[args(event)]
    SelectionContextMenu(crate::bridge::SelectionContextMenuEvent),

    /// A drag gesture started on a draggable node and its drag set.
    #[args(event)]
    NodeDragStart(NodeDragEvent),

    /// A drag gesture stopped and its final positions were committed.
    #[args(event)]
    NodeDragStop(NodeDragEvent),

    /// A resize gesture started on one of a node's controls.
    #[args(event)]
    NodeResizeStart(NodeResizeEvent),

    /// A resize gesture committed its box.
    #[args(event)]
    NodeResize(NodeResizeEvent),

    /// A resize gesture ended, after its commit.
    #[args(event)]
    NodeResizeEnd(NodeResizeEvent),

    /// A connection gesture started at a handle.
    #[args(event)]
    ConnectStart(crate::bridge::ConnectStartEvent),

    /// A connection gesture was accepted.
    #[args(connection)]
    Connect(crate::bridge::Connection),

    /// A connection gesture ended, whether it connected or not.
    #[args(event)]
    ConnectEnd(ConnectEndEvent),

    /// A reconnect gesture started at one end of an edge.
    #[args(event)]
    ReconnectStart(crate::bridge::ReconnectStartEvent),

    /// A reconnect gesture was dropped on a valid handle.
    #[args(event)]
    Reconnect(crate::bridge::ReconnectEvent),

    /// A reconnect gesture ended, whether it changed the edge or not.
    #[args(event)]
    ReconnectEnd(crate::bridge::ReconnectEndEvent),

    /// A click-connect gesture armed a handle.
    #[args(event)]
    ClickConnectStart(crate::bridge::ConnectStartEvent),

    /// A click-connect gesture ended.
    #[args(event)]
    ClickConnectEnd(crate::bridge::ClickConnectEndEvent),

    /// The view finished its first layout and viewport initialization.
    #[args(event)]
    Init(crate::bridge::InitEvent),

    /// The committed nodes changed, carrying the changeset.
    #[args(event)]
    NodesChange(NodeChangeset<JsonValue>),

    /// The committed edges changed, carrying the changeset.
    #[args(event)]
    EdgesChange(EdgeChangeset<JsonValue>),

    /// The committed selection changed: different selected nodes or edges,
    /// whether a gesture or the app made the change.
    #[args(event)]
    SelectionChange(SelectionEvent),

    /// The delete key removed nodes.
    #[args(event)]
    NodesDelete(crate::bridge::NodesDeleteEvent),

    /// The delete key removed edges.
    #[args(event)]
    EdgesDelete(crate::bridge::EdgesDeleteEvent),

    /// The delete key removed the selection.
    #[args(event)]
    Delete(DeleteEvent),
}

/// One node a drag gesture moves, with its flow position when the gesture
/// started.
#[derive(Debug, Clone, PartialEq)]
struct DragItem {
    /// The node id.
    id: String,

    /// The node's flow x when the gesture started.
    x: f64,

    /// The node's flow y when the gesture started.
    y: f64,
}

/// The drag set of the running gesture.
#[derive(Debug, Clone, PartialEq)]
struct DragState {
    /// The node the pointer pressed; its view owns the native pan.
    pressed: String,

    /// Every node the gesture moves, with its base position.
    items: Vec<DragItem>,
}

/// One node box a gesture commits: its position, and its size when the
/// gesture changed it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NodeBoxCommit {
    /// The node to write.
    pub(crate) id: String,

    /// The box's left edge in flow points.
    pub(crate) x: f64,

    /// The box's top edge in flow points.
    pub(crate) y: f64,

    /// The box's explicit width, when the gesture set one.
    pub(crate) width: Option<f64>,

    /// The box's explicit height, when the gesture set one.
    pub(crate) height: Option<f64>,
}

/// The selection box a background gesture draws.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BoxGesture {
    /// The gesture's start in flow coordinates.
    start: Point,

    /// Whether the gesture's start press held a multi modifier.
    multi: bool,
}

/// What a tracking loop follows: the platform's live translation of a
/// gesture, where it started in canvas-local screen points, and the
/// connection it resolves each tick.
#[derive(Clone)]
struct AutoPanStart {
    /// The gesture's live screen x translation.
    value_x: AnimatedValue,

    /// The gesture's live screen y translation.
    value_y: AnimatedValue,

    /// The pointer's canvas-local screen point when the gesture started.
    origin: Point,

    /// Whether the pointer's position pans the view.
    pan: bool,

    /// Where the connection started in flow coordinates, for a connection
    /// gesture.
    connection: Option<Point>,
}

/// The late-bound viewport fold a finished gesture applies, built once
/// `apply` exists.
type AutoPanFold = Rc<std::cell::RefCell<Option<Rc<dyn Fn() -> Point>>>>;

/// The tracking loop's period: about 60 ticks a second.
const AUTO_PAN_INTERVAL: Duration = Duration::from_millis(16);

/// A wake-up a controller listener can signal from outside the reactive
/// runtime, and one task awaits.
///
/// A controller method called from JavaScript runs where the components'
/// graph is not entered, so its native listener only stores the latest
/// value and wakes this; the task then writes the view's signals inside the
/// runtime.
#[derive(Clone, Default)]
struct Wake(Rc<RefCell<WakeState>>);

/// What a [`Wake`] holds.
#[derive(Default)]
struct WakeState {
    /// A wake-up is waiting for the task.
    notified: bool,

    /// The task waiting for one.
    waker: Option<Waker>,
}

impl Wake {
    /// Marks a wake-up and wakes the task.
    fn wake(&self) {
        let mut state = self.0.borrow_mut();
        state.notified = true;

        if let Some(waker) = state.waker.take() {
            waker.wake();
        }
    }

    /// Resolves after the next [`Wake::wake`].
    fn wait(&self) -> WakeWait {
        WakeWait(self.clone())
    }
}

/// The future [`Wake::wait`] returns.
struct WakeWait(Wake);

impl Future for WakeWait {
    type Output = ();

    fn poll(self: std::pin::Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut state = self.0.0.borrow_mut();
        if state.notified {
            state.notified = false;
            Poll::Ready(())
        } else {
            state.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

/// A flow canvas of nodes and edges with a pannable, zoomable viewport.
///
/// With a `controller`, the view mirrors the controller's nodes, edges and
/// viewport and writes gestures and fits back through it. Without one, it
/// draws the `nodes`, `edges` and `viewport` props it is given and asks for
/// viewport changes with [`NshFlowViewEvent::ViewportChange`]. Two layers share
/// the same animated translation and zoom, so the painted edges stay
/// attached to the node handles.
#[component]
pub fn NshFlowView(props: NshFlowViewProps, cx: Scope<NshFlowViewEvent>) -> impl IntoElement {
    view::render(props, cx)
}

/// The box a node's own extent clamps into, from the placed and payload
/// lists.
///
/// `'parent'` clamps a node that does not expand its parent into the parent's
/// declared box — the same box the placement resolver clamps into, so a commit
/// and the next placement agree — and a rectangle clamps in flow coordinates.
/// A parentless node has no box to clamp into.
pub(crate) fn extent_box(
    node: &NodeRender,
    placed: &[NodeRender],
    payload: &[NodeRender],
) -> Option<Rect> {
    match node.extent? {
        NodeExtent::Rect(rect) => Some(rect),
        NodeExtent::Parent if !node.expand_parent => {
            let parent = node.parent_id.as_deref()?;
            let corner = placed.iter().find(|candidate| candidate.id == parent)?;
            let declared = payload.iter().find(|candidate| candidate.id == parent)?;
            let size = placed_size(declared);

            Some(Rect {
                x: corner.x,
                y: corner.y,
                width: size.width,
                height: size.height,
            })
        }
        NodeExtent::Parent => None,
    }
}

/// Writes committed boxes through the controller, or into the local nodes
/// signal when the view has none.
///
/// A commit carries an absolute box in flow coordinates; a node with a parent
/// writes the position relative to the parent's placed box, so a child stays
/// where it was dropped. A commit without a size (a drag) leaves the node's
/// width and height as they are; a resize sets them.
pub(crate) fn commit_boxes(
    controller: Option<&ControllerHandle>,
    nodes: Signal<Vec<NodeRender>>,
    commits: &[NodeBoxCommit],
    placed: &[NodeRender],
    node_origin: Point,
) {
    let positions: Vec<(String, Point)> = commits
        .iter()
        .map(|commit| {
            (
                commit.id.clone(),
                payload_position(commit, commits, placed, node_origin),
            )
        })
        .collect();

    if let Some(handle) = controller {
        handle.with_mut(|flow| {
            for (commit, (id, position)) in commits.iter().zip(&positions) {
                flow.update_node(
                    id.clone(),
                    crate::bridge::ControllerNodePatch {
                        x: Some(position.x),
                        y: Some(position.y),
                        width: commit.width,
                        height: commit.height,
                        ..crate::bridge::ControllerNodePatch::default()
                    },
                );
            }
        });
        return;
    }

    nodes.update(|nodes| {
        for node in nodes {
            let Some((_, position)) = positions.iter().find(|(id, _)| *id == node.id) else {
                continue;
            };
            let Some(commit) = commits.iter().find(|commit| commit.id == node.id) else {
                continue;
            };

            node.x = position.x;
            node.y = position.y;

            if let Some(width) = commit.width {
                node.width = Some(width);
            }

            if let Some(height) = commit.height {
                node.height = Some(height);
            }
        }
    });
}

/// Rewrites the node layer from the controller, or syncs the local layer's
/// selection flags, once a gesture is over.
pub(crate) fn refresh_nodes(
    controller: Option<&ControllerHandle>,
    nodes: Signal<Vec<NodeRender>>,
    selection: Signal<BTreeSet<String>>,
) {
    if let Some(handle) = controller {
        let next = handle.with(Controller::get_nodes);
        selection.set(selected_node_ids(&next));
        nodes.set(next.iter().map(render_controller_node).collect());
        return;
    }

    let selected = selection.get_untracked();
    nodes.update(|nodes| {
        for node in nodes {
            node.selected = selected.contains(&node.id);
        }
    });
}

/// Whether a wheel step changed the viewport enough to report.
pub(crate) fn viewport_changed(before: Viewport, after: Viewport) -> bool {
    (after.x - before.x).abs() >= 1e-9
        || (after.y - before.y).abs() >= 1e-9
        || (after.zoom - before.zoom).abs() >= 1e-9
}

/// The zoom a wheel asks for, with the reference's delta normalization.
///
/// A precise (point) delta is `-deltaY * 0.002`; a line delta is
/// `-deltaY * 0.05`. A Control-wheel is a trackpad pinch on macOS, where the
/// reference multiplies the delta by ten.
pub(crate) fn wheel_zoom_target(current: f64, delta: WheelDelta, ctrl: bool, macos: bool) -> f64 {
    let (_, delta_y) = delta.xy();
    let per_unit = match delta {
        WheelDelta::Points(_) => 0.002,
        WheelDelta::Lines(_) => 0.05,
    };
    let pinch = if ctrl && macos { 10.0 } else { 1.0 };

    current * 2.0_f64.powf(-f64::from(delta_y) * per_unit * pinch)
}

/// The flow rectangle the canvas shows; empty before the canvas has a usable
/// size or zoom.
pub(crate) fn visible_flow_rect(viewport: Viewport, size: (f64, f64)) -> Rect {
    if !size.0.is_finite()
        || !size.1.is_finite()
        || !viewport.zoom.is_finite()
        || size.0 <= 0.0
        || size.1 <= 0.0
        || viewport.zoom <= 0.0
    {
        return Rect::default();
    }

    let top_left = viewport.screen_to_flow(Point { x: 0.0, y: 0.0 });
    let bottom_right = viewport.screen_to_flow(Point {
        x: size.0,
        y: size.1,
    });

    Rect {
        x: top_left.x,
        y: top_left.y,
        width: bottom_right.x - top_left.x,
        height: bottom_right.y - top_left.y,
    }
}

/// Whether the canvas accepts input: the app's prop and the controls' lock
/// both have to be on.
pub(crate) fn input_allowed(scope_enabled: Signal<bool>, prop_enabled: Prop<bool>) -> bool {
    input_gate(scope_enabled.get_untracked(), prop_enabled.get_untracked())
}

/// The strings assistive technologies read, with their English defaults
/// resolved.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AriaStrings {
    /// The canvas landmark's name.
    pub(crate) flow: String,

    /// One node's name template.
    pub(crate) node: String,

    /// One edge's name template.
    pub(crate) edge: String,

    /// The selection announcement template.
    pub(crate) selection: String,

    /// The move announcement template.
    pub(crate) move_node: String,

    /// The deletion announcement template.
    pub(crate) deletion: String,

    /// The announcement when nothing is selected.
    pub(crate) nothing: String,

    /// The zoom-in button's name.
    pub(crate) zoom_in: String,

    /// The zoom-out button's name.
    pub(crate) zoom_out: String,

    /// The fit-view button's name.
    pub(crate) fit_view: String,

    /// The lock button's name while interactive.
    pub(crate) lock: String,

    /// The lock button's name while locked.
    pub(crate) unlock: String,

    /// The controls group's name.
    pub(crate) controls: String,

    /// The minimap's name.
    pub(crate) minimap: String,

    /// The edge-label layer's name.
    pub(crate) edge_labels: String,

    /// The viewport portal's name.
    pub(crate) viewport_overlay: String,

    /// The node toolbar's name.
    pub(crate) node_toolbar: String,

    /// The edge toolbar's name.
    pub(crate) edge_toolbar: String,
}

#[cfg(test)]
mod tests {
    use super::placement::rect_has_area;
    use super::*;

    #[test]
    fn wheel_zoom_uses_the_reference_normalization() {
        let unchanged = wheel_zoom_target(
            1.5,
            WheelDelta::Points(point(px(0.0), px(0.0))),
            false,
            true,
        );
        assert!(
            (unchanged - 1.5).abs() < 1e-9,
            "a zero wheel delta must not zoom; got {unchanged}"
        );

        let notch = WheelDelta::Points(point(px(0.0), px(-16.0)));
        let up = wheel_zoom_target(1.0, notch, false, true);
        assert!(
            (up - 2.0_f64.powf(0.032)).abs() < 1e-9,
            "a point notch must scale by 2^0.032; got {up}"
        );

        let pinch = wheel_zoom_target(1.0, notch, true, true);
        assert!(
            (pinch - 2.0_f64.powf(0.32)).abs() < 1e-9,
            "a macOS Control-wheel must scale by 2^0.32; got {pinch}"
        );

        let lines = WheelDelta::Lines(point(0.0, -2.0));
        let line_zoom = wheel_zoom_target(1.0, lines, false, true);
        assert!(
            (line_zoom - 2.0_f64.powf(0.1)).abs() < 1e-9,
            "a line notch must scale by 2^0.1; got {line_zoom}"
        );
    }

    #[test]
    fn visible_flow_rect_follows_the_viewport() {
        let rect = visible_flow_rect(
            Viewport {
                x: 40.0,
                y: -20.0,
                zoom: 2.0,
            },
            (800.0, 600.0),
        );

        assert_eq!(
            rect,
            Rect {
                x: -20.0,
                y: 10.0,
                width: 400.0,
                height: 300.0,
            },
            "the visible rectangle must be the screen rectangle converted to flow coordinates",
        );

        assert_eq!(
            visible_flow_rect(Viewport::default(), (0.0, 600.0)),
            Rect::default(),
            "a canvas without a size has an empty visible rectangle",
        );
        assert!(
            !rect_has_area(Rect::default()),
            "an empty rectangle hides everything under culling",
        );
    }

    #[test]
    fn new_event_names_are_camel_case() {
        use nsh_core::element::Event;

        let node = NodeRender::new("a", 0.0, 0.0, "A");
        assert_eq!(
            NshFlowViewEvent::NodeClick(crate::bridge::NodePointerEvent { node: node.clone() })
                .name(),
            "nodeClick",
        );
        assert_eq!(
            NshFlowViewEvent::NodesDelete(crate::bridge::NodesDeleteEvent { nodes: vec![node] })
                .name(),
            "nodesDelete",
        );
        assert_eq!(
            NshFlowViewEvent::PaneScroll(crate::bridge::PaneScrollEvent {
                position: Point::default(),
                delta: Point::default(),
            })
            .name(),
            "paneScroll",
        );
        assert_eq!(
            NshFlowViewEvent::Init(crate::bridge::InitEvent {
                viewport: Viewport::default(),
            })
            .name(),
            "init",
        );
    }

    #[test]
    fn a_commit_clamps_into_the_parents_declared_box() {
        let mut parent_payload = NodeRender::new("p", 100.0, 60.0, "P");
        parent_payload.width = Some(100.0);
        parent_payload.height = Some(100.0);
        parent_payload.expand_parent = true;

        // A child elsewhere grew the placed parent; the extent still clamps
        // into the declared box, exactly as the placement resolver does.
        let mut parent_placed = parent_payload.clone();
        parent_placed.width = Some(400.0);

        let mut child = NodeRender::new("c", 10.0, 10.0, "C");
        child.parent_id = Some("p".to_owned());
        child.extent = Some(NodeExtent::Parent);

        assert_eq!(
            extent_box(&child, &[parent_placed], &[parent_payload]),
            Some(Rect {
                x: 100.0,
                y: 60.0,
                width: 100.0,
                height: 100.0,
            }),
            "the clamp uses the parent's declared size, not its grown box"
        );
    }

    #[test]
    fn a_commit_clamps_to_the_nodes_own_extent() {
        let mut parent = NodeRender::new("p", 100.0, 60.0, "P");
        parent.width = Some(200.0);
        parent.height = Some(100.0);
        let mut child = NodeRender::new("c", 10.0, 10.0, "C");
        child.parent_id = Some("p".to_owned());
        child.extent = Some(NodeExtent::Parent);
        let nodes = vec![parent, child];

        let by_parent = extent_box(&nodes[1], &nodes, &nodes);
        assert_eq!(
            by_parent,
            Some(Rect {
                x: 100.0,
                y: 60.0,
                width: 200.0,
                height: 100.0,
            }),
            "a parent extent clamps into the parent's box"
        );

        let mut rect_child = nodes[1].clone();
        rect_child.extent = Some(NodeExtent::Rect(Rect {
            x: 0.0,
            y: 0.0,
            width: 50.0,
            height: 50.0,
        }));
        assert_eq!(
            extent_box(&rect_child, &nodes, &nodes),
            Some(Rect {
                x: 0.0,
                y: 0.0,
                width: 50.0,
                height: 50.0,
            }),
            "a rect extent clamps in flow coordinates"
        );

        let mut expanding = nodes[1].clone();
        expanding.expand_parent = true;
        assert_eq!(
            extent_box(&expanding, &nodes, &nodes),
            None,
            "a node that expands its parent is not clamped"
        );
    }
}
