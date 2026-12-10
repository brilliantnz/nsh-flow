//! Graph utilities: bounds, overlap, intersecting nodes, and connectivity.

use crate::core::elements::{Edge, Node, Size};
use crate::core::subflows::{Placement, PlacementNode, absolute_boxes};
use crate::core::viewport::{Point, Rect};
use rustc_hash::FxHashSet;

/// How much overlap counts as an intersection.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntersectionMode {
    /// Any positive-area overlap counts (reference `partially = true`).
    Partial,

    /// One rectangle must fully contain the other.
    Contained,
}

/// Returns a node's measured size, or its declared size, or its initial size,
/// or zero per axis.
fn node_dimensions<T>(node: &Node<T>) -> Size {
    crate::core::subflows::node_size(node)
}

/// Returns the top-left and bottom-right corners of a node's box.
fn node_box<T>(node: &Node<T>, node_origin: Point) -> (Point, Point) {
    let size = node_dimensions(node);

    let top_left = Point {
        x: node.position.x - size.width * node_origin.x,
        y: node.position.y - size.height * node_origin.y,
    };
    let bottom_right = Point {
        x: top_left.x + size.width,
        y: top_left.y + size.height,
    };

    (top_left, bottom_right)
}

/// Returns the component-wise union of two boxes.
fn bounds_of_boxes(a: (Point, Point), b: (Point, Point)) -> (Point, Point) {
    (
        Point {
            x: a.0.x.min(b.0.x),
            y: a.0.y.min(b.0.y),
        },
        Point {
            x: a.1.x.max(b.1.x),
            y: a.1.y.max(b.1.y),
        },
    )
}

/// Converts a box into a rectangle.
fn box_to_rect((top_left, bottom_right): (Point, Point)) -> Rect {
    Rect {
        x: top_left.x,
        y: top_left.y,
        width: bottom_right.x - top_left.x,
        height: bottom_right.y - top_left.y,
    }
}

/// Converts a rectangle into a box.
fn rect_to_box(rect: Rect) -> (Point, Point) {
    (
        Point {
            x: rect.x,
            y: rect.y,
        },
        Point {
            x: rect.x + rect.width,
            y: rect.y + rect.height,
        },
    )
}

/// Reports whether the overlap between two rectangles satisfies `mode`.
///
/// Only a positive overlap counts, or a contained positive-area rectangle on
/// either side: a zero-area rectangle (an unmeasured node) never intersects.
/// This is a deliberate fix of the reference's `0 >= 0` containment quirk.
pub fn rects_intersect(node: Rect, area: Rect, mode: IntersectionMode) -> bool {
    let overlap = get_overlapping_area(node, area);
    let node_area = node.width * node.height;
    let area_area = area.width * area.height;
    let contained =
        (node_area > 0.0 && overlap >= node_area) || (area_area > 0.0 && overlap >= area_area);

    match mode {
        IntersectionMode::Partial => overlap > 0.0 || contained,
        IntersectionMode::Contained => contained,
    }
}

/// Returns the rectangle of one node in flow coordinates (reference `nodeToRect`).
///
/// The node's position is taken as flow coordinates: a node with a
/// `parent_id` is resolved through [`absolute_boxes`](crate::core::subflows::absolute_boxes)
/// instead, which needs the whole graph.
#[must_use]
pub fn node_rect<T>(node: &Node<T>, node_origin: Point) -> Rect {
    box_to_rect(node_box(node, node_origin))
}

/// The box of every node, parent chains resolved.
pub(crate) fn placed_boxes<T>(nodes: &[Node<T>], node_origin: Point) -> Vec<(usize, Rect)> {
    let placements: Vec<Placement<'_>> = nodes.iter().map(PlacementNode::placement).collect();
    let boxes = absolute_boxes(&placements, node_origin);

    nodes
        .iter()
        .enumerate()
        .filter_map(|(position, node)| boxes.get(&node.id).map(|rect| (position, *rect)))
        .collect()
}

/// Positions whose placed box intersects `rect` under `mode`.
pub(crate) fn intersecting_positions(
    rect: Rect,
    placed: &[(usize, Rect)],
    mode: IntersectionMode,
) -> Vec<usize> {
    placed
        .iter()
        .filter(|(_, node_rect)| rects_intersect(*node_rect, rect, mode))
        .map(|(position, _)| *position)
        .collect()
}

/// Bounding box of nodes (reference `getNodesBounds`): each node's box is its
/// position offset by its origin fractions of its size, with parent chains
/// resolved. Size falls back measured → declared → initial → zero.
#[must_use]
pub fn get_nodes_bounds<T>(nodes: &[Node<T>], node_origin: Point) -> Rect {
    if nodes.is_empty() {
        return Rect::default();
    }

    bounds_of_rects(
        placed_boxes(nodes, node_origin)
            .into_iter()
            .map(|(_, rect)| rect),
    )
}

/// Bounding box of the nodes named by `ids` (reference `getNodesBounds`
/// accepting ids).
///
/// Unknown ids contribute nothing, and an empty list or no matching id
/// returns a zero rectangle, like the node slice form. Parent chains resolve
/// through the whole of `nodes`, so a child's box includes its parent's
/// corner even when the parent is not requested.
#[must_use]
pub fn get_nodes_bounds_for_ids<T>(ids: &[String], nodes: &[Node<T>], node_origin: Point) -> Rect {
    if ids.is_empty() {
        return Rect::default();
    }

    let requested: FxHashSet<&str> = ids.iter().map(String::as_str).collect();
    let selected: Vec<Rect> = placed_boxes(nodes, node_origin)
        .into_iter()
        .filter_map(|(position, rect)| {
            requested
                .contains(nodes[position].id.as_str())
                .then_some(rect)
        })
        .collect();

    if selected.is_empty() {
        return Rect::default();
    }

    bounds_of_rects(selected.into_iter())
}

/// The union of rectangles, or a zero rectangle for an empty iterator.
fn bounds_of_rects(rects: impl Iterator<Item = Rect>) -> Rect {
    let initial = (
        Point {
            x: f64::INFINITY,
            y: f64::INFINITY,
        },
        Point {
            x: f64::NEG_INFINITY,
            y: f64::NEG_INFINITY,
        },
    );

    let accumulated = rects.fold(initial, |accumulated, rect| {
        bounds_of_boxes(accumulated, rect_to_box(rect))
    });

    box_to_rect(accumulated)
}

/// Union of two rectangles (reference `getBoundsOfRects`).
///
/// The result normalizes negative sizes.
#[must_use]
pub fn get_bounds_of_rects(a: Rect, b: Rect) -> Rect {
    a.union(b)
}

/// Overlapping area of two rectangles (reference `getOverlappingArea`),
/// rounded up like the reference (`Math.ceil` on the product).
#[must_use]
pub fn get_overlapping_area(a: Rect, b: Rect) -> f64 {
    let x_overlap = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
    let y_overlap = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);

    (x_overlap.max(0.0) * y_overlap.max(0.0)).ceil()
}

/// Nodes whose rect intersects `rect` under the given mode
/// (reference `getIntersectingNodes`): partial mode counts any positive-area overlap,
/// contained mode requires the overlap to cover either rectangle fully.
/// Returns references into `nodes`, preserving input order; the reference
/// formula is: partial-overlap OR overlap >= node-rect-area OR overlap >= query-area.
#[must_use]
pub fn get_intersecting_nodes<T>(
    rect: Rect,
    nodes: &[Node<T>],
    node_origin: Point,
    mode: IntersectionMode,
) -> Vec<&Node<T>> {
    let placed = placed_boxes(nodes, node_origin);

    intersecting_positions(rect, &placed, mode)
        .into_iter()
        .map(|position| &nodes[position])
        .collect()
}

/// Whether one node's rect intersects `area` under the given mode
/// (reference `isNodeIntersecting`).
#[must_use]
pub fn is_node_intersecting<T>(
    node: &Node<T>,
    area: Rect,
    node_origin: Point,
    mode: IntersectionMode,
) -> bool {
    rects_intersect(node_rect(node, node_origin), area, mode)
}

/// Nodes that are the target of an edge from `node_id` (reference `getOutgoers`).
/// `node_id` is taken by id; returns references into `nodes` in input order.
#[must_use]
pub fn get_outgoers<'a, T>(
    node_id: &str,
    nodes: &'a [Node<T>],
    edges: &[Edge<T>],
) -> Vec<&'a Node<T>> {
    if node_id.is_empty() {
        return Vec::new();
    }

    let target_ids: FxHashSet<&str> = edges
        .iter()
        .filter(|edge| edge.source.as_str() == node_id)
        .map(|edge| edge.target.as_str())
        .collect();

    nodes
        .iter()
        .filter(|node| target_ids.contains(node.id.as_str()))
        .collect()
}

/// Nodes that are the source of an edge into `node_id` (reference `getIncomers`).
#[must_use]
pub fn get_incomers<'a, T>(
    node_id: &str,
    nodes: &'a [Node<T>],
    edges: &[Edge<T>],
) -> Vec<&'a Node<T>> {
    if node_id.is_empty() {
        return Vec::new();
    }

    let source_ids: FxHashSet<&str> = edges
        .iter()
        .filter(|edge| edge.target.as_str() == node_id)
        .map(|edge| edge.source.as_str())
        .collect();

    nodes
        .iter()
        .filter(|node| source_ids.contains(node.id.as_str()))
        .collect()
}

/// Edges touching any of `nodes`, in input order (reference `getConnectedEdges`).
#[must_use]
pub fn get_connected_edges<'a, T>(nodes: &[Node<T>], edges: &'a [Edge<T>]) -> Vec<&'a Edge<T>> {
    let node_ids: FxHashSet<&str> = nodes.iter().map(|node| node.id.as_str()).collect();

    edges
        .iter()
        .filter(|edge| {
            node_ids.contains(edge.source.as_str()) || node_ids.contains(edge.target.as_str())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sized_node(id: &str, x: f64, y: f64, width: f64, height: f64) -> Node<()> {
        Node {
            id: id.into(),
            position: Point { x, y },
            measured: Some(Size { width, height }),
            ..Default::default()
        }
    }

    fn declared_node(id: &str, x: f64, y: f64, width: f64, height: f64) -> Node<()> {
        Node {
            id: id.into(),
            position: Point { x, y },
            width: Some(width),
            height: Some(height),
            ..Default::default()
        }
    }

    fn edge(id: &str, source: &str, target: &str) -> Edge<()> {
        Edge {
            id: id.into(),
            source: source.into(),
            target: target.into(),
            ..Default::default()
        }
    }

    #[test]
    fn nodes_bounds_empty() {
        let bounds = get_nodes_bounds::<()>(&[], Point::default());

        assert_eq!(
            bounds,
            Rect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            },
            "an empty node slice produced {bounds:?}",
        );
    }

    #[test]
    fn nodes_bounds_two_declared_nodes() {
        let nodes = [
            declared_node("a", 0.0, 0.0, 50.0, 25.0),
            declared_node("b", 100.0, 100.0, 50.0, 25.0),
        ];

        let bounds = get_nodes_bounds(&nodes, Point::default());

        assert_eq!(
            bounds,
            Rect {
                x: 0.0,
                y: 0.0,
                width: 150.0,
                height: 125.0,
            },
            "the union of two declared nodes produced {bounds:?}",
        );
    }

    #[test]
    fn nodes_bounds_measured_wins() {
        let nodes = [Node::<()> {
            id: "a".into(),
            position: Point { x: 10.0, y: 20.0 },
            measured: Some(Size {
                width: 30.0,
                height: 40.0,
            }),
            width: Some(50.0),
            height: Some(50.0),
            ..Default::default()
        }];

        let bounds = get_nodes_bounds(&nodes, Point::default());

        assert_eq!(
            bounds,
            Rect {
                x: 10.0,
                y: 20.0,
                width: 30.0,
                height: 40.0,
            },
            "measured dimensions must win over declared ones; got {bounds:?}",
        );
    }

    #[test]
    fn nodes_bounds_center_origin() {
        let nodes = [sized_node("a", 100.0, 100.0, 50.0, 50.0)];

        let bounds = get_nodes_bounds(&nodes, Point { x: 0.5, y: 0.5 });

        assert_eq!(
            bounds,
            Rect {
                x: 75.0,
                y: 75.0,
                width: 50.0,
                height: 50.0,
            },
            "a center origin must shift the box by half its size; got {bounds:?}",
        );
    }

    #[test]
    fn nodes_bounds_without_size() {
        let nodes = [Node::<()> {
            id: "a".into(),
            position: Point { x: 7.0, y: 9.0 },
            ..Default::default()
        }];

        let bounds = get_nodes_bounds(&nodes, Point::default());

        assert_eq!(
            bounds,
            Rect {
                x: 7.0,
                y: 9.0,
                width: 0.0,
                height: 0.0,
            },
            "a node without dimensions must produce a zero-size box; got {bounds:?}",
        );
    }

    #[test]
    fn node_rect_offsets_origin() {
        let rect = node_rect(
            &sized_node("a", 10.0, 20.0, 30.0, 40.0),
            Point { x: 0.25, y: 0.5 },
        );

        assert_eq!(
            rect,
            Rect {
                x: 2.5,
                y: 0.0,
                width: 30.0,
                height: 40.0,
            },
            "the origin fractions must offset the node position; got {rect:?}",
        );
    }

    #[test]
    fn bounds_of_rects_unions() {
        let rect = get_bounds_of_rects(
            Rect {
                x: 0.0,
                y: 0.0,
                width: 10.0,
                height: 10.0,
            },
            Rect {
                x: 5.0,
                y: 5.0,
                width: 10.0,
                height: 10.0,
            },
        );

        assert_eq!(
            rect,
            Rect {
                x: 0.0,
                y: 0.0,
                width: 15.0,
                height: 15.0,
            },
            "the union of the two rectangles produced {rect:?}",
        );
    }

    #[test]
    fn overlapping_area_cases() {
        let a = Rect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };

        let full = get_overlapping_area(a, a);
        assert_eq!(
            full, 100.0,
            "a rectangle must fully overlap itself; got {full}"
        );

        let partial = get_overlapping_area(
            a,
            Rect {
                x: 5.0,
                y: 5.0,
                width: 10.0,
                height: 10.0,
            },
        );
        assert_eq!(
            partial, 25.0,
            "a 5x5 overlap must have area 25; got {partial}"
        );

        let disjoint = get_overlapping_area(
            a,
            Rect {
                x: 20.0,
                y: 20.0,
                width: 5.0,
                height: 5.0,
            },
        );
        assert_eq!(
            disjoint, 0.0,
            "disjoint rectangles must have area 0; got {disjoint}"
        );
    }

    #[test]
    fn intersecting_nodes_partial_mode() {
        let nodes = [
            sized_node("n1", 0.0, 0.0, 10.0, 10.0),
            sized_node("n2", 5.0, 5.0, 10.0, 10.0),
            sized_node("n3", 20.0, 20.0, 5.0, 5.0),
            sized_node("n4", -5.0, -5.0, 20.0, 20.0),
        ];
        let query = Rect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };

        let found =
            get_intersecting_nodes(query, &nodes, Point::default(), IntersectionMode::Partial);
        let ids: Vec<&str> = found.iter().map(|node| node.id.as_str()).collect();

        assert_eq!(
            ids,
            ["n1", "n2", "n4"],
            "partial mode must count any positive-area overlap; got {ids:?}",
        );
    }

    #[test]
    fn intersecting_nodes_contained_mode() {
        let nodes = [
            sized_node("n1", 0.0, 0.0, 10.0, 10.0),
            sized_node("n2", 5.0, 5.0, 10.0, 10.0),
            sized_node("n3", 20.0, 20.0, 5.0, 5.0),
            sized_node("n4", -5.0, -5.0, 20.0, 20.0),
        ];
        let query = Rect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };

        let found =
            get_intersecting_nodes(query, &nodes, Point::default(), IntersectionMode::Contained);
        let ids: Vec<&str> = found.iter().map(|node| node.id.as_str()).collect();

        assert_eq!(
            ids,
            ["n1", "n4"],
            "contained mode must require full coverage of one rectangle; got {ids:?}",
        );
    }

    #[test]
    fn is_node_intersecting_modes() {
        let query = Rect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };
        let n1 = sized_node("n1", 0.0, 0.0, 10.0, 10.0);
        let n2 = sized_node("n2", 5.0, 5.0, 10.0, 10.0);

        assert!(
            is_node_intersecting(&n2, query, Point::default(), IntersectionMode::Partial),
            "a partially overlapping node must intersect in partial mode",
        );
        assert!(
            !is_node_intersecting(&n2, query, Point::default(), IntersectionMode::Contained),
            "a partially overlapping node must not intersect in contained mode",
        );
        assert!(
            is_node_intersecting(&n1, query, Point::default(), IntersectionMode::Partial),
            "an identical node must intersect in partial mode",
        );
        assert!(
            is_node_intersecting(&n1, query, Point::default(), IntersectionMode::Contained),
            "an identical node must intersect in contained mode",
        );
    }

    #[test]
    fn zero_size_node_does_not_intersect() {
        // A zero-area node hit everything in the reference (`0 >= 0`); a
        // positive overlap or the containment of a positive-area rectangle is
        // required now.
        let query = Rect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };
        let zero_size = sized_node("z", 50.0, 50.0, 0.0, 0.0);
        let zero_inside = sized_node("zi", 2.0, 2.0, 0.0, 0.0);
        let real_size = sized_node("r", 50.0, 50.0, 5.0, 5.0);

        for node in [&zero_size, &zero_inside] {
            assert!(
                !is_node_intersecting(node, query, Point::default(), IntersectionMode::Partial),
                "a zero-area node must not intersect in partial mode",
            );
            assert!(
                !is_node_intersecting(node, query, Point::default(), IntersectionMode::Contained),
                "a zero-area node must not intersect in contained mode",
            );
        }

        assert!(
            !is_node_intersecting(
                &real_size,
                query,
                Point::default(),
                IntersectionMode::Partial
            ),
            "a disjoint node with area must not intersect in partial mode",
        );
        assert!(
            !is_node_intersecting(
                &real_size,
                query,
                Point::default(),
                IntersectionMode::Contained
            ),
            "a disjoint node with area must not intersect in contained mode",
        );
    }

    #[test]
    fn nodes_bounds_from_ids_resolves_known_ids() {
        let nodes = [
            sized_node("a", 10.0, 20.0, 100.0, 50.0),
            sized_node("b", -5.0, 40.0, 20.0, 10.0),
            sized_node("c", 500.0, 500.0, 10.0, 10.0),
        ];

        let bounds = get_nodes_bounds_for_ids(
            &["b".to_owned(), "a".to_owned(), "missing".to_owned()],
            &nodes,
            Point::default(),
        );
        assert_eq!(
            bounds,
            Rect {
                x: -5.0,
                y: 20.0,
                width: 115.0,
                height: 50.0,
            },
            "the ids resolve to the same union as the node slice",
        );

        assert_eq!(
            get_nodes_bounds_for_ids(&[], &nodes, Point::default()),
            Rect::default(),
            "an empty id list has no bounds",
        );
        assert_eq!(
            get_nodes_bounds_for_ids(&["missing".to_owned()], &nodes, Point::default()),
            Rect::default(),
            "an unknown id contributes nothing",
        );
    }

    #[test]
    fn outgoers_and_incomers() {
        let nodes = [
            Node::<()> {
                id: "a".into(),
                ..Default::default()
            },
            Node::<()> {
                id: "b".into(),
                ..Default::default()
            },
            Node::<()> {
                id: "c".into(),
                ..Default::default()
            },
        ];
        let edges = [
            edge("e1", "a", "b"),
            edge("e2", "b", "a"),
            edge("e3", "c", "a"),
            edge("e4", "x", "y"),
        ];

        let outgoers = get_outgoers("b", &nodes, &edges);
        let outgoer_ids: Vec<&str> = outgoers.iter().map(|node| node.id.as_str()).collect();
        assert_eq!(outgoer_ids, ["a"], "outgoers of b were {outgoer_ids:?}");

        let incomers = get_incomers("a", &nodes, &edges);
        let incomer_ids: Vec<&str> = incomers.iter().map(|node| node.id.as_str()).collect();
        assert_eq!(
            incomer_ids,
            ["b", "c"],
            "incomers of a were {incomer_ids:?}"
        );

        assert!(
            get_outgoers("missing", &nodes, &edges).is_empty(),
            "an unknown node id must have no outgoers",
        );
        assert!(
            get_incomers("missing", &nodes, &edges).is_empty(),
            "an unknown node id must have no incomers",
        );
        assert!(
            get_outgoers("", &nodes, &edges).is_empty(),
            "an empty node id must have no outgoers",
        );
        assert!(
            get_incomers("", &nodes, &edges).is_empty(),
            "an empty node id must have no incomers",
        );
    }

    #[test]
    fn connected_edges() {
        let nodes = [
            Node::<()> {
                id: "a".into(),
                ..Default::default()
            },
            Node::<()> {
                id: "b".into(),
                ..Default::default()
            },
        ];
        let edges = [
            edge("e1", "a", "b"),
            edge("e2", "b", "a"),
            edge("e3", "c", "a"),
            edge("e4", "x", "y"),
        ];

        let connected = get_connected_edges(&nodes, &edges);
        let ids: Vec<&str> = connected.iter().map(|item| item.id.as_str()).collect();

        assert_eq!(ids, ["e1", "e2", "e3"], "connected edges were {ids:?}");
    }
}
