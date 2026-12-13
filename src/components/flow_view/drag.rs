//! Drag, move and viewport-apply helpers for the flow canvas.
//!
//! A drag gesture moves its set by a shared flow-space offset, snapped and
//! clamped; a keyboard move builds the same commits through its target.
//! Applying visuals moves the animated layers and records the viewport.

use super::payload::node_draggable;
use super::placement::{PlacedNodes, place_nodes};
use super::selection::{Selection, commit_selection};
use super::{
    AnimatedValue, BTreeMap, ControllerHandle, DEFAULT_SNAP_GRID, DragItem, DragState,
    NodeBoxCommit, NodeRender, Rect, Signal, Size, Stored, VIEWPORT_ANIMATION_MS, VIEWPORT_EASING,
    Viewport, batch, commit_boxes, extent_box,
};
use crate::components::geom::px;
use crate::core::viewport::{Point, clamp_axis, snap_to};
use std::collections::HashMap;
use std::rc::Rc;

/// Selects the pressed node and clears every other selection, writing the
/// value at once and the controller at commit.
///
/// The payload flags are deliberately left for the drag end: the node layer
/// must not change while the native pan is running, and stamping them here
/// would rebuild the views the pan claimed. The border and accessibility
/// state are bindings of the value and follow at once; the commit carries
/// the same flags the end refreshes the layer with.
pub(super) fn select_pressed_node(
    controller: Option<&ControllerHandle>,
    selection: Signal<Selection>,
    pressed: &str,
    select: bool,
) {
    let mut next = Selection::default();
    if select {
        next.nodes.insert(pressed.to_owned());
    }

    selection.set(next.clone());
    commit_selection(controller, &next);
}

/// The flow-space offset a drag applies to every item: the pointer's screen
/// motion over the zoom, snapped from the first item.
///
/// The first item is the reference, as the reference implementation's
/// multi-drag snap offset is. Extent clamping stays per item in
/// [`drag_commits`], so the commit keeps exactly the per-node result it had
/// before the live layer existed.
pub(super) fn drag_offset(
    items: &[DragItem],
    screen: Point,
    zoom: f64,
    snap: bool,
    grid: Option<Point>,
) -> Point {
    let grid = grid.unwrap_or(DEFAULT_SNAP_GRID);
    let mut offset = Point {
        x: screen.x / zoom,
        y: screen.y / zoom,
    };

    let Some(reference) = items.first() else {
        return offset;
    };

    if snap {
        offset = Point {
            x: snap_to(reference.x + offset.x, grid.x) - reference.x,
            y: snap_to(reference.y + offset.y, grid.y) - reference.y,
        };
    }

    offset
}

/// The live preview's offset: [`drag_offset`] with the reference box's own
/// extent clamp, so the last live frame matches that node's commit.
///
/// Other carried boxes keep the shared offset; each is clamped again at the
/// commit, which is the authority.
pub(super) fn live_drag_offset(
    items: &[DragItem],
    placed: &PlacedNodes,
    screen: Point,
    zoom: f64,
    snap: bool,
    grid: Option<Point>,
    extent: Option<Rect>,
) -> Point {
    let mut offset = drag_offset(items, screen, zoom, snap, grid);
    let Some(reference) = items.first() else {
        return offset;
    };
    let Some(entry) = placed.get(&reference.id) else {
        return offset;
    };
    let bounds = entry.rect;

    let clamp = match entry.payload.extent {
        Some(_) => extent_box(entry.payload, placed),
        None => extent,
    };

    if let Some(clamp) = clamp {
        offset = Point {
            x: clamp_axis(
                reference.x + offset.x,
                clamp.x,
                clamp.x + clamp.width - bounds.width,
            ) - reference.x,
            y: clamp_axis(
                reference.y + offset.y,
                clamp.y,
                clamp.y + clamp.height - bounds.height,
            ) - reference.y,
        };
    }

    offset
}

/// The flow boxes a committed drag writes: the base position plus the
/// gesture's flow-space offset, snapped and clamped.
pub(super) fn drag_commits(
    items: &[DragItem],
    placed: &PlacedNodes,
    screen: Point,
    zoom: f64,
    snap: bool,
    grid: Option<Point>,
    extent: Option<Rect>,
) -> Vec<NodeBoxCommit> {
    let offset = drag_offset(items, screen, zoom, snap, grid);

    items
        .iter()
        .filter_map(|item| {
            let entry = placed.get(&item.id)?;
            let bounds = entry.rect;
            let mut x = item.x + offset.x;
            let mut y = item.y + offset.y;

            // A node that names its own extent is clamped by it alone; only a
            // node without one follows the view's rectangle, as the reference
            // resolves a per-node extent first.
            let clamp = match entry.payload.extent {
                Some(_) => extent_box(entry.payload, placed),
                None => extent,
            };

            if let Some(clamp) = clamp {
                x = clamp_axis(x, clamp.x, clamp.x + clamp.width - bounds.width);
                y = clamp_axis(y, clamp.y, clamp.y + clamp.height - bounds.height);
            }

            Some(NodeBoxCommit {
                id: item.id.clone(),
                x,
                y,
                width: None,
                height: None,
            })
        })
        .collect()
}

/// The nodes a keyboard move targets, and the switches it commits with.
///
/// The keyboard branch builds one of these and calls
/// [`MoveTarget::move_selected`] with a flow-space delta; drawing the commit
/// through the controller keeps the same path a drag uses.
pub(super) struct MoveTarget {
    pub(super) controller: Option<ControllerHandle>,
    #[expect(
        clippy::rc_buffer,
        reason = "shared list needs Rc::make_mut for copy-on-write commits"
    )]
    pub(super) nodes: Signal<Rc<Vec<NodeRender>>>,
    pub(super) node_origin: Point,
    pub(super) selection: Signal<Selection>,
    pub(super) draggable: bool,
    pub(super) snap: bool,
    pub(super) grid: Option<Point>,
    pub(super) extent: Option<Rect>,
}

impl MoveTarget {
    /// Moves the selected nodes by (`dx`, `dy`) flow points times `factor`.
    ///
    /// With snapping on, one press moves by whole grid cells; the committed
    /// position also snaps, so a node already off the grid lands on it. The
    /// whole node box stays inside `extent`.
    pub(super) fn move_selected(&self, dx: f64, dy: f64, factor: f64) -> Option<NodeBoxCommit> {
        let payload = self.nodes.get_untracked();
        let placed = place_nodes(Rc::clone(&payload), self.node_origin);
        let commits = move_commits(
            &placed,
            &self.selection.get_untracked(),
            dx,
            dy,
            factor,
            self.snap,
            self.grid,
            self.extent,
            self.draggable,
        );

        let first = commits.first().cloned();

        if !commits.is_empty() {
            commit_boxes(
                self.controller.as_ref(),
                self.nodes,
                &commits,
                &placed,
                self.node_origin,
            );
        }

        first
    }
}

/// The commits a keyboard move writes: the selected nodes shifted by the
/// delta, snapped and clamped like a drag commit.
#[expect(
    clippy::too_many_arguments,
    reason = "a move carries its base step, factor, and commit switches"
)]
pub(super) fn move_commits(
    placed: &PlacedNodes,
    selection: &Selection,
    dx: f64,
    dy: f64,
    factor: f64,
    snap: bool,
    grid: Option<Point>,
    extent: Option<Rect>,
    global_draggable: bool,
) -> Vec<NodeBoxCommit> {
    let items: Vec<DragItem> = placed
        .iter()
        .filter(|entry| selection.contains_node(&entry.payload.id))
        .filter(|entry| node_draggable(entry.payload, global_draggable))
        .map(|entry| DragItem {
            id: entry.payload.id.clone(),
            x: entry.rect.x,
            y: entry.rect.y,
        })
        .collect();

    let grid = grid.unwrap_or(DEFAULT_SNAP_GRID);
    let (dx, dy) = if snap {
        let step_x = if grid.x > 0.0 {
            grid.x
        } else {
            DEFAULT_SNAP_GRID.x
        };
        let step_y = if grid.y > 0.0 {
            grid.y
        } else {
            DEFAULT_SNAP_GRID.y
        };

        // One press is a whole cell, and Shift multiplies the cells.
        (
            snap_move(dx, step_x) * step_x * factor,
            snap_move(dy, step_y) * step_y * factor,
        )
    } else {
        (dx * factor, dy * factor)
    };

    drag_commits(
        &items,
        placed,
        Point { x: dx, y: dy },
        1.0,
        snap,
        Some(grid),
        extent,
    )
}

/// The number of grid cells a move takes: the nearest whole step, at least
/// one cell for any non-zero request.
fn snap_move(delta: f64, step: f64) -> f64 {
    if delta == 0.0 {
        return 0.0;
    }

    let steps = (delta / step).round();

    if steps == 0.0 { delta.signum() } else { steps }
}

/// Converts one committed absolute box back to the payload's position.
///
/// The payload position is the box corner minus the parent's placed corner
/// plus the node's origin fraction of its own size. A parent that is also
/// committed contributes its committed corner, so a parent and its dragged
/// child keep their relative offset.
pub(super) fn payload_position(
    commit: &NodeBoxCommit,
    commits: &HashMap<&str, &NodeBoxCommit>,
    placed: &PlacedNodes,
    node_origin: Point,
) -> Point {
    let Some(entry) = placed.get(&commit.id) else {
        return Point {
            x: commit.x,
            y: commit.y,
        };
    };

    let parent_corner = entry.payload.parent_id.as_deref().and_then(|parent| {
        commits
            .get(parent)
            .map(|candidate| Point {
                x: candidate.x,
                y: candidate.y,
            })
            .or_else(|| {
                placed.get(parent).map(|candidate| Point {
                    x: candidate.rect.x,
                    y: candidate.rect.y,
                })
            })
    });

    let corner = parent_corner.unwrap_or_default();
    let origin = entry.payload.origin.unwrap_or(node_origin);
    let size = Size {
        width: commit.width.unwrap_or(entry.rect.width),
        height: commit.height.unwrap_or(entry.rect.height),
    };

    Point {
        x: commit.x - corner.x + size.width * origin.x,
        y: commit.y - corner.y + size.height * origin.y,
    }
}

/// Clears the drag set, closes every node's gate, and puts the shared
/// platform-written offset and every per-node offset back at zero.
///
/// The gates and offsets maps themselves are retained across drags for
/// reuse (mounted nodes keep their entries between gestures); only
/// their values reset here, so a rest state reads all-zero.
pub(super) fn reset_drag(
    drag_x: AnimatedValue,
    drag_y: AnimatedValue,
    drag_state: Signal<Option<DragState>>,
    gates: Stored<BTreeMap<String, AnimatedValue>>,
    drag_offsets: Stored<BTreeMap<String, (AnimatedValue, AnimatedValue)>>,
    dragging: Stored<bool>,
) {
    batch(|| {
        drag_x.set(0.0);
        drag_y.set(0.0);
        drag_state.set(None);
        gates.with(|gates| {
            for gate in gates.values() {
                gate.set(0.0);
            }
        });
        drag_offsets.with(|offsets| {
            for (offset_x, offset_y) in offsets.values() {
                offset_x.set(0.0);
                offset_y.set(0.0);
            }
        });
        dragging.replace(false);
    });
}

/// Moves the layers to `next` and records it, without reporting it.
///
/// `animate` eases the three transform values into place for a discrete
/// change; a gesture applies its values directly so the layers never trail
/// the pointer. The viewport signal always takes the final value at once, so
/// readouts and culling see the committed state.
pub(super) fn apply_visuals(
    pan_x: AnimatedValue,
    pan_y: AnimatedValue,
    zoom: AnimatedValue,
    viewport: Signal<Viewport>,
    next: Viewport,
    animate: bool,
) {
    if animate {
        pan_x.timing(px(next.x), VIEWPORT_ANIMATION_MS, VIEWPORT_EASING);
        pan_y.timing(px(next.y), VIEWPORT_ANIMATION_MS, VIEWPORT_EASING);
        zoom.timing(px(next.zoom), VIEWPORT_ANIMATION_MS, VIEWPORT_EASING);
    } else {
        pan_x.set(px(next.x));
        pan_y.set(px(next.y));
        zoom.set(px(next.zoom));
    }

    viewport.set(next);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn placed_of(nodes: Vec<NodeRender>) -> (PlacedNodes, Vec<NodeRender>) {
        let placed = place_nodes(
            Rc::new(nodes.clone()),
            crate::core::viewport::Point::default(),
        );

        (placed, nodes)
    }

    #[test]
    fn drag_commits_add_the_flow_offset() {
        let items = vec![
            DragItem {
                id: "a".into(),
                x: 10.0,
                y: 20.0,
            },
            DragItem {
                id: "b".into(),
                x: 100.0,
                y: 200.0,
            },
        ];
        let (placed, _nodes) = placed_of(vec![
            NodeRender::new("a", 10.0, 20.0, "A"),
            NodeRender::new("b", 100.0, 200.0, "B"),
        ]);

        let commits = drag_commits(
            &items,
            &placed,
            Point { x: 40.0, y: 20.0 },
            1.0,
            false,
            None,
            None,
        );
        let written: Vec<(String, f64, f64)> = commits
            .iter()
            .map(|commit| (commit.id.clone(), commit.x, commit.y))
            .collect();
        assert_eq!(
            written,
            vec![
                ("a".to_string(), 50.0, 40.0),
                ("b".to_string(), 140.0, 220.0),
            ],
            "every node must move by the same flow-space offset",
        );
    }

    #[test]
    fn drag_commits_snap_and_keep_relative_offsets() {
        let items = vec![
            DragItem {
                id: "a".into(),
                x: 10.0,
                y: 20.0,
            },
            DragItem {
                id: "b".into(),
                x: 100.0,
                y: 200.0,
            },
        ];
        let (placed, _nodes) = placed_of(vec![
            NodeRender::new("a", 10.0, 20.0, "A"),
            NodeRender::new("b", 100.0, 200.0, "B"),
        ]);
        let grid = Point { x: 20.0, y: 20.0 };

        let commits = drag_commits(
            &items,
            &placed,
            Point { x: 37.0, y: 23.0 },
            1.0,
            true,
            Some(grid),
            None,
        );
        let written: Vec<(String, f64, f64)> = commits
            .iter()
            .map(|commit| (commit.id.clone(), commit.x, commit.y))
            .collect();
        assert_eq!(
            written,
            vec![
                ("a".to_string(), 40.0, 40.0),
                ("b".to_string(), 130.0, 220.0),
            ],
            "the first node snaps and the second keeps the same offset",
        );
    }

    #[test]
    fn drag_commits_clamp_the_whole_box_inside_the_extent() {
        let items = vec![DragItem {
            id: "a".into(),
            x: 10.0,
            y: 20.0,
        }];
        let (placed, _nodes) = placed_of(vec![NodeRender::new("a", 10.0, 20.0, "A")]);
        let extent = Rect {
            x: 0.0,
            y: 0.0,
            width: 200.0,
            height: 100.0,
        };

        let commits = drag_commits(
            &items,
            &placed,
            Point { x: 500.0, y: 500.0 },
            1.0,
            false,
            None,
            Some(extent),
        );
        let written: Vec<(String, f64, f64)> = commits
            .iter()
            .map(|commit| (commit.id.clone(), commit.x, commit.y))
            .collect();
        assert_eq!(
            written,
            vec![("a".to_string(), 50.0, 44.0)],
            "the node's right and bottom edges must stop at the extent",
        );
    }

    #[test]
    fn drag_offset_is_the_raw_motion_without_snap_or_extent() {
        let items = [DragItem {
            id: "a".into(),
            x: 10.0,
            y: 20.0,
        }];
        let offset = drag_offset(&items, Point { x: 37.0, y: 23.0 }, 1.0, false, None);

        assert_eq!(offset, Point { x: 37.0, y: 23.0 });
    }

    #[test]
    fn drag_offset_snaps_the_reference_and_keeps_relative_offsets() {
        let items = [
            DragItem {
                id: "a".into(),
                x: 10.0,
                y: 20.0,
            },
            DragItem {
                id: "b".into(),
                x: 100.0,
                y: 200.0,
            },
        ];
        let (placed, _nodes) = placed_of(
            [
                NodeRender::new("a", 10.0, 20.0, "A"),
                NodeRender::new("b", 100.0, 200.0, "B"),
            ]
            .into(),
        );
        let grid = Some(Point { x: 20.0, y: 20.0 });
        let screen = Point { x: 37.0, y: 23.0 };

        let offset = drag_offset(&items, screen, 1.0, true, grid);
        assert_eq!(
            offset,
            Point { x: 30.0, y: 20.0 },
            "10,20 + 37,23 snaps to 40,40",
        );

        let commits = drag_commits(&items, &placed, screen, 1.0, true, grid, None);
        let written: Vec<(f64, f64)> = commits.iter().map(|commit| (commit.x, commit.y)).collect();
        assert_eq!(
            written,
            vec![(40.0, 40.0), (130.0, 220.0)],
            "the second node keeps the snapped offset",
        );
    }

    #[test]
    fn live_drag_offset_clamps_the_reference_box() {
        let items = [DragItem {
            id: "a".into(),
            x: 10.0,
            y: 20.0,
        }];
        let (placed, _nodes) = placed_of([NodeRender::new("a", 10.0, 20.0, "A")].into());
        let extent = Rect {
            x: 0.0,
            y: 0.0,
            width: 200.0,
            height: 100.0,
        };

        let offset = live_drag_offset(
            &items,
            &placed,
            Point { x: 100.0, y: 100.0 },
            1.0,
            false,
            None,
            Some(extent),
        );

        assert_eq!(
            offset,
            Point { x: 40.0, y: 24.0 },
            "the box stops at 50,44 from a base of 10,20",
        );
    }

    #[test]
    fn drag_offset_matches_the_commit_offset() {
        let items = [
            DragItem {
                id: "a".into(),
                x: 10.0,
                y: 20.0,
            },
            DragItem {
                id: "b".into(),
                x: 100.0,
                y: 200.0,
            },
        ];
        let (placed, _nodes) = placed_of(
            [
                NodeRender::new("a", 10.0, 20.0, "A"),
                NodeRender::new("b", 100.0, 200.0, "B"),
            ]
            .into(),
        );
        let screen = Point { x: 37.0, y: 23.0 };

        for (snap, grid) in [(false, None), (true, Some(Point { x: 20.0, y: 20.0 }))] {
            let offset = drag_offset(&items, screen, 1.0, snap, grid);
            let commits = drag_commits(&items, &placed, screen, 1.0, snap, grid, None);

            for (item, commit) in items.iter().zip(commits.iter()) {
                assert_eq!(
                    (commit.x, commit.y),
                    (item.x + offset.x, item.y + offset.y),
                    "the commit starts from the live offset",
                );
            }
        }
    }

    #[test]
    fn the_commit_clamps_each_item_on_its_own_box() {
        let items = [
            DragItem {
                id: "a".into(),
                x: 10.0,
                y: 20.0,
            },
            DragItem {
                id: "b".into(),
                x: 100.0,
                y: 20.0,
            },
        ];
        let mut narrow = NodeRender::new("b", 100.0, 20.0, "B");
        narrow.width = Some(20.0);
        let (placed, _nodes) = placed_of([NodeRender::new("a", 10.0, 20.0, "A"), narrow].into());
        let extent = Rect {
            x: 0.0,
            y: 0.0,
            width: 300.0,
            height: 200.0,
        };
        let screen = Point { x: 500.0, y: 0.0 };

        // The commit keeps the per-item clamp: the wide reference stops at
        // 150 and the narrow node at 280, as before the live layer existed.
        let commits = drag_commits(&items, &placed, screen, 1.0, false, None, Some(extent));
        assert_eq!((commits[0].x, commits[0].y), (150.0, 20.0));
        assert_eq!((commits[1].x, commits[1].y), (280.0, 20.0));

        // The live offset clamps the reference alone; it moves the preview
        // to the same 150 the commit writes.
        let live = live_drag_offset(&items, &placed, screen, 1.0, false, None, Some(extent));
        assert_eq!(live, Point { x: 140.0, y: 0.0 });
    }

    #[test]
    fn the_live_offset_can_lead_a_carried_box_until_the_commit() {
        let items = [
            DragItem {
                id: "a".into(),
                x: 10.0,
                y: 20.0,
            },
            DragItem {
                id: "b".into(),
                x: 100.0,
                y: 20.0,
            },
        ];
        let mut narrow = NodeRender::new("a", 10.0, 20.0, "A");
        narrow.width = Some(20.0);
        let wide = NodeRender::new("b", 100.0, 20.0, "B");
        let (placed, _nodes) = placed_of([narrow, wide].into());
        let extent = Rect {
            x: 0.0,
            y: 0.0,
            width: 300.0,
            height: 200.0,
        };
        let screen = Point { x: 500.0, y: 0.0 };

        // The narrow reference clamps to 280, so the live offset is 270; the
        // wide carried node paints at 370 while its commit clamps to 150.
        let live = live_drag_offset(&items, &placed, screen, 1.0, false, None, Some(extent));
        assert_eq!(live.x, 270.0);

        let commits = drag_commits(&items, &placed, screen, 1.0, false, None, Some(extent));
        assert_eq!(commits[0].x, 280.0);
        assert_eq!(commits[1].x, 150.0);
        assert!(
            items[1].x + live.x > commits[1].x,
            "a carried box may lead its own clamp until the commit",
        );
    }

    #[test]
    fn the_live_fold_clamps_a_carried_box_like_the_commit() {
        use crate::components::flow_view::placement::fold_live_boxes;

        let items = [
            DragItem {
                id: "a".into(),
                x: 10.0,
                y: 20.0,
            },
            DragItem {
                id: "b".into(),
                x: 100.0,
                y: 20.0,
            },
        ];
        let mut narrow = NodeRender::new("a", 10.0, 20.0, "A");
        narrow.width = Some(20.0);
        let wide = NodeRender::new("b", 100.0, 20.0, "B");
        let (placed, _nodes) = placed_of([narrow, wide].into());
        let extent = Rect {
            x: 0.0,
            y: 0.0,
            width: 300.0,
            height: 200.0,
        };
        let screen = Point { x: 500.0, y: 0.0 };

        let commits = drag_commits(&items, &placed, screen, 1.0, false, None, Some(extent));
        let carried = std::collections::BTreeSet::from(["a".to_owned(), "b".to_owned()]);
        let folded = fold_live_boxes(&placed, &carried, &commits);

        // The narrow reference clamps to 280 and the wide carried node to
        // 150: the folded live boxes are the commit boxes per item, where
        // the shared live offset alone would paint the carried node at 370.
        for commit in &commits {
            let folded_box = folded
                .box_of(&commit.id)
                .expect("every committed node is placed");

            assert_eq!(
                (folded_box.x, folded_box.y),
                (commit.x, commit.y),
                "the folded box of {} matches its commit",
                commit.id,
            );
        }

        assert_eq!(folded.box_of("b").map(|rect| rect.x), Some(150.0));
    }

    #[test]
    fn the_live_fold_moves_a_carried_descendant_by_its_ancestors_delta() {
        use crate::components::flow_view::placement::fold_live_boxes;

        // A parent at (10, 20) holding a child at relative (5, 5): the
        // child's absolute box is (15, 25) before any fold.
        let mut child = NodeRender::new("b", 5.0, 5.0, "B");
        child.parent_id = Some("a".to_owned());
        let (placed, _nodes) = placed_of(
            [
                NodeRender::new("a", 10.0, 20.0, "A"),
                child,
                NodeRender::new("c", 400.0, 20.0, "C"),
            ]
            .into(),
        );

        assert_eq!(
            placed.box_of("b").map(|rect| (rect.x, rect.y)),
            Some((15.0, 25.0)),
            "the child sits at its parent's corner plus its relative offset",
        );

        // Only the parent carries a commit — a child below a dragged
        // parent has no commit of its own, exactly as at drag start. An
        // unrelated node carries a different commit, so the child's
        // delta can only come from its own ancestor walk.
        let delta = Point { x: 50.0, y: 25.0 };
        let other_delta = Point { x: 100.0, y: 40.0 };
        let carried =
            std::collections::BTreeSet::from(["a".to_owned(), "b".to_owned(), "c".to_owned()]);
        let folded = fold_live_boxes(
            &placed,
            &carried,
            &[
                NodeBoxCommit {
                    id: "a".to_owned(),
                    x: 10.0 + delta.x,
                    y: 20.0 + delta.y,
                    width: None,
                    height: None,
                },
                NodeBoxCommit {
                    id: "c".to_owned(),
                    x: 400.0 + other_delta.x,
                    y: 20.0 + other_delta.y,
                    width: None,
                    height: None,
                },
            ],
        );

        assert_eq!(
            folded.box_of("b").map(|rect| (rect.x, rect.y)),
            Some((15.0 + delta.x, 25.0 + delta.y)),
            "the descendant follows its committed ancestor's delta",
        );
        assert_eq!(
            folded.delta_of("b"),
            Some(delta),
            "the descendant records the ancestor's delta",
        );
        assert_eq!(
            folded.delta_of("a"),
            Some(delta),
            "the committed parent records the same delta",
        );
        assert_eq!(
            folded.box_of("c").map(|rect| (rect.x, rect.y)),
            Some((400.0 + other_delta.x, 20.0 + other_delta.y)),
            "the unrelated node follows its own commit",
        );
        assert_eq!(
            folded.delta_of("c"),
            Some(other_delta),
            "the unrelated node records its own delta, not the child's",
        );
    }

    #[test]
    fn live_deltas_matches_the_commits() {
        use std::collections::BTreeSet;

        use crate::components::flow_view::placement::live_deltas;

        let items = [
            DragItem {
                id: "a".into(),
                x: 10.0,
                y: 20.0,
            },
            DragItem {
                id: "b".into(),
                x: 100.0,
                y: 20.0,
            },
        ];
        let mut narrow = NodeRender::new("a", 10.0, 20.0, "A");
        narrow.width = Some(20.0);
        let wide = NodeRender::new("b", 100.0, 20.0, "B");
        let (placed, _nodes) = placed_of([narrow, wide].into());
        let extent = Rect {
            x: 0.0,
            y: 0.0,
            width: 300.0,
            height: 200.0,
        };

        let commits = drag_commits(
            &items,
            &placed,
            Point { x: 500.0, y: 0.0 },
            1.0,
            false,
            None,
            Some(extent),
        );
        let carried = BTreeSet::from(["a".to_owned(), "b".to_owned()]);
        let deltas = live_deltas(&placed, &carried, &commits);

        // The exact per-item deltas the follow loop stamps into the
        // frames' offset pairs: reference 270, carried node 50.
        assert_eq!(
            deltas.get("a").copied(),
            Some(Point { x: 270.0, y: 0.0 }),
            "the reference delta is its clamped commit minus its base",
        );
        assert_eq!(
            deltas.get("b").copied(),
            Some(Point { x: 50.0, y: 0.0 }),
            "the carried delta is its own clamped commit minus its base",
        );
    }

    #[test]
    fn the_live_offset_divides_the_screen_motion_by_the_zoom() {
        let items = [DragItem {
            id: "a".into(),
            x: 10.0,
            y: 20.0,
        }];
        let (placed, _nodes) = placed_of([NodeRender::new("a", 10.0, 20.0, "A")].into());

        let offset = live_drag_offset(
            &items,
            &placed,
            Point { x: 100.0, y: 50.0 },
            2.0,
            false,
            None,
            None,
        );

        assert_eq!(offset, Point { x: 50.0, y: 25.0 });
    }

    #[test]
    fn toggling_snap_changes_the_next_offset() {
        let items = [DragItem {
            id: "a".into(),
            x: 10.0,
            y: 20.0,
        }];
        let screen = Point { x: 37.0, y: 23.0 };
        let grid = Some(Point { x: 20.0, y: 20.0 });

        let raw = drag_offset(&items, screen, 1.0, false, grid);
        let snapped = drag_offset(&items, screen, 1.0, true, grid);

        assert_ne!(raw, snapped);
        assert_eq!(snapped, Point { x: 30.0, y: 20.0 });
    }

    #[test]
    fn move_commits_shift_only_the_selected_nodes() {
        let (placed, _nodes) = placed_of(vec![
            NodeRender::new("a", 40.0, 60.0, "A"),
            NodeRender::new("b", 300.0, 60.0, "B"),
        ]);
        let selection = Selection {
            nodes: BTreeSet::from(["a".to_owned()]),
            ..Selection::default()
        };

        let commits = move_commits(&placed, &selection, 5.0, 5.0, 1.0, false, None, None, true);

        assert_eq!(commits.len(), 1, "only the selected node moves");
        assert_eq!(commits[0].id, "a");
        assert_eq!((commits[0].x, commits[0].y), (45.0, 65.0));
    }

    #[test]
    fn a_shifted_snap_move_takes_four_cells() {
        let (placed, _nodes) = placed_of(vec![NodeRender::new("a", 40.0, 60.0, "A")]);
        let selection = Selection {
            nodes: BTreeSet::from(["a".to_owned()]),
            ..Selection::default()
        };
        let grid = Point { x: 20.0, y: 20.0 };

        let commits = move_commits(
            &placed,
            &selection,
            5.0,
            0.0,
            4.0,
            true,
            Some(grid),
            None,
            true,
        );

        assert_eq!(
            (commits[0].x, commits[0].y),
            (120.0, 60.0),
            "a shifted press takes four cells, not one",
        );
    }

    #[test]
    fn a_keyboard_move_respects_the_drag_gates() {
        let mut locked = NodeRender::new("a", 40.0, 60.0, "A");
        locked.draggable = Some(false);
        let open = NodeRender::new("b", 300.0, 60.0, "B");
        let (placed, _nodes) = placed_of(vec![locked, open]);
        let selection = Selection {
            nodes: BTreeSet::from(["a".to_owned(), "b".to_owned()]),
            ..Selection::default()
        };

        let commits = move_commits(&placed, &selection, 5.0, 0.0, 1.0, false, None, None, true);
        assert_eq!(commits.len(), 1, "a node that forbids dragging stays");
        assert_eq!(commits[0].id, "b");

        let locked_globally =
            move_commits(&placed, &selection, 5.0, 0.0, 1.0, false, None, None, false);
        assert!(
            locked_globally.is_empty(),
            "a view that forbids dragging moves nothing",
        );
    }

    #[test]
    fn move_commits_snap_to_whole_cells() {
        let (placed, _nodes) = placed_of(vec![NodeRender::new("a", 40.0, 60.0, "A")]);
        let selection = Selection {
            nodes: BTreeSet::from(["a".to_owned()]),
            ..Selection::default()
        };
        let grid = Point { x: 20.0, y: 20.0 };

        let commits = move_commits(
            &placed,
            &selection,
            5.0,
            5.0,
            1.0,
            true,
            Some(grid),
            None,
            true,
        );

        assert_eq!(
            (commits[0].x, commits[0].y),
            (60.0, 80.0),
            "a press snaps the position to the next grid cell",
        );

        let commits = move_commits(
            &placed,
            &selection,
            0.0,
            0.0,
            1.0,
            true,
            Some(grid),
            None,
            true,
        );
        assert_eq!(
            (commits[0].x, commits[0].y),
            (40.0, 60.0),
            "a zero move does not jump to the grid",
        );
    }

    #[test]
    fn move_commits_clamp_the_whole_box_to_the_extent() {
        let (placed, _nodes) = placed_of(vec![NodeRender::new("a", 40.0, 60.0, "A")]);
        let selection = Selection {
            nodes: BTreeSet::from(["a".to_owned()]),
            ..Selection::default()
        };
        let extent = Rect {
            x: 0.0,
            y: 0.0,
            width: 250.0,
            height: 200.0,
        };

        let commits = move_commits(
            &placed,
            &selection,
            200.0,
            200.0,
            1.0,
            false,
            None,
            Some(extent),
            true,
        );

        assert_eq!(
            (commits[0].x, commits[0].y),
            (100.0, 144.0),
            "the node's right and bottom edges stop at the extent",
        );
    }
}
