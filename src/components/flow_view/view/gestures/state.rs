//! The shared gesture state one view owns: every handle the gesture, drag
//! and connection builders read through [`State`](super::super::State),
//! built once in setup order.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use nsh_core::keymap::Modifiers;
use nsh_core::prelude::*;

use crate::bridge::{
    ConnectionLineKind, ConnectionLineRender, ConnectionLineStyle, DefaultEdgeOptions, Extent,
};
use crate::components::connect::{ActiveConnection, ConnectionContext};
use crate::components::geom::px;
use crate::core::viewport::{Point, Viewport, auto_pan_movement, constrain_viewport};

use super::super::super::drag::{drag_offset, live_drag_offset};
use super::super::super::selection::Selection;
use super::super::super::{AutoPanFold, AutoPanStart, DragState};
use super::super::{CoreState, ViewportState};
use super::drag::extent_limited_movement;
use super::focus::{TrackedFocus, TrackedFocusVisible};
use super::lifecycle::Gesture;
use super::live::LiveDrag;

/// The gesture, drag and connection state.
///
/// Built once during setup by [`GestureState::init`]; the builders read it
/// through [`State`](super::super::State).
#[derive(Clone)]
pub(in super::super) struct GestureState {
    /// The gesture lifecycle one view owns; at most one gesture runs, so
    /// nonsense combinations are unrepresentable.
    pub(in super::super) gesture: Signal<Gesture>,

    /// The monotonic clock every burst generation comes from; a stale timer
    /// or a superseded gesture holds an older value and stays a no-op.
    pub(in super::super) generation: Rc<Cell<u64>>,

    /// The armed one-shot suppression of a pointer context menu after a
    /// right gesture: `Some(generation)` suppresses the next pointer menu.
    /// Unlike the gesture signal it survives superseding gestures, so a
    /// wheel that settles a right drag still suppresses the release's
    /// menu; timers clear only their own arming, and a quiet right
    /// lifecycle collapses back to idle separately.
    pub(in super::super) menu_suppressed: Stored<Option<u64>>,

    /// The selection marquee's start in flow coordinates. The marquee binds
    /// it natively per frame, so it stays a painting handle while the
    /// lifecycle and its data live in the variant.
    pub(in super::super) box_start_x: AnimatedValue,
    pub(in super::super) box_start_y: AnimatedValue,

    /// The root's element ref, for focus and page-origin measurement.
    pub(in super::super) root_ref: ElementRef,
    /// The root's page origin, measured once laid out.
    pub(in super::super) page_origin: Stored<Point>,
    /// The modifiers held when the last press went down, and whether that press held a multi modifier.
    pub(in super::super) press_modifiers: Stored<Modifiers>,
    pub(in super::super) press_multi: Stored<bool>,
    /// The modifiers the pointer currently holds over the pane, kept live
    /// on enter/move/press and cleared on leave; the pane cursor reads it
    /// so holding the selection key flips the hand to a pointer while the
    /// pointer rests.
    pub(in super::super) pointer_modifiers: Signal<Modifiers>,
    /// The node a pointer press just focused.
    pub(in super::super) pointer_focus: Stored<Option<String>>,
    /// A deletion announced itself; the selection clear must stay quiet.
    pub(in super::super) deletion_announced: Stored<bool>,
    /// The node the keyboard last focused, cleared when it leaves the graph.
    pub(in super::super) focused_node: TrackedFocus,
    /// The edge the keyboard last focused, cleared when it leaves the graph.
    pub(in super::super) focused_edge: TrackedFocus,
    /// Whether the current node or edge focus should show its ring: focus
    /// the keyboard, assistive technology or app gave, never a pointer
    /// press (whose focus only keeps keys and pointer agreeing, like
    /// CSS `:focus-visible`). It clears with the focus.
    pub(in super::super) focus_visible: TrackedFocusVisible,
    /// The mounted nodes' focus refs, by id.
    pub(in super::super) node_refs: Rc<RefCell<BTreeMap<String, ElementRef>>>,
    /// The mounted edge focus stops' refs, by edge id: a press on an edge
    /// line focuses its stop, as a press on a node focuses its node.
    pub(in super::super) edge_refs: Rc<RefCell<BTreeMap<String, ElementRef>>>,
    /// The selection last reported through `SelectionChange`.
    pub(in super::super) last_selection: Stored<Selection>,

    /// The gesture's auto-pan loop and the live pointer it reports.
    pub(in super::super) live_pointer: Signal<Option<Point>>,
    /// The late-bound viewport fold a finished gesture applies.
    pub(in super::super) auto_pan_fold: AutoPanFold,
    /// Starts a gesture's tracking loop; ends the loop, the next start bumps the generation.
    pub(in super::super) start_auto_pan: Rc<dyn Fn(AutoPanStart)>,
    pub(in super::super) stop_auto_pan: Rc<dyn Fn()>,
    /// The last viewport the auto-pan tick wrote into `live_viewport`.
    ///
    /// The fold clears the live value only while it still equals this cell:
    /// a newer pan's follow loop may have overwritten `live_viewport` since,
    /// and a stale fold must never wipe that newer value. Plain cell, not a
    /// signal: nothing subscribes to it.
    pub(in super::super) auto_pan_live: Rc<RefCell<Option<Viewport>>>,
    /// Node ids proven mounted during the running drag, for monotonic culling.
    ///
    /// Plain cell, not a signal: the node islands read and union it
    /// untracked, so accumulating cannot subscribe the islands to a new
    /// signal and rerun them (which could orphan the pressed view). Both
    /// islands union idempotently; the builder clears it when no drag runs.
    pub(in super::super) drag_visible: Rc<RefCell<BTreeSet<String>>>,

    /// The node drag's screen-point offset.
    pub(in super::super) drag_x: AnimatedValue,
    pub(in super::super) drag_y: AnimatedValue,
    /// The running node drag, if any, and whether one is running.
    pub(in super::super) drag_state: Signal<Option<DragState>>,
    pub(in super::super) dragging: Stored<bool>,
    /// The per-node drag gates: 1 for carried nodes, 0 for the rest.
    ///
    /// Every node box stays bound to the drag offset through its gate, so a
    /// gesture start changes bindings instead of rebuilding views.
    pub(in super::super) gates: Stored<BTreeMap<String, AnimatedValue>>,

    /// The per-node live drag offsets: each mounted node's own flow delta
    /// for the running drag (its commit delta, or its nearest committed
    /// ancestor's), written by the follow loop per frame and zero at rest.
    ///
    /// A frame binds its own pair through its gate, so a carried node
    /// whose clamp differs from the reference item's rides its own
    /// clamped delta — the same delta the folded generation carries —
    /// instead of the reference item's shared offset.
    pub(in super::super) drag_offsets: Stored<BTreeMap<String, (AnimatedValue, AnimatedValue)>>,
    /// The running drag's flow offset and carried ids, mirrored once per
    /// frame for the layers that paint around the nodes.
    pub(in super::super) live_drag: Signal<Option<LiveDrag>>,
    /// Ends a stale follow loop when a new drag starts.
    pub(in super::super) live_generation: Rc<Cell<u64>>,
    /// The owner the follow loop runs under.
    pub(in super::super) follow_owner: Owner,

    /// The connection gesture's screen-space offset, and the running gesture, if any.
    pub(in super::super) conn_x: AnimatedValue,
    pub(in super::super) conn_y: AnimatedValue,
    pub(in super::super) connection_state: Signal<Option<ActiveConnection>>,

    /// How the in-progress connection line is drawn. A live handle:
    /// paint reads it per replay, so a prop change repaints the line
    /// instead of waiting for a remount.
    pub(in super::super) connection_line_kind: Prop<ConnectionLineKind>,
    /// The defaults every edge falls back to.
    pub(in super::super) default_edge_options: Option<DefaultEdgeOptions>,
    /// The ink for markers without their own color, read live by the
    /// paint closures so a prop change repaints markers at once.
    pub(in super::super) default_marker_color: Prop<Option<String>>,
    /// The in-progress line's ink, width and dash pattern, read live by
    /// the paint closure per replay.
    pub(in super::super) connection_line_style: Prop<Option<ConnectionLineStyle>>,
    /// An app renderer for the in-progress connection line layer, read
    /// live by both line layers per replay.
    pub(in super::super) connection_line_component: Prop<Option<Renderer<ConnectionLineRender>>>,
    /// Tailwind classes for the custom connection line's container, read
    /// live by the layer's class binding.
    pub(in super::super) connection_line_container_class: Prop<Option<String>>,

    /// Whether selected edges' endpoints may reconnect, and the hit
    /// radius around a reconnect endpoint in points: prop handles the
    /// reconnect dots read untracked when they build, so a change lands
    /// at the next gesture rather than needing a remount.
    pub(in super::super) edges_reconnectable: Prop<bool>,
    pub(in super::super) reconnect_radius: Prop<Option<f64>>,

    /// The shared connection hub the handles resolve through.
    pub(in super::super) hub: ConnectionContext,
}

/// Screen pixels between `live_viewport` writes during auto-pan.
///
/// Auto-pan moves at about 15px per frame, so writing the culling viewport
/// every tick would rebuild the node islands every frame; this step bounds
/// those rebuilds to a handful per long auto-pan while still revealing
/// nodes within a step of where they enter.
pub(super) const AUTO_PAN_CULL_STEP_PX: f64 = 64.0;

/// Whether an auto-pan tick should refresh the culling viewport.
///
/// The candidate is the clamped committed-plus-total viewport the tick
/// already computed; it is written only once its screen translation has
/// moved at least [`AUTO_PAN_CULL_STEP_PX`] from the last written value on
/// either axis (zoom is constant during auto-pan). The first write of a
/// gesture measures from the committed viewport.
pub(super) fn auto_pan_cull_write_due(
    candidate: Viewport,
    last_written: Option<Viewport>,
    committed: Viewport,
) -> bool {
    let baseline = last_written.unwrap_or(committed);

    (candidate.x - baseline.x).abs() >= AUTO_PAN_CULL_STEP_PX
        || (candidate.y - baseline.y).abs() >= AUTO_PAN_CULL_STEP_PX
}

/// Clears the auto-pan-written live viewport, if it is still the live one.
///
/// The tracked value is the last one the tick wrote; `live_viewport` is
/// cleared only while it still equals that value, so a follow loop of a
/// newer pan that overwrote it keeps its value. The cell is taken either
/// way, so a stale clear can never fire twice.
pub(in super::super) fn clear_auto_pan_live(
    cell: &Rc<RefCell<Option<Viewport>>>,
    live_viewport: Signal<Option<Viewport>>,
) {
    let owned = cell.borrow_mut().take();
    let current = live_viewport.get_untracked();

    if current.is_some() && current == owned {
        live_viewport.set(None);
    }
}

/// Whether a gesture starts the per-frame tracking loop: a connection
/// always samples the pointer (the custom line renderer and the built-in
/// snap read that sample), while auto-pan sampling needs live tracking on
/// a panning gesture. The pan half of the loop re-checks tracking per tick.
fn tracking_loop_runs(tracking: bool, pan: bool, connection: bool) -> bool {
    connection || (tracking && pan)
}

impl GestureState {
    /// Creates the gesture state and the connection hub, in setup order.
    #[expect(
        clippy::too_many_lines,
        reason = "setup order mirrors the reference: one block per signal group"
    )]
    pub(in super::super) fn init(core: &CoreState, viewport: &ViewportState) -> Self {
        // The gesture lifecycle: one signal, so at most one gesture runs.
        // The clock hands every burst a fresh generation, so a stale timer
        // or a superseded gesture stays a no-op.
        let gesture = signal(Gesture::Idle);
        let generation = Rc::new(Cell::new(0_u64));
        // No pointer menu is suppressed until a right gesture arms one.
        let menu_suppressed = stored(Option::<u64>::None);

        // The marquee's anchor, bound natively per frame; the variant holds
        // the same start for the commit path.
        let box_start_x = animated_value(0.0);
        let box_start_y = animated_value(0.0);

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
        // The pointer's live modifiers over the pane: the cursor's
        // selection-key read, unlike the press-time snapshot above.
        let pointer_modifiers = signal(Modifiers::default());
        // The node a pointer press just focused: such a focus does not announce
        // or auto-pan, unlike a keyboard or screen-reader one.
        let pointer_focus = stored(Option::<String>::None);
        // A deletion announces itself once; the selection clear that follows must
        // not announce "Nothing selected" on top of it.
        let deletion_announced = stored(false);

        // Keyboard focus: the node or the edge the keyboard and assistive
        // technologies last focused, linked to its list so a removed element
        // clears the focus without an effect. The node refs let arrow
        // navigation move the focus and keep the focused node in view.
        let focused_node = TrackedFocus::new(core.nodes);
        let focused_edge = TrackedFocus::new(core.edges);
        let focus_visible = TrackedFocusVisible::new(focused_node, focused_edge);
        let node_refs: Rc<RefCell<BTreeMap<String, ElementRef>>> =
            Rc::new(RefCell::new(BTreeMap::new()));
        let edge_refs: Rc<RefCell<BTreeMap<String, ElementRef>>> =
            Rc::new(RefCell::new(BTreeMap::new()));

        // The selection last reported through `SelectionChange`, so only a
        // committed change reports again.
        let last_selection = stored(Selection::default());

        // The gesture's screen-point offset, shared by every node in the drag
        // set; dividing it by the current zoom gives the flow-space offset the
        // node boxes follow.
        // Auto-pan: while a gesture's pointer rests in the canvas edge band the
        // view pans under it, and the gesture's own offset is corrected so the
        // dragged node, the connection line or the selection box stays under the
        // pointer. The correction lives in animated values until the gesture
        // ends, when it folds into the committed viewport.
        let auto_generation = Rc::new(Cell::new(0_u64));
        // The auto-pan tick's quantized culling writes and the ownership
        // cell the fold clears them through; see the field docs.
        let auto_pan_live: Rc<RefCell<Option<Viewport>>> = Rc::new(RefCell::new(None));
        let drag_visible: Rc<RefCell<BTreeSet<String>>> = Rc::new(RefCell::new(BTreeSet::new()));
        let live_pointer = signal(None::<Point>);
        let loop_owner = Owner::current();
        // The viewport handles the tracking loop pans and corrects.
        let loop_viewport_state = *viewport;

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
            let loop_viewport = loop_viewport_state.viewport;
            let loop_auto_shift = loop_viewport_state.auto_shift;
            let loop_auto_x = loop_viewport_state.auto_x;
            let loop_auto_y = loop_viewport_state.auto_y;
            let loop_extent = core.translate_extent;
            let loop_speed = core.auto_pan_speed;
            let loop_tracking = core.live_tracking;
            let loop_drag_state = drag_state;
            let loop_placed = core.placed;
            let loop_snap = core.props.snap_to_grid;
            let loop_grid = core.props.snap_grid;
            let loop_node_extent = core.props.node_extent;
            let loop_live_viewport = loop_viewport_state.live_viewport;
            let loop_auto_pan_live = Rc::clone(&auto_pan_live);
            let loop_gesture = gesture;
            let auto_generation_start = Rc::clone(&auto_generation);

            Rc::new(move |start| {
                if !tracking_loop_runs(
                    loop_tracking.get_untracked(),
                    start.pan,
                    start.connection.is_some(),
                ) {
                    return;
                }

                let speed = loop_speed
                    .get_untracked()
                    .unwrap_or(super::super::super::DEFAULT_AUTO_PAN_SPEED)
                    .max(0.0);
                let generation = auto_generation_start.get().wrapping_add(1);
                auto_generation_start.set(generation);
                // A loop that died without folding must not lend its claim
                // to the next one: each loop starts owning only what it
                // writes itself.
                loop_auto_pan_live.borrow_mut().take();
                let generation_loop = Rc::clone(&auto_generation_start);
                let loop_auto_pan_live = Rc::clone(&loop_auto_pan_live);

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
                            let total = loop_auto_shift.get_untracked();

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

                            if !start.pan || !loop_tracking.get_untracked() {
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
                                let grid = loop_grid.get_untracked().map(Into::into);
                                let extent = loop_node_extent
                                    .get_untracked()
                                    .and_then(Extent::rect)
                                    .map(Into::into);
                                let raw = drag_offset(&drag.items, screen, zoom_now, snap, grid);
                                let clamped = live_drag_offset(
                                    &drag.items,
                                    &loop_placed.get_untracked(),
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
                                loop_extent
                                    .get_untracked()
                                    .and_then(Extent::rect)
                                    .map(Into::into),
                            );
                            let next = Point {
                                x: clamped.x - base.x,
                                y: clamped.y - base.y,
                            };

                            if next != total {
                                loop_auto_shift.set(next);
                                loop_auto_x.set(px(next.x));
                                loop_auto_y.set(px(next.y));

                                // Culling follows auto-pan too: the candidate
                                // is the clamped committed-plus-total
                                // viewport, so mirror it into `live_viewport`
                                // once it has moved a full step from the last
                                // mirrored value. A pane pan owns
                                // `live_viewport` itself (its follow loop
                                // already includes the auto part), so a
                                // running pan's ticks never write it here.
                                let is_pan =
                                    matches!(loop_gesture.get_untracked(), Gesture::Pan { .. });

                                if !is_pan {
                                    let due = {
                                        let last = loop_auto_pan_live.borrow();

                                        auto_pan_cull_write_due(clamped, *last, base)
                                    };

                                    if due {
                                        *loop_auto_pan_live.borrow_mut() = Some(clamped);
                                        loop_live_viewport.set(Some(clamped));
                                    }
                                }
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
        let dragging = stored(false);
        let gates = stored(BTreeMap::<String, AnimatedValue>::new());
        let drag_offsets = stored(BTreeMap::<String, (AnimatedValue, AnimatedValue)>::new());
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
        // offset the line follows.
        let conn_x = animated_value(0.0);
        let conn_y = animated_value(0.0);
        let connection_state = signal(None::<ActiveConnection>);
        let connection_line_kind = core.props.connection_line_kind;
        let default_edge_options = core.props.default_edge_options.get();
        let default_marker_color = core.props.default_marker_color;
        let connection_line_style = core.props.connection_line_style;
        let connection_line_component = core.props.connection_line_component;
        let connection_line_container_class = core.props.connection_line_container_class;
        let edges_reconnectable = core.props.edges_reconnectable;
        let reconnect_radius = core.props.reconnect_radius;
        let hub = super::super::listeners::build_hub(
            core,
            viewport,
            conn_x,
            conn_y,
            connection_state,
            page_origin,
            &start_auto_pan,
            &auto_pan_fold,
            &stop_auto_pan,
        );
        Self {
            gesture,
            generation,
            menu_suppressed,
            box_start_x,
            box_start_y,
            root_ref,
            page_origin,
            press_modifiers,
            press_multi,
            pointer_modifiers,
            pointer_focus,
            deletion_announced,
            focused_node,
            focused_edge,
            focus_visible,
            node_refs,
            edge_refs,
            last_selection,
            live_pointer,
            auto_pan_fold,
            start_auto_pan,
            stop_auto_pan,
            auto_pan_live,
            drag_visible,
            drag_x,
            drag_y,
            drag_state,
            dragging,
            gates,
            drag_offsets,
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

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use nsh_core::element::reactive::Runtime;
    use nsh_core::prelude::*;

    use crate::core::viewport::Viewport;

    use super::{
        AUTO_PAN_CULL_STEP_PX, auto_pan_cull_write_due, clear_auto_pan_live, tracking_loop_runs,
    };

    fn at(x: f64, y: f64) -> Viewport {
        Viewport { x, y, zoom: 1.0 }
    }

    #[test]
    fn a_cull_write_is_due_only_at_a_full_step() {
        let committed = at(100.0, 50.0);
        let step = AUTO_PAN_CULL_STEP_PX;

        // Below the step from the last written value: no write, either axis.
        assert!(
            !auto_pan_cull_write_due(at(100.0 - step + 1.0, 50.0), Some(committed), committed),
            "one pixel short of the step in x writes nothing",
        );
        assert!(
            !auto_pan_cull_write_due(at(100.0, 50.0 + step - 1.0), Some(committed), committed),
            "one pixel short of the step in y writes nothing",
        );

        // At the step on either axis, in either direction: the write is due.
        assert!(
            auto_pan_cull_write_due(at(100.0 - step, 50.0), Some(committed), committed),
            "a full step back in x writes",
        );
        assert!(
            auto_pan_cull_write_due(at(100.0, 50.0 + step), Some(committed), committed),
            "a full step forward in y writes",
        );

        // Per-axis maximum: two sub-step moves on different axes do not add
        // up to a step on either one.
        assert!(
            !auto_pan_cull_write_due(
                at(100.0 - step / 2.0, 50.0 + step / 2.0),
                Some(committed),
                committed,
            ),
            "half steps on both axes are still below the step on each",
        );
    }

    #[test]
    fn the_first_cull_write_measures_from_the_committed_viewport() {
        let committed = at(0.0, 0.0);
        let step = AUTO_PAN_CULL_STEP_PX;

        assert!(
            !auto_pan_cull_write_due(at(-15.0, 0.0), None, committed),
            "an early auto-pan tick below the step keeps the committed rect",
        );
        assert!(
            auto_pan_cull_write_due(at(-step, 0.0), None, committed),
            "the first full step from the committed viewport writes",
        );
        assert!(
            auto_pan_cull_write_due(at(0.0, step), None, committed),
            "the first full step in y from the committed viewport writes",
        );
    }

    #[test]
    fn a_stale_fold_never_wipes_a_newer_pans_live_viewport() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();

        let written = at(-128.0, 0.0);
        let newer = at(40.0, 10.0);
        let cell = Rc::new(RefCell::new(Some(written)));
        let live_viewport = signal(Some(newer));

        // A newer pan's follow loop overwrote the live value: the fold
        // leaves it alone and still spends its ownership claim.
        clear_auto_pan_live(&cell, live_viewport);
        assert_eq!(
            live_viewport.get_untracked(),
            Some(newer),
            "the newer pan keeps its live viewport",
        );
        assert_eq!(
            cell.borrow().as_ref(),
            None,
            "the stale claim is spent, so it can never clear later",
        );

        // While the auto-pan value is still live, the fold clears it.
        *cell.borrow_mut() = Some(written);
        live_viewport.set(Some(written));
        clear_auto_pan_live(&cell, live_viewport);
        assert_eq!(
            live_viewport.get_untracked(),
            None,
            "the owning fold clears the auto-pan live viewport",
        );
    }

    #[test]
    fn a_connection_always_runs_the_tracking_loop() {
        assert!(
            tracking_loop_runs(false, false, true),
            "a connection samples the pointer even with live tracking off",
        );
        assert!(
            tracking_loop_runs(false, true, true),
            "a panning connection samples the pointer with tracking off",
        );
        assert!(
            tracking_loop_runs(true, true, false),
            "a panning gesture tracks when live tracking is on",
        );
        assert!(
            !tracking_loop_runs(true, false, false),
            "a box gesture never starts the loop",
        );
        assert!(
            !tracking_loop_runs(false, true, false),
            "with live tracking off a plain pan never starts the loop",
        );
    }
}
