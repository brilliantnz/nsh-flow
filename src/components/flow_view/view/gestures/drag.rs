//! Node dragging: the extent clamp on auto-pan, the drag end commit, and
//! the per-frame follow loop that mirrors a running drag.

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::bridge::{Extent, NodeDragEvent, NodeRender};
use crate::components::geom::px;
use crate::core::viewport::Point;

use super::super::super::NodeBoxCommit;
use super::super::super::drag::{drag_commits, payload_position, reset_drag};
use super::super::super::placement::{PlacedNodes, live_deltas, place_nodes};
use super::super::super::selection::{Selection, selected_payloads};
use super::super::super::{DragItem, NshFlowViewEvent, input_allowed};
use super::super::State;
use super::lifecycle::Reports;
use super::live::LiveDrag;
use super::read_together;

/// The position change that counts as the extent clamping an axis, rather
/// than rounding noise from the two offset computations.
const EXTENT_AXIS_EPSILON: f64 = 1e-9;

/// The auto-pan movement left after the dragged reference's extent clamp.
///
/// An axis the reference cannot move on is dropped, so the view does not run
/// away from a pinned node; the free axis keeps panning. The tolerance scales
/// with the coordinate, since a large flow point's rounding is not a clamp.
pub(super) fn extent_limited_movement(movement: Point, raw: Point, clamped: Point) -> Point {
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

/// The node drag end: commits the dragged boxes and reports the stop.
///
/// The end may reach a frame other than the pressed one; whichever arrives
/// first settles the gesture, and the next finds no state. The drag
/// announced its start, so every way it ends reports the matching stop with
/// the positions the nodes hold now.
#[expect(clippy::too_many_lines, reason = "one closure per drag end path")]
pub(in super::super) fn node_drag_end(
    state: &State,
    pressed: String,
) -> impl Fn(&PanEvent) + 'static {
    let end_nodes = state.core.nodes;
    let end_edges = state.core.edges;
    let end_placement = state.core.placed;
    let end_origin = state.core.node_origin;
    let end_state = state.gestures.drag_state;
    let end_selection = state.core.selection;
    let end_dragging = state.gestures.dragging;
    let end_gates = state.gestures.gates;
    let end_offsets = state.gestures.drag_offsets;
    let end_viewport = state.viewport.viewport;
    let end_snap_to_grid = state.core.props.snap_to_grid;
    let end_snap_grid = state.core.props.snap_grid;
    let end_extent = state.core.props.node_extent;
    let end_controller = state.core.controller.clone();
    let end_drag_x = state.gestures.drag_x;
    let end_drag_y = state.gestures.drag_y;
    let end_live = state.gestures.live_drag;
    let end_pending = Rc::clone(&state.core.pending_props_nodes);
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

        // Same multi gate as the per-frame `SelectionDrag` report (on the
        // drag items, not the payload length) so move and stop cannot
        // unpair if a node leaves the list mid-drag.
        if items.len() > 1 {
            // Per-move `SelectionDrag` reports already rode the follow
            // loop; the stop keeps its deferred transport alone.
            let stop_event = crate::bridge::SelectionDragEvent {
                nodes: payload_nodes,
            };
            super::super::super::emit::deferred_scope_seq(
                stop_cx,
                vec![NshFlowViewEvent::SelectionDragStop(stop_event)],
            );
        }
    };

    move |event: &PanEvent| {
        let Some(dragged) = end_state.get_untracked() else {
            batch(|| {
                end_drag_x.set(0.0);
                end_drag_y.set(0.0);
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
                end_state,
                end_gates,
                end_offsets,
                end_dragging,
            );
            super::super::super::apply_pending_props_nodes(end_nodes, &end_pending);
            super::super::super::refresh_nodes(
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
                end_state,
                end_gates,
                end_offsets,
                end_dragging,
            );
            super::super::super::apply_pending_props_nodes(end_nodes, &end_pending);
            super::super::super::refresh_nodes(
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
            Point {
                x: screen_x,
                y: screen_y,
            },
            zoom,
            end_snap_to_grid.get_untracked(),
            end_snap_grid.get_untracked().map(Into::into),
            end_extent
                .get_untracked()
                .and_then(Extent::rect)
                .map(Into::into),
        );

        // An app list written mid-drag settles first, so the commit writes
        // the dragged boxes into the app's latest list instead of the
        // stale pre-write one. The commits are absolute boxes and stay
        // valid either way, but the settled list gets a fresh placed
        // snapshot for the parent-relative conversion inside
        // `commit_boxes`; with nothing pending the pre-drag snapshot is
        // reused unchanged.
        let settled = super::super::super::apply_pending_props_nodes(end_nodes, &end_pending);
        let settled_placed;

        let commit_placed = if settled {
            settled_placed = place_nodes(end_nodes.get_untracked(), end_origin);
            &settled_placed
        } else {
            &end_placed
        };

        super::super::super::commit_boxes(
            end_controller.as_ref(),
            end_nodes,
            &commits,
            commit_placed,
            end_origin,
        );

        reset_drag(
            end_drag_x,
            end_drag_y,
            end_state,
            end_gates,
            end_offsets,
            end_dragging,
        );
        super::super::super::refresh_nodes(
            end_controller.as_ref(),
            end_nodes,
            end_edges,
            end_selection,
        );

        emit_stop(&dragged.items);
    }
}

/// Follows a running node drag for the layers that paint around it.
///
/// The node frames move through animated values the platform writes without
/// calling back. Reads per frame mirror them into a signal the edge and
/// label layers subscribe to, so edges stay attached to a dragged node
/// without waiting for the commit. The frame's commits are computed once
/// here: the shared pan translation, less the auto-pan correction, over
/// the zoom, snapped and clamped per item exactly as the commit writes
/// them. The live signal carries those commits into the folded placed
/// generation, and the per-frame report below reuses them, so the offset
/// work runs once per frame. Each carried node's frame reads its own
/// commit delta (descendants: their ancestor's) written into its
/// per-node offset pair, so every frame lands on the box the folded
/// generation carries — the reference item's is the same delta the
/// shared snapped branch has always written.
#[expect(
    clippy::too_many_lines,
    reason = "one frame loop ties the live reads to the painted offset and the report"
)]
pub(in super::super) fn follow_drag(
    state: &State,
    carried: Rc<BTreeSet<String>>,
    reports: Reports,
) {
    let drag_x = state.gestures.drag_x;
    let drag_y = state.gestures.drag_y;
    let auto_x = state.viewport.auto_x;
    let auto_y = state.viewport.auto_y;
    let zoom = state.viewport.zoom;
    let zoom_limits = state.core.limits;
    let drag_state = state.gestures.drag_state;
    let placed = state.core.placed;
    let snap = state.core.props.snap_to_grid;
    let grid = state.core.props.snap_grid;
    let extent = state.core.props.node_extent;
    let live = state.gestures.live_drag;
    let drag_offsets = state.gestures.drag_offsets;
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
            let mut last: Option<(Point, Rc<Vec<NodeBoxCommit>>)> = None;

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

                // One round trip per iteration instead of one per value:
                // the reads are all issued before any is awaited. The
                // array holds drag x, drag y, auto x, auto y, zoom.
                let reads = read_together([
                    drag_x.value(),
                    drag_y.value(),
                    auto_x.value(),
                    auto_y.value(),
                    zoom.value(),
                ])
                .await;

                let x = f64::from(reads[0]);
                let y = f64::from(reads[1]);
                let auto = Point {
                    x: f64::from(reads[2]),
                    y: f64::from(reads[3]),
                };
                // Mirrors the displayed zoom: the node exposes no value
                // read, so the source is read and clamped with the same
                // frozen bounds the display node was built from.
                let zoom_now = zoom_limits.clamp_zoom(f64::from(reads[4]));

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

                // One commit computation per frame: the folded generation
                // and the per-frame report both read these boxes, and the
                // node frames' snapped branch follows the reference
                // item's commit delta.
                let placed_now = placed.get_untracked();
                let snap_now = snap.get_untracked();
                let grid_now = grid.get_untracked().map(Into::into);
                let frame_commits = if zoom_now.is_finite() && zoom_now > 0.0 {
                    drag_commits(
                        &items,
                        &placed_now,
                        screen,
                        zoom_now,
                        snap_now,
                        grid_now,
                        extent
                            .get_untracked()
                            .and_then(Extent::rect)
                            .map(Into::into),
                    )
                } else {
                    Vec::new()
                };

                // No commit for the reference item this frame (it left
                // the placed snapshot, or the zoom is unusable): there is
                // no folded box to follow, so clear the live signal
                // instead of painting a raw offset that diverges from
                // the folded generation. The dedupe memory clears with
                // it, so the next committed frame always republishes.
                let Some(offset) = items.first().and_then(|reference| {
                    frame_commits
                        .iter()
                        .find(|commit| commit.id == reference.id)
                        .map(|commit| Point {
                            x: commit.x - reference.x,
                            y: commit.y - reference.y,
                        })
                }) else {
                    last = None;

                    // The frame channels zero with the generation, so
                    // the node frames never strand one step behind it.
                    batch(|| {
                        drag_offsets.with(|offsets| {
                            for (offset_x, offset_y) in offsets.values() {
                                offset_x.set(0.0);
                                offset_y.set(0.0);
                            }
                        });
                        live.set(None);
                    });
                    continue;
                };
                let commits = Rc::new(frame_commits);

                if last.as_ref().is_some_and(|(seen_offset, seen_commits)| {
                    *seen_offset == offset && **seen_commits == *commits
                }) {
                    continue;
                }

                last = Some((offset, Rc::clone(&commits)));

                // The frames' own deltas, from the same computation the
                // fold uses: every mounted node's pair takes its delta
                // (zero when the gesture does not carry it), so a carried
                // node clamped differently from the reference rides its
                // own clamped box.
                let deltas = live_deltas(&placed_now, &carried, &commits);
                let next = LiveDrag {
                    ids: Rc::clone(&carried),
                    commits: Rc::clone(&commits),
                };

                batch(|| {
                    drag_offsets.with(|offsets| {
                        for (id, (offset_x, offset_y)) in offsets.iter() {
                            if !carried.contains(id) {
                                continue;
                            }

                            let delta = deltas.get(id).copied().unwrap_or_default();
                            offset_x.set(px(delta.x));
                            offset_y.set(px(delta.y));
                        }
                    });
                    live.set(Some(next));
                });

                if zoom_now.is_finite() && zoom_now > 0.0 {
                    emit_live_drag(
                        &emit,
                        reports,
                        &items,
                        pressed.as_deref(),
                        &commits,
                        &placed_now,
                        selected,
                        node_origin,
                    );
                }
            }
        });
    });
}

/// Reports a running drag at its current positions.
///
/// The event carries the boxes the commit will write — the same commits
/// the follow frame computed for the folded generation, threaded in by
/// the caller — so a host that follows it tracks the gesture instead of
/// waiting for the release. Nothing is reported when the drag set is
/// empty or the pressed node left the list, and nothing is built at all
/// when `reports` captured a host with no listener: presence is
/// whole-event-type (one handler for any view event counts) and captured
/// once when the drag opened, so the gate costs one check per frame, not a
/// query.
#[expect(
    clippy::too_many_arguments,
    reason = "one report ties the frame's commits to its gate, drag set and payload sources"
)]
fn emit_live_drag(
    emit: &Rc<dyn Fn(NshFlowViewEvent)>,
    reports: Reports,
    items: &[DragItem],
    pressed: Option<&str>,
    commits: &[NodeBoxCommit],
    placed_now: &PlacedNodes,
    selected: Signal<Selection>,
    node_origin: Point,
) {
    if !reports.any() {
        return;
    }

    let Some(pressed) = pressed else {
        return;
    };

    let selected_now = selected.get_untracked();
    let mut commit_by_id: HashMap<&str, _> = HashMap::with_capacity(commits.len());

    for commit in commits {
        commit_by_id.entry(commit.id.as_str()).or_insert(commit);
    }

    // The pressed node is built once from its placed payload: it moves into
    // the event's `node` field, and the payload list below clones that one
    // built value into its own entry. When the pressed node left the list
    // (or lost its commit), nothing is reported, as before.
    let Some(pressed_entry) = placed_now.get(pressed) else {
        return;
    };
    let Some(pressed_commit) = commit_by_id.get(pressed) else {
        return;
    };
    let pressed_position = payload_position(pressed_commit, &commit_by_id, placed_now, node_origin);
    let node = NodeRender {
        x: pressed_position.x,
        y: pressed_position.y,
        selected: selected_now.contains_node(pressed),
        ..pressed_entry.payload.clone()
    };

    let payload: Vec<NodeRender> = items
        .iter()
        .filter_map(|item| {
            if item.id == pressed {
                return Some(node.clone());
            }

            let entry = placed_now.get(&item.id)?;
            let commit = commit_by_id.get(item.id.as_str())?;
            let position = payload_position(commit, &commit_by_id, placed_now, node_origin);

            Some(NodeRender {
                x: position.x,
                y: position.y,
                selected: selected_now.contains_node(&item.id),
                ..entry.payload.clone()
            })
        })
        .collect();

    #[cfg(feature = "stats")]
    crate::stats::record_node_drag_event();

    // A multi-node drag is also a selection drag: it reports per frame
    // from this same deduped path (the caller only reaches here on a
    // changed frame), with the same boxes. The stop pair at gesture end
    // carries only `SelectionDragStop` now.
    if items.len() > 1 {
        emit(NshFlowViewEvent::NodeDrag(NodeDragEvent {
            node,
            nodes: payload.clone(),
        }));

        #[cfg(feature = "stats")]
        crate::stats::record_selection_drag_event();

        emit(NshFlowViewEvent::SelectionDrag(
            crate::bridge::SelectionDragEvent { nodes: payload },
        ));
    } else {
        emit(NshFlowViewEvent::NodeDrag(NodeDragEvent {
            node,
            nodes: payload,
        }));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use nsh_core::element::reactive::Runtime;

    use super::*;

    #[test]
    fn a_quiet_drag_builds_no_payload() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();

        let nodes = Rc::new(vec![NodeRender::new("a", 10.0, 20.0, "Node A")]);
        let placed = place_nodes(Rc::clone(&nodes), Point::default());
        let selected = signal(Selection::default());
        let commits = vec![NodeBoxCommit {
            id: "a".to_owned(),
            x: 10.0,
            y: 20.0,
            width: None,
            height: None,
        }];
        let items = vec![DragItem {
            id: "a".to_owned(),
            x: 10.0,
            y: 20.0,
        }];
        let emitted = Rc::new(RefCell::new(Vec::new()));
        let emit: Rc<dyn Fn(NshFlowViewEvent)> = {
            let emitted = Rc::clone(&emitted);
            Rc::new(move |event| emitted.borrow_mut().push(event))
        };

        emit_live_drag(
            &emit,
            Reports::for_test(false),
            &items,
            Some("a"),
            &commits,
            &placed,
            selected,
            Point::default(),
        );
        assert!(
            emitted.borrow().is_empty(),
            "a quiet drag builds and queues no event",
        );

        emit_live_drag(
            &emit,
            Reports::for_test(true),
            &items,
            Some("a"),
            &commits,
            &placed,
            selected,
            Point::default(),
        );
        assert!(
            matches!(emitted.borrow().as_slice(), [NshFlowViewEvent::NodeDrag(_)]),
            "a listening drag reports its node: {:?}",
            emitted.borrow(),
        );
    }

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
}
