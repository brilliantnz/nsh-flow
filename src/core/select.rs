//! Selection math: rectangles, containment, edge hit-testing, and covered nodes.
//!
//! Pure geometry over flow coordinates, with no view or controller types. A drag
//! on the pane turns into a rectangle with
//! [`rect_from_points`](crate::core::select::rect_from_points), a node counts as covered by
//! [`node_fully_inside`](crate::core::select::node_fully_inside) or by the overlap
//! [`get_intersecting_nodes`](crate::core::graph::get_intersecting_nodes)
//! reports, and a press resolves to the nearest painted edge with
//! [`closest_edge`](crate::core::select::closest_edge).

use super::edges::{
    CURVE_SAMPLES, DEFAULT_CURVATURE, EdgeEndpoint, PathKind, PathOptions, bezier_control_points,
    round_coord, routed_path, simple_bezier_control_points,
};
use super::elements::Node;
use super::graph::{IntersectionMode, get_intersecting_nodes};
use super::subflows::{Placement, PlacementNode, absolute_boxes};
use super::viewport::{Point, Rect};

/// How a box selection decides that a node is covered.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SelectionMode {
    /// Any positive-area overlap between the box and the node's box counts.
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
pub fn rect_from_points(a: Point, b: Point) -> Rect {
    Rect::from_points(a, b)
}

/// Whether `inner` lies entirely inside `outer`.
///
/// Rectangles are expected normalized (as [`rect_from_points`] and
/// [`node_rect`] produce them). Edges compare
/// inclusively, so a node flush with the selection box counts as covered.
#[must_use]
pub fn node_fully_inside(outer: Rect, inner: Rect) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.width <= outer.x + outer.width
        && inner.y + inner.height <= outer.y + outer.height
}

/// The distance from `point` to the segment `a`–`b`.
fn distance_to_segment(point: Point, a: Point, b: Point) -> f64 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let length_squared = dx * dx + dy * dy;

    if length_squared <= f64::MIN_POSITIVE {
        return point.distance(a);
    }

    let along = (((point.x - a.x) * dx + (point.y - a.y) * dy) / length_squared).clamp(0.0, 1.0);
    let nearest = Point {
        x: a.x + dx * along,
        y: a.y + dy * along,
    };

    point.distance(nearest)
}

/// `point` with each coordinate rounded to a tenth of a flow unit, the
/// coordinates the painted path string carries (see `round_coord`).
fn rounded_point(point: Point) -> Point {
    Point {
        x: round_coord(point.x),
        y: round_coord(point.y),
    }
}

/// The distance from `point` to a cubic sampled from its rounded endpoints
/// and control points, as a sampled polyline.
///
/// Rounding the four cubic inputs first makes the samples lie on the curve
/// the canvas paints from the rounded path string, instead of the exact
/// curve: at a zero interaction width a point on the painted start or
/// curve must measure zero. The cubic is evaluated at `t = i / samples`
/// for every step and the result is the smallest distance to the segments
/// between them; `samples` is raised to at least one, so a zero or one-step
/// request still measures the chord.
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "a sample index to t is inherent to sampling; a count this large is far beyond any hit test"
)]
fn distance_to_rounded_cubic(
    point: Point,
    source: Point,
    source_control: Point,
    target_control: Point,
    target: Point,
    samples: usize,
) -> f64 {
    let samples = samples.max(1);
    let step = samples as f64;

    let source = rounded_point(source);
    let source_control = rounded_point(source_control);
    let target_control = rounded_point(target_control);
    let target = rounded_point(target);

    let mut previous = source;
    let mut nearest = f64::INFINITY;

    for index in 1..=samples {
        let t = index as f64 / step;
        let next =
            crate::core::edges::cubic_point(source, source_control, target_control, target, t);

        nearest = nearest.min(distance_to_segment(point, previous, next));
        previous = next;
    }

    nearest
}

/// The distance from `point` to the painted bezier, as a sampled polyline.
///
/// The cubic is evaluated at `t = i / samples` for every step and the result
/// is the smallest distance to the segments between them; `samples` is raised
/// to at least one, so a zero or one-step request still measures the chord.
/// Its endpoints and controls are rounded to the painted path-string
/// coordinates, so a point on the painted curve measures the distance the
/// canvas shows.
#[must_use]
pub fn distance_to_bezier(
    point: Point,
    source: EdgeEndpoint,
    target: EdgeEndpoint,
    curvature: f64,
    samples: usize,
) -> f64 {
    let (source_control, target_control) = bezier_control_points(source, target, curvature);

    distance_to_rounded_cubic(
        point,
        source.point,
        source_control,
        target_control,
        target.point,
        samples,
    )
}

/// One painted edge offered to [`closest_edge`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeHit<'a> {
    /// The edge's id.
    pub id: &'a str,

    /// The painted source endpoint.
    pub source: EdgeEndpoint,

    /// The painted target endpoint.
    pub target: EdgeEndpoint,

    /// How the edge is routed.
    pub kind: PathKind,

    /// The route's options.
    pub options: PathOptions,
}

/// The distance from `point` to the painted edge `edge`, in flow points.
///
/// Hit geometry follows the painted string, not the exact route: `Straight`
/// and `Step` measure the sharp route polyline with every point rounded to a
/// tenth (the painted endpoints and corners), `SmoothStep` measures the
/// arc-sampled polyline that follows its painted quadratic bends (rounded
/// the same way), and the curved kinds sample the cubic from its rounded
/// endpoints and control points at the same 48 steps the canvas sampling
/// uses. A point exactly
/// on the painted start therefore measures zero even at a zero interaction
/// width. Label, midpoint and marker placement never read this measure and
/// stay on the exact geometry.
#[must_use]
pub fn distance_to_edge(point: Point, edge: EdgeHit<'_>) -> f64 {
    match edge.kind {
        PathKind::Bezier => {
            let curvature = edge.options.curvature.unwrap_or(DEFAULT_CURVATURE);
            let (source_control, target_control) =
                bezier_control_points(edge.source, edge.target, curvature);

            distance_to_rounded_cubic(
                point,
                edge.source.point,
                source_control,
                target_control,
                edge.target.point,
                CURVE_SAMPLES,
            )
        }
        PathKind::SimpleBezier => {
            let (source_control, target_control) =
                simple_bezier_control_points(edge.source, edge.target);

            distance_to_rounded_cubic(
                point,
                edge.source.point,
                source_control,
                target_control,
                edge.target.point,
                CURVE_SAMPLES,
            )
        }
        PathKind::Straight | PathKind::Step | PathKind::SmoothStep => {
            let routed = routed_path(edge.kind, edge.source, edge.target, edge.options);
            rounded_polyline_distance(point, &routed.points)
        }
    }
}

/// The smallest distance from `point` to a polyline whose points are first
/// rounded to a tenth, the painted coordinates, in flow points.
fn rounded_polyline_distance(point: Point, points: &[Point]) -> f64 {
    if points.len() < 2 {
        return points
            .first()
            .map_or(f64::INFINITY, |only| point.distance(rounded_point(*only)));
    }

    points
        .windows(2)
        .map(|window| {
            distance_to_segment(point, rounded_point(window[0]), rounded_point(window[1]))
        })
        .fold(f64::INFINITY, f64::min)
}

/// The distance from `point` to an already-measured polyline, in flow points.
///
/// [`edge_polyline`] returns points in this form (already rounded where the
/// painted coordinates are rounded), so a cached polyline measures the same
/// distance as [`distance_to_edge`] without rebuilding the route.
pub(crate) fn polyline_distance(point: Point, points: &[Point]) -> f64 {
    if points.len() < 2 {
        return points
            .first()
            .map_or(f64::INFINITY, |only| point.distance(*only));
    }

    points
        .windows(2)
        .map(|window| distance_to_segment(point, window[0], window[1]))
        .fold(f64::INFINITY, f64::min)
}

/// The sampled polyline [`distance_to_edge`] measures: the rounded painted
/// coordinates for straight and orthogonal routes, and the sampled cubic
/// from the rounded endpoints and controls for the curved kinds.
pub(crate) fn edge_polyline(edge: EdgeHit<'_>) -> Vec<Point> {
    match edge.kind {
        PathKind::Bezier => {
            let curvature = edge.options.curvature.unwrap_or(DEFAULT_CURVATURE);
            let (source_control, target_control) =
                bezier_control_points(edge.source, edge.target, curvature);

            rounded_cubic_points(
                edge.source.point,
                source_control,
                target_control,
                edge.target.point,
                CURVE_SAMPLES,
            )
        }
        PathKind::SimpleBezier => {
            let (source_control, target_control) =
                simple_bezier_control_points(edge.source, edge.target);

            rounded_cubic_points(
                edge.source.point,
                source_control,
                target_control,
                edge.target.point,
                CURVE_SAMPLES,
            )
        }
        PathKind::Straight | PathKind::Step | PathKind::SmoothStep => {
            let routed = routed_path(edge.kind, edge.source, edge.target, edge.options);

            routed.points.into_iter().map(rounded_point).collect()
        }
    }
}

/// The rounded cubic samples as a polyline: the rounded source first, then
/// each sample at `t = i / samples`, matching [`distance_to_rounded_cubic`].
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "a sample index to t is inherent to sampling; a count this large is far beyond any hit test"
)]
fn rounded_cubic_points(
    source: Point,
    source_control: Point,
    target_control: Point,
    target: Point,
    samples: usize,
) -> Vec<Point> {
    let samples = samples.max(1);
    let step = samples as f64;

    let source = rounded_point(source);
    let source_control = rounded_point(source_control);
    let target_control = rounded_point(target_control);
    let target = rounded_point(target);

    let mut points = Vec::with_capacity(samples.saturating_add(1));
    points.push(source);

    for index in 1..=samples {
        let t = index as f64 / step;
        points.push(crate::core::edges::cubic_point(
            source,
            source_control,
            target_control,
            target,
            t,
        ));
    }

    points
}

/// The nearest edge whose painted route passes within `width` of `point`.
///
/// The search keeps iteration order: on an exact tie the first edge wins. An
/// edge farther than `width` is ignored, so `None` means the press landed on
/// no edge.
#[must_use]
pub fn closest_edge<'a>(
    point: Point,
    edges: impl Iterator<Item = EdgeHit<'a>>,
    width: f64,
) -> Option<&'a str> {
    let mut nearest: Option<(&'a str, f64)> = None;

    for edge in edges {
        let distance = distance_to_edge(point, edge);

        if distance > width {
            continue;
        }

        if nearest.is_none_or(|(_, best)| distance < best) {
            nearest = Some((edge.id, distance));
        }
    }

    nearest.map(|(id, _)| id)
}

/// The nodes a selection box covers, in input order.
///
/// [`SelectionMode::Partial`] counts any positive-area overlap and delegates
/// to the core's partial intersection (the reference's `partially = true`).
/// [`SelectionMode::Full`] requires the node's whole box inside the selection
/// box. `origin` is the node origin every node's box is measured from, as the
/// rest of the view measures it.
#[must_use]
pub fn nodes_in_box<T>(
    nodes: &[Node<T>],
    rect: Rect,
    origin: Point,
    mode: SelectionMode,
) -> Vec<&Node<T>> {
    match mode {
        SelectionMode::Partial => {
            get_intersecting_nodes(rect, nodes, origin, IntersectionMode::Partial)
        }
        SelectionMode::Full => {
            let placements: Vec<Placement<'_>> =
                nodes.iter().map(PlacementNode::placement).collect();
            let boxes = absolute_boxes(&placements, origin);

            nodes
                .iter()
                .filter(|node| {
                    boxes
                        .get(&node.id)
                        .is_some_and(|box_| node_fully_inside(rect, *box_))
                })
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::edges::{DEFAULT_CURVATURE, FlowPosition};
    use crate::core::elements::Size;

    fn point(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    fn endpoint(x: f64, y: f64, side: FlowPosition) -> EdgeEndpoint {
        EdgeEndpoint {
            point: point(x, y),
            side,
        }
    }

    fn sized_node(id: &str, x: f64, y: f64, width: f64, height: f64) -> Node<()> {
        Node {
            id: id.into(),
            position: point(x, y),
            measured: Some(Size { width, height }),
            ..Default::default()
        }
    }

    #[test]
    fn rect_from_points_normalizes_both_drag_directions() {
        let forward = rect_from_points(point(10.0, 20.0), point(110.0, 80.0));
        let backward = rect_from_points(point(110.0, 80.0), point(10.0, 20.0));

        assert_eq!(
            forward,
            Rect {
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
        let outer = Rect {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
        };

        assert!(
            node_fully_inside(
                outer,
                Rect {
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
                Rect {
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
                Rect {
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

        let on_curve = distance_to_bezier(point(75.0, 60.0), source, target, DEFAULT_CURVATURE, 48);
        assert!(
            on_curve < 1e-9,
            "the curve's midpoint must have distance 0; got {on_curve}",
        );

        let near = distance_to_bezier(point(75.0, 60.5), source, target, DEFAULT_CURVATURE, 48);
        assert!(
            near < 1.0,
            "a point half a point off the curve must be near it; got {near}",
        );

        let far = distance_to_bezier(point(75.0, 200.0), source, target, DEFAULT_CURVATURE, 48);
        assert!(
            far > 100.0,
            "a point above the curve must be far from it; got {far}",
        );
    }

    fn hit(id: &str, source: EdgeEndpoint, target: EdgeEndpoint, kind: PathKind) -> EdgeHit<'_> {
        EdgeHit {
            id,
            source,
            target,
            kind,
            options: PathOptions::default(),
        }
    }

    #[test]
    fn cached_polylines_measure_the_same_distance_as_the_edge() {
        let points = [
            point(0.0, 0.0),
            point(50.0, 0.0),
            point(10.04, 20.06),
            point(40.0, 50.0),
            point(75.0, 60.5),
            point(-12.3, 44.4),
            point(130.24, 88.06),
        ];

        for kind in [
            PathKind::Straight,
            PathKind::Step,
            PathKind::SmoothStep,
            PathKind::Bezier,
            PathKind::SimpleBezier,
        ] {
            let edge = hit(
                "edge",
                endpoint(10.04, 20.06, FlowPosition::Right),
                endpoint(130.24, 88.06, FlowPosition::Bottom),
                kind,
            );
            let sampled = edge_polyline(edge);

            for point in points {
                let direct = distance_to_edge(point, edge);
                let cached = polyline_distance(point, &sampled);
                assert!(
                    (direct - cached).abs() < 1e-12,
                    "{kind:?}: {point:?} measured {direct} directly and {cached} from the cached polyline",
                );
            }
        }
    }

    #[test]
    fn closest_edge_picks_the_nearer_and_honours_the_width() {
        let near = hit(
            "near",
            endpoint(0.0, 0.0, FlowPosition::Right),
            endpoint(100.0, 0.0, FlowPosition::Left),
            PathKind::Straight,
        );
        let far = hit(
            "far",
            endpoint(0.0, 200.0, FlowPosition::Right),
            endpoint(100.0, 200.0, FlowPosition::Left),
            PathKind::Straight,
        );
        let edges = [near, far];

        let selected = closest_edge(point(50.0, 10.0), edges.iter().copied(), 20.0);
        assert_eq!(selected, Some("near"), "the nearer edge must win");

        let miss = closest_edge(point(50.0, 10.0), edges.iter().copied(), 5.0);
        assert_eq!(miss, None, "an edge beyond the width must be ignored");
    }

    #[test]
    fn closest_edge_ties_keep_iteration_order() {
        let first = hit(
            "first",
            endpoint(0.0, 0.0, FlowPosition::Right),
            endpoint(100.0, 0.0, FlowPosition::Left),
            PathKind::Straight,
        );
        let second = hit(
            "second",
            endpoint(0.0, 0.0, FlowPosition::Right),
            endpoint(100.0, 0.0, FlowPosition::Left),
            PathKind::Straight,
        );
        let edges = [first, second];

        let selected = closest_edge(point(50.0, 0.0), edges.iter().copied(), 10.0);
        assert_eq!(
            selected,
            Some("first"),
            "an exact tie must keep the first edge",
        );
    }

    #[test]
    fn distance_to_each_kind_at_known_offsets() {
        let straight = hit(
            "straight",
            endpoint(0.0, 0.0, FlowPosition::Right),
            endpoint(100.0, 0.0, FlowPosition::Left),
            PathKind::Straight,
        );
        assert!(
            (distance_to_edge(point(50.0, 10.0), straight) - 10.0).abs() < 1e-9,
            "a point 10 points off a straight edge must measure 10",
        );

        for kind in [PathKind::Step, PathKind::SmoothStep] {
            let orthogonal = hit(
                "orthogonal",
                endpoint(0.0, 0.0, FlowPosition::Right),
                endpoint(100.0, 100.0, FlowPosition::Left),
                kind,
            );
            assert!(
                distance_to_edge(point(50.0, 50.0), orthogonal) < 1e-9,
                "the route passes through (50, 50) for {kind:?}",
            );
            assert!(
                (distance_to_edge(point(40.0, 50.0), orthogonal) - 10.0).abs() < 1e-9,
                "a point 10 points beside the middle segment must measure 10 for {kind:?}",
            );
        }

        let bezier = hit(
            "bezier",
            endpoint(0.0, 20.0, FlowPosition::Right),
            endpoint(150.0, 100.0, FlowPosition::Left),
            PathKind::Bezier,
        );
        assert!(
            distance_to_edge(point(75.0, 60.0), bezier) < 1e-6,
            "the curve's midpoint must be on the sampled path",
        );
        assert!(
            distance_to_edge(point(75.0, 60.5), bezier) < 1.0,
            "a point half a point off the curve must be near it",
        );

        let simple = hit(
            "simple",
            endpoint(0.0, 0.0, FlowPosition::Bottom),
            endpoint(0.0, 100.0, FlowPosition::Top),
            PathKind::SimpleBezier,
        );
        assert!(
            (distance_to_edge(point(10.0, 50.0), simple) - 10.0).abs() < 1e-6,
            "the simple bezier is a vertical line here",
        );
    }

    #[test]
    fn distance_measures_the_rounded_painted_geometry() {
        // The painted straight start is (10, 20.1): the exact start
        // (10.04, 20.06) rounds to it, so the painted point measures zero
        // even though it sits off the exact segment.
        let straight = hit(
            "straight",
            endpoint(10.04, 20.06, FlowPosition::Right),
            endpoint(30.24, 40.0, FlowPosition::Left),
            PathKind::Straight,
        );
        let painted_start = distance_to_edge(point(10.0, 20.1), straight);
        assert!(
            painted_start < 1e-9,
            "the painted straight start must measure zero; got {painted_start}",
        );

        // The painted bezier's rounded controls are (20.1, 20.1) and
        // (20.1, 40) between the rounded ends (10, 20.1) and (30.2, 40);
        // its midpoint (t = 0.5, a sampled vertex) is (20.1, 30.05) and
        // must measure zero through both distance measures.
        let source = endpoint(10.04, 20.06, FlowPosition::Right);
        let target = endpoint(30.24, 40.0, FlowPosition::Left);
        let midpoint = point(20.1, 30.05);

        let bezier_distance = distance_to_bezier(midpoint, source, target, DEFAULT_CURVATURE, 48);
        assert!(
            bezier_distance < 1e-9,
            "the painted bezier midpoint must measure zero; got {bezier_distance}",
        );

        let bezier = hit("bezier", source, target, PathKind::Bezier);
        let edge_distance = distance_to_edge(midpoint, bezier);
        assert!(
            edge_distance < 1e-9,
            "the painted bezier midpoint must measure zero via the edge; got {edge_distance}",
        );
    }

    #[test]
    fn smoothstep_distance_measures_the_rounded_arc() {
        // The canonical smoothstep route (0, 0) → (100, 100) paints its
        // first corner as `L 45,0 Q 50,0 50,5`: the quadratic arc between
        // tangents (45, 0) and (50, 5) through the sharp corner (50, 0).
        // Its midpoint is (48.75, 1.25) — about 1.77pt from that corner.
        let smoothstep = hit(
            "smoothstep",
            endpoint(0.0, 0.0, FlowPosition::Right),
            endpoint(100.0, 100.0, FlowPosition::Left),
            PathKind::SmoothStep,
        );

        // The distance measure rounds sampled points to a tenth (the
        // painted coordinates), so the midpoint lands within a few
        // hundredths rather than exactly zero.
        let arc_midpoint = distance_to_edge(point(48.75, 1.25), smoothstep);
        assert!(
            arc_midpoint < 0.1,
            "the painted arc midpoint must measure ~0; got {arc_midpoint}",
        );

        let sharp_corner = distance_to_edge(point(50.0, 0.0), smoothstep);
        assert!(
            sharp_corner > 1.0,
            "the sharp corner the paint cuts must no longer measure zero; got {sharp_corner}",
        );
        assert!(
            sharp_corner < 2.0,
            "the sharp corner sits ~1.77pt from the arc midpoint; got {sharp_corner}",
        );
    }

    #[test]
    fn nodes_in_box_partial_needs_positive_area_and_full_requires_containment() {
        let nodes = [
            sized_node("inside", 0.0, 0.0, 10.0, 10.0),
            sized_node("edge", 5.0, 5.0, 10.0, 10.0),
            sized_node("flush", 10.0, 0.0, 10.0, 10.0),
            sized_node("sliver", 9.9, 0.0, 10.0, 10.0),
            sized_node("outside", 20.0, 20.0, 5.0, 5.0),
        ];
        let rect = Rect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };

        let partial = nodes_in_box(&nodes, rect, Point::default(), SelectionMode::Partial);
        let partial_ids: Vec<&str> = partial.iter().map(|node| node.id.as_str()).collect();
        assert_eq!(
            partial_ids,
            ["inside", "edge", "sliver"],
            "partial mode must count positive-area overlap (a 0.1pt sliver counts, \
             zero-area flush contact does not); got {partial_ids:?}",
        );

        let full = nodes_in_box(&nodes, rect, Point::default(), SelectionMode::Full);
        let full_ids: Vec<&str> = full.iter().map(|node| node.id.as_str()).collect();
        assert_eq!(
            full_ids,
            ["inside"],
            "full mode must require the whole node box; got {full_ids:?}",
        );
    }
}
