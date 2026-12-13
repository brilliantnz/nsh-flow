//! Live gesture mirroring: the running drag offsets the layers follow,
//! and the pan follow loop.

use std::collections::BTreeSet;
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::components::geom::px;
use crate::core::viewport::{Point, Viewport};

use super::super::super::NodeBoxCommit;
use super::super::State;
use super::lifecycle::{Gesture, owns_live_viewport, pairing};
use super::read_together;

/// A running node drag as the layers around it follow it.
///
/// The commits are the per-item boxes the drag commit will write at the
/// gesture's current offset (snapped and clamped per item), so the folded
/// placed generation the layers read carries exactly the boxes the commit
/// lands on — no consumer applies its own offset arithmetic any more.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LiveDrag {
    /// The ids the drag carries: its set and everything below it.
    pub(crate) ids: Rc<BTreeSet<String>>,

    /// The committed boxes at the current offset, one per dragged item.
    #[expect(
        clippy::rc_buffer,
        reason = "the frame's commits are shared by every generation reader, never copied per read"
    )]
    pub(crate) commits: Rc<Vec<NodeBoxCommit>>,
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
pub(in super::super) fn follow_pan(state: &State, generation: u64) {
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
                // One round trip per iteration instead of one per value:
                // the reads are all issued before any is awaited. The
                // array holds gesture x, gesture y, auto x, auto y.
                let reads = read_together([
                    gesture_x.value(),
                    gesture_y.value(),
                    auto_x.value(),
                    auto_y.value(),
                ])
                .await;
                let gesture_part = Point {
                    x: f64::from(reads[0]),
                    y: f64::from(reads[1]),
                };
                let auto_part = Point {
                    x: f64::from(reads[2]),
                    y: f64::from(reads[3]),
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
