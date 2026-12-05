//! Graph utilities: bounds, overlap, intersecting nodes, and connectivity.

use crate::core::elements::{FlowEdge, FlowNode, FlowSize};
use crate::core::viewport::{FlowPoint, FlowRect};
use std::collections::HashSet;

/// How much overlap counts as an intersection.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntersectionMode {
    /// Any overlap counts (reference `partially = true`).
    Partial,

    /// One rectangle must fully contain the other.
    Contained,
}

/// Returns a node's measured size, or its declared size, or zero per axis.
fn node_dimensions<T>(node: &FlowNode<T>) -> FlowSize {
    node.measured.unwrap_or_else(|| FlowSize {
        width: node.width.unwrap_or(0.0),
        height: node.height.unwrap_or(0.0),
    })
}

/// Returns the top-left and bottom-right corners of a node's box.
fn node_box<T>(node: &FlowNode<T>, node_origin: FlowPoint) -> (FlowPoint, FlowPoint) {
    let size = node_dimensions(node);

    let top_left = FlowPoint {
        x: node.position.x - size.width * node_origin.x,
        y: node.position.y - size.height * node_origin.y,
    };
    let bottom_right = FlowPoint {
        x: top_left.x + size.width,
        y: top_left.y + size.height,
    };

    (top_left, bottom_right)
}

/// Returns the component-wise union of two boxes.
fn bounds_of_boxes(a: (FlowPoint, FlowPoint), b: (FlowPoint, FlowPoint)) -> (FlowPoint, FlowPoint) {
    (
        FlowPoint {
            x: a.0.x.min(b.0.x),
            y: a.0.y.min(b.0.y),
        },
        FlowPoint {
            x: a.1.x.max(b.1.x),
            y: a.1.y.max(b.1.y),
        },
    )
}

/// Converts a box into a rectangle.
fn box_to_rect((top_left, bottom_right): (FlowPoint, FlowPoint)) -> FlowRect {
    FlowRect {
        x: top_left.x,
        y: top_left.y,
        width: bottom_right.x - top_left.x,
        height: bottom_right.y - top_left.y,
    }
}

/// Converts a rectangle into a box.
fn rect_to_box(rect: FlowRect) -> (FlowPoint, FlowPoint) {
    (
        FlowPoint {
            x: rect.x,
            y: rect.y,
        },
        FlowPoint {
            x: rect.x + rect.width,
            y: rect.y + rect.height,
        },
    )
}

/// Reports whether the overlap between two rectangles satisfies `mode`.
///
/// The reference always evaluates the containment terms, so a zero-area
/// rectangle intersects everything in both modes (`0 >= 0`).
fn rects_intersect(node: FlowRect, area: FlowRect, mode: IntersectionMode) -> bool {
    let overlap = get_overlapping_area(node, area);
    let contained = overlap >= node.width * node.height || overlap >= area.width * area.height;

    match mode {
        IntersectionMode::Partial => overlap > 0.0 || contained,
        IntersectionMode::Contained => contained,
    }
}

/// Returns the rectangle of one node in flow coordinates (reference `nodeToRect`).
#[must_use]
pub fn node_rect<T>(node: &FlowNode<T>, node_origin: FlowPoint) -> FlowRect {
    box_to_rect(node_box(node, node_origin))
}

/// Bounding box of nodes (reference `getNodesBounds`): position offset by
/// `node_origin` fractions of the node size, size = measured, else width/height, else zero.
#[must_use]
pub fn get_nodes_bounds<T>(nodes: &[FlowNode<T>], node_origin: FlowPoint) -> FlowRect {
    if nodes.is_empty() {
        return FlowRect::default();
    }

    let mut accumulated = (
        FlowPoint {
            x: f64::INFINITY,
            y: f64::INFINITY,
        },
        FlowPoint {
            x: f64::NEG_INFINITY,
            y: f64::NEG_INFINITY,
        },
    );

    for node in nodes {
        accumulated = bounds_of_boxes(accumulated, node_box(node, node_origin));
    }

    box_to_rect(accumulated)
}

/// Union of two rectangles (reference `getBoundsOfRects`).
#[must_use]
pub fn get_bounds_of_rects(a: FlowRect, b: FlowRect) -> FlowRect {
    box_to_rect(bounds_of_boxes(rect_to_box(a), rect_to_box(b)))
}

/// Overlapping area of two rectangles (reference `getOverlappingArea`),
/// rounded up like the reference (`Math.ceil` on the product).
#[must_use]
pub fn get_overlapping_area(a: FlowRect, b: FlowRect) -> f64 {
    let x_overlap = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
    let y_overlap = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);

    (x_overlap.max(0.0) * y_overlap.max(0.0)).ceil()
}

/// Nodes whose rect intersects `rect` under the given mode
/// (reference `getIntersectingNodes`): partial mode counts any overlap,
/// contained mode requires the overlap to cover either rectangle fully.
/// Returns references into `nodes`, preserving input order; the reference
/// formula is: partial-overlap OR overlap >= node-rect-area OR overlap >= query-area.
#[must_use]
pub fn get_intersecting_nodes<T>(
    rect: FlowRect,
    nodes: &[FlowNode<T>],
    node_origin: FlowPoint,
    mode: IntersectionMode,
) -> Vec<&FlowNode<T>> {
    nodes
        .iter()
        .filter(|node| rects_intersect(node_rect(node, node_origin), rect, mode))
        .collect()
}

/// Whether one node's rect intersects `area` under the given mode
/// (reference `isNodeIntersecting`).
#[must_use]
pub fn is_node_intersecting<T>(
    node: &FlowNode<T>,
    area: FlowRect,
    node_origin: FlowPoint,
    mode: IntersectionMode,
) -> bool {
    rects_intersect(node_rect(node, node_origin), area, mode)
}

/// Nodes that are the target of an edge from `node_id` (reference `getOutgoers`).
/// `node_id` is taken by id; returns references into `nodes` in input order.
#[must_use]
pub fn get_outgoers<'a, T>(
    node_id: &str,
    nodes: &'a [FlowNode<T>],
    edges: &[FlowEdge<T>],
) -> Vec<&'a FlowNode<T>> {
    if node_id.is_empty() {
        return Vec::new();
    }

    let target_ids: HashSet<&str> = edges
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
    nodes: &'a [FlowNode<T>],
    edges: &[FlowEdge<T>],
) -> Vec<&'a FlowNode<T>> {
    if node_id.is_empty() {
        return Vec::new();
    }

    let source_ids: HashSet<&str> = edges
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
pub fn get_connected_edges<'a, T>(
    nodes: &[FlowNode<T>],
    edges: &'a [FlowEdge<T>],
) -> Vec<&'a FlowEdge<T>> {
    let node_ids: HashSet<&str> = nodes.iter().map(|node| node.id.as_str()).collect();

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

    fn sized_node(id: &str, x: f64, y: f64, width: f64, height: f64) -> FlowNode<()> {
        FlowNode {
            id: id.into(),
            position: FlowPoint { x, y },
            measured: Some(FlowSize { width, height }),
            ..Default::default()
        }
    }

    fn declared_node(id: &str, x: f64, y: f64, width: f64, height: f64) -> FlowNode<()> {
        FlowNode {
            id: id.into(),
            position: FlowPoint { x, y },
            width: Some(width),
            height: Some(height),
            ..Default::default()
        }
    }

    fn edge(id: &str, source: &str, target: &str) -> FlowEdge<()> {
        FlowEdge {
            id: id.into(),
            source: source.into(),
            target: target.into(),
            ..Default::default()
        }
    }

    #[test]
    fn nodes_bounds_empty() {
        let bounds = get_nodes_bounds::<()>(&[], FlowPoint::default());

        assert_eq!(
            bounds,
            FlowRect {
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

        let bounds = get_nodes_bounds(&nodes, FlowPoint::default());

        assert_eq!(
            bounds,
            FlowRect {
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
        let nodes = [FlowNode::<()> {
            id: "a".into(),
            position: FlowPoint { x: 10.0, y: 20.0 },
            measured: Some(FlowSize {
                width: 30.0,
                height: 40.0,
            }),
            width: Some(50.0),
            height: Some(50.0),
            ..Default::default()
        }];

        let bounds = get_nodes_bounds(&nodes, FlowPoint::default());

        assert_eq!(
            bounds,
            FlowRect {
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

        let bounds = get_nodes_bounds(&nodes, FlowPoint { x: 0.5, y: 0.5 });

        assert_eq!(
            bounds,
            FlowRect {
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
        let nodes = [FlowNode::<()> {
            id: "a".into(),
            position: FlowPoint { x: 7.0, y: 9.0 },
            ..Default::default()
        }];

        let bounds = get_nodes_bounds(&nodes, FlowPoint::default());

        assert_eq!(
            bounds,
            FlowRect {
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
            FlowPoint { x: 0.25, y: 0.5 },
        );

        assert_eq!(
            rect,
            FlowRect {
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
            FlowRect {
                x: 0.0,
                y: 0.0,
                width: 10.0,
                height: 10.0,
            },
            FlowRect {
                x: 5.0,
                y: 5.0,
                width: 10.0,
                height: 10.0,
            },
        );

        assert_eq!(
            rect,
            FlowRect {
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
        let a = FlowRect {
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
            FlowRect {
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
            FlowRect {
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
        let query = FlowRect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };

        let found = get_intersecting_nodes(
            query,
            &nodes,
            FlowPoint::default(),
            IntersectionMode::Partial,
        );
        let ids: Vec<&str> = found.iter().map(|node| node.id.as_str()).collect();

        assert_eq!(
            ids,
            ["n1", "n2", "n4"],
            "partial mode must count any overlap; got {ids:?}",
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
        let query = FlowRect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };

        let found = get_intersecting_nodes(
            query,
            &nodes,
            FlowPoint::default(),
            IntersectionMode::Contained,
        );
        let ids: Vec<&str> = found.iter().map(|node| node.id.as_str()).collect();

        assert_eq!(
            ids,
            ["n1", "n4"],
            "contained mode must require full coverage of one rectangle; got {ids:?}",
        );
    }

    #[test]
    fn is_node_intersecting_modes() {
        let query = FlowRect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };
        let n1 = sized_node("n1", 0.0, 0.0, 10.0, 10.0);
        let n2 = sized_node("n2", 5.0, 5.0, 10.0, 10.0);

        assert!(
            is_node_intersecting(&n2, query, FlowPoint::default(), IntersectionMode::Partial),
            "a partially overlapping node must intersect in partial mode",
        );
        assert!(
            !is_node_intersecting(
                &n2,
                query,
                FlowPoint::default(),
                IntersectionMode::Contained
            ),
            "a partially overlapping node must not intersect in contained mode",
        );
        assert!(
            is_node_intersecting(&n1, query, FlowPoint::default(), IntersectionMode::Partial),
            "an identical node must intersect in partial mode",
        );
        assert!(
            is_node_intersecting(
                &n1,
                query,
                FlowPoint::default(),
                IntersectionMode::Contained
            ),
            "an identical node must intersect in contained mode",
        );
    }

    #[test]
    fn intersection_zero_area_quirk() {
        // The reference evaluates containment unconditionally, so a
        // zero-area rectangle (an unmeasured node, say) matches any query.
        let query = FlowRect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };
        let zero_size = sized_node("z", 50.0, 50.0, 0.0, 0.0);
        let real_size = sized_node("r", 50.0, 50.0, 5.0, 5.0);

        assert!(
            is_node_intersecting(
                &zero_size,
                query,
                FlowPoint::default(),
                IntersectionMode::Partial
            ),
            "a zero-area node must intersect in partial mode (0 >= 0)",
        );
        assert!(
            is_node_intersecting(
                &zero_size,
                query,
                FlowPoint::default(),
                IntersectionMode::Contained
            ),
            "a zero-area node must intersect in contained mode (0 >= 0)",
        );
        assert!(
            !is_node_intersecting(
                &real_size,
                query,
                FlowPoint::default(),
                IntersectionMode::Partial
            ),
            "a disjoint node with area must not intersect in partial mode",
        );
        assert!(
            !is_node_intersecting(
                &real_size,
                query,
                FlowPoint::default(),
                IntersectionMode::Contained
            ),
            "a disjoint node with area must not intersect in contained mode",
        );
    }

    #[test]
    fn outgoers_and_incomers() {
        let nodes = [
            FlowNode::<()> {
                id: "a".into(),
                ..Default::default()
            },
            FlowNode::<()> {
                id: "b".into(),
                ..Default::default()
            },
            FlowNode::<()> {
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
            FlowNode::<()> {
                id: "a".into(),
                ..Default::default()
            },
            FlowNode::<()> {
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
