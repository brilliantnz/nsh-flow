//! The composition root of the flow view's wiring.
//!
//! [`NshFlowView`](super::NshFlowView) delegates its whole body here. This
//! module owns the shared [`State`], builds it in the setup order the
//! reference implementation runs in, and assembles the root element from the
//! layer builders in [`edges`], [`nodes`], [`overlays`], [`gestures`],
//! [`input`] and [`listeners`]. Behavior lives in those builders; this module
//! only decides the order they run in and how their pieces combine.

mod edges;
mod gestures;
mod input;
mod listeners;
mod node_drag;
mod nodes;
mod overlays;
mod viewport;

use self::viewport::{PinchPlatform, ViewportState, pinch_platform};

use super::selection::Selection;

use std::cell::RefCell;
use std::rc::Rc;

use nsh_base::theme;
use nsh_core::element::LinkedSignal;
use nsh_core::prelude::*;

use crate::bridge::{
    BeforeDelete, EdgeRender, Extent, KeySpec, LabelCollision, NodeRender, PanOnScrollMode,
    SelectionMode, ZIndexMode,
};
use crate::components::background::BackgroundSpec;
use crate::components::connect::pan_activation;
use crate::components::resizer::ResizeSpec;
use crate::components::types::{EdgeTypeSpec, NodeTypeSpec};
use crate::controller::{Controller, ControllerHandle};
use crate::core::viewport::{
    Point, Rect, Viewport, ZoomRange, fit_padding, fit_zoom_range, get_viewport_for_bounds,
};

use self::domain_placement::EdgeLayer;
use super::hit::{HitIndexCache, HitTables};
use super::paint::SUBPIXEL_EDGE_SCREEN_WIDTH;
use super::placement as domain_placement;
use super::placement::PlacedNodes;
use super::viewport_ops as domain_viewport_ops;
use super::{
    AriaStrings, DEFAULT_MAX_ZOOM, DEFAULT_MIN_ZOOM, FOCUS_RING_WIDTH, NshFlowViewEvent,
    NshFlowViewProps, NshFlowViewScope,
};

/// The state every view builder shares.
///
/// The pieces are built in setup order in [`render`]: [`CoreState`] first,
/// then the [`ViewportState`], then the gesture state, then the viewport
/// wiring. Builders take `&State` and clone the handles they capture, so
/// every `get` still runs where the reference implementation runs it: at
/// event time inside the handler, or tracked inside the reactive closure.
#[derive(Clone)]
pub(super) struct State {
    /// The canvas's core signals, props and emit.
    core: CoreState,

    /// The viewport handles the layers, gestures and overlays share.
    viewport: ViewportState,

    /// The gesture, drag and connection state.
    gestures: gestures::GestureState,

    /// The node visibility derivation both islands share: the mounted
    /// bands, computed once per placed/visible-rectangle change instead
    /// of once per island. Its key excludes the edges and all drag state,
    /// so the islands gain no subscription they did not have.
    ///
    /// Built in [`render`] beside the placed memo rather than inside
    /// [`CoreState::init`]: its rectangle inputs live on the
    /// [`ViewportState`], which setup creates after the core state.
    node_visibility: Memo<domain_placement::NodeVisibility>,

    /// The edge visibility derivation the label, custom-type, focus-stop
    /// and dash consumers share: the per-edge classifications, computed
    /// once per placed/edges/visible-rectangle change instead of once per
    /// consumer. Like the node memo its key excludes drag state and the
    /// z-index mode; consumers combine the stored classifications with
    /// their own tracked reads of those.
    edge_visibility: Memo<domain_placement::EdgeVisibilitySet>,

    /// The live placed generation: the committed snapshot with a running
    /// drag's per-item commit boxes folded in (see
    /// `domain_placement::fold_live_boxes`). Paint, labels, overlays,
    /// hit-testing and the canvas scope read this, so every layer sees
    /// the same live boxes the commit will write. The node islands
    /// deliberately keep reading the committed `placed` instead: they
    /// move through native gates and must not rebuild per frame.
    live_placed: Memo<PlacedNodes>,

    /// The shared routed edges: one route per edge, in edge order,
    /// computed once per (live placed generation, edges, hub registry
    /// version, connection mode) change instead of once per consumer.
    /// Paint, labels, custom types, focus stops, hit-testing and the
    /// edge toolbar filter this generation by their own logic.
    #[expect(
        clippy::rc_buffer,
        reason = "one shared routed generation clones by refcount across memo reads, never the list"
    )]
    routed_edges: Memo<Rc<Vec<Option<domain_placement::RoutedEdge>>>>,

    /// The collision placements for built-in edge labels across both label
    /// bands, computed once per route/placed/edge/theme/prop change when the
    /// collision prop is set; `None` when it is unset. While the sub-pixel
    /// LOD is active its key also reads the LOD memo and the selection,
    /// hovered and keyboard-focus signals to skip elided labels.
    label_placements: Memo<Option<Rc<[Option<domain_placement::LabelPlacement>]>>>,

    /// The edges-by-id index: each edge id's first index in the edge
    /// list, rebuilt once per edges change for the event/commit lookup
    /// paths (payload clones, context menus, the edge toolbar).
    edges_by_id: Memo<Rc<rustc_hash::FxHashMap<String, usize>>>,

    /// The edge list with its selection flags cleared: focus stops read
    /// this, so a selection update leaves their build inputs equal and
    /// their mounted stops (and element refs, focus) stay in place.
    edges_focus: Memo<Rc<[EdgeRender]>>,

    /// Edge indices grouped by source node id, in edge order: a node's
    /// frame renders its outgoing edges' focus stops right after its own
    /// stop and handles, so Tab walks node, handles, then its edges.
    edges_by_source: Memo<Rc<rustc_hash::FxHashMap<String, Vec<usize>>>>,

    /// The paint z-indexes the edge canvases sort by, keyed on the
    /// committed placed snapshot, the z-index mode, the edges-elevate
    /// prop and a TRACKED selection read (the canvases repaint on
    /// selection). Built after the gesture state like the routed memo.
    paint_z: Memo<Rc<domain_placement::PaintZ>>,

    /// The paint z-indexes the node views stack by: the same key as
    /// `paint_z` but with the nodes-elevate prop. The node island reads it
    /// only through the per-node `z_index` binding (never at build), so a
    /// selection lift updates that binding without rerunning the island;
    /// hit tables read it untracked.
    node_paint_z: Memo<Rc<domain_placement::PaintZ>>,

    /// The lazily built pointer-hit candidate index and sampled-polyline
    /// cache. `State::hit_tables` (called only from pointer events) checks
    /// the generation and rebuilds it on a miss, so a live drag frame that
    /// never hit-tests pays nothing; selection and viewport-only changes
    /// keep the same generation and reuse it.
    hit_index: Rc<RefCell<Option<HitIndexCache>>>,

    /// Whether the current zoom puts a default-width edge stroke below the
    /// sub-pixel LOD threshold: a coarse boolean memo so zooming repaints the
    /// edge canvases only when the LOD state flips, never every zoom step.
    edge_lod_elide: Memo<bool>,

    /// The viewport write fold the gestures commit through.
    wiring: listeners::WiringState,
}

impl State {
    /// The hit tables one pointer event resolves against.
    ///
    /// Every read is untracked: hit testing runs at event time and must not
    /// subscribe the handler to a selection or payload write. The values
    /// are the memos' cached generations (refcount clones), so one call
    /// shares exactly what paint reads.
    pub(super) fn hit_tables(&self) -> HitTables {
        let placed = self.live_placed.get_untracked();
        let edges = self.core.edges.get_untracked();
        let routed = self.routed_edges.get_untracked();
        let index = {
            let mut cache = self.hit_index.borrow_mut();

            if cache
                .as_ref()
                .is_none_or(|entry| !entry.matches(&placed, &edges, &routed))
            {
                *cache = Some(HitIndexCache::new(&placed, &edges, &routed));
            }

            cache
                .as_ref()
                .expect("the cache was just filled for this generation")
                .index()
        };

        HitTables::new(
            placed,
            edges,
            routed,
            self.edge_visibility.get_untracked(),
            self.node_paint_z.get_untracked(),
            self.paint_z.get_untracked(),
            self.core.z_index_mode.get_untracked(),
            index,
        )
    }
}

/// The canvas's core signals: the render payloads, the selection and the
/// app-facing emit.
///
/// Created first, before any gesture or listener wiring, like the
/// reference implementation's setup.
#[derive(Clone)]
pub(super) struct CoreState {
    /// The component scope the deferred events emit through.
    pub(super) cx: Scope<NshFlowViewEvent>,
    /// The component props; builders read toggles through these so an app change takes effect without remounting.
    pub(super) props: NshFlowViewProps,

    /// The zoom limits, read once at mount.
    pub(super) limits: ZoomRange,
    /// The controller, when the canvas has one.
    pub(super) controller: Option<ControllerHandle>,

    /// The canvas's size in points.
    pub(super) size: Signal<(f64, f64)>,
    /// Whether the one-shot initial fit is queued; cleared once it applies.
    ///
    /// A `fitView` prop change queues or cancels it, and a resize never
    /// re-queues it. `init_done` tracks the first layout report.
    pub(super) fit_queued: Signal<bool>,
    pub(super) init_done: Stored<bool>,

    /// The last viewport a gesture or view-originated fit wrote through the
    /// controller, in its post-writeback form; the mirror task skips the echo
    /// replay entirely when the incoming echo equals it exactly (the value
    /// round-trips unmodified, so float equality is safe), and spends it on
    /// read.
    pub(super) self_write: Stored<Option<Viewport>>,
    /// The edge the pointer is over: a move reports enter and leave once,
    /// and the edge layers read it so the hovered edge paints bright. A
    /// signal, like the focused edge, because paint must rerun when it
    /// changes.
    pub(super) hovered_edge: Signal<Option<String>>,

    /// The render payloads both layers draw, shared by refcount: every
    /// read clones the `Rc`, never the list.
    #[expect(
        clippy::rc_buffer,
        reason = "shared list needs Rc::make_mut for copy-on-write commits"
    )]
    pub(super) nodes: Signal<Rc<Vec<NodeRender>>>,
    #[expect(
        clippy::rc_buffer,
        reason = "shared list needs Rc::make_mut for copy-on-write commits"
    )]
    pub(super) edges: Signal<Rc<Vec<EdgeRender>>>,
    /// The flow-space origin the node boxes resolve against, read once.
    pub(super) node_origin: Point,
    /// The nodes placed in flow coordinates.
    pub(super) placed: Memo<PlacedNodes>,

    /// The latest app-written node list a running drag suppressed in the
    /// props mirror, settled at the drag's end (see
    /// `apply_pending_props_nodes`); empty whenever no drag runs.
    pub(super) pending_props_nodes: Rc<RefCell<Option<Vec<NodeRender>>>>,
    /// The selected node ids, kept apart so selecting never rebuilds views.
    pub(super) selection: Signal<Selection>,

    /// Whether the canvas accepts input; the controls' lock toggles it.
    pub(super) interactive: Signal<bool>,
    /// Whether gestures actually run: the lock and the prop together.
    pub(super) input_enabled: Memo<bool>,
    /// The grids, resize controls and per-kind renderers mounted children register, oldest first.
    pub(super) background: Signal<Vec<BackgroundSpec>>,
    pub(super) resize: Signal<Vec<Rc<ResizeSpec>>>,
    pub(super) node_types: Signal<Vec<NodeTypeSpec>>,
    pub(super) edge_types: Signal<Vec<EdgeTypeSpec>>,

    /// The accessible strings, resolved from the app's config.
    pub(super) aria: Memo<AriaStrings>,
    /// The animated edges' dash offset, advanced by the platform while an
    /// animated edge exists.
    pub(super) dash_phase: AnimatedValue,

    /// The app's translate extent prop.
    pub(super) translate_extent: Prop<Option<Extent>>,
    /// The app's wheel behavior props.
    pub(super) pan_on_scroll: Prop<bool>,
    pub(super) pan_on_scroll_mode: Prop<PanOnScrollMode>,
    pub(super) pan_on_scroll_speed: Prop<f64>,
    pub(super) zoom_on_scroll: Prop<bool>,
    pub(super) zoom_on_pinch: Prop<bool>,
    pub(super) zoom_on_double_click: Prop<bool>,
    /// The app's background drag prop and own input switch.
    pub(super) pan_on_drag: Prop<bool>,
    pub(super) node_drag_threshold: Prop<f64>,
    pub(super) pane_drag_threshold: Prop<f64>,
    pub(super) connection_drag_threshold: Prop<f64>,
    pub(super) interactive_prop: Prop<bool>,
    /// The app's auto-pan props.
    pub(super) auto_pan_on_node_drag: Prop<bool>,
    pub(super) auto_pan_on_connect: Prop<bool>,
    pub(super) auto_pan_on_selection: Prop<bool>,
    pub(super) auto_pan_speed: Prop<Option<f64>>,
    /// The app's gesture tracking, culling and viewport animation props.
    pub(super) live_tracking: Prop<bool>,
    pub(super) only_render_visible: Prop<bool>,
    pub(super) animate_viewport: Prop<bool>,
    /// The app's selection props.
    pub(super) selection_on_drag: Prop<bool>,
    pub(super) selection_mode: Prop<SelectionMode>,
    pub(super) elements_selectable: Prop<bool>,
    pub(super) elevate_nodes_on_select: Prop<bool>,
    pub(super) z_index_mode: Prop<ZIndexMode>,
    pub(super) elevate_edges_on_select: Prop<bool>,
    /// The app's delete key props.
    pub(super) delete_key_code: Prop<Option<KeySpec>>,
    pub(super) before_delete: Prop<Option<BeforeDelete>>,
    pub(super) edge_interaction_width: Prop<Option<f64>>,
    pub(super) label_collision: Prop<Option<LabelCollision>>,
    /// The app's key props.
    pub(super) selection_key_code: Prop<Option<KeySpec>>,
    pub(super) multi_selection_key_code: Prop<Option<KeySpec>>,
    pub(super) zoom_activation_key_code: Prop<Option<KeySpec>>,
    pub(super) pan_activation_key_code: Prop<Option<KeySpec>>,
    /// The app's focus props.
    pub(super) nodes_focusable: Prop<bool>,
    pub(super) edges_focusable: Prop<bool>,
    pub(super) disable_keyboard_a11y: Prop<bool>,
    pub(super) auto_pan_on_node_focus: Prop<bool>,

    /// Emits the component's events.
    pub(super) emit: Rc<dyn Fn(NshFlowViewEvent)>,
}

/// The viewport the canvas shows first, with its zoom limits and controller.
struct ViewportSeed {
    /// The zoom limits, read once at mount.
    limits: ZoomRange,
    /// The controller, when the canvas has one.
    controller: Option<ControllerHandle>,
    /// The viewport the layers show first.
    initial: Viewport,
}

impl ViewportSeed {
    /// Seeds the viewport the canvas shows first.
    ///
    /// Zoom-clamped at mount; the first layout constrains it to the view
    /// size and `translate_extent`, like the `viewport` prop. With a
    /// controller, the controller's viewport wins.
    fn new(props: &NshFlowViewProps) -> Self {
        let limits = ZoomRange::try_new(
            props.min_zoom.get().unwrap_or(DEFAULT_MIN_ZOOM),
            props.max_zoom.get().unwrap_or(DEFAULT_MAX_ZOOM),
        )
        .unwrap_or_default();

        let controller = props.controller.get();
        let initial = controller.as_ref().map_or_else(
            || {
                // Zoom-clamped at mount; the first layout constrains it to
                // the view size and `translate_extent`, like the `viewport` prop.
                props
                    .viewport
                    .get()
                    .or_else(|| props.default_viewport.get())
                    .map_or_else(Viewport::default, |viewport| {
                        domain_viewport_ops::clamp_viewport(viewport.into(), &limits)
                    })
            },
            |handle| handle.with(Controller::get_viewport).into(),
        );

        Self {
            limits,
            controller,
            initial,
        }
    }
}

/// The canvas chrome: input gate, registrations, emit and aria.
struct ChromeSignals {
    /// Whether the canvas accepts input; the controls' lock toggles it.
    interactive: Signal<bool>,
    /// Whether gestures actually run: the lock and the prop together.
    input_enabled: Memo<bool>,
    /// The grids mounted `NshFlowBackground`s register, oldest first.
    background: Signal<Vec<BackgroundSpec>>,
    /// The resize controls the mounted resizers register, oldest first.
    resize: Signal<Vec<Rc<ResizeSpec>>>,
    /// The node kinds the mounted node types register, oldest first.
    node_types: Signal<Vec<NodeTypeSpec>>,
    /// The edge kinds the mounted edge types register, oldest first.
    edge_types: Signal<Vec<EdgeTypeSpec>>,
    /// Emits the component's events.
    emit: Rc<dyn Fn(NshFlowViewEvent)>,
    /// The accessible strings, resolved from the app's config.
    aria: Memo<AriaStrings>,
    /// The animated edges' dash offset, advanced by the platform while an
    /// animated edge exists.
    dash_phase: AnimatedValue,
}

impl ChromeSignals {
    /// Creates the chrome signals.
    fn new(cx: Scope<NshFlowViewEvent>, props: &NshFlowViewProps) -> Self {
        // The accessible names and announcements, resolved from the config and
        // refreshed when the app changes it.
        let aria_label_config = props.aria_label_config;
        let aria = computed(move || AriaStrings::resolve(aria_label_config.get().as_ref()));

        // Whether the canvas accepts input. The app's prop and the controls'
        // lock both gate it; either one off turns every gesture off.
        let interactive = signal(true);

        // The same gate as overlays see it: a lock button reads this so its label
        // matches whether gestures actually run.
        let interactive_prop = props.interactive;
        let input_enabled =
            computed(move || super::input::input_gate(interactive.get(), interactive_prop.get()));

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

        let emit: Rc<dyn Fn(NshFlowViewEvent)> =
            Rc::new(move |event: NshFlowViewEvent| cx.emit(event));

        // Animated edges march their dashes: the platform advances this
        // value only while an animated edge exists and the user accepts
        // motion. Starting it is registered with the edge layer.
        let dash_phase = animated_value(0.0);

        Self {
            interactive,
            input_enabled,
            background,
            resize,
            node_types,
            edge_types,
            emit,
            aria,
            dash_phase,
        }
    }
}

impl CoreState {
    /// Creates the core signals, exactly as the reference setup does before
    /// any gesture wiring.
    ///
    /// Returns the state and the viewport the canvas shows first, so the
    /// viewport state can start from the same value.
    pub(super) fn init(cx: Scope<NshFlowViewEvent>, props: NshFlowViewProps) -> (Self, Viewport) {
        let seed = ViewportSeed::new(&props);
        let chrome = ChromeSignals::new(cx, &props);
        let initial = seed.initial;
        let limits = seed.limits;

        let size = signal((0.0_f64, 0.0_f64));
        let fit_queued = signal(props.fit_view.get());
        let init_done = stored(false);

        // A gesture writes its viewport through the controller; the listener
        // that mirrors that write must not animate it a second time. The flag is
        // set just before a direct write and consumed by the task.
        let self_write = stored(None::<Viewport>);

        let hovered_edge = signal(Option::<String>::None);

        // The render payloads both layers draw, shared by refcount, created
        // with the controller's lists (or the app's props) already in them: the
        // mount-time seed is signal creation, not a write from this body. A
        // controller fills them through its listeners after that; without one,
        // the props are mirrored into them so a committed drag can update the
        // nodes locally.
        let (initial_nodes, initial_edges, initial_selection) =
            listeners::seed_payloads(&props, seed.controller.as_ref());
        let nodes = signal(initial_nodes);
        let edges = signal(initial_edges);

        // The nodes placed in flow coordinates: parent positions resolved, origins
        // applied, expanding parents grown. Painting, routing, hit testing and
        // culling read this; a commit still writes the payload's relative
        // position. The origin prop is read once, like the canvas's limits.
        let node_origin = props.node_origin.get().map_or_default(Into::into);
        let placed = computed(move || domain_placement::place_nodes(nodes.get(), node_origin));
        let pending_props_nodes = Rc::new(RefCell::new(None::<Vec<NodeRender>>));

        // Selection is separate from the node list so selecting on a drag does
        // not rebuild the node views while their native pan is running. It
        // starts from the same seed as the payloads, so a host's initial
        // selection is the baseline `SelectionChange` compares against.
        let selection = signal(initial_selection);

        let state = Self {
            cx,
            limits,
            controller: seed.controller,
            size,
            fit_queued,
            init_done,
            self_write,
            hovered_edge,
            nodes,
            edges,
            node_origin,
            placed,
            pending_props_nodes,
            selection,
            interactive: chrome.interactive,
            input_enabled: chrome.input_enabled,
            background: chrome.background,
            resize: chrome.resize,
            node_types: chrome.node_types,
            edge_types: chrome.edge_types,
            aria: chrome.aria,
            dash_phase: chrome.dash_phase,
            translate_extent: props.translate_extent,
            pan_on_scroll: props.pan_on_scroll,
            pan_on_scroll_mode: props.pan_on_scroll_mode,
            pan_on_scroll_speed: props.pan_on_scroll_speed,
            zoom_on_scroll: props.zoom_on_scroll,
            zoom_on_pinch: props.zoom_on_pinch,
            zoom_on_double_click: props.zoom_on_double_click,
            pan_on_drag: props.pan_on_drag,
            node_drag_threshold: props.node_drag_threshold,
            pane_drag_threshold: props.pane_drag_threshold,
            connection_drag_threshold: props.connection_drag_threshold,
            interactive_prop: props.interactive,
            auto_pan_on_node_drag: props.auto_pan_on_node_drag,
            auto_pan_on_connect: props.auto_pan_on_connect,
            auto_pan_on_selection: props.auto_pan_on_selection,
            auto_pan_speed: props.auto_pan_speed,
            live_tracking: props.live_tracking,
            only_render_visible: props.only_render_visible_elements,
            animate_viewport: props.animate_viewport,
            selection_on_drag: props.selection_on_drag,
            selection_mode: props.selection_mode,
            elements_selectable: props.elements_selectable,
            elevate_nodes_on_select: props.elevate_nodes_on_select,
            z_index_mode: props.z_index_mode,
            elevate_edges_on_select: props.elevate_edges_on_select,
            delete_key_code: props.delete_key_code,
            before_delete: props.before_delete,
            edge_interaction_width: props.edge_interaction_width,
            label_collision: props.label_collision,
            selection_key_code: props.selection_key_code,
            multi_selection_key_code: props.multi_selection_key_code,
            zoom_activation_key_code: props.zoom_activation_key_code,
            pan_activation_key_code: props.pan_activation_key_code,
            nodes_focusable: props.nodes_focusable,
            edges_focusable: props.edges_focusable,
            disable_keyboard_a11y: props.disable_keyboard_a11y,
            auto_pan_on_node_focus: props.auto_pan_on_node_focus,
            emit: chrome.emit,
            props,
        };

        (state, initial)
    }
}

/// The tracked culling rectangle from its four inputs, read by the
/// visibility memos' computeds.
///
/// The reads happen here, in this order, so both callers subscribe to
/// exactly the same inputs: with culling off the toggle alone is read and
/// the size and viewport signals stay unsubscribed, so a pan writes
/// neither the memo nor its readers — the early return is the subscription
/// contract, not an optimization.
fn visible_rect_from(
    only_render_visible: Prop<bool>,
    size: Signal<(f64, f64)>,
    live_viewport: Signal<Option<Viewport>>,
    viewport: LinkedSignal<Viewport>,
) -> Option<Rect> {
    if !only_render_visible.get() {
        return None;
    }

    let size = size.get();
    // A running pan has already moved the view: culling reads its
    // viewport so nothing pops in or out mid-drag.
    let viewport = super::effective_viewport(live_viewport, viewport);

    Some(cull_rect(size, viewport))
}

/// The culling rectangle for one already-read viewport and canvas size.
/// The tracked and untracked variants above share it (each reads its
/// inputs with its own tracking, and returns `None` early when culling
/// is off) so paint and hit-testing cannot drift apart.
fn cull_rect(size: (f64, f64), viewport: Viewport) -> Rect {
    super::visible_flow_rect(viewport, size)
}

/// Provides the canvas's API for its overlay children.
///
/// Their own signals and transforms, so a gesture reaches them without a prop or a callback.
pub(super) fn provide_scope(state: &State, lock_reaction: Rc<dyn Fn()>) {
    // The canvas's API for its overlay children: their own signals and
    // transforms, so a gesture reaches them without a prop or a callback.
    let scope_set_viewport: Rc<dyn Fn(Viewport)> = {
        let apply_animated = Rc::clone(&state.wiring.apply_animated);

        Rc::new(move |next: Viewport| {
            apply_animated(next);
        })
    };
    let scope_fit_view: Rc<dyn Fn()> = {
        let fit_controller = state.core.controller.clone();
        let fit_options = state.core.props.fit_view_options;
        let placed = state.core.placed;
        let size = state.core.size;
        let limits = state.core.limits;
        let apply = Rc::clone(&state.wiring.apply);
        let apply_animated = Rc::clone(&state.wiring.apply_animated);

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
            let Some(bounds) = domain_placement::fit_bounds(&list, include_hidden) else {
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

    let gesture_offset_x = state.viewport.auto_x.add(&state.viewport.gesture_offset_x);
    let gesture_offset_y = state.viewport.auto_y.add(&state.viewport.gesture_offset_y);
    provide_context(NshFlowViewScope {
        viewport: state.viewport.viewport,
        live_viewport: state.viewport.live_viewport,
        gesture_offset_x,
        gesture_offset_y,
        pan_x: state.viewport.pan_x,
        pan_y: state.viewport.pan_y,
        zoom_display: state.viewport.zoom_display,
        size: state.core.size,
        placed: state.live_placed,
        routed_edges: state.routed_edges,
        edges_by_id: state.edges_by_id,
        edges: state.core.edges,
        selection: state.core.selection,
        background: state.core.background,
        resize: state.core.resize,
        node_types: state.core.node_types,
        edge_types: state.core.edge_types,
        interactive: state.core.interactive,
        input_enabled: state.core.input_enabled,
        input_prop: state.core.interactive_prop,
        disable_keyboard_a11y: state.core.disable_keyboard_a11y,
        labels: state.core.aria,
        controller: state.core.controller.clone(),
        set_viewport: scope_set_viewport,
        fit_view: scope_fit_view,
        lock_reaction,
        min_zoom: state.core.limits.min_zoom(),
        max_zoom: state.core.limits.max_zoom(),
    });
}

/// The canvas root's focus ring, painted above every canvas element as the
/// last child of the root (with the top stacking value, so app children in
/// the content layer stay below it). A group focus-visible style keeps it to
/// the keyboard/assistive focus that shows the ring (a pointer press focuses
/// the root without it).
fn root_focus_ring() -> impl IntoElement {
    view()
        .absolute()
        .inset_0()
        .z_index(i32::MAX)
        .pointer_events(PointerEvents::None)
        .accessibility_elements_hidden(true)
        .test_id("flow-root-ring")
        .group_focus_visible(|style| {
            style
                .outline(nsh_core::element::px(crate::components::geom::px(
                    FOCUS_RING_WIDTH,
                )))
                .outline_color(move || theme().ring)
                .outline_offset(nsh_core::element::px(-crate::components::geom::px(
                    FOCUS_RING_WIDTH,
                )))
        })
}

/// The stacking bands of the canvas content, bottom to top. The layer
/// wrappers take these as `zIndex` so the logical tree order can put the
/// regular node band ahead of the container band for Tab (the graph's first
/// node takes focus before a container) while paint and hit testing keep the
/// band order: containers stay under the edges reaching into their children.
///
/// Hit testing reads the same constants (`hit::PaintOrder`), so the pointer
/// order cannot drift from the wrapper order here.
pub(super) const Z_BELOW_EDGES: i32 = 1;
const Z_BELOW_LABELS: i32 = 2;
const Z_BELOW_TYPES: i32 = 3;
pub(super) const Z_CONTAINERS: i32 = 4;
pub(super) const Z_ABOVE_EDGES: i32 = 5;
const Z_ABOVE_LABELS: i32 = 6;
const Z_ABOVE_TYPES: i32 = 7;
pub(super) const Z_NODES: i32 = 8;
const Z_PREVIEW: i32 = 9;
const Z_MARQUEE: i32 = 10;
const Z_ATTRIBUTION: i32 = 11;
const Z_CHILDREN: i32 = 12;

/// Wraps one canvas layer at its paint band. The wrapper still lets the
/// pointer through to its children; its explicit `zIndex` keeps the paint
/// and hit order independent of the tree order Tab follows.
fn paint_layer(z: i32, child: impl IntoElement) -> AnyElement {
    view()
        .absolute()
        .inset_0()
        .z_index(z)
        .pointer_events(PointerEvents::BoxNone)
        .child(child)
        .into_element()
}

/// A flow-space layer: the gesture's live translation around the pan and
/// zoom.
///
/// A background pan moves every layer with it, while a selection box keeps it
/// at zero and moves only the marquee's corners.
fn transformed_layer(state: &State, content: AnyElement) -> impl IntoElement {
    let auto_gesture_x = state.viewport.auto_x.add(&state.viewport.gesture_offset_x);
    let auto_gesture_y = state.viewport.auto_y.add(&state.viewport.gesture_offset_y);
    let pan_x = state.viewport.pan_x;
    let pan_y = state.viewport.pan_y;
    let zoom_display = state.viewport.zoom_display;

    view()
        .absolute()
        .inset_0()
        .origin_top_left()
        // The layer covers the canvas but takes no press itself, so a press
        // reaches the layer below it when no node frame is under the pointer.
        .pointer_events(PointerEvents::BoxNone)
        .bind_translate_x(&auto_gesture_x)
        .bind_translate_y(&auto_gesture_y)
        .child(
            view()
                .absolute()
                .inset_0()
                .origin_top_left()
                .pointer_events(PointerEvents::BoxNone)
                .bind_translate_x(&pan_x)
                .bind_translate_y(&pan_y)
                .bind_scale(&zoom_display)
                .child(content),
        )
}

/// The sub-flow containers.
///
/// A container paints under the edges that reach into its children, so a
/// connection between a regular node and a child stays visible over the
/// container while the regular node still covers it.
fn container_layer(state: &State) -> impl IntoElement {
    let content = view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::BoxNone)
        .child(nodes::node_island(state, nodes::NodeLayer::Containers))
        // A container's resize box belongs to its band: a child node paints
        // over the container's border instead of the border cutting across it.
        .child(overlays::resize_controls(state, true))
        .into_element();

    transformed_layer(state, content)
}

/// The regular nodes and the children of a container, with the overlays that
/// float above them.
fn node_layer(state: &State) -> impl IntoElement {
    let content = view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::BoxNone)
        // One shared focus ring overlay for the focused node, so idle nodes
        // own no ring view or reactive bindings. It paints below the node
        // band so the node frames and their handles stay above the ring.
        .child(overlays::focused_node_ring(state))
        .child(nodes::node_island(state, nodes::NodeLayer::Others))
        // The resize controls sit above the nodes: a press on a corner
        // handle wins over the node box under it, and each control follows
        // the pointer natively.
        .child(overlays::resize_controls(state, false))
        // Edges are painted on the canvas, so their focus stops are
        // invisible views at each painted midpoint: Tab reaches them, Space
        // toggles the edge, and the canvas paints a ring around the focused
        // one.
        .child(edges::focus_stops(state))
        .children(overlays::custom_line(state))
        .into_element();

    transformed_layer(state, content)
}

/// Builds the view: state in setup order, then the root element.
///
/// The registration order matches the reference setup: core signals, viewport
/// state, the shared visibility memo, gesture state, the armed-connection guard, the controller mirror,
/// the selection and focus trackers, the viewport prop mirror, the viewport
/// fold, the canvas scope, the dash animation, the keys, and the diagnostics.
#[expect(
    clippy::too_many_lines,
    reason = "setup order mirrors the reference: one block per state group"
)]
pub(super) fn render(props: NshFlowViewProps, cx: Scope<NshFlowViewEvent>) -> impl IntoElement {
    let (core, initial) = CoreState::init(cx, props);
    let viewport = ViewportState::init(
        initial,
        &core.limits,
        core.props.viewport,
        core.controller.is_some(),
    );

    // The shared visibility derivations: one memo for the node bands over
    // the placed snapshot and the culling rectangle, one for the edge
    // classifications over those plus the edge list, so every paint
    // consumer derives once per input change instead of once per consumer.
    // The rectangle is read inside each computed through the same helper
    // the tracked `visible_rect` uses, so both memos subscribe to exactly
    // the rectangle inputs — and, with culling off, to none of them past
    // the toggle. The two keys stay separate on purpose: the container
    // island never reads the edges, and neither island follows drag
    // state, so neither subscription may arrive through these memos.
    // Drag state and the z-index mode stay out of both keys: the
    // derivations store the classifications consumers combine with their
    // own tracked reads of those.
    let (node_visibility, edge_visibility) = {
        let placed = core.placed;
        let edges = core.edges;
        let only_render_visible = core.only_render_visible;
        let size = core.size;
        let live_viewport = viewport.live_viewport;
        let committed = viewport.viewport;

        let nodes_memo = computed(move || {
            let visible = visible_rect_from(only_render_visible, size, live_viewport, committed);
            domain_placement::derive_node_visibility(&placed.get(), visible)
        });

        let edges_memo = computed(move || {
            let visible = visible_rect_from(only_render_visible, size, live_viewport, committed);
            domain_placement::derive_edge_visibility(&placed.get(), &edges.get(), visible)
        });

        (nodes_memo, edges_memo)
    };

    let gestures = gestures::GestureState::init(&core, &viewport);

    // The live placed generation, built here because its drag input
    // lives on the gesture state: the committed snapshot with the
    // running drag's commit boxes folded in, recomputed once per follow
    // frame for every layer that reads it. At rest it is the committed
    // snapshot itself, so readers see one generation either way. The
    // node islands stay on the committed memo (see `State::live_placed`).
    let live_placed = {
        let committed = core.placed;
        let live_drag = gestures.live_drag;

        computed(move || match live_drag.get() {
            Some(live) => {
                domain_placement::fold_live_boxes(&committed.get(), &live.ids, &live.commits)
            }
            None => committed.get(),
        })
    };

    // The shared routed-edge generation: one routing per edge per input
    // change, however many consumers read it. Its tracked reads are the
    // whole key — live placed generation, edges, hub registry version
    // and connection mode; the view defaults are a mount-frozen value,
    // captured rather than tracked. Built here because it reads the hub
    // and the folded generation, both of which exist by now.
    let routed_edges: Memo<Rc<Vec<Option<domain_placement::RoutedEdge>>>> = {
        let placed = live_placed;
        let edges = core.edges;
        let hub = gestures.hub.clone();
        let defaults = gestures.default_edge_options.clone();
        let connection_rule = core.props.connection_rule;

        computed(move || {
            if let Some(version) = hub.registry().version() {
                let _ = version.get();
            }

            let placed_now = placed.get();
            let mode = listeners::current_connection_mode(connection_rule);

            Rc::new(
                edges
                    .get()
                    .iter()
                    .map(|edge| {
                        domain_placement::route_edge(
                            edge,
                            &placed_now,
                            hub.registry(),
                            defaults.as_ref(),
                            mode,
                        )
                    })
                    .collect(),
            )
        })
    };

    // The edge-label collision placements: one pass over all visible
    // built-in labels and non-hidden placed node boxes, shared by both label
    // bands. Its closure only touches the inputs when the collision prop is
    // set, so the default path adds no subscription and no work.
    let edge_lod_elide = {
        let view = viewport.viewport;

        computed(move || {
            let zoom = view.get().zoom;
            let width =
                crate::components::tokens::number(crate::components::tokens::EDGE_WIDTH, 1.0);

            zoom * width < SUBPIXEL_EDGE_SCREEN_WIDTH
        })
    };

    let label_placements = {
        let placed = live_placed;
        let edges = core.edges;
        let types = core.edge_types;
        let live_drag = gestures.live_drag;
        let visibility = edge_visibility;
        let routed = routed_edges;
        let collision = core.label_collision;
        let lod = edge_lod_elide;
        let selection = core.selection;
        let hovered_edge = core.hovered_edge;
        let focused_edge = gestures.focused_edge;
        let focus_visible = gestures.focus_visible;

        computed(move || {
            collision.get().map(|mode| {
                let live = live_drag.get();
                let live_ids = live.as_ref().map(|drag| drag.ids.as_ref());
                let edges_now = edges.get();
                let visibility_now = visibility.get();
                let types_now = types.get();
                let routed_now = routed.get();
                let placed_now = placed.get();
                let subpixel_elide = lod.get();
                let (selected_edges, hovered, focused) = if subpixel_elide {
                    let hovered = hovered_edge.get();
                    let focused = focused_edge.get();
                    let focus_shown = focus_visible.get();

                    (
                        selection.get().edges,
                        hovered,
                        if focus_shown { focused } else { None },
                    )
                } else {
                    (std::collections::BTreeSet::new(), None, None)
                };

                Rc::from(overlays::compute_label_placements(
                    &edges_now,
                    &visibility_now,
                    &types_now,
                    &routed_now,
                    &placed_now,
                    live_ids,
                    subpixel_elide,
                    &selected_edges,
                    hovered.as_deref(),
                    focused.as_deref(),
                    mode,
                ))
            })
        })
    };

    // The edges-by-id index: first occurrence per id, mirroring
    // `PlacedIndexes` semantics for nodes. Event and commit paths look
    // edges up by id through this instead of scanning the edge list per
    // lookup; paint paths, which already iterate, are untouched.
    let edges_by_source = {
        let edges = core.edges;

        computed(move || {
            let list = edges.get();
            let mut by_source: rustc_hash::FxHashMap<String, Vec<usize>> =
                rustc_hash::FxHashMap::default();

            for (index, edge) in list.iter().enumerate() {
                by_source
                    .entry(edge.source.clone())
                    .or_default()
                    .push(index);
            }

            Rc::new(by_source)
        })
    };

    let edges_focus = {
        let edges = core.edges;

        computed(move || {
            let list = edges
                .get()
                .iter()
                .map(|edge| {
                    let mut focus = edge.clone();
                    focus.selected = false;
                    focus
                })
                .collect::<Vec<_>>();

            Rc::from(list)
        })
    };

    let edges_by_id = {
        let edges = core.edges;

        computed(move || {
            let list = edges.get();
            let mut by_id: rustc_hash::FxHashMap<String, usize> =
                rustc_hash::FxHashMap::with_capacity_and_hasher(
                    list.len(),
                    rustc_hash::FxBuildHasher,
                );

            for (index, edge) in list.iter().enumerate() {
                by_id.entry(edge.id.clone()).or_insert(index);
            }

            Rc::new(by_id)
        })
    };

    // The two paint-z keys (see the `State` field docs): one compute
    // function over the committed snapshot, both tracking selection but
    // keyed by their own elevate prop. `paint_z` feeds the edge canvases;
    // `node_paint_z` feeds the per-node z binding; hit tables read both
    // untracked. The ancestor walks run once per key per input change.
    let paint_z = {
        let placed = core.placed;
        let mode = core.z_index_mode;
        let elevate = core.elevate_edges_on_select;
        let selection = core.selection;

        computed(move || {
            let current = selection.get();
            Rc::new(domain_placement::PaintZ::new(
                &placed.get(),
                mode.get(),
                elevate.get(),
                &current.nodes,
                &current.edges,
            ))
        })
    };
    let node_paint_z = {
        let placed = core.placed;
        let mode = core.z_index_mode;
        let elevate = core.elevate_nodes_on_select;
        let selection = core.selection;

        computed(move || {
            let current = selection.get();
            Rc::new(domain_placement::PaintZ::new(
                &placed.get(),
                mode.get(),
                elevate.get(),
                &current.nodes,
                &current.edges,
            ))
        })
    };

    let lock_reaction = listeners::LockReaction::new(&core, &gestures, &viewport);
    listeners::arm_lock(&core, &lock_reaction);
    provide_context(gestures.hub.clone());
    listeners::mirror(&core, &gestures, &viewport);
    listeners::report_selection(&core, &gestures);
    listeners::clear_on_lock(&core, &lock_reaction);
    listeners::mirror_viewport_prop(&core, &viewport);
    let wiring = listeners::init(&core, &gestures, &viewport);
    let state = State {
        core,
        viewport,
        gestures,
        node_visibility,
        edge_visibility,
        live_placed,
        routed_edges,
        label_placements,
        edges_by_id,
        edges_focus,
        edges_by_source,
        paint_z,
        node_paint_z,
        hit_index: Rc::new(RefCell::new(None)),
        edge_lod_elide,
        wiring,
    };

    provide_scope(&state, lock_reaction.runner());

    nodes::register_changes(&state);
    edges::register_dash(&state);
    edges::register_initial_fit(&state);
    input::register_delete_key(&state);
    input::register_arrows(&state);
    listeners::diagnostics(&state.core);

    let aria = state.core.aria;
    let root_ref = state.gestures.root_ref;
    let gesture_x = state.viewport.gesture_x;
    let gesture_y = state.viewport.gesture_y;
    let auto_gesture_x = state.viewport.auto_x.add(&state.viewport.gesture_offset_x);
    let auto_gesture_y = state.viewport.auto_y.add(&state.viewport.gesture_offset_y);
    let zoom = state.viewport.zoom;
    let pinch_sink = state.viewport.pinch_sink;
    let hovered_edge = state.core.hovered_edge;
    let gesture_cursor = state.gestures.gesture;
    let cursor_interactive = state.core.interactive;
    let cursor_interactive_prop = state.core.interactive_prop;
    let pointer_modifiers = state.gestures.pointer_modifiers;
    let selection_on_drag = state.core.selection_on_drag;
    let selection_key_code = state.core.selection_key_code;
    let elements_selectable = state.core.elements_selectable;

    let mut root = view()
        .flex_1()
        .relative()
        .bg(move || theme().background)
        // The pane background is grab/grabbing, and Pointer while a
        // marquee selection is available or active (the selection key
        // held, selectionOnDrag, or a running box gesture) or an edge is
        // hovered. Only a running primary viewport pan closes the hand;
        // wheel, pinch and right-pan keep Grab, and a lock mid-pan ends
        // through the normal pan-end path.
        .cursor(move || {
            let selection_spec = selection_key_code.get();

            match gesture_cursor.get() {
                gestures::Gesture::Pan { .. } => Cursor::Grabbing,
                gestures::Gesture::Box { .. } => Cursor::Pointer,
                gestures::Gesture::Idle => {
                    let interactive = cursor_interactive.get() && cursor_interactive_prop.get();

                    if (interactive
                        && elements_selectable.get()
                        && (selection_on_drag.get()
                            || super::input::selection_modifier(
                                pointer_modifiers.get(),
                                selection_spec.as_ref(),
                            )))
                        || (interactive && hovered_edge.get().is_some())
                    {
                        Cursor::Pointer
                    } else {
                        Cursor::Grab
                    }
                }
                _ => Cursor::Grab,
            }
        })
        .role(AccessibilityRole::Region)
        .label(move || aria.get().flow)
        .test_id("flow")
        // The root takes the keyboard focus when a gesture starts, so the
        // delete key reaches `on_key_down` without an extra focus step.
        .focusable(true)
        // The root is a group so its focus-visible ring layer below can
        // follow a keyboard focus without an outline painted over content.
        .group()
        .element_ref(&root_ref)
        .pan_values(Some(&gesture_x), Some(&gesture_y))
        // A background drag is a viewport pan, a selection box, or nothing,
        // depending on the selection props; the platform only starts one when
        // the gesture can do something.
        .pan_enabled(input::pan_enabled(&state))
        .pan_activation(pan_activation(
            state.core.pane_drag_threshold.get_untracked(),
        ))
        .on_layout(input::measure_page_origin(&state))
        // Pan events carry no modifiers on this platform: the start press is
        // the stand-in a box selection reads for its multi and selection keys.
        .on_press_down(input::press_down(&state));

    // A native pinch multiplies the bound value, so it must not be bound at
    // all when `zoom_on_pinch` is off. The binding is per platform, read at
    // build time through the shared classifier, so it cannot drift from the
    // cancel-path resync gate.
    if state.core.zoom_on_pinch.get() {
        match pinch_platform(try_os()) {
            PinchPlatform::RustSteps => {}
            PinchPlatform::Sink => {
                root = root.pinch_value(&pinch_sink);
            }
            PinchPlatform::NativeVisual => {
                root = root.pinch_value(&zoom);
            }
        }
    }

    root = root
        .on_pan_start(input::pan_start(&state))
        .on_pan_end(gestures::pan_end(&state))
        .on_wheel(input::wheel(&state))
        .on_mouse_enter(input::pane_mouse_enter(&state))
        .on_mouse_leave(input::pane_mouse_leave(&state))
        .on_mouse_move(input::pane_mouse_move(&state))
        .on_mouse_up(input::right_button_up(&state))
        // A non-primary click arrives after its mouse up; the context menu
        // and back navigation keep priority upstream, so this only reports
        // what they did not take.
        .on_aux_click(input::aux_click(&state))
        // A pinch step applies one clamped zoom around the pointer; a
        // stepped gesture ends from the committed viewport, while a
        // native-visual gesture without per-step events settles from its
        // start and the gesture's cumulative factor, keeping the pan.
        .on_pinch(edges::pinch(&state))
        .on_pinch_start(edges::pinch_start(&state))
        .on_pinch_end(edges::pinch_end(&state))
        .on_press(input::pane_press(&state))
        .on_context_menu(overlays::context_menu(&state));

    root = root.child(overlays::background_grid(
        &state,
        auto_gesture_x,
        auto_gesture_y,
    ));

    // The paint order is the stacking contract, bottom to top: the grid,
    // the regular edges, their labels, the sub-flow containers, the edges
    // that reach into a container's children (over the container, under the
    // regular nodes), their labels, the regular nodes and children, and the
    // floating overlays. Both edge canvases paint the whole live transform
    // themselves, so the animator's viewport writes repaint them during a
    // native pan instead of leaving a frozen raster. Every layer after the
    // grid lives in one BoxNone content wrapper carrying `Cursor::Default`:
    // the wrapper takes no hits itself (background presses still reach the
    // root) while stopping the root's grab/grabbing from inheriting into
    // cursor-less descendants.
    let content = view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::BoxNone)
        .cursor(Cursor::Default)
        // Tree order is the Tab order: the regular nodes (the graph's first
        // band) come before the sub-flow containers. Every layer's paint and
        // hit band stays fixed by `paint_layer`'s z-index, so moving the
        // container layer later in the tree changes only the walk order.
        .child(paint_layer(
            Z_BELOW_EDGES,
            canvas(edges::edge_paint_canvas(&state, EdgeLayer::BelowNodes))
                .absolute()
                .inset_0()
                .on_layout(edges::paint_layout(&state))
                .pointer_events(PointerEvents::None),
        ))
        .child(paint_layer(
            Z_BELOW_LABELS,
            overlays::edge_labels(&state, EdgeLayer::BelowNodes),
        ))
        .child(paint_layer(
            Z_BELOW_TYPES,
            edges::custom_types(&state, EdgeLayer::BelowNodes),
        ))
        .child(paint_layer(Z_NODES, node_layer(&state)))
        .child(paint_layer(Z_CONTAINERS, container_layer(&state)))
        .child(paint_layer(
            Z_ABOVE_EDGES,
            canvas(edges::edge_paint_canvas(&state, EdgeLayer::AboveNodes))
                .absolute()
                .inset_0()
                .pointer_events(PointerEvents::None),
        ))
        .child(paint_layer(
            Z_ABOVE_LABELS,
            overlays::edge_labels(&state, EdgeLayer::AboveNodes),
        ))
        .child(paint_layer(
            Z_ABOVE_TYPES,
            edges::custom_types(&state, EdgeLayer::AboveNodes),
        ))
        // The in-progress connection paints above every node: a preview that slid
        // under a container or a node would stop short of the pointer and hide
        // where the drop lands.
        .child(paint_layer(
            Z_PREVIEW,
            canvas(edges::paint_preview(&state))
                .absolute()
                .inset_0()
                .pointer_events(PointerEvents::None),
        ))
        // The marquee paints at the root, in screen points, so no zoom or
        // canvas transform can cut it short of the pointer.
        .child(paint_layer(Z_MARQUEE, overlays::marquee_canvas(&state)))
        .child(paint_layer(Z_ATTRIBUTION, overlays::attribution(&state)))
        .child(paint_layer(Z_CHILDREN, state.core.props.children));

    // The canvas root's focus ring is the topmost layer: the grid, edges,
    // nodes, overlays and app children all paint below it.
    root.child(content).child(root_focus_ring())
}
