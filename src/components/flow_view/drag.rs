//! Drag, move and viewport-apply helpers for the flow canvas.
//!
//! A drag gesture moves its set by a shared flow-space offset, snapped and
//! clamped; a keyboard move builds the same commits through its target.
//! Applying visuals moves the animated layers and records the viewport.

use super::payload::node_draggable;
use super::placement::{PlacedNodes, place_nodes, placed_size};
use super::selection::{Selection, commit_selection};
use super::{
    AnimatedValue, BTreeMap, ControllerHandle, DEFAULT_SNAP_GRID, DragItem, DragState,
    NodeBoxCommit, NodeRender, Rect, Signal, Size, Stored, VIEWPORT_ANIMATION_MS, VIEWPORT_EASING,
    batch, commit_boxes, extent_box,
};
use crate::components::geom::px;
use crate::core::elements::NodeExtent;
use crate::core::viewport::{Point, Viewport, clamp_axis, is_positive_finite, snap_to};
use nsh_core::element::{LinkedSignal, reduce_motion, untracked};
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

/// The offset the auto-pan limiter compares against: [`drag_offset`] with
/// the reference box's own extent clamp, so an axis the extent pins stops
/// panning on that axis.
///
/// A parent-extent reference whose parent moves in the same gesture returns
/// the raw offset: the commit re-clamps it into the parent's committed box,
/// so gating on the placed pre-drag box would stall an axis the commit can
/// still move. Other carried boxes keep the shared offset; each is clamped
/// again at the commit, which is the authority.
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

    let parent_dragged = matches!(entry.payload.extent, Some(NodeExtent::Parent))
        && !entry.payload.expand_parent
        && entry
            .payload
            .parent_id
            .as_deref()
            .is_some_and(|parent| items.iter().any(|item| item.id == parent));
    if parent_dragged {
        return offset;
    }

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

/// A parent-extent item whose parent moves in the same gesture: the commit
/// is re-clamped against the parent's committed box in
/// [`clamp_into_dragged_parents`].
struct ParentReclamp {
    /// The item's committed box in [`drag_commits`]'s output.
    commit: usize,
    /// The parent's position in the input item slice.
    parent_item: usize,
    /// The parent's position in the placed snapshot, for its declared size.
    parent_placed: usize,
    /// The unclamped box corner (base plus shared offset), re-clamped each
    /// pass.
    raw_x: f64,
    raw_y: f64,
    /// The item's own placed size, the box the clamp keeps inside.
    width: f64,
    height: f64,
}

/// The flow boxes a committed drag writes: the base position plus the
/// gesture's flow-space offset, snapped and clamped.
///
/// A parent-extent node is clamped against its parent's box in two stages.
/// The first stage is the placed snapshot's box, as before, which is the
/// parent's pre-drag box. When the parent is itself being committed, a second
/// stage re-clamps the node into the parent's committed box instead: the
/// payload conversion in [`payload_position`] reads that same committed
/// corner, so clamping against the old one would destroy the child's
/// relative offset. Parents outside the drag set keep the first stage's
/// result unchanged.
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

    // The id index only serves the parent re-clamp below; a drag set with no
    // parent-extent item skips building it, so the common frame path stays
    // allocation-light.
    let has_parent_extent = items.iter().any(|item| {
        placed.get(&item.id).is_some_and(|entry| {
            matches!(entry.payload.extent, Some(NodeExtent::Parent)) && !entry.payload.expand_parent
        })
    });
    let item_index: HashMap<&str, usize> = if has_parent_extent {
        let mut index = HashMap::with_capacity(items.len());
        for (position, item) in items.iter().enumerate() {
            // First occurrence wins, matching the placed lookup's first
            // registration.
            index.entry(item.id.as_str()).or_insert(position);
        }
        index
    } else {
        HashMap::new()
    };

    let mut commits: Vec<NodeBoxCommit> = Vec::with_capacity(items.len());
    let mut commit_of_item: Vec<Option<usize>> = if has_parent_extent {
        vec![None; items.len()]
    } else {
        Vec::new()
    };
    let mut reclamps: Vec<ParentReclamp> = Vec::new();

    for (index, item) in items.iter().enumerate() {
        let Some(entry) = placed.get(&item.id) else {
            continue;
        };
        let bounds = entry.rect;
        let raw_x = item.x + offset.x;
        let raw_y = item.y + offset.y;
        let mut x = raw_x;
        let mut y = raw_y;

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

        if let Some(parent) = entry.payload.parent_id.as_deref()
            && matches!(entry.payload.extent, Some(NodeExtent::Parent))
            && !entry.payload.expand_parent
            && let Some(&parent_item) = item_index.get(parent)
            && let Some(parent_entry) = placed.get(parent)
        {
            reclamps.push(ParentReclamp {
                commit: commits.len(),
                parent_item,
                parent_placed: parent_entry.index,
                raw_x,
                raw_y,
                width: bounds.width,
                height: bounds.height,
            });
        }

        if has_parent_extent {
            commit_of_item[index] = Some(commits.len());
        }
        commits.push(NodeBoxCommit {
            id: item.id.clone(),
            x,
            y,
            width: None,
            height: None,
        });
    }

    clamp_into_dragged_parents(&mut commits, &commit_of_item, &reclamps, placed);

    commits
}

/// Re-clamps parent-extent commits into the committed box of a co-dragged
/// parent.
///
/// Iterates to a fixed point instead of sorting the items by depth: the
/// re-clamp only ever reads a parent's box, so a chain settles after one pass
/// per level, and `commits.len()` passes cover any chain the input can hold.
/// The bound guarantees termination even if malformed payloads form a parent
/// cycle (which [`PlacedNodes`] permits); a cycle may not settle, so the loop
/// exits after the bound with the last pass's boxes. Each pass clamps the raw
/// box, not the previous pass's result: that result was pinned to the parent's
/// pre-drag box, and re-clamping it into the new box would keep the pinned edge
/// instead of the child's own offset.
#[expect(
    clippy::float_cmp,
    reason = "the clamp is idempotent, so exact equality is the fixed-point test"
)]
fn clamp_into_dragged_parents(
    commits: &mut [NodeBoxCommit],
    commit_of_item: &[Option<usize>],
    reclamps: &[ParentReclamp],
    placed: &PlacedNodes,
) {
    if reclamps.is_empty() {
        return;
    }

    for _ in 0..commits.len() {
        let mut changed = false;

        for reclamp in reclamps {
            let Some(parent_commit) = commit_of_item.get(reclamp.parent_item).copied().flatten()
            else {
                continue;
            };
            let (corner_x, corner_y) = (commits[parent_commit].x, commits[parent_commit].y);
            let declared = placed_size(placed.at(reclamp.parent_placed).payload);
            // Drag commits never resize today, so the placed size is
            // authoritative; a future size-carrying reuse stays correct.
            let width = commits[parent_commit].width.unwrap_or(declared.width);
            let height = commits[parent_commit].height.unwrap_or(declared.height);

            let commit = &mut commits[reclamp.commit];
            let x = clamp_axis(reclamp.raw_x, corner_x, corner_x + width - reclamp.width);
            let y = clamp_axis(reclamp.raw_y, corner_y, corner_y + height - reclamp.height);

            if commit.x != x || commit.y != y {
                commit.x = x;
                commit.y = y;
                changed = true;
            }
        }

        if !changed {
            break;
        }
    }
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
        // A non-finite grid is not a usable step: it would turn the cell
        // count into an infinite offset and poison the committed box, so
        // it falls back to the default grid like a non-positive one.
        let step_x = if is_positive_finite(grid.x) {
            grid.x
        } else {
            DEFAULT_SNAP_GRID.x
        };
        let step_y = if is_positive_finite(grid.y) {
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
    let origin = entry.payload.origin.map_or(node_origin, Into::into);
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

/// Whether a viewport change eases its layers into place.
///
/// A gesture passes `false` and writes directly; a discrete change animates
/// only when asked for and motion is welcome. The animated-value timing
/// driver plays as written under reduced motion, so the platform setting
/// is applied here rather than left to the driver. The setting is read
/// lazily so a gesture frame never touches the ambient state.
fn viewport_animates(animate: bool, reduced_motion: impl FnOnce() -> bool) -> bool {
    animate && !reduced_motion()
}

/// Moves the animated layers to `next`, without recording it.
///
/// `animate` eases the three transform values into place for a discrete
/// change unless the user asked for less motion (see [`viewport_animates`]);
/// a gesture applies its values directly so the layers never trail the
/// pointer. The committed viewport signal records the final value at once
/// (see [`apply_visuals`]), so readouts and culling see the committed state.
pub(super) fn apply_layers(
    pan_x: AnimatedValue,
    pan_y: AnimatedValue,
    zoom: AnimatedValue,
    next: Viewport,
    animate: bool,
) {
    // reduce_motion() is a tracked ambient memo read; untracked keeps an
    // effect caller (the prop mirror) from subscribing and re-applying the
    // prop when the setting flips. A flip mid-ease does not cancel an
    // already-started driver; only later changes land at once.
    let ease = viewport_animates(animate, || untracked(reduce_motion));

    if ease {
        pan_x.timing(px(next.x), VIEWPORT_ANIMATION_MS, VIEWPORT_EASING);
        pan_y.timing(px(next.y), VIEWPORT_ANIMATION_MS, VIEWPORT_EASING);
        zoom.timing(px(next.zoom), VIEWPORT_ANIMATION_MS, VIEWPORT_EASING);
    } else {
        pan_x.set(px(next.x));
        pan_y.set(px(next.y));
        zoom.set(px(next.zoom));
    }
}

/// Moves the layers to `next` and records it, without reporting it.
///
/// A gesture, a fit or a controller write takes this path; the prop mirror
/// moves only the layers and lets the linked viewport signal follow the
/// prop. `animate` is described by [`apply_layers`].
pub(super) fn apply_visuals(
    pan_x: AnimatedValue,
    pan_y: AnimatedValue,
    zoom: AnimatedValue,
    viewport: LinkedSignal<Viewport>,
    committed: Stored<Viewport>,
    next: Viewport,
    animate: bool,
) {
    apply_layers(pan_x, pan_y, zoom, next, animate);
    committed.replace(next);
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

    fn sized(id: &str, x: f64, y: f64, width: f64, height: f64) -> NodeRender {
        let mut node = NodeRender::new(id, x, y, id);
        node.width = Some(width);
        node.height = Some(height);

        node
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
    fn co_dragged_parent_keeps_the_childs_relative_offset() {
        let parent = sized("a", 100.0, 0.0, 200.0, 100.0);
        let mut child = sized("b", 40.0, 0.0, 60.0, 50.0);
        child.parent_id = Some("a".to_owned());
        child.extent = Some(NodeExtent::Parent);
        let (placed, _nodes) = placed_of(vec![parent, child]);

        assert_eq!(
            placed.box_of("b").map(|rect| rect.x),
            Some(140.0),
            "the child sits at its parent's corner plus its relative offset",
        );

        let items = vec![
            DragItem {
                id: "a".into(),
                x: 100.0,
                y: 0.0,
            },
            DragItem {
                id: "b".into(),
                x: 140.0,
                y: 0.0,
            },
        ];
        let commits = drag_commits(
            &items,
            &placed,
            Point { x: 200.0, y: 0.0 },
            1.0,
            false,
            None,
            None,
        );
        let by_id: HashMap<&str, &NodeBoxCommit> = commits
            .iter()
            .map(|commit| (commit.id.as_str(), commit))
            .collect();

        assert_eq!((by_id["a"].x, by_id["a"].y), (300.0, 0.0));
        assert_eq!(
            (by_id["b"].x, by_id["b"].y),
            (340.0, 0.0),
            "the child moves with its parent instead of pinning to the old box",
        );

        let position = payload_position(by_id["b"], &by_id, &placed, Point::default());
        assert_eq!(
            position.x, 40.0,
            "the payload keeps the child's parent-relative offset",
        );
    }

    #[test]
    fn co_dragged_parent_clamps_the_child_the_same_in_any_item_order() {
        let parent = sized("a", 100.0, 0.0, 200.0, 100.0);
        let mut child = sized("b", 40.0, 0.0, 60.0, 50.0);
        child.parent_id = Some("a".to_owned());
        child.extent = Some(NodeExtent::Parent);
        let (placed, _nodes) = placed_of(vec![parent, child]);

        let parent_item = DragItem {
            id: "a".into(),
            x: 100.0,
            y: 0.0,
        };
        let child_item = DragItem {
            id: "b".into(),
            x: 140.0,
            y: 0.0,
        };
        let screen = Point { x: 200.0, y: 0.0 };

        let forward = drag_commits(
            &[parent_item.clone(), child_item.clone()],
            &placed,
            screen,
            1.0,
            false,
            None,
            None,
        );
        let reversed = drag_commits(
            &[child_item, parent_item],
            &placed,
            screen,
            1.0,
            false,
            None,
            None,
        );
        let written = |commits: &[NodeBoxCommit]| -> Vec<(String, f64, f64)> {
            let mut written: Vec<(String, f64, f64)> = commits
                .iter()
                .map(|commit| (commit.id.clone(), commit.x, commit.y))
                .collect();
            written.sort_by(|left, right| left.0.cmp(&right.0));
            written
        };

        assert_eq!(
            written(&forward),
            written(&reversed),
            "the input order must not change the committed boxes",
        );
        assert_eq!(
            written(&forward),
            vec![("a".to_string(), 300.0, 0.0), ("b".to_string(), 340.0, 0.0),],
        );
    }

    #[test]
    fn a_child_alone_still_clamps_to_the_placed_parent_box() {
        let parent = sized("a", 100.0, 0.0, 200.0, 100.0);
        let mut child = sized("b", 40.0, 0.0, 60.0, 50.0);
        child.parent_id = Some("a".to_owned());
        child.extent = Some(NodeExtent::Parent);
        let (placed, _nodes) = placed_of(vec![parent, child]);

        let items = [DragItem {
            id: "b".into(),
            x: 140.0,
            y: 0.0,
        }];
        let commits = drag_commits(
            &items,
            &placed,
            Point { x: 200.0, y: 0.0 },
            1.0,
            false,
            None,
            None,
        );

        assert_eq!(
            (commits[0].x, commits[0].y),
            (240.0, 0.0),
            "a parent outside the drag set keeps the pre-drag clamp",
        );
    }

    #[test]
    fn a_parent_alone_moves_freely() {
        let parent = sized("a", 100.0, 0.0, 200.0, 100.0);
        let (placed, _nodes) = placed_of(vec![parent]);
        let items = [DragItem {
            id: "a".into(),
            x: 100.0,
            y: 0.0,
        }];

        let commits = drag_commits(
            &items,
            &placed,
            Point { x: 200.0, y: 0.0 },
            1.0,
            false,
            None,
            None,
        );

        assert_eq!(
            (commits[0].x, commits[0].y),
            (300.0, 0.0),
            "a node without an extent follows the shared offset",
        );
    }

    #[test]
    fn a_three_level_chain_clamps_from_the_roots_commit_down() {
        let grandparent = sized("g", 0.0, 0.0, 500.0, 100.0);
        let mut parent = sized("p", 100.0, 0.0, 300.0, 100.0);
        parent.parent_id = Some("g".to_owned());
        parent.extent = Some(NodeExtent::Parent);
        let mut child = sized("c", 250.0, 0.0, 60.0, 50.0);
        child.parent_id = Some("p".to_owned());
        child.extent = Some(NodeExtent::Parent);
        let (placed, _nodes) = placed_of(vec![grandparent, parent, child]);

        // The child is the reference and comes first: one pass would clamp it
        // against the parent's pre-drag box, so only the fixed point settles
        // the chain from the root down.
        let items = vec![
            DragItem {
                id: "c".into(),
                x: 350.0,
                y: 0.0,
            },
            DragItem {
                id: "p".into(),
                x: 100.0,
                y: 0.0,
            },
            DragItem {
                id: "g".into(),
                x: 0.0,
                y: 0.0,
            },
        ];
        let commits = drag_commits(
            &items,
            &placed,
            Point { x: 200.0, y: 0.0 },
            1.0,
            false,
            None,
            None,
        );
        let by_id: HashMap<&str, &NodeBoxCommit> = commits
            .iter()
            .map(|commit| (commit.id.as_str(), commit))
            .collect();

        assert_eq!(by_id["g"].x, 200.0);
        assert_eq!(
            by_id["p"].x, 300.0,
            "the parent follows the grandparent's committed box",
        );
        assert_eq!(
            by_id["c"].x, 540.0,
            "the child follows the parent's final box, not its pre-drag one",
        );
        assert_eq!(
            by_id["p"].x - by_id["g"].x,
            100.0,
            "the parent keeps its relative offset",
        );
        assert_eq!(
            by_id["c"].x - by_id["p"].x,
            240.0,
            "the child keeps as much of its offset as the parent's box allows",
        );
    }

    #[test]
    fn a_rect_clamped_parent_reclamps_its_child_into_the_final_box() {
        let mut parent = sized("a", 30.0, 0.0, 200.0, 100.0);
        parent.extent = Some(NodeExtent::Rect(Rect {
            x: 0.0,
            y: 0.0,
            width: 250.0,
            height: 100.0,
        }));
        let mut child = sized("b", 40.0, 0.0, 60.0, 50.0);
        child.parent_id = Some("a".to_owned());
        child.extent = Some(NodeExtent::Parent);
        let (placed, _nodes) = placed_of(vec![parent, child]);

        assert_eq!(placed.box_of("a").map(|rect| rect.x), Some(30.0));
        assert_eq!(placed.box_of("b").map(|rect| rect.x), Some(70.0));

        let items = vec![
            DragItem {
                id: "a".into(),
                x: 30.0,
                y: 0.0,
            },
            DragItem {
                id: "b".into(),
                x: 70.0,
                y: 0.0,
            },
        ];
        let commits = drag_commits(
            &items,
            &placed,
            Point { x: 200.0, y: 0.0 },
            1.0,
            false,
            None,
            None,
        );
        let by_id: HashMap<&str, &NodeBoxCommit> = commits
            .iter()
            .map(|commit| (commit.id.as_str(), commit))
            .collect();

        assert_eq!(by_id["a"].x, 50.0, "the parent stops at the rect extent");

        // Independent expectations from the fixture: the parent starts at 30
        // (inside the Rect) and the child at 70, so the child's raw box is
        // 270. The +200 drag re-pins the parent to the Rect's right edge,
        // commit 50, so pass 2 clamps into [50, 250], not the placed
        // [30, 230]: 250 - 60 = 190. Pass 1 alone would stop at 170.
        assert_eq!(
            by_id["b"].x, 190.0,
            "the child re-clamps into the parent's final box",
        );

        let parent = by_id["a"];
        let child = by_id["b"];
        assert!(
            child.x >= parent.x && child.x + 60.0 <= parent.x + 200.0,
            "the child is horizontally inside the parent",
        );
        assert!(
            child.y >= parent.y && child.y + 50.0 <= parent.y + 100.0,
            "the child is vertically inside the parent",
        );

        // The child is pinned to the parent's right edge, so its payload
        // offset is (parent right - child width) - parent corner:
        // 190 - 50 = 140.
        let position = payload_position(child, &by_id, &placed, Point::default());
        assert_eq!(position.x, 140.0, "the payload offset from the fixture");
    }

    #[test]
    fn an_oversized_child_pins_to_the_parents_right_edge_as_before() {
        let parent = sized("a", 100.0, 0.0, 200.0, 100.0);
        let mut child = sized("b", 0.0, 0.0, 300.0, 50.0);
        child.parent_id = Some("a".to_owned());
        child.extent = Some(NodeExtent::Parent);
        let (placed, _nodes) = placed_of(vec![parent, child]);

        // Placement settles the reversed range at its max, so the child
        // starts at 0 with its right edge on the parent's pre-drag right edge.
        assert_eq!(
            placed.box_of("b").map(|rect| rect.x),
            Some(0.0),
            "an oversized child is pinned to the placed parent's right edge",
        );

        let items = vec![
            DragItem {
                id: "a".into(),
                x: 100.0,
                y: 0.0,
            },
            DragItem {
                id: "b".into(),
                x: 0.0,
                y: 0.0,
            },
        ];
        let screen = Point { x: 200.0, y: 0.0 };
        let commits = drag_commits(&items, &placed, screen, 1.0, false, None, None);
        let by_id: HashMap<&str, &NodeBoxCommit> = commits
            .iter()
            .map(|commit| (commit.id.as_str(), commit))
            .collect();

        assert_eq!(by_id["a"].x, 300.0);
        assert_eq!(
            by_id["b"].x, 200.0,
            "the reversed range settles at max: 300 + 200 - 300",
        );
        assert_eq!(
            by_id["b"].x + 300.0,
            by_id["a"].x + 200.0,
            "the child's right edge coincides with the parent's commit right edge",
        );

        // Alone, the same reversed clamp settles on the placed parent's
        // right edge instead: pass 2 changes which edge pins, not the math.
        let alone = drag_commits(&items[1..], &placed, screen, 1.0, false, None, None);
        assert_eq!(alone[0].x, 0.0);
    }

    #[test]
    fn the_live_fold_places_a_co_dragged_parent_and_child_like_the_commit() {
        use crate::components::flow_view::placement::fold_live_boxes;

        let parent = sized("a", 100.0, 0.0, 200.0, 100.0);
        let mut child = sized("b", 40.0, 0.0, 60.0, 50.0);
        child.parent_id = Some("a".to_owned());
        child.extent = Some(NodeExtent::Parent);
        let (placed, _nodes) = placed_of(vec![parent, child]);

        let items = vec![
            DragItem {
                id: "a".into(),
                x: 100.0,
                y: 0.0,
            },
            DragItem {
                id: "b".into(),
                x: 140.0,
                y: 0.0,
            },
        ];
        let commits = drag_commits(
            &items,
            &placed,
            Point { x: 200.0, y: 0.0 },
            1.0,
            false,
            None,
            None,
        );
        let carried = BTreeSet::from(["a".to_owned(), "b".to_owned()]);
        let folded = fold_live_boxes(&placed, &carried, &commits);

        assert_eq!(
            folded.box_of("a").map(|rect| rect.x),
            Some(300.0),
            "the live fold places the parent at its commit",
        );
        assert_eq!(
            folded.box_of("b").map(|rect| rect.x),
            Some(340.0),
            "the live fold places the child at its commit, not the old box",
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
    fn the_live_offset_does_not_gate_a_co_dragged_child_on_the_old_parent_box() {
        let parent = sized("a", 100.0, 0.0, 200.0, 100.0);
        let mut child = sized("b", 40.0, 0.0, 60.0, 50.0);
        child.parent_id = Some("a".to_owned());
        child.extent = Some(NodeExtent::Parent);
        let (placed, _nodes) = placed_of(vec![parent, child]);

        let child_item = DragItem {
            id: "b".into(),
            x: 140.0,
            y: 0.0,
        };
        let parent_item = DragItem {
            id: "a".into(),
            x: 100.0,
            y: 0.0,
        };
        let screen = Point { x: 200.0, y: 0.0 };

        let alone = live_drag_offset(
            std::slice::from_ref(&child_item),
            &placed,
            screen,
            1.0,
            false,
            None,
            None,
        );
        assert_eq!(
            alone,
            Point { x: 100.0, y: 0.0 },
            "alone, the reference stops at the placed parent box",
        );

        let together = live_drag_offset(
            &[child_item, parent_item],
            &placed,
            screen,
            1.0,
            false,
            None,
            None,
        );
        assert_eq!(
            together,
            Point { x: 200.0, y: 0.0 },
            "co-dragged, the auto-pan gate keeps the raw offset",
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
    fn move_commits_ignore_a_non_finite_grid() {
        let (placed, _nodes) = placed_of(vec![NodeRender::new("a", 40.0, 60.0, "A")]);
        let selection = Selection {
            nodes: BTreeSet::from(["a".to_owned()]),
            ..Selection::default()
        };

        let commits = move_commits(
            &placed,
            &selection,
            5.0,
            5.0,
            1.0,
            true,
            Some(Point {
                x: f64::INFINITY,
                y: f64::INFINITY,
            }),
            None,
            true,
        );

        assert_eq!(
            (commits[0].x, commits[0].y),
            (55.0, 75.0),
            "an infinite grid falls back to the default cell instead of an infinite offset",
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

    #[test]
    fn viewport_animates_only_when_motion_is_welcome() {
        assert!(
            viewport_animates(true, || false),
            "a discrete change eases into place when motion is welcome",
        );
        assert!(
            !viewport_animates(true, || true),
            "reduced motion lands a discrete change at once",
        );

        let read = std::cell::Cell::new(false);
        assert!(
            !viewport_animates(false, || {
                read.set(true);
                false
            }),
            "a gesture writes its values directly",
        );
        assert!(
            !read.get(),
            "a gesture frame must not read the ambient setting",
        );
    }
}
