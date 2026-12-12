//! Live gesture mirroring: the touch samples, the running drag offsets the
//! layers follow, and the pan follow loop.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use nsh_core::prelude::*;
use nsh_core::{TouchEvent, TouchPhase};

use crate::components::geom::px;
use crate::core::viewport::{Point, Viewport};

use super::super::super::NshFlowViewEvent;
use super::super::super::emit::deferred;
use super::super::super::placement::NodeOffsets;
use super::super::State;
use super::lifecycle::{Gesture, owns_live_viewport, pairing};
use super::read_together;

/// What a live sample belongs to.
#[derive(Debug, Clone, Copy)]
pub(in super::super) enum LiveSource {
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
pub(in super::super) fn live_touch_handler(
    state: &State,
    source: LiveSource,
) -> impl Fn(&TouchEvent) + 'static {
    let state = state.clone();
    // The finger the gesture is about, and the flow point, page point and
    // zoom where it went down.
    let start: Cell<Option<(u32, Point, Point, f64)>> = Cell::new(None);

    move |event: &TouchEvent| {
        if !super::super::super::input_allowed(state.core.interactive, state.core.interactive_prop)
        {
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
    pub(in super::super) fn offsets(&self) -> NodeOffsets<'_> {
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
