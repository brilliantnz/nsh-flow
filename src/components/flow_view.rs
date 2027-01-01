//! `NshFlowView`: one canvas component used from TSX and Rust.
//!
//! Two layers share the same animated pan and zoom values: a canvas paints
//! the edges, and a view layer holds the nodes and their handles. Because
//! both read the same values, an edge stays on its handles at any zoom or
//! translation with no JavaScript per frame.
//!
//! Input follows the reference implementation: dragging pans natively
//! (`pan_values`), a wheel zooms around the pointer, and a pinch zooms around
//! the pointer per step. A stepped pinch ends from the committed viewport it
//! already shows; a native-visual pinch without per-step events settles from
//! its start and the gesture's cumulative factor, keeping the pan. A drag that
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
use nsh_core::element::LinkedSignal;
use nsh_core::element::{CanvasArg, Color as Ink, EdgeInsets};
use nsh_core::prelude::*;

use crate::bridge::Viewport;
use crate::bridge::{
    BeforeDelete, BeforeDeleteInner, ConnectEndEvent, ConnectionLineKind, ConnectionLineStyle,
    DefaultEdgeOptions, DeleteEvent, DeleteSet, EdgeMarker, EdgeRender, ErrorHandler,
    ErrorHandlerInner, FlowError, MarkerType, MoveEvent, NodeDragEvent, NodeRender,
    PanOnScrollMode, PaneEvent, SelectionEvent, ZIndexMode, node_bounds,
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
    EdgeEndpoint, FlowPosition, PathKind, PathOptions, RoutedPath, marker_triangle,
    routed_path_only_with_bounds,
};
use crate::core::elements::{Edge, Node, NodeExtent, Size};
use crate::core::graph::{get_bounds_of_rects, get_overlapping_area};
use crate::core::hit::{ConnectionMode, HandleKind, RegisteredHandle, handle_anchor};
use crate::core::select::{EdgeHit, distance_to_edge};
use crate::core::viewport::{
    DEFAULT_AUTO_PAN_SPEED, DEFAULT_MAX_ZOOM, DEFAULT_MIN_ZOOM, DEFAULT_SNAP_GRID, Point, Rect,
    Viewport as CoreViewport, ZoomRange,
};

mod a11y;
mod changes;
mod delete;
mod drag;
mod emit;
mod focus;
mod hit;
mod input;
pub(crate) mod paint;
mod payload;
pub(crate) mod placement;
mod props;
mod selection;
mod viewport_ops;

mod view;

pub use props::*;

pub(crate) use selection::Selection;

use selection::sync_selection;

use a11y::AriaStrings;

use drag::payload_position;
use emit::deferred_seq;
use input::input_gate;
use payload::{render_controller_node, selected_node_ids};
use placement::{EdgePaint, PlacedNodes, RoutedEdge, placed_size};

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
/// Deliberately narrower than the reference default (20): hover and
/// click engage only near the painted line (see DIVERGENT G12); an app
/// that wants a wider target sets `edge_interaction_width` instead.
const DEFAULT_EDGE_INTERACTION_WIDTH: f64 = 10.0;

/// The opacity of the built-in default edge ink, as a fraction of the
/// `muted-foreground` role: the default edge is that role dimmed, so it
/// sits quieter than its marker (the same role at full opacity) and far
/// quieter than a selected, hovered or focused edge. A set
/// `nshf-edge-stroke` token always wins verbatim at full strength.
pub(crate) const EDGE_DEFAULT_OPACITY: f32 = 0.55;

/// The built-in node border width in points: the bordered box (driven
/// from this const in nodes.rs) holds the padded inner box, so handle
/// dots subtract it together with the chrome padding to sit on the
/// border line instead of a point past it.
pub(crate) const NODE_BORDER_WIDTH: f64 = 1.0;

/// The fallback chrome padding in flow points, shared by the node inner
/// box, the fallback-handle wrapper and the handle dots: all three must
/// agree on the padding fallback or the dots leave the border.
pub(crate) const NODE_CHROME_PADDING: f64 = 10.0;

/// The focus ring's width in flow points: the node and handle rings draw
/// it as their own outline (nodes outside the selection halo), and the
/// canvas widens a focused edge's stroke by its own amount.
pub(crate) const FOCUS_RING_WIDTH: f64 = 3.0;

/// The gap between a focused handle dot and its focus ring, in flow
/// points. Nodes have no gap: their ring abuts the selection halo (or the
/// border), so focus just thickens that band.
pub(crate) const HANDLE_FOCUS_RING_GAP: f64 = 2.0;

/// The thinnest a node or handle focus ring draws on screen, in points, so
/// a zoomed-out canvas still shows it.
pub(crate) const FOCUS_RING_MIN_SCREEN_WIDTH: f64 = 2.0;

/// The narrowest on-screen gap between a focused handle dot and its ring,
/// in points.
pub(crate) const HANDLE_FOCUS_RING_MIN_SCREEN_GAP: f64 = 1.0;

/// The focus ring width at `zoom`, floored so it stays at least
/// [`FOCUS_RING_MIN_SCREEN_WIDTH`] points across the zoomed node layer.
pub(crate) fn focus_ring_width_at(zoom: f64) -> f64 {
    if zoom.is_finite() && zoom > 0.0 {
        FOCUS_RING_WIDTH.max(FOCUS_RING_MIN_SCREEN_WIDTH / zoom)
    } else {
        FOCUS_RING_WIDTH
    }
}

/// The gap around a focused handle dot at `zoom`, floored so it stays at
/// least [`HANDLE_FOCUS_RING_MIN_SCREEN_GAP`] points across the zoomed node
/// layer.
pub(crate) fn handle_focus_ring_gap_at(zoom: f64) -> f64 {
    if zoom.is_finite() && zoom > 0.0 {
        HANDLE_FOCUS_RING_GAP.max(HANDLE_FOCUS_RING_MIN_SCREEN_GAP / zoom)
    } else {
        HANDLE_FOCUS_RING_GAP
    }
}

/// The dash pattern of the selection marquee's border, in points.
/// The marquee's dotted border: one point of ink, two of gap.
const SELECTION_DASH: Points = Points(1.0);
const SELECTION_GAP: Points = Points(2.0);

/// The in-progress line's dash and gap when `dashed` is on, in flow points.
const CONNECTION_DASH: Points = Points(6.0);
const CONNECTION_GAP: Points = Points(4.0);

/// Dash pattern of an animated edge, in flow points.
const ANIMATED_DASH: Points = Points(6.0);
const ANIMATED_DASH_GAP: Points = Points(4.0);

/// How fast the dash pattern moves along an animated edge, in flow points
/// per second (one point per 50 ms).
const ANIMATED_DASH_SPEED: f64 = 20.0;

/// The phase at which the dash pattern repeats: dash plus gap, in flow
/// points.
const ANIMATED_DASH_PERIOD: f64 = 10.0;

/// The frame rate the animated dash march plays at by default, in frames
/// per second.
const DEFAULT_ANIMATED_DASH_FRAME_RATE: f64 = 30.0;

/// Fraction of the live pointer offset used for the in-progress line's control
/// points. Animation arithmetic has no square root; committed edges use the
/// exact reference curvature instead.
const CONNECTION_CURVATURE_FRACTION: f32 = 0.25_f32;

/// How opaque the selection marquee's fill is, as a fraction of the theme's
/// primary color.
const SELECTION_FILL_OPACITY: f32 = 0.12;

/// The key that deletes the selection unless an app overrides it.
const DEFAULT_DELETE_KEY: &str = "Backspace";

/// What [`NshFlowView`] provides to the overlay components it holds.
///
/// A background, controls, minimap or panel reads the canvas through this
/// context instead of a prop: the values are the canvas's own signals and
/// animated transforms, so a gesture moves an overlay the same way it moves
/// the nodes.
#[derive(Clone)]
pub(crate) struct NshFlowViewScope {
    /// The committed viewport.
    pub(crate) viewport: LinkedSignal<CoreViewport>,

    /// The viewport a running pan has reached but not committed; `None` at
    /// rest.
    pub(crate) live_viewport: Signal<Option<CoreViewport>>,

    /// The live pan a gesture adds on top of the committed pan, so a flow
    /// overlay follows a drag instead of waiting for the commit.
    pub(crate) gesture_offset_x: AnimatedNode,

    /// The live pan a gesture adds on top of the committed pan, vertical.
    pub(crate) gesture_offset_y: AnimatedNode,

    /// The live horizontal translation.
    pub(crate) pan_x: AnimatedValue,

    /// The live vertical translation.
    pub(crate) pan_y: AnimatedValue,

    /// The displayed zoom: the source clamped to the mount-time limits.
    /// Painted layers bind this.
    pub(crate) zoom_display: AnimatedNode,

    /// The canvas's size in points.
    pub(crate) size: Signal<(f64, f64)>,

    /// The same nodes placed in flow coordinates: parent positions resolved,
    /// origins applied, expanding parents grown. Painting, routing, hit
    /// testing and culling read this.
    pub(crate) placed: Memo<PlacedNodes>,

    /// The shared routed edges, one per edge in edge order: overlays
    /// anchor to these instead of re-routing (the edge toolbar reads
    /// its label anchor here).
    #[expect(
        clippy::rc_buffer,
        reason = "one shared routed generation clones by refcount across scope reads, never the list"
    )]
    pub(crate) routed_edges: Memo<Rc<Vec<Option<RoutedEdge>>>>,

    /// The edges-by-id index (first occurrence per id): overlays look
    /// an edge up by id here instead of scanning the edge list.
    pub(crate) edges_by_id: Memo<Rc<rustc_hash::FxHashMap<String, usize>>>,

    /// The edges the canvas draws, shared by refcount like the node list.
    #[expect(
        clippy::rc_buffer,
        reason = "shared list needs Rc::make_mut for copy-on-write commits"
    )]
    pub(crate) edges: Signal<Rc<Vec<EdgeRender>>>,

    /// The selected node and edge ids: the view's single selection source.
    /// Payload `selected` flags derive from it; the controller is written at
    /// commit only.
    pub(crate) selection: Signal<Selection>,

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
    pub(crate) input_enabled: Memo<bool>,

    /// The app's own input switch. A lock control cannot change it, so it
    /// hides itself while the app holds the gate shut.
    pub(crate) input_prop: Prop<bool>,

    /// Whether the app turned keyboard accessibility off: a handle reads
    /// it so its own dot stops being a Tab stop with the canvas's stops.
    pub(crate) disable_keyboard_a11y: Prop<bool>,

    /// Ends what a lock ends: an armed click connection, a running right
    /// pan, the selection and the focus. The controls' lock press writes
    /// `interactive` and then runs it, so the effects that follow the write
    /// find nothing left to clear.
    pub(crate) lock_reaction: Rc<dyn Fn()>,

    /// The accessible strings.
    pub(crate) labels: Memo<AriaStrings>,

    /// The controller, when the canvas has one.
    pub(crate) controller: Option<ControllerHandle>,

    /// Moves the viewport with the canvas's animation and constraints.
    pub(crate) set_viewport: Rc<dyn Fn(CoreViewport)>,

    /// Fits the nodes into the view.
    pub(crate) fit_view: Rc<dyn Fn()>,

    /// The smallest zoom: frozen at mount (step clamp, display clamp, and
    /// pinch binding all read mount-time values); changing it requires a
    /// remount.
    pub(crate) min_zoom: f64,

    /// The largest zoom: frozen at mount (step clamp, display clamp, and
    /// pinch binding all read mount-time values); changing it requires a
    /// remount.
    pub(crate) max_zoom: f64,
}

/// The events of [`NshFlowView`].
// The payloads mirror the TSX event shapes field by field, render payloads
// included; an event is built, emitted and dropped once, never stored, so
// boxing a variant would only complicate the JS-facing shape.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Event)]
#[expect(
    clippy::large_enum_variant,
    reason = "payloads mirror the TSX shapes; events are emitted once, never stored"
)]
pub enum NshFlowViewEvent {
    /// The viewport changed because of a pan, a wheel, a pinch, or the
    /// initial fit.
    #[args(viewport)]
    ViewportChange(Viewport),

    /// A background pan, a wheel burst, or a pinch started moving the view.
    #[args(event)]
    MoveStart(MoveEvent),

    /// A background pan, a wheel event, or a pinch moved the view. A
    /// background pan reports once per frame while the drag runs, so an app
    /// can show the live viewport before the commit.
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

    /// The mouse pointer entered the pane; phones never report it.
    #[args(event)]
    PaneMouseEnter(PaneEvent),

    /// The mouse pointer left the pane.
    #[args(event)]
    PaneMouseLeave(PaneEvent),

    /// The mouse pointer moved over the pane.
    #[args(event)]
    PaneMouseMove(PaneEvent),

    /// A press landed on a node.
    #[args(event)]
    NodeClick(crate::bridge::NodePointerEvent),

    /// A double press landed on a node.
    #[args(event)]
    NodeDoubleClick(crate::bridge::NodePointerEvent),

    /// The mouse pointer entered a node; phones never report it.
    #[args(event)]
    NodeMouseEnter(crate::bridge::NodePointerEvent),

    /// The mouse pointer left a node.
    #[args(event)]
    NodeMouseLeave(crate::bridge::NodePointerEvent),

    /// The mouse pointer moved over a node.
    #[args(event)]
    NodeMouseMove(crate::bridge::NodePointerEvent),

    /// A context menu was asked for over a node.
    #[args(event)]
    NodeContextMenu(crate::bridge::NodeContextMenuEvent),

    /// A press landed on an edge.
    #[args(event)]
    EdgeClick(crate::bridge::EdgePointerEvent),

    /// A double press landed on an edge.
    #[args(event)]
    EdgeDoubleClick(crate::bridge::EdgePointerEvent),

    /// The mouse pointer entered an edge; phones never report it.
    #[args(event)]
    EdgeMouseEnter(crate::bridge::EdgePointerEvent),

    /// The mouse pointer left an edge.
    #[args(event)]
    EdgeMouseLeave(crate::bridge::EdgePointerEvent),

    /// The mouse pointer moved over an edge.
    #[args(event)]
    EdgeMouseMove(crate::bridge::EdgePointerEvent),

    /// A context menu was asked for over an edge.
    #[args(event)]
    EdgeContextMenu(crate::bridge::EdgeContextMenuEvent),

    /// A non-primary mouse button was pressed and released over the canvas:
    /// the pane, a node or an edge.
    #[args(event)]
    AuxClick(crate::bridge::AuxClickEvent),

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

    /// A running drag reported the nodes at their current positions.
    ///
    /// Reported at most once per frame a drag moved, with the same boxes
    /// the commit will write.
    #[args(event)]
    NodeDrag(NodeDragEvent),

    /// A drag gesture stopped and its final positions were committed.
    #[args(event)]
    NodeDragStop(NodeDragEvent),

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

    /// Every node the gesture moves, plus every descendant of a moved node,
    /// computed once when the gesture starts.
    ///
    /// Additions and parent rewrites wait for the gesture's end (both
    /// mirrors gate their writes on the running drag), but a mid-gesture
    /// delete can still remove ids: every reader filters this set against
    /// the current placed snapshot, so a removed id simply stops matching.
    /// The live layers share this same set instead of recomputing it per
    /// rebuild.
    carried: Rc<BTreeSet<String>>,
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

/// The box a node's own extent clamps into, from the placed snapshot.
///
/// `'parent'` clamps a node that does not expand its parent into the parent's
/// declared box — the same box the placement resolver clamps into, so a commit
/// and the next placement agree — and a rectangle clamps in flow coordinates.
/// A parentless node has no box to clamp into. The parent's declared size
/// reads from its placed payload (first entry wins, as the payload scan this
/// replaces did); its corner from its placed box.
pub(crate) fn extent_box(node: &NodeRender, placed: &PlacedNodes) -> Option<Rect> {
    match node.extent? {
        NodeExtent::Rect(rect) => Some(rect),
        NodeExtent::Parent if !node.expand_parent => {
            let parent = node.parent_id.as_deref()?;
            let corner = placed.get(parent)?;
            let size = placed_size(corner.payload);

            Some(Rect {
                x: corner.rect.x,
                y: corner.rect.y,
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
#[expect(
    clippy::rc_buffer,
    reason = "shared list needs Rc::make_mut for copy-on-write commits"
)]
pub(crate) fn commit_boxes(
    controller: Option<&ControllerHandle>,
    nodes: Signal<Rc<Vec<NodeRender>>>,
    commits: &[NodeBoxCommit],
    placed: &PlacedNodes,
    node_origin: Point,
) {
    let mut commit_by_id: HashMap<&str, &NodeBoxCommit> = HashMap::with_capacity(commits.len());

    for commit in commits {
        commit_by_id.entry(commit.id.as_str()).or_insert(commit);
    }

    let positions: Vec<(String, Point)> = commits
        .iter()
        .map(|commit| {
            (
                commit.id.clone(),
                payload_position(commit, &commit_by_id, placed, node_origin),
            )
        })
        .collect();

    if let Some(handle) = controller {
        // One batch: the per-item positions above stay caller-side, and
        // the controller applies every box with one rebuild and one notify
        // instead of one per node.
        let patches: Vec<crate::bridge::ControllerNodeUpdate> = commits
            .iter()
            .zip(&positions)
            .map(
                |(commit, (id, position))| crate::bridge::ControllerNodeUpdate {
                    id: id.clone(),
                    patch: crate::bridge::ControllerNodePatch {
                        x: position.x.into(),
                        y: position.y.into(),
                        width: commit.width.into(),
                        height: commit.height.into(),
                        ..crate::bridge::ControllerNodePatch::default()
                    },
                },
            )
            .collect();

        handle.with_mut(|flow| flow.update_nodes(patches));
        return;
    }

    let mut position_by_id: HashMap<&str, Point> = HashMap::with_capacity(positions.len());

    for (id, position) in &positions {
        position_by_id.entry(id.as_str()).or_insert(*position);
    }

    nodes.update(|nodes| {
        for node in Rc::make_mut(nodes) {
            let Some(position) = position_by_id.get(node.id.as_str()) else {
                continue;
            };
            let Some(&commit) = commit_by_id.get(node.id.as_str()) else {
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

/// Applies the latest app-written node list a running drag suppressed.
///
/// Without a controller the props mirror writes the app's list into the
/// nodes signal, but a write landing mid-drag must not rebuild the layer
/// the native pan claimed, so the mirror keeps the latest list in the
/// pending slot instead. At the drag's end the slot settles before the
/// commit refreshes the layer, so the post-drag list is the app's latest
/// write (with the committed drag boxes written into it on the normal
/// path), never the stale pre-write list. With a controller the slot
/// stays empty: the commit reads the controller's list fresh.
#[expect(
    clippy::rc_buffer,
    reason = "shared list needs Rc::make_mut for copy-on-write commits"
)]
pub(crate) fn apply_pending_props_nodes(
    nodes: Signal<Rc<Vec<NodeRender>>>,
    pending: &Rc<RefCell<Option<Vec<NodeRender>>>>,
) -> bool {
    if let Some(next) = pending.borrow_mut().take() {
        nodes.set(Rc::new(next));

        true
    } else {
        false
    }
}

/// Rewrites the node layer from the controller, or syncs the local layer's
/// selection flags, once a gesture is over.
#[expect(
    clippy::rc_buffer,
    reason = "shared list needs Rc::make_mut for copy-on-write commits"
)]
pub(crate) fn refresh_nodes(
    controller: Option<&ControllerHandle>,
    nodes: Signal<Rc<Vec<NodeRender>>>,
    edges: Signal<Rc<Vec<EdgeRender>>>,
    selection: Signal<Selection>,
) {
    if let Some(handle) = controller {
        let next = handle.with(Controller::get_nodes);
        // Gated like the set it replaces: an unchanged echo must not
        // rebuild the layers mid-gesture.
        let ids = selected_node_ids(&next);
        let current = selection.get_untracked();
        if current.nodes != ids {
            selection.set(Selection {
                nodes: ids,
                edges: current.edges,
            });
        }
        nodes.set(Rc::new(next.iter().map(render_controller_node).collect()));
        return;
    }

    // No controller owns the flags: derive both halves from the value,
    // exactly as the commit path does, so a cleared edge cannot stay
    // painted as selected.
    let selected = selection.get_untracked();
    sync_selection(nodes, edges, selection, &selected);
}

/// Whether a wheel step changed the viewport enough to report.
pub(crate) fn viewport_changed(before: CoreViewport, after: CoreViewport) -> bool {
    (after.x - before.x).abs() >= 1e-9
        || (after.y - before.y).abs() >= 1e-9
        || (after.zoom - before.zoom).abs() >= 1e-9
}

/// The multiplicative zoom factor of one wheel step, with the reference's
/// delta normalization.
///
/// A precise (point) delta is `2^(-deltaY × 0.002)`, a line delta
/// `2^(-deltaY × 0.05)`. A Control-wheel is a trackpad pinch in a browser,
/// ten times stronger on every platform: d3-zoom's default `wheelDelta`
/// applies that factor whenever Control is held, while the reference
/// overrides it with a macOS-only check. A web host cannot know the OS
/// under the browser, so gating on macOS makes non-macOS browser pinches
/// ten times slower.
fn wheel_zoom_factor(delta: WheelDelta, ctrl: bool) -> f64 {
    let (_, delta_y) = delta.xy();
    let per_unit = match delta {
        WheelDelta::Points(_) => 0.002,
        WheelDelta::Lines(_) => 0.05,
    };
    let pinch = if ctrl { 10.0 } else { 1.0 };

    2.0_f64.powf(-f64::from(delta_y) * per_unit * pinch)
}

/// The zoom a wheel asks for: [`wheel_zoom_factor`] applied to `current`.
pub(crate) fn wheel_zoom_target(current: f64, delta: WheelDelta, ctrl: bool) -> f64 {
    viewport_ops::zoom_after_factor(current, wheel_zoom_factor(delta, ctrl))
}

/// The viewport a running pan has reached, or the committed one at rest:
/// the live panorama culling, the minimap picture and the painted grid all
/// read it, so a drag moves them before the commit. Only the owning pan's
/// follow loop writes the live value and clears it as the pan ends
/// (`gestures/live.rs`), so reading the committed signal only on the
/// `None` arm subscribes exactly the inputs this run depends on.
pub(crate) fn effective_viewport(
    live_viewport: Signal<Option<CoreViewport>>,
    viewport: LinkedSignal<CoreViewport>,
) -> CoreViewport {
    live_viewport.get().unwrap_or_else(|| viewport.get())
}

/// The flow rectangle the canvas shows; empty before the canvas has a usable
/// size or zoom.
pub(crate) fn visible_flow_rect(viewport: CoreViewport, size: (f64, f64)) -> Rect {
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
#[cfg(test)]
mod tests {
    use super::placement::rect_has_area;
    use super::*;

    #[test]
    fn wheel_zoom_uses_the_reference_normalization() {
        let unchanged = wheel_zoom_target(1.5, WheelDelta::Points(point(px(0.0), px(0.0))), false);
        assert!(
            (unchanged - 1.5).abs() < 1e-9,
            "a zero wheel delta must not zoom; got {unchanged}"
        );

        let notch = WheelDelta::Points(point(px(0.0), px(-16.0)));
        let up = wheel_zoom_target(1.0, notch, false);
        assert!(
            (up - 2.0_f64.powf(0.032)).abs() < 1e-9,
            "a point notch must scale by 2^0.032; got {up}"
        );

        // A Control-wheel is a trackpad pinch on every platform, so the
        // ten-times factor applies wherever the browser runs.
        let pinch = wheel_zoom_target(1.0, notch, true);
        assert!(
            (pinch - 2.0_f64.powf(0.32)).abs() < 1e-9,
            "a Control-wheel must scale by 2^0.32; got {pinch}"
        );

        let lines = WheelDelta::Lines(point(0.0, -2.0));
        let line_zoom = wheel_zoom_target(1.0, lines, false);
        assert!(
            (line_zoom - 2.0_f64.powf(0.1)).abs() < 1e-9,
            "a line notch must scale by 2^0.1; got {line_zoom}"
        );

        let ctrl_lines = wheel_zoom_target(1.0, lines, true);
        assert!(
            (ctrl_lines - 2.0_f64.powf(1.0)).abs() < 1e-9,
            "a Control-wheel with line deltas must scale by 2^1; got {ctrl_lines}"
        );
    }

    #[test]
    fn visible_flow_rect_follows_the_viewport() {
        let rect = visible_flow_rect(
            CoreViewport {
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
            visible_flow_rect(CoreViewport::default(), (0.0, 600.0)),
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
                position: crate::bridge::Point::default(),
                delta: crate::bridge::Point::default(),
            })
            .name(),
            "paneScroll",
        );
        assert_eq!(
            NshFlowViewEvent::Init(crate::bridge::InitEvent {
                viewport: crate::bridge::Viewport::default(),
            })
            .name(),
            "init",
        );
    }

    #[test]
    fn a_commit_clamps_into_the_parents_declared_box() {
        use std::rc::Rc;

        use crate::core::viewport::Point;

        let mut parent_payload = NodeRender::new("p", 100.0, 60.0, "P");
        parent_payload.width = Some(100.0);
        parent_payload.height = Some(100.0);
        parent_payload.expand_parent = true;

        // A child elsewhere grew the placed parent; the extent still clamps
        // into the declared box, exactly as the placement resolver does.
        let mut grower = NodeRender::new("g", 300.0, 0.0, "G");
        grower.parent_id = Some("p".to_owned());
        let placed = crate::components::flow_view::placement::place_nodes(
            Rc::new(vec![parent_payload, grower]),
            Point::default(),
        );

        let mut child = NodeRender::new("c", 10.0, 10.0, "C");
        child.parent_id = Some("p".to_owned());
        child.extent = Some(NodeExtent::Parent);

        assert_eq!(
            extent_box(&child, &placed),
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
        use std::rc::Rc;

        use crate::core::viewport::Point;

        let mut parent = NodeRender::new("p", 100.0, 60.0, "P");
        parent.width = Some(200.0);
        parent.height = Some(100.0);
        let mut child = NodeRender::new("c", 10.0, 10.0, "C");
        child.parent_id = Some("p".to_owned());
        child.extent = Some(NodeExtent::Parent);
        let nodes = vec![parent, child];
        let placed = crate::components::flow_view::placement::place_nodes(
            Rc::new(nodes.clone()),
            Point::default(),
        );
        let index = &placed;

        let by_parent = extent_box(&nodes[1], index);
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
            extent_box(&rect_child, index),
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
            extent_box(&expanding, index),
            None,
            "a node that expands its parent is not clamped"
        );
    }
}
