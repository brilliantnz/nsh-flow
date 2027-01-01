//! Collision placement for built-in edge labels.
//!
//! Labels are native flow-space views, so their boxes are placed in flow
//! coordinates: the same overlap holds at any zoom. The pass runs over the
//! routed generation and the placed node boxes only when the app opts in;
//! with the prop unset the labels stay at their route midpoints.

use crate::bridge::LabelCollision;
use crate::core::edges::routed_path;
use crate::core::viewport::{Point, Rect};

use super::RoutedEdge;

/// Fractions of the route a colliding label tries after its midpoint.
const ALTERNATE_FRACTIONS: [f64; 2] = [0.72, 0.28];

/// Flow-space gap between stacked label boxes in dodge mode.
const DODGE_GAP: f64 = 2.0;

/// One built-in label offered to the collision placement pass.
pub(crate) struct LabelRequest<'a> {
    /// The edge's position in the payload list.
    pub(crate) edge_index: usize,

    /// The edge's route, for its midpoint and alternate positions.
    pub(crate) routed: &'a RoutedEdge,

    /// Estimated label box width in flow points.
    pub(crate) width: f64,

    /// Estimated label box height in flow points.
    pub(crate) height: f64,
}

/// Where one label lands, or that it is hidden.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LabelPlacement {
    /// The label center's horizontal flow coordinate.
    pub(crate) x: f64,

    /// The label center's vertical flow coordinate.
    pub(crate) y: f64,

    /// Whether no candidate was free, so the label stays unrendered.
    pub(crate) hidden: bool,
}

impl LabelPlacement {
    /// A hidden label (its coordinates are unused).
    const HIDDEN: Self = Self {
        x: 0.0,
        y: 0.0,
        hidden: true,
    };
}

/// Places labels largest-first around `node_rects`.
///
/// Each label first checks its route midpoint; when that overlaps a placed
/// label or a node box, it tries positions along the route (and in dodge
/// mode, offsets beside the route). A label with no free candidate is hidden.
/// Placements are returned aligned with `requests`; `edge_index` is kept for
/// the caller's lookup and does not affect priority (larger area, then wider,
/// then earlier request order).
#[must_use]
pub(crate) fn place_labels(
    requests: &[LabelRequest<'_>],
    node_rects: &[Rect],
    mode: LabelCollision,
) -> Vec<LabelPlacement> {
    let mut order: Vec<usize> = (0..requests.len()).collect();
    order.sort_by(|&left, &right| {
        let left = &requests[left];
        let right = &requests[right];
        let left_area = left.width * left.height;
        let right_area = right.width * right.height;

        right_area
            .total_cmp(&left_area)
            .then_with(|| right.width.total_cmp(&left.width))
            .then_with(|| left.edge_index.cmp(&right.edge_index))
    });

    let mut occupied: Vec<Rect> = node_rects.to_vec();
    let mut placements = vec![LabelPlacement::HIDDEN; requests.len()];

    for index in order {
        let request = &requests[index];
        if !request.width.is_finite()
            || !request.height.is_finite()
            || request.width <= 0.0
            || request.height <= 0.0
        {
            continue;
        }

        let anchor = request.routed.label_anchor();

        if !anchor.x.is_finite() || !anchor.y.is_finite() {
            continue;
        }

        let anchor_rect = label_rect(anchor, request.width, request.height);

        if is_free(anchor_rect, &occupied) {
            placements[index] = LabelPlacement {
                x: anchor.x,
                y: anchor.y,
                hidden: false,
            };
            occupied.push(anchor_rect);
            continue;
        }

        let candidates = route_candidates(request, mode);
        let mut chosen = None;

        for point in candidates {
            if !point.x.is_finite() || !point.y.is_finite() {
                continue;
            }

            let rect = label_rect(point, request.width, request.height);

            if is_free(rect, &occupied) {
                chosen = Some((point, rect));
                break;
            }
        }

        if let Some((point, rect)) = chosen {
            placements[index] = LabelPlacement {
                x: point.x,
                y: point.y,
                hidden: false,
            };
            occupied.push(rect);
        }
    }

    placements
}

/// The free positions a colliding label tries after its midpoint.
fn route_candidates(request: &LabelRequest<'_>, mode: LabelCollision) -> Vec<Point> {
    let points = route_polyline(request.routed);
    let anchor = request.routed.label_anchor();
    let mut candidates = Vec::new();

    for fraction in ALTERNATE_FRACTIONS {
        if let Some(point) = point_at_fraction(&points, fraction)
            && point.distance(anchor) > 0.01
        {
            candidates.push(point);
        }
    }

    if matches!(mode, LabelCollision::Dodge) {
        let normal = anchor_normal(&points);
        let offset = request.height + DODGE_GAP;

        for side in [-1.0, 1.0] {
            candidates.push(Point {
                x: anchor.x + normal.0 * offset * side,
                y: anchor.y + normal.1 * offset * side,
            });
        }
    }

    candidates
}

/// The sampled polyline of an edge route, used for alternate label points.
fn route_polyline(routed: &RoutedEdge) -> Vec<Point> {
    routed_path(
        routed.resolved.kind,
        routed.source,
        routed.target,
        routed.resolved.path_options,
    )
    .points
}

/// The point at an arc-length fraction along `points`, when the route has a
/// length.
fn point_at_fraction(points: &[Point], fraction: f64) -> Option<Point> {
    let total: f64 = points
        .windows(2)
        .map(|pair| pair[0].distance(pair[1]))
        .sum();

    if !total.is_finite() || total <= 0.0 {
        return points.first().copied();
    }

    let target = total * fraction.clamp(0.0, 1.0);
    let mut walked = 0.0;

    for pair in points.windows(2) {
        let length = pair[0].distance(pair[1]);

        if walked + length >= target && length > 0.0 {
            let local = (target - walked) / length;

            return Some(Point {
                x: pair[0].x + (pair[1].x - pair[0].x) * local,
                y: pair[0].y + (pair[1].y - pair[0].y) * local,
            });
        }

        walked += length;
    }

    points.last().copied()
}

/// The unit normal to the route around its midpoint, for dodge offsets.
fn anchor_normal(points: &[Point]) -> (f64, f64) {
    let backward = point_at_fraction(points, 0.28);
    let forward = point_at_fraction(points, 0.72);
    let (dx, dy) = match (backward, forward) {
        (Some(from), Some(to)) => (to.x - from.x, to.y - from.y),
        _ => (1.0, 0.0),
    };
    let length = dx.hypot(dy);

    if length.is_finite() && length > 0.0 {
        (-dy / length, dx / length)
    } else {
        (0.0, 1.0)
    }
}

/// The flow-space box around a label center.
fn label_rect(center: Point, width: f64, height: f64) -> Rect {
    Rect {
        x: center.x - width * 0.5,
        y: center.y - height * 0.5,
        width,
        height,
    }
}

/// Whether `rect` overlaps no occupied box.
fn is_free(rect: Rect, occupied: &[Rect]) -> bool {
    !occupied.iter().any(|other| rects_overlap(rect, *other))
}

/// Whether two boxes share positive area.
fn rects_overlap(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::edges::{EdgeEndpoint, FlowPosition, PathKind, PathOptions};
    use crate::core::viewport::Rect;

    use super::super::{ResolvedEdgeOptions, RoutedEdge};

    fn straight_routed() -> RoutedEdge {
        let source = EdgeEndpoint {
            point: Point { x: 0.0, y: 0.0 },
            side: FlowPosition::Right,
        };
        let target = EdgeEndpoint {
            point: Point { x: 200.0, y: 0.0 },
            side: FlowPosition::Left,
        };
        let path_options = PathOptions::default();
        let path = routed_path(PathKind::Straight, source, target, path_options);

        RoutedEdge {
            id: "e".to_owned(),
            path,
            resolved: ResolvedEdgeOptions {
                kind: PathKind::Straight,
                path_options,
                marker_start: None,
                marker_end: None,
                marker_start_ink: None,
                marker_end_ink: None,
                animated: false,
                selectable: None,
                deletable: None,
            },
            source,
            target,
            bounds: Rect::default(),
        }
    }

    fn request(
        routed: &RoutedEdge,
        edge_index: usize,
        width: f64,
        height: f64,
    ) -> LabelRequest<'_> {
        LabelRequest {
            edge_index,
            routed,
            width,
            height,
        }
    }

    fn assert_close(got: f64, want: f64, context: &str) {
        assert!(
            (got - want).abs() < 1e-9,
            "{context}: got {got}, want {want}",
        );
    }

    #[test]
    fn a_free_label_stays_at_its_route_midpoint() {
        let routed = straight_routed();
        let requests = [request(&routed, 0, 80.0, 24.0)];
        let placements = place_labels(&requests, &[], LabelCollision::Hide);

        assert!(!placements[0].hidden, "a free label stays visible");
        assert_close(
            placements[0].x,
            100.0,
            "the midpoint of a 200-point straight route",
        );
        assert_close(placements[0].y, 0.0, "the midpoint's y");
    }

    #[test]
    fn a_non_finite_anchor_is_hidden() {
        let mut routed = straight_routed();
        routed.path.path.label_x = f64::NAN;
        let requests = [request(&routed, 0, 40.0, 20.0)];
        let placements = place_labels(&requests, &[], LabelCollision::Hide);

        assert!(
            placements[0].hidden,
            "a non-finite route anchor must not place a label",
        );
    }

    #[test]
    fn a_colliding_label_moves_along_the_route() {
        let routed = straight_routed();
        let requests = [
            request(&routed, 0, 40.0, 24.0),
            request(&routed, 1, 20.0, 24.0),
        ];
        let placements = place_labels(&requests, &[], LabelCollision::Hide);

        assert!(
            !placements[0].hidden && !placements[1].hidden,
            "both labels stay visible while an alternate route point is free",
        );
        assert_close(
            placements[0].x,
            100.0,
            "the larger label keeps the midpoint",
        );
        assert!(
            placements[1].x > 100.0,
            "the smaller label moves to the route point at 0.72",
        );
    }

    #[test]
    fn a_label_with_no_free_point_is_hidden() {
        let routed = straight_routed();
        let node = Rect {
            x: -100.0,
            y: -20.0,
            width: 400.0,
            height: 40.0,
        };
        let requests = [request(&routed, 0, 80.0, 24.0)];
        let placements = place_labels(&requests, &[node], LabelCollision::Hide);

        assert!(
            placements[0].hidden,
            "a label whose route points all overlap a node is hidden",
        );
    }

    #[test]
    fn dodge_moves_a_label_beside_the_route_where_hide_hides_it() {
        let routed = straight_routed();
        let band = Rect {
            x: -100.0,
            y: -10.0,
            width: 400.0,
            height: 20.0,
        };
        let requests = [request(&routed, 0, 80.0, 20.0)];

        let hidden = place_labels(&requests, &[band], LabelCollision::Hide);
        assert!(hidden[0].hidden, "the band blocks every along-route spot");

        let dodged = place_labels(&requests, &[band], LabelCollision::Dodge);
        assert!(!dodged[0].hidden, "dodge finds a spot beside the route");
        assert_close(dodged[0].x, 100.0, "the dodged label keeps its midpoint x");
        assert!(
            dodged[0].y.abs() > 10.0,
            "the dodged label clears the node band vertically",
        );
    }

    #[test]
    fn the_largest_label_is_placed_first() {
        let routed = straight_routed();
        // Block both alternate route points (0.28 and 0.72 of the segment)
        // but leave the midpoint open, so only the first label placed fits.
        let obstacles = [
            Rect {
                x: 40.0,
                y: -50.0,
                width: 30.0,
                height: 100.0,
            },
            Rect {
                x: 132.0,
                y: -50.0,
                width: 30.0,
                height: 100.0,
            },
        ];
        let requests = [
            request(&routed, 0, 10.0, 20.0),
            request(&routed, 1, 20.0, 20.0),
        ];
        let placements = place_labels(&requests, &obstacles, LabelCollision::Hide);

        assert!(
            !placements[1].hidden,
            "the larger label takes the free midpoint even when listed second",
        );
        assert_close(placements[1].x, 100.0, "the larger label's midpoint x");
        assert!(
            placements[0].hidden,
            "the smaller label has no free route point left",
        );
    }
}
