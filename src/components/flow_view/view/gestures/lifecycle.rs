//! The gesture lifecycle one view owns: the [`Gesture`] state machine and
//! its `MoveStart`/`Move`/`MoveEnd` pairing.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::bridge::{MoveEvent, PaneEvent};
use crate::core::viewport::{Point, Viewport};

use super::super::super::NshFlowViewEvent;
use super::super::super::emit::deferred_scope;
use super::super::super::selection::{Selection, apply_selection};
use super::super::State;
use super::pan::{RightPan, rest_pan_values};
use super::selection::{clear_box, commit_settled_box};

/// The gesture lifecycle one view owns.
///
/// Every independent open flag collapsed here, so nonsense combinations are
/// unrepresentable: at most one gesture runs. Generations come from a single
/// monotonic clock, so a stale timer or a superseded gesture stays a no-op.
/// Reactive painting handles stay in [`ViewportState`](super::super::ViewportState);
/// this enum holds plain lifecycle data, read untracked except for the
/// marquee's tracked Box read.
#[derive(Debug, Clone)]
pub(in super::super) enum Gesture {
    /// No gesture runs.
    Idle,

    /// A background viewport pan; the live translation lives in
    /// `ViewportState` handles, the generation ends stale follow loops.
    Pan {
        /// The clock value when the pan opened; a superseded pan keeps its
        /// old value, so its end stays a no-op.
        generation: u64,

        /// The listener presence captured when the pan opened.
        reports: Reports,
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

        /// The listener presence captured when the burst opened; extending
        /// the burst keeps it.
        reports: Reports,
    },

    /// The secondary-button lifecycle: the running pan if any, the hit-test
    /// gate, and the deferred pane menu's generation. Menu suppression
    /// outlives the pan, so it lives apart in
    /// [`super::state::GestureState::menu_suppressed`] instead of in this
    /// variant.
    RightPan {
        /// The running pan, if one move over empty pane claimed it.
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

        /// The listener presence captured when the pinch opened.
        reports: Reports,
    },
}

/// Whether the host registered any handler for the component's events.
///
/// [`Scope::has_listeners`] answers for the whole event type, not one
/// variant: one handler for any [`NshFlowViewEvent`] variant (a Rust
/// `.on_*` builder or a TSX `on…` prop) counts, so a host hearing only
/// `MoveEnd` or `NodeDragStop` still opens the gate. The answer is captured
/// once when a gesture opens and rides the gesture itself: no frame pays
/// the query again, and a superseding gesture can never lend its own
/// capture to a running one. It is never reactive; presence only changes
/// when handlers are mounted or dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) struct Reports(bool);

impl Reports {
    /// Captures the presence of this component's event handlers.
    pub(in super::super) fn of(cx: Scope<NshFlowViewEvent>) -> Self {
        Self(cx.has_listeners())
    }

    /// Whether a listener exists: the gate for building per-frame payloads.
    pub(in super::super) fn any(self) -> bool {
        self.0
    }

    /// A capture for tests that drive a report path without a component
    /// scope.
    #[cfg(test)]
    pub(in super::super) fn for_test(listening: bool) -> Self {
        Self(listening)
    }
}

impl Gesture {
    /// Whether this is the pan of `generation`.
    pub(super) fn is_pan(&self, generation: u64) -> bool {
        matches!(self, Gesture::Pan { generation: running, .. } if *running == generation)
    }

    /// The report capture of a reporting gesture, if this one reports.
    fn reports(&self) -> Option<Reports> {
        match self {
            Gesture::Pan { reports, .. }
            | Gesture::Wheel { reports, .. }
            | Gesture::Pinch { reports, .. } => Some(*reports),
            Gesture::RightPan { pan: Some(pan), .. } => Some(pan.reports),
            _ => None,
        }
    }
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
            (
                Gesture::Pan {
                    generation: a,
                    reports: a_reports,
                },
                Gesture::Pan {
                    generation: b,
                    reports: b_reports,
                },
            )
            | (
                Gesture::Wheel {
                    generation: a,
                    reports: a_reports,
                },
                Gesture::Wheel {
                    generation: b,
                    reports: b_reports,
                },
            ) => a == b && a_reports == b_reports,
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
                    reports: a_reports,
                },
                Gesture::Pinch {
                    start: b,
                    stepped: b_stepped,
                    reports: b_reports,
                },
            ) => a == b && a_stepped == b_stepped && a_reports == b_reports,
            _ => false,
        }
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
pub(in super::super) struct MovePairing {
    emit: Rc<dyn Fn(NshFlowViewEvent)>,
    gesture: Signal<Gesture>,
    clock: Rc<Cell<u64>>,
}

impl MovePairing {
    /// Creates the pairing over the gesture signal and its monotonic clock.
    pub(in super::super) fn new(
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
    ///
    /// The gate reads the running gesture's captured presence: with no
    /// handler registered for the component's events the payload is never
    /// built. A call with no reporting gesture running (no capture) still
    /// emits, as before.
    pub(in super::super) fn report(&self, viewport: Viewport) {
        let reports = self.gesture.with_untracked(Gesture::reports);

        self.report_if(reports, viewport);
    }

    /// Emits one `Move` unless `reports` captured a host with no listener.
    fn report_if(&self, reports: Option<Reports>, viewport: Viewport) {
        if reports.is_some_and(|reports| !reports.any()) {
            return;
        }

        #[cfg(feature = "stats")]
        crate::stats::record_move_event();

        (self.emit)(NshFlowViewEvent::Move(MoveEvent {
            viewport: viewport.into(),
        }));
    }

    /// Opens a pan, superseding whatever ran; returns its generation for the
    /// follow loop.
    ///
    /// `reports` is the presence captured now, once for the whole pan: the
    /// follow loop and the final report read it off the gesture.
    pub(in super::super) fn open_pan(&self, viewport: Viewport, reports: Reports) -> u64 {
        let generation = self.fresh();
        self.gesture.set(Gesture::Pan {
            generation,
            reports,
        });
        (self.emit)(NshFlowViewEvent::MoveStart(MoveEvent {
            viewport: viewport.into(),
        }));
        generation
    }

    /// Closes a pan with its final `Move` and `MoveEnd`; a superseded or
    /// absent pan stays a no-op.
    ///
    /// The final `Move` reads the capture off the running pan before the
    /// variant clears, so it never borrows a just-opened gesture's.
    pub(in super::super) fn finish_pan(&self, viewport: Viewport) -> bool {
        let reports = self.gesture.with_untracked(|current| match current {
            Gesture::Pan { reports, .. } => Some(*reports),
            _ => None,
        });

        let Some(reports) = reports else {
            return false;
        };

        self.gesture.set(Gesture::Idle);
        self.report_if(Some(reports), viewport);
        (self.emit)(NshFlowViewEvent::MoveEnd(MoveEvent {
            viewport: viewport.into(),
        }));
        true
    }

    /// Closes a pan with only its `MoveEnd`, for a lock that lands
    /// mid-gesture; a superseded or absent pan stays a no-op.
    pub(in super::super) fn cancel_pan(&self, viewport: Viewport) -> bool {
        if !matches!(self.gesture.get_untracked(), Gesture::Pan { .. }) {
            return false;
        }

        self.gesture.set(Gesture::Idle);
        (self.emit)(NshFlowViewEvent::MoveEnd(MoveEvent {
            viewport: viewport.into(),
        }));
        true
    }

    /// Opens a pinch from the viewport it started at.
    ///
    /// A pinch that is already open stays untouched: the two pinch entries
    /// (`PinchEvent` phases and `GestureEvent` start) can both fire for one
    /// gesture on macOS and Linux, and the second must not restart the pair.
    /// `reports` is the presence captured now, once for the pinch; the
    /// second entry keeps the first capture.
    pub(in super::super) fn open_pinch(
        &self,
        start: Viewport,
        viewport: Viewport,
        reports: Reports,
    ) {
        if matches!(self.gesture.get_untracked(), Gesture::Pinch { .. }) {
            return;
        }

        self.gesture.set(Gesture::Pinch {
            start,
            stepped: false,
            reports,
        });
        (self.emit)(NshFlowViewEvent::MoveStart(MoveEvent {
            viewport: viewport.into(),
        }));
    }

    /// Marks the running pinch as stepped after a per-step zoom applied.
    ///
    /// A stepped gesture ends from the committed viewport; an unstepped one
    /// settles from its start and the gesture's cumulative factor. Any other
    /// gesture stays untouched.
    pub(in super::super) fn mark_pinch_stepped(&self) {
        let stepped = self.gesture.with_untracked(|current| match current {
            Gesture::Pinch { start, reports, .. } => Some(Gesture::Pinch {
                start: *start,
                stepped: true,
                reports: *reports,
            }),
            _ => None,
        });

        if let Some(stepped) = stepped {
            self.gesture.set(stepped);
        }
    }

    /// Closes a pinch with its final `Move` and `MoveEnd`; any other gesture
    /// stays a no-op.
    ///
    /// Like [`MovePairing::finish_pan`], the final `Move` reads the capture
    /// off the running pinch before the variant clears.
    pub(in super::super) fn finish_pinch(&self, viewport: Viewport) -> bool {
        let reports = self.gesture.with_untracked(|current| match current {
            Gesture::Pinch { reports, .. } => Some(*reports),
            _ => None,
        });

        let Some(reports) = reports else {
            return false;
        };

        self.gesture.set(Gesture::Idle);
        self.report_if(Some(reports), viewport);
        (self.emit)(NshFlowViewEvent::MoveEnd(MoveEvent {
            viewport: viewport.into(),
        }));
        true
    }

    /// Closes a pinch with only its `MoveEnd`, for a lock that lands
    /// mid-gesture; any other gesture stays a no-op.
    pub(in super::super) fn cancel_pinch(&self, viewport: Viewport) -> bool {
        if !matches!(self.gesture.get_untracked(), Gesture::Pinch { .. }) {
            return false;
        }

        self.gesture.set(Gesture::Idle);
        (self.emit)(NshFlowViewEvent::MoveEnd(MoveEvent {
            viewport: viewport.into(),
        }));
        true
    }

    /// Reports one wheel event, opening the burst with a `MoveStart` when no
    /// burst runs; returns the burst's generation for the idle timer.
    ///
    /// `reports` runs only when this opens a burst, so an extended burst
    /// neither re-queries presence nor replaces the capture it opened with:
    /// one burst across its debounce is one gesture.
    pub(in super::super) fn wheel_move(
        &self,
        viewport: Viewport,
        reports: impl FnOnce() -> Reports,
    ) -> u64 {
        let running = self.gesture.with_untracked(|current| match current {
            Gesture::Wheel { reports, .. } => Some(*reports),
            _ => None,
        });

        let generation = self.fresh();
        let reports = running.unwrap_or_else(reports);
        self.gesture.set(Gesture::Wheel {
            generation,
            reports,
        });

        if running.is_none() {
            (self.emit)(NshFlowViewEvent::MoveStart(MoveEvent {
                viewport: viewport.into(),
            }));
        }

        self.report_if(Some(reports), viewport);
        generation
    }

    /// Closes the wheel burst whose generation matches, after its idle
    /// debounce; a stale timer stays a no-op.
    pub(in super::super) fn wheel_end(&self, generation: u64, viewport: Viewport) -> bool {
        let running = self.gesture.with_untracked(|current| match current {
            Gesture::Wheel {
                generation: current,
                ..
            } => Some(*current),
            _ => None,
        });

        if running != Some(generation) {
            return false;
        }

        self.gesture.set(Gesture::Idle);
        (self.emit)(NshFlowViewEvent::MoveEnd(MoveEvent {
            viewport: viewport.into(),
        }));
        true
    }

    /// Marks a right pan started once it passes the drag threshold.
    pub(in super::super) fn right_begin(&self, viewport: Viewport) -> bool {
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

        (self.emit)(NshFlowViewEvent::MoveStart(MoveEvent {
            viewport: viewport.into(),
        }));
        true
    }

    /// Closes a started right pan with its `MoveEnd`, leaving the variant
    /// for the caller to replace; an unstarted or absent pan stays a
    /// no-op. Menu suppression is armed separately and outlives the pan.
    pub(in super::super) fn right_end(&self, viewport: Viewport) -> bool {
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

        (self.emit)(NshFlowViewEvent::MoveEnd(MoveEvent {
            viewport: viewport.into(),
        }));
        true
    }
}

/// Collapses a quiet right lifecycle back to idle.
///
/// A pan-less, unblocked right variant holds no gesture and no gate; it is
/// only waiting out the suppression timer or lingering after a claim, so
/// returning to `Idle` loses nothing. Callers collapse after they settle
/// the pan another way, keeping one canonical at-rest state.
pub(in super::super) fn collapse_quiet_right_pan(gesture: Signal<Gesture>) {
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
pub(in super::super) fn arm_suppression(state: &State) {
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

/// Whether a finished follow loop still owns the live viewport.
///
/// Only the loop whose pan generation still runs may clear it: a stale loop
/// that wakes after a newer pan started, or after the pan ended into another
/// gesture, must not wipe the value the newer gesture just wrote. Idle and
/// non-pan gestures own nothing, so ending into them clears.
pub(super) fn owns_live_viewport(current: Option<u64>, generation: u64) -> bool {
    current.is_none_or(|running| running == generation)
}

/// Builds the [`MovePairing`] for a gesture burst on this view.
pub(in super::super) fn pairing(state: &State) -> MovePairing {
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
pub(in super::super) fn update_right_pan(
    gesture: Signal<Gesture>,
    update: impl FnOnce(&mut Gesture),
) {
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
pub(in super::super) fn settle_running_gesture(state: &State, anchor: Option<Point>) {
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
                    NshFlowViewEvent::SelectionEnd(PaneEvent {
                        position: start.into(),
                    }),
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
                super::super::viewport::pinch_cancel_viewport(current, |v| (state.wiring.apply)(v));
            moves.cancel_pinch(settled);
        }
        Gesture::Wheel { generation, .. } => {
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

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use nsh_core::element::reactive::{Entered, Runtime};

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
            logged.borrow_mut().push((kind, viewport.into()));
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

        let stale = moves.wheel_move(first, || Reports(true));
        let generation = moves.wheel_move(second, || Reports(true));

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
        let _pan = moves.open_pan(pan_at, Reports(true));
        moves.cancel_pan(settled_at);
        moves.open_pinch(pinch_from, pinch_from, Reports(true));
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
                reports: Reports(true),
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
        moves.wheel_move(first, || Reports(true));
        let generation = moves.wheel_move(second, || Reports(true));
        moves.wheel_end(generation, settled_at);
        moves.open_pan(settled_at, Reports(true));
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
                reports: Reports(true),
            }),
            blocked: false,
            menu_generation: 1,
        });

        // Settle-before-open, as `settle_running_gesture` does for a started
        // right drag: its end precedes the pinch's start.
        moves.right_end(settled_at);
        moves.open_pinch(settled_at, settled_at, Reports(true));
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

        moves.open_pinch(first, first, Reports(true));
        moves.open_pinch(second, second, Reports(true));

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
                reports: Reports(true),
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

        moves.open_pinch(start, start, Reports(true));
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
        moves.open_pinch(start, start, Reports(true));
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
        moves.open_pinch(start, start, Reports(true));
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

        moves.open_pinch(start, start, Reports(true));
        assert_eq!(
            gesture.get_untracked(),
            Gesture::Pinch {
                start,
                stepped: false,
                reports: Reports(true),
            },
            "a fresh pinch starts unstepped",
        );

        moves.mark_pinch_stepped();
        assert_eq!(
            gesture.get_untracked(),
            Gesture::Pinch {
                start,
                stepped: true,
                reports: Reports(true),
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

    #[test]
    fn a_quiet_gesture_reports_no_move_but_keeps_its_pair() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (moves, gesture, _runtime, _entered) = recording_pairing(&log);
        let at = viewport_at(4.0, 8.0, 1.0);
        let later = viewport_at(20.0, 30.0, 1.2);

        // Presence is whole-event-type and captured at the start: a quiet
        // gesture still announces its start, skips every Move, and ends.
        moves.open_pan(at, Reports(false));
        moves.report(later);

        assert!(
            moves.finish_pan(later),
            "the quiet pan still closes its announced pair",
        );

        assert_eq!(
            *log.borrow(),
            vec![('S', at), ('E', later)],
            "a quiet gesture keeps MoveStart/MoveEnd and skips the Move payloads",
        );
        assert_eq!(
            gesture.get_untracked(),
            Gesture::Idle,
            "the finished pan leaves no gesture running",
        );
    }

    #[test]
    fn a_listening_gesture_reports_every_move() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (moves, gesture, _runtime, _entered) = recording_pairing(&log);
        let at = viewport_at(4.0, 8.0, 1.0);
        let mid = viewport_at(12.0, 18.0, 1.1);
        let later = viewport_at(20.0, 30.0, 1.2);

        moves.open_pan(at, Reports(true));
        moves.report(mid);
        assert!(moves.finish_pan(later));

        assert_eq!(
            *log.borrow(),
            vec![('S', at), ('M', mid), ('M', later), ('E', later)],
            "a listening gesture reports per frame and at its end",
        );
        assert_eq!(
            gesture.get_untracked(),
            Gesture::Idle,
            "the finished pan leaves no gesture running",
        );
    }

    #[test]
    fn an_extended_wheel_burst_keeps_the_capture_it_opened_with() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (moves, _gesture, _runtime, _entered) = recording_pairing(&log);
        let first = viewport_at(0.0, 0.0, 1.0);
        let second = viewport_at(-10.0, -6.0, 1.02);

        // The burst opens quiet; a later wheel event with a listening host
        // extends it, and the extension keeps the opening capture.
        moves.wheel_move(first, || Reports(false));
        let generation = moves.wheel_move(second, || Reports(true));
        moves.wheel_end(generation, second);

        assert_eq!(
            *log.borrow(),
            vec![('S', first), ('E', second)],
            "one burst keeps one capture across its debounce",
        );
    }

    #[test]
    fn a_second_pinch_open_keeps_the_first_capture() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (moves, gesture, _runtime, _entered) = recording_pairing(&log);
        let first = viewport_at(10.0, 20.0, 1.0);
        let second = viewport_at(99.0, 99.0, 2.0);
        let end = viewport_at(10.0, 20.0, 1.5);

        moves.open_pinch(first, first, Reports(false));
        moves.open_pinch(second, second, Reports(true));

        assert_eq!(
            gesture.with_untracked(|current| match current {
                Gesture::Pinch { reports, .. } => Some(*reports),
                _ => None,
            }),
            Some(Reports(false)),
            "the second entry keeps the first capture",
        );

        assert!(moves.finish_pinch(end));
        assert_eq!(
            *log.borrow(),
            vec![('S', first), ('E', end)],
            "the kept capture still gates the final move",
        );
    }

    #[test]
    fn a_quiet_right_pan_reports_no_move() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (moves, gesture, _runtime, _entered) = recording_pairing(&log);
        let start = viewport_at(5.0, 5.0, 1.0);
        let mid = viewport_at(20.0, 20.0, 1.0);
        let end = viewport_at(30.0, 40.0, 1.0);
        gesture.set(Gesture::RightPan {
            pan: Some(RightPan {
                start: Point { x: 0.0, y: 0.0 },
                viewport: start,
                flow: Point { x: 0.0, y: 0.0 },
                tracking: true,
                moved: true,
                started: true,
                reports: Reports(false),
            }),
            blocked: false,
            menu_generation: 1,
        });

        moves.report(mid);
        assert!(moves.right_end(end));

        assert_eq!(
            *log.borrow(),
            vec![('E', end)],
            "a quiet right pan reports no per-move payload",
        );
    }

    #[test]
    fn a_report_without_a_running_gesture_still_emits() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let (moves, _gesture, _runtime, _entered) = recording_pairing(&log);
        let at = viewport_at(1.0, 2.0, 1.0);

        // The documented fallback: no capture to read, so the report keeps
        // its old unconditional behavior instead of silently dropping.
        moves.report(at);

        assert_eq!(*log.borrow(), vec![('M', at)]);
    }
}
