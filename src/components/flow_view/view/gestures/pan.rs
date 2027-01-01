//! Pane panning: the manual right-button pan, the resting pan values, and
//! the root pan end that commits a background pan or a selection box.

use nsh_core::prelude::*;

use crate::bridge::PaneEvent;
use crate::core::viewport::{Point, Viewport};

use super::super::super::emit::deferred_scope;
use super::super::super::selection::{Selection, apply_selection};
use super::super::super::{NshFlowViewEvent, input_allowed};
use super::super::State;
use super::lifecycle::{Gesture, Reports, pairing};
use super::selection::{clear_box, commit_settled_box};

/// A manual secondary-button pan.
///
/// There is no mouse capture, so the platform reports moves only while the
/// pointer stays over the canvas: the pan stops at its edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in super::super) struct RightPan {
    /// The pointer's canvas-local screen point where tracking began.
    pub(in super::super) start: Point,

    /// The viewport at that point, so the content stays under the cursor.
    pub(in super::super) viewport: Viewport,

    /// The press's flow point, for the deferred context menu.
    pub(in super::super) flow: Point,

    /// A move reported since the press; the menu must not open.
    pub(in super::super) tracking: bool,

    /// The pointer passed the pane drag threshold.
    pub(in super::super) moved: bool,

    /// `MoveStart` was emitted.
    pub(in super::super) started: bool,

    /// The listener presence captured when the pan was armed; its per-move
    /// `Move` reports are gated on it.
    pub(in super::super) reports: Reports,
}

/// Parks the pan scratch and the mirrored layer offset at rest.
///
/// Only a running pan's follow loop writes the mirror; every path that
/// leaves the pan state calls this so the layers show the committed
/// viewport exactly, with no leftover translation.
pub(in super::super) fn rest_pan_values(state: &State) {
    state.viewport.gesture_x.set(0.0);
    state.viewport.gesture_y.set(0.0);
    state.viewport.gesture_offset_x.set(0.0);
    state.viewport.gesture_offset_y.set(0.0);
}

/// Settles a running primary pan where the pointer left the pane.
///
/// There is no mouse capture, so a drag that leaves the canvas ends at its
/// edge instead of waiting for a release the view will not hear. The live
/// viewport commits through the normal fold, the pair ends exactly once,
/// and the mirror freezes at rest: a later `pan_end` for the settled
/// gesture only cleans up and never commits the event's final offset, which
/// includes post-leave travel over the sidebar.
pub(in super::super) fn settle_pan_at_leave(state: &State) -> bool {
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

    // Clear and commit together, as at a pan end: subscribers run once, at
    // the final rect, for this pair (the fold above still flushes first when
    // its total is nonzero), instead of once at the pre-commit viewport
    // between the two writes.
    let committed = batch(|| {
        state.viewport.live_viewport.set(None);
        (state.wiring.apply)(live)
    });

    rest_pan_values(state);

    pairing(state).finish_pan(committed)
}

/// The root pan end: commits a background pan or a selection box.
///
/// Only a gesture this view claimed owns the auto-pan offset: a handle's
/// connection gesture ends on its own view.
#[expect(clippy::too_many_lines, reason = "one closure per pan event kind")]
pub(in super::super) fn pan_end(state: &State) -> impl Fn(&PanEvent) + 'static {
    let state = state.clone();

    move |event: &PanEvent| {
        let moves = pairing(&state);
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

        // Each branch below clears the live viewport before its own writes:
        // the commit branch batches the clear with its apply, so subscribers
        // run once at the final rect. Setting the gesture idle (finish,
        // cancel, or clear_box) is what ends the follow loop; it only
        // writes while its generation still runs.
        if !input_allowed(state.core.interactive, state.core.interactive_prop) {
            let base = boxed
                .as_ref()
                .map_or_else(Selection::default, |(_, base, _)| (**base).clone());
            batch(|| {
                state.viewport.live_viewport.set(None);
                clear_box(&state);
            });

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
                    NshFlowViewEvent::SelectionEnd(PaneEvent {
                        position: flow.into(),
                    }),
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
                batch(|| {
                    state.viewport.live_viewport.set(None);
                    clear_box(&state);
                });

                deferred_scope(
                    state.core.cx,
                    NshFlowViewEvent::SelectionEnd(PaneEvent {
                        position: end.into(),
                    }),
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

            batch(|| {
                state.viewport.live_viewport.set(None);
                commit_settled_box(&state, start, &base, multi, end);
            });
            return;
        }

        if !state.core.pan_on_drag.get_untracked() {
            state.viewport.live_viewport.set(None);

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
            state.viewport.live_viewport.set(None);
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
            state.viewport.live_viewport.set(None);
            rest_pan_values(&state);
            moves.cancel_pan(state.viewport.viewport.get_untracked());
            return;
        }

        let current = state.viewport.viewport.get_untracked();
        let offset_x = f64::from(event.value_x.unwrap_or(0.0));
        let offset_y = f64::from(event.value_y.unwrap_or(0.0));

        // Clear and commit together: subscribers run once, at the final
        // rect, for this pair (the fold above still flushes first when its
        // total is nonzero), instead of once at the pre-commit viewport
        // between the two writes.
        let final_viewport = batch(|| {
            state.viewport.live_viewport.set(None);
            (state.wiring.apply)(Viewport {
                x: current.x + offset_x,
                y: current.y + offset_y,
                zoom: current.zoom,
            })
        });

        // The viewport holds the gesture's translation now; the scratch and
        // the mirror return to zero for the next gesture.
        rest_pan_values(&state);

        moves.finish_pan(final_viewport);
    }
}
