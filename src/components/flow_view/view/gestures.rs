//! The gesture, drag and connection state of the flow view.
//!
//! This module owns the values the gestures share: the root pan offset, the
//! selection box, the keyboard focus, the auto-pan loop, the node drag set
//! and the connection hub. It also resolves a finished gesture: the root pan
//! end and the node drag end both fold the auto-pan offset into the committed
//! viewport here.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use nsh_core::keymap::Modifiers;
use nsh_core::prelude::*;
use nsh_core::{TouchEvent, TouchPhase};

use crate::bridge::{
    ConnectionLineKind, ConnectionLineRender, ConnectionLineStyle, DefaultEdgeOptions, Extent,
    MoveEvent, NodeDragEvent, NodeRender, PaneEvent,
};
use crate::components::connect::{ActiveConnection, ConnectionContext};
use crate::components::geom::px;
use crate::core::select::{SelectionMode as CoreSelectionMode, nodes_in_box, rect_from_points};
use crate::core::viewport::{Point, Viewport, auto_pan_movement, constrain_viewport};

use super::super::drag::{
    drag_commits, drag_offset, live_drag_offset, payload_position, reset_drag,
};
use super::super::emit::{deferred, deferred_scope};
use super::super::placement::{NodeIndex, NodeOffsets};
use super::super::selection::{apply_selection, box_selection, render_core_nodes};
use super::super::{
    AutoPanFold, AutoPanStart, BoxGesture, DEFAULT_RECONNECT_RADIUS, DragItem, DragState,
    NshFlowViewEvent, input_allowed,
};

/// The position change that counts as the extent clamping an axis, rather
/// than rounding noise from the two offset computations.
const EXTENT_AXIS_EPSILON: f64 = 1e-9;
use super::{CoreState, State};

/// A manual secondary-button pan.
///
/// There is no mouse capture, so the platform reports moves only while the
/// pointer stays over the canvas: the pan stops at its edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct RightPan {
    /// The pointer's canvas-local screen point where tracking began.
    pub(super) start: Point,

    /// The viewport at that point, so the content stays under the cursor.
    pub(super) viewport: Viewport,

    /// The press's flow point, for the deferred context menu.
    pub(super) flow: Point,

    /// A move reported since the press; the menu must not open.
    pub(super) tracking: bool,

    /// The pointer passed the pane drag threshold.
    pub(super) moved: bool,

    /// `MoveStart` was emitted.
    pub(super) started: bool,
}

/// The gesture, drag and connection state.
///
/// Built once during setup by [`GestureState::init`]; the builders read it
/// through [`State`].
#[derive(Clone)]
pub(super) struct GestureState {
    /// Ends the pan's per-frame follow loop when a newer pan starts.
    pub(super) pan_generation: Rc<Cell<u64>>,
    /// The root's pan gesture offset, live while a background pan runs.
    pub(super) gesture_x: AnimatedValue,
    pub(super) gesture_y: AnimatedValue,
    /// Gates the root offset: 1 for a pan, 0 for a selection box.
    pub(super) gesture_gate: AnimatedValue,
    /// The gated root offset both layers follow.
    pub(super) gesture_offset_x: AnimatedNode,
    pub(super) gesture_offset_y: AnimatedNode,

    /// The selection marquee's start in flow coordinates, and the running box, if any.
    pub(super) box_start_x: AnimatedValue,
    pub(super) box_start_y: AnimatedValue,
    pub(super) box_gesture: Signal<Option<BoxGesture>>,
    /// The pointer the last box mouse move reported, in canvas-local screen
    /// points. The marquee paints its free corner here, so it follows the
    /// cursor even while the auto-pan moves the content.
    pub(super) box_pointer: Signal<Option<Point>>,
    /// The running box's press-time selection (nodes and edges), its live
    /// multi mode, and the set the last preview wrote.
    pub(super) box_base: Stored<BTreeSet<String>>,
    pub(super) box_base_edges: Stored<BTreeSet<String>>,
    pub(super) box_multi: Stored<bool>,
    pub(super) box_preview: Stored<BTreeSet<String>>,
    /// The manual secondary-button pan, whether a right press on a node or
    /// edge claimed the gesture, and the deferred menu's generation.
    pub(super) right_pan: Stored<Option<RightPan>>,
    pub(super) right_blocked: Stored<bool>,
    pub(super) right_consumed: Stored<bool>,
    pub(super) right_menu_generation: Stored<u64>,
    /// Whether a pan or pinch announced its start.
    pub(super) pan_open: Stored<bool>,
    pub(super) pinch_open: Stored<bool>,

    /// The root's element ref, for focus and page-origin measurement.
    pub(super) root_ref: ElementRef,
    /// The root's page origin, measured once laid out.
    pub(super) page_origin: Stored<Point>,
    /// The modifiers held when the last press went down, and whether that press held a multi modifier.
    pub(super) press_modifiers: Stored<Modifiers>,
    pub(super) press_multi: Stored<bool>,
    /// The node a pointer press just focused.
    pub(super) pointer_focus: Stored<Option<String>>,
    /// A deletion announced itself; the selection clear must stay quiet.
    pub(super) deletion_announced: Stored<bool>,
    /// The node or edge the keyboard last focused.
    pub(super) focused_node: Signal<Option<String>>,
    pub(super) focused_edge: Signal<Option<String>>,
    /// The mounted nodes' focus refs, by id.
    pub(super) node_refs: Rc<RefCell<BTreeMap<String, ElementRef>>>,
    /// The selection last reported through `SelectionChange`.
    pub(super) last_selection: Stored<(BTreeSet<String>, BTreeSet<String>)>,

    /// The gesture's auto-pan offset, and the total a finished gesture folds in.
    pub(super) auto_x: AnimatedValue,
    pub(super) auto_y: AnimatedValue,
    pub(super) auto_total: Stored<Point>,
    /// The same accumulated auto-pan as a signal, so the marquee and its
    /// selection preview read the identical value. It is written next to
    /// `auto_total` in the auto-pan tick, reset in `listeners::fold_auto_pan`
    /// and cleared by `clear_box`; keep the three in sync.
    pub(super) auto_shift: Signal<Point>,
    /// The connection gesture's live pointer in flow coordinates.
    pub(super) live_pointer: Signal<Option<Point>>,
    /// The late-bound viewport fold a finished gesture applies.
    pub(super) auto_pan_fold: AutoPanFold,
    /// Starts a gesture's tracking loop; ends the loop, the next start bumps the generation.
    pub(super) start_auto_pan: Rc<dyn Fn(AutoPanStart)>,
    pub(super) stop_auto_pan: Rc<dyn Fn()>,

    /// The node drag's screen-point offset.
    pub(super) drag_x: AnimatedValue,
    pub(super) drag_y: AnimatedValue,
    /// The snapped live drag offset in flow points the node frames follow
    /// when `live_gestures` is on; zero otherwise.
    pub(super) drag_live_x: AnimatedValue,
    pub(super) drag_live_y: AnimatedValue,
    /// The running node drag, if any, and whether one is running.
    pub(super) drag_state: Signal<Option<DragState>>,
    pub(super) dragging: Stored<bool>,
    /// The per-node drag gates: 1 for carried nodes, 0 for the rest.
    pub(super) gates: Stored<BTreeMap<String, AnimatedValue>>,
    /// The running drag's flow offset and carried ids, mirrored once per
    /// frame for the layers that paint around the nodes.
    pub(super) live_drag: Signal<Option<LiveDrag>>,
    /// Ends a stale follow loop when a new drag starts.
    pub(super) live_generation: Rc<Cell<u64>>,
    /// The owner the follow loop runs under.
    pub(super) follow_owner: Owner,

    /// The connection gesture's screen-space offset, and the running gesture, if any.
    pub(super) conn_x: AnimatedValue,
    pub(super) conn_y: AnimatedValue,
    pub(super) connection_state: Signal<Option<ActiveConnection>>,

    /// How the in-progress connection line is drawn.
    pub(super) connection_line_kind: ConnectionLineKind,
    /// The defaults every edge falls back to.
    pub(super) default_edge_options: Option<DefaultEdgeOptions>,
    /// The ink for markers without their own color.
    pub(super) default_marker_color: Option<String>,
    /// The in-progress line's ink, width and dash pattern.
    pub(super) connection_line_style: Option<ConnectionLineStyle>,
    /// An app renderer for the in-progress connection line layer.
    pub(super) connection_line_component: Option<Renderer<ConnectionLineRender>>,
    /// Tailwind classes for the custom connection line's container.
    pub(super) connection_line_container_class: Option<SharedString>,

    /// Whether selected edges' endpoints may reconnect, and the hit radius around a reconnect endpoint in points.
    pub(super) edges_reconnectable: bool,
    pub(super) reconnect_radius: f64,

    /// The shared connection hub the handles resolve through.
    pub(super) hub: ConnectionContext,
}

/// The auto-pan movement left after the dragged reference's extent clamp.
///
/// An axis the reference cannot move on is dropped, so the view does not run
/// away from a pinned node; the free axis keeps panning. The tolerance scales
/// with the coordinate, since a large flow point's rounding is not a clamp.
fn extent_limited_movement(movement: Point, raw: Point, clamped: Point) -> Point {
    let free =
        |raw: f64, clamped: f64| (clamped - raw).abs() <= EXTENT_AXIS_EPSILON * raw.abs().max(1.0);

    Point {
        x: if free(raw.x, clamped.x) {
            movement.x
        } else {
            0.0
        },
        y: if free(raw.y, clamped.y) {
            movement.y
        } else {
            0.0
        },
    }
}

/// Whether a finished follow loop still owns the live viewport it would clear.
fn owns_live_viewport(current: u64, generation: u64) -> bool {
    current == generation
}

impl GestureState {
    /// Creates the gesture state and the connection hub, in setup order.
    #[expect(
        clippy::too_many_lines,
        reason = "setup order mirrors the reference: one block per signal group"
    )]
    pub(super) fn init(core: &CoreState) -> Self {
        // The root's pan gesture offset. It moves the layers live while a
        // background pan runs and stays at zero while a selection box is drawn;
        // the viewport takes the offset when the gesture commits. Binding it,
        // rather than the viewport, lets one gesture mean either a pan or a box.
        let pan_generation = Rc::new(Cell::new(0_u64));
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
        let box_pointer = signal(None::<Point>);
        // The box's press-time selection and live mode, so a modifier that
        // changes mid-box previews and commits the same set.
        let box_base = stored(BTreeSet::<String>::new());
        let box_base_edges = stored(BTreeSet::<String>::new());
        let box_multi = stored(false);
        let box_preview = stored(BTreeSet::<String>::new());
        // The secondary-button pan: its press, whether a hit node or edge
        // claimed it, and the generation of the menu it deferred.
        let right_pan = stored(Option::<RightPan>::None);
        let right_blocked = stored(false);
        let right_consumed = stored(false);
        let right_menu_generation = stored(0_u64);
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

        // Keyboard focus: the node or the edge the keyboard and assistive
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
        let auto_shift = signal(Point::default());
        let auto_generation = Rc::new(Cell::new(0_u64));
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
        // Starts the gesture's tracking loop: one tick per display frame
        // reads the platform's live translation, resolves the pointer and
        // pans the view when it enters the edge band. A later gesture bumps
        // the generation, so the old loop ends without touching the new
        // gesture's offset.
        let drag_state = signal(None::<DragState>);
        let start_auto_pan: Rc<dyn Fn(AutoPanStart)> = {
            let loop_size = core.size;
            let loop_viewport = core.viewport;
            let loop_extent = core.translate_extent;
            let loop_speed = core.auto_pan_speed;
            let loop_tracking = core.live_tracking;
            let loop_drag_state = drag_state;
            let loop_placed = core.placed;
            let loop_nodes = core.nodes;
            let loop_snap = core.props.snap_to_grid;
            let loop_grid = core.props.snap_grid;
            let loop_node_extent = core.props.node_extent;
            let auto_generation_start = Rc::clone(&auto_generation);

            Rc::new(move |start| {
                if !loop_tracking.get_untracked() || (!start.pan && start.connection.is_none()) {
                    return;
                }

                let speed = loop_speed
                    .get_untracked()
                    .unwrap_or(super::super::DEFAULT_AUTO_PAN_SPEED)
                    .max(0.0);
                let generation = auto_generation_start.get().wrapping_add(1);
                auto_generation_start.set(generation);
                let generation_loop = Rc::clone(&auto_generation_start);

                loop_owner.run(move || {
                    spawn(async move {
                        let mut previous = nsh_core::time::Instant::now();

                        loop {
                            let now = next_frame().await;
                            // One tick per display frame, scaled back to the
                            // 60 Hz the auto-pan speed is expressed in.
                            let frame_scale =
                                (now.saturating_duration_since(previous).as_secs_f64() * 60.0)
                                    .clamp(0.0, 4.0);
                            previous = now;

                            if generation_loop.get() != generation {
                                break;
                            }

                            let value_x = f64::from(start.value_x.value().await);
                            let value_y = f64::from(start.value_y.value().await);

                            // A gesture that ended while the values were read
                            // must not write its offset.
                            if generation_loop.get() != generation {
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
                            let mut movement = Point {
                                x: movement.x * frame_scale,
                                y: movement.y * frame_scale,
                            };

                            // A dragged reference already pinned at its extent
                            // cannot move further on that axis: panning would
                            // only leave it behind. The free axis keeps
                            // panning, so a node pinned in x still follows y.
                            if let Some(drag) = loop_drag_state.get_untracked() {
                                let zoom_now = loop_viewport.get_untracked().zoom;
                                let screen = Point {
                                    x: value_x - total.x,
                                    y: value_y - total.y,
                                };
                                let snap = loop_snap.get_untracked();
                                let grid = loop_grid.get_untracked();
                                let extent =
                                    loop_node_extent.get_untracked().and_then(Extent::rect);
                                let raw = drag_offset(&drag.items, screen, zoom_now, snap, grid);
                                let clamped = live_drag_offset(
                                    &drag.items,
                                    &loop_placed.get_untracked(),
                                    &loop_nodes.get_untracked(),
                                    screen,
                                    zoom_now,
                                    snap,
                                    grid,
                                    extent,
                                );

                                movement = extent_limited_movement(movement, raw, clamped);
                            }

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
                                auto_shift.set(next);
                                auto_x.set(px(next.x));
                                auto_y.set(px(next.y));
                            }
                        }
                    });
                });
            })
        };

        // Ends the gesture's loop; the next start bumps the generation.
        let stop_auto_pan: Rc<dyn Fn()> = Rc::new(move || {
            auto_generation.set(auto_generation.get().wrapping_add(1));
        });
        {
            // The loop runs under the component's owner, but a task that already
            // awaits its timer would still tick once: the bump ends it for good.
            let stop = Rc::clone(&stop_auto_pan);
            cleanup(move || stop());
        }

        let drag_x = animated_value(0.0);
        let drag_y = animated_value(0.0);
        // The snapped flow offset the node frames follow while a live drag
        // runs; the raw values above stay what the platform writes.
        let drag_live_x = animated_value(0.0);
        let drag_live_y = animated_value(0.0);
        let dragging = stored(false);
        let gates = stored(BTreeMap::<String, AnimatedValue>::new());
        let live_drag = signal(None::<LiveDrag>);
        let live_generation = Rc::new(Cell::new(0_u64));
        let follow_owner = Owner::current();
        {
            // Like the auto-pan loop above: a task already awaiting its frame
            // survives disposal, so an unmount bumps the generation to end it.
            let stop = Rc::clone(&live_generation);
            cleanup(move || stop.set(stop.get().wrapping_add(1)));
        }

        // The connection gesture's screen-space offset, shared by every handle
        // and reconnect endpoint. Dividing it by the zoom gives the flow-space
        // offset the line and its end dot follow.
        let conn_x = animated_value(0.0);
        let conn_y = animated_value(0.0);
        let connection_state = signal(None::<ActiveConnection>);
        let connection_line_kind = core.props.connection_line_kind.get();
        let default_edge_options = core.props.default_edge_options.get();
        let default_marker_color = core.props.default_marker_color.get();
        let connection_line_style = core.props.connection_line_style.get();
        let connection_line_component = core.props.connection_line_component.get();
        let connection_line_container_class = core
            .props
            .connection_line_container_class
            .get()
            .map(SharedString::from);
        let edges_reconnectable = core.props.edges_reconnectable.get();
        let reconnect_radius = core
            .props
            .reconnect_radius
            .get()
            .unwrap_or(DEFAULT_RECONNECT_RADIUS);
        let hub = super::listeners::build_hub(
            core,
            conn_x,
            conn_y,
            connection_state,
            page_origin,
            &start_auto_pan,
            &auto_pan_fold,
        );
        Self {
            pan_generation,
            gesture_x,
            gesture_y,
            gesture_gate,
            gesture_offset_x,
            gesture_offset_y,
            box_start_x,
            box_start_y,
            box_gesture,
            box_pointer,
            box_base,
            box_base_edges,
            box_multi,
            box_preview,
            right_pan,
            right_blocked,
            right_consumed,
            right_menu_generation,
            pan_open,
            pinch_open,
            root_ref,
            page_origin,
            press_modifiers,
            press_multi,
            pointer_focus,
            deletion_announced,
            focused_node,
            focused_edge,
            node_refs,
            last_selection,
            auto_x,
            auto_y,
            auto_total,
            auto_shift,
            live_pointer,
            auto_pan_fold,
            start_auto_pan,
            stop_auto_pan,
            drag_x,
            drag_y,
            drag_live_x,
            drag_live_y,
            drag_state,
            dragging,
            gates,
            live_drag,
            live_generation,
            follow_owner,
            conn_x,
            conn_y,
            connection_state,
            connection_line_kind,
            default_edge_options,
            default_marker_color,
            connection_line_style,
            connection_line_component,
            connection_line_container_class,
            edges_reconnectable,
            reconnect_radius,
            hub,
        }
    }
}

/// Clears the running box and its preview state.
fn clear_box(state: &State) {
    state.gestures.box_gesture.set(None);
    state.gestures.box_pointer.set(None);
    state.gestures.box_base.replace(BTreeSet::new());
    state.gestures.box_base_edges.replace(BTreeSet::new());
    state.gestures.box_multi.replace(false);
    state.gestures.box_preview.replace(BTreeSet::new());
    state.gestures.gesture_x.set(0.0);
    state.gestures.gesture_y.set(0.0);
    state.gestures.gesture_gate.set(1.0);
}

/// The root pan end: commits a background pan or a selection box.
///
/// Only a gesture this view claimed owns the auto-pan offset: a handle's
/// connection gesture ends on its own view.
#[expect(clippy::too_many_lines, reason = "one closure per pan event kind")]
pub(super) fn pan_end(state: &State) -> impl Fn(&PanEvent) + 'static {
    let state = state.clone();

    move |event: &PanEvent| {
        let started = state.gestures.pan_open.replace(false);
        // End the per-frame follow loop; the commit below is the last word.
        state
            .gestures
            .pan_generation
            .set(state.gestures.pan_generation.get().wrapping_add(1));
        state.core.live_viewport.set(None);
        let had_box = state.gestures.box_gesture.get_untracked().is_some();
        let base = state.gestures.box_base.with(|base| base.clone());
        let base_edges = state.gestures.box_base_edges.with(|edges| edges.clone());

        // Only a gesture this view claimed owns the auto-pan offset: a
        // handle's connection gesture ends on its own view.
        let auto_offset = if started || had_box {
            (state.wiring.end_auto_pan)()
        } else {
            Point::default()
        };

        if !input_allowed(state.core.interactive, state.core.interactive_prop) {
            batch(|| clear_box(&state));

            if had_box {
                let point = Point {
                    x: f64::from(event.origin.x.0)
                        - state.gestures.page_origin.with(|origin| origin.x),
                    y: f64::from(event.origin.y.0)
                        - state.gestures.page_origin.with(|origin| origin.y),
                };
                let flow = state.core.viewport.get_untracked().screen_to_flow(point);
                deferred_scope(
                    state.core.cx,
                    NshFlowViewEvent::SelectionEnd(PaneEvent { position: flow }),
                );

                // The preview may have written a selection before the lock;
                // a gesture that did not commit leaves the press-time one.
                apply_selection(
                    state.core.controller.as_ref(),
                    state.core.nodes,
                    state.core.edges,
                    state.core.selected_ids,
                    base,
                    &base_edges,
                );
            }

            // The pan announced its start before the lock landed, so it
            // still reports its end at the viewport it reached.
            if started {
                state.core.cx.emit(NshFlowViewEvent::MoveEnd(MoveEvent {
                    viewport: state.core.viewport.get_untracked(),
                }));
            }
            return;
        }

        if let Some(boxed) = state.gestures.box_gesture.get_untracked() {
            let zoom = state.core.viewport.get_untracked().zoom;
            let scale = if zoom > 0.0 { zoom } else { 1.0 };
            let end = Point {
                x: boxed.start.x
                    + (f64::from(event.value_x.unwrap_or(0.0)) - auto_offset.x) / scale,
                y: boxed.start.y
                    + (f64::from(event.value_y.unwrap_or(0.0)) - auto_offset.y) / scale,
            };
            let multi = state.gestures.box_multi.with(|multi| *multi);

            batch(|| clear_box(&state));

            deferred_scope(
                state.core.cx,
                NshFlowViewEvent::SelectionEnd(PaneEvent { position: end }),
            );

            if event.cancelled {
                // The box did not commit: restore the selection its preview
                // replaced.
                apply_selection(
                    state.core.controller.as_ref(),
                    state.core.nodes,
                    state.core.edges,
                    state.core.selected_ids,
                    base,
                    &base_edges,
                );
                return;
            }

            let rect = rect_from_points(boxed.start, end);
            let core = render_core_nodes(
                &state.core.placed.get_untracked(),
                state.core.elements_selectable.get_untracked(),
            );
            let mode: CoreSelectionMode = state.core.selection_mode.get_untracked().into();
            let covered: BTreeSet<String> = nodes_in_box(&core, rect, Point::default(), mode)
                .into_iter()
                .map(|node| node.id.clone())
                .collect();
            let next_nodes = box_selection(&base, covered, multi);

            apply_selection(
                state.core.controller.as_ref(),
                state.core.nodes,
                state.core.edges,
                state.core.selected_ids,
                next_nodes,
                &BTreeSet::new(),
            );
            return;
        }

        if !state.core.pan_on_drag.get_untracked() {
            state.gestures.gesture_x.set(0.0);
            state.gestures.gesture_y.set(0.0);
            state.gestures.gesture_gate.set(1.0);
            return;
        }

        // A gesture that began while the canvas was locked never announced
        // a start, so it reports nothing, not even an end.
        if !started {
            state.gestures.gesture_x.set(0.0);
            state.gestures.gesture_y.set(0.0);
            state.gestures.gesture_gate.set(1.0);
            return;
        }

        let current = state.core.viewport.get_untracked();
        let offset_x = f64::from(event.value_x.unwrap_or(0.0));
        let offset_y = f64::from(event.value_y.unwrap_or(0.0));
        let final_viewport = (state.wiring.apply)(Viewport {
            x: current.x + offset_x,
            y: current.y + offset_y,
            zoom: current.zoom,
        });

        // The viewport holds the gesture's translation now; the bound
        // values return to zero for the next gesture.
        state.gestures.gesture_x.set(0.0);
        state.gestures.gesture_y.set(0.0);
        state.gestures.gesture_gate.set(1.0);

        let event = MoveEvent {
            viewport: final_viewport,
        };
        state.core.cx.emit(NshFlowViewEvent::Move(event.clone()));
        state.core.cx.emit(NshFlowViewEvent::MoveEnd(event));
    }
}

/// The node drag end: commits the dragged boxes and reports the stop.
///
/// The end may reach a frame other than the pressed one; whichever arrives
/// first settles the gesture, and the next finds no state. The drag
/// announced its start, so every way it ends reports the matching stop with
/// the positions the nodes hold now.
#[expect(clippy::too_many_lines, reason = "one closure per drag end path")]
pub(super) fn node_drag_end(state: &State, pressed: String) -> impl Fn(&PanEvent) + 'static {
    let end_nodes = state.core.nodes;
    let end_placement = state.core.placed;
    let end_origin = state.core.node_origin;
    let end_state = state.gestures.drag_state;
    let end_selection = state.core.selected_ids;
    let end_dragging = state.gestures.dragging;
    let end_gates = state.gestures.gates;
    let end_viewport = state.core.viewport;
    let end_snap_to_grid = state.core.props.snap_to_grid;
    let end_snap_grid = state.core.props.snap_grid;
    let end_extent = state.core.props.node_extent;
    let end_controller = state.core.controller.clone();
    let end_drag_x = state.gestures.drag_x;
    let end_drag_y = state.gestures.drag_y;
    let end_drag_live_x = state.gestures.drag_live_x;
    let end_drag_live_y = state.gestures.drag_live_y;
    let end_live = state.gestures.live_drag;
    let end_auto = Rc::clone(&state.wiring.end_auto_pan);
    let interactive = state.core.interactive;
    let interactive_prop = state.core.interactive_prop;

    // The drag announced its start, so every way it ends reports the matching
    // stop with the positions the nodes hold now.
    let stop_pressed = pressed;
    let stop_nodes = state.core.nodes;
    let stop_selection = state.core.selected_ids;
    let stop_cx = state.core.cx;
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

        stop_cx.emit(NshFlowViewEvent::NodeDragStop(NodeDragEvent {
            node,
            nodes: payload_nodes.clone(),
        }));

        if payload_nodes.len() > 1 {
            let drag_event = crate::bridge::SelectionDragEvent {
                nodes: payload_nodes.clone(),
            };
            let stop_event = crate::bridge::SelectionDragEvent {
                nodes: payload_nodes,
            };
            super::super::emit::deferred_scope_seq(
                stop_cx,
                vec![
                    NshFlowViewEvent::SelectionDrag(drag_event),
                    NshFlowViewEvent::SelectionDragStop(stop_event),
                ],
            );
        }
    };

    move |event: &PanEvent| {
        let Some(dragged) = end_state.get_untracked() else {
            batch(|| {
                end_drag_x.set(0.0);
                end_drag_y.set(0.0);
                end_drag_live_x.set(0.0);
                end_drag_live_y.set(0.0);
                end_live.set(None);
            });
            return;
        };

        // The follow offset ends with the gesture; the commit below takes
        // over in the same turn, so the edges never paint at the old box.
        end_live.set(None);

        // The end may reach a frame other than the pressed one; whichever
        // arrives first settles the gesture, and the next finds no state.
        let auto_offset = end_auto();

        // A lock that lands mid-drag stops the gesture where it is, but the
        // started drag still reports its stop.
        if !input_allowed(interactive, interactive_prop) {
            reset_drag(
                end_drag_x,
                end_drag_y,
                end_drag_live_x,
                end_drag_live_y,
                end_state,
                end_gates,
                end_dragging,
            );
            super::super::refresh_nodes(end_controller.as_ref(), end_nodes, end_selection);
            emit_stop(&dragged.items);
            return;
        }

        if event.cancelled {
            reset_drag(
                end_drag_x,
                end_drag_y,
                end_drag_live_x,
                end_drag_live_y,
                end_state,
                end_gates,
                end_dragging,
            );
            super::super::refresh_nodes(end_controller.as_ref(), end_nodes, end_selection);
            // A cancelled drag still reports its stop: the gesture started.
            emit_stop(&dragged.items);
            return;
        }

        let zoom = end_viewport.get_untracked().zoom;
        // Both axes are bound, so the platform reports their final values; an
        // absent one keeps the gesture's start.
        let screen_x = event.value_x.map_or(0.0, f64::from) - auto_offset.x;
        let screen_y = event.value_y.map_or(0.0, f64::from) - auto_offset.y;

        let end_placed = end_placement.get_untracked();
        let commits = drag_commits(
            &dragged.items,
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

        super::super::commit_boxes(
            end_controller.as_ref(),
            end_nodes,
            &commits,
            &end_placed,
            end_origin,
        );

        reset_drag(
            end_drag_x,
            end_drag_y,
            end_drag_live_x,
            end_drag_live_y,
            end_state,
            end_gates,
            end_dragging,
        );
        super::super::refresh_nodes(end_controller.as_ref(), end_nodes, end_selection);

        emit_stop(&dragged.items);
    }
}

/// What a live sample belongs to.
#[derive(Debug, Clone, Copy)]
pub(super) enum LiveSource {
    /// A node drag.
    Node,
    /// The canvas: a pane pan or a selection box.
    Pane,
}

/// Reports each recognized move of a canvas or node gesture when
/// `live_gestures` is on.
///
/// Raw touches are observed without claiming them, so the native pan stays
/// the only owner. The press anchors the mapping; only moves report. A node
/// drag or a selection box moves the point with the pointer; a pane pan keeps
/// the grabbed point, since the content follows the pointer. Auto-pan during
/// it folds in only at the gesture's end.
pub(super) fn live_touch_handler(
    state: &State,
    source: LiveSource,
) -> impl Fn(&TouchEvent) + 'static {
    let state = state.clone();
    // The finger the gesture is about, and the flow point, page point and
    // zoom where it went down.
    let start: Cell<Option<(u32, Point, Point, f64)>> = Cell::new(None);

    move |event: &TouchEvent| {
        if !super::super::input_allowed(state.core.interactive, state.core.interactive_prop) {
            return;
        }

        if matches!(event.phase, TouchPhase::End | TouchPhase::Cancel) {
            // Only the tracked finger's lift ends the mapping: another
            // finger leaving mid-gesture must not stop the samples.
            let tracked = start.get().map(|(id, ..)| id);
            let ended = event
                .points
                .iter()
                .any(|point| point.changed && Some(point.id) == tracked);

            if tracked.is_none() || ended {
                start.set(None);
            }

            return;
        }

        if !matches!(event.phase, TouchPhase::Start | TouchPhase::Move) {
            return;
        }

        let Some(pointer) = event
            .points
            .iter()
            .find(|point| point.changed && start.get().is_none_or(|(id, ..)| point.id == id))
        else {
            return;
        };

        let viewport = state.core.viewport.get_untracked();
        if !viewport.zoom.is_finite() || viewport.zoom <= 0.0 {
            return;
        }

        let zoom = viewport.zoom;
        let page = Point {
            x: f64::from(pointer.page.x.0),
            y: f64::from(pointer.page.y.0),
        };

        // A malformed sample must not poison the mapping every later move
        // derives from.
        if !page.x.is_finite() || !page.y.is_finite() {
            return;
        }

        if event.phase == TouchPhase::Start {
            let page_origin = state.gestures.page_origin.with(|origin| *origin);
            let flow = viewport.screen_to_flow(Point {
                x: page.x - page_origin.x,
                y: page.y - page_origin.y,
            });

            start.set(Some((pointer.id, flow, page, zoom)));
            return;
        }

        let Some((id, start_flow, start_page, start_zoom)) = start.get() else {
            return;
        };

        if pointer.id != id {
            return;
        }

        // The gesture is only classifiable once the platform recognized it:
        // a node drag when drag_state is set, a pane pan or box otherwise.
        let dragging = state.gestures.drag_state.get_untracked().is_some();
        let in_box = state.gestures.box_gesture.get_untracked().is_some();
        let panning = state.gestures.pan_open.with(|open| *open) || in_box;
        match source {
            LiveSource::Node if !dragging => return,
            LiveSource::Pane if dragging || !panning => return,
            _ => {}
        }

        let moved = Point {
            x: start_flow.x + (page.x - start_page.x) / start_zoom,
            y: start_flow.y + (page.y - start_page.y) / start_zoom,
        };
        let point = if dragging || in_box {
            moved
        } else {
            start_flow
        };
        let delta = Point {
            x: (page.x - start_page.x) / start_zoom,
            y: (page.y - start_page.y) / start_zoom,
        };

        // A pane pan moves the picture natively. The display-frame loop can
        // stall while the platform runs its drag tracking, so mirror the
        // reached viewport here as well: the canvas paint reads it to repaint
        // at the live position, and the host hears its moves.
        if !dragging && !in_box {
            let next = Viewport {
                x: viewport.x + (page.x - start_page.x),
                y: viewport.y + (page.y - start_page.y),
                zoom,
            };

            if state
                .core
                .live_viewport
                .with(|previous| previous.as_ref() != Some(&next))
            {
                state.core.live_viewport.set(Some(next));
                deferred(
                    &state.core.emit,
                    NshFlowViewEvent::Move(MoveEvent { viewport: next }),
                );
            }
        }

        deferred(
            &state.core.emit,
            NshFlowViewEvent::LiveGesture(crate::bridge::LiveGestureEvent { point, delta }),
        );
    }
}

/// A running node drag as the layers around it follow it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LiveDrag {
    /// The ids the drag carries: its set and everything below it.
    pub(crate) ids: Rc<BTreeSet<String>>,

    /// The flow-space offset every carried node follows.
    pub(crate) offset: Point,
}

impl LiveDrag {
    /// The offsets edge routing reads.
    pub(super) fn offsets(&self) -> NodeOffsets<'_> {
        NodeOffsets {
            ids: self.ids.as_ref(),
            offset: self.offset,
        }
    }
}

/// Mirrors a running pan into `live_viewport` and reports it once per frame.
///
/// A pan moves the layers through animated values the platform writes without
/// calling back, so nothing else sees it until the commit. This loop reads the
/// same values each frame and writes the viewport they add up to, so the
/// minimap, culling and the app's moves follow a drag instead of jumping when
/// it ends. The loop ends when the pan closes or a newer one starts.
pub(super) fn follow_pan(state: &State) {
    let gesture_x = state.gestures.gesture_x;
    let gesture_y = state.gestures.gesture_y;
    let auto_x = state.gestures.auto_x;
    let auto_y = state.gestures.auto_y;
    let pan_open = state.gestures.pan_open;
    let viewport = state.core.viewport;
    let live = state.core.live_viewport;
    let emit = Rc::clone(&state.core.emit);
    let generation = state.gestures.pan_generation.get().wrapping_add(1);
    state.gestures.pan_generation.set(generation);
    let current = Rc::clone(&state.gestures.pan_generation);

    state.gestures.follow_owner.run(move || {
        spawn(async move {
            loop {
                next_frame().await;

                if current.get() != generation || !pan_open.with(|open| *open) {
                    // Only the owning generation may clear the live viewport:
                    // a stale loop that wakes after a newer pan started must
                    // not wipe the value that pan just wrote.
                    if owns_live_viewport(current.get(), generation) {
                        live.set(None);
                    }
                    break;
                }

                // The committed viewport holds the pan's origin: the offsets
                // are what the commit adds to it.
                let base = viewport.get_untracked();
                let offset = Point {
                    x: f64::from(gesture_x.value().await) + f64::from(auto_x.value().await),
                    y: f64::from(gesture_y.value().await) + f64::from(auto_y.value().await),
                };
                let next = Viewport {
                    x: base.x + offset.x,
                    y: base.y + offset.y,
                    zoom: base.zoom,
                };

                if live.with(|previous| previous.as_ref() != Some(&next)) {
                    live.set(Some(next));
                    emit(NshFlowViewEvent::Move(MoveEvent { viewport: next }));
                }
            }
        });
    });
}

/// Follows a running node drag for the layers that paint around it.
///
/// The node frames move through animated values the platform writes without
/// calling back. Reads per frame mirror them into a signal the edge and
/// label layers subscribe to, so edges stay attached to a dragged node
/// without waiting for the commit. The offset is the one the commit writes:
/// the shared pan translation, less the auto-pan correction, over the zoom,
/// then the reference node's snap and extent clamp. The node frames read the
/// same offset, so the last live frame and the commit land on one box.
#[expect(
    clippy::too_many_lines,
    reason = "one frame loop ties the live reads to the painted offset and the report"
)]
pub(super) fn follow_drag(state: &State, carried: Rc<BTreeSet<String>>) {
    let drag_x = state.gestures.drag_x;
    let drag_y = state.gestures.drag_y;
    let auto_x = state.gestures.auto_x;
    let auto_y = state.gestures.auto_y;
    let zoom = state.core.zoom;
    let drag_state = state.gestures.drag_state;
    let placed = state.core.placed;
    let nodes = state.core.nodes;
    let snap = state.core.props.snap_to_grid;
    let grid = state.core.props.snap_grid;
    let extent = state.core.props.node_extent;
    let live = state.gestures.live_drag;
    let drag_live_x = state.gestures.drag_live_x;
    let drag_live_y = state.gestures.drag_live_y;
    let start_drag = drag_state.get_untracked();
    let items = start_drag
        .as_ref()
        .map_or_else(Vec::new, |drag| drag.items.clone());
    let pressed = start_drag.as_ref().map(|drag| drag.pressed.clone());
    let selected_ids = state.core.selected_ids;
    let node_origin = state.core.node_origin;
    let emit = Rc::clone(&state.core.emit);
    let generation = state.gestures.live_generation.get().wrapping_add(1);
    state.gestures.live_generation.set(generation);
    let current = Rc::clone(&state.gestures.live_generation);

    state.gestures.follow_owner.run(move || {
        spawn(async move {
            let mut last: Option<Point> = None;

            loop {
                next_frame().await;

                // A newer drag owns the signal now: this loop ends silently.
                if current.get() != generation {
                    break;
                }

                if drag_state.get_untracked().is_none() {
                    live.set(None);
                    break;
                }

                let x = f64::from(drag_x.value().await);
                let y = f64::from(drag_y.value().await);
                let auto = Point {
                    x: f64::from(auto_x.value().await),
                    y: f64::from(auto_y.value().await),
                };
                let zoom_now = f64::from(zoom.value().await);

                // A newer drag owns the signal now: this loop ends silently.
                if current.get() != generation {
                    break;
                }

                // The drag may have ended during the reads above; the end path
                // already cleared the signal and committed the boxes, so this
                // loop must not resurrect it for a frame.
                if drag_state.get_untracked().is_none() {
                    live.set(None);
                    break;
                }

                let screen = Point {
                    x: x - auto.x,
                    y: y - auto.y,
                };
                let offset = if zoom_now.is_finite() && zoom_now > 0.0 {
                    live_drag_offset(
                        &items,
                        &placed.get_untracked(),
                        &nodes.get_untracked(),
                        screen,
                        zoom_now,
                        snap.get_untracked(),
                        grid.get_untracked(),
                        extent.get_untracked().and_then(Extent::rect),
                    )
                } else {
                    Point::default()
                };

                if last == Some(offset) {
                    continue;
                }

                last = Some(offset);
                let next = LiveDrag {
                    ids: Rc::clone(&carried),
                    offset,
                };

                batch(|| {
                    drag_live_x.set(px(offset.x));
                    drag_live_y.set(px(offset.y));
                    live.set(Some(next));
                });

                if zoom_now.is_finite() && zoom_now > 0.0 {
                    emit_live_drag(
                        &emit,
                        &items,
                        pressed.as_deref(),
                        nodes,
                        placed,
                        selected_ids,
                        node_origin,
                        screen,
                        zoom_now,
                        snap,
                        grid,
                        extent,
                    );
                }
            }
        });
    });
}

/// Reports a running drag at its current positions.
///
/// The event carries the boxes the commit will write, so a host that follows
/// it tracks the gesture instead of waiting for the release. Nothing is
/// reported when the drag set is empty or the pressed node left the list.
#[expect(
    clippy::too_many_arguments,
    reason = "a live report mirrors the commit's inputs plus the emitter"
)]
fn emit_live_drag(
    emit: &Rc<dyn Fn(NshFlowViewEvent)>,
    items: &[DragItem],
    pressed: Option<&str>,
    nodes: Signal<Vec<NodeRender>>,
    placed: Memo<Vec<NodeRender>>,
    selected: Signal<BTreeSet<String>>,
    node_origin: Point,
    screen: Point,
    zoom: f64,
    snap: Prop<bool>,
    grid: Prop<Option<Point>>,
    extent: Prop<Option<Extent>>,
) {
    let Some(pressed) = pressed else {
        return;
    };

    let nodes_now = nodes.get_untracked();
    let placed_now = placed.get_untracked();
    let commits = drag_commits(
        items,
        &placed_now,
        &nodes_now,
        screen,
        zoom,
        snap.get_untracked(),
        grid.get_untracked(),
        extent.get_untracked().and_then(Extent::rect),
    );
    let selected_now = selected.get_untracked();
    let placed_index = NodeIndex::new(&placed_now);
    let mut commit_by_id: HashMap<&str, _> = HashMap::with_capacity(commits.len());

    for commit in &commits {
        commit_by_id.entry(commit.id.as_str()).or_insert(commit);
    }

    let payload: Vec<NodeRender> = items
        .iter()
        .filter_map(|item| {
            let node = nodes_now.iter().find(|node| node.id == item.id)?;
            let commit = commit_by_id.get(item.id.as_str())?;
            let position = payload_position(commit, &commit_by_id, &placed_index, node_origin);

            Some(NodeRender {
                x: position.x,
                y: position.y,
                selected: selected_now.contains(&item.id),
                ..node.clone()
            })
        })
        .collect();

    let Some(node) = payload.iter().find(|node| node.id == pressed).cloned() else {
        return;
    };

    emit(NshFlowViewEvent::NodeDrag(NodeDragEvent {
        node,
        nodes: payload,
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_axis_the_extent_pins_stops_only_that_axis() {
        let movement = Point { x: 12.0, y: 7.0 };
        let raw = Point { x: 500.0, y: 300.0 };

        let pinned_x = Point { x: 460.0, y: 300.0 };
        assert_eq!(
            extent_limited_movement(movement, raw, pinned_x),
            Point { x: 0.0, y: 7.0 },
            "a node pinned in x still pans in y"
        );

        let pinned_y = Point { x: 500.0, y: 260.0 };
        assert_eq!(
            extent_limited_movement(movement, raw, pinned_y),
            Point { x: 12.0, y: 0.0 },
            "a node pinned in y still pans in x"
        );

        let pinned = Point { x: 460.0, y: 260.0 };
        assert_eq!(
            extent_limited_movement(movement, raw, pinned),
            Point::default(),
            "a node pinned on both axes stops the auto-pan"
        );
    }

    #[test]
    fn the_clamp_tolerance_scales_with_the_coordinate() {
        let movement = Point { x: 5.0, y: 5.0 };
        let raw = Point {
            x: 1_000_000.0,
            y: 1_000_000.0,
        };

        let roundoff = Point {
            x: 1_000_000.000_1,
            y: 1_000_000.0,
        };
        assert_eq!(
            extent_limited_movement(movement, raw, roundoff),
            movement,
            "rounding at a large coordinate is not a clamp"
        );

        let clamped = Point {
            x: 999_000.0,
            y: 1_000_000.0,
        };
        assert_eq!(
            extent_limited_movement(movement, raw, clamped),
            Point { x: 0.0, y: 5.0 },
            "a real clamp still stops its axis"
        );
    }

    #[test]
    fn only_the_owning_pan_clears_the_live_viewport() {
        assert!(
            owns_live_viewport(7, 7),
            "the owning generation clears its own value"
        );
        assert!(
            !owns_live_viewport(8, 7),
            "a stale loop leaves the newer pan's viewport alone"
        );
    }
}
