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
use super::super::selection::{
    Selection, apply_selection, box_selection, render_core_nodes, selected_payloads,
};
use super::super::{
    AutoPanFold, AutoPanStart, DEFAULT_RECONNECT_RADIUS, DragItem, DragState, NshFlowViewEvent,
    input_allowed,
};

/// The position change that counts as the extent clamping an axis, rather
/// than rounding noise from the two offset computations.
const EXTENT_AXIS_EPSILON: f64 = 1e-9;
use super::{CoreState, State, ViewportState};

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

/// The gesture lifecycle one view owns.
///
/// Every independent open flag collapsed here, so nonsense combinations are
/// unrepresentable: at most one gesture runs. Generations come from a single
/// monotonic clock, so a stale timer or a superseded gesture stays a no-op.
/// Reactive painting handles stay in [`ViewportState`](super::ViewportState);
/// this enum holds plain lifecycle data, read untracked except for the
/// marquee's tracked Box read.
#[derive(Debug, Clone)]
pub(super) enum Gesture {
    /// No gesture runs.
    Idle,

    /// A background viewport pan; the live translation lives in
    /// `ViewportState` handles, the generation ends stale follow loops.
    Pan {
        /// The clock value when the pan opened; a superseded pan keeps its
        /// old value, so its end stays a no-op.
        generation: u64,
    },

    /// A selection box with its press-time selection, live mode, preview
    /// and pointer. The marquee tracks this variant; every other read is
    /// untracked, as the replaced signals were. The press-time value rides
    /// an `Rc`, so per-move preview writes do not clone it.
    Box {
        /// The gesture's start in flow coordinates.
        start: Point,

        /// The pointer the last box mouse move reported, in canvas-local
        /// screen points. `None` for a touch-driven box, whose free corner
        /// is the gesture's live translation instead.
        pointer: Option<Point>,

        /// The press-time selection the preview restores from.
        base: Rc<Selection>,

        /// Whether the box adds to the press-time selection.
        multi: bool,

        /// The set the last preview wrote.
        preview: BTreeSet<String>,
    },

    /// A wheel burst; presence is the open flag, the generation ends stale
    /// timers.
    Wheel {
        /// The clock value of the latest wheel event in the burst.
        generation: u64,
    },

    /// The secondary-button lifecycle: the running pan if any, the hit-test
    /// gate, and the deferred pane menu's generation. Menu suppression
    /// outlives the pan, so it lives apart in
    /// [`GestureState::menu_suppressed`] instead of in this variant.
    RightPan {
        /// The running pan, if a move over empty pane claimed one.
        pan: Option<RightPan>,

        /// A move over a node, handle or edge claimed the press: further
        /// moves must not start a pan.
        blocked: bool,

        /// The deferred pane menu's generation; tracking bumps it so a stale
        /// timer stays a no-op.
        menu_generation: u64,
    },

    /// A pinch zoom from the viewport it started at.
    Pinch {
        /// The viewport the pinch started from.
        start: Viewport,

        /// Whether a per-step `PinchEvent::Move` already applied an anchored
        /// zoom. A stepped gesture ends from the committed viewport; an
        /// unstepped one (a native-visual platform with no per-step events)
        /// settles from `start` and the gesture's cumulative factor.
        stepped: bool,
    },
}

impl PartialEq for Gesture {
    /// Compares the press-time value by identity, everything else by value.
    ///
    /// The base value never mutates in place: a preview write clones the
    /// `Rc`, so pointer equality implies content equality. Identity
    /// comparison keeps every per-move preview write from deep-comparing
    /// the press-time value when the signal checks for a change, while a
    /// genuinely new box (a fresh `Rc`) always notifies.
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Gesture::Idle, Gesture::Idle) => true,
            (Gesture::Pan { generation: a }, Gesture::Pan { generation: b })
            | (Gesture::Wheel { generation: a }, Gesture::Wheel { generation: b }) => a == b,
            (
                Gesture::Box {
                    start: a_start,
                    pointer: a_pointer,
                    base: a_base,
                    multi: a_multi,
                    preview: a_preview,
                },
                Gesture::Box {
                    start: b_start,
                    pointer: b_pointer,
                    base: b_base,
                    multi: b_multi,
                    preview: b_preview,
                },
            ) => {
                a_start == b_start
                    && a_pointer == b_pointer
                    && Rc::ptr_eq(a_base, b_base)
                    && a_multi == b_multi
                    && a_preview == b_preview
            }
            (
                Gesture::RightPan {
                    pan: a_pan,
                    blocked: a_blocked,
                    menu_generation: a_menu,
                },
                Gesture::RightPan {
                    pan: b_pan,
                    blocked: b_blocked,
                    menu_generation: b_menu,
                },
            ) => a_pan == b_pan && a_blocked == b_blocked && a_menu == b_menu,
            (
                Gesture::Pinch {
                    start: a,
                    stepped: a_stepped,
                },
                Gesture::Pinch {
                    start: b,
                    stepped: b_stepped,
                },
            ) => a == b && a_stepped == b_stepped,
            _ => false,
        }
    }
}

impl Gesture {
    /// Whether a pane pan reports moves: a running pan, or a box (whose
    /// marquee follows the pointer while the view pans under it).
    fn pans(&self) -> bool {
        matches!(self, Gesture::Pan { .. } | Gesture::Box { .. })
    }
}

/// Pairs `MoveStart`/`Move`/`MoveEnd` for one gesture burst.
///
/// A path that begins a burst opens it once (pan and pinch supersede with a
/// fresh generation, wheel extends its burst, right-pan marks `started`
/// once), every move reports through [`MovePairing::report`], and one end
/// closes it; a stale timer or a superseded gesture finds a different variant
/// or generation and stays a no-op, as today.
///
/// Overlapping begins never stack: callers run
/// [`settle_running_gesture`] first, so the running gesture reports its end
/// (a box commits, a pan ends with lock semantics) before the new `MoveStart`.
/// Every announced start therefore meets exactly one end.
///
/// Ends are attributed by variant to the running burst: the platform pairs
/// each begin with exactly one in-order end, and settling consumes the
/// superseded gesture synchronously, so an end arriving for a variant
/// belongs to the burst it closes. Only the paths that outlive the
/// synchronous event flow carry generations — the wheel's idle timer, the
/// follow loop, the deferred menu timer, and the suppression timer.
#[derive(Clone)]
pub(super) struct MovePairing {
    emit: Rc<dyn Fn(NshFlowViewEvent)>,
    gesture: Signal<Gesture>,
    clock: Rc<Cell<u64>>,
}

impl MovePairing {
    /// Creates the pairing over the gesture signal and its monotonic clock.
    pub(super) fn new(
        emit: Rc<dyn Fn(NshFlowViewEvent)>,
        gesture: Signal<Gesture>,
        clock: Rc<Cell<u64>>,
    ) -> Self {
        Self {
            emit,
            gesture,
            clock,
        }
    }

    /// Bumps the monotonic clock past every outstanding generation.
    fn fresh(&self) -> u64 {
        let next = self.clock.get().wrapping_add(1);
        self.clock.set(next);
        next
    }

    /// Emits one `Move` for the viewport the gesture reached.
    pub(super) fn report(&self, viewport: Viewport) {
        (self.emit)(NshFlowViewEvent::Move(MoveEvent { viewport }));
    }

    /// Defers one `Move`, for the touch mirror that already defers its
    /// samples; the burst still reports through the pairing.
    pub(super) fn report_deferred(&self, viewport: Viewport) {
        deferred(&self.emit, NshFlowViewEvent::Move(MoveEvent { viewport }));
    }

    /// Opens a pan, superseding whatever ran; returns its generation for the
    /// follow loop.
    pub(super) fn open_pan(&self, viewport: Viewport) -> u64 {
        let generation = self.fresh();
        self.gesture.set(Gesture::Pan { generation });
        (self.emit)(NshFlowViewEvent::MoveStart(MoveEvent { viewport }));
        generation
    }

    /// Closes a pan with its final `Move` and `MoveEnd`; a superseded or
    /// absent pan stays a no-op.
    pub(super) fn finish_pan(&self, viewport: Viewport) -> bool {
        if !matches!(self.gesture.get_untracked(), Gesture::Pan { .. }) {
            return false;
        }

        self.gesture.set(Gesture::Idle);
        self.report(viewport);
        (self.emit)(NshFlowViewEvent::MoveEnd(MoveEvent { viewport }));
        true
    }

    /// Closes a pan with only its `MoveEnd`, for a lock that lands
    /// mid-gesture; a superseded or absent pan stays a no-op.
    pub(super) fn cancel_pan(&self, viewport: Viewport) -> bool {
        if !matches!(self.gesture.get_untracked(), Gesture::Pan { .. }) {
            return false;
        }

        self.gesture.set(Gesture::Idle);
        (self.emit)(NshFlowViewEvent::MoveEnd(MoveEvent { viewport }));
        true
    }

    /// Opens a pinch from the viewport it started at.
    ///
    /// A pinch that is already open stays untouched: the two pinch entries
    /// (`PinchEvent` phases and `GestureEvent` start) can both fire for one
    /// gesture on macOS and Linux, and the second must not restart the pair.
    pub(super) fn open_pinch(&self, start: Viewport, viewport: Viewport) {
        if matches!(self.gesture.get_untracked(), Gesture::Pinch { .. }) {
            return;
        }

        self.gesture.set(Gesture::Pinch {
            start,
            stepped: false,
        });
        (self.emit)(NshFlowViewEvent::MoveStart(MoveEvent { viewport }));
    }

    /// Marks the running pinch as stepped after a per-step zoom applied.
    ///
    /// A stepped gesture ends from the committed viewport; an unstepped one
    /// settles from its start and the gesture's cumulative factor. Any other
    /// gesture stays untouched.
    pub(super) fn mark_pinch_stepped(&self) {
        let stepped = self.gesture.with_untracked(|current| match current {
            Gesture::Pinch { start, .. } => Some(Gesture::Pinch {
                start: *start,
                stepped: true,
            }),
            _ => None,
        });

        if let Some(stepped) = stepped {
            self.gesture.set(stepped);
        }
    }

    /// Closes a pinch with its final `Move` and `MoveEnd`; any other gesture
    /// stays a no-op.
    pub(super) fn finish_pinch(&self, viewport: Viewport) -> bool {
        if !matches!(self.gesture.get_untracked(), Gesture::Pinch { .. }) {
            return false;
        }

        self.gesture.set(Gesture::Idle);
        self.report(viewport);
        (self.emit)(NshFlowViewEvent::MoveEnd(MoveEvent { viewport }));
        true
    }

    /// Closes a pinch with only its `MoveEnd`, for a lock that lands
    /// mid-gesture; any other gesture stays a no-op.
    pub(super) fn cancel_pinch(&self, viewport: Viewport) -> bool {
        if !matches!(self.gesture.get_untracked(), Gesture::Pinch { .. }) {
            return false;
        }

        self.gesture.set(Gesture::Idle);
        (self.emit)(NshFlowViewEvent::MoveEnd(MoveEvent { viewport }));
        true
    }

    /// Reports one wheel event, opening the burst with a `MoveStart` when no
    /// burst runs; returns the burst's generation for the idle timer.
    pub(super) fn wheel_move(&self, viewport: Viewport) -> u64 {
        let already = matches!(self.gesture.get_untracked(), Gesture::Wheel { .. });

        let generation = self.fresh();
        self.gesture.set(Gesture::Wheel { generation });

        if !already {
            (self.emit)(NshFlowViewEvent::MoveStart(MoveEvent { viewport }));
        }

        self.report(viewport);
        generation
    }

    /// Closes the wheel burst whose generation matches, after its idle
    /// debounce; a stale timer stays a no-op.
    pub(super) fn wheel_end(&self, generation: u64, viewport: Viewport) -> bool {
        if self.gesture.get_untracked() != (Gesture::Wheel { generation }) {
            return false;
        }

        self.gesture.set(Gesture::Idle);
        (self.emit)(NshFlowViewEvent::MoveEnd(MoveEvent { viewport }));
        true
    }

    /// Marks a right pan started once it passes the drag threshold.
    pub(super) fn right_begin(&self, viewport: Viewport) -> bool {
        let started = self.gesture.with_untracked(|current| {
            if let Gesture::RightPan {
                pan: Some(pan),
                blocked,
                menu_generation,
            } = current
                && !pan.started
            {
                let mut pan = *pan;
                pan.tracking = true;
                pan.started = true;
                self.gesture.set(Gesture::RightPan {
                    pan: Some(pan),
                    blocked: *blocked,
                    menu_generation: *menu_generation,
                });
                true
            } else {
                false
            }
        });

        if !started {
            return false;
        }

        (self.emit)(NshFlowViewEvent::MoveStart(MoveEvent { viewport }));
        true
    }

    /// Closes a started right pan with its `MoveEnd`, leaving the variant
    /// for the caller to replace; an unstarted or absent pan stays a
    /// no-op. Menu suppression is armed separately and outlives the pan.
    pub(super) fn right_end(&self, viewport: Viewport) -> bool {
        let started = self.gesture.with_untracked(
            |current| matches!(current, Gesture::RightPan { pan: Some(pan), .. } if pan.started),
        );

        if !started {
            return false;
        }

        self.gesture.with_untracked(|current| {
            if let Gesture::RightPan {
                blocked,
                menu_generation,
                ..
            } = current
            {
                self.gesture.set(Gesture::RightPan {
                    pan: None,
                    blocked: *blocked,
                    menu_generation: *menu_generation,
                });
            }
        });

        (self.emit)(NshFlowViewEvent::MoveEnd(MoveEvent { viewport }));
        true
    }
}

/// Collapses a quiet right lifecycle back to idle.
///
/// A pan-less, unblocked right variant holds no gesture and no gate; it is
/// only waiting out the suppression timer or lingering after a claim, so
/// returning to `Idle` loses nothing. Callers collapse after they settle
/// the pan another way, keeping one canonical at-rest state.
pub(super) fn collapse_quiet_right_pan(gesture: Signal<Gesture>) {
    let quiet = gesture.with_untracked(|current| {
        matches!(
            current,
            Gesture::RightPan {
                pan: None,
                blocked: false,
                ..
            }
        )
    });

    if quiet {
        gesture.set(Gesture::Idle);
    }
}

/// How long a finished right drag suppresses a context menu some platforms
/// report on release.
const RIGHT_MENU_SUPPRESS: std::time::Duration = std::time::Duration::from_millis(250);

/// Arms the one-shot suppression of a pointer context menu after a right
/// gesture.
///
/// The suppression lives apart from the gesture in `menu_suppressed`,
/// keyed by a fresh clock value, so a superseding gesture cannot drop it
/// and a stale timer clears only its own arming. A quiet right lifecycle
/// collapses back to idle with it: the collapse needs no generation
/// check, since a quiet variant carries no gesture the timer could
/// clobber.
pub(super) fn arm_suppression(state: &State) {
    let clock = Rc::clone(&state.gestures.generation);
    let generation = clock.get().wrapping_add(1);
    clock.set(generation);
    state.gestures.menu_suppressed.replace(Some(generation));

    let gesture = state.gestures.gesture;
    let suppressed = state.gestures.menu_suppressed;

    set_timeout(RIGHT_MENU_SUPPRESS, move || {
        if suppressed.with(|current| *current == Some(generation)) {
            suppressed.replace(None);
        }

        gesture.with_untracked(|current| {
            if matches!(
                current,
                Gesture::RightPan {
                    pan: None,
                    blocked: false,
                    ..
                }
            ) {
                gesture.set(Gesture::Idle);
            }
        });
    });
}

/// The gesture, drag and connection state.
///
/// Built once during setup by [`GestureState::init`]; the builders read it
/// through [`State`].
#[derive(Clone)]
pub(super) struct GestureState {
    /// The gesture lifecycle one view owns; at most one gesture runs, so
    /// nonsense combinations are unrepresentable.
    pub(super) gesture: Signal<Gesture>,

    /// The monotonic clock every burst generation comes from; a stale timer
    /// or a superseded gesture holds an older value and stays a no-op.
    pub(super) generation: Rc<Cell<u64>>,

    /// The armed one-shot suppression of a pointer context menu after a
    /// right gesture: `Some(generation)` suppresses the next pointer menu.
    /// Unlike the gesture signal it survives superseding gestures, so a
    /// wheel that settles a right drag still suppresses the release's
    /// menu; timers clear only their own arming, and a quiet right
    /// lifecycle collapses back to idle separately.
    pub(super) menu_suppressed: Stored<Option<u64>>,

    /// The selection marquee's start in flow coordinates. The marquee binds
    /// it natively per frame, so it stays a painting handle while the
    /// lifecycle and its data live in the variant.
    pub(super) box_start_x: AnimatedValue,
    pub(super) box_start_y: AnimatedValue,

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
    pub(super) last_selection: Stored<Selection>,

    /// The gesture's auto-pan loop and the live pointer it reports.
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
    ///
    /// Every node box stays bound to the drag offset through its gate, so a
    /// gesture start changes bindings instead of rebuilding views.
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

/// Whether a finished follow loop still owns the live viewport.
///
/// Only the loop whose pan generation still runs may clear it: a stale loop
/// that wakes after a newer pan started, or after the pan ended into another
/// gesture, must not wipe the value the newer gesture just wrote. Idle and
/// non-pan gestures own nothing, so ending into them clears.
fn owns_live_viewport(current: Option<u64>, generation: u64) -> bool {
    current.is_none_or(|running| running == generation)
}

impl GestureState {
    /// Creates the gesture state and the connection hub, in setup order.
    #[expect(
        clippy::too_many_lines,
        reason = "setup order mirrors the reference: one block per signal group"
    )]
    pub(super) fn init(core: &CoreState, viewport: &ViewportState) -> Self {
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
            let loop_auto_total = loop_viewport_state.auto_total;
            let loop_auto_shift = loop_viewport_state.auto_shift;
            let loop_auto_x = loop_viewport_state.auto_x;
            let loop_auto_y = loop_viewport_state.auto_y;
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
                            let total = loop_auto_total.get_untracked();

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
                                loop_auto_shift.set(next);
                                loop_auto_x.set(px(next.x));
                                loop_auto_y.set(px(next.y));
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
            viewport,
            conn_x,
            conn_y,
            connection_state,
            page_origin,
            &start_auto_pan,
            &auto_pan_fold,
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
            pointer_focus,
            deletion_announced,
            focused_node,
            focused_edge,
            node_refs,
            last_selection,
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

/// Builds the [`MovePairing`] for a gesture burst on this view.
pub(super) fn pairing(state: &State) -> MovePairing {
    MovePairing::new(
        Rc::clone(&state.core.emit),
        state.gestures.gesture,
        Rc::clone(&state.gestures.generation),
    )
}

/// Updates the right-button lifecycle in place.
///
/// Reads the variant once and writes it back once, preserving every field
/// the update leaves alone; any other gesture stays untouched, and an
/// update that would change the variant is dropped. Callers bump the
/// monotonic clock themselves when the update must invalidate the deferred
/// menu timer.
pub(super) fn update_right_pan(gesture: Signal<Gesture>, update: impl FnOnce(&mut Gesture)) {
    let current = gesture.get_untracked();

    if !matches!(current, Gesture::RightPan { .. }) {
        return;
    }

    let mut next = current;
    update(&mut next);

    if matches!(next, Gesture::RightPan { .. }) {
        gesture.set(next);
    }
}

/// Commits a running selection box as its normal end does.
///
/// Clears the box, reports its `SelectionEnd`, and writes the coverage of
/// the rect from its start to `end`. A box selects nodes only, so the commit
/// clears the edge half and an edge selection always clears — the same
/// commit [`pan_end`] performs. Callers settle on this path; the
/// cancelled and locked paths keep their own restore logic in [`pan_end`].
fn commit_settled_box(state: &State, start: Point, base: &Selection, multi: bool, end: Point) {
    batch(|| clear_box(state));

    deferred_scope(
        state.core.cx,
        NshFlowViewEvent::SelectionEnd(PaneEvent { position: end }),
    );

    let rect = rect_from_points(start, end);
    let core = render_core_nodes(
        &state.core.placed.get_untracked(),
        state.core.elements_selectable.get_untracked(),
    );
    let mode: CoreSelectionMode = state.core.selection_mode.get_untracked().into();
    let covered: BTreeSet<String> = nodes_in_box(&core, rect, Point::default(), mode)
        .into_iter()
        .map(|node| node.id.clone())
        .collect();
    let next_nodes = box_selection(&base.nodes, covered, multi);

    apply_selection(
        state.core.controller.as_ref(),
        state.core.nodes,
        state.core.edges,
        state.core.selection,
        &Selection {
            nodes: next_nodes,
            edges: BTreeSet::new(),
        },
    );
}

/// Ends the running gesture before a new one claims the pointer.
///
/// A begin always settles first, so every announced `MoveStart` meets its
/// `MoveEnd` and the auto-pan loop never outlives its gesture. A running
/// box commits as its normal end does, ending where the new gesture begins
/// (`anchor`, in canvas-local screen points) — or, without one (a pinch
/// carries no position), at the last preview pointer. A moved touch box has
/// no pointer — the live translation is only available async — so settling
/// it restores the press-time selection instead of committing a zero-size
/// rect, exactly as a cancelled box end does; it still reports its
/// `SelectionEnd`, so every `SelectionStart` meets exactly one end. A running pan ends with lock
/// semantics: its auto-pan offset is reclaimed and folded, its live
/// translation is discarded, and it reports `MoveEnd` at the committed
/// viewport, exactly as a lock landing mid-pan does. A pinch, a wheel burst,
/// or a started right pan reports its `MoveEnd` at the committed viewport.
/// An unstarted, blocked, or suppressed right gesture never announced a
/// start, so it is simply replaced; `Idle` is a no-op.
pub(super) fn settle_running_gesture(state: &State, anchor: Option<Point>) {
    let moves = pairing(state);

    match state.gestures.gesture.get_untracked() {
        Gesture::Idle => {}
        Gesture::Box {
            start,
            pointer,
            base,
            multi,
            ..
        } => {
            let viewport = state.viewport.viewport.get_untracked();
            let auto_offset = (state.wiring.end_auto_pan)();
            state.viewport.live_viewport.set(None);

            let Some(screen) = anchor.or(pointer) else {
                // No position to place the marquee: restore the press-time
                // selection instead of committing a zero-size rect.
                batch(|| clear_box(state));

                deferred_scope(
                    state.core.cx,
                    NshFlowViewEvent::SelectionEnd(PaneEvent { position: start }),
                );
                apply_selection(
                    state.core.controller.as_ref(),
                    state.core.nodes,
                    state.core.edges,
                    state.core.selection,
                    base.as_ref(),
                );
                return;
            };

            let zoom = viewport.zoom;
            let scale = if zoom > 0.0 { zoom } else { 1.0 };
            let flow = viewport.screen_to_flow(screen);
            let end = Point {
                x: flow.x - auto_offset.x / scale,
                y: flow.y - auto_offset.y / scale,
            };
            commit_settled_box(state, start, &base, multi, end);
        }
        Gesture::Pan { .. } => {
            let _reclaimed = (state.wiring.end_auto_pan)();
            state.viewport.live_viewport.set(None);
            rest_pan_values(state);
            moves.cancel_pan(state.viewport.viewport.get_untracked());
        }
        Gesture::Pinch { .. } => {
            // A pan, box, or wheel superseding a native-visual pinch
            // resyncs the zoom node to the committed viewport before
            // cancelling, mirroring the lock branches: a native overshoot
            // must not leak into the next gesture's snapshot. Only
            // native-visual platforms bind the real zoom source, so only
            // they can overshoot: elsewhere the resync would emit a
            // duplicate ViewportChange for an already-committed viewport.
            let current = state.viewport.viewport.get_untracked();
            let settled =
                super::viewport::pinch_cancel_viewport(current, |v| (state.wiring.apply)(v));
            moves.cancel_pinch(settled);
        }
        Gesture::Wheel { generation } => {
            moves.wheel_end(generation, state.viewport.viewport.get_untracked());
        }
        Gesture::RightPan { .. } => {
            // A superseded drag still suppresses the release's menu, as if
            // the release itself had ended the pan: the platform reports the
            // menu on release either way.
            if moves.right_end(state.viewport.viewport.get_untracked()) {
                arm_suppression(state);
            }
        }
    }
}

/// Parks the pan scratch and the mirrored layer offset at rest.
///
/// Only a running pan's follow loop writes the mirror; every path that
/// leaves the pan state calls this so the layers show the committed
/// viewport exactly, with no leftover translation.
pub(super) fn rest_pan_values(state: &State) {
    state.viewport.gesture_x.set(0.0);
    state.viewport.gesture_y.set(0.0);
    state.viewport.gesture_offset_x.set(0.0);
    state.viewport.gesture_offset_y.set(0.0);
}

/// Clears a running box to idle and returns its gesture values to rest.
///
/// Only a box is cleared: a pan shares the same gesture signal, and the
/// locked pan end still reports its own `MoveEnd` after this runs.
fn clear_box(state: &State) {
    if matches!(state.gestures.gesture.get_untracked(), Gesture::Box { .. }) {
        state.gestures.gesture.set(Gesture::Idle);
    }

    rest_pan_values(state);
}

/// Settles a running primary pan where the pointer left the pane.
///
/// There is no mouse capture, so a drag that leaves the canvas ends at its
/// edge instead of waiting for a release the view will not hear. The live
/// viewport commits through the normal fold, the pair ends exactly once,
/// and the mirror freezes at rest: a later `pan_end` for the settled
/// gesture only cleans up and never commits the event's final offset, which
/// includes post-leave travel over the sidebar.
pub(super) fn settle_pan_at_leave(state: &State) -> bool {
    if !matches!(state.gestures.gesture.get_untracked(), Gesture::Pan { .. }) {
        return false;
    }

    let live = state
        .viewport
        .live_viewport
        .get_untracked()
        .unwrap_or_else(|| state.viewport.viewport.get_untracked());

    // The loop ends with the gesture; folding its total keeps the picture
    // where the live viewport already is, as a pan end folds it.
    (state.wiring.end_auto_pan)();
    state.viewport.live_viewport.set(None);

    let committed = (state.wiring.apply)(live);

    rest_pan_values(state);

    pairing(state).finish_pan(committed)
}

/// The root pan end: commits a background pan or a selection box.
///
/// Only a gesture this view claimed owns the auto-pan offset: a handle's
/// connection gesture ends on its own view.
#[expect(clippy::too_many_lines, reason = "one closure per pan event kind")]
pub(super) fn pan_end(state: &State) -> impl Fn(&PanEvent) + 'static {
    let state = state.clone();

    move |event: &PanEvent| {
        let moves = pairing(&state);
        // End the per-frame follow loop; the commit below is the last word.
        // Setting idle ends it: the loop only writes while its generation
        // still runs.
        state.viewport.live_viewport.set(None);
        let current = state.gestures.gesture.get_untracked();
        let started = matches!(current, Gesture::Pan { .. });
        let boxed = match current {
            Gesture::Box {
                start, base, multi, ..
            } => Some((start, base, multi)),
            _ => None,
        };
        let had_box = boxed.is_some();

        // Only a gesture this view claimed owns the auto-pan offset: a
        // handle's connection gesture ends on its own view.
        let auto_offset = if started || had_box {
            (state.wiring.end_auto_pan)()
        } else {
            Point::default()
        };

        if !input_allowed(state.core.interactive, state.core.interactive_prop) {
            let base = boxed
                .as_ref()
                .map_or_else(Selection::default, |(_, base, _)| (**base).clone());
            batch(|| clear_box(&state));

            if had_box {
                let point = Point {
                    x: f64::from(event.origin.x.0)
                        - state.gestures.page_origin.with(|origin| origin.x),
                    y: f64::from(event.origin.y.0)
                        - state.gestures.page_origin.with(|origin| origin.y),
                };
                let flow = state
                    .viewport
                    .viewport
                    .get_untracked()
                    .screen_to_flow(point);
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
                    state.core.selection,
                    &base,
                );
            }

            // The pan announced its start before the lock landed, so it
            // still reports its end at the viewport it reached.
            if started {
                moves.cancel_pan(state.viewport.viewport.get_untracked());
            }

            return;
        }

        if let Some((start, base, multi)) = boxed {
            let zoom = state.viewport.viewport.get_untracked().zoom;
            let scale = if zoom > 0.0 { zoom } else { 1.0 };
            let end = Point {
                x: start.x + (f64::from(event.value_x.unwrap_or(0.0)) - auto_offset.x) / scale,
                y: start.y + (f64::from(event.value_y.unwrap_or(0.0)) - auto_offset.y) / scale,
            };

            if event.cancelled {
                batch(|| clear_box(&state));

                deferred_scope(
                    state.core.cx,
                    NshFlowViewEvent::SelectionEnd(PaneEvent { position: end }),
                );

                // The box did not commit: restore the selection its preview
                // replaced.
                apply_selection(
                    state.core.controller.as_ref(),
                    state.core.nodes,
                    state.core.edges,
                    state.core.selection,
                    base.as_ref(),
                );
                return;
            }

            commit_settled_box(&state, start, &base, multi, end);
            return;
        }

        if !state.core.pan_on_drag.get_untracked() {
            // The prop flipped mid-gesture: end the running pan with lock
            // semantics, as a lock landing mid-pan would, and leave any
            // other gesture alone.
            if started {
                moves.cancel_pan(state.viewport.viewport.get_untracked());
            }

            rest_pan_values(&state);
            return;
        }

        // A gesture that began while the canvas was locked never announced
        // a start, so it reports nothing, not even an end.
        if !started {
            rest_pan_values(&state);
            return;
        }

        if event.cancelled {
            // A platform-cancelled pan reverts instead of committing: its
            // translation is discarded and the gesture reports only its end,
            // like the box and node-drag paths. Cancellation is
            // platform-generated: the headless harness only sends uncancelled
            // `PanEvent`, never `cancelled: true`, so no host test can
            // fabricate this event (see the cancelled-box note in `src/lib.rs`
            // ~:6420); the revert is covered by manual native verification.
            rest_pan_values(&state);
            moves.cancel_pan(state.viewport.viewport.get_untracked());
            return;
        }

        let current = state.viewport.viewport.get_untracked();
        let offset_x = f64::from(event.value_x.unwrap_or(0.0));
        let offset_y = f64::from(event.value_y.unwrap_or(0.0));
        let final_viewport = (state.wiring.apply)(Viewport {
            x: current.x + offset_x,
            y: current.y + offset_y,
            zoom: current.zoom,
        });

        // The viewport holds the gesture's translation now; the scratch and
        // the mirror return to zero for the next gesture.
        rest_pan_values(&state);

        moves.finish_pan(final_viewport);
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
    let end_edges = state.core.edges;
    let end_placement = state.core.placed;
    let end_origin = state.core.node_origin;
    let end_state = state.gestures.drag_state;
    let end_selection = state.core.selection;
    let end_dragging = state.gestures.dragging;
    let end_gates = state.gestures.gates;
    let end_viewport = state.viewport.viewport;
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
    let stop_selection = state.core.selection;
    let stop_cx = state.core.cx;
    let emit_stop = move |items: &[DragItem]| {
        let current = stop_nodes.get_untracked();
        let selected = stop_selection.get_untracked();
        let payload_nodes = selected_payloads(
            &current,
            |node| items.iter().any(|item| item.id == node.id),
            |node| selected.contains_node(&node.id),
        );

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
            super::super::refresh_nodes(
                end_controller.as_ref(),
                end_nodes,
                end_edges,
                end_selection,
            );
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
            super::super::refresh_nodes(
                end_controller.as_ref(),
                end_nodes,
                end_edges,
                end_selection,
            );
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
        super::super::refresh_nodes(end_controller.as_ref(), end_nodes, end_edges, end_selection);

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

        let viewport = state.viewport.viewport.get_untracked();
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
        let current = state.gestures.gesture.get_untracked();
        let in_box = matches!(current, Gesture::Box { .. });
        let panning = current.pans();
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
                .viewport
                .live_viewport
                .with(|previous| previous.as_ref() != Some(&next))
            {
                state.viewport.live_viewport.set(Some(next));
                pairing(&state).report_deferred(next);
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
/// it ends. The loop ends when the pan closes or a newer one starts; only the
/// loop whose generation still runs may clear the live viewport, so a stale
/// loop never wipes the value a newer pan just wrote. `live_viewport` stays a
/// separate signal rather than moving into the variant: it is rewritten every
/// frame, and folding it into the gesture would notify every gesture reader
/// per frame instead of only the viewport readers.
pub(super) fn follow_pan(state: &State, generation: u64) {
    let gesture_x = state.viewport.gesture_x;
    let gesture_y = state.viewport.gesture_y;
    let mirror_x = state.viewport.gesture_offset_x;
    let mirror_y = state.viewport.gesture_offset_y;
    let auto_x = state.viewport.auto_x;
    let auto_y = state.viewport.auto_y;
    let gesture = state.gestures.gesture;
    let viewport = state.viewport.viewport;
    let live = state.viewport.live_viewport;
    let moves = pairing(state);

    state.gestures.follow_owner.run(move || {
        spawn(async move {
            loop {
                next_frame().await;

                let running =
                    gesture.with_untracked(|current| *current == Gesture::Pan { generation });

                if !running {
                    // Only the owning generation may clear the live viewport:
                    // a stale loop that wakes after a newer pan started must
                    // not wipe the value that pan just wrote. Ending into
                    // idle or another gesture clears the stale value.
                    let current = gesture.with_untracked(|current| match current {
                        Gesture::Pan { generation } => Some(*generation),
                        _ => None,
                    });

                    if owns_live_viewport(current, generation) {
                        live.set(None);
                    }

                    break;
                }

                // The committed viewport holds the pan's origin: the offsets
                // are what the commit adds to it.
                let base = viewport.get_untracked();
                let gesture_part = Point {
                    x: f64::from(gesture_x.value().await),
                    y: f64::from(gesture_y.value().await),
                };
                let auto_part = Point {
                    x: f64::from(auto_x.value().await),
                    y: f64::from(auto_y.value().await),
                };
                let offset = Point {
                    x: gesture_part.x + auto_part.x,
                    y: gesture_part.y + auto_part.y,
                };

                // The pan may have ended while the values were read: a
                // superseded loop must not write the live viewport or report
                // after its MoveEnd, mirroring follow_drag's re-check above.
                // Its own end already cleared a stale viewport, and a newer
                // gesture owns the value now, so the loop just stops.
                if gesture.with_untracked(|current| *current != Gesture::Pan { generation }) {
                    break;
                }

                // Mirror the platform's translation into the offset the
                // layers bind, but only while this pan owns the drag: the
                // gesture signal gates the write synchronously, so a box, a
                // locked canvas, or a switched-off pan can never leak a raw
                // native offset into the picture for a frame.
                mirror_x.set(px(gesture_part.x));
                mirror_y.set(px(gesture_part.y));

                let next = Viewport {
                    x: base.x + offset.x,
                    y: base.y + offset.y,
                    zoom: base.zoom,
                };

                if live.with(|previous| previous.as_ref() != Some(&next)) {
                    live.set(Some(next));
                    moves.report(next);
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
    let auto_x = state.viewport.auto_x;
    let auto_y = state.viewport.auto_y;
    let zoom = state.viewport.zoom;
    let zoom_limits = state.core.limits;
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
    let selected = state.core.selection;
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
                // Mirrors the displayed zoom: the node exposes no value
                // read, so the source is read and clamped with the same
                // frozen bounds the display node was built from.
                let zoom_now = zoom_limits.clamp_zoom(f64::from(zoom.value().await));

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
                        selected,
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
    clippy::rc_buffer,
    reason = "a live report mirrors the commit's inputs plus the emitter; shared list needs Rc::make_mut"
)]
fn emit_live_drag(
    emit: &Rc<dyn Fn(NshFlowViewEvent)>,
    items: &[DragItem],
    pressed: Option<&str>,
    nodes: Signal<Rc<Vec<NodeRender>>>,
    placed: Memo<crate::components::flow_view::placement::PlacedNodes>,
    selected: Signal<Selection>,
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
                selected: selected_now.contains_node(&item.id),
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
    use nsh_core::element::reactive::{Entered, Runtime};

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
            owns_live_viewport(Some(7), 7),
            "the owning generation clears its own value"
        );
        assert!(
            owns_live_viewport(None, 7),
            "ending into idle clears the stale value"
        );
        assert!(
            !owns_live_viewport(Some(8), 7),
            "a stale loop leaves the newer pan's viewport alone"
        );
    }

    /// Records the pairing's `MoveStart`/`Move`/`MoveEnd` sequence.
    ///
    /// The runtime and its guard keep the thread's graph entered while the
    /// test owns the signal; callers hold both for the test's duration.
    fn recording_pairing(
        log: &Rc<RefCell<Vec<(char, Viewport)>>>,
    ) -> (MovePairing, Signal<Gesture>, Runtime, Entered) {
        let runtime = Runtime::default();
        let entered = runtime.enter();
        let logged = Rc::clone(log);
        let emit: Rc<dyn Fn(NshFlowViewEvent)> = Rc::new(move |event| {
            let (kind, viewport) = match event {
                NshFlowViewEvent::MoveStart(MoveEvent { viewport }) => ('S', viewport),
                NshFlowViewEvent::Move(MoveEvent { viewport }) => ('M', viewport),
                NshFlowViewEvent::MoveEnd(MoveEvent { viewport }) => ('E', viewport),
                other => panic!("only move events are recorded, got {other:?}"),
            };
            logged.borrow_mut().push((kind, viewport));
        });
        let gesture = signal(Gesture::Idle);
        let clock = Rc::new(Cell::new(0_u64));
        (
            MovePairing::new(emit, gesture, clock),
            gesture,
            runtime,
            entered,
        )
    }

    fn viewport_at(x: f64, y: f64, zoom: f64) -> Viewport {
        Viewport { x, y, zoom }
    }

    #[test]
    fn a_wheel_burst_brackets_exactly_one_start_and_end() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (moves, gesture, _runtime, _entered) = recording_pairing(&log);
        let first = viewport_at(0.0, 0.0, 1.0);
        let second = viewport_at(-10.0, -6.0, 1.02);

        let stale = moves.wheel_move(first);
        let generation = moves.wheel_move(second);

        assert_eq!(
            *log.borrow(),
            vec![('S', first), ('M', first), ('M', second)],
            "extending a burst reports moves without another start",
        );

        // A superseded timer generation ends quietly.
        assert!(
            !moves.wheel_end(stale, first),
            "a stale wheel timer stays a no-op",
        );
        assert!(log.borrow().len() == 3, "a stale end reports nothing");

        assert!(
            moves.wheel_end(generation, second),
            "the owning burst reports its end",
        );
        assert_eq!(
            *log.borrow(),
            vec![('S', first), ('M', first), ('M', second), ('E', second),],
            "one burst brackets exactly one start and one end",
        );
        assert_eq!(
            gesture.get_untracked(),
            Gesture::Idle,
            "the ended burst leaves no gesture running",
        );
    }

    #[test]
    fn a_pan_yields_to_a_pinch_with_balanced_pairs() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (moves, gesture, _runtime, _entered) = recording_pairing(&log);
        let pan_at = viewport_at(10.0, 20.0, 1.0);
        let settled_at = viewport_at(12.0, 22.0, 1.0);
        let pinch_from = viewport_at(12.0, 22.0, 1.0);
        let pinched_to = viewport_at(12.0, 22.0, 1.5);

        // Settle-before-open, as `settle_running_gesture` does for a pan: a
        // lock-style cancel first, then the new gesture opens.
        let _pan = moves.open_pan(pan_at);
        moves.cancel_pan(settled_at);
        moves.open_pinch(pinch_from, pinch_from);
        moves.finish_pinch(pinched_to);

        assert_eq!(
            *log.borrow(),
            vec![
                ('S', pan_at),
                ('E', settled_at),
                ('S', pinch_from),
                ('M', pinched_to),
                ('E', pinched_to),
            ],
            "a superseded pan ends before the pinch starts",
        );
        assert_eq!(
            gesture.get_untracked(),
            Gesture::Idle,
            "the finished pinch leaves no gesture running",
        );
    }

    #[test]
    fn ends_without_a_matching_start_stay_silent() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (moves, gesture, _runtime, _entered) = recording_pairing(&log);
        let viewport = viewport_at(0.0, 0.0, 1.0);

        assert!(
            !moves.finish_pan(viewport),
            "a pan end with no pan reports nothing",
        );
        assert!(
            !moves.cancel_pinch(viewport),
            "a pinch cancel with no pinch reports nothing",
        );
        assert!(
            !moves.wheel_end(7, viewport),
            "a wheel end with no burst reports nothing",
        );
        assert!(
            !moves.right_end(viewport),
            "a right end with no pan reports nothing",
        );
        assert!(
            !moves.right_begin(viewport),
            "a right begin with no armed pan reports nothing",
        );
        assert!(
            log.borrow().is_empty(),
            "no end without a start reports anything",
        );
        assert_eq!(
            gesture.get_untracked(),
            Gesture::Idle,
            "silent ends leave the gesture alone",
        );
    }

    #[test]
    fn a_right_pan_starts_once_and_ends_once() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (moves, gesture, _runtime, _entered) = recording_pairing(&log);
        let start = viewport_at(5.0, 5.0, 1.0);
        let end = viewport_at(30.0, 40.0, 1.0);
        gesture.set(Gesture::RightPan {
            pan: Some(RightPan {
                start: Point { x: 0.0, y: 0.0 },
                viewport: start,
                flow: Point { x: 0.0, y: 0.0 },
                tracking: false,
                moved: false,
                started: false,
            }),
            blocked: false,
            menu_generation: 1,
        });

        assert!(
            moves.right_begin(start),
            "the threshold crossing starts once"
        );
        assert!(!moves.right_begin(start), "a started pan starts only once");
        assert!(moves.right_end(end), "the release ends the started pan");
        assert!(!moves.right_end(end), "a second end stays a no-op");

        assert_eq!(
            *log.borrow(),
            vec![('S', start), ('E', end)],
            "one threshold start meets exactly one end",
        );
    }

    #[test]
    fn a_wheel_yields_to_a_pan_with_balanced_pairs() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (moves, gesture, _runtime, _entered) = recording_pairing(&log);
        let first = viewport_at(0.0, 0.0, 1.0);
        let second = viewport_at(-10.0, -6.0, 1.02);
        let settled_at = viewport_at(-10.0, -6.0, 1.02);
        let panned_to = viewport_at(110.0, 74.0, 1.02);

        // Settle-before-open, as `settle_running_gesture` does for a wheel:
        // the burst ends at its generation before the pan starts.
        moves.wheel_move(first);
        let generation = moves.wheel_move(second);
        moves.wheel_end(generation, settled_at);
        moves.open_pan(settled_at);
        moves.finish_pan(panned_to);

        assert_eq!(
            *log.borrow(),
            vec![
                ('S', first),
                ('M', first),
                ('M', second),
                ('E', settled_at),
                ('S', settled_at),
                ('M', panned_to),
                ('E', panned_to),
            ],
            "a superseded wheel ends before the pan starts",
        );
        assert_eq!(
            gesture.get_untracked(),
            Gesture::Idle,
            "the finished pan leaves no gesture running",
        );
    }

    #[test]
    fn a_started_right_drag_yields_to_a_pinch_with_balanced_pairs() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (moves, gesture, _runtime, _entered) = recording_pairing(&log);
        let start = viewport_at(5.0, 5.0, 1.0);
        let settled_at = viewport_at(30.0, 40.0, 1.0);
        let pinched_to = viewport_at(30.0, 40.0, 1.5);
        gesture.set(Gesture::RightPan {
            pan: Some(RightPan {
                start: Point { x: 0.0, y: 0.0 },
                viewport: start,
                flow: Point { x: 0.0, y: 0.0 },
                tracking: true,
                moved: true,
                started: true,
            }),
            blocked: false,
            menu_generation: 1,
        });

        // Settle-before-open, as `settle_running_gesture` does for a started
        // right drag: its end precedes the pinch's start.
        moves.right_end(settled_at);
        moves.open_pinch(settled_at, settled_at);
        moves.finish_pinch(pinched_to);

        assert_eq!(
            *log.borrow(),
            vec![
                ('E', settled_at),
                ('S', settled_at),
                ('M', pinched_to),
                ('E', pinched_to),
            ],
            "a superseded right drag ends before the pinch starts",
        );
        assert_eq!(
            gesture.get_untracked(),
            Gesture::Idle,
            "the finished pinch leaves no gesture running",
        );
    }

    #[test]
    fn a_second_pinch_open_keeps_the_first_start() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (moves, gesture, _runtime, _entered) = recording_pairing(&log);
        let first = viewport_at(10.0, 20.0, 1.0);
        let second = viewport_at(99.0, 99.0, 2.0);

        moves.open_pinch(first, first);
        moves.open_pinch(second, second);

        assert_eq!(
            *log.borrow(),
            vec![('S', first)],
            "a second open while a pinch runs reports nothing",
        );
        assert_eq!(
            gesture.get_untracked(),
            Gesture::Pinch {
                start: first,
                stepped: false,
            },
            "a second open keeps the first start and stays unstepped",
        );
    }

    #[test]
    fn a_second_pinch_finish_stays_silent() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (moves, gesture, _runtime, _entered) = recording_pairing(&log);
        let start = viewport_at(10.0, 20.0, 1.0);
        let end = viewport_at(10.0, 20.0, 1.5);

        moves.open_pinch(start, start);
        assert!(moves.finish_pinch(end), "the first finish closes the pair");
        assert!(
            !moves.finish_pinch(end),
            "a finish with no running pinch reports nothing",
        );
        assert!(
            !moves.cancel_pinch(end),
            "a cancel with no running pinch reports nothing",
        );

        assert_eq!(
            *log.borrow(),
            vec![('S', start), ('M', end), ('E', end)],
            "one pair brackets exactly one start, move and end",
        );
        assert_eq!(
            gesture.get_untracked(),
            Gesture::Idle,
            "the finished pinch leaves no gesture running",
        );
    }

    #[test]
    fn a_phase_end_followed_by_a_gesture_end_reports_once() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (moves, gesture, _runtime, _entered) = recording_pairing(&log);
        let start = viewport_at(10.0, 20.0, 1.0);
        let stepped_to = viewport_at(12.0, 22.0, 1.5);

        // A `PinchEvent::End` closes the stepped gesture from the committed
        // viewport; the later `GestureEvent` end finds no running pinch.
        moves.open_pinch(start, start);
        moves.mark_pinch_stepped();
        assert!(
            moves.finish_pinch(stepped_to),
            "the phase end closes the stepped pair",
        );
        assert!(
            !moves.finish_pinch(stepped_to),
            "the gesture end after it reports nothing",
        );

        assert_eq!(
            *log.borrow(),
            vec![('S', start), ('M', stepped_to), ('E', stepped_to)],
            "one gesture reports one pair across both end entries",
        );
        assert_eq!(
            gesture.get_untracked(),
            Gesture::Idle,
            "the closed pinch leaves no gesture running",
        );
    }

    #[test]
    fn an_unstepped_phase_end_closes_once_from_the_start() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (moves, gesture, _runtime, _entered) = recording_pairing(&log);
        let start = viewport_at(-10.0, 8.0, 1.0);

        // Every Move step dropped below the epsilon gate: `stepped` stays
        // false, so the phase end closes from the committed viewport, which
        // equals the start because no step applied. The real `edges::pinch`
        // closures take a full `State` (mod.rs `render` is the only
        // constructor: it needs a component `Scope` plus 67-field props, and
        // no test builds one), so the pairing level is the highest the
        // harness reaches; the stepped/unstepped branch itself is covered
        // here and the settle math in `pinch_settled_viewport`.
        moves.open_pinch(start, start);
        assert!(
            moves.finish_pinch(start),
            "the unstepped phase end closes the pair at the start viewport",
        );
        assert!(
            !moves.finish_pinch(start),
            "the gesture end after it reports nothing",
        );

        assert_eq!(
            *log.borrow(),
            vec![('S', start), ('M', start), ('E', start)],
            "one unstepped gesture reports one pair with no movement",
        );
        assert_eq!(
            gesture.get_untracked(),
            Gesture::Idle,
            "the closed pinch leaves no gesture running",
        );
    }

    #[test]
    fn pinch_step_marking_tracks_the_first_applied_move() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (moves, gesture, _runtime, _entered) = recording_pairing(&log);
        let start = viewport_at(-10.0, 8.0, 1.0);

        moves.open_pinch(start, start);
        assert_eq!(
            gesture.get_untracked(),
            Gesture::Pinch {
                start,
                stepped: false,
            },
            "a fresh pinch starts unstepped",
        );

        moves.mark_pinch_stepped();
        assert_eq!(
            gesture.get_untracked(),
            Gesture::Pinch {
                start,
                stepped: true,
            },
            "a successful step marks the pinch stepped",
        );

        // Marking with no running pinch stays a no-op.
        moves.finish_pinch(start);
        moves.mark_pinch_stepped();
        assert_eq!(
            gesture.get_untracked(),
            Gesture::Idle,
            "marking with no pinch leaves the gesture alone",
        );
        assert_eq!(
            log.borrow().len(),
            3,
            "open, move and end only: marking reports nothing itself",
        );
    }

    #[test]
    fn cloned_press_time_values_do_not_notify() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let base = Rc::new(Selection {
            nodes: BTreeSet::from(["a".to_owned()]),
            edges: BTreeSet::new(),
        });
        let gesture = signal(Gesture::Box {
            start: Point { x: 0.0, y: 0.0 },
            pointer: None,
            base: Rc::clone(&base),
            multi: false,
            preview: BTreeSet::new(),
        });
        let runs = Rc::new(Cell::new(0_u32));
        let probe = {
            let runs = Rc::clone(&runs);
            computed(move || {
                runs.set(runs.get() + 1);
                gesture.get()
            })
        };
        probe.get_untracked();
        let baseline = runs.get();

        // An identical write compares equal by identity and notifies no one.
        gesture.set(Gesture::Box {
            start: Point { x: 0.0, y: 0.0 },
            pointer: None,
            base: Rc::clone(&base),
            multi: false,
            preview: BTreeSet::new(),
        });
        probe.get_untracked();
        assert_eq!(
            runs.get(),
            baseline,
            "a no-change box write notifies no subscribers",
        );

        // A changed preview still notifies: only the press-time sets compare
        // by identity.
        gesture.set(Gesture::Box {
            start: Point { x: 0.0, y: 0.0 },
            pointer: None,
            base: Rc::clone(&base),
            multi: false,
            preview: BTreeSet::from(["a".to_owned()]),
        });
        probe.get_untracked();
        assert_eq!(
            runs.get(),
            baseline + 1,
            "a preview write notifies its subscribers",
        );

        // A fresh allocation notifies even with equal contents, so a
        // genuinely new box never goes unseen.
        gesture.set(Gesture::Box {
            start: Point { x: 0.0, y: 0.0 },
            pointer: None,
            base: Rc::new(base.as_ref().clone()),
            multi: false,
            preview: BTreeSet::from(["a".to_owned()]),
        });
        probe.get_untracked();
        assert_eq!(
            runs.get(),
            baseline + 2,
            "a fresh press-time value always notifies",
        );
    }

    #[test]
    fn press_time_values_compare_by_identity() {
        let base = Rc::new(Selection {
            nodes: BTreeSet::from(["a".to_owned()]),
            edges: BTreeSet::new(),
        });
        let boxed = || Gesture::Box {
            start: Point { x: 0.0, y: 0.0 },
            pointer: None,
            base: Rc::clone(&base),
            multi: false,
            preview: BTreeSet::new(),
        };

        assert_eq!(
            boxed(),
            boxed(),
            "cloned handles compare equal, so a no-change write notifies no one",
        );
        assert_ne!(
            boxed(),
            Gesture::Box {
                start: Point { x: 0.0, y: 0.0 },
                pointer: None,
                base: Rc::new(base.as_ref().clone()),
                multi: false,
                preview: BTreeSet::new(),
            },
            "a fresh set always notifies, even with equal contents",
        );
    }
}
