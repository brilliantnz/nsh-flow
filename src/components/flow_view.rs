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

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use nsh_base::theme;
use nsh_core::JsonValue;
use nsh_core::WheelDelta;
use nsh_core::element::{CanvasArg, Color as Ink, EdgeInsets};
use nsh_core::keymap::Modifiers;
use nsh_core::platform::Os;
use nsh_core::prelude::*;

use crate::bridge::{
    AriaLabelConfig, BeforeDelete, BeforeDeleteInner, ConnectEndEvent, ConnectionLineKind,
    ConnectionLineRender, ConnectionLineStyle, ConnectionRule, ControllerEdge, ControllerNode,
    DefaultEdgeOptions, DeleteEvent, DeleteSet, EdgeMarker, EdgeRender, ErrorHandler,
    ErrorHandlerInner, Extent, FALLBACK_NODE_SIZE, FitViewOptions, FlowError, FlowErrorCode,
    HandleSide, HandleType, KeySpec, MarkerType, MoveEvent, NodeDragEvent, NodeRender,
    NodeResizeEvent, PanOnScrollMode, PaneEvent, PanelPosition, SelectionEvent, SelectionMode,
    ZIndexMode, data_label, flow_side, node_bounds,
};
use crate::components::background::{BackgroundSpec, paint_background};
use crate::components::connect::{
    ActiveConnection, ConnectionContext, ConnectionParts, DEFAULT_RECONNECT_RADIUS, HandleRegistry,
};
use crate::components::handle::nsh_flow_handle;
use crate::components::overlays::nsh_flow_edge_text;
use crate::components::resizer::{ResizeLayerParts, ResizeSpec, resize_layer};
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
use crate::core::select::{
    EdgeHit, SelectionMode as CoreSelectionMode, distance_to_edge, nodes_in_box, rect_from_points,
};
use crate::core::subflows::{Placement, absolute_boxes};
use crate::core::viewport::{
    DEFAULT_AUTO_PAN_SPEED, DEFAULT_MAX_ZOOM, DEFAULT_MIN_ZOOM, Point, Rect, Viewport, ZoomRange,
    auto_pan_movement, constrain_viewport, fit_padding, fit_zoom_range, get_viewport_for_bounds,
};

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
    let limits = ZoomRange::try_new(
        props.min_zoom.get().unwrap_or(DEFAULT_MIN_ZOOM),
        props.max_zoom.get().unwrap_or(DEFAULT_MAX_ZOOM),
    )
    .unwrap_or_default();

    let controller = props.controller.get();
    let controller_store = stored(controller.clone());
    let initial = controller.as_ref().map_or_else(
        || {
            // Zoom-clamped at mount; the first layout constrains it to the
            // view size and `translate_extent`, like the `viewport` prop.
            props
                .viewport
                .get()
                .or_else(|| props.default_viewport.get())
                .map_or_else(Viewport::default, |viewport| {
                    clamp_viewport(viewport, &limits)
                })
        },
        |handle| handle.with(Controller::get_viewport),
    );

    let pan_x = animated_value(points(initial.x));
    let pan_y = animated_value(points(initial.y));
    let zoom = animated_value(points(initial.zoom));
    let viewport = signal(initial);
    let pinch_start = signal(initial);
    let size = signal((0.0_f64, 0.0_f64));
    let fitted = stored(false);
    let init_done = stored(false);

    // The viewport props are read while gestures and controller changes run,
    // so a toggle in the app takes effect without remounting the canvas.
    let translate_extent = props.translate_extent;
    let pan_on_scroll = props.pan_on_scroll;
    let pan_on_scroll_mode = props.pan_on_scroll_mode;
    let pan_on_scroll_speed = props.pan_on_scroll_speed;
    let zoom_on_scroll = props.zoom_on_scroll;
    let zoom_on_pinch = props.zoom_on_pinch;
    let zoom_on_double_click = props.zoom_on_double_click;
    let pan_on_drag = props.pan_on_drag;
    let interactive_prop = props.interactive;
    let auto_pan_on_node_drag = props.auto_pan_on_node_drag;
    let auto_pan_on_connect = props.auto_pan_on_connect;
    let auto_pan_on_selection = props.auto_pan_on_selection;
    let auto_pan_speed = props.auto_pan_speed;
    let live_tracking = props.live_tracking;
    let only_render_visible = props.only_render_visible_elements;
    let animate_viewport = props.animate_viewport;

    // Selection props are read while presses and the delete key run, so a
    // toggle in the app takes effect without remounting the canvas.
    let selection_on_drag = props.selection_on_drag;
    let selection_mode = props.selection_mode;
    let elements_selectable = props.elements_selectable;
    let elevate_nodes_on_select = props.elevate_nodes_on_select;
    let z_index_mode = props.z_index_mode;
    let elevate_edges_on_select = props.elevate_edges_on_select;
    let delete_key_code = props.delete_key_code;
    let before_delete = props.before_delete;
    let edge_interaction_width = props.edge_interaction_width;

    // The keyboard props likewise: a key change takes effect at the next
    // press, wheel or key event.
    let selection_key_code = props.selection_key_code;
    let multi_selection_key_code = props.multi_selection_key_code;
    let zoom_activation_key_code = props.zoom_activation_key_code;
    let pan_activation_key_code = props.pan_activation_key_code;
    let nodes_focusable = props.nodes_focusable;
    let edges_focusable = props.edges_focusable;
    let nodes_connectable = props.nodes_connectable;
    let disable_keyboard_a11y = props.disable_keyboard_a11y;
    let auto_pan_on_node_focus = props.auto_pan_on_node_focus;

    // The accessible names and announcements, resolved from the config and
    // refreshed when the app changes it.
    let aria_config = props.aria_label_config.get();
    let aria = signal(AriaStrings::resolve(aria_config.as_ref()));
    effect(move || {
        let config = props.aria_label_config.get();
        let next = AriaStrings::resolve(config.as_ref());
        if aria.get_untracked() != next {
            aria.set(next);
        }
    });

    // A gesture writes its viewport through the controller; the listener
    // that mirrors that write must not animate it a second time. The flag is
    // set just before a direct write and consumed by the task.
    let self_write = stored(false);

    // A wheel burst reports one MoveStart, a Move per event, and a MoveEnd
    // once it has been idle for WHEEL_END_DEBOUNCE. The generation makes a
    // stale timer a no-op; each timer task ends after its check.
    let wheel_burst = stored(0_u64);
    let wheel_active = stored(false);

    // The render payloads both layers draw. A controller fills them through
    // its listeners; without one, the props are mirrored into them so a
    // committed drag can update the nodes locally.
    let nodes = signal(Vec::<NodeRender>::new());
    let edges = signal(Vec::<EdgeRender>::new());

    // The nodes placed in flow coordinates: parent positions resolved, origins
    // applied, expanding parents grown. Painting, routing, hit testing and
    // culling read this; a commit still writes the payload's relative
    // position. The origin prop is read once, like the canvas's limits.
    let node_origin = props.node_origin.get().unwrap_or_default();
    let placed = computed(move || place_nodes(&nodes.get(), node_origin));

    // Selection is separate from the node list so selecting on a drag does
    // not rebuild the node views while their native pan is running.
    let selected_ids = signal(BTreeSet::<String>::new());

    // The root's pan gesture offset. It moves the layers live while a
    // background pan runs and stays at zero while a selection box is drawn;
    // the viewport takes the offset when the gesture commits. Binding it,
    // rather than the viewport, lets one gesture mean either a pan or a box.
    let gesture_x = animated_value(0.0);
    let gesture_y = animated_value(0.0);
    let gesture_gate = animated_value(1.0);
    let gesture_offset_x = gesture_x.mul(&gesture_gate);
    let gesture_offset_y = gesture_y.mul(&gesture_gate);

    // The selection marquee: its start in flow coordinates, its gesture, and
    // the corners derived from the live gesture offset divided by the zoom.
    let box_start_x = animated_value(0.0);
    let box_start_y = animated_value(0.0);
    let box_gesture = signal(None::<BoxGesture>);
    // The gestures that announce a start, so a lock that lands mid-gesture
    // still reports the matching end.
    let pan_open = stored(false);
    let pinch_open = stored(false);

    // The root's page origin, measured once laid out: a pan reports where the
    // pointer went down in the surface's points, and the flow point of the
    // box's start needs the canvas's own origin.
    let root_ref = element_ref();
    let page_origin = stored(Point::default());

    // The modifiers held when the last press went down. Pan events carry no
    // modifiers on this platform, so the gesture's start press supplies them
    // for multi selection and for the box-selection key.
    let press_modifiers = stored(Modifiers::default());
    let press_multi = stored(false);
    // The node a pointer press just focused: such a focus does not announce
    // or auto-pan, unlike a keyboard or screen-reader one.
    let pointer_focus = stored(Option::<String>::None);
    // A deletion announces itself once; the selection clear that follows must
    // not announce "Nothing selected" on top of it.
    let deletion_announced = stored(false);

    // Keyboard focus: the node or edge the keyboard and assistive
    // technologies last focused. The node refs let arrow navigation move the
    // focus and keep the focused node in view.
    let focused_node = signal(None::<String>);
    let focused_edge = signal(None::<String>);
    let node_refs: Rc<RefCell<BTreeMap<String, ElementRef>>> =
        Rc::new(RefCell::new(BTreeMap::new()));

    // The selection last reported through `SelectionChange`, so only a
    // committed change reports again.
    let last_selection = stored((BTreeSet::<String>::new(), BTreeSet::<String>::new()));

    // The gesture's screen-point offset, shared by every node in the drag
    // set; dividing it by the current zoom gives the flow-space offset the
    // node boxes follow. Each node's box is always bound to that offset
    // through its own gate, set to 1 for nodes in the drag set and 0 for the
    // others when a gesture starts: a binding changes, no view is rebuilt,
    // and the platform's pan keeps its view.
    // Auto-pan: while a gesture's pointer rests in the canvas edge band the
    // view pans under it, and the gesture's own offset is corrected so the
    // dragged node, the connection line or the selection box stays under the
    // pointer. The correction lives in animated values until the gesture
    // ends, when it folds into the committed viewport.
    let auto_x = animated_value(0.0);
    let auto_y = animated_value(0.0);
    let auto_total = stored(Point::default());
    let auto_generation = stored(0_u64);
    let live_pointer = signal(None::<Point>);
    let loop_owner = Owner::current();

    // Folds a finished gesture's offset into the viewport. It needs `apply`,
    // which is built after the connection hub, so the hub reads it through
    // this slot.
    let auto_pan_fold: AutoPanFold = Rc::new(std::cell::RefCell::new(None));

    // At most one tracking loop runs per view: gesture claims are exclusive
    // (a second pointer is refused at start), so starting a new gesture ends
    // the previous loop through the generation bump below.
    //
    // Starts the gesture's tracking loop: one tick every 16 ms reads the
    // platform's live translation, resolves the pointer and pans the view
    // when it enters the edge band. A later gesture bumps the generation, so
    // the old loop ends without touching the new gesture's offset.
    let start_auto_pan: Rc<dyn Fn(AutoPanStart)> = {
        let loop_size = size;
        let loop_viewport = viewport;
        let loop_extent = translate_extent;
        let loop_speed = auto_pan_speed;
        let loop_tracking = live_tracking;

        Rc::new(move |start| {
            if !loop_tracking.get_untracked() || (!start.pan && start.connection.is_none()) {
                return;
            }

            let speed = loop_speed
                .get_untracked()
                .unwrap_or(DEFAULT_AUTO_PAN_SPEED)
                .max(0.0);
            let generation = auto_generation.get().wrapping_add(1);
            auto_generation.replace(generation);

            loop_owner.run(move || {
                spawn(async move {
                    loop {
                        timer(AUTO_PAN_INTERVAL).await;

                        if auto_generation.get() != generation {
                            break;
                        }

                        let value_x = f64::from(start.value_x.value().await);
                        let value_y = f64::from(start.value_y.value().await);

                        // A gesture that ended while the values were read
                        // must not write its offset.
                        if auto_generation.get() != generation {
                            break;
                        }

                        let pointer = Point {
                            x: start.origin.x + value_x,
                            y: start.origin.y + value_y,
                        };
                        let (width, height) = loop_size.get_untracked();
                        let total = auto_total.get();

                        if let Some(start_flow) = start.connection {
                            let zoom_now = loop_viewport.get_untracked().zoom;
                            let flow = Point {
                                x: start_flow.x + (value_x - total.x) / zoom_now,
                                y: start_flow.y + (value_y - total.y) / zoom_now,
                            };

                            if live_pointer.get_untracked() != Some(flow) {
                                live_pointer.set(Some(flow));
                            }
                        }

                        if !start.pan {
                            continue;
                        }

                        let movement = auto_pan_movement(pointer, width, height, speed);
                        if movement == Point::default() {
                            continue;
                        }

                        let base = loop_viewport.get_untracked();
                        let candidate = Viewport {
                            x: base.x + total.x + movement.x,
                            y: base.y + total.y + movement.y,
                            zoom: base.zoom,
                        };
                        let clamped = constrain_viewport(
                            candidate,
                            crate::core::elements::Size { width, height },
                            loop_extent.get_untracked().and_then(Extent::rect),
                        );
                        let next = Point {
                            x: clamped.x - base.x,
                            y: clamped.y - base.y,
                        };

                        if next != total {
                            auto_total.replace(next);
                            auto_x.set(points(next.x));
                            auto_y.set(points(next.y));
                        }
                    }
                });
            });
        })
    };

    // Ends the gesture's loop; the next start bumps the generation.
    let stop_auto_pan: Rc<dyn Fn()> = Rc::new(move || {
        auto_generation.replace(auto_generation.get().wrapping_add(1));
    });
    {
        // The loop runs under the component's owner, but a task that already
        // awaits its timer would still tick once: the bump ends it for good.
        let stop = Rc::clone(&stop_auto_pan);
        cleanup(move || stop());
    }

    let drag_x = animated_value(0.0);
    let drag_y = animated_value(0.0);
    // The layers follow the user's pan plus a gesture's auto-pan offset.
    let auto_gesture_x = auto_x.add(&gesture_offset_x);
    let auto_gesture_y = auto_y.add(&gesture_offset_y);
    let drag_flow_x = drag_x.sub(&auto_x).div(&zoom);
    let drag_flow_y = drag_y.sub(&auto_y).div(&zoom);
    let drag_state = signal(None::<DragState>);
    let dragging = stored(false);
    let gates = stored(BTreeMap::<String, AnimatedValue>::new());

    // The connection gesture's screen-space offset, shared by every handle
    // and reconnect endpoint. Dividing it by the zoom gives the flow-space
    // offset the line and its end dot follow.
    let conn_x = animated_value(0.0);
    let conn_y = animated_value(0.0);
    let connection_state = signal(None::<ActiveConnection>);
    let handle_version = signal(0_u64);
    let registry = HandleRegistry::with_version(handle_version);
    let connection_rule = props.connection_rule.get().unwrap_or_default();
    let connection_line_kind = props.connection_line_kind.get();
    let default_edge_options = props.default_edge_options.get();
    let label_defaults = default_edge_options.clone();
    let delete_defaults = default_edge_options.clone();
    let default_marker_color = props.default_marker_color.get();
    let connection_line_style = props.connection_line_style.get();
    let connection_line_component = props.connection_line_component.get();
    let connection_line_container_class = props
        .connection_line_container_class
        .get()
        .map(SharedString::from);
    let connection_radius = props.connection_radius.get();
    let connect_on_click = props.connect_on_click.get();
    let edges_reconnectable = props.edges_reconnectable.get();
    let reconnect_radius = props
        .reconnect_radius
        .get()
        .unwrap_or(DEFAULT_RECONNECT_RADIUS);

    let emit: Rc<dyn Fn(NshFlowViewEvent)> = Rc::new(move |event: NshFlowViewEvent| cx.emit(event));
    let emit_timer = Rc::clone(&emit);
    let resize_emit = Rc::clone(&emit);
    let pane_emit = Rc::clone(&emit);
    let context_defaults = default_edge_options.clone();
    let context_emit = Rc::clone(&emit);
    let node_emit = Rc::clone(&emit);
    let init_emit = Rc::clone(&emit);
    let wheel_emit = Rc::clone(&emit);

    // Every handle below this owner finds the registry, the shared values,
    // and the rules through this one context.
    // The grids mounted `NshFlowBackground`s register, oldest first: absent
    // paints nothing, and the newest wins.
    let background = signal(Vec::<BackgroundSpec>::new());

    // The controls the mounted resizers register, oldest first: each draws
    // its own set, so two resizers on different nodes coexist.
    let resize = signal(Vec::<Rc<ResizeSpec>>::new());

    // The per-kind renderers mounted as children register here; the node and
    // edge layers look a payload's kind up before the single renderer.
    let node_types = signal(Vec::<NodeTypeSpec>::new());
    let edge_types = signal(Vec::<EdgeTypeSpec>::new());

    // Whether the canvas accepts input. The app's prop and the controls'
    // lock both gate it; either one off turns every gesture off.
    let interactive = signal(true);

    // The same gate as overlays see it: a lock button reads this so its label
    // matches whether gestures actually run.
    let input_enabled = signal(input_gate(
        interactive.get_untracked(),
        interactive_prop.get_untracked(),
    ));
    effect(move || {
        input_enabled.set(interactive.get() && interactive_prop.get());
    });

    let connection_hub = ConnectionContext::new(ConnectionParts {
        registry,
        conn_x,
        conn_y,
        state: connection_state,
        nodes,
        placed,
        edges,
        viewport,
        rule: &connection_rule,
        radius: connection_radius,
        connect_on_click,
        node_connectable: {
            let connectable_nodes = nodes;
            let connectable_prop = nodes_connectable;
            Rc::new(move |id: &str| {
                connectable_nodes
                    .get_untracked()
                    .iter()
                    .find(|node| node.id == id)
                    .and_then(|node| node.connectable)
                    .unwrap_or_else(|| connectable_prop.get_untracked())
            })
        },
        input_allowed: Rc::new(move || input_allowed(interactive, interactive_prop)),
        emit,
        auto_pan_start: {
            let start = Rc::clone(&start_auto_pan);
            let hub_origin = page_origin;

            Rc::new(move |origin, flow| {
                // The band is measured from the canvas edge; the gesture
                // reports its origin in surface points.
                let origin = Point {
                    x: origin.x - hub_origin.with(|page| page.x),
                    y: origin.y - hub_origin.with(|page| page.y),
                };

                start(AutoPanStart {
                    value_x: conn_x,
                    value_y: conn_y,
                    origin,
                    pan: auto_pan_on_connect.get_untracked(),
                    connection: Some(flow),
                });
            })
        },
        auto_pan_end: {
            let fold = Rc::clone(&auto_pan_fold);

            Rc::new(move || {
                fold.borrow()
                    .as_ref()
                    .map_or(Point::default(), |fold| fold())
            })
        },
    });
    // A lock also drops an armed click connection: the pane press that would
    // cancel it is gated while the canvas ignores input.
    {
        let armed_hub = connection_hub.clone();
        effect(move || {
            if !interactive.get() || !interactive_prop.get() {
                armed_hub.cancel_armed();
            }
        });
    }
    provide_context(connection_hub.clone());
    let label_hub = connection_hub.clone();
    let context_hub = connection_hub.clone();
    let armed_press_hub = connection_hub.clone();

    let pending_nodes = Rc::new(RefCell::new(None::<Vec<ControllerNode>>));
    let pending_edges = Rc::new(RefCell::new(None::<Vec<ControllerEdge>>));
    let pending_viewport = Rc::new(RefCell::new(None::<Viewport>));
    let wake = Wake::default();

    if let Some(handle) = &controller {
        let initial_nodes: Vec<_> = handle.with(Controller::get_nodes);
        nodes.set(initial_nodes.iter().map(render_controller_node).collect());
        selected_ids.set(selected_node_ids(&initial_nodes));
        edges.set(
            handle
                .with(Controller::get_edges)
                .iter()
                .map(render_controller_edge)
                .collect(),
        );

        // A controller method called from JavaScript runs where the
        // components' graph is not entered. The listeners store the latest
        // value and wake a task, which writes the view's signals inside the
        // runtime.
        let stop_nodes = handle.with(|flow| {
            let pending = Rc::clone(&pending_nodes);
            let wake = wake.clone();
            flow.on_nodes_change_native(move |next| {
                *pending.borrow_mut() = Some(next.to_vec());
                wake.wake();
            })
        });
        let stop_edges = handle.with(|flow| {
            let pending = Rc::clone(&pending_edges);
            let wake = wake.clone();
            flow.on_edges_change_native(move |next| {
                *pending.borrow_mut() = Some(next.to_vec());
                wake.wake();
            })
        });
        let stop_viewport = handle.with(|flow| {
            let pending = Rc::clone(&pending_viewport);
            let wake = wake.clone();
            flow.on_viewport_change_native(move |next| {
                *pending.borrow_mut() = Some(*next);
                wake.wake();
            })
        });

        let wake_task = wake;
        let nodes_task = pending_nodes;
        let edges_task = pending_edges;
        let viewport_task = pending_viewport;
        let node_targets = nodes;
        let edge_targets = edges;
        let selection = selected_ids;
        let viewport_target = viewport;
        let self_write_task = self_write;

        spawn(async move {
            loop {
                wake_task.wait().await;

                if let Some(next) = nodes_task.borrow_mut().take() {
                    selection.set(selected_node_ids(&next));

                    // The native pan belongs to a node view; replacing the
                    // node layer mid-gesture would end it. The commit
                    // refreshes the layer once the gesture is over.
                    if !dragging.get() {
                        node_targets.set(next.iter().map(render_controller_node).collect());
                    }
                }

                if let Some(next) = edges_task.borrow_mut().take() {
                    edge_targets.set(next.iter().map(render_controller_edge).collect());
                }

                if let Some(next) = viewport_task.borrow_mut().take() {
                    // A view-originated write already moved the layers; only
                    // an app-originated controller change animates.
                    let from_self = self_write_task.replace(false);
                    let animate = animate_viewport.get_untracked() && !from_self;

                    apply_visuals(pan_x, pan_y, zoom, viewport_target, next, animate);
                }
            }
        });

        // The stops remove the listeners when the component's owner goes.
        let _listeners = stored(vec![stop_nodes, stop_edges, stop_viewport]);
    } else {
        // The app's props stay the source of truth: mirror them into the
        // signals the layers read, and a drag commit writes the same signal.
        // The first values are taken now, so the selection a host starts with
        // is the baseline `SelectionChange` compares against. Without a list
        // prop, the defaults seed the signals once and the canvas owns them.
        let initial_nodes = props.nodes.get();
        let initial_edges = props.edges.get();
        let seeded = initial_nodes.is_empty() && !props.default_nodes.get().is_empty();
        let first_nodes = if seeded {
            props.default_nodes.get()
        } else {
            initial_nodes
        };
        let seeded_edges = initial_edges.is_empty() && !props.default_edges.get().is_empty();
        let first_edges = if seeded_edges {
            props.default_edges.get()
        } else {
            initial_edges
        };

        selected_ids.set(selected_render_ids(&first_nodes));
        nodes.set(first_nodes);
        edges.set(first_edges);

        // A default-seeded list stays the canvas's own until the app writes a
        // real one; from then on the prop is the source of truth, empty
        // included.
        let nodes_taken = Rc::new(Cell::new(false));
        let edges_taken = Rc::new(Cell::new(false));
        let target = nodes;
        let selection = selected_ids;
        effect(move || {
            let next = props.nodes.get();

            if !next.is_empty() {
                nodes_taken.set(true);
            }

            if seeded && next.is_empty() && !nodes_taken.get() {
                return;
            }

            selection.set(selected_render_ids(&next));

            if !dragging.get() {
                target.set(next);
            }
        });

        let target = edges;
        effect(move || {
            let next = props.edges.get();

            if !next.is_empty() {
                edges_taken.set(true);
            }

            if seeded_edges && next.is_empty() && !edges_taken.get() {
                return;
            }

            target.set(next);
        });
    }

    // Reports a committed selection change once, with the selected payloads in
    // graph order. It covers both the view's own gestures and an app's writes
    // through the controller: both end as a committed node or edge list.
    let initial_nodes = selected_ids.get_untracked();
    let initial_edges = selected_edge_ids(&edges.get_untracked());
    last_selection.replace((initial_nodes, initial_edges));

    let emit_selection = Rc::clone(&emit_timer);
    effect(move || {
        let current_nodes = nodes.get();
        let current_edges = edges.get();
        let node_ids = selected_ids.get();
        let edge_ids = selected_edge_ids(&current_edges);

        let changed = last_selection
            .with(|(last_nodes, last_edges)| *last_nodes != node_ids || *last_edges != edge_ids);
        if !changed {
            return;
        }

        last_selection.replace((node_ids.clone(), edge_ids.clone()));

        let payload_nodes: Vec<NodeRender> = current_nodes
            .iter()
            .filter(|node| node_ids.contains(&node.id))
            .cloned()
            .map(|node| NodeRender {
                selected: true,
                ..node
            })
            .collect();
        let payload_edges: Vec<EdgeRender> = current_edges
            .iter()
            .filter(|edge| edge_ids.contains(&edge.id))
            .cloned()
            .map(|edge| EdgeRender {
                selected: true,
                ..edge
            })
            .collect();

        // A deletion already announced itself once; the selection clear that
        // follows it must not add "Nothing selected" on top.
        let deleted = deletion_announced.with(|announced| std::mem::replace(announced, false));
        if !deleted && !disable_keyboard_a11y.get_untracked() {
            let spoken =
                aria.with(|aria| aria.selection_text(payload_nodes.len(), payload_edges.len()));
            announce_for_accessibility(spoken);
        }

        emit_selection(NshFlowViewEvent::SelectionChange(SelectionEvent {
            nodes: payload_nodes,
            edges: payload_edges,
        }));
    });

    // A node or edge that left the graph cannot keep the focus: arrows would
    // navigate from a box that no longer exists and the focus state would be
    // stuck. This covers every removal path, the delete key and an app's own
    // writes alike. A merely culled element stays, so arrows still leave it
    // for a mounted neighbor.
    effect(move || {
        let node_list = nodes.get();
        let edge_list = edges.get();

        let node_gone = focused_node
            .get_untracked()
            .as_deref()
            .is_some_and(|id| !node_list.iter().any(|node| node.id == id));
        if node_gone {
            focused_node.set(None);
        }

        let edge_gone = focused_edge
            .get_untracked()
            .as_deref()
            .is_some_and(|id| !edge_list.iter().any(|edge| edge.id == id));
        if edge_gone {
            focused_edge.set(None);
        }
    });

    // The `viewport` prop is the app's source of truth when no controller
    // is given. Every change it reports moves the layers without waiting for
    // a gesture.
    let props_controller = controller.clone();
    effect(move || {
        if props_controller.is_some() {
            return;
        }

        if let Some(next) = props.viewport.get() {
            let next = clamp_viewport(next, &limits);
            apply_visuals(
                pan_x,
                pan_y,
                zoom,
                viewport,
                next,
                animate_viewport.get_untracked(),
            );
        }
    });

    // Writes a viewport into both layers and the internal signal, then tells
    // the app. Pan, wheel, pinch, and the initial fit all go through here.
    // `animate` is used for discrete changes (a double press, a controller
    // write); a gesture always applies its values directly.
    let apply_with = move |next: Viewport, animate: bool| -> Viewport {
        let finalize = |viewport: Viewport| {
            let clamped = clamp_viewport(viewport, &limits);
            let (width, height) = size.get_untracked();

            constrain_viewport(
                clamped,
                crate::core::elements::Size { width, height },
                translate_extent.get_untracked().and_then(Extent::rect),
            )
        };

        if let Some(handle) = controller_store.get() {
            // The controller's notification echoes this write back through
            // the mirror task; applying that echo directly keeps the timing
            // from restarting mid-flight.
            self_write.replace(true);

            let stored = handle.with_mut(|flow| {
                flow.set_viewport(next);
                flow.get_viewport()
            });

            let stored = finalize(stored);

            // The controller constrains with its own extent; when the view's
            // extent is tighter, the constrained value goes back so the one
            // source of truth holds what the layers show.
            if stored != stored_controller_value(&handle) {
                handle.with_mut(|flow| flow.set_viewport(stored));
            }

            apply_visuals(pan_x, pan_y, zoom, viewport, stored, animate);
            cx.emit(NshFlowViewEvent::ViewportChange(stored));
            return stored;
        }

        let next = finalize(next);
        apply_visuals(pan_x, pan_y, zoom, viewport, next, animate);
        cx.emit(NshFlowViewEvent::ViewportChange(next));
        next
    };

    let apply = move |next: Viewport| apply_with(next, false);
    let apply_animated = move |next: Viewport| apply_with(next, true);

    // Folds a finished gesture's auto-pan offset into the committed
    // viewport, so the layers stay where the gesture left them. The offset
    // is read before it is cleared, so a caller can settle the gesture with
    // the same value.
    let fold_auto_pan: Rc<dyn Fn() -> Point> = {
        let finish_apply = apply;

        Rc::new(move || {
            let total = auto_total.replace(Point::default());
            auto_x.set(0.0);
            auto_y.set(0.0);
            live_pointer.set(None);

            if total == Point::default() {
                return total;
            }

            let current = viewport.get_untracked();
            finish_apply(Viewport {
                x: current.x + total.x,
                y: current.y + total.y,
                zoom: current.zoom,
            });

            total
        })
    };
    *auto_pan_fold.borrow_mut() = Some(Rc::clone(&fold_auto_pan));

    // Ends a gesture's tracking and returns the offset it folded in.
    let end_auto_pan: Rc<dyn Fn() -> Point> = {
        let fold = Rc::clone(&fold_auto_pan);
        let stop = Rc::clone(&stop_auto_pan);

        Rc::new(move || {
            stop();
            fold()
        })
    };

    // The canvas's API for its overlay children: their own signals and
    // transforms, so a gesture reaches them without a prop or a callback.
    let scope_set_viewport: Rc<dyn Fn(Viewport)> = Rc::new(move |next: Viewport| {
        apply_animated(next);
    });
    let scope_fit_view: Rc<dyn Fn()> = {
        let fit_controller = controller.clone();
        let fit_options = props.fit_view_options;

        Rc::new(move || {
            let options = fit_options.get();

            if let Some(handle) = &fit_controller {
                handle.with_mut(|flow| flow.fit_view(options));
                return;
            }

            let list = placed.get_untracked();
            let include_hidden = options
                .as_ref()
                .and_then(|options| options.include_hidden_nodes)
                .unwrap_or(false);
            let Some(bounds) = fit_bounds(&list, include_hidden) else {
                return;
            };

            let padding = fit_padding(options.as_ref().and_then(|options| options.padding));
            let range = fit_zoom_range(
                &limits,
                options.as_ref().and_then(|options| options.min_zoom),
                options.as_ref().and_then(|options| options.max_zoom),
            );
            let animate = options
                .as_ref()
                .and_then(|options| options.animate)
                .unwrap_or(true);
            let (width, height) = size.get_untracked();

            if let Some(next) = get_viewport_for_bounds(bounds, width, height, &range, padding) {
                if animate {
                    apply_animated(next);
                } else {
                    apply(next);
                }
            }
        })
    };

    provide_context(NshFlowViewScope {
        viewport,
        pan_x,
        pan_y,
        zoom,
        size,
        placed,
        edges,
        selection: selected_ids,
        background,
        resize,
        node_types,
        edge_types,
        interactive,
        input_enabled,
        input_prop: interactive_prop,
        labels: aria,
        controller: controller.clone(),
        set_viewport: scope_set_viewport,
        fit_view: scope_fit_view,
        min_zoom: limits.min_zoom(),
        max_zoom: limits.max_zoom(),
    });

    // The visible flow rectangle when culling is on, `None` when it is off.
    // Every consumer reads it from committed signals, so the set is fresh
    // per commit and never per frame. Before the canvas has a size the
    // rectangle is empty, so culling starts blank rather than mounting
    // everything for one frame.
    let visible_rect = move || -> Option<Rect> {
        if !only_render_visible.get() {
            return None;
        }

        let (width, height) = size.get();
        Some(visible_flow_rect(viewport.get(), (width, height)))
    };

    // Animated edges march their dashes: a phase signal ticks only while an
    // animated edge exists and the user accepts motion.
    let dash_phase = signal(0.0_f64);
    {
        let ticking_edges = edges;
        effect(move || {
            if ticking_edges.get().iter().any(|edge| edge.animated) && !reduce_motion() {
                let task = set_interval(Duration::from_millis(ANIMATED_DASH_STEP_MS), move || {
                    dash_phase.update(|phase| {
                        *phase = (*phase + ANIMATED_DASH_SHIFT) % ANIMATED_DASH_PERIOD;
                    });
                });
                cleanup(move || task.cancel());
            }
        });
    }

    // The canvas paints edges in flow coordinates; its transform follows the
    // same animated values as the node layer, so an edge endpoint and its
    // handle never drift apart.
    let paint_hub = connection_hub.clone();
    let paint_defaults = default_edge_options.clone();
    // The registered edge kinds route through the same hub as the stops.
    let type_hub = connection_hub.clone();
    let type_defaults = default_edge_options.clone();
    let focus_defaults = default_edge_options.clone();
    let paint_line_component = connection_line_component.clone();
    let paint_line_style = connection_line_style.clone();
    let paint_above_marker_color = default_marker_color.clone();
    let paint_selection = selected_ids;
    let paint = move || {
        // Subscribe to handle measurement so an offset handle's edges repaint
        // when the handle registers, not on the next unrelated commit.
        if let Some(version) = paint_hub.registry().version() {
            let _ = version.get();
        }

        let nodes = placed.get();
        let visible = visible_rect();
        let stroke = color(tokens::color(tokens::EDGE_STROKE, || theme().primary));
        let edge_selection = paint_selection.get();

        let mut painter = Painter::new()
            .line_width(points(tokens::number(tokens::EDGE_WIDTH, 1.0)))
            .stroke_color(stroke)
            .translate(&pan_x, &pan_y)
            .scale(&zoom, &zoom);

        painter = paint_edge_set(
            painter,
            &edges.get(),
            &nodes,
            visible,
            EdgePaint {
                hub: paint_hub.registry(),
                defaults: paint_defaults.as_ref(),
                stroke,
                marker_fallback: color(tokens::color(tokens::MARKER, || theme().border)).into(),
                default_marker_color: default_marker_color.as_deref(),
                focused: focused_edge.get().as_deref(),
                dash_offset: if reduce_motion() {
                    0.0
                } else {
                    dash_phase.get()
                },
                elevate: elevate_edges_on_select.get(),
                mode: z_index_mode.get(),
                selected: &edge_selection,
                layer: EdgeLayer::BelowNodes,
            },
        );

        if paint_line_component.is_none()
            && let Some(active) = connection_state.get()
        {
            painter = paint_connection(
                painter,
                &active,
                conn_x.sub(&auto_x),
                conn_y.sub(&auto_y),
                zoom,
                connection_line_kind,
                paint_line_style.as_ref(),
            );
        }

        painter
    };

    // Edges whose endpoint lives inside a group paint above the nodes, so a
    // group's child never hides its own connections. The layer only mounts
    // when the graph has a sub-flow at all.
    let paint_above_selection = selected_ids;
    let paint_above_hub = connection_hub.clone();
    let paint_above_defaults = default_edge_options.clone();
    let paint_above = move || {
        let nodes = placed.get();

        // A sub-flow edge only lifts itself above the nodes outside `manual`,
        // where the edge's own z-index decides and the layer stays put.
        if z_index_mode.get() == ZIndexMode::Manual
            || !nodes.iter().any(|node| node.parent_id.is_some())
        {
            return Painter::new();
        }

        if let Some(version) = paint_above_hub.registry().version() {
            let _ = version.get();
        }

        let above_selection = paint_above_selection.get();
        let stroke = color(tokens::color(tokens::EDGE_STROKE, || theme().primary));
        let painter = Painter::new()
            .line_width(2.0)
            .stroke_color(stroke)
            .translate(&pan_x, &pan_y)
            .scale(&zoom, &zoom);

        paint_edge_set(
            painter,
            &edges.get(),
            &nodes,
            visible_rect(),
            EdgePaint {
                hub: paint_above_hub.registry(),
                defaults: paint_above_defaults.as_ref(),
                stroke,
                marker_fallback: color(tokens::color(tokens::MARKER, || theme().border)).into(),
                default_marker_color: paint_above_marker_color.as_deref(),
                focused: focused_edge.get().as_deref(),
                dash_offset: if reduce_motion() {
                    0.0
                } else {
                    dash_phase.get()
                },
                elevate: elevate_edges_on_select.get(),
                mode: z_index_mode.get(),
                selected: &above_selection,
                layer: EdgeLayer::AboveNodes,
            },
        )
    };

    // The selection marquee floats above the nodes: its own canvas inside the
    // pan and zoom layer, with the corners following the gesture natively.
    let marquee_paint = move || {
        let painter = Painter::new().translate(&pan_x, &pan_y).scale(&zoom, &zoom);

        paint_marquee(
            painter,
            box_gesture,
            box_start_x,
            box_start_y,
            gesture_x.sub(&auto_x),
            gesture_y.sub(&auto_y),
            zoom,
        )
    };

    // The line's end dot: its position is the fixed anchor, kept current by
    // a style binding of the gesture state, plus the animated offset.
    let end_offset_x = conn_x.sub(&auto_x).div(&zoom);
    let end_offset_y = conn_y.sub(&auto_y).div(&zoom);
    let has_custom_line = connection_line_component.is_some();
    let dot_ink = resolved_connection_line(
        connection_line_style.as_ref(),
        color(theme().primary).into(),
    )
    .0;
    let dot_hub = connection_hub.clone();
    let dot_size = connection_line_style
        .as_ref()
        .and_then(|style| style.width)
        .filter(|width| width.is_finite() && *width >= 0.0)
        .unwrap_or(6.0);
    let end_dot = view()
        .absolute()
        .size(px(points(dot_size)))
        .rounded_full()
        .bg(move || {
            let valid = live_pointer
                .get()
                .and_then(|point| dot_hub.live_connection_at(point));

            match valid {
                Some(live) if !live.valid => AdaptiveColor::from(color(theme().ring)),
                _ => AdaptiveColor::from(dot_ink),
            }
        })
        .left(move || {
            px(connection_state.get().map_or(0.0, |active| {
                points(handle_anchor(&active.from).x - dot_size * 0.5)
            }))
        })
        .top(move || {
            px(connection_state.get().map_or(0.0, |active| {
                points(handle_anchor(&active.from).y - dot_size * 0.5)
            }))
        })
        .bind_translate_x(&end_offset_x)
        .bind_translate_y(&end_offset_y)
        .opacity(move || {
            if connection_state.get().is_some() && !has_custom_line {
                1.0_f32
            } else {
                0.0_f32
            }
        })
        // It floats over the handle it left; a press there belongs to the
        // handle, not this decoration.
        .pointer_events(PointerEvents::None)
        .into_element();

    let custom_line_layer = connection_line_component.as_ref().map(|renderer| {
        let renderer = renderer.clone();
        let hub = connection_hub.clone();
        let container = connection_line_container_class.clone();
        let kind = connection_line_kind;

        view()
            .absolute()
            .inset_0()
            .origin_top_left()
            .bind_translate_x(&pan_x)
            .bind_translate_y(&pan_y)
            .bind_scale(&zoom)
            .app_class(move || container.clone())
            .pointer_events(PointerEvents::None)
            .child(dynamic(move || {
                let Some(active) = hub.state().get() else {
                    return view().into_element();
                };

                let from = handle_anchor(&active.from);
                let live = live_pointer
                    .get()
                    .and_then(|point| hub.live_connection_at(point));
                let to = match live {
                    Some(live) => live.snap.unwrap_or(live.pointer),
                    None => active.start,
                };
                let render = ConnectionLineRender {
                    from,
                    to,
                    kind,
                    valid: live.is_some_and(|live| live.valid),
                };

                renderer.render("connection-line", render).into_element()
            }))
            .into_element()
    });

    let press_hub = connection_hub.clone();
    let press_defaults = default_edge_options;
    let pan_hub = connection_hub.clone();
    let node_hub = connection_hub.clone();
    let layout_controller = controller.clone();
    let size_controller = controller.clone();
    let key_controller = controller.clone();
    let press_controller = controller.clone();
    let resize_controller = controller.clone();
    let box_controller = controller.clone();
    let edge_controller = controller.clone();
    let key_emit = Rc::clone(&emit_timer);
    let focus_ref = root_ref;
    let press_focus_ref = root_ref;
    let pan_focus_ref = root_ref;
    let measure_ref = root_ref;

    let pan_start_auto = Rc::clone(&start_auto_pan);
    let pan_end_auto = Rc::clone(&end_auto_pan);

    let mut root = view()
        .flex_1()
        .relative()
        .bg(move || theme().background)
        .role(AccessibilityRole::Region)
        .label(move || aria.get().flow)
        .test_id("flow")
        // The root takes the keyboard focus when a gesture starts, so the
        // delete key reaches `on_key_down` without an extra focus step.
        .focusable(true)
        .element_ref(&root_ref)
        .pan_values(Some(&gesture_x), Some(&gesture_y))
        // A background drag is a viewport pan, a selection box, or nothing,
        // depending on the selection props; the platform only starts one when
        // the gesture can do something.
        .pan_enabled(move || {
            input_allowed(interactive, interactive_prop)
                && (pan_on_drag.get()
                    || (elements_selectable.get()
                        && (selection_on_drag.get()
                            || selection_key_code.get().is_some_and(|spec| {
                                spec.codes().iter().any(|code| !code.is_empty())
                            }))))
        })
        .on_layout(move |_bounds: &Bounds<Points>| {
            // A pan reports its origin in the surface's points; the canvas's
            // own origin turns it into the point in this view.
            let measure_ref = measure_ref;
            spawn(async move {
                if let Some(measured) = measure_ref.measure().await {
                    page_origin.replace(Point {
                        x: f64::from(measured.page.x.0),
                        y: f64::from(measured.page.y.0),
                    });
                }
            });
        })
        // Pan events carry no modifiers on this platform: the start press is
        // the stand-in a box selection reads for its multi and selection keys.
        .on_press_down(move |event: &PressEvent| {
            press_modifiers.replace(event.modifiers);
            press_multi.replace(multi_modifier(
                event.modifiers,
                multi_selection_key_code.get_untracked().as_ref(),
            ));
        });

    // The delete key is a global shortcut, the way the reference's
    // `deleteKeyCode` is: it fires with the canvas in view whatever holds
    // the keyboard focus. The default Backspace also accepts Delete.
    if let Some(spec) = delete_key_code.get() {
        let mut keys: Vec<String> = Vec::new();
        for code in spec.codes() {
            if code.is_empty() {
                continue;
            }

            keys.push(code.clone());

            // The default Backspace also accepts Delete.
            if code.eq_ignore_ascii_case("backspace") {
                keys.push("delete".to_owned());
            }
        }

        // An app can name any keystroke: skip the ones the platform cannot
        // bind instead of panicking the view, and register each once.
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let keys: Vec<String> = keys
            .into_iter()
            .filter(|key| seen.insert(key.clone()))
            .filter(|key| {
                let Ok(stroke) = nsh_core::keymap::Keystroke::parse(key, os()) else {
                    return false;
                };

                stroke.reserved(os()).is_none()
            })
            .collect();

        for key in keys {
            let key_controller = key_controller.clone();
            let key_emit = Rc::clone(&key_emit);
            let delete_defaults = delete_defaults.clone();

            on_key(&key, move |_keys: &str| {
                // Upstream deletes whatever is selected; delete_set applies
                // the per-item deletable gates.
                let set = delete_set(
                    &nodes.get_untracked(),
                    &edges.get_untracked(),
                    &selected_ids.get_untracked(),
                    delete_defaults.as_ref(),
                );

                if set.nodes.is_empty() && set.edges.is_empty() {
                    return;
                }

                let announce = if disable_keyboard_a11y.get_untracked() {
                    None
                } else {
                    Some(aria.get_untracked())
                };

                request_delete(
                    key_controller.clone(),
                    nodes,
                    edges,
                    selected_ids,
                    DeleteGuard {
                        veto: before_delete.get_untracked(),
                        announced: deletion_announced,
                        announce,
                        defaults: delete_defaults.clone(),
                    },
                    &key_emit,
                    set,
                );
            });
        }
    }

    // The arrow keys move the selection: five flow points, four times that
    // with Shift, and one grid cell per press when snapping. A text field
    // keeps its own arrows (the platform's key guard).
    if !disable_keyboard_a11y.get() {
        let arrows = [
            ("up", 0.0, -5.0, "up"),
            ("down", 0.0, 5.0, "down"),
            ("left", -5.0, 0.0, "left"),
            ("right", 5.0, 0.0, "right"),
        ];
        let move_snap = props.snap_to_grid;
        let move_draggable = props.nodes_draggable;
        let move_grid = props.snap_grid;
        let move_extent = props.node_extent;
        let move_origin = node_origin;

        for (key, dx, dy, direction) in arrows {
            for (shifted, factor) in [(false, 1.0), (true, 4.0)] {
                let stroke = if shifted {
                    format!("shift+{key}")
                } else {
                    key.to_owned()
                };
                let move_controller = key_controller.clone();
                let move_aria = aria;

                on_key(&stroke, move |_keys: &str| {
                    // A gesture's own commit owns the positions while it runs.
                    if drag_state.get_untracked().is_some() || box_gesture.get_untracked().is_some()
                    {
                        return;
                    }

                    let target = MoveTarget {
                        controller: move_controller.clone(),
                        nodes,
                        node_origin: move_origin,
                        selection: selected_ids,
                        draggable: move_draggable.get_untracked(),
                        snap: move_snap.get_untracked(),
                        grid: move_grid.get_untracked(),
                        extent: move_extent.get_untracked().and_then(Extent::rect),
                    };

                    let Some(commit) = target.move_selected(dx, dy, factor) else {
                        return;
                    };

                    if !disable_keyboard_a11y.get_untracked() {
                        announce_for_accessibility(
                            move_aria
                                .get_untracked()
                                .move_text(direction, commit.x, commit.y),
                        );
                    }
                });
            }
        }
    }

    // A native pinch multiplies the bound value, so it must not be bound at
    // all when zoom_on_pinch is off.
    if zoom_on_pinch.get() {
        root = root.pinch_value(&zoom);
    }

    root = root
        .on_pan_start(move |event: &PanEvent| {
            // A locked canvas never opens a pan: no live translation, no
            // `MoveStart`.
            if !input_allowed(interactive, interactive_prop) {
                gesture_gate.set(0.0);
                return;
            }

            pan_focus_ref.focus();

            let origin = Point {
                x: f64::from(event.origin.x.0) - page_origin.with(|origin| origin.x),
                y: f64::from(event.origin.y.0) - page_origin.with(|origin| origin.y),
            };
            let flow = viewport.get_untracked().screen_to_flow(origin);

            // A second pointer while a box runs must not start a pan.
            if box_gesture.get_untracked().is_some() {
                return;
            }

            // A box starts on the pane. A drag that starts on a node that
            // cannot drag keeps panning the view, as it falls through to the
            // canvas today.
            let selection_key = selection_key_code.get_untracked();
            let held = press_modifiers.with(|modifiers| *modifiers);
            let boxed = input_allowed(interactive, interactive_prop)
                && elements_selectable.get_untracked()
                && (selection_on_drag.get_untracked()
                    || selection_modifier(held, selection_key.as_ref()))
                && box_gesture.get_untracked().is_none()
                && !pan_hub.point_on_node(flow)
                && !pan_hub.point_on_handle(flow);

            if boxed {
                box_start_x.set(points(flow.x));
                box_start_y.set(points(flow.y));
                box_gesture.set(Some(BoxGesture {
                    start: flow,
                    multi: press_multi.with(|multi| *multi),
                }));
                deferred_scope(
                    cx,
                    NshFlowViewEvent::SelectionStart(PaneEvent { position: flow }),
                );
                gesture_gate.set(0.0);
                pan_start_auto(AutoPanStart {
                    value_x: gesture_x,
                    value_y: gesture_y,
                    origin,
                    pan: auto_pan_on_selection.get_untracked(),
                    connection: None,
                });
                return;
            }

            if !pan_on_drag.get_untracked() {
                // The gesture was claimed for the selection key; without the
                // key held it does nothing, and the view must not move.
                gesture_gate.set(0.0);
                return;
            }

            gesture_gate.set(1.0);
            pan_open.replace(true);
            cx.emit(NshFlowViewEvent::MoveStart(MoveEvent {
                viewport: viewport.get_untracked(),
            }));
        })
        .on_pan_end(move |event: &PanEvent| {
            let started = pan_open.replace(false);
            let had_box = box_gesture.get_untracked().is_some();

            // Only a gesture this view claimed owns the auto-pan offset: a
            // handle's connection gesture ends on its own view.
            let auto_offset = if started || had_box {
                pan_end_auto()
            } else {
                Point::default()
            };

            if !input_allowed(interactive, interactive_prop) {
                batch(|| {
                    box_gesture.set(None);
                    gesture_x.set(0.0);
                    gesture_y.set(0.0);
                    gesture_gate.set(1.0);
                });

                if had_box {
                    let point = Point {
                        x: f64::from(event.origin.x.0) - page_origin.with(|origin| origin.x),
                        y: f64::from(event.origin.y.0) - page_origin.with(|origin| origin.y),
                    };
                    let flow = viewport.get_untracked().screen_to_flow(point);
                    deferred_scope(
                        cx,
                        NshFlowViewEvent::SelectionEnd(PaneEvent { position: flow }),
                    );
                }

                // The pan announced its start before the lock landed, so it
                // still reports its end at the viewport it reached.
                if started {
                    cx.emit(NshFlowViewEvent::MoveEnd(MoveEvent {
                        viewport: viewport.get_untracked(),
                    }));
                }
                return;
            }

            if let Some(boxed) = box_gesture.get_untracked() {
                let zoom = viewport.get_untracked().zoom;
                let scale = if zoom > 0.0 { zoom } else { 1.0 };
                let end = Point {
                    x: boxed.start.x
                        + (f64::from(event.value_x.unwrap_or(0.0)) - auto_offset.x) / scale,
                    y: boxed.start.y
                        + (f64::from(event.value_y.unwrap_or(0.0)) - auto_offset.y) / scale,
                };

                batch(|| {
                    box_gesture.set(None);
                    gesture_x.set(0.0);
                    gesture_y.set(0.0);
                    gesture_gate.set(1.0);
                });

                deferred_scope(
                    cx,
                    NshFlowViewEvent::SelectionEnd(PaneEvent { position: end }),
                );

                if event.cancelled {
                    return;
                }

                let rect = rect_from_points(boxed.start, end);
                let core =
                    render_core_nodes(&placed.get_untracked(), elements_selectable.get_untracked());
                let mode: CoreSelectionMode = selection_mode.get_untracked().into();
                let covered: BTreeSet<String> = nodes_in_box(&core, rect, Point::default(), mode)
                    .into_iter()
                    .map(|node| node.id.clone())
                    .collect();
                let next_nodes = if boxed.multi {
                    selected_ids
                        .get_untracked()
                        .union(&covered)
                        .cloned()
                        .collect()
                } else {
                    covered
                };

                apply_selection(
                    box_controller.as_ref(),
                    nodes,
                    edges,
                    selected_ids,
                    next_nodes,
                    &BTreeSet::new(),
                );
                return;
            }

            if !pan_on_drag.get_untracked() {
                gesture_x.set(0.0);
                gesture_y.set(0.0);
                gesture_gate.set(1.0);
                return;
            }

            // A gesture that began while the canvas was locked never announced
            // a start, so it reports nothing, not even an end.
            if !started {
                gesture_x.set(0.0);
                gesture_y.set(0.0);
                gesture_gate.set(1.0);
                return;
            }

            let current = viewport.get_untracked();
            let offset_x = f64::from(event.value_x.unwrap_or(0.0));
            let offset_y = f64::from(event.value_y.unwrap_or(0.0));
            let final_viewport = apply(Viewport {
                x: current.x + offset_x,
                y: current.y + offset_y,
                zoom: current.zoom,
            });

            // The viewport holds the gesture's translation now; the bound
            // values return to zero for the next gesture.
            gesture_x.set(0.0);
            gesture_y.set(0.0);

            let event = MoveEvent {
                viewport: final_viewport,
            };
            cx.emit(NshFlowViewEvent::Move(event.clone()));
            cx.emit(NshFlowViewEvent::MoveEnd(event));
        })
        .on_wheel(move |event: &WheelEvent| {
            if !input_allowed(interactive, interactive_prop) {
                return;
            }

            let current = viewport.get_untracked();
            let anchor = Point {
                x: f64::from(event.position.x.0),
                y: f64::from(event.position.y.0),
            };
            let wheel_points = event.delta.points(Points(16.0));

            deferred(
                &wheel_emit,
                NshFlowViewEvent::PaneScroll(crate::bridge::PaneScrollEvent {
                    position: current.screen_to_flow(anchor),
                    delta: Point {
                        x: f64::from(wheel_points.x.0),
                        y: f64::from(wheel_points.y.0),
                    },
                }),
            );

            // An activation key gates the wheel: unset leaves the gesture
            // always available, set requires the named modifier on the event.
            let zooming = zoom_activation_key_code
                .get_untracked()
                .as_ref()
                .is_none_or(|spec| spec_matches(event.modifiers, spec));
            let panning = pan_activation_key_code
                .get_untracked()
                .as_ref()
                .is_none_or(|spec| spec_matches(event.modifiers, spec));

            // A Control-wheel is a trackpad pinch on some platforms, so it
            // zooms even when the wheel otherwise pans.
            let next = if event.modifiers.ctrl {
                if !zoom_on_pinch.get_untracked() || !zooming {
                    return;
                }

                let target = wheel_zoom_target(current.zoom, event.delta, true, os() == Os::MacOs);
                current.zoomed_around(anchor, target, &limits)
            } else if pan_on_scroll.get_untracked() && panning {
                let (delta_x, delta_y) =
                    wheel_pan_delta(event.delta, pan_on_scroll_mode.get_untracked());
                let speed = pan_on_scroll_speed.get_untracked();

                Viewport {
                    x: current.x - (delta_x / current.zoom) * speed,
                    y: current.y - (delta_y / current.zoom) * speed,
                    zoom: current.zoom,
                }
            } else if zoom_on_scroll.get_untracked() && zooming {
                let target = wheel_zoom_target(current.zoom, event.delta, false, os() == Os::MacOs);
                current.zoomed_around(anchor, target, &limits)
            } else {
                return;
            };

            if !viewport_changed(current, next) {
                return;
            }

            let final_viewport = apply(next);
            let event = MoveEvent {
                viewport: final_viewport,
            };

            if !wheel_active.replace(true) {
                cx.emit(NshFlowViewEvent::MoveStart(event.clone()));
            }

            cx.emit(NshFlowViewEvent::Move(event));

            // One timer per wheel; only the newest generation reports the
            // end, so a stale timer ends quietly and its task ends with it.
            let generation = wheel_burst.get() + 1;
            wheel_burst.replace(generation);
            let burst = wheel_burst;
            let active = wheel_active;
            let target = viewport;
            let emit = Rc::clone(&emit_timer);

            set_timeout(WHEEL_END_DEBOUNCE, move || {
                if burst.get() != generation {
                    return;
                }

                active.replace(false);
                emit(NshFlowViewEvent::MoveEnd(MoveEvent {
                    viewport: target.get_untracked(),
                }));
            });
        })
        // A pinch delta is the scale change since the last event and
        // `pinch_value` multiplies the value the gesture started from; the
        // final apply settles the viewport from the gesture's scale factor.
        .on_pinch(move |event: &PinchEvent| {
            if !zoom_on_pinch.get_untracked() || !input_allowed(interactive, interactive_prop) {
                return;
            }

            let current = viewport.get_untracked();
            let next_zoom =
                limits.clamp_zoom(pinch_step_zoom(current.zoom, f64::from(event.delta.0)));

            if (next_zoom - current.zoom).abs() < 0.0001 {
                return;
            }

            let anchor = Point {
                x: f64::from(event.position.x.0),
                y: f64::from(event.position.y.0),
            };
            let final_viewport = apply(current.zoomed_around(anchor, next_zoom, &limits));
            cx.emit(NshFlowViewEvent::Move(MoveEvent {
                viewport: final_viewport,
            }));
        })
        .on_pinch_start(move |_event: &GestureEvent| {
            if !zoom_on_pinch.get_untracked() || !input_allowed(interactive, interactive_prop) {
                return;
            }

            pinch_start.set(viewport.get_untracked());
            pinch_open.replace(true);
            cx.emit(NshFlowViewEvent::MoveStart(MoveEvent {
                viewport: viewport.get_untracked(),
            }));
        })
        .on_pinch_end(move |event: &GestureEvent| {
            if !zoom_on_pinch.get_untracked() || !input_allowed(interactive, interactive_prop) {
                // A pinch that started before the lock still reports its end,
                // so the pair stays balanced.
                if pinch_open.replace(false) {
                    cx.emit(NshFlowViewEvent::MoveEnd(MoveEvent {
                        viewport: viewport.get_untracked(),
                    }));
                }
                return;
            }

            if !pinch_open.replace(false) {
                // The pinch began while the canvas was locked: it never
                // announced a start, so it reports nothing.
                return;
            }

            let final_viewport = apply(pinch_end_viewport(
                pinch_start.get_untracked(),
                f64::from(event.value),
                size.get_untracked(),
                &limits,
            ));

            let event = MoveEvent {
                viewport: final_viewport,
            };
            cx.emit(NshFlowViewEvent::Move(event.clone()));
            cx.emit(NshFlowViewEvent::MoveEnd(event));
        })
        .on_press(move |event: &PressEvent| {
            if !input_allowed(interactive, interactive_prop) {
                return;
            }

            press_focus_ref.focus();
            focused_node.set(None);
            focused_edge.set(None);
            // The pane takes the focus from the node under the pointer, so a
            // record the node's press left behind must not outlive it.
            pointer_focus.replace(None);

            let flow = viewport.get_untracked().screen_to_flow(Point {
                x: f64::from(event.position.x.0),
                y: f64::from(event.position.y.0),
            });

            // An armed click connection consumes the press before the pane
            // sees it.
            let armed = press_hub
                .state()
                .get_untracked()
                .is_some_and(|active| active.click);
            press_hub.press_outside(flow);

            // A handle claims its press before the node does.
            if !armed && press_hub.point_on_handle(flow) {
                return;
            }

            // Only the pane's double press zooms: a double press on a node
            // or handle belongs to that element.
            if armed || press_hub.point_on_node(flow) {
                return;
            }

            // An edge under the pointer takes the press: it selects (or
            // toggles with a multi modifier) even on a double press, which
            // only zooms over empty pane.
            // Per-item selectability wins over the view switch, so the
            // resolver runs even when the global gate is off.
            let width = edge_interaction_width
                .get_untracked()
                .filter(|width| width.is_finite() && *width >= 0.0)
                .unwrap_or(DEFAULT_EDGE_INTERACTION_WIDTH);

            let hit_edge = edge_at_flow_point(
                &placed.get_untracked(),
                &edges.get_untracked(),
                press_hub.registry(),
                press_defaults.as_ref(),
                flow,
                width,
                elements_selectable.get_untracked(),
            );

            if let Some(edge_id) = hit_edge {
                if let Some(payload) = edges
                    .get_untracked()
                    .into_iter()
                    .find(|edge| edge.id == edge_id)
                {
                    let mut events = vec![NshFlowViewEvent::EdgeClick(
                        crate::bridge::EdgePointerEvent {
                            edge: payload.clone(),
                        },
                    )];

                    if event.clicks == 2 {
                        events.push(NshFlowViewEvent::EdgeDoubleClick(
                            crate::bridge::EdgePointerEvent { edge: payload },
                        ));
                    }

                    deferred_seq(&pane_emit, events);
                }

                let multi = multi_modifier(
                    event.modifiers,
                    multi_selection_key_code.get_untracked().as_ref(),
                );
                let current: BTreeSet<String> = selected_edge_ids(&edges.get_untracked());
                let next = if multi {
                    toggle_id(current, edge_id)
                } else {
                    BTreeSet::from([edge_id])
                };

                if box_gesture.get_untracked().is_none() {
                    apply_selection(
                        press_controller.as_ref(),
                        nodes,
                        edges,
                        selected_ids,
                        BTreeSet::new(),
                        &next,
                    );
                }

                return;
            }

            if event.clicks == 2 {
                if zoom_on_double_click.get_untracked() {
                    let current = viewport.get_untracked();
                    apply_animated(current.zoomed_around(
                        Point {
                            x: f64::from(event.position.x.0),
                            y: f64::from(event.position.y.0),
                        },
                        current.zoom * 2.0,
                        &limits,
                    ));
                }

                return;
            }

            // On empty pane, a press clears the selection; a box gesture
            // keeps its own committed result.
            if elements_selectable.get_untracked() && box_gesture.get_untracked().is_none() {
                apply_selection(
                    press_controller.as_ref(),
                    nodes,
                    edges,
                    selected_ids,
                    BTreeSet::new(),
                    &BTreeSet::new(),
                );
            }

            cx.emit(NshFlowViewEvent::PanePress(PaneEvent { position: flow }));
        })
        .on_context_menu(move |event: &ContextMenuEvent| {
            if !input_allowed(interactive, interactive_prop) {
                return;
            }

            let flow = viewport.get_untracked().screen_to_flow(Point {
                x: f64::from(event.position.x.0),
                y: f64::from(event.position.y.0),
            });
            let current_nodes = nodes.get_untracked();
            let placed_nodes = placed.get_untracked();
            let selected = selected_ids.get_untracked();

            let selection_payload = || crate::bridge::SelectionContextMenuEvent {
                nodes: current_nodes
                    .iter()
                    .filter(|node| selected.contains(&node.id))
                    .cloned()
                    .collect(),
                position: flow,
            };

            if let Some(hit) = node_at_flow_point(&placed_nodes, flow) {
                let Some(node) = current_nodes.iter().find(|node| node.id == hit.id).cloned()
                else {
                    return;
                };

                let mut events = vec![NshFlowViewEvent::NodeContextMenu(
                    crate::bridge::NodeContextMenuEvent {
                        node: node.clone(),
                        position: flow,
                    },
                )];

                if selected.contains(&node.id) {
                    events.push(NshFlowViewEvent::SelectionContextMenu(selection_payload()));
                }

                deferred_seq(&context_emit, events);
                return;
            }

            let width = edge_interaction_width
                .get_untracked()
                .filter(|width| width.is_finite() && *width >= 0.0)
                .unwrap_or(DEFAULT_EDGE_INTERACTION_WIDTH);
            let hit_edge = edge_at_flow_point(
                &placed_nodes,
                &edges.get_untracked(),
                context_hub.registry(),
                context_defaults.as_ref(),
                flow,
                width,
                elements_selectable.get_untracked(),
            );

            if let Some(edge) =
                hit_edge.and_then(|id| edges.get_untracked().into_iter().find(|edge| edge.id == id))
            {
                deferred(
                    &context_emit,
                    NshFlowViewEvent::EdgeContextMenu(crate::bridge::EdgeContextMenuEvent {
                        edge,
                        position: flow,
                    }),
                );
                return;
            }

            let mut events = Vec::new();
            if !selected.is_empty() {
                events.push(NshFlowViewEvent::SelectionContextMenu(selection_payload()));
            }
            events.push(NshFlowViewEvent::PaneContextMenu(PaneEvent {
                position: flow,
            }));
            deferred_seq(&context_emit, events);
        });

    // Development diagnostics: unknown node and edge types, and a parent
    // extent with no parent to clamp into. Each case and kind is reported
    // once per handler; replacing the handler replays the live ones.
    {
        let on_error = props.on_error;
        let node_registry = node_types;
        let edge_registry = edge_types;
        let reported = stored(BTreeSet::<String>::new());
        let seen_handler = stored(Option::<ErrorHandler>::None);

        effect(move || {
            let Some(handler) = on_error.get() else {
                return;
            };

            // A new handler has not seen anything yet.
            if seen_handler.with(|seen| seen.as_ref() != Some(&handler)) {
                seen_handler.replace(Some(handler.clone()));
                reported.with(BTreeSet::clear);
            }

            let node_list = nodes.get();
            let edge_list = edges.get();
            let known_nodes = node_registry.get();
            let known_edges = edge_registry.get();
            let ids: BTreeSet<&str> = node_list.iter().map(|node| node.id.as_str()).collect();
            let mut live: BTreeSet<String> = BTreeSet::new();

            for node in &node_list {
                if let Some(kind) = node.kind.as_deref()
                    && !built_in_kind_name(kind)
                    && !known_nodes.iter().any(|entry| entry.kind == kind)
                {
                    let key = format!("node:{kind}");

                    live.insert(key.clone());
                    report_once(
                        reported,
                        &handler,
                        &key,
                        FlowError::new(
                            FlowErrorCode::UnknownNodeType,
                            format!(
                                "Node type \"{kind}\" not found. Using fallback type \"default\"."
                            ),
                        ),
                    );
                }

                // The reference reports a missing parent, and an expanding
                // child is never clamped, so it reports neither.
                let missing_parent = node
                    .parent_id
                    .as_deref()
                    .is_none_or(|parent| !ids.contains(parent));

                if node.extent == Some(NodeExtent::Parent) && !node.expand_parent && missing_parent
                {
                    let key = format!("extent:{}", node.id);

                    live.insert(key.clone());
                    report_once(
                        reported,
                        &handler,
                        &key,
                        FlowError::new(
                            FlowErrorCode::ParentExtentWithoutParent,
                            "Only child nodes can use a parent extent.",
                        ),
                    );
                }
            }

            for edge in &edge_list {
                if let Some(name) = edge.edge_type.as_deref()
                    && !built_in_edge_type_name(name)
                    && !known_edges.iter().any(|entry| entry.kind == name)
                {
                    let key = format!("edge:{name}");

                    live.insert(key.clone());
                    report_once(
                        reported,
                        &handler,
                        &key,
                        FlowError::new(
                            FlowErrorCode::UnknownEdgeType,
                            format!(
                                "Edge type \"{name}\" not found. Using fallback type \"default\"."
                            ),
                        ),
                    );
                }
            }

            // Forget a case that no longer applies, so a later regression
            // reports again.
            reported.with(|seen| seen.retain(|key| live.contains(key)));
        });
    }

    // Changeset callbacks diff every committed node/edge list against the
    // previous one inside the node layer, which re-runs on each commit.
    let previous_nodes = stored(Vec::<NodeRender>::new());
    let previous_edges = stored(Vec::<EdgeRender>::new());
    let changes_ready = stored(false);

    // The grid is the first painted layer: behind the edges and the nodes,
    // and moved by the same animated transform, so it follows a gesture
    // natively. It covers the visible rectangle plus overscan, and the
    // committed viewport recenters it when a gesture ends.
    root = root.child(
        // The grid sits inside the same gesture translation as the graph, so a
        // pan moves it with the nodes; the committed viewport recenters its
        // overscanned area when the gesture ends.
        view()
            .absolute()
            .inset_0()
            .origin_top_left()
            .bind_translate_x(&auto_gesture_x)
            .bind_translate_y(&auto_gesture_y)
            .pointer_events(PointerEvents::None)
            .child(
                canvas(move || {
                    let Some(spec) = background.get().last().copied() else {
                        return Painter::new();
                    };

                    let current = viewport.get();
                    let (width, height) = size.get();
                    let visible = visible_flow_rect(current, (width, height));

                    paint_background(
                        Painter::new(),
                        spec,
                        &pan_x,
                        &pan_y,
                        &zoom,
                        visible,
                        current.zoom,
                    )
                })
                .absolute()
                .inset_0()
                .pointer_events(PointerEvents::None),
            ),
    );

    root.child(
        // The root gesture's live translation: a background pan moves both
        // layers with it, while a selection box keeps it at zero and moves
        // only the marquee's corners.
        view()
            .absolute()
            .inset_0()
            .origin_top_left()
            .bind_translate_x(&auto_gesture_x)
            .bind_translate_y(&auto_gesture_y)
            .child(
                canvas(paint)
                    .absolute()
                    .inset_0()
                    .on_layout(move |bounds: &Bounds<Points>| {
                        let next = (
                            f64::from(bounds.size.width.0),
                            f64::from(bounds.size.height.0),
                        );

                        if size.get_untracked() != next {
                            size.set(next);
                        }

                        if let Some(handle) = &size_controller {
                            handle.with_mut(|flow| flow.set_view_size(next.0, next.1));
                        }

                        // The first layout is the viewport's initialization:
                        // report it once, after any initial fit.
                        let announce_init = || {
                            if !init_done.replace(true) {
                                deferred(
                                    &init_emit,
                                    NshFlowViewEvent::Init(crate::bridge::InitEvent {
                                        viewport: viewport.get_untracked(),
                                    }),
                                );
                            }
                        };

                        if !fitted.with(|done| *done) && props.fit_view.get_untracked() {
                            let options = props.fit_view_options.get_untracked();
                            let nodes_now = placed.get_untracked();
                            let include_hidden = options
                                .as_ref()
                                .and_then(|options| options.include_hidden_nodes)
                                .unwrap_or(false);

                            if let Some(bounds) = fit_bounds(&nodes_now, include_hidden) {
                                let padding = fit_padding(
                                    options.as_ref().and_then(|options| options.padding),
                                );
                                let range = fit_zoom_range(
                                    &limits,
                                    options.as_ref().and_then(|options| options.min_zoom),
                                    options.as_ref().and_then(|options| options.max_zoom),
                                );
                                let animate = options
                                    .as_ref()
                                    .and_then(|options| options.animate)
                                    .unwrap_or(false);

                                if let Some(fitted_viewport) =
                                    get_viewport_for_bounds(bounds, next.0, next.1, &range, padding)
                                {
                                    fitted.with(|done| *done = true);

                                    // The same fold the button and gestures use:
                                    // it writes through a controller, reports
                                    // `ViewportChange`, and settles the layers.
                                    if animate {
                                        apply_animated(fitted_viewport);
                                    } else {
                                        apply(fitted_viewport);
                                    }
                                }
                            }
                        }

                        announce_init();
                    }),
            )
            .child(
                view()
                    .absolute()
                    .inset_0()
                    .origin_top_left()
                    .bind_translate_x(&pan_x)
                    .bind_translate_y(&pan_y)
                    .bind_scale(&zoom)
                    .child(dynamic({
                        let render_node = props.render_node;
                        let changes_emit = Rc::clone(&node_emit);
                        let nodes_draggable = props.nodes_draggable;
                        let select_nodes_on_drag = props.select_nodes_on_drag;
                        let snap_to_grid = props.snap_to_grid;
                        let snap_grid = props.snap_grid;
                        let node_extent = props.node_extent;
                        let start_controller = controller;
                        let end_controller = start_controller.clone();
                        let dragging_flag = dragging;
                        let selection = selected_ids;
                        let reconnect_hub = connection_hub.clone();
                        let reconnect_edges = edges;
                        let culling = visible_rect;
                        let selectable = elements_selectable;
                        let elevate_nodes = elevate_nodes_on_select;
                        let press_nodes = nodes;
                        let press_edges = edges;
                        let press_selection = selected_ids;
                        let press_controller = start_controller.clone();
                        let keyboard_node_refs = Rc::clone(&node_refs);
                        let focus_apply = apply_animated;
                        let press_cx = cx;

                        move || {
                            let renderer = render_node.get();
                            let type_registry = node_types.get();
                            let _connectable_global = nodes_connectable.get();
                            let global_draggable = nodes_draggable.get();
                            let current = nodes.get();
                            let current_edges_for_changes = edges.get();
                            let had_previous = changes_ready.replace(true);
                            let old_nodes = previous_nodes.replace(current.clone());
                            let old_edges =
                                previous_edges.replace(current_edges_for_changes.clone());

                            if had_previous {
                                let node_changes = node_changes_between(&old_nodes, &current);
                                if !node_changes.is_empty() {
                                    deferred(
                                        &changes_emit,
                                        NshFlowViewEvent::NodesChange(node_changes),
                                    );
                                }

                                let edge_changes =
                                    edge_changes_between(&old_edges, &current_edges_for_changes);
                                if !edge_changes.is_empty() {
                                    deferred(
                                        &changes_emit,
                                        NshFlowViewEvent::EdgesChange(edge_changes),
                                    );
                                }
                            }
                            let visible = culling();

                            let mut items: Vec<AnyElement> = Vec::new();

                            // Selected edges show one invisible hit view at
                            // each end; dragging one reconnects that end while
                            // the other stays fixed.
                            if edges_reconnectable {
                                for edge in reconnect_edges.get().iter().filter(|edge| {
                                    edge.selected && edge_reconnectable(edge, edges_reconnectable)
                                }) {
                                    let source = reconnect_hub.reconnect_endpoint(
                                        &edge.source,
                                        HandleKind::Source,
                                        edge.source_handle.as_deref(),
                                    );
                                    let target = reconnect_hub.reconnect_endpoint(
                                        &edge.target,
                                        HandleKind::Target,
                                        edge.target_handle.as_deref(),
                                    );

                                    let (Some(source), Some(target)) = (source, target) else {
                                        continue;
                                    };

                                    items.push(reconnect_endpoint_view(
                                        &reconnect_hub,
                                        edge,
                                        &target,
                                        &source,
                                        reconnect_radius,
                                        conn_x,
                                        conn_y,
                                    ));
                                    items.push(reconnect_endpoint_view(
                                        &reconnect_hub,
                                        edge,
                                        &source,
                                        &target,
                                        reconnect_radius,
                                        conn_x,
                                        conn_y,
                                    ));
                                }
                            }

                            let current_ids: BTreeSet<String> =
                                current.iter().map(|node| node.id.clone()).collect();
                            gates.with(|map| map.retain(|id, _| current_ids.contains(id)));

                            let current_placed = placed.get();

                            // A visible child forces its ancestors into the
                            // set for depth ordering; a hidden node draws
                            // nothing either way.
                            let mut visible_ids: BTreeSet<String> = current_placed
                                .iter()
                                .filter(|node| {
                                    !node.hidden
                                        && visible.is_none_or(|rect| {
                                            rect_has_area(rect) && node_visible(node, rect)
                                        })
                                })
                                .map(|node| node.id.clone())
                                .collect();
                            let mut frontier: Vec<String> = visible_ids.iter().cloned().collect();

                            while let Some(id) = frontier.pop() {
                                let parent = current_placed
                                    .iter()
                                    .find(|node| node.id == id)
                                    .and_then(|node| node.parent_id.clone());

                                if let Some(parent) = parent
                                    && visible_ids.insert(parent.clone())
                                {
                                    frontier.push(parent);
                                }
                            }

                            // Parents build before children, and selected nodes
                            // build last within their depth, so a parent is never
                            // buried under its own child. The selection signal is
                            // read untracked for the same reason the border binding
                            // is: a tracked read would re-run this island at a drag
                            // start and orphan the claimed pan.
                            // An ancestor may be in the set only to keep the
                            // depth order; a hidden one still draws nothing,
                            // as the reference's hidden node renders nothing.
                            let mut visible_nodes: Vec<&NodeRender> = current_placed
                                .iter()
                                .filter(|node| visible_ids.contains(&node.id) && !node.hidden)
                                .collect();
                            let elevated = elevate_nodes.get();
                            let selected = selection.get_untracked();
                            sort_nodes_for_paint(
                                &mut visible_nodes,
                                z_index_mode.get(),
                                elevated,
                                &selected,
                                &current_placed,
                            );

                            // Only a mounted node has a focus stop, so only it
                            // keeps a focus handle: a culled or deleted node must
                            // not leave a stale one behind, and arrow navigation
                            // must not target a stop that is not there.
                            let mounted_ids: BTreeSet<&str> =
                                visible_nodes.iter().map(|node| node.id.as_str()).collect();
                            keyboard_node_refs
                                .borrow_mut()
                                .retain(|id, _| mounted_ids.contains(id.as_str()));

                            for node in visible_nodes {
                                let bounds = node_bounds(node);
                                let node_id = node.id.clone();
                                let handle_node = node.id.clone();
                                let ref_node_id = node.id.clone();
                                let press_ref_id = node.id.clone();
                                let node_ref = element_ref();
                                let key_refs = Rc::clone(&keyboard_node_refs);
                                key_refs.borrow_mut().insert(ref_node_id.clone(), node_ref);
                                // Untracked reads only: a tracked `selection.get()`
                                // here would re-run this island when a drag start
                                // selects the node, recreating the views the native
                                // pan claimed and orphaning the gesture. The border
                                // and the a11y state track `selection` themselves.
                                let label = accessible_label(
                                    node.aria_label.as_deref(),
                                    aria.get().node_label(&node_id),
                                );
                                let draggable = node_draggable(node, global_draggable);
                                let ref_label = label.clone();
                                let node_gates = node.clone();
                                let focus_gates = node_gates.clone();

                                // This run's gate; a committed drag makes the
                                // region run again with every gate at zero.
                                let gate = animated_value(0.0);
                                gates.with(|map| {
                                    map.insert(node_id.clone(), gate);
                                });
                                let offset_x = drag_flow_x.mul(&gate);
                                let offset_y = drag_flow_y.mul(&gate);
                                let event_node = node.clone();
                                let press_emit = Rc::clone(&node_emit);
                                let node_armed_hub = armed_press_hub.clone();
                                let node_armed_viewport = viewport;

                                // A registered node kind wins over the single
                                // renderer; an unknown kind falls through to
                                // it, then to the built-in box.
                                let node_renderer = node
                                    .kind
                                    .as_deref()
                                    .and_then(|kind| {
                                        type_registry.iter().rev().find(|entry| entry.kind == kind)
                                    })
                                    .map(|entry| entry.renderer.clone())
                                    .or_else(|| renderer.clone());

                                // The built-in kinds only matter when no
                                // renderer draws the node.
                                let built_in = if node_renderer.is_none() {
                                    BuiltInKind::of(node.kind.as_deref())
                                } else {
                                    BuiltInKind::Default
                                };

                                let content = match node_renderer.as_ref() {
                                    Some(renderer) => renderer
                                        .render(node.id.clone(), node.clone())
                                        .into_element(),
                                    None => text(node.label.clone())
                                        .text_size(move || {
                                            px(points(tokens::number(
                                                tokens::CHROME_TEXT_SIZE,
                                                12.0,
                                            )))
                                        })
                                        .text_color(move || {
                                            tokens::color(tokens::NODE_FOREGROUND, || {
                                                theme().card_foreground
                                            })
                                        })
                                        .into_element(),
                                };

                                // The box, not its content, is what a drag
                                // presses: a native text child would win hit
                                // testing on the desktop and keep the pan from
                                // starting on the node.
                                let mut inner = view()
                                    .absolute()
                                    .inset_0()
                                    .p(px(points(tokens::number(tokens::CHROME_PADDING, 10.0))));

                                if node_renderer.is_none() && built_in != BuiltInKind::Group {
                                    inner = inner.items_center().justify_center();
                                }

                                let border_selected = node_id.clone();
                                let press = node_id.clone();
                                let press_entry_selection = press_selection;
                                let press_entry_controller = press_controller.clone();
                                let halo_selected = node_id.clone();
                                let halo_group = built_in == BuiltInKind::Group;
                                let accessibility_selected = node_id;
                                let node_role = node.aria_role.clone();
                                let box_view = view()
                                    .absolute()
                                    .inset_0()
                                    .rounded(move || {
                                        px(points(tokens::number(
                                            tokens::CHROME_RADIUS,
                                            f64::from(theme().radius.0),
                                        )))
                                    })
                                    .border_1()
                                    .border_color(move || {
                                        if built_in == BuiltInKind::Group {
                                            AdaptiveColor::from(Ink::TRANSPARENT)
                                        } else if selection.get().contains(&border_selected) {
                                            tokens::color(tokens::NODE_BORDER_SELECTED, || {
                                                theme().primary
                                            })
                                        } else {
                                            tokens::color(tokens::NODE_BORDER, || theme().border)
                                        }
                                    })
                                    .bg(move || {
                                        if built_in == BuiltInKind::Group {
                                            AdaptiveColor::from(Ink::TRANSPARENT)
                                        } else {
                                            tokens::color(tokens::NODE_BACKGROUND, || theme().card)
                                        }
                                    })
                                    .shadow_sm()
                                    .role(accessible_role(
                                        node_role.as_deref(),
                                        AccessibilityRole::Group,
                                    ))
                                    .label(label)
                                    .accessibility_state(move || AccessibilityState {
                                        selected: selection.get().contains(&accessibility_selected),
                                        ..AccessibilityState::default()
                                    })
                                    // A focus stop with a visible ring: a press and
                                    // the keyboard reach the same node. Arrow keys
                                    // move the focus, Space toggles the node.
                                    .focusable(move || {
                                        !disable_keyboard_a11y.get_untracked()
                                            && node_focusable(
                                                &focus_gates,
                                                nodes_focusable.get_untracked(),
                                            )
                                    })
                                    .element_ref(&node_ref)
                                    .focus_visible(|style| {
                                        style
                                            .outline(px(2.0))
                                            .outline_color(move || theme().ring)
                                            .outline_offset(px(1.0))
                                    })
                                    .on_focus(move |_focused: &()| {
                                        let from_pointer =
                                            pointer_focused(pointer_focus, &ref_node_id);
                                        if disable_keyboard_a11y.get_untracked() {
                                            return;
                                        }

                                        focused_node.set(Some(ref_node_id.clone()));
                                        focused_edge.set(None);

                                        // A pointer press focuses so the keyboard and
                                        // the pointer agree; it reports through the
                                        // selection change, so it neither announces
                                        // the focus nor moves the viewport.
                                        if from_pointer {
                                            return;
                                        }

                                        let spoken = ref_label.clone();
                                        announce_for_accessibility(spoken);

                                        if !auto_pan_on_node_focus.get_untracked() {
                                            return;
                                        }

                                        let current = viewport.get_untracked();
                                        let (width, height) = size.get_untracked();
                                        let visible = visible_flow_rect(current, (width, height));
                                        let inside = bounds.x >= visible.x
                                            && bounds.y >= visible.y
                                            && bounds.x + bounds.width <= visible.x + visible.width
                                            && bounds.y + bounds.height
                                                <= visible.y + visible.height;

                                        if inside {
                                            return;
                                        }

                                        let target = Viewport::centered_on(
                                            Point {
                                                x: bounds.x + bounds.width / 2.0,
                                                y: bounds.y + bounds.height / 2.0,
                                            },
                                            current.zoom,
                                            width,
                                            height,
                                            &limits,
                                        );
                                        focus_apply(target);
                                    })
                                    .bind_translate_x(&offset_x)
                                    .bind_translate_y(&offset_y)
                                    // A press that never pans is a selection press:
                                    // replace, or toggle with a multi modifier.
                                    .on_press(move |event: &PressEvent| {
                                        if !input_allowed(interactive, interactive_prop) {
                                            return;
                                        }

                                        let mut events = vec![NshFlowViewEvent::NodeClick(
                                            crate::bridge::NodePointerEvent {
                                                node: event_node.clone(),
                                            },
                                        )];

                                        if event.clicks == 2 {
                                            events.push(NshFlowViewEvent::NodeDoubleClick(
                                                crate::bridge::NodePointerEvent {
                                                    node: event_node.clone(),
                                                },
                                            ));
                                        }

                                        deferred_seq(&press_emit, events);

                                        // An armed click connection resolves on the
                                        // next press, even when it lands on a node.
                                        let press_flow = node_armed_viewport
                                            .get_untracked()
                                            .screen_to_flow(Point {
                                                x: f64::from(event.position.x.0),
                                                y: f64::from(event.position.y.0),
                                            });

                                        if node_armed_hub
                                            .state()
                                            .get_untracked()
                                            .is_some_and(|active| active.click)
                                        {
                                            node_armed_hub.press_outside(press_flow);
                                            return;
                                        }

                                        pointer_focus.replace(Some(press_ref_id.clone()));
                                        node_ref.focus();

                                        if !node_selectable(&node_gates, selectable.get_untracked())
                                        {
                                            return;
                                        }

                                        // Activation (a keyboard, a screen reader)
                                        // toggles the node like a multi press. A
                                        // pointer press always reports at least one
                                        // click; zero means no pointer.
                                        if event.clicks == 0 {
                                            if disable_keyboard_a11y.get_untracked() {
                                                return;
                                            }
                                            let selected = press_entry_selection.get_untracked();
                                            let next = toggle_id(selected, press.clone());
                                            let edges =
                                                selected_edge_ids(&press_edges.get_untracked());

                                            apply_selection(
                                                press_entry_controller.as_ref(),
                                                press_nodes,
                                                press_edges,
                                                press_entry_selection,
                                                next,
                                                &edges,
                                            );
                                            return;
                                        }

                                        let multi = multi_modifier(
                                            event.modifiers,
                                            multi_selection_key_code.get_untracked().as_ref(),
                                        );
                                        let selected = press_entry_selection.get_untracked();
                                        let is_selected = selected.contains(&press);

                                        let next_nodes = if is_selected {
                                            if !multi {
                                                return;
                                            }

                                            let mut set = selected;
                                            set.remove(&press);
                                            set
                                        } else if multi {
                                            let mut set = selected;
                                            set.insert(press.clone());
                                            set
                                        } else {
                                            BTreeSet::from([press.clone()])
                                        };

                                        let next_edges = if multi {
                                            selected_edge_ids(&press_edges.get_untracked())
                                        } else {
                                            BTreeSet::new()
                                        };

                                        apply_selection(
                                            press_entry_controller.as_ref(),
                                            press_nodes,
                                            press_edges,
                                            press_entry_selection,
                                            next_nodes,
                                            &next_edges,
                                        );
                                    });

                                // Position by layout (`left`/`top`), not a
                                // transform: selectors, accessibility bounds and
                                // pointer hit testing all read layout, and a
                                // transform-only box would report itself at the
                                // layer's origin on the desktop.
                                let mut frame = view()
                                    .absolute()
                                    .left(px(points(bounds.x)))
                                    .top(px(points(bounds.y)))
                                    .w(px(points(bounds.width)))
                                    .h(px(points(bounds.height)))
                                    .key(node.id.clone());

                                let drag_select_override = node.selectable;
                                let drag_hidden = node.hidden;

                                if draggable {
                                    let pressed = node.id.clone();
                                    let start_nodes = nodes;
                                    let start_placed = placed;
                                    let start_state = drag_state;
                                    let start_selection = selected_ids;
                                    let start_dragging = dragging_flag;
                                    let start_gates = gates;
                                    let start_controller = start_controller.clone();
                                    let start_select = select_nodes_on_drag;
                                    let start_selectable = elements_selectable;
                                    let start_cx = cx;
                                    let start_auto = Rc::clone(&start_auto_pan);
                                    let start_auto_origin = page_origin;
                                    let start_auto_pans = auto_pan_on_node_drag;

                                    frame = frame
                                        .pan_values(Some(&drag_x), Some(&drag_y))
                                        .pan_enabled(move || {
                                            input_allowed(interactive, interactive_prop)
                                        })
                                        .on_pan_start(move |event: &PanEvent| {
                                            // At most one drag runs: a second
                                            // pointer must not take the state
                                            // and the end of the first.
                                            if start_state.get_untracked().is_some() {
                                                return;
                                            }

                                            if !input_allowed(interactive, interactive_prop) {
                                                // The platform still tracks the
                                                // gesture's values: hold this
                                                // node still and leave the next
                                                // drag a clean base.
                                                if let Some(gate) = start_gates
                                                    .with(|map| map.get(&pressed).copied())
                                                {
                                                    gate.set(0.0);
                                                }
                                                drag_x.set(0.0);
                                                drag_y.set(0.0);
                                                return;
                                            }

                                            let drag_selectable = !drag_hidden
                                                && drag_select_override
                                                    .unwrap_or(start_selectable.get_untracked());
                                            let select_on_drag =
                                                start_select.get_untracked() && drag_selectable;
                                            let current = start_nodes.get_untracked();
                                            let current_placed = start_placed.get_untracked();
                                            let pressed_selected =
                                                start_selection.get_untracked().contains(&pressed);

                                            // The node layer must not change while
                                            // the native pan is running: the
                                            // selection binding updates the border
                                            // without rebuilding views, and the
                                            // node list waits for the gesture's end.
                                            start_dragging.replace(true);

                                            if !pressed_selected {
                                                select_pressed_node(
                                                    start_controller.as_ref(),
                                                    start_selection,
                                                    &current,
                                                    &pressed,
                                                    select_on_drag,
                                                );
                                            }

                                            let selected = start_selection.get_untracked();
                                            // Reference semantics: a press on an
                                            // unselected node drags only that
                                            // node, even when the press selects
                                            // it; a press on a selected node
                                            // drags the whole selection.
                                            let only_pressed = !pressed_selected;
                                            let global = nodes_draggable.get_untracked();
                                            // The drag set is placed geometry: a
                                            // commit writes absolute boxes and
                                            // converts back to each node's parent.
                                            let items: Vec<DragItem> = current_placed
                                                .iter()
                                                .filter(|node| {
                                                    if only_pressed {
                                                        node.id == pressed
                                                    } else {
                                                        selected.contains(&node.id)
                                                    }
                                                })
                                                .filter(|node| node_draggable(node, global))
                                                .map(|node| DragItem {
                                                    id: node.id.clone(),
                                                    x: node.x,
                                                    y: node.y,
                                                })
                                                .collect();

                                            let Some(node) = current
                                                .iter()
                                                .find(|node| node.id == pressed)
                                                .cloned()
                                            else {
                                                start_dragging.replace(false);
                                                return;
                                            };

                                            if items.is_empty() {
                                                start_dragging.replace(false);
                                                return;
                                            }

                                            let payload_nodes: Vec<NodeRender> = items
                                                .iter()
                                                .filter_map(|item| {
                                                    current
                                                        .iter()
                                                        .find(|node| node.id == item.id)
                                                        .cloned()
                                                        .map(|node| NodeRender {
                                                            selected: selected.contains(&node.id),
                                                            ..node
                                                        })
                                                })
                                                .collect();

                                            // The drag set and everything below it
                                            // follow the shared offset; only the set
                                            // itself is committed, because a child's
                                            // absolute move is derived from its moved
                                            // parent.
                                            let mut carried: BTreeSet<String> =
                                                items.iter().map(|item| item.id.clone()).collect();

                                            for item in &items {
                                                carried.extend(descendant_ids(
                                                    &item.id,
                                                    &current_placed,
                                                ));
                                            }

                                            start_gates.with(|gates| {
                                                for (id, gate) in gates {
                                                    gate.set(if carried.contains(id) {
                                                        1.0
                                                    } else {
                                                        0.0
                                                    });
                                                }
                                            });

                                            drag_x.set(0.0);
                                            drag_y.set(0.0);
                                            start_state.set(Some(DragState {
                                                pressed: pressed.clone(),
                                                items,
                                            }));

                                            // The band is measured from the
                                            // canvas edge, so the press point
                                            // loses the canvas's page origin.
                                            start_auto(AutoPanStart {
                                                value_x: drag_x,
                                                value_y: drag_y,
                                                origin: Point {
                                                    x: f64::from(event.origin.x.0)
                                                        - start_auto_origin.with(|origin| origin.x),
                                                    y: f64::from(event.origin.y.0)
                                                        - start_auto_origin.with(|origin| origin.y),
                                                },
                                                pan: start_auto_pans.get_untracked(),
                                                connection: None,
                                            });

                                            if payload_nodes.len() > 1 {
                                                let event = crate::bridge::SelectionDragEvent {
                                                    nodes: payload_nodes.clone(),
                                                };
                                                deferred_scope(
                                                    start_cx,
                                                    NshFlowViewEvent::SelectionDragStart(event),
                                                );
                                            }

                                            start_cx.emit(NshFlowViewEvent::NodeDragStart(
                                                NodeDragEvent {
                                                    node,
                                                    nodes: payload_nodes,
                                                },
                                            ));
                                        });

                                    let ended = node.id.clone();
                                    let end_nodes = nodes;
                                    let end_placement = placed;
                                    let end_origin = node_origin;
                                    let end_state = drag_state;
                                    let end_selection = selected_ids;
                                    let end_dragging = dragging_flag;
                                    let end_gates = gates;
                                    let end_viewport = viewport;
                                    let end_snap_to_grid = snap_to_grid;
                                    let end_snap_grid = snap_grid;
                                    let end_extent = node_extent;
                                    let end_controller = end_controller.clone();
                                    let end_drag_x = drag_x;
                                    let end_drag_y = drag_y;
                                    let end_auto = Rc::clone(&end_auto_pan);

                                    // The drag announced its start, so every way
                                    // it ends reports the matching stop with the
                                    // positions the nodes hold now.
                                    let stop_pressed = ended;
                                    let stop_nodes = nodes;
                                    let stop_selection = selected_ids;
                                    let stop_cx = cx;
                                    let emit_stop = move |items: &[DragItem]| {
                                        let current = stop_nodes.get_untracked();
                                        let selected = stop_selection.get_untracked();
                                        let payload_nodes: Vec<NodeRender> = items
                                            .iter()
                                            .filter_map(|item| {
                                                current
                                                    .iter()
                                                    .find(|node| node.id == item.id)
                                                    .cloned()
                                                    .map(|node| NodeRender {
                                                        selected: selected.contains(&node.id),
                                                        ..node
                                                    })
                                            })
                                            .collect();

                                        let Some(node) = payload_nodes
                                            .iter()
                                            .find(|node| node.id == stop_pressed)
                                            .cloned()
                                        else {
                                            return;
                                        };

                                        stop_cx.emit(NshFlowViewEvent::NodeDragStop(
                                            NodeDragEvent {
                                                node,
                                                nodes: payload_nodes.clone(),
                                            },
                                        ));

                                        if payload_nodes.len() > 1 {
                                            let drag_event = crate::bridge::SelectionDragEvent {
                                                nodes: payload_nodes.clone(),
                                            };
                                            let stop_event = crate::bridge::SelectionDragEvent {
                                                nodes: payload_nodes,
                                            };
                                            deferred_scope_seq(
                                                stop_cx,
                                                vec![
                                                    NshFlowViewEvent::SelectionDrag(drag_event),
                                                    NshFlowViewEvent::SelectionDragStop(stop_event),
                                                ],
                                            );
                                        }
                                    };

                                    frame = frame.on_pan_end(move |event: &PanEvent| {
                                        let Some(state) = end_state.get_untracked() else {
                                            end_drag_x.set(0.0);
                                            end_drag_y.set(0.0);
                                            return;
                                        };

                                        // The end may reach a frame other
                                        // than the pressed one; whichever
                                        // arrives first settles the gesture,
                                        // and the next finds no state.
                                        let auto_offset = end_auto();

                                        // A lock that lands mid-drag stops the
                                        // gesture where it is, but the started
                                        // drag still reports its stop.
                                        if !input_allowed(interactive, interactive_prop) {
                                            reset_drag(
                                                end_drag_x,
                                                end_drag_y,
                                                end_state,
                                                end_gates,
                                                end_dragging,
                                            );
                                            refresh_nodes(
                                                end_controller.as_ref(),
                                                end_nodes,
                                                end_selection,
                                            );
                                            emit_stop(&state.items);
                                            return;
                                        }

                                        if event.cancelled {
                                            reset_drag(
                                                end_drag_x,
                                                end_drag_y,
                                                end_state,
                                                end_gates,
                                                end_dragging,
                                            );
                                            refresh_nodes(
                                                end_controller.as_ref(),
                                                end_nodes,
                                                end_selection,
                                            );
                                            // A cancelled drag still reports
                                            // its stop: the gesture started.
                                            emit_stop(&state.items);
                                            return;
                                        }

                                        let zoom = end_viewport.get_untracked().zoom;
                                        // Both axes are bound, so the platform
                                        // reports their final values; an absent
                                        // one keeps the gesture's start.
                                        let screen_x =
                                            event.value_x.map_or(0.0, f64::from) - auto_offset.x;
                                        let screen_y =
                                            event.value_y.map_or(0.0, f64::from) - auto_offset.y;

                                        let end_placed = end_placement.get_untracked();
                                        let commits = drag_commits(
                                            &state.items,
                                            &end_placed,
                                            &end_nodes.get_untracked(),
                                            Point {
                                                x: screen_x,
                                                y: screen_y,
                                            },
                                            zoom,
                                            end_snap_to_grid.get_untracked(),
                                            end_snap_grid.get_untracked(),
                                            end_extent.get_untracked().and_then(Extent::rect),
                                        );

                                        commit_boxes(
                                            end_controller.as_ref(),
                                            end_nodes,
                                            &commits,
                                            &end_placed,
                                            end_origin,
                                        );

                                        reset_drag(
                                            end_drag_x,
                                            end_drag_y,
                                            end_state,
                                            end_gates,
                                            end_dragging,
                                        );
                                        refresh_nodes(
                                            end_controller.as_ref(),
                                            end_nodes,
                                            end_selection,
                                        );

                                        emit_stop(&state.items);
                                    });
                                }

                                // A selected node carries a halo outside its
                                // border, the reference's 4-point spread.
                                let halo = view()
                                    .absolute()
                                    .inset(px(points(-tokens::DEFAULT_HALO_WIDTH)))
                                    .rounded(move || {
                                        px(points(
                                            tokens::number(
                                                tokens::CHROME_RADIUS,
                                                f64::from(theme().radius.0),
                                            ) + tokens::DEFAULT_HALO_WIDTH,
                                        ))
                                    })
                                    .border(px(points(tokens::DEFAULT_HALO_WIDTH)))
                                    .border_color(move || {
                                        tokens::color(tokens::NODE_HALO, || theme().ring)
                                    })
                                    .pointer_events(PointerEvents::None)
                                    .style_when(
                                        move || {
                                            halo_group || !selection.get().contains(&halo_selected)
                                        },
                                        Styled::hidden,
                                    );

                                let mut node_box = box_view.child(halo).child(inner.child(content));

                                // The fallback box's decorative dots are real
                                // handles: a source on its right edge and a
                                // target on its left, at their midpoints. The
                                // built-in kinds use one of them, or none.
                                if node_renderer.is_none() {
                                    if built_in.has_source() {
                                        node_box = node_box.child(
                                            view()
                                                .absolute()
                                                .right(px(points(-3.0)))
                                                .top(px(points(bounds.height * 0.5 - 3.0)))
                                                .w(px(points(6.0)))
                                                .h(px(points(6.0)))
                                                .child(
                                                    nsh_flow_handle()
                                                        .node(handle_node.clone())
                                                        .kind(HandleType::Source)
                                                        .position(HandleSide::Right),
                                                ),
                                        );
                                    }

                                    if built_in.has_target() {
                                        node_box = node_box.child(
                                            view()
                                                .absolute()
                                                .left(px(points(-3.0)))
                                                .top(px(points(bounds.height * 0.5 - 3.0)))
                                                .w(px(points(6.0)))
                                                .h(px(points(6.0)))
                                                .child(
                                                    nsh_flow_handle()
                                                        .node(handle_node)
                                                        .kind(HandleType::Target)
                                                        .position(HandleSide::Left),
                                                ),
                                        );
                                    }
                                }

                                items.push(frame.child(node_box).into_element());
                            }

                            view().absolute().inset_0().children(items)
                        }
                    }))
                    // Edges that touch a group's child paint above the nodes,
                    // so a child never hides its own connections.
                    .child(
                        canvas(paint_above)
                            .absolute()
                            .inset_0()
                            .pointer_events(PointerEvents::None),
                    )
                    // The resize controls sit above the nodes: a press on a
                    // corner handle wins over the node box under it, and
                    // each control follows the pointer natively.
                    .child(resize_layer(ResizeLayerParts {
                        registrations: resize,
                        nodes,
                        placed,
                        node_origin,
                        snap: props.snap_to_grid,
                        grid: props.snap_grid,
                        extent: props.node_extent,
                        selection: selected_ids,
                        viewport,
                        zoom,
                        controller: resize_controller,
                        emit: resize_emit,
                        interactive,
                        interactive_prop,
                    }))
                    // Edges are painted on the canvas, so their focus stops
                    // are invisible views at each painted midpoint: Tab
                    // reaches them, Space toggles the edge, and the canvas
                    // paints a ring around the focused one.
                    .child(dynamic(move || {
                        let edge_list = edges.get();
                        let node_list = placed.get();
                        let visible = visible_rect();
                        let mut stops: Vec<AnyElement> = Vec::new();

                        if !disable_keyboard_a11y.get() {
                            for edge in &edge_list {
                                let (Some(source), Some(target)) = (
                                    node_list.iter().find(|node| node.id == edge.source),
                                    node_list.iter().find(|node| node.id == edge.target),
                                ) else {
                                    continue;
                                };

                                if !edge_focusable(edge, edges_focusable.get())
                                    || source.hidden
                                    || target.hidden
                                {
                                    continue;
                                }

                                let focus_gates = edge.clone();

                                // A culled edge has no painted line to focus,
                                // so it keeps no stop either.
                                if let Some(rect) = visible
                                    && (!rect_has_area(rect)
                                        || !edge_overlaps(source, target, rect))
                                {
                                    continue;
                                }

                                let Some(routed) = route_edge(
                                    edge,
                                    &node_list,
                                    connection_hub.registry(),
                                    focus_defaults.as_ref(),
                                ) else {
                                    continue;
                                };
                                let middle = Point {
                                    x: routed.path.label_x,
                                    y: routed.path.label_y,
                                };

                                let edge_id = edge.id.clone();
                                let focus_id = edge.id.clone();
                                let press_id = edge.id.clone();
                                let pointer_id = edge.id.clone();
                                let label = accessible_label(
                                    edge.aria_label.as_deref(),
                                    aria.get().edge_label(&edge_id),
                                );
                                let focus_label = label.clone();
                                let edge_role = edge.aria_role.clone();
                                let stop_ref = element_ref();
                                let press_controller = edge_controller.clone();
                                let press_selectable =
                                    resolved_edge_options(edge, focus_defaults.as_ref()).selectable;
                                let press_hidden_edge = edge.hidden;

                                stops.push(
                                    view()
                                        .absolute()
                                        .left(px(points(middle.x)))
                                        .top(px(points(middle.y)))
                                        .size(px(2.0))
                                        .key(edge_id)
                                        .element_ref(&stop_ref)
                                        .focusable(move || {
                                            !disable_keyboard_a11y.get_untracked()
                                                && edge_focusable(
                                                    &focus_gates,
                                                    edges_focusable.get_untracked(),
                                                )
                                        })
                                        .role(accessible_role(
                                            edge_role.as_deref(),
                                            AccessibilityRole::Button,
                                        ))
                                        .label(label)
                                        .focus_visible(|style| {
                                            style
                                                .outline(px(2.0))
                                                .outline_color(move || theme().ring)
                                                .outline_offset(px(1.0))
                                        })
                                        .on_focus(move |_focused: &()| {
                                            let from_pointer =
                                                pointer_focused(pointer_focus, &focus_id);
                                            if disable_keyboard_a11y.get_untracked() {
                                                return;
                                            }

                                            focused_edge.set(Some(focus_id.clone()));
                                            focused_node.set(None);

                                            if from_pointer {
                                                return;
                                            }

                                            let spoken = focus_label.clone();
                                            announce_for_accessibility(spoken);
                                        })
                                        .on_press(move |event: &PressEvent| {
                                            if !input_allowed(interactive, interactive_prop) {
                                                return;
                                            }

                                            pointer_focus.replace(Some(pointer_id.clone()));
                                            stop_ref.focus();

                                            if press_hidden_edge
                                                || !press_selectable
                                                    .unwrap_or(elements_selectable.get_untracked())
                                            {
                                                return;
                                            }

                                            if event.clicks == 0 {
                                                if disable_keyboard_a11y.get_untracked() {
                                                    return;
                                                }
                                                let next = toggle_id(
                                                    selected_edge_ids(&edges.get_untracked()),
                                                    press_id.clone(),
                                                );

                                                apply_selection(
                                                    press_controller.as_ref(),
                                                    nodes,
                                                    edges,
                                                    selected_ids,
                                                    BTreeSet::new(),
                                                    &next,
                                                );
                                                return;
                                            }

                                            let multi = multi_modifier(
                                                event.modifiers,
                                                multi_selection_key_code.get_untracked().as_ref(),
                                            );
                                            let current = selected_edge_ids(&edges.get_untracked());
                                            let next = if multi {
                                                toggle_id(current, press_id.clone())
                                            } else {
                                                BTreeSet::from([press_id.clone()])
                                            };

                                            apply_selection(
                                                press_controller.as_ref(),
                                                nodes,
                                                edges,
                                                selected_ids,
                                                BTreeSet::new(),
                                                &next,
                                            );
                                        })
                                        .into_element(),
                                );
                            }
                        }

                        // The layer itself has no size, so it covers nothing:
                        // only the stops take presses.
                        view().children(stops).into_element()
                    }))
                    .child(end_dot)
                    // A registered edge kind draws its content at the edge's
                    // label point; the path, markers and hit stops stay the
                    // canvas's own.
                    .child(dynamic(move || {
                        let registered = edge_types.get();
                        let mut items: Vec<AnyElement> = Vec::new();

                        if !registered.is_empty() {
                            let edge_list = edges.get();
                            let node_list = placed.get();
                            let visible = visible_rect();

                            for edge in &edge_list {
                                let Some(name) = edge.edge_type.as_deref() else {
                                    continue;
                                };
                                let Some(entry) =
                                    registered.iter().rev().find(|entry| entry.kind == name)
                                else {
                                    continue;
                                };

                                let (Some(source), Some(target)) = (
                                    node_list.iter().find(|node| node.id == edge.source),
                                    node_list.iter().find(|node| node.id == edge.target),
                                ) else {
                                    continue;
                                };

                                if edge_hidden(edge, source, target) {
                                    continue;
                                }

                                if let Some(rect) = visible
                                    && (!rect_has_area(rect)
                                        || !edge_overlaps(source, target, rect))
                                {
                                    continue;
                                }

                                let Some(routed) = route_edge(
                                    edge,
                                    &node_list,
                                    type_hub.registry(),
                                    type_defaults.as_ref(),
                                ) else {
                                    continue;
                                };

                                items.push(
                                    view()
                                        .absolute()
                                        .left(px(points(routed.path.label_x)))
                                        .top(px(points(routed.path.label_y)))
                                        .pointer_events(PointerEvents::None)
                                        .child(entry.renderer.render(edge.id.clone(), edge.clone()))
                                        .into_element(),
                                );
                            }
                        }

                        view().children(items).into_element()
                    }))
                    .children(custom_line_layer)
                    .child(
                        canvas(move || {
                            paint_marquee(
                                Painter::new(),
                                box_gesture,
                                box_start_x,
                                box_start_y,
                                gesture_x.sub(&auto_x),
                                gesture_y.sub(&auto_y),
                                zoom,
                            )
                        })
                        .absolute()
                        .inset_0()
                        .pointer_events(PointerEvents::None),
                    ),
            ),
    )
    // Edge labels are flow-space views above the canvas, so they measure
    // their own text and follow the pan/zoom transform.
    .child(dynamic({
        let label_edges = edges;
        let label_nodes = placed;
        let label_types = edge_types;

        move || {
            let node_list = label_nodes.get();
            let edge_list = label_edges.get();
            let registered = label_types.get();
            let visible = visible_rect();
            let mut labels: Vec<AnyElement> = Vec::new();

            for edge in &edge_list {
                // A registered edge type draws the edge's content, label
                // included; the built-in label would sit under it.
                let custom = edge
                    .edge_type
                    .as_deref()
                    .is_some_and(|name| registered.iter().any(|entry| entry.kind == name));

                if custom {
                    continue;
                }

                let Some(label) = edge_label(edge) else {
                    continue;
                };

                let (Some(source), Some(target)) = (
                    node_list.iter().find(|node| node.id == edge.source),
                    node_list.iter().find(|node| node.id == edge.target),
                ) else {
                    continue;
                };

                if edge_hidden(edge, source, target) {
                    continue;
                }

                if let Some(rect) = visible
                    && (!rect_has_area(rect) || !edge_overlaps(source, target, rect))
                {
                    continue;
                }

                let Some(routed) = route_edge(
                    edge,
                    &node_list,
                    label_hub.registry(),
                    label_defaults.as_ref(),
                ) else {
                    continue;
                };

                labels.push(
                    nsh_flow_edge_text()
                        .x(routed.path.label_x)
                        .y(routed.path.label_y)
                        .label(label)
                        .show_bg(edge.label_show_bg.unwrap_or(true))
                        .bg_padding(edge.label_bg_padding.unwrap_or(4.0))
                        .bg_radius(edge.label_bg_radius.unwrap_or(2.0))
                        .into_element(),
                );
            }

            view().children(labels).into_element()
        }
    }))
    .child(dynamic({
        let position = props.attribution_position;
        let show = props.attribution;

        move || {
            crate::components::overlays::default_attribution(
                position.get().unwrap_or(PanelPosition::BottomRight),
            )
            .style_when(move || !show.get(), Styled::hidden)
            .into_element()
        }
    }))
    .child(props.children)
}

/// Maps a controller node to the render payload, deriving its label from the
/// node's data `label` string when it is non-empty, else its id.
fn render_controller_node(node: &ControllerNode) -> NodeRender {
    NodeRender {
        id: node.id.clone(),
        x: node.x,
        y: node.y,
        width: node.width,
        height: node.height,
        label: data_label(&node.data).unwrap_or_else(|| node.id.clone()),
        selected: node.selected,
        draggable: node.draggable,
        kind: node.kind.clone(),
        data: node.data.clone(),
        hidden: node.hidden,
        connectable: node.connectable,
        selectable: node.selectable,
        deletable: node.deletable,
        focusable: node.focusable,
        dragging: node.dragging,
        resizing: node.resizing,
        z_index: node.z_index,
        source_position: node.source_position,
        target_position: node.target_position,
        aria_label: node.aria_label.clone(),
        aria_role: node.aria_role.clone(),
        parent_id: node.parent_id.clone(),
        extent: node.extent,
        expand_parent: node.expand_parent,
        origin: node.origin,
        initial_width: node.initial_width,
        initial_height: node.initial_height,
    }
}

/// Maps a controller edge to the render payload.
fn render_controller_edge(edge: &ControllerEdge) -> EdgeRender {
    EdgeRender {
        id: edge.id.clone(),
        source: edge.source.clone(),
        source_handle: edge.source_handle.clone(),
        target: edge.target.clone(),
        target_handle: edge.target_handle.clone(),
        selected: edge.selected,
        kind: edge.kind,
        path_options: edge.path_options.clone(),
        marker_start: edge.marker_start.clone(),
        marker_end: edge.marker_end.clone(),
        data: edge.data.clone(),
        label: edge.label.clone(),
        label_show_bg: edge.label_show_bg,
        label_bg_padding: edge.label_bg_padding,
        label_bg_radius: edge.label_bg_radius,
        hidden: edge.hidden,
        selectable: edge.selectable,
        deletable: edge.deletable,
        focusable: edge.focusable,
        reconnectable: edge.reconnectable,
        interaction_width: edge.interaction_width,
        z_index: edge.z_index,
        animated: edge.animated,
        aria_label: edge.aria_label.clone(),
        aria_role: edge.aria_role.clone(),
        edge_type: edge.edge_type.clone(),
    }
}

/// The platform role an accessible-role name asks for, or `fallback` when it
/// names none of the mapped roles.
///
/// The reference's `ariaRole` takes a DOM role; the platform has a subset, so
/// only `group`, `list`, `listitem`, `region` and `button` map, and anything
/// else keeps the built-in role.
fn accessible_role(name: Option<&str>, fallback: AccessibilityRole) -> AccessibilityRole {
    let Some(name) = name else {
        return fallback;
    };

    match name.trim().to_ascii_lowercase().as_str() {
        "group" => AccessibilityRole::Group,
        "list" | "listitem" => AccessibilityRole::List,
        "region" => AccessibilityRole::Region,
        "button" => AccessibilityRole::Button,
        _ => fallback,
    }
}

/// The accessible name: an explicit non-empty override, else the fallback.
fn accessible_label(override_label: Option<&str>, fallback: String) -> String {
    override_label
        .filter(|label| !label.is_empty())
        .map_or(fallback, str::to_owned)
}

/// Whether `node` may be dragged: its own override wins, else the global
/// switch.
fn node_draggable(node: &NodeRender, global: bool) -> bool {
    node.draggable.unwrap_or(global)
}

/// Whether `node` takes selection presses: its own gate wins, else the global
/// switch, and a hidden node never does.
fn node_selectable(node: &NodeRender, global: bool) -> bool {
    !node.hidden && node.selectable.unwrap_or(global)
}

/// Whether `node` is a focus stop: its own gate wins, else the global switch,
/// and a hidden node never is.
fn node_focusable(node: &NodeRender, global: bool) -> bool {
    !node.hidden && node.focusable.unwrap_or(global)
}

/// Whether the delete key may remove `node` (default: yes).
fn node_deletable(node: &NodeRender) -> bool {
    node.deletable.unwrap_or(true)
}

/// Whether `edge` is a focus stop: its own gate wins, else the global switch,
/// and a hidden edge never is.
fn edge_focusable(edge: &EdgeRender, global: bool) -> bool {
    !edge.hidden && edge.focusable.unwrap_or(global)
}

/// Whether the delete key may remove `edge` (default: yes).
fn edge_deletable(edge: &EdgeRender, defaults: Option<&DefaultEdgeOptions>) -> bool {
    resolved_edge_options(edge, defaults)
        .deletable
        .unwrap_or(true)
}

/// Whether an edge's endpoints may be dragged to new handles.
fn edge_reconnectable(edge: &EdgeRender, global: bool) -> bool {
    !edge.hidden && edge.reconnectable.unwrap_or(global)
}

/// The hit width of an edge: its own override, else the view's.
fn edge_hit_width(edge: &EdgeRender, global: f64) -> f64 {
    edge.interaction_width
        .filter(|width| width.is_finite() && *width >= 0.0)
        .unwrap_or(global)
}

/// Whether an edge or one of its endpoint nodes is hidden.
fn edge_hidden(edge: &EdgeRender, source: &NodeRender, target: &NodeRender) -> bool {
    edge.hidden || source.hidden || target.hidden
}

/// The edge's text label: its own, else a non-empty `data.label`.
fn edge_label(edge: &EdgeRender) -> Option<String> {
    edge.label
        .clone()
        .or_else(|| data_label(&edge.data))
        .filter(|label| !label.is_empty())
}

/// The ids of the selected controller nodes.
fn selected_node_ids(nodes: &[ControllerNode]) -> BTreeSet<String> {
    nodes
        .iter()
        .filter(|node| node.selected)
        .map(|node| node.id.clone())
        .collect()
}

/// The ids of the selected render nodes.
fn selected_render_ids(nodes: &[NodeRender]) -> BTreeSet<String> {
    nodes
        .iter()
        .filter(|node| node.selected)
        .map(|node| node.id.clone())
        .collect()
}

/// Selects the pressed node and clears every other selection, through the
/// controller when there is one and through the local selection signal
/// otherwise.
///
/// The node list is not rewritten: the selection border is a binding of the
/// selection signal, so the native pan keeps its view.
fn select_pressed_node(
    controller: Option<&ControllerHandle>,
    selection: Signal<BTreeSet<String>>,
    current: &[NodeRender],
    pressed: &str,
    select: bool,
) {
    let mut next = BTreeSet::new();
    if select {
        next.insert(pressed.to_owned());
    }

    if let Some(handle) = controller {
        handle.with_mut(|flow| {
            let selected = selection.get_untracked();

            for node in current {
                if node.id != pressed && selected.contains(&node.id) {
                    flow.update_node(
                        node.id.clone(),
                        crate::bridge::ControllerNodePatch {
                            selected: Some(false),
                            ..crate::bridge::ControllerNodePatch::default()
                        },
                    );
                }
            }

            if select && !selected.contains(pressed) {
                flow.update_node(
                    pressed.to_owned(),
                    crate::bridge::ControllerNodePatch {
                        selected: Some(true),
                        ..crate::bridge::ControllerNodePatch::default()
                    },
                );
            }
        });
    }

    // Edges clear with the node selection, as the press paths do.
    if let Some(handle) = controller {
        handle.with_mut(|flow| {
            for edge in flow.get_edges() {
                if edge.selected {
                    flow.update_edge(
                        edge.id,
                        crate::bridge::ControllerEdgePatch {
                            selected: Some(false),
                            ..crate::bridge::ControllerEdgePatch::default()
                        },
                    );
                }
            }
        });
    }

    // The controller's own listener defers to the task, so the gesture's
    // selection is recorded here at once.
    selection.set(next);
}

/// The flow boxes a committed drag writes: the base position plus the
/// gesture's flow-space offset, snapped and clamped.
#[expect(
    clippy::too_many_arguments,
    reason = "a drag carries its set, both node lists, and the commit switches"
)]
fn drag_commits(
    items: &[DragItem],
    nodes: &[NodeRender],
    payload: &[NodeRender],
    screen: Point,
    zoom: f64,
    snap: bool,
    grid: Option<Point>,
    extent: Option<Rect>,
) -> Vec<NodeBoxCommit> {
    let grid = grid.unwrap_or(DEFAULT_SNAP_GRID);
    let mut offset = (screen.x / zoom, screen.y / zoom);

    if snap {
        if items.len() == 1 {
            if let Some(item) = items.first() {
                offset = (
                    snap_value(item.x + offset.0, grid.x) - item.x,
                    snap_value(item.y + offset.1, grid.y) - item.y,
                );
            }
        } else if let Some(first) = items.first() {
            // Reference semantics: a multi-drag shares one snap offset,
            // computed from the first node, so relative offsets are kept.
            offset = (
                snap_value(first.x + offset.0, grid.x) - first.x,
                snap_value(first.y + offset.1, grid.y) - first.y,
            );
        }
    }

    items
        .iter()
        .filter_map(|item| {
            let node = nodes.iter().find(|node| node.id == item.id)?;
            let bounds = node_bounds(node);
            let mut x = item.x + offset.0;
            let mut y = item.y + offset.1;

            // A node that names its own extent is clamped by it alone; only a
            // node without one follows the view's rectangle, as the reference
            // resolves a per-node extent first.
            let clamp = match node.extent {
                Some(_) => extent_box(node, nodes, payload),
                None => extent,
            };

            if let Some(clamp) = clamp {
                x = clamp_axis(x, clamp.x, clamp.x + clamp.width - bounds.width);
                y = clamp_axis(y, clamp.y, clamp.y + clamp.height - bounds.height);
            }

            Some(NodeBoxCommit {
                id: item.id.clone(),
                x,
                y,
                width: None,
                height: None,
            })
        })
        .collect()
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

/// The nodes a keyboard move targets, and the switches it commits with.
///
/// The keyboard branch builds one of these and calls
/// [`MoveTarget::move_selected`] with a flow-space delta; drawing the commit
/// through the controller keeps the same path a drag uses.
struct MoveTarget {
    controller: Option<ControllerHandle>,
    nodes: Signal<Vec<NodeRender>>,
    node_origin: Point,
    selection: Signal<BTreeSet<String>>,
    draggable: bool,
    snap: bool,
    grid: Option<Point>,
    extent: Option<Rect>,
}

impl MoveTarget {
    /// Moves the selected nodes by (`dx`, `dy`) flow points times `factor`.
    ///
    /// With snapping on, one press moves by whole grid cells; the committed
    /// position also snaps, so a node already off the grid lands on it. The
    /// whole node box stays inside `extent`.
    fn move_selected(&self, dx: f64, dy: f64, factor: f64) -> Option<NodeBoxCommit> {
        let payload = self.nodes.get_untracked();
        let placed = place_nodes(&payload, self.node_origin);
        let commits = move_commits(
            &placed,
            &payload,
            &self.selection.get_untracked(),
            dx,
            dy,
            factor,
            self.snap,
            self.grid,
            self.extent,
            self.draggable,
        );

        let first = commits.first().cloned();

        if !commits.is_empty() {
            commit_boxes(
                self.controller.as_ref(),
                self.nodes,
                &commits,
                &placed,
                self.node_origin,
            );
        }

        first
    }
}

/// The commits a keyboard move writes: the selected nodes shifted by the
/// delta, snapped and clamped like a drag commit.
#[expect(
    clippy::too_many_arguments,
    reason = "a move carries its base step, factor, and commit switches"
)]
fn move_commits(
    nodes: &[NodeRender],
    payload: &[NodeRender],
    selection: &BTreeSet<String>,
    dx: f64,
    dy: f64,
    factor: f64,
    snap: bool,
    grid: Option<Point>,
    extent: Option<Rect>,
    global_draggable: bool,
) -> Vec<NodeBoxCommit> {
    let items: Vec<DragItem> = nodes
        .iter()
        .filter(|node| selection.contains(&node.id))
        .filter(|node| node_draggable(node, global_draggable))
        .map(|node| DragItem {
            id: node.id.clone(),
            x: node.x,
            y: node.y,
        })
        .collect();

    let grid = grid.unwrap_or(DEFAULT_SNAP_GRID);
    let (dx, dy) = if snap {
        let step_x = if grid.x > 0.0 {
            grid.x
        } else {
            DEFAULT_SNAP_GRID.x
        };
        let step_y = if grid.y > 0.0 {
            grid.y
        } else {
            DEFAULT_SNAP_GRID.y
        };

        // One press is a whole cell, and Shift multiplies the cells.
        (
            snap_move(dx, step_x) * step_x * factor,
            snap_move(dy, step_y) * step_y * factor,
        )
    } else {
        (dx * factor, dy * factor)
    };

    drag_commits(
        &items,
        nodes,
        payload,
        Point { x: dx, y: dy },
        1.0,
        snap,
        Some(grid),
        extent,
    )
}

/// The number of grid cells a move takes: the nearest whole step, at least
/// one cell for any non-zero request.
fn snap_move(delta: f64, step: f64) -> f64 {
    if delta == 0.0 {
        return 0.0;
    }

    let steps = (delta / step).round();

    if steps == 0.0 { delta.signum() } else { steps }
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

/// Converts one committed absolute box back to the payload's position.
///
/// The payload position is the box corner minus the parent's placed corner
/// plus the node's origin fraction of its own size. A parent that is also
/// committed contributes its committed corner, so a parent and its dragged
/// child keep their relative offset.
fn payload_position(
    commit: &NodeBoxCommit,
    commits: &[NodeBoxCommit],
    placed: &[NodeRender],
    node_origin: Point,
) -> Point {
    let Some(node) = placed.iter().find(|node| node.id == commit.id) else {
        return Point {
            x: commit.x,
            y: commit.y,
        };
    };

    let parent_corner = node.parent_id.as_deref().and_then(|parent| {
        commits
            .iter()
            .find(|candidate| candidate.id == parent)
            .map(|candidate| Point {
                x: candidate.x,
                y: candidate.y,
            })
            .or_else(|| {
                placed
                    .iter()
                    .find(|candidate| candidate.id == parent)
                    .map(|candidate| Point {
                        x: candidate.x,
                        y: candidate.y,
                    })
            })
    });

    let corner = parent_corner.unwrap_or_default();
    let origin = node.origin.unwrap_or(node_origin);
    let size = Size {
        width: commit.width.or(node.width).unwrap_or(0.0),
        height: commit.height.or(node.height).unwrap_or(0.0),
    };

    Point {
        x: commit.x - corner.x + size.width * origin.x,
        y: commit.y - corner.y + size.height * origin.y,
    }
}

/// Snaps one coordinate to `step` flow points.
fn snap_value(value: f64, step: f64) -> f64 {
    if step > 0.0 {
        step * (value / step).round()
    } else {
        value
    }
}

/// Clamps `value` the reference's way: a reversed range settles at the max.
fn clamp_axis(value: f64, min: f64, max: f64) -> f64 {
    value.max(min).min(max)
}

/// Clears the drag set, closes every node's gate, and puts the shared
/// offset back at zero.
fn reset_drag(
    drag_x: AnimatedValue,
    drag_y: AnimatedValue,
    drag_state: Signal<Option<DragState>>,
    gates: Stored<BTreeMap<String, AnimatedValue>>,
    dragging: Stored<bool>,
) {
    batch(|| {
        drag_x.set(0.0);
        drag_y.set(0.0);
        drag_state.set(None);
        gates.with(|gates| {
            for gate in gates.values() {
                gate.set(0.0);
            }
        });
        dragging.replace(false);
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

/// Moves the layers to `next` and records it, without reporting it.
///
/// `animate` eases the three transform values into place for a discrete
/// change; a gesture applies its values directly so the layers never trail
/// the pointer. The viewport signal always takes the final value at once, so
/// readouts and culling see the committed state.
fn apply_visuals(
    pan_x: AnimatedValue,
    pan_y: AnimatedValue,
    zoom: AnimatedValue,
    viewport: Signal<Viewport>,
    next: Viewport,
    animate: bool,
) {
    if animate {
        pan_x.timing(points(next.x), VIEWPORT_ANIMATION_MS, VIEWPORT_EASING);
        pan_y.timing(points(next.y), VIEWPORT_ANIMATION_MS, VIEWPORT_EASING);
        zoom.timing(points(next.zoom), VIEWPORT_ANIMATION_MS, VIEWPORT_EASING);
    } else {
        pan_x.set(points(next.x));
        pan_y.set(points(next.y));
        zoom.set(points(next.zoom));
    }

    viewport.set(next);
}

/// The controller's current viewport.
fn stored_controller_value(handle: &ControllerHandle) -> Viewport {
    handle.with(Controller::get_viewport)
}

/// Clamps a viewport's zoom to `limits`, leaving its translation alone.
fn clamp_viewport(viewport: Viewport, limits: &ZoomRange) -> Viewport {
    Viewport {
        zoom: limits.clamp_zoom(viewport.zoom),
        ..viewport
    }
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

/// The translation a wheel pans by, filtered to the requested axes.
///
/// A line delta is normalized to `WHEEL_LINE_POINTS` points per line, the
/// reference's factor for pan-on-scroll.
fn wheel_pan_delta(delta: WheelDelta, mode: PanOnScrollMode) -> (f64, f64) {
    let (delta_x, delta_y) = delta.xy();
    let per_unit = if delta.precise() {
        1.0
    } else {
        WHEEL_LINE_POINTS
    };
    let (mut delta_x, mut delta_y) = (f64::from(delta_x) * per_unit, f64::from(delta_y) * per_unit);

    match mode {
        PanOnScrollMode::Vertical => delta_x = 0.0,
        PanOnScrollMode::Horizontal => delta_y = 0.0,
        PanOnScrollMode::Free => {}
    }

    (delta_x, delta_y)
}

/// Zoom after one pinch step: the reported delta is the scale change since
/// the last event, added onto the running factor.
fn pinch_step_zoom(current: f64, delta: f64) -> f64 {
    current * (1.0 + delta)
}

/// The viewport a settled pinch leaves: the starting zoom times the
/// gesture's scale factor, zoomed around the view's center.
fn pinch_end_viewport(
    start: Viewport,
    scale: f64,
    size: (f64, f64),
    limits: &ZoomRange,
) -> Viewport {
    let center = Point {
        x: size.0 * 0.5,
        y: size.1 * 0.5,
    };

    start.zoomed_around(center, start.zoom * scale, limits)
}

/// The nodes placed in flow coordinates: every parent-relative position
/// resolved, origins applied, and expanding parents grown to hold their
/// children.
///
/// The result carries the same fields as the payload with absolute boxes, so
/// painting, routing, hit testing and culling all read one geometry. A commit
/// converts back to the payload's relative position.
fn place_nodes(nodes: &[NodeRender], node_origin: Point) -> Vec<NodeRender> {
    let placements: Vec<Placement<'_>> = nodes.iter().map(placeable).collect();
    let boxes = absolute_boxes(&placements, node_origin);

    nodes
        .iter()
        .map(|node| match boxes.get(&node.id) {
            Some(rect) => NodeRender {
                x: rect.x,
                y: rect.y,
                width: Some(rect.width),
                height: Some(rect.height),
                ..node.clone()
            },
            None => node.clone(),
        })
        .collect()
}

/// One render node as the sub-flow resolver reads it.
fn placeable(node: &NodeRender) -> Placement<'_> {
    Placement {
        id: &node.id,
        position: Point {
            x: node.x,
            y: node.y,
        },
        size: placed_size(node),
        origin: node.origin,
        parent_id: node.parent_id.as_deref(),
        extent: node.extent,
        expand_parent: node.expand_parent,
    }
}

/// A render node's box size: its declared size, else its initial size, else
/// the fallback box.
fn placed_size(node: &NodeRender) -> Size {
    Size {
        width: node
            .width
            .or(node.initial_width)
            .unwrap_or(FALLBACK_NODE_SIZE.width),
        height: node
            .height
            .or(node.initial_height)
            .unwrap_or(FALLBACK_NODE_SIZE.height),
    }
}

/// The box a fit frames: every node, or only the ones that are not hidden.
fn fit_bounds(nodes: &[NodeRender], include_hidden: bool) -> Option<Rect> {
    nodes
        .iter()
        .filter(|node| include_hidden || !node.hidden)
        .map(node_bounds)
        .reduce(get_bounds_of_rects)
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

/// Whether a visible rectangle has an area worth testing. A zero-area
/// rectangle matches every node under the partial-intersection quirk, so an
/// unsized canvas hides everything instead.
fn rect_has_area(rect: Rect) -> bool {
    rect.width > 0.0 && rect.height > 0.0
}

/// Whether a render node's drawn box intersects `visible` in partial mode.
fn node_visible(node: &NodeRender, visible: Rect) -> bool {
    let bounds = node_bounds(node);
    let core = Node::<()> {
        id: node.id.clone(),
        position: Point {
            x: bounds.x,
            y: bounds.y,
        },
        width: Some(bounds.width),
        height: Some(bounds.height),
        ..Node::default()
    };

    is_node_intersecting(&core, visible, Point::default(), IntersectionMode::Partial)
}

/// Whether the union of two endpoint boxes overlaps `visible`.
fn edge_overlaps(source: &NodeRender, target: &NodeRender, visible: Rect) -> bool {
    let union = get_bounds_of_rects(node_bounds(source), node_bounds(target));

    get_overlapping_area(union, visible) > 0.0
}

/// The endpoint an edge uses at one node: its registered handle when the view
/// has one for the edge's handle id, else the node's side midpoint.
///
/// The registered handle carries its side and offset, so a node-declared
/// handle with an offset paints and hit-tests at the same point.
fn edge_endpoint(
    edge_node: &str,
    kind: HandleKind,
    handle_id: Option<&str>,
    nodes: &[NodeRender],
    registry: &HandleRegistry,
) -> Option<EdgeEndpoint> {
    if let Some(handle) = registry.handle(edge_node, kind, handle_id) {
        return Some(EdgeEndpoint {
            point: handle_anchor(&handle),
            side: handle.position,
        });
    }

    let node = nodes.iter().find(|node| node.id == edge_node)?;
    let bounds = node_bounds(node);

    // A node's declared fallback side wins over the reference default:
    // source-right / target-left.
    let side = match kind {
        HandleKind::Source => node.source_position.map_or(FlowPosition::Right, flow_side),
        HandleKind::Target => node.target_position.map_or(FlowPosition::Left, flow_side),
    };

    Some(EdgeEndpoint {
        point: side_midpoint(bounds, side),
        side,
    })
}

/// Orders nodes for painting: their z-index under `mode`, ties in graph
/// order.
///
/// A selected node gains 1000 when `elevate` is on and the mode is not
/// `manual`. Every other mode also stacks a sub-flow's child above its parent,
/// so a parent is never buried under its own content.
fn sort_nodes_for_paint(
    nodes: &mut [&NodeRender],
    mode: ZIndexMode,
    elevate: bool,
    selected: &BTreeSet<String>,
    all: &[NodeRender],
) {
    let paint = PaintZ::new(all, mode, elevate, selected);

    nodes.sort_by_key(|node| paint.node_z(node));
}

/// The paint z-index of nodes and edges under one mode and selection.
///
/// `manual` uses the item's own `zIndex`. Every other mode lifts a selected
/// item by 1000 (when elevation is on), stacks a node above its parent, and
/// adds a parented or elevated-selected endpoint's z to its edges — the
/// reference's `calculateZ` and `getElevatedEdgeZIndex`.
struct PaintZ<'a> {
    by_id: HashMap<&'a str, &'a NodeRender>,
    mode: ZIndexMode,
    elevate: bool,
    selected: &'a BTreeSet<String>,
}

impl<'a> PaintZ<'a> {
    fn new(
        nodes: &'a [NodeRender],
        mode: ZIndexMode,
        elevate: bool,
        selected: &'a BTreeSet<String>,
    ) -> Self {
        Self {
            by_id: nodes.iter().map(|node| (node.id.as_str(), node)).collect(),
            mode,
            elevate,
            selected,
        }
    }

    /// Whether the node takes the selected-item lift.
    fn lifts(&self, node: &NodeRender) -> bool {
        self.mode != ZIndexMode::Manual && self.elevate && self.selected.contains(&node.id)
    }

    /// A node's own z-index, plus the selection lift.
    fn base(&self, node: &NodeRender) -> i32 {
        node.z_index
            .unwrap_or(0)
            .saturating_add(if self.lifts(node) { 1000 } else { 0 })
    }

    /// A node's painted z-index: its own, at least one step above its parent.
    fn node_z(&self, node: &NodeRender) -> i32 {
        if self.mode == ZIndexMode::Manual {
            return self.base(node);
        }

        let mut z = self.base(node);
        let mut current = node;
        let mut seen = BTreeSet::from([node.id.as_str()]);
        let mut depth: i32 = 1;

        while seen.len() <= self.by_id.len() {
            let Some(parent) = current
                .parent_id
                .as_deref()
                .and_then(|id| self.by_id.get(id))
            else {
                break;
            };

            if !seen.insert(parent.id.as_str()) {
                break;
            }

            z = z.max(self.base(parent).saturating_add(depth));
            current = parent;
            depth = depth.saturating_add(1);
        }

        z
    }

    /// A node's contribution to an edge: its z when it is parented or lifted,
    /// nothing otherwise.
    fn endpoint_z(&self, id: &str) -> i32 {
        if self.mode == ZIndexMode::Manual {
            return 0;
        }

        let Some(node) = self.by_id.get(id) else {
            return 0;
        };

        if node.parent_id.is_some() || self.lifts(node) {
            self.node_z(node)
        } else {
            0
        }
    }

    /// An edge's painted z-index: its own, the selection lift, and the larger
    /// endpoint contribution.
    fn edge_z(&self, edge: &EdgeRender) -> i32 {
        let own = edge.z_index.unwrap_or(0);

        if self.mode == ZIndexMode::Manual {
            return own;
        }

        let lifted = own.saturating_add(if self.elevate && edge.selected {
            1000
        } else {
            0
        });

        lifted.saturating_add(
            self.endpoint_z(&edge.source)
                .max(self.endpoint_z(&edge.target)),
        )
    }
}

/// The ids below `id`: every node whose parent chain reaches it.
fn descendant_ids(id: &str, nodes: &[NodeRender]) -> BTreeSet<String> {
    let mut descendants = BTreeSet::new();
    let mut frontier = vec![id.to_owned()];

    while let Some(current) = frontier.pop() {
        for node in nodes {
            if node.parent_id.as_deref() == Some(current.as_str())
                && descendants.insert(node.id.clone())
            {
                frontier.push(node.id.clone());
            }
        }
    }

    descendants
}

/// The midpoint of one node side, in flow coordinates.
fn side_midpoint(bounds: Rect, side: FlowPosition) -> Point {
    match side {
        FlowPosition::Left => Point {
            x: bounds.x,
            y: bounds.y + bounds.height * 0.5,
        },
        FlowPosition::Right => Point {
            x: bounds.x + bounds.width,
            y: bounds.y + bounds.height * 0.5,
        },
        FlowPosition::Top => Point {
            x: bounds.x + bounds.width * 0.5,
            y: bounds.y,
        },
        FlowPosition::Bottom => Point {
            x: bounds.x + bounds.width * 0.5,
            y: bounds.y + bounds.height,
        },
    }
}

/// Both endpoints of an edge, resolved through the handle registry.
fn edge_endpoints(
    edge: &EdgeRender,
    nodes: &[NodeRender],
    registry: &HandleRegistry,
) -> Option<(EdgeEndpoint, EdgeEndpoint)> {
    let source = edge_endpoint(
        &edge.source,
        HandleKind::Source,
        edge.source_handle.as_deref(),
        nodes,
        registry,
    )?;
    let target = edge_endpoint(
        &edge.target,
        HandleKind::Target,
        edge.target_handle.as_deref(),
        nodes,
        registry,
    )?;

    Some((source, target))
}

/// One edge's route and markers after the view defaults are applied.
struct ResolvedEdgeOptions {
    kind: PathKind,
    path_options: PathOptions,
    marker_start: Option<EdgeMarker>,
    marker_end: Option<EdgeMarker>,
    animated: bool,
    selectable: Option<bool>,
    deletable: Option<bool>,
}

/// Resolves an edge's per-edge values over the view defaults over the
/// built-in route.
fn resolved_edge_options(
    edge: &EdgeRender,
    defaults: Option<&DefaultEdgeOptions>,
) -> ResolvedEdgeOptions {
    let kind = edge
        .kind
        .or_else(|| defaults.and_then(|defaults| defaults.kind))
        .map_or(PathKind::Bezier, PathKind::from);

    let path_options = edge
        .path_options
        .clone()
        .or_else(|| defaults.and_then(|defaults| defaults.path_options.clone()))
        .map_or_default(PathOptions::from);

    ResolvedEdgeOptions {
        kind,
        path_options,
        marker_start: edge
            .marker_start
            .clone()
            .or_else(|| defaults.and_then(|defaults| defaults.marker_start.clone())),
        marker_end: edge
            .marker_end
            .clone()
            .or_else(|| defaults.and_then(|defaults| defaults.marker_end.clone())),
        animated: edge.animated
            || defaults
                .and_then(|defaults| defaults.animated)
                .unwrap_or(false),
        selectable: edge
            .selectable
            .or_else(|| defaults.and_then(|defaults| defaults.selectable)),
        deletable: edge
            .deletable
            .or_else(|| defaults.and_then(|defaults| defaults.deletable)),
    }
}

/// The routed path of an edge, or `None` when an endpoint node is missing.
fn route_edge(
    edge: &EdgeRender,
    nodes: &[NodeRender],
    registry: &HandleRegistry,
    defaults: Option<&DefaultEdgeOptions>,
) -> Option<RoutedPath> {
    let (source, target) = edge_endpoints(edge, nodes, registry)?;
    let resolved = resolved_edge_options(edge, defaults);

    Some(routed_path(
        resolved.kind,
        source,
        target,
        resolved.path_options,
    ))
}

/// Whether `kind` names a built-in node kind (the fallback box is the
/// renderer, so it is never an unknown type).
fn built_in_kind_name(kind: &str) -> bool {
    matches!(kind, "default" | "input" | "output" | "group")
}

/// Whether `name` is a built-in edge content name, which the reference never
/// reports as missing. Both the reference's keys and this crate's edge kinds
/// are accepted.
fn built_in_edge_type_name(name: &str) -> bool {
    matches!(
        name,
        "default"
            | "straight"
            | "step"
            | "smoothstep"
            | "smoothStep"
            | "simplebezier"
            | "simpleBezier"
    )
}

/// Marks `key` as reported; true the first time, false afterwards.
fn mark_once(seen: &mut BTreeSet<String>, key: &str) -> bool {
    seen.insert(key.to_owned())
}

/// Reports one diagnostic unless the same case and kind was already reported.
fn report_once(
    reported: Stored<BTreeSet<String>>,
    handler: &ErrorHandler,
    key: &str,
    error: FlowError,
) {
    if !reported.with(|seen| mark_once(seen, key)) {
        return;
    }

    match handler.inner() {
        ErrorHandlerInner::Js(callback) => callback.post(error),
        ErrorHandlerInner::Native(call) => call(&error),
    }
}

/// The node kinds the built-in fallback box draws.
///
/// A kind with a registered renderer never reaches this: the registration
/// draws the node instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuiltInKind {
    /// A labelled box with a source and a target handle.
    Default,

    /// A labelled box with only a source handle.
    Input,

    /// A labelled box with only a target handle.
    Output,

    /// A transparent container with no handles.
    Group,
}

impl BuiltInKind {
    /// The built-in kind a payload kind names; an unknown kind is `Default`.
    fn of(kind: Option<&str>) -> Self {
        match kind {
            Some("input") => Self::Input,
            Some("output") => Self::Output,
            Some("group") => Self::Group,
            _ => Self::Default,
        }
    }

    /// Whether the box draws a source handle on its right edge.
    fn has_source(self) -> bool {
        matches!(self, Self::Default | Self::Input)
    }

    /// Whether the box draws a target handle on its left edge.
    fn has_target(self) -> bool {
        matches!(self, Self::Default | Self::Output)
    }
}

/// Which edges one canvas layer paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EdgeLayer {
    /// Every edge, painted under the nodes.
    BelowNodes,

    /// Only edges with a parented endpoint, painted above the nodes.
    AboveNodes,
}

/// What one edge layer needs from the canvas: its hub, the stroke, and the
/// focus and dash state of this commit.
#[derive(Clone, Copy)]
struct EdgePaint<'a> {
    /// The handle registry edges route through.
    hub: &'a HandleRegistry,

    /// The view's default edge options.
    defaults: Option<&'a DefaultEdgeOptions>,

    /// The edge stroke.
    stroke: nsh_core::color::Hsla,

    /// The marker ink when neither the marker nor the view names one.
    marker_fallback: Ink,

    /// The view's default marker color.
    default_marker_color: Option<&'a str>,

    /// The focused edge, if any.
    focused: Option<&'a str>,

    /// The animated dash phase for this commit.
    dash_offset: f64,

    /// Whether selected edges paint above the others.
    elevate: bool,

    /// How the edge's `z_index` and selection combine.
    mode: ZIndexMode,

    /// The selected node ids, for an edge's endpoint lift.
    selected: &'a BTreeSet<String>,

    /// Which edges this layer paints.
    layer: EdgeLayer,
}

/// Whether `edge` belongs to `layer`: each edge paints once, so the layer
/// above the nodes takes the edges that touch a group's child and the layer
/// below takes the rest.
fn edge_in_layer(
    layer: EdgeLayer,
    edge: &EdgeRender,
    nodes: &[NodeRender],
    mode: ZIndexMode,
) -> bool {
    // `manual` has no above layer: every edge paints below, ordered by its
    // own z-index.
    if mode == ZIndexMode::Manual {
        return layer == EdgeLayer::BelowNodes;
    }

    let in_subflow = edge_in_subflow(edge, nodes);

    match layer {
        EdgeLayer::AboveNodes => in_subflow,
        EdgeLayer::BelowNodes => !in_subflow,
    }
}

/// Whether one endpoint of `edge` lives inside a group.
fn edge_in_subflow(edge: &EdgeRender, nodes: &[NodeRender]) -> bool {
    [edge.source.as_str(), edge.target.as_str()]
        .iter()
        .any(|id| {
            nodes
                .iter()
                .any(|node| node.id == *id && node.parent_id.is_some())
        })
}

/// Paints the edges `paint.layer` selects onto `painter`.
fn paint_edge_set(
    mut painter: Painter,
    edges: &[EdgeRender],
    nodes: &[NodeRender],
    visible: Option<Rect>,
    paint: EdgePaint<'_>,
) -> Painter {
    // Edges paint by z-index, ties in graph order. A selected edge gains
    // 1000 when elevation is on and the mode is not manual, and an edge
    // touching a parented or elevated-selected endpoint rides that node's z,
    // so a selection is never buried under another edge at a crossing.
    let z = PaintZ::new(nodes, paint.mode, paint.elevate, paint.selected);
    // The stroke width and the selected ink are the same for every edge in
    // this pass; read them once, not per edge.
    let width = points(tokens::number(tokens::EDGE_WIDTH, 1.0));
    let selected_stroke = color(tokens::color(tokens::EDGE_STROKE_SELECTED, || {
        theme().primary
    }));
    let mut ordered: Vec<&EdgeRender> = edges.iter().collect();

    ordered.sort_by_key(|edge| z.edge_z(edge));

    for edge in ordered {
        if !edge_in_layer(paint.layer, edge, nodes, paint.mode) {
            continue;
        }

        let Some(source_node) = nodes.iter().find(|node| node.id == edge.source) else {
            continue;
        };
        let Some(target_node) = nodes.iter().find(|node| node.id == edge.target) else {
            continue;
        };

        if edge_hidden(edge, source_node, target_node) {
            continue;
        }

        if let Some(visible) = visible
            && (!rect_has_area(visible) || !edge_overlaps(source_node, target_node, visible))
        {
            continue;
        }

        let Some(routed) = route_edge(edge, nodes, paint.hub, paint.defaults) else {
            continue;
        };
        let resolved = resolved_edge_options(edge, paint.defaults);

        let stroke = if edge.selected {
            selected_stroke
        } else {
            paint.stroke
        };

        painter = painter.stroke_color(stroke).line_width(width);

        if resolved.animated {
            painter = painter
                .line_dash(&[ANIMATED_DASH, ANIMATED_DASH_GAP])
                .line_dash_offset(points(paint.dash_offset));
        } else {
            painter = painter.line_dash(&[]);
        }

        painter = painter.stroke_svg(&routed.path.path);

        if paint.focused == Some(edge.id.as_str()) {
            let ring = color(theme().ring);

            painter = painter
                .stroke_color(ring)
                .line_width(width + 0.5)
                .stroke_svg(&routed.path.path)
                .stroke_color(stroke)
                .line_width(width);
        }

        painter = paint_edge_markers(
            painter,
            resolved.marker_start.as_ref(),
            resolved.marker_end.as_ref(),
            &routed,
            paint.marker_fallback,
            paint.default_marker_color,
        );
    }

    painter
}

/// The ink a marker paints with: its own color, else the view's default
/// marker color, else `fallback` (the `border` role).
fn marker_ink(marker: &EdgeMarker, default_marker_color: Option<&str>, fallback: Ink) -> Ink {
    marker
        .color
        .as_deref()
        .and_then(Ink::parse)
        .or_else(|| default_marker_color.and_then(Ink::parse))
        .unwrap_or(fallback)
}

/// Paints one edge's marker at `tip`, pointing along `direction`.
///
/// An open arrow strokes its two arms; a closed arrow fills the triangle.
fn paint_marker(
    painter: Painter,
    marker: &EdgeMarker,
    tip: Point,
    direction: Point,
    ink: Ink,
) -> Painter {
    let width = marker.width.unwrap_or(12.5);
    let height = marker.height.unwrap_or(12.5);

    let Some([tip, left, right]) = marker_triangle(tip, direction, width, height) else {
        return painter;
    };

    match marker.kind {
        MarkerType::Arrow => painter
            .begin_path()
            .move_to(points(left.x), points(left.y))
            .line_to(points(tip.x), points(tip.y))
            .line_to(points(right.x), points(right.y))
            .stroke_style(ink)
            .line_width(MARKER_ARM_WIDTH)
            .stroke(),
        MarkerType::ArrowClosed => painter
            .begin_path()
            .move_to(points(tip.x), points(tip.y))
            .line_to(points(left.x), points(left.y))
            .line_to(points(right.x), points(right.y))
            .close_path()
            .fill_style(ink)
            .fill(),
    }
}

/// Paints both markers of an edge after its path.
fn paint_edge_markers(
    painter: Painter,
    marker_start: Option<&EdgeMarker>,
    marker_end: Option<&EdgeMarker>,
    routed: &RoutedPath,
    fallback: Ink,
    default_marker_color: Option<&str>,
) -> Painter {
    let mut painter = painter;

    if let Some(marker) = marker_start {
        painter = paint_marker(
            painter,
            marker,
            routed.points.first().copied().unwrap_or_default(),
            routed.source_tangent,
            marker_ink(marker, default_marker_color, fallback),
        );
    }

    if let Some(marker) = marker_end {
        painter = paint_marker(
            painter,
            marker,
            routed.points.last().copied().unwrap_or_default(),
            routed.target_tangent,
            marker_ink(marker, default_marker_color, fallback),
        );
    }

    painter
}

/// One invisible reconnect hit view at a moved endpoint.
///
/// The view's pan claims the gesture so the node cannot drag; its drop
/// resolves from the fixed endpoint, which is never a candidate itself.
fn reconnect_endpoint_view(
    hub: &ConnectionContext,
    edge: &EdgeRender,
    fixed: &RegisteredHandle,
    moved: &RegisteredHandle,
    radius: f64,
    conn_x: AnimatedValue,
    conn_y: AnimatedValue,
) -> AnyElement {
    // Offset the hit view outward along the handle's side, past the dot it
    // shares the point with, so a press on the handle still starts a
    // connection and the ring just outside it grabs the edge end. The views
    // render below the nodes, so the dot wins where they meet, as the
    // reference's edge updaters do under its node layer.
    let anchor = handle_anchor(moved);
    let offset = radius + moved.rect.width * 0.5;
    let center = match moved.position {
        crate::core::edges::FlowPosition::Left => Point {
            x: anchor.x - offset,
            y: anchor.y,
        },
        crate::core::edges::FlowPosition::Right => Point {
            x: anchor.x + offset,
            y: anchor.y,
        },
        crate::core::edges::FlowPosition::Top => Point {
            x: anchor.x,
            y: anchor.y - offset,
        },
        crate::core::edges::FlowPosition::Bottom => Point {
            x: anchor.x,
            y: anchor.y + offset,
        },
    };
    let diameter = radius * 2.0;

    let start_hub = hub.clone();
    let start_fixed = fixed.clone();
    let start_edge = edge.clone();
    let start_side = crate::components::connect::bridge_kind(moved.kind);
    let end_hub = hub.clone();
    let pan_hub = hub.clone();
    let label = format!(
        "reconnect {} {} {}",
        edge.id,
        crate::components::connect::kind_tag(moved.kind),
        moved.id.as_deref().unwrap_or("default"),
    );

    view()
        .absolute()
        .left(px(points(center.x - radius)))
        .top(px(points(center.y - radius)))
        .size(px(points(diameter)))
        .hit_slop(EdgeInsets::all(px(points(radius))))
        .pan_values(Some(&conn_x), Some(&conn_y))
        // A locked canvas must not have the dot swallow the gesture.
        .pan_enabled(move || pan_hub.input_allowed())
        .role(AccessibilityRole::Button)
        .label(label)
        .on_pan_start(move |event: &PanEvent| {
            if !start_hub.input_allowed() {
                return;
            }

            start_hub.emit_reconnect_start(&start_edge, start_side);
            let origin = Point {
                x: f64::from(event.origin.x.0),
                y: f64::from(event.origin.y.0),
            };
            start_hub.begin_pan(start_fixed.clone(), anchor, origin, Some(&start_edge));
        })
        .on_pan_end(move |event: &PanEvent| {
            if event.cancelled || !end_hub.input_allowed() {
                end_hub.cancel_pan();
            } else {
                end_hub.finish_pan(event.value_x.unwrap_or(0.0), event.value_y.unwrap_or(0.0));
            }
        })
        .into_element()
}

/// The in-progress line's resolved ink, width, and dash.
fn resolved_connection_line(style: Option<&ConnectionLineStyle>, primary: Ink) -> (Ink, f64, bool) {
    let ink = style
        .and_then(|style| style.color.as_deref())
        .and_then(Ink::parse)
        .unwrap_or(primary);
    let width = style
        .and_then(|style| style.width)
        .filter(|width| width.is_finite() && *width >= 0.0)
        .unwrap_or(2.0);
    let dashed = style.is_some_and(|style| style.dashed);

    (ink, width, dashed)
}

/// Draws the in-progress connection from its fixed anchor to the animated
/// pointer offset, in the chosen line kind.
///
/// The endpoint is a derived animated value, so the canvas redraws it
/// natively while the pointer moves. The bezier control points are a fraction
/// of the current offset rather than the reference's sqrt-distance curvature:
/// animated arithmetic has no square root, and the line must follow without a
/// per-frame callback.
fn paint_connection(
    mut painter: Painter,
    active: &ActiveConnection,
    conn_x: AnimatedNode,
    conn_y: AnimatedNode,
    zoom: AnimatedValue,
    kind: ConnectionLineKind,
    style: Option<&ConnectionLineStyle>,
) -> Painter {
    let (ink, width, dashed) = resolved_connection_line(style, color(theme().primary).into());
    let anchor = handle_anchor(&active.from);
    let ax = points(anchor.x);
    let ay = points(anchor.y);

    let to_x = conn_x.div(&zoom).add(ax);
    let to_y = conn_y.div(&zoom).add(ay);

    painter = painter
        .stroke_style(ink)
        .line_width(points(width))
        .begin_path();

    if dashed {
        painter = painter.line_dash(&[CONNECTION_DASH, CONNECTION_GAP]);
    }

    match kind {
        ConnectionLineKind::Straight => {
            painter = painter.move_to(ax, ay).line_to(&to_x, &to_y);
        }
        ConnectionLineKind::Step | ConnectionLineKind::SmoothStep => {
            // Radius 0 renders a plain step, as the reference's smoothstep
            // with no corner rounding. The bend sits at the midpoint of the
            // offset, in animated arithmetic, so the corner tracks the
            // pointer without a per-frame callback.
            match active.from.position {
                FlowPosition::Right | FlowPosition::Left => {
                    let mid = to_x.sub(ax).mul(0.5).add(ax);

                    painter = painter
                        .move_to(ax, ay)
                        .line_to(&mid, ay)
                        .line_to(&mid, &to_y)
                        .line_to(&to_x, &to_y);
                }
                FlowPosition::Bottom | FlowPosition::Top => {
                    let mid = to_y.sub(ay).mul(0.5).add(ay);

                    painter = painter
                        .move_to(ax, ay)
                        .line_to(ax, &mid)
                        .line_to(&to_x, &mid)
                        .line_to(&to_x, &to_y);
                }
            }
        }
        ConnectionLineKind::Bezier | ConnectionLineKind::SimpleBezier => {
            let dx = to_x.sub(ax).mul(CONNECTION_CURVATURE_FRACTION);
            let dy = to_y.sub(ay).mul(CONNECTION_CURVATURE_FRACTION);
            let to = |x: CanvasArg, y: CanvasArg| nsh_core::Point { x, y };

            painter = match active.from.position {
                FlowPosition::Right => {
                    let c1 = to(CanvasArg::from(&dx.add(ax)), CanvasArg::from(ay));
                    let c2 = to(CanvasArg::from(&to_x.sub(&dx)), CanvasArg::from(&to_y));
                    let end = to(CanvasArg::from(&to_x), CanvasArg::from(&to_y));

                    painter.move_to(ax, ay).bezier_curve_to(c1, c2, end)
                }
                FlowPosition::Left => {
                    let c1 = to(CanvasArg::from(&dx.mul(-1.0).add(ax)), CanvasArg::from(ay));
                    let c2 = to(CanvasArg::from(&to_x.add(&dx)), CanvasArg::from(&to_y));
                    let end = to(CanvasArg::from(&to_x), CanvasArg::from(&to_y));

                    painter.move_to(ax, ay).bezier_curve_to(c1, c2, end)
                }
                FlowPosition::Bottom => {
                    let c1 = to(CanvasArg::from(ax), CanvasArg::from(&dy.add(ay)));
                    let c2 = to(CanvasArg::from(&to_x), CanvasArg::from(&to_y.sub(&dy)));
                    let end = to(CanvasArg::from(&to_x), CanvasArg::from(&to_y));

                    painter.move_to(ax, ay).bezier_curve_to(c1, c2, end)
                }
                FlowPosition::Top => {
                    let c1 = to(CanvasArg::from(ax), CanvasArg::from(&dy.mul(-1.0).add(ay)));
                    let c2 = to(CanvasArg::from(&to_x), CanvasArg::from(&to_y.add(&dy)));
                    let end = to(CanvasArg::from(&to_x), CanvasArg::from(&to_y));

                    painter.move_to(ax, ay).bezier_curve_to(c1, c2, end)
                }
            };
        }
    }

    painter.stroke()
}

/// The renderer's transforms are `f32`; viewport values in their range draw
/// at the precision the canvas can represent.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the renderer transforms are f32; viewport values in that range draw with f32 precision"
)]
fn points(value: f64) -> f32 {
    value as f32
}

/// The key that turns a background drag into a box selection by default.
const DEFAULT_SELECTION_KEY: &str = "Shift";

/// Whether the canvas accepts input: the app's prop and the controls' lock
/// both have to be on.
pub(crate) fn input_allowed(scope_enabled: Signal<bool>, prop_enabled: Prop<bool>) -> bool {
    input_gate(scope_enabled.get_untracked(), prop_enabled.get_untracked())
}

/// Whether both switches are on: the scope's lock state and the app's prop.
fn input_gate(scope_enabled: bool, prop_enabled: bool) -> bool {
    scope_enabled && prop_enabled
}

/// Whether `modifiers` holds the modifier named by `code`.
///
/// One name per modifier, in the spellings the platforms and the reference
/// use: `Meta`/`Cmd`/`Command`, `Control`/`Ctrl`, `Shift`, `Alt`/`Option`.
/// Any other name matches nothing.
fn modifier_matches(modifiers: Modifiers, code: &str) -> bool {
    let code = code.trim();

    if code.eq_ignore_ascii_case("meta")
        || code.eq_ignore_ascii_case("cmd")
        || code.eq_ignore_ascii_case("command")
        || code.eq_ignore_ascii_case("super")
    {
        return modifiers.cmd;
    }

    if code.eq_ignore_ascii_case("control") || code.eq_ignore_ascii_case("ctrl") {
        return modifiers.ctrl;
    }

    if code.eq_ignore_ascii_case("shift") {
        return modifiers.shift;
    }

    if code.eq_ignore_ascii_case("alt")
        || code.eq_ignore_ascii_case("option")
        || code.eq_ignore_ascii_case("opt")
    {
        return modifiers.alt;
    }

    false
}

/// Whether any alternative in `spec` matches the press's modifiers.
fn spec_matches(modifiers: Modifiers, spec: &KeySpec) -> bool {
    spec.codes()
        .iter()
        .any(|code| !code.is_empty() && modifier_matches(modifiers, code))
}

/// Whether the press's modifiers ask for a multi selection.
///
/// `None` keeps the platform default (Meta on Apple platforms, Control
/// elsewhere); an empty list turns multi selection off.
fn multi_modifier(modifiers: Modifiers, spec: Option<&KeySpec>) -> bool {
    match spec {
        Some(spec) if spec.is_empty() => false,
        Some(spec) => spec_matches(modifiers, spec),
        None => {
            if os() == Os::MacOs {
                modifiers.cmd
            } else {
                modifiers.ctrl
            }
        }
    }
}

/// Whether the press's modifiers hold the box-selection key.
fn selection_modifier(modifiers: Modifiers, spec: Option<&KeySpec>) -> bool {
    spec.is_some_and(|spec| spec_matches(modifiers, spec))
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

impl AriaStrings {
    /// Resolves `config` over the English defaults.
    pub(crate) fn resolve(config: Option<&AriaLabelConfig>) -> Self {
        Self {
            flow: config
                .and_then(|config| config.flow.clone())
                .unwrap_or_else(|| "Flow canvas".to_owned()),
            node: config
                .and_then(|config| config.node.clone())
                .unwrap_or_else(|| "node {id}".to_owned()),
            edge: config
                .and_then(|config| config.edge.clone())
                .unwrap_or_else(|| "edge {id}".to_owned()),
            selection: config
                .and_then(|config| config.selection.clone())
                .unwrap_or_else(|| "{nodes} and {edges} selected".to_owned()),
            move_node: config
                .and_then(|config| config.move_.clone())
                .unwrap_or_else(|| {
                    "Moved selected node {direction}. New position, x: {x}, y: {y}".to_owned()
                }),
            deletion: config
                .and_then(|config| config.deletion.clone())
                .unwrap_or_else(|| "{nodes} and {edges} deleted".to_owned()),
            nothing: config
                .and_then(|config| config.nothing.clone())
                .unwrap_or_else(|| "Nothing selected".to_owned()),
            zoom_in: config
                .and_then(|config| config.zoom_in.clone())
                .unwrap_or_else(|| "Zoom in".to_owned()),
            zoom_out: config
                .and_then(|config| config.zoom_out.clone())
                .unwrap_or_else(|| "Zoom out".to_owned()),
            fit_view: config
                .and_then(|config| config.fit_view.clone())
                .unwrap_or_else(|| "Fit view".to_owned()),
            lock: config
                .and_then(|config| config.lock.clone())
                .unwrap_or_else(|| "Lock canvas".to_owned()),
            unlock: config
                .and_then(|config| config.unlock.clone())
                .unwrap_or_else(|| "Unlock canvas".to_owned()),
            controls: config
                .and_then(|config| config.controls.clone())
                .unwrap_or_else(|| "Canvas controls".to_owned()),
            minimap: config
                .and_then(|config| config.minimap.clone())
                .unwrap_or_else(|| "Minimap".to_owned()),
            edge_labels: config
                .and_then(|config| config.edge_labels.clone())
                .unwrap_or_else(|| "Edge labels".to_owned()),
            viewport_overlay: config
                .and_then(|config| config.viewport_overlay.clone())
                .unwrap_or_else(|| "Viewport overlay".to_owned()),
            node_toolbar: config
                .and_then(|config| config.node_toolbar.clone())
                .unwrap_or_else(|| "Node toolbar".to_owned()),
            edge_toolbar: config
                .and_then(|config| config.edge_toolbar.clone())
                .unwrap_or_else(|| "Edge toolbar".to_owned()),
        }
    }

    /// One node's accessible name.
    pub(crate) fn node_label(&self, id: &str) -> String {
        self.node.replace("{id}", id)
    }

    /// One edge's accessible name.
    pub(crate) fn edge_label(&self, id: &str) -> String {
        self.edge.replace("{id}", id)
    }

    /// The selection announcement for `nodes` selected nodes and `edges`
    /// selected edges.
    pub(crate) fn selection_text(&self, nodes: usize, edges: usize) -> String {
        if nodes == 0 && edges == 0 {
            return self.nothing.clone();
        }

        self.selection
            .replace("{nodes}", &count_phrase(nodes, "node"))
            .replace("{edges}", &count_phrase(edges, "edge"))
    }

    /// The move announcement for a selection moved `direction`, landing at
    /// (`x`, `y`).
    pub(crate) fn move_text(&self, direction: &str, x: f64, y: f64) -> String {
        self.move_node
            .replace("{direction}", direction)
            .replace("{x}", &format!("{}", x.round()))
            .replace("{y}", &format!("{}", y.round()))
    }

    /// The deletion announcement for `nodes` deleted nodes and `edges`
    /// deleted edges.
    pub(crate) fn deletion_text(&self, nodes: usize, edges: usize) -> String {
        self.deletion
            .replace("{nodes}", &count_phrase(nodes, "node"))
            .replace("{edges}", &count_phrase(edges, "edge"))
    }
}

/// `count` plus its noun, with English plurals: `no edges`, `1 node`,
/// `2 nodes`.
fn count_phrase(count: usize, noun: &str) -> String {
    match count {
        0 => format!("no {noun}s"),
        1 => format!("1 {noun}"),
        count => format!("{count} {noun}s"),
    }
}

/// Emits `event` after the current input batch, so the host delivers it as
/// its own event instead of coalescing it with the batch's last event.
fn deferred(emit: &Rc<dyn Fn(NshFlowViewEvent)>, event: NshFlowViewEvent) {
    let emit = Rc::clone(emit);
    Owner::detached().run(move || {
        set_timeout(Duration::ZERO, move || emit(event));
    });
}

/// [`deferred`] for a component scope.
fn deferred_scope(scope: Scope<NshFlowViewEvent>, event: NshFlowViewEvent) {
    deferred_scope_seq(scope, vec![event]);
}

/// Emits `events` in order after the current input batch, under a detached
/// owner so disposal of the emitting view cannot drop them.
fn deferred_scope_seq(scope: Scope<NshFlowViewEvent>, events: Vec<NshFlowViewEvent>) {
    Owner::detached().run(move || {
        set_timeout(Duration::ZERO, move || {
            for event in events {
                scope.emit(event);
            }
        });
    });
}

/// [`deferred`] for an ordered sequence of events.
fn deferred_seq(emit: &Rc<dyn Fn(NshFlowViewEvent)>, events: Vec<NshFlowViewEvent>) {
    let emit = Rc::clone(emit);
    Owner::detached().run(move || {
        set_timeout(Duration::ZERO, move || {
            for event in events {
                emit(event);
            }
        });
    });
}

/// Whether a field that was set is now absent, which only a whole-item
/// change can express.
#[expect(
    clippy::ref_option,
    reason = "both sides are whole options, not a borrowed payload"
)]
fn cleared<T>(previous: &Option<T>, next: &Option<T>) -> bool {
    previous.is_some() && next.is_none()
}

/// The node changes between two committed lists.
#[expect(
    clippy::float_cmp,
    clippy::too_many_lines,
    reason = "committed values are compared exactly; one comparison per field"
)]
fn node_changes_between(old: &[NodeRender], new: &[NodeRender]) -> NodeChangeset<JsonValue> {
    let mut changes = NodeChangeset::new();
    let old_ids: BTreeSet<&str> = old.iter().map(|node| node.id.as_str()).collect();
    let new_ids: BTreeSet<&str> = new.iter().map(|node| node.id.as_str()).collect();

    for node in old {
        if !new_ids.contains(node.id.as_str()) {
            changes.remove_change(node.id.clone());
        }
    }

    for node in new {
        if !old_ids.contains(node.id.as_str()) {
            changes.add_change(Node::from(ControllerNode::from(node.clone())));
        }
    }

    for node in new {
        let Some(previous) = old.iter().find(|previous| previous.id == node.id) else {
            continue;
        };

        // A patch can set a field but not clear it, and the core node carries
        // the kind and drag gate directly: those commits take the whole item.
        let cleared = previous.kind != node.kind
            || previous.draggable != node.draggable
            || cleared(&previous.parent_id, &node.parent_id)
            || cleared(&previous.extent, &node.extent)
            || cleared(&previous.origin, &node.origin)
            || cleared(&previous.initial_width, &node.initial_width)
            || cleared(&previous.initial_height, &node.initial_height)
            || cleared(&previous.connectable, &node.connectable)
            || cleared(&previous.selectable, &node.selectable)
            || cleared(&previous.deletable, &node.deletable)
            || cleared(&previous.focusable, &node.focusable)
            || cleared(&previous.z_index, &node.z_index)
            || cleared(&previous.source_position, &node.source_position)
            || cleared(&previous.target_position, &node.target_position)
            || cleared(&previous.aria_label, &node.aria_label)
            || cleared(&previous.aria_role, &node.aria_role);

        if cleared {
            changes.replace_change(Node::from(ControllerNode::from(node.clone())));
            continue;
        }

        if previous.selected != node.selected {
            changes.selection_change(node.id.clone(), node.selected);
        }

        if previous.x != node.x || previous.y != node.y {
            changes.position_change(
                node.id.clone(),
                Point {
                    x: node.x,
                    y: node.y,
                },
            );
        }

        let bounds = node_bounds(node);
        let previous_bounds = node_bounds(previous);

        if previous_bounds.width != bounds.width || previous_bounds.height != bounds.height {
            changes.dimension_change(
                node.id.clone(),
                crate::core::elements::Size {
                    width: bounds.width,
                    height: bounds.height,
                },
            );
        }

        if previous.data != node.data {
            // Replace, not merge: a removed key must disappear.
            changes.data_change_replace(node.id.clone(), node.data.clone());
        }

        let mut patch = NodePatch::default();

        if previous.dragging != node.dragging {
            patch.dragging = Some(node.dragging);
        }
        if previous.resizing != node.resizing {
            patch.resizing = Some(node.resizing);
        }
        if previous.hidden != node.hidden {
            patch.hidden = Some(node.hidden);
        }
        if previous.connectable != node.connectable {
            patch.connectable = node.connectable;
        }
        if previous.selectable != node.selectable {
            patch.selectable = node.selectable;
        }
        if previous.deletable != node.deletable {
            patch.deletable = node.deletable;
        }
        if previous.focusable != node.focusable {
            patch.focusable = node.focusable;
        }
        if previous.z_index != node.z_index {
            patch.z_index = node.z_index;
        }
        if previous.source_position != node.source_position {
            patch.source_position = node.source_position.map(crate::bridge::flow_side);
        }
        if previous.target_position != node.target_position {
            patch.target_position = node.target_position.map(crate::bridge::flow_side);
        }
        if previous.aria_label != node.aria_label {
            patch.aria_label.clone_from(&node.aria_label);
        }
        if previous.aria_role != node.aria_role {
            patch.aria_role.clone_from(&node.aria_role);
        }
        if previous.expand_parent != node.expand_parent {
            patch.expand_parent = Some(node.expand_parent);
        }
        if previous.parent_id != node.parent_id {
            patch.parent_id.clone_from(&node.parent_id);
        }
        if previous.extent != node.extent {
            patch.extent = node.extent;
        }
        if previous.origin != node.origin {
            patch.origin = node.origin;
        }
        if previous.initial_width != node.initial_width {
            patch.initial_width = node.initial_width;
        }
        if previous.initial_height != node.initial_height {
            patch.initial_height = node.initial_height;
        }

        if patch.dragging.is_some()
            || patch.resizing.is_some()
            || patch.hidden.is_some()
            || patch.connectable.is_some()
            || patch.selectable.is_some()
            || patch.deletable.is_some()
            || patch.focusable.is_some()
            || patch.z_index.is_some()
            || patch.source_position.is_some()
            || patch.target_position.is_some()
            || patch.aria_label.is_some()
            || patch.aria_role.is_some()
            || patch.expand_parent.is_some()
            || patch.parent_id.is_some()
            || patch.extent.is_some()
            || patch.origin.is_some()
            || patch.initial_width.is_some()
            || patch.initial_height.is_some()
        {
            changes.update_change(node.id.clone(), patch);
        }
    }

    changes
}

/// The edge changes between two committed lists.
#[expect(
    clippy::too_many_lines,
    reason = "one comparison per committed field keeps the diff exhaustive"
)]
fn edge_changes_between(old: &[EdgeRender], new: &[EdgeRender]) -> EdgeChangeset<JsonValue> {
    let mut changes = EdgeChangeset::new();
    let old_ids: BTreeSet<&str> = old.iter().map(|edge| edge.id.as_str()).collect();
    let new_ids: BTreeSet<&str> = new.iter().map(|edge| edge.id.as_str()).collect();

    for edge in old {
        if !new_ids.contains(edge.id.as_str()) {
            changes.remove_change(edge.id.clone());
        }
    }

    for edge in new {
        if !old_ids.contains(edge.id.as_str()) {
            changes.add_change(Edge::from(ControllerEdge::from(edge.clone())));
        }
    }

    for edge in new {
        let Some(previous) = old.iter().find(|previous| previous.id == edge.id) else {
            continue;
        };

        // A patch can set a field but not clear it, so a clearing transition
        // carries the whole edge instead.
        let cleared = cleared(&previous.source_handle, &edge.source_handle)
            || cleared(&previous.target_handle, &edge.target_handle)
            || cleared(&previous.kind, &edge.kind)
            || cleared(&previous.path_options, &edge.path_options)
            || cleared(&previous.marker_start, &edge.marker_start)
            || cleared(&previous.marker_end, &edge.marker_end)
            || cleared(&previous.selectable, &edge.selectable)
            || cleared(&previous.deletable, &edge.deletable)
            || cleared(&previous.focusable, &edge.focusable)
            || cleared(&previous.reconnectable, &edge.reconnectable)
            || cleared(&previous.interaction_width, &edge.interaction_width)
            || cleared(&previous.z_index, &edge.z_index)
            || cleared(&previous.aria_label, &edge.aria_label)
            || cleared(&previous.aria_role, &edge.aria_role)
            || cleared(&previous.edge_type, &edge.edge_type)
            || cleared(&previous.label, &edge.label)
            || cleared(&previous.label_show_bg, &edge.label_show_bg)
            || cleared(&previous.label_bg_padding, &edge.label_bg_padding)
            || cleared(&previous.label_bg_radius, &edge.label_bg_radius);

        if cleared {
            changes.replace_change(Edge::from(ControllerEdge::from(edge.clone())));
            continue;
        }

        if previous.selected != edge.selected {
            changes.selection_change(edge.id.clone(), edge.selected);
        }

        if previous.data != edge.data {
            // Replace, not merge: a removed key must disappear.
            changes.data_change_replace(edge.id.clone(), edge.data.clone());
        }

        let mut patch = EdgePatch::default();

        if previous.source != edge.source {
            patch.source = Some(edge.source.clone());
        }
        if previous.target != edge.target {
            patch.target = Some(edge.target.clone());
        }
        if previous.source_handle != edge.source_handle {
            patch.source_handle.clone_from(&edge.source_handle);
        }
        if previous.target_handle != edge.target_handle {
            patch.target_handle.clone_from(&edge.target_handle);
        }
        if previous.kind != edge.kind {
            patch.kind = edge.kind.map(Into::into);
        }
        if previous.path_options != edge.path_options {
            patch.path_options = edge.path_options.clone().map(Into::into);
        }
        if previous.marker_start != edge.marker_start {
            patch.marker_start = edge.marker_start.clone().map(Into::into);
        }
        if previous.marker_end != edge.marker_end {
            patch.marker_end = edge.marker_end.clone().map(Into::into);
        }
        if previous.hidden != edge.hidden {
            patch.hidden = Some(edge.hidden);
        }
        if previous.selectable != edge.selectable {
            patch.selectable = edge.selectable;
        }
        if previous.deletable != edge.deletable {
            patch.deletable = edge.deletable;
        }
        if previous.focusable != edge.focusable {
            patch.focusable = edge.focusable;
        }
        if previous.reconnectable != edge.reconnectable {
            patch.reconnectable = edge.reconnectable;
        }
        if previous.interaction_width != edge.interaction_width {
            patch.interaction_width = edge.interaction_width;
        }
        if previous.z_index != edge.z_index {
            patch.z_index = edge.z_index;
        }
        if previous.animated != edge.animated {
            patch.animated = Some(edge.animated);
        }
        if previous.aria_label != edge.aria_label {
            patch.aria_label.clone_from(&edge.aria_label);
        }
        if previous.aria_role != edge.aria_role {
            patch.aria_role.clone_from(&edge.aria_role);
        }
        if previous.edge_type != edge.edge_type {
            patch.edge_type.clone_from(&edge.edge_type);
        }
        if previous.label != edge.label {
            patch.label.clone_from(&edge.label);
        }
        if previous.label_show_bg != edge.label_show_bg {
            patch.label_show_bg = edge.label_show_bg;
        }
        if previous.label_bg_padding != edge.label_bg_padding {
            patch.label_bg_padding = edge.label_bg_padding;
        }
        if previous.label_bg_radius != edge.label_bg_radius {
            patch.label_bg_radius = edge.label_bg_radius;
        }

        if patch.source.is_some()
            || patch.target.is_some()
            || patch.source_handle.is_some()
            || patch.target_handle.is_some()
            || patch.kind.is_some()
            || patch.path_options.is_some()
            || patch.marker_start.is_some()
            || patch.marker_end.is_some()
            || patch.hidden.is_some()
            || patch.selectable.is_some()
            || patch.deletable.is_some()
            || patch.focusable.is_some()
            || patch.reconnectable.is_some()
            || patch.interaction_width.is_some()
            || patch.z_index.is_some()
            || patch.animated.is_some()
            || patch.aria_label.is_some()
            || patch.aria_role.is_some()
            || patch.edge_type.is_some()
            || patch.label.is_some()
            || patch.label_show_bg.is_some()
            || patch.label_bg_padding.is_some()
            || patch.label_bg_radius.is_some()
        {
            changes.update_change(edge.id.clone(), patch);
        }
    }

    changes
}

/// The topmost visible node containing `flow`, if any.
fn node_at_flow_point(nodes: &[NodeRender], flow: Point) -> Option<&NodeRender> {
    nodes.iter().rev().find(|node| {
        if node.hidden {
            return false;
        }

        let rect = node_bounds(node);
        flow.x >= rect.x
            && flow.x <= rect.x + rect.width
            && flow.y >= rect.y
            && flow.y <= rect.y + rect.height
    })
}

/// The ids of the selected render edges.
fn selected_edge_ids(edges: &[EdgeRender]) -> BTreeSet<String> {
    edges
        .iter()
        .filter(|edge| edge.selected)
        .map(|edge| edge.id.clone())
        .collect()
}

/// The core node boxes a selection box tests.
///
/// Render nodes carry their own boxes; the core's box tests take
/// [`Node`] values, so the boxes are rebuilt around the same positions and
/// sizes the layers draw.
fn render_core_nodes(nodes: &[NodeRender], global_selectable: bool) -> Vec<Node<()>> {
    nodes
        .iter()
        .filter(|node| node_selectable(node, global_selectable))
        .map(|node| {
            let bounds = node_bounds(node);

            Node {
                id: node.id.clone(),
                position: Point {
                    x: bounds.x,
                    y: bounds.y,
                },
                width: Some(bounds.width),
                height: Some(bounds.height),
                ..Node::default()
            }
        })
        .collect()
}

/// Writes `next_nodes` and `next_edges` as the selection, through the
/// controller when there is one and through the local signals always.
///
/// The local write makes the border, the elevation order and the payloads
/// current at once; the controller's own notification confirms the same
/// flags a turn later. It is only called outside a native gesture.
fn apply_selection(
    controller: Option<&ControllerHandle>,
    nodes: Signal<Vec<NodeRender>>,
    edges: Signal<Vec<EdgeRender>>,
    selection: Signal<BTreeSet<String>>,
    next_nodes: BTreeSet<String>,
    next_edges: &BTreeSet<String>,
) {
    if let Some(handle) = controller {
        handle.with_mut(|flow| {
            for node in flow.get_nodes() {
                if node.selected != next_nodes.contains(&node.id) {
                    flow.update_node(
                        node.id.clone(),
                        crate::bridge::ControllerNodePatch {
                            selected: Some(next_nodes.contains(&node.id)),
                            ..crate::bridge::ControllerNodePatch::default()
                        },
                    );
                }
            }

            for edge in flow.get_edges() {
                if edge.selected != next_edges.contains(&edge.id) {
                    flow.update_edge(
                        edge.id.clone(),
                        crate::bridge::ControllerEdgePatch {
                            selected: Some(next_edges.contains(&edge.id)),
                            ..crate::bridge::ControllerEdgePatch::default()
                        },
                    );
                }
            }
        });
    }

    batch(|| {
        nodes.update(|list| {
            for node in list {
                node.selected = next_nodes.contains(&node.id);
            }
        });
        edges.update(|list| {
            for edge in list {
                edge.selected = next_edges.contains(&edge.id);
            }
        });
        selection.set(next_nodes);
    });
}

/// Toggles `id` in `set`.
fn toggle_id(mut set: BTreeSet<String>, id: String) -> BTreeSet<String> {
    if !set.remove(&id) {
        set.insert(id);
    }

    set
}

/// The elements a delete would remove: every selected node, and every selected
/// edge plus the edges touching a selected node.
/// The ids a delete removes from its seed: the seed itself plus every child
/// that may be removed.
///
/// A subtree goes with its parent; a node that forbids deletion keeps itself
/// and hides its own children from the walk, as the reference's
/// `getElementsToRemove` does.
fn with_descendants<'a>(
    nodes: &[NodeRender],
    seed: impl Iterator<Item = &'a str>,
) -> BTreeSet<String> {
    let known: BTreeSet<&str> = nodes.iter().map(|node| node.id.as_str()).collect();
    let mut included: BTreeSet<String> = seed
        .filter(|id| known.contains(id))
        .map(str::to_owned)
        .collect();
    let mut frontier: Vec<String> = included.iter().cloned().collect();

    while let Some(parent) = frontier.pop() {
        for node in nodes {
            if node.parent_id.as_deref() == Some(parent.as_str())
                && node_deletable(node)
                && included.insert(node.id.clone())
            {
                frontier.push(node.id.clone());
            }
        }
    }

    included
}

fn delete_set(
    nodes: &[NodeRender],
    edges: &[EdgeRender],
    selection: &BTreeSet<String>,
    defaults: Option<&DefaultEdgeOptions>,
) -> DeleteSet {
    let included = with_descendants(
        nodes,
        nodes
            .iter()
            .filter(|node| selection.contains(&node.id) && node_deletable(node))
            .map(|node| node.id.as_str()),
    );

    let selected_nodes: Vec<NodeRender> = nodes
        .iter()
        .filter(|node| included.contains(node.id.as_str()))
        .cloned()
        .map(|node| NodeRender {
            selected: true,
            ..node
        })
        .collect();
    let node_ids: BTreeSet<&str> = selected_nodes.iter().map(|node| node.id.as_str()).collect();

    let removed_edges: Vec<EdgeRender> = edges
        .iter()
        .filter(|edge| {
            edge_deletable(edge, defaults)
                && (edge.selected
                    || node_ids.contains(edge.source.as_str())
                    || node_ids.contains(edge.target.as_str()))
        })
        .cloned()
        .collect();

    DeleteSet {
        nodes: selected_nodes,
        edges: removed_edges,
    }
}

/// Removes the set through the controller or the local signals, then reports
/// the delete.
fn perform_delete(
    controller: Option<ControllerHandle>,
    nodes: Signal<Vec<NodeRender>>,
    edges: Signal<Vec<EdgeRender>>,
    selection: Signal<BTreeSet<String>>,
    announce: &DeleteAnnouncement,
    emit: &Rc<dyn Fn(NshFlowViewEvent)>,
    set: DeleteSet,
) {
    if set.nodes.is_empty() && set.edges.is_empty() {
        return;
    }

    let node_ids: Vec<String> = set.nodes.iter().map(|node| node.id.clone()).collect();
    let edge_ids: Vec<String> = set.edges.iter().map(|edge| edge.id.clone()).collect();
    let removed_nodes: BTreeSet<String> = node_ids.iter().cloned().collect();
    let removed_edges: BTreeSet<String> = edge_ids.iter().cloned().collect();

    if let Some(handle) = controller {
        handle.with_mut(|flow| {
            flow.delete_elements(node_ids, edge_ids);
        });
    }

    if announce.text.is_some() {
        announce.announced.replace(true);
    }

    batch(|| {
        nodes.update(|list| list.retain(|node| !removed_nodes.contains(&node.id)));
        edges.update(|list| list.retain(|edge| !removed_edges.contains(&edge.id)));
        selection.set(BTreeSet::new());
    });

    if let Some(aria) = &announce.text {
        announce_for_accessibility(aria.deletion_text(set.nodes.len(), set.edges.len()));
    }

    let mut delete_events = Vec::new();
    if !set.edges.is_empty() {
        delete_events.push(NshFlowViewEvent::EdgesDelete(
            crate::bridge::EdgesDeleteEvent {
                edges: set.edges.clone(),
            },
        ));
    }
    if !set.nodes.is_empty() {
        delete_events.push(NshFlowViewEvent::NodesDelete(
            crate::bridge::NodesDeleteEvent {
                nodes: set.nodes.clone(),
            },
        ));
    }
    delete_events.push(NshFlowViewEvent::Delete(DeleteEvent {
        nodes: set.nodes,
        edges: set.edges,
    }));
    deferred_seq(emit, delete_events);
}

/// What the delete flow asks before and says after a deletion.
struct DeleteGuard {
    /// The app's veto, when it has one.
    veto: Option<BeforeDelete>,

    /// Set when the delete announced itself, so the selection effect does not
    /// announce the clear as well.
    announced: Stored<bool>,

    /// The strings to announce a completed delete with, when accessibility
    /// is on.
    announce: Option<AriaStrings>,

    /// The default edge options, whose `deletable` also filters a
    /// substitute set.
    defaults: Option<DefaultEdgeOptions>,
}

/// The announcement a deletion makes, and the flag that keeps the selection
/// clear from announcing too.
#[derive(Clone)]
struct DeleteAnnouncement {
    /// Set once the deletion announced itself.
    announced: Stored<bool>,

    /// The strings, when accessibility is on.
    text: Option<AriaStrings>,
}

/// Runs the veto guard and then the deletion.
///
/// A native guard runs synchronously; a JS guard is called asynchronously (a
/// key event runs outside a JS call), and a guard that throws blocks the
/// delete too: only an explicit allow or a substitute set proceeds. A veto
/// leaves everything in place and reports nothing.
///
/// The set is snapshotted at the keypress: a JS guard that resolves after
/// the selection moved still deletes the elements the press selected.
/// The deletion set for explicitly named ids, filtered by `deletable`.
fn substitute_delete_set(
    nodes: &[NodeRender],
    edges: &[EdgeRender],
    node_ids: &[String],
    edge_ids: &[String],
    defaults: Option<&DefaultEdgeOptions>,
) -> DeleteSet {
    let wanted_nodes: BTreeSet<&str> = node_ids.iter().map(String::as_str).collect();
    let wanted_edges: BTreeSet<&str> = edge_ids.iter().map(String::as_str).collect();

    // The guard names the ids, so the nodes keep their own flags: the
    // selection remap belongs to the selection-based set only. The subtree
    // rule still applies, so naming a group never orphans its children.
    let included = with_descendants(
        nodes,
        nodes
            .iter()
            .filter(|node| wanted_nodes.contains(node.id.as_str()) && node_deletable(node))
            .map(|node| node.id.as_str()),
    );
    let selected_nodes: Vec<NodeRender> = nodes
        .iter()
        .filter(|node| included.contains(node.id.as_str()))
        .cloned()
        .collect();
    let removed_node_ids: BTreeSet<&str> =
        selected_nodes.iter().map(|node| node.id.as_str()).collect();

    let removed_edges: Vec<EdgeRender> = edges
        .iter()
        .filter(|edge| {
            edge_deletable(edge, defaults)
                && (wanted_edges.contains(edge.id.as_str())
                    || removed_node_ids.contains(edge.source.as_str())
                    || removed_node_ids.contains(edge.target.as_str()))
        })
        .cloned()
        .collect();

    DeleteSet {
        nodes: selected_nodes,
        edges: removed_edges,
    }
}

fn request_delete(
    controller: Option<ControllerHandle>,
    nodes: Signal<Vec<NodeRender>>,
    edges: Signal<Vec<EdgeRender>>,
    selection: Signal<BTreeSet<String>>,
    guard: DeleteGuard,
    emit: &Rc<dyn Fn(NshFlowViewEvent)>,
    set: DeleteSet,
) {
    let DeleteGuard {
        veto,
        announced,
        announce,
        defaults,
    } = guard;
    let announce = DeleteAnnouncement {
        announced,
        text: announce,
    };

    if let Some(veto) = veto {
        match veto.inner() {
            BeforeDeleteInner::Native(decide) => {
                let set = match decide(&set) {
                    crate::bridge::DeleteDecision::Allow => set,
                    crate::bridge::DeleteDecision::Deny => return,
                    crate::bridge::DeleteDecision::Substitute {
                        nodes: node_ids,
                        edges: edge_ids,
                    } => substitute_delete_set(
                        &nodes.get_untracked(),
                        &edges.get_untracked(),
                        &node_ids,
                        &edge_ids,
                        defaults.as_ref(),
                    ),
                };

                perform_delete(controller, nodes, edges, selection, &announce, emit, set);
                return;
            }
            BeforeDeleteInner::Js(callback) => {
                // The task outlives the guard borrow.
                let callback = callback.clone();
                let task_set = set;
                let task_nodes = nodes.get_untracked();
                let task_edges = edges.get_untracked();
                let task_controller = controller;
                #[expect(
                    clippy::redundant_clone,
                    reason = "the spawned task must own the announcement"
                )]
                let task_announce = announce.clone();
                let task_emit = Rc::clone(emit);

                spawn(async move {
                    let Ok(decision) = callback.call_async(task_set.clone()).await else {
                        return;
                    };
                    let set = match decision {
                        crate::bridge::DeleteDecision::Allow => task_set,
                        crate::bridge::DeleteDecision::Deny => return,
                        crate::bridge::DeleteDecision::Substitute { nodes, edges } => {
                            substitute_delete_set(
                                &task_nodes,
                                &task_edges,
                                &nodes,
                                &edges,
                                defaults.as_ref(),
                            )
                        }
                    };

                    perform_delete(
                        task_controller,
                        nodes,
                        edges,
                        selection,
                        &task_announce,
                        &task_emit,
                        set,
                    );
                });

                return;
            }
        }
    }

    perform_delete(controller, nodes, edges, selection, &announce, emit, set);
}

/// The id of the painted edge nearest `point`, within `width`.
fn edge_at_flow_point(
    nodes: &[NodeRender],
    edges: &[EdgeRender],
    registry: &HandleRegistry,
    defaults: Option<&DefaultEdgeOptions>,
    point: Point,
    width: f64,
    global_selectable: bool,
) -> Option<String> {
    let mut nearest: Option<(&str, f64)> = None;

    for edge in edges {
        let resolved = resolved_edge_options(edge, defaults);

        if edge.hidden || !resolved.selectable.unwrap_or(global_selectable) {
            continue;
        }

        let (Some(source_node), Some(target_node)) = (
            nodes.iter().find(|node| node.id == edge.source),
            nodes.iter().find(|node| node.id == edge.target),
        ) else {
            continue;
        };

        if source_node.hidden || target_node.hidden {
            continue;
        }

        let Some((source, target)) = edge_endpoints(edge, nodes, registry) else {
            continue;
        };
        let distance = distance_to_edge(
            point,
            EdgeHit {
                id: edge.id.as_str(),
                source,
                target,
                kind: resolved.kind,
                options: resolved.path_options,
            },
        );
        let allowed = edge_hit_width(edge, width);

        if distance > allowed {
            continue;
        }

        if nearest.is_none_or(|(_, best)| distance < best) {
            nearest = Some((edge.id.as_str(), distance));
        }
    }

    nearest.map(|(id, _)| id.to_owned())
}

/// Paints the selection marquee in flow coordinates.
///
/// The corners are the gesture's start plus its live offset divided by the
/// zoom, so the platform moves them natively without a per-frame callback. The
/// border is dashed in the theme's ring color and the fill is the primary color
/// at low opacity.
fn paint_marquee(
    painter: Painter,
    box_gesture: Signal<Option<BoxGesture>>,
    start_x: AnimatedValue,
    start_y: AnimatedValue,
    offset_x: AnimatedNode,
    offset_y: AnimatedNode,
    zoom: AnimatedValue,
) -> Painter {
    if box_gesture.get().is_none() {
        return painter;
    }

    let right = start_x.add(&offset_x.div(&zoom));
    let bottom = start_y.add(&offset_y.div(&zoom));
    // Canvas paints take packed colors, not the adaptive pair.
    let base = color(tokens::color(tokens::SELECTION_FILL, || theme().primary));
    let ring = color(tokens::color(tokens::SELECTION_STROKE, || theme().ring));

    painter
        .begin_path()
        .move_to(&start_x, &start_y)
        .line_to(&right, &start_y)
        .line_to(&right, &bottom)
        .line_to(&start_x, &bottom)
        .close_path()
        .fill_style(base.opacity(SELECTION_FILL_OPACITY))
        .fill()
        .stroke_color(ring)
        .line_width(1.0)
        .line_dash(&[SELECTION_DASH, SELECTION_GAP])
        .stroke()
}

/// Whether a focus event belongs to the pointer press that preceded it.
///
/// A press focuses its node or edge so the keyboard and the pointer agree on
/// what is current, but the press reports through the selection change: it
/// neither announces the focus nor moves the viewport. The press records
/// itself in `pending`; the focus event consumes the record, which also
/// clears a stale one when the press raised no focus event because the
/// element already had it.
fn pointer_focused(pending: Stored<Option<String>>, id: &str) -> bool {
    pending.with(|slot| slot.take().is_some_and(|recorded| recorded == id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::EdgeKind;
    use nsh_core::JsonValue;

    /// A JSON object from key/value pairs, for payload fixtures.
    #[expect(
        clippy::default_trait_access,
        reason = "serde_json's map type is not nameable from this crate"
    )]
    fn json_object(entries: &[(&str, JsonValue)]) -> JsonValue {
        let mut value = JsonValue::Object(Default::default());

        if let JsonValue::Object(map) = &mut value {
            for (key, item) in entries {
                map.insert((*key).to_owned(), item.clone());
            }
        }

        value
    }

    #[test]
    fn input_needs_both_the_scope_and_the_prop() {
        assert!(input_gate(true, true));
        assert!(!input_gate(false, true));
        assert!(!input_gate(true, false));
        assert!(!input_gate(false, false));
    }

    #[test]
    fn fit_bounds_unions_the_visible_nodes() {
        let mut hidden = NodeRender::new("c", 600.0, 400.0, "C");
        hidden.hidden = true;
        let nodes = [
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 300.0, 200.0, "B"),
            hidden,
        ];

        assert_eq!(
            fit_bounds(&nodes, false),
            Some(Rect {
                x: 0.0,
                y: 0.0,
                width: 450.0,
                height: 256.0,
            }),
            "the union must cover the visible fallback boxes only",
        );
        assert_eq!(
            fit_bounds(&nodes[..2], true),
            fit_bounds(&nodes, false),
            "with no hidden node the two calls agree",
        );
        assert_eq!(
            fit_bounds(&nodes, true).map(|bounds| (bounds.width, bounds.height)),
            Some((750.0, 456.0)),
            "a hidden node joins the box when included",
        );
        assert_eq!(fit_bounds(&[], true), None, "an empty list has no bounds");
    }

    #[test]
    fn handles_sit_on_the_side_midpoints() {
        let bounds = Rect {
            x: 10.0,
            y: 20.0,
            width: 150.0,
            height: 56.0,
        };

        assert_eq!(
            side_midpoint(bounds, FlowPosition::Right),
            Point { x: 160.0, y: 48.0 },
            "the source handle must be the right edge midpoint",
        );
        assert_eq!(
            side_midpoint(bounds, FlowPosition::Left),
            Point { x: 10.0, y: 48.0 },
            "the target handle must be the left edge midpoint",
        );
    }

    #[test]
    fn edge_endpoints_use_registered_handles_with_offsets() {
        use crate::components::connect::{RegisteredEntry, handle_rect};

        let registry = HandleRegistry::default();
        let bounds = Rect {
            x: 0.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };

        registry.insert(
            "a\u{1f}source\u{1f}out".to_owned(),
            RegisteredEntry {
                handle: RegisteredHandle {
                    node_id: "a".to_owned(),
                    id: Some("out".to_owned()),
                    kind: HandleKind::Source,
                    position: FlowPosition::Right,
                    rect: handle_rect(bounds, FlowPosition::Right, 20.0),
                },
                rule: None,
                connectable: true,
                connectable_start: true,
                connectable_end: true,
            },
        );

        let nodes = vec![
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 200.0, 0.0, "B"),
        ];
        let edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            source_handle: Some("out".to_owned()),
            target: "b".to_owned(),
            target_handle: None,
            ..EdgeRender::default()
        };

        let (source, target) = edge_endpoints(&edge, &nodes, &registry).expect("both nodes exist");

        assert_eq!(
            source,
            EdgeEndpoint {
                point: Point { x: 150.0, y: 48.0 },
                side: FlowPosition::Right,
            },
            "the source endpoint uses the registered handle's offset anchor",
        );
        assert_eq!(
            target,
            EdgeEndpoint {
                point: Point { x: 200.0, y: 28.0 },
                side: FlowPosition::Left,
            },
            "a missing target handle falls back to the left midpoint",
        );
    }

    #[test]
    fn an_unregistered_handle_falls_back_to_the_source_midpoint() {
        let registry = HandleRegistry::default();
        let nodes = vec![
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 200.0, 0.0, "B"),
        ];
        let edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            source_handle: Some("missing".to_owned()),
            target: "b".to_owned(),
            target_handle: None,
            ..EdgeRender::default()
        };

        let (source, _) = edge_endpoints(&edge, &nodes, &registry).expect("both nodes exist");

        assert_eq!(
            source.point,
            Point { x: 150.0, y: 28.0 },
            "an unregistered handle id falls back to the source midpoint",
        );
    }

    #[test]
    fn declared_node_sides_choose_the_fallback_endpoints() {
        use crate::bridge::HandleSide;

        let registry = HandleRegistry::default();
        let mut source_node = NodeRender::new("a", 0.0, 0.0, "A");
        source_node.source_position = Some(HandleSide::Top);
        let mut target_node = NodeRender::new("b", 200.0, 0.0, "B");
        target_node.target_position = Some(HandleSide::Bottom);

        let nodes = vec![source_node, target_node];
        let edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };

        let (source, target) = edge_endpoints(&edge, &nodes, &registry).expect("both nodes exist");

        assert_eq!(
            source.side,
            FlowPosition::Top,
            "the node's source_position is the fallback side",
        );
        assert_eq!(
            source.point,
            Point { x: 75.0, y: 0.0 },
            "the top fallback uses the top midpoint",
        );
        assert_eq!(target.side, FlowPosition::Bottom);
        assert_eq!(
            target.point,
            Point { x: 275.0, y: 56.0 },
            "the bottom fallback uses the bottom midpoint",
        );
    }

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
    fn wheel_pan_filters_the_axis_and_normalizes_lines() {
        let points = WheelDelta::Points(point(px(40.0), px(20.0)));

        assert_eq!(
            wheel_pan_delta(points, PanOnScrollMode::Free),
            (40.0, 20.0),
            "free mode must pass both axes",
        );
        assert_eq!(
            wheel_pan_delta(points, PanOnScrollMode::Vertical),
            (0.0, 20.0),
            "vertical mode must drop the horizontal axis",
        );
        assert_eq!(
            wheel_pan_delta(points, PanOnScrollMode::Horizontal),
            (40.0, 0.0),
            "horizontal mode must drop the vertical axis",
        );

        let lines = WheelDelta::Lines(point(1.0, 2.0));
        assert_eq!(
            wheel_pan_delta(lines, PanOnScrollMode::Free),
            (WHEEL_LINE_POINTS, 2.0 * WHEEL_LINE_POINTS),
            "line deltas must normalize to points, as the reference does",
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
    fn culling_keeps_intersecting_nodes_and_edges() {
        let visible = Rect {
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 600.0,
        };
        let inside = NodeRender::new("a", 100.0, 100.0, "A");
        let far = NodeRender::new("b", 2000.0, 2000.0, "B");

        assert!(
            node_visible(&inside, visible),
            "a node inside the rectangle must render",
        );
        assert!(
            !node_visible(&far, visible),
            "a node outside the rectangle must be culled",
        );
        assert!(
            edge_overlaps(&inside, &inside, visible),
            "an edge inside the rectangle must render",
        );
        assert!(
            !edge_overlaps(&far, &far, visible),
            "an edge whose endpoints are outside the rectangle must be culled",
        );
    }

    #[test]
    fn pinch_steps_add_the_delta_to_the_factor() {
        let step = pinch_step_zoom(1.5, 0.1);
        assert!(
            (step - 1.65).abs() < 1e-9,
            "a 0.1 pinch delta must scale 1.5 to 1.65; got {step}"
        );

        let none = pinch_step_zoom(2.0, 0.0);
        assert!(
            (none - 2.0).abs() < 1e-9,
            "a zero pinch delta must not zoom; got {none}"
        );
    }

    #[test]
    fn pinch_end_scales_the_start_around_the_center() {
        let limits = ZoomRange::default();
        let start = Viewport {
            x: -10.0,
            y: 8.0,
            zoom: 1.0,
        };
        let size = (800.0, 600.0);

        let settled = pinch_end_viewport(start, 2.0, size, &limits);
        assert_eq!(
            settled,
            Viewport {
                x: -420.0,
                y: -284.0,
                zoom: 2.0,
            },
            "a settled pinch must double the start zoom around the view center (400, 300); got {settled:?}",
        );

        let clamped = pinch_end_viewport(start, 10.0, size, &limits);
        assert_eq!(
            clamped.zoom, 2.0,
            "the pinch end must clamp to the zoom limits; got {clamped:?}"
        );
    }

    #[test]
    fn drag_commits_add_the_flow_offset() {
        let items = vec![
            DragItem {
                id: "a".into(),
                x: 10.0,
                y: 20.0,
            },
            DragItem {
                id: "b".into(),
                x: 100.0,
                y: 200.0,
            },
        ];
        let nodes = vec![
            NodeRender::new("a", 10.0, 20.0, "A"),
            NodeRender::new("b", 100.0, 200.0, "B"),
        ];

        let commits = drag_commits(
            &items,
            &nodes,
            &nodes,
            Point { x: 40.0, y: 20.0 },
            1.0,
            false,
            None,
            None,
        );
        let written: Vec<(String, f64, f64)> = commits
            .iter()
            .map(|commit| (commit.id.clone(), commit.x, commit.y))
            .collect();
        assert_eq!(
            written,
            vec![
                ("a".to_string(), 50.0, 40.0),
                ("b".to_string(), 140.0, 220.0),
            ],
            "every node must move by the same flow-space offset",
        );
    }

    #[test]
    fn drag_commits_snap_and_keep_relative_offsets() {
        let items = vec![
            DragItem {
                id: "a".into(),
                x: 10.0,
                y: 20.0,
            },
            DragItem {
                id: "b".into(),
                x: 100.0,
                y: 200.0,
            },
        ];
        let nodes = vec![
            NodeRender::new("a", 10.0, 20.0, "A"),
            NodeRender::new("b", 100.0, 200.0, "B"),
        ];
        let grid = Point { x: 20.0, y: 20.0 };

        let commits = drag_commits(
            &items,
            &nodes,
            &nodes,
            Point { x: 37.0, y: 23.0 },
            1.0,
            true,
            Some(grid),
            None,
        );
        let written: Vec<(String, f64, f64)> = commits
            .iter()
            .map(|commit| (commit.id.clone(), commit.x, commit.y))
            .collect();
        assert_eq!(
            written,
            vec![
                ("a".to_string(), 40.0, 40.0),
                ("b".to_string(), 130.0, 220.0),
            ],
            "the first node snaps and the second keeps the same offset",
        );
    }

    #[test]
    fn drag_commits_clamp_the_whole_box_inside_the_extent() {
        let items = vec![DragItem {
            id: "a".into(),
            x: 10.0,
            y: 20.0,
        }];
        let nodes = vec![NodeRender::new("a", 10.0, 20.0, "A")];
        let extent = Rect {
            x: 0.0,
            y: 0.0,
            width: 200.0,
            height: 100.0,
        };

        let commits = drag_commits(
            &items,
            &nodes,
            &nodes,
            Point { x: 500.0, y: 500.0 },
            1.0,
            false,
            None,
            Some(extent),
        );
        let written: Vec<(String, f64, f64)> = commits
            .iter()
            .map(|commit| (commit.id.clone(), commit.x, commit.y))
            .collect();
        assert_eq!(
            written,
            vec![("a".to_string(), 50.0, 44.0)],
            "the node's right and bottom edges must stop at the extent",
        );
    }

    #[test]
    fn edge_defaults_fill_and_per_edge_values_win() {
        let defaults = DefaultEdgeOptions {
            kind: Some(EdgeKind::Step),
            path_options: Some(crate::bridge::EdgePathOptions {
                offset: Some(30.0),
                ..crate::bridge::EdgePathOptions::default()
            }),
            marker_start: Some(EdgeMarker {
                kind: MarkerType::Arrow,
                ..EdgeMarker::default()
            }),
            marker_end: Some(EdgeMarker {
                kind: MarkerType::ArrowClosed,
                ..EdgeMarker::default()
            }),
            animated: Some(true),
            selectable: Some(false),
            deletable: Some(true),
        };

        let bare = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        let filled = resolved_edge_options(&bare, Some(&defaults));
        assert_eq!(filled.kind, PathKind::Step);
        assert_eq!(filled.path_options.offset, Some(30.0));
        assert_eq!(
            filled.marker_start.as_ref().map(|marker| marker.kind),
            Some(MarkerType::Arrow),
        );
        assert!(filled.animated, "the default animation fills an unset edge");
        assert_eq!(filled.selectable, Some(false));
        assert_eq!(filled.deletable, Some(true));

        let explicit = EdgeRender {
            kind: Some(EdgeKind::Straight),
            path_options: Some(crate::bridge::EdgePathOptions {
                offset: Some(5.0),
                ..crate::bridge::EdgePathOptions::default()
            }),
            marker_start: Some(EdgeMarker {
                kind: MarkerType::ArrowClosed,
                ..EdgeMarker::default()
            }),
            selectable: Some(true),
            deletable: Some(false),
            ..bare.clone()
        };
        let overridden = resolved_edge_options(&explicit, Some(&defaults));
        assert_eq!(overridden.kind, PathKind::Straight);
        assert_eq!(overridden.path_options.offset, Some(5.0));
        assert_eq!(
            overridden.marker_start.as_ref().map(|marker| marker.kind),
            Some(MarkerType::ArrowClosed),
            "a per-edge marker wins over the default",
        );
        assert_eq!(
            overridden.marker_end.as_ref().map(|marker| marker.kind),
            Some(MarkerType::ArrowClosed),
            "an unset per-edge marker takes the default",
        );
        assert_eq!(
            overridden.selectable,
            Some(true),
            "a per-edge selectable gate wins over the default",
        );
        assert_eq!(
            overridden.deletable,
            Some(false),
            "a per-edge deletable gate wins over the default",
        );

        let no_defaults = resolved_edge_options(&bare, None);
        assert_eq!(no_defaults.kind, PathKind::Bezier);
        assert_eq!(no_defaults.path_options, PathOptions::default());
        assert!(no_defaults.marker_start.is_none());
    }

    #[test]
    fn animated_line_fraction_differs_from_the_exact_static_controls() {
        use crate::core::edges::{DEFAULT_CURVATURE, bezier_control_points};

        // A backward horizontal edge: the exact reference offset points
        // forward (curvature * 25 * sqrt(-d)), while the animated line uses a
        // linear fraction of the pointer offset.
        let source = EdgeEndpoint {
            point: Point { x: 300.0, y: 0.0 },
            side: FlowPosition::Right,
        };
        let target = EdgeEndpoint {
            point: Point { x: 100.0, y: 0.0 },
            side: FlowPosition::Left,
        };

        let (control, _) = bezier_control_points(source, target, DEFAULT_CURVATURE);
        let fraction = source.point.x
            + (target.point.x - source.point.x) * f64::from(CONNECTION_CURVATURE_FRACTION);

        assert!(
            control.x > source.point.x,
            "the exact control moves forward regardless of the target's side",
        );
        assert!(
            (fraction - control.x).abs() > 1.0,
            "the animated fraction must not silently equal the exact offset",
        );
    }

    #[test]
    fn render_payloads_carry_data_and_item_flags() {
        use crate::bridge::{ControllerEdge, ControllerNode, HandleSide};
        use nsh_core::JsonValue;

        let data = json_object(&[("label", JsonValue::from("Payload"))]);

        let node = render_controller_node(&ControllerNode {
            aria_label: Some("Spoken".to_owned()),
            source_position: Some(HandleSide::Top),
            hidden: false,
            data,
            ..ControllerNode::default()
        });
        assert_eq!(
            node.data,
            json_object(&[("label", JsonValue::from("Payload"))]),
        );
        assert_eq!(node.aria_label.as_deref(), Some("Spoken"));
        assert_eq!(node.source_position, Some(HandleSide::Top));

        let edge = render_controller_edge(&ControllerEdge {
            id: "e".to_owned(),
            label: Some("Approved".to_owned()),
            animated: true,
            aria_label: Some("Approval link".to_owned()),
            ..ControllerEdge::default()
        });
        assert_eq!(edge.label.as_deref(), Some("Approved"));
        assert!(edge.animated);
        assert_eq!(edge.aria_label.as_deref(), Some("Approval link"));
    }

    #[test]
    fn item_flags_resolve_over_the_view_switches() {
        let mut visible = NodeRender::new("a", 0.0, 0.0, "A");
        assert!(
            !node_selectable(&visible, false),
            "the global switch applies without a node override"
        );
        assert!(node_selectable(&visible, true));
        assert!(node_deletable(&visible), "a node deletes by default");
        assert!(!node_focusable(&visible, false));

        visible.selectable = Some(true);
        assert!(
            node_selectable(&visible, false),
            "an explicit per-node opt-in beats a false view switch",
        );
        visible.focusable = Some(true);
        assert!(
            node_focusable(&visible, false),
            "an explicit per-node focus opt-in beats a false view switch",
        );
        visible.focusable = Some(false);
        visible.deletable = Some(false);
        visible.hidden = true;

        assert!(
            !node_selectable(&visible, true),
            "a hidden node is not selectable"
        );
        assert!(
            !node_focusable(&visible, true),
            "a hidden node is not focusable"
        );
        assert!(!node_deletable(&visible), "the per-node delete gate wins");
    }

    #[test]
    fn edge_flags_resolve_over_the_view_switches() {
        let mut edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        assert!(edge_deletable(&edge, None));
        assert!(!edge_reconnectable(&edge, false));
        assert_eq!(edge_hit_width(&edge, 20.0), 20.0);

        edge.selectable = Some(true);
        edge.focusable = Some(true);
        assert!(edge_focusable(&edge, false));
        edge.selectable = Some(false);
        edge.focusable = Some(false);
        edge.deletable = Some(false);
        edge.reconnectable = Some(false);
        edge.interaction_width = Some(31.0);
        edge.hidden = true;

        assert!(!edge_deletable(&edge, None));
        assert!(!edge_reconnectable(&edge, true));
        assert_eq!(edge_hit_width(&edge, 20.0), 31.0);
    }

    #[test]
    fn changeset_diffs_apply_idempotently() {
        let mut selected = NodeRender::new("a", 0.0, 0.0, "A");
        selected.selected = true;
        let removed = NodeRender::new("c", 30.0, 0.0, "C");
        let added = NodeRender::new("b", 20.0, 0.0, "B");

        let old = vec![NodeRender::new("a", 0.0, 0.0, "A"), removed];
        let new = vec![selected, added];

        let changes = node_changes_between(&old, &new);
        let core_old: Vec<Node<JsonValue>> = old
            .iter()
            .cloned()
            .map(|node| Node::from(ControllerNode::from(node)))
            .collect();
        let once = changes.apply_to(&core_old);
        let twice = changes.apply_to(&once);

        let ids = |nodes: &[Node<JsonValue>]| {
            nodes.iter().map(|node| node.id.clone()).collect::<Vec<_>>()
        };

        assert_eq!(ids(&once), ["a", "b"], "c is removed and b is added");
        assert_eq!(ids(&twice), ids(&once), "applying again is idempotent");
        assert_eq!(once[0].position, Point { x: 0.0, y: 0.0 });
        assert!(once[0].selected, "the selection change is carried");
    }

    /// A node payload with a `label` key.
    fn node_data(label: &str) -> JsonValue {
        crate::bridge::with_data_label(JsonValue::Null, label)
    }

    #[test]
    fn node_diffs_carry_data_and_flag_changes() {
        use crate::core::changes::NodeChange;

        let mut edited = NodeRender::new("a", 0.0, 0.0, "A");
        edited.data = node_data("A2");
        edited.hidden = true;
        edited.z_index = Some(3);

        let old = vec![NodeRender::new("a", 0.0, 0.0, "A")];
        let changes = node_changes_between(&old, &[edited]);

        let all = changes.to_changes();
        let data = all
            .iter()
            .find_map(|change| match change {
                NodeChange::Data { data, replace, .. } => Some((data, replace)),
                _ => None,
            })
            .expect("a data change must be emitted");

        assert_eq!(data.0, &node_data("A2"), "the new payload is carried");
        assert!(data.1, "the payload replaces, so a removed key disappears");

        let patch = all
            .iter()
            .find_map(|change| match change {
                NodeChange::Update { patch, .. } => Some(patch),
                _ => None,
            })
            .expect("a flag change must be emitted");

        assert_eq!(patch.hidden, Some(true));
        assert_eq!(patch.z_index, Some(3));
        assert_eq!(
            all.iter()
                .filter(|change| matches!(change, NodeChange::Data { .. }))
                .count(),
            1,
            "one payload change emits one data change",
        );
    }

    #[test]
    fn clearing_a_flag_carries_the_whole_node() {
        use crate::core::changes::NodeChange;

        let mut old_node = NodeRender::new("a", 0.0, 0.0, "A");
        old_node.selectable = Some(true);
        old_node.kind = Some("card".to_owned());

        let new_node = NodeRender::new("a", 0.0, 0.0, "A");

        let changes = node_changes_between(&[old_node.clone()], std::slice::from_ref(&new_node));
        let all = changes.to_changes();

        assert_eq!(all.len(), 1, "a clearing commit is one whole-item change");
        assert!(
            matches!(all[0], NodeChange::Replace { .. }),
            "a patch cannot clear a field, so the item replaces",
        );

        let core_old: Vec<Node<JsonValue>> = vec![Node::from(ControllerNode::from(old_node))];
        let applied = changes.apply_to(&core_old);

        assert_eq!(applied.len(), 1);
        assert_eq!(applied[0].selectable, None, "the flag is cleared");
        assert_eq!(applied[0].kind, None, "the kind is cleared");
    }

    #[test]
    fn clearing_an_edge_handle_carries_the_whole_edge() {
        use crate::core::changes::EdgeChange;

        let old_edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            source_handle: Some("out".to_owned()),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        let new_edge = EdgeRender {
            source_handle: None,
            ..old_edge.clone()
        };

        let changes = edge_changes_between(&[old_edge], &[new_edge]);

        assert!(
            matches!(
                changes.to_changes().as_slice(),
                [EdgeChange::Replace { .. }],
            ),
            "clearing a handle needs the whole edge",
        );
    }

    #[test]
    fn edge_diffs_carry_endpoint_and_label_changes() {
        use crate::core::changes::EdgeChange;

        let old_edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        let new_edge = EdgeRender {
            target: "c".to_owned(),
            label: Some("renamed".to_owned()),
            data: node_data("weight 2"),
            ..old_edge.clone()
        };

        let changes = edge_changes_between(&[old_edge], &[new_edge]);
        let all = changes.to_changes();

        let patch = all
            .iter()
            .find_map(|change| match change {
                EdgeChange::Update { patch, .. } => Some(patch),
                _ => None,
            })
            .expect("an endpoint change must be emitted");

        assert_eq!(patch.target.as_deref(), Some("c"));
        assert_eq!(patch.label.as_deref(), Some("renamed"));
        assert!(
            all.iter()
                .any(|change| matches!(change, EdgeChange::Data { replace: true, .. })),
            "the payload change replaces",
        );
    }

    #[test]
    fn substitute_delete_set_filters_deletable_items() {
        let mut node = NodeRender::new("a", 0.0, 0.0, "A");
        let blocked = NodeRender::new("b", 10.0, 0.0, "B");
        node.deletable = Some(false);

        let edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };

        let set = substitute_delete_set(
            &[node, blocked],
            &[edge],
            &["a".to_owned()],
            &["missing".to_owned()],
            None,
        );

        let removed: Vec<&str> = set.nodes.iter().map(|node| node.id.as_str()).collect();
        assert!(removed.is_empty(), "the non-deletable node is filtered out");
        assert!(
            set.edges.is_empty(),
            "the edge touching only the blocked node is not removed",
        );
    }

    #[test]
    fn delete_set_skips_elements_that_forbid_deletion() {
        let mut first = NodeRender::new("a", 0.0, 0.0, "A");
        first.deletable = Some(false);
        let second = NodeRender::new("b", 100.0, 0.0, "B");

        let mut blocked = EdgeRender {
            id: "e1".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            selected: true,
            ..EdgeRender::default()
        };
        blocked.deletable = Some(false);
        let removable = EdgeRender {
            id: "e2".to_owned(),
            source: "b".to_owned(),
            target: "c".to_owned(),
            selected: true,
            ..EdgeRender::default()
        };

        let selection = BTreeSet::from(["a".to_owned(), "b".to_owned()]);
        let set = delete_set(&[first, second], &[blocked, removable], &selection, None);

        assert_eq!(
            set.nodes
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            ["b"],
            "a node with deletable: false stays",
        );
        assert_eq!(
            set.edges
                .iter()
                .map(|edge| edge.id.as_str())
                .collect::<Vec<_>>(),
            ["e2"],
            "the selected deletable edge is removed, the blocked one is not",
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
    fn accessible_labels_prefer_a_non_empty_override() {
        assert_eq!(
            accessible_label(Some("Spoken"), "edge e".to_owned()),
            "Spoken",
        );
        assert_eq!(
            accessible_label(Some(""), "edge e".to_owned()),
            "edge e",
            "an empty override falls back to the template",
        );
        assert_eq!(accessible_label(None, "edge e".to_owned()), "edge e");
    }

    #[test]
    fn hidden_endpoints_hide_an_edge() {
        let mut source = NodeRender::new("a", 0.0, 0.0, "A");
        let target = NodeRender::new("b", 100.0, 0.0, "B");
        let edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };

        assert!(!edge_hidden(&edge, &source, &target));
        source.hidden = true;
        assert!(edge_hidden(&edge, &source, &target));
    }

    #[test]
    fn edge_labels_fall_back_to_the_payload() {
        use nsh_core::JsonValue;

        let data = json_object(&[("label", JsonValue::from("from data"))]);

        let mut edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            data,
            ..EdgeRender::default()
        };
        assert_eq!(edge_label(&edge).as_deref(), Some("from data"));

        edge.label = Some("explicit".to_owned());
        assert_eq!(edge_label(&edge).as_deref(), Some("explicit"));
    }

    #[test]
    fn box_targets_skip_hidden_and_unselectable_nodes() {
        let mut selected = NodeRender::new("a", 0.0, 0.0, "A");
        let mut hidden = NodeRender::new("b", 10.0, 10.0, "B");
        hidden.hidden = true;
        let mut unselectable = NodeRender::new("c", 20.0, 20.0, "C");
        unselectable.selectable = Some(false);
        selected.selectable = Some(true);

        let ids: Vec<String> = render_core_nodes(&[selected, hidden, unselectable], true)
            .into_iter()
            .map(|node| node.id)
            .collect();
        assert_eq!(ids, ["a"]);
    }

    #[test]
    fn marker_ink_prefers_the_marker_then_the_view_then_the_border() {
        let border = Ink::parse("green").expect("a named color parses");
        let default = Ink::parse("red").expect("a named color parses");
        let own = Ink::parse("blue").expect("a named color parses");

        let plain = EdgeMarker {
            kind: MarkerType::Arrow,
            ..EdgeMarker::default()
        };
        assert_eq!(
            marker_ink(&plain, None, border),
            border,
            "an uncolored marker uses the border role",
        );
        assert_eq!(
            marker_ink(&plain, Some("red"), border),
            default,
            "the view default sits between the marker and the border",
        );

        let colored = EdgeMarker {
            color: Some("blue".to_owned()),
            ..plain
        };
        assert_eq!(
            marker_ink(&colored, Some("red"), border),
            own,
            "the marker's own color wins",
        );
    }

    #[test]
    fn connection_line_style_keeps_the_defaults_and_applies_overrides() {
        let primary = Ink::parse("green").expect("a named color parses");
        assert_eq!(
            resolved_connection_line(None, primary),
            (primary, 2.0, false),
            "absent style keeps the primary ink, 2 points, solid",
        );

        let style = ConnectionLineStyle {
            color: Some("red".to_owned()),
            width: Some(4.0),
            dashed: true,
        };
        assert_eq!(
            resolved_connection_line(Some(&style), primary),
            (Ink::parse("red").expect("a named color parses"), 4.0, true),
        );
    }

    #[test]
    fn move_commits_shift_only_the_selected_nodes() {
        let nodes = vec![
            NodeRender::new("a", 40.0, 60.0, "A"),
            NodeRender::new("b", 300.0, 60.0, "B"),
        ];
        let selection = BTreeSet::from(["a".to_owned()]);

        let commits = move_commits(
            &nodes, &nodes, &selection, 5.0, 5.0, 1.0, false, None, None, true,
        );

        assert_eq!(commits.len(), 1, "only the selected node moves");
        assert_eq!(commits[0].id, "a");
        assert_eq!((commits[0].x, commits[0].y), (45.0, 65.0));
    }

    #[test]
    fn a_shifted_snap_move_takes_four_cells() {
        let nodes = vec![NodeRender::new("a", 40.0, 60.0, "A")];
        let selection = BTreeSet::from(["a".to_owned()]);
        let grid = Point { x: 20.0, y: 20.0 };

        let commits = move_commits(
            &nodes,
            &nodes,
            &selection,
            5.0,
            0.0,
            4.0,
            true,
            Some(grid),
            None,
            true,
        );

        assert_eq!(
            (commits[0].x, commits[0].y),
            (120.0, 60.0),
            "a shifted press takes four cells, not one",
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
    fn a_substituted_delete_still_removes_a_groups_children() {
        let parent = NodeRender::new("p", 0.0, 0.0, "P");
        let mut child = NodeRender::new("c", 10.0, 10.0, "C");
        child.parent_id = Some("p".to_owned());
        let mut blocked = NodeRender::new("x", 20.0, 0.0, "X");
        blocked.parent_id = Some("p".to_owned());
        blocked.deletable = Some(false);
        let mut beneath = NodeRender::new("y", 5.0, 5.0, "Y");
        beneath.parent_id = Some("x".to_owned());
        let nodes = vec![parent, child, blocked, beneath];

        let set = substitute_delete_set(&nodes, &[], &["p".to_owned()], &[], None);
        let removed: Vec<&str> = set.nodes.iter().map(|node| node.id.as_str()).collect();

        assert_eq!(
            removed,
            vec!["p", "c"],
            "naming a group removes its children but not a non-deletable branch"
        );
    }

    #[test]
    fn a_diagnostic_key_is_marked_once() {
        let mut seen = BTreeSet::<String>::new();

        assert!(mark_once(&mut seen, "node:card"), "the first report lands");
        assert!(!mark_once(&mut seen, "node:card"), "the second does not");
        assert!(!mark_once(&mut seen, "node:card"), "nor the third");
        assert!(mark_once(&mut seen, "node:note"), "a new key reports");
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

    /// A node with an id, a z-index and a parent link, for paint-order tests.
    fn ordered_node(id: &str, z: Option<i32>, parent: Option<&str>) -> NodeRender {
        let mut node = NodeRender::new(id, 0.0, 0.0, id);
        node.z_index = z;
        node.parent_id = parent.map(str::to_owned);
        node
    }

    fn paint_order(
        nodes: &[NodeRender],
        mode: ZIndexMode,
        elevate: bool,
        selected: &[&str],
    ) -> Vec<String> {
        let selected: BTreeSet<String> = selected.iter().map(|id| (*id).to_owned()).collect();
        let mut ordered: Vec<&NodeRender> = nodes.iter().collect();
        sort_nodes_for_paint(&mut ordered, mode, elevate, &selected, nodes);

        ordered.iter().map(|node| node.id.clone()).collect()
    }

    #[test]
    fn basic_paints_by_z_index_and_lifts_the_selection() {
        let nodes = vec![
            ordered_node("a", Some(10), None),
            ordered_node("b", None, None),
            ordered_node("c", Some(5), None),
        ];

        assert_eq!(
            paint_order(&nodes, ZIndexMode::Basic, true, &["b"]),
            vec!["c", "a", "b"],
            "a selected node gains 1000; the rest sort by z-index"
        );
        assert_eq!(
            paint_order(&nodes, ZIndexMode::Basic, false, &["b"]),
            vec!["b", "c", "a"],
            "elevation off leaves the selection in z order"
        );
    }

    #[test]
    fn manual_keeps_z_index_and_ignores_selection() {
        let nodes = vec![
            ordered_node("a", Some(10), None),
            ordered_node("b", None, None),
            ordered_node("c", Some(5), None),
        ];

        assert_eq!(
            paint_order(&nodes, ZIndexMode::Manual, true, &["b"]),
            vec!["b", "c", "a"],
            "manual mode never lifts a selection"
        );
    }

    #[test]
    fn a_child_paints_above_its_parent_in_every_automatic_mode() {
        // The child comes first and has no z-index of its own; the parent has
        // a higher one, which must not bury the child.
        let mut parent = ordered_node("p", Some(100), None);
        parent.expand_parent = false;
        let child = ordered_node("c", None, Some("p"));
        let nodes = vec![child, parent, ordered_node("s", Some(100), None)];

        for mode in [ZIndexMode::Basic, ZIndexMode::Auto] {
            assert_eq!(
                paint_order(&nodes, mode, true, &[]),
                vec!["p", "s", "c"],
                "a child paints one step above its parent with {mode:?}"
            );
        }

        assert_eq!(
            paint_order(&nodes, ZIndexMode::Manual, true, &[]),
            vec!["c", "p", "s"],
            "manual mode keeps graph order"
        );
    }

    #[test]
    fn a_deep_chain_stacks_each_level() {
        // Input order is the reverse of the chain.
        let nodes = vec![
            ordered_node("leaf", None, Some("mid")),
            ordered_node("mid", None, Some("root")),
            ordered_node("root", None, None),
        ];

        assert_eq!(
            paint_order(&nodes, ZIndexMode::Auto, true, &[]),
            vec!["root", "mid", "leaf"],
            "each level sits above the one before it"
        );
    }

    #[test]
    fn a_parent_cycle_still_orders_every_node() {
        let nodes = vec![
            ordered_node("a", None, Some("b")),
            ordered_node("b", None, Some("a")),
        ];

        let ordered = paint_order(&nodes, ZIndexMode::Auto, true, &[]);
        assert_eq!(ordered.len(), 2, "a cycle paints both nodes: {ordered:?}");
    }

    #[test]
    fn an_edge_belongs_to_exactly_one_layer() {
        let mut parent = NodeRender::new("p", 0.0, 0.0, "P");
        parent.width = Some(300.0);
        parent.height = Some(200.0);
        let mut child = NodeRender::new("c", 20.0, 20.0, "C");
        child.parent_id = Some("p".to_owned());
        let nodes = vec![parent, child, NodeRender::new("d", 400.0, 0.0, "D")];

        let child_edge = EdgeRender {
            id: "e1".to_owned(),
            source: "c".to_owned(),
            target: "d".to_owned(),
            ..EdgeRender::default()
        };
        let root_edge = EdgeRender {
            id: "e2".to_owned(),
            source: "d".to_owned(),
            target: "p".to_owned(),
            ..EdgeRender::default()
        };

        assert!(edge_in_layer(
            EdgeLayer::AboveNodes,
            &child_edge,
            &nodes,
            ZIndexMode::Basic
        ));
        assert!(!edge_in_layer(
            EdgeLayer::BelowNodes,
            &child_edge,
            &nodes,
            ZIndexMode::Basic
        ));
        assert!(edge_in_layer(
            EdgeLayer::BelowNodes,
            &root_edge,
            &nodes,
            ZIndexMode::Basic
        ));
        assert!(!edge_in_layer(
            EdgeLayer::AboveNodes,
            &root_edge,
            &nodes,
            ZIndexMode::Basic
        ));

        // Manual mode paints every edge below, whatever it touches.
        for edge in [&child_edge, &root_edge] {
            assert!(edge_in_layer(
                EdgeLayer::BelowNodes,
                edge,
                &nodes,
                ZIndexMode::Manual
            ));
            assert!(!edge_in_layer(
                EdgeLayer::AboveNodes,
                edge,
                &nodes,
                ZIndexMode::Manual
            ));
        }
    }

    #[test]
    fn an_edge_paints_by_z_index_and_selection() {
        let mut selected = EdgeRender {
            id: "e1".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            selected: true,
            ..EdgeRender::default()
        };
        selected.z_index = Some(2);
        let mut plain = EdgeRender {
            id: "e2".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        plain.z_index = Some(9);

        let nodes = vec![
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 200.0, 0.0, "B"),
        ];
        let selected_nodes = BTreeSet::new();

        let z = |mode: ZIndexMode, edge: &EdgeRender| {
            PaintZ::new(&nodes, mode, true, &selected_nodes).edge_z(edge)
        };

        assert!(
            z(ZIndexMode::Basic, &selected) > z(ZIndexMode::Basic, &plain),
            "a selected edge is lifted above a higher z-index when elevated"
        );
        assert_eq!(
            z(ZIndexMode::Manual, &selected),
            2,
            "manual mode keeps the edge's own z-index"
        );
    }

    #[test]
    fn an_edge_rides_a_parented_endpoints_z() {
        let mut parent = NodeRender::new("p", 0.0, 0.0, "P");
        parent.z_index = Some(5);
        let mut child = NodeRender::new("c", 20.0, 20.0, "C");
        child.parent_id = Some("p".to_owned());
        let nodes = vec![parent, child, NodeRender::new("d", 400.0, 0.0, "D")];

        let edge = EdgeRender {
            id: "e1".to_owned(),
            source: "c".to_owned(),
            target: "d".to_owned(),
            ..EdgeRender::default()
        };
        let plain = EdgeRender {
            id: "e2".to_owned(),
            source: "d".to_owned(),
            target: "d".to_owned(),
            ..EdgeRender::default()
        };
        let selected = BTreeSet::new();
        let paint = PaintZ::new(&nodes, ZIndexMode::Basic, true, &selected);

        assert!(
            paint.edge_z(&edge) > paint.edge_z(&plain),
            "an edge touching a child rides that child's stacked z"
        );
    }

    #[test]
    fn an_edge_with_a_parented_endpoint_paints_above_the_nodes() {
        let mut parent = NodeRender::new("p", 0.0, 0.0, "P");
        parent.width = Some(300.0);
        parent.height = Some(200.0);
        let mut child = NodeRender::new("c", 20.0, 20.0, "C");
        child.parent_id = Some("p".to_owned());
        let nodes = vec![parent, child, NodeRender::new("d", 400.0, 0.0, "D")];

        let child_edge = EdgeRender {
            id: "e1".to_owned(),
            source: "c".to_owned(),
            target: "d".to_owned(),
            ..EdgeRender::default()
        };
        let root_edge = EdgeRender {
            id: "e2".to_owned(),
            source: "d".to_owned(),
            target: "p".to_owned(),
            ..EdgeRender::default()
        };

        assert!(edge_in_subflow(&child_edge, &nodes), "a child's edge");
        assert!(
            !edge_in_subflow(&root_edge, &nodes),
            "an edge between roots stays under the nodes"
        );
    }

    #[test]
    fn a_parent_link_and_its_extent_round_trip_through_a_changeset() {
        let old = NodeRender::new("c", 10.0, 10.0, "C");
        let mut new = old.clone();
        new.parent_id = Some("p".to_owned());
        new.extent = Some(crate::core::elements::NodeExtent::Parent);
        new.expand_parent = true;
        new.origin = Some(Point { x: 0.5, y: 0.5 });
        new.initial_width = Some(80.0);
        new.initial_height = Some(40.0);

        let changes = node_changes_between(std::slice::from_ref(&old), std::slice::from_ref(&new));
        let applied = changes.apply_to(&[Node::from(ControllerNode::from(old))]);

        assert_eq!(applied[0].parent_id.as_deref(), Some("p"));
        assert_eq!(
            applied[0].extent,
            Some(crate::core::elements::NodeExtent::Parent),
            "the applied patch carries the extent"
        );
        assert!(applied[0].expand_parent);
        assert_eq!(applied[0].origin, Some(Point { x: 0.5, y: 0.5 }));
        assert_eq!(applied[0].initial_width, Some(80.0));
        assert_eq!(applied[0].initial_height, Some(40.0));
    }

    #[test]
    fn an_edge_type_change_round_trips_through_a_changeset() {
        use crate::core::elements::Edge;

        let old = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        let mut new = old.clone();
        new.edge_type = Some("fancy".to_owned());

        let changes = edge_changes_between(std::slice::from_ref(&old), std::slice::from_ref(&new));
        let core_old: Vec<Edge<JsonValue>> = vec![Edge::from(ControllerEdge::from(old))];
        let applied = changes.apply_to(&core_old);

        assert_eq!(
            applied[0].edge_type.as_deref(),
            Some("fancy"),
            "the applied patch carries the edge type",
        );
    }

    #[test]
    fn a_keyboard_move_respects_the_drag_gates() {
        let mut locked = NodeRender::new("a", 40.0, 60.0, "A");
        locked.draggable = Some(false);
        let open = NodeRender::new("b", 300.0, 60.0, "B");
        let nodes = vec![locked, open];
        let selection = BTreeSet::from(["a".to_owned(), "b".to_owned()]);

        let commits = move_commits(
            &nodes, &nodes, &selection, 5.0, 0.0, 1.0, false, None, None, true,
        );
        assert_eq!(commits.len(), 1, "a node that forbids dragging stays");
        assert_eq!(commits[0].id, "b");

        let locked_globally = move_commits(
            &nodes, &nodes, &selection, 5.0, 0.0, 1.0, false, None, None, false,
        );
        assert!(
            locked_globally.is_empty(),
            "a view that forbids dragging moves nothing",
        );
    }

    #[test]
    fn move_commits_snap_to_whole_cells() {
        let nodes = vec![NodeRender::new("a", 40.0, 60.0, "A")];
        let selection = BTreeSet::from(["a".to_owned()]);
        let grid = Point { x: 20.0, y: 20.0 };

        let commits = move_commits(
            &nodes,
            &nodes,
            &selection,
            5.0,
            5.0,
            1.0,
            true,
            Some(grid),
            None,
            true,
        );

        assert_eq!(
            (commits[0].x, commits[0].y),
            (60.0, 80.0),
            "a press snaps the position to the next grid cell",
        );

        let commits = move_commits(
            &nodes,
            &nodes,
            &selection,
            0.0,
            0.0,
            1.0,
            true,
            Some(grid),
            None,
            true,
        );
        assert_eq!(
            (commits[0].x, commits[0].y),
            (40.0, 60.0),
            "a zero move does not jump to the grid",
        );
    }

    #[test]
    fn move_commits_clamp_the_whole_box_to_the_extent() {
        let nodes = vec![NodeRender::new("a", 40.0, 60.0, "A")];
        let selection = BTreeSet::from(["a".to_owned()]);
        let extent = Rect {
            x: 0.0,
            y: 0.0,
            width: 250.0,
            height: 200.0,
        };

        let commits = move_commits(
            &nodes,
            &nodes,
            &selection,
            200.0,
            200.0,
            1.0,
            false,
            None,
            Some(extent),
            true,
        );

        assert_eq!(
            (commits[0].x, commits[0].y),
            (100.0, 144.0),
            "the node's right and bottom edges stop at the extent",
        );
    }

    #[test]
    fn controller_labels_come_from_the_data_then_the_id() {
        let data = r#"{"label":"From data"}"#
            .parse::<JsonValue>()
            .expect("the test JSON must parse");
        let node = ControllerNode {
            id: "a".into(),
            x: 0.0,
            y: 0.0,
            width: None,
            height: None,
            selected: false,
            label: None,
            draggable: None,
            kind: None,
            data,
            ..Default::default()
        };
        assert_eq!(render_controller_node(&node).label, "From data");

        let node = ControllerNode {
            data: JsonValue::Null,
            ..node
        };
        assert_eq!(render_controller_node(&node).label, "a");

        let node = ControllerNode {
            data: r#"{"label":""}"#.parse::<JsonValue>().expect("the test JSON must parse"),
            ..node
        };
        assert_eq!(
            render_controller_node(&node).label,
            "a",
            "an empty data label falls back to the id",
        );
    }
}
