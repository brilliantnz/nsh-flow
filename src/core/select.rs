//! Selection math: rectangles, containment, edge hit-testing, and covered nodes.
//!
//! Pure geometry over flow coordinates: no NSH types and no controller. A drag
//! on the pane turns into a rectangle with
//! [`rect_from_points`](crate::core::select::rect_from_points), a node counts as covered by
//! [`node_fully_inside`](crate::core::select::node_fully_inside) or by the overlap
//! [`get_intersecting_nodes`](crate::core::graph::get_intersecting_nodes)
//! reports, and a press resolves to the nearest painted edge with
//! [`closest_edge`](crate::core::select::closest_edge).

use super::edges::{EdgeEndpoint, bezier_control_points};
use super::elements::FlowNode;
use super::graph::{IntersectionMode, get_intersecting_nodes, node_rect};
use super::viewport::{FlowPoint, FlowRect};

/// How many straight segments approximate a painted bezier for hit-testing.
///
/// The reference hit-tests its canvas paths directly; sampling the same cubic
/// at 32 steps keeps a press within a few points of the curve, well inside the
/// default 20-point [`closest_edge`] width.
const BEZIER_HIT_SAMPLES: usize = 32;

/// How a box selection decides that a node is covered.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SelectionMode {
    /// Any overlap between the box and the node's box counts.
    #[default]
    Partial,

    /// The node's whole box must be inside the selection box.
    Full,
}

/// The rectangle spanned by two corners, normalized to a positive size.
///
/// The corners are the drag's start and end points: the result's left edge is
/// the smaller x and its top edge the smaller y, whichever way the drag went.
#[must_use]
pub fn rect_from_points(a: FlowPoint, b: FlowPoint) -> FlowRect {
    FlowRect {
        x: a.x.min(b.x),
        y: a.y.min(b.y),
        width: (a.x - b.x).abs(),
        height: (a.y - b.y).abs(),
    }
}

/// Whether `inner` lies entirely inside `outer`.
///
/// Rectangles are expected normalized (as [`rect_from_points`] and
/// [`node_rect`] produce them). Edges compare
/// inclusively, so a node flush with the selection box counts as covered.
#[must_use]
pub fn node_fully_inside(outer: FlowRect, inner: FlowRect) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.width <= outer.x + outer.width
        && inner.y + inner.height <= outer.y + outer.height
}

/// The point of a cubic bezier at `t`.
fn bezier_point(
    source: FlowPoint,
    source_control: FlowPoint,
    target_control: FlowPoint,
    target: FlowPoint,
    t: f64,
) -> FlowPoint {
    let inverse = 1.0 - t;
    let source_weight = inverse * inverse * inverse;
    let source_control_weight = 3.0 * inverse * inverse * t;
    let target_control_weight = 3.0 * inverse * t * t;
    let target_weight = t * t * t;

    FlowPoint {
        x: source.x * source_weight
            + source_control.x * source_control_weight
            + target_control.x * target_control_weight
            + target.x * target_weight,
        y: source.y * source_weight
            + source_control.y * source_control_weight
            + target_control.y * target_control_weight
            + target.y * target_weight,
    }
}

/// The Euclidean distance between two points.
fn distance(a: FlowPoint, b: FlowPoint) -> f64 {
    ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt()
}

/// The distance from `point` to the segment `a`–`b`.
fn distance_to_segment(point: FlowPoint, a: FlowPoint, b: FlowPoint) -> f64 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let length_squared = dx * dx + dy * dy;

    if length_squared <= f64::MIN_POSITIVE {
        return distance(point, a);
    }

    let along = (((point.x - a.x) * dx + (point.y - a.y) * dy) / length_squared).clamp(0.0, 1.0);
    let nearest = FlowPoint {
        x: a.x + dx * along,
        y: a.y + dy * along,
    };

    distance(point, nearest)
}

/// The distance from `point` to the painted bezier, as a sampled polyline.
///
/// The cubic is evaluated at `t = i / samples` for every step and the result
/// is the smallest distance to the segments between them; `samples` is raised
/// to at least one, so a zero or one-step request still measures the chord.
#[must_use]
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "a sample index to t is inherent to sampling; a count this large is far beyond any hit test"
)]
pub fn distance_to_bezier(
    point: FlowPoint,
    source: EdgeEndpoint,
    target: EdgeEndpoint,
    curvature: f64,
    samples: usize,
) -> f64 {
    let samples = samples.max(1);
    let (source_control, target_control) = bezier_control_points(source, target, curvature);
    let step = samples as f64;

    let mut previous = source.point;
    let mut nearest = f64::INFINITY;

    for index in 1..=samples {
        let t = index as f64 / step;
        let next = bezier_point(
            source.point,
            source_control,
            target_control,
            target.point,
            t,
        );

        nearest = nearest.min(distance_to_segment(point, previous, next));
        previous = next;
    }

    nearest
}

/// The nearest edge whose painted bezier passes within `width` of `point`.
///
/// `edges` yields each edge's id with its two painted endpoints. The search
/// keeps iteration order: on an exact tie the first edge wins. An edge farther
/// than `width` is ignored, so `None` means the press landed on no edge.
#[must_use]
pub fn closest_edge<'a>(
    point: FlowPoint,
    edges: impl Iterator<Item = (&'a str, EdgeEndpoint, EdgeEndpoint)>,
    curvature: f64,
    width: f64,
) -> Option<&'a str> {
    let mut nearest: Option<(&'a str, f64)> = None;

    for (id, source, target) in edges {
        let distance = distance_to_bezier(point, source, target, curvature, BEZIER_HIT_SAMPLES);

        if distance > width {
            continue;
        }

        if nearest.is_none_or(|(_, best)| distance < best) {
            nearest = Some((id, distance));
        }
    }

    nearest.map(|(id, _)| id)
}

/// The nodes a selection box covers, in input order.
///
/// [`SelectionMode::Partial`] counts any overlap and delegates to the core's
/// partial intersection (the reference's `partially = true`).
/// [`SelectionMode::Full`] requires the node's whole box inside the selection
/// box. `origin` is the node origin every node's box is measured from, as the
/// rest of the view measures it.
#[must_use]
pub fn nodes_in_box<T>(
    nodes: &[FlowNode<T>],
    rect: FlowRect,
    origin: FlowPoint,
    mode: SelectionMode,
) -> Vec<&FlowNode<T>> {
    match mode {
        SelectionMode::Partial => {
            get_intersecting_nodes(rect, nodes, origin, IntersectionMode::Partial)
        }
        SelectionMode::Full => nodes
            .iter()
            .filter(|node| node_fully_inside(rect, node_rect(node, origin)))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::edges::{DEFAULT_CURVATURE, FlowPosition};
    use crate::core::elements::FlowSize;

    fn point(x: f64, y: f64) -> FlowPoint {
        FlowPoint { x, y }
    }

    fn endpoint(x: f64, y: f64, side: FlowPosition) -> EdgeEndpoint {
        EdgeEndpoint {
            point: point(x, y),
            side,
        }
    }

    fn sized_node(id: &str, x: f64, y: f64, width: f64, height: f64) -> FlowNode<()> {
        FlowNode {
            id: id.into(),
            position: point(x, y),
            measured: Some(FlowSize { width, height }),
            ..Default::default()
        }
    }

    #[test]
    fn rect_from_points_normalizes_both_drag_directions() {
        let forward = rect_from_points(point(10.0, 20.0), point(110.0, 80.0));
        let backward = rect_from_points(point(110.0, 80.0), point(10.0, 20.0));

        assert_eq!(
            forward,
            FlowRect {
                x: 10.0,
                y: 20.0,
                width: 100.0,
                height: 60.0,
            },
            "a down-right drag must keep its start as the top-left corner",
        );
        assert_eq!(
            backward, forward,
            "the rectangle must not depend on the drag's direction",
        );
    }

    #[test]
    fn node_fully_inside_is_inclusive_and_rejects_partial_boxes() {
        let outer = FlowRect {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
        };

        assert!(
            node_fully_inside(
                outer,
                FlowRect {
                    x: 10.0,
                    y: 10.0,
                    width: 50.0,
                    height: 50.0,
                }
            ),
            "a box inside the outer rectangle must be contained",
        );
        assert!(
            node_fully_inside(outer, outer),
            "a rectangle flushed with the outer edges must be contained",
        );
        assert!(
            !node_fully_inside(
                outer,
                FlowRect {
                    x: -1.0,
                    y: 10.0,
                    width: 50.0,
                    height: 50.0,
                }
            ),
            "a box crossing the left edge must not be contained",
        );
        assert!(
            !node_fully_inside(
                outer,
                FlowRect {
                    x: 80.0,
                    y: 10.0,
                    width: 30.0,
                    height: 50.0,
                }
            ),
            "a box crossing the right edge must not be contained",
        );
    }

    #[test]
    fn distance_to_a_known_bezier() {
        // The golden right-to-left edge: (0, 20) → (150, 100) with the
        // controls (75, 20) and (75, 100); its midpoint is (75, 60).
        let source = endpoint(0.0, 20.0, FlowPosition::Right);
        let target = endpoint(150.0, 100.0, FlowPosition::Left);

        let on_curve = distance_to_bezier(
            point(75.0, 60.0),
            source,
            target,
            DEFAULT_CURVATURE,
            BEZIER_HIT_SAMPLES,
        );
        assert!(
            on_curve < 1e-9,
            "the curve's midpoint must have distance 0; got {on_curve}",
        );

        let near = distance_to_bezier(
            point(75.0, 60.5),
            source,
            target,
            DEFAULT_CURVATURE,
            BEZIER_HIT_SAMPLES,
        );
        assert!(
            near < 1.0,
            "a point half a point off the curve must be near it; got {near}",
        );

        let far = distance_to_bezier(
            point(75.0, 200.0),
            source,
            target,
            DEFAULT_CURVATURE,
            BEZIER_HIT_SAMPLES,
        );
        assert!(
            far > 100.0,
            "a point above the curve must be far from it; got {far}",
        );
    }

    #[test]
    fn closest_edge_picks_the_nearer_and_honours_the_width() {
        let near = (
            "near",
            endpoint(0.0, 0.0, FlowPosition::Right),
            endpoint(100.0, 0.0, FlowPosition::Left),
        );
        let far = (
            "far",
            endpoint(0.0, 200.0, FlowPosition::Right),
            endpoint(100.0, 200.0, FlowPosition::Left),
        );
        let edges = [near, far];

        let hit = closest_edge(
            point(50.0, 10.0),
            edges
                .iter()
                .map(|(id, source, target)| (*id, *source, *target)),
            DEFAULT_CURVATURE,
            20.0,
        );
        assert_eq!(hit, Some("near"), "the nearer edge must win");

        let miss = closest_edge(
            point(50.0, 10.0),
            edges
                .iter()
                .map(|(id, source, target)| (*id, *source, *target)),
            DEFAULT_CURVATURE,
            5.0,
        );
        assert_eq!(miss, None, "an edge beyond the width must be ignored");
    }

    #[test]
    fn closest_edge_ties_keep_iteration_order() {
        let first = (
            "first",
            endpoint(0.0, 0.0, FlowPosition::Right),
            endpoint(100.0, 0.0, FlowPosition::Left),
        );
        let second = (
            "second",
            endpoint(0.0, 0.0, FlowPosition::Right),
            endpoint(100.0, 0.0, FlowPosition::Left),
        );
        let edges = [first, second];

        let hit = closest_edge(
            point(50.0, 0.0),
            edges
                .iter()
                .map(|(id, source, target)| (*id, *source, *target)),
            DEFAULT_CURVATURE,
            10.0,
        );
        assert_eq!(hit, Some("first"), "an exact tie must keep the first edge");
    }

    #[test]
    fn nodes_in_box_partial_counts_touches_and_full_requires_containment() {
        let nodes = [
            sized_node("inside", 0.0, 0.0, 10.0, 10.0),
            sized_node("edge", 5.0, 5.0, 10.0, 10.0),
            sized_node("outside", 20.0, 20.0, 5.0, 5.0),
        ];
        let rect = FlowRect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };

        let partial = nodes_in_box(&nodes, rect, FlowPoint::default(), SelectionMode::Partial);
        let partial_ids: Vec<&str> = partial.iter().map(|node| node.id.as_str()).collect();
        assert_eq!(
            partial_ids,
            ["inside", "edge"],
            "partial mode must count a touching node; got {partial_ids:?}",
        );

        let full = nodes_in_box(&nodes, rect, FlowPoint::default(), SelectionMode::Full);
        let full_ids: Vec<&str> = full.iter().map(|node| node.id.as_str()).collect();
        assert_eq!(
            full_ids,
            ["inside"],
            "full mode must require the whole node box; got {full_ids:?}",
        );
    }
}
