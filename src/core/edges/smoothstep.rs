//! Rounded orthogonal (smoothstep) paths, plus the curve sampling and
//! tangent helpers shared by every routed kind.

use std::fmt::Write;

use super::step::{bend, bend_tangents, points_for_route};
use super::{CURVE_SAMPLES, EdgeEndpoint, EdgePath, SmoothStepOptions, cubic_point, round_coord};
use crate::core::viewport::Point;

/// The smoothstep path plus the polyline it bends around.
pub(super) fn smoothstep_parts(
    source: EdgeEndpoint,
    target: EdgeEndpoint,
    options: SmoothStepOptions,
) -> (EdgePath, Vec<Point>) {
    let (path_points, label_x, label_y, offset_x, offset_y) = points_for_route(
        source.point,
        source.side,
        target.point,
        target.side,
        options.center,
        options.offset,
        options.step_position,
    );

    let mut path = format!(
        "M{} {}",
        round_coord(path_points[0].x),
        round_coord(path_points[0].y),
    );

    for window in path_points.windows(3) {
        path.push_str(&bend(
            window[0],
            window[1],
            window[2],
            options.border_radius,
        ));
    }

    let last = path_points[path_points.len() - 1];
    let _ = write!(path, "L{} {}", round_coord(last.x), round_coord(last.y));

    (
        EdgePath {
            path,
            label_x,
            label_y,
            offset_x,
            offset_y,
        },
        path_points,
    )
}

/// Orthogonal route with rounded corners (reference `getSmoothStepPath`).
#[must_use = "the generated path is returned; no state is changed"]
pub fn smoothstep_path(
    source: EdgeEndpoint,
    target: EdgeEndpoint,
    options: SmoothStepOptions,
) -> EdgePath {
    smoothstep_parts(source, target, options).0
}

/// Samples a cubic bezier at `CURVE_SAMPLES` steps.
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "a sample index to t is inherent to sampling; the count is a fixed small constant"
)]
pub(super) fn sample_cubic(
    source: Point,
    source_control: Point,
    target_control: Point,
    target: Point,
) -> Vec<Point> {
    let mut points = Vec::with_capacity(CURVE_SAMPLES + 1);
    points.push(source);

    for index in 1..=CURVE_SAMPLES {
        let t = index as f64 / CURVE_SAMPLES as f64;

        points.push(cubic_point(
            source,
            source_control,
            target_control,
            target,
            t,
        ));
    }

    points
}

/// Subdivisions per rounded corner when sampling the painted arcs for hit
/// testing.
///
/// The count is even, so the arc midpoint (`t = 0.5`) is always a sampled
/// point. A quadratic arc deviates from its chord by at most
/// `bend * sqrt(2) / (4 * BEND_SAMPLES^2)` — the sagitta of one subdivision
/// of a right-angle corner — which is about 0.003pt at the default radius
/// of 5 and still under 0.05pt at a radius of 80, far below the tenth-of-a
/// point the painted coordinates round to.
const BEND_SAMPLES: usize = 24;

/// Point on the quadratic Bézier curve at parameter `t`, where 0 is the
/// start tangent, the corner is the control point, and 1 is the end
/// tangent.
fn quadratic_point(start: Point, control: Point, end: Point, t: f64) -> Point {
    let inverse = 1.0 - t;
    let start_weight = inverse * inverse;
    let control_weight = 2.0 * inverse * t;
    let end_weight = t * t;

    Point {
        x: start.x * start_weight + control.x * control_weight + end.x * end_weight,
        y: start.y * start_weight + control.y * control_weight + end.y * end_weight,
    }
}

/// Pushes `point` unless it repeats the last sampled point.
///
/// Rounded corners on short segments, collinear triples and a zero border
/// radius all produce points that coincide with their neighbour; keeping
/// them would add zero-length segments the distance measure then walks
/// for nothing.
fn push_sampled_point(sampled: &mut Vec<Point>, point: Point) {
    if sampled.last() == Some(&point) {
        return;
    }

    sampled.push(point);
}

/// Expands sharp orthogonal route `points` into the hit-testing polyline
/// that follows the painted geometry.
///
/// Straight runs walk to each corner's tangent points (see
/// [`bend_tangents`], the same helper the path string is formatted from),
/// and each rounded corner is replaced by samples along the quadratic arc
/// through the corner itself. A collinear corner keeps its route point,
/// and a zero `border_radius` collapses both tangents onto the corner, so
/// the sharp polyline comes back unchanged apart from duplicate points.
/// The first and last sampled points stay exactly the route endpoints.
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "a sample index to t is inherent to sampling; the count is a fixed small constant"
)]
pub(super) fn sample_rounded_route(points: &[Point], border_radius: f64) -> Vec<Point> {
    if points.len() < 2 {
        return points.to_vec();
    }

    let mut sampled = Vec::with_capacity(points.len() + points.len() * BEND_SAMPLES);

    push_sampled_point(&mut sampled, points[0]);

    for index in 1..points.len() - 1 {
        let corner = points[index];

        match bend_tangents(points[index - 1], corner, points[index + 1], border_radius) {
            None => push_sampled_point(&mut sampled, corner),
            Some((tangent_in, tangent_out)) => {
                push_sampled_point(&mut sampled, tangent_in);

                // The arc is a convex combination of the two tangents and
                // the corner, so every sample lies inside their per-axis
                // hull. Clamp to that hull: the floating-point weights can
                // sum a hair past 1, which would otherwise leave samples
                // an epsilon outside the hull (and keep the duplicates a
                // zero-radius corner should collapse).
                let min_x = tangent_in.x.min(corner.x).min(tangent_out.x);
                let max_x = tangent_in.x.max(corner.x).max(tangent_out.x);
                let min_y = tangent_in.y.min(corner.y).min(tangent_out.y);
                let max_y = tangent_in.y.max(corner.y).max(tangent_out.y);

                for step in 1..BEND_SAMPLES {
                    let t = step as f64 / BEND_SAMPLES as f64;

                    let point = quadratic_point(tangent_in, corner, tangent_out, t);

                    // `f64::clamp` panics on a NaN bound, and a NaN corner
                    // coordinate on an axis makes every hull bound on that
                    // axis NaN; pass that axis through so NaN propagates
                    // like everywhere else instead of panicking. The
                    // ordering check is false only for a NaN bound, since
                    // `min`/`max` otherwise guarantee `min <= max`.
                    let x = if min_x <= max_x {
                        point.x.clamp(min_x, max_x)
                    } else {
                        point.x
                    };
                    let y = if min_y <= max_y {
                        point.y.clamp(min_y, max_y)
                    } else {
                        point.y
                    };

                    push_sampled_point(&mut sampled, Point { x, y });
                }

                push_sampled_point(&mut sampled, tangent_out);
            }
        }
    }

    push_sampled_point(&mut sampled, points[points.len() - 1]);
    sampled
}

/// The end tangents of a cubic: the source points away from the curve, the
/// target along it.
pub(super) fn cubic_tangents(
    source: Point,
    target: Point,
    source_control: Point,
    target_control: Point,
) -> (Point, Point) {
    let source_tangent = Point {
        x: source.x - source_control.x,
        y: source.y - source_control.y,
    };
    let target_tangent = Point {
        x: target.x - target_control.x,
        y: target.y - target_control.y,
    };

    // A control point can sit on its endpoint, leaving no tangent; the chord
    // is the direction a marker then points along.
    (
        non_zero_or(
            source_tangent,
            Point {
                x: source.x - target.x,
                y: source.y - target.y,
            },
        ),
        non_zero_or(
            target_tangent,
            Point {
                x: target.x - source.x,
                y: target.y - source.y,
            },
        ),
    )
}

/// `direction` when it has length, else `fallback`.
fn non_zero_or(direction: Point, fallback: Point) -> Point {
    if direction.x.hypot(direction.y) <= f64::MIN_POSITIVE {
        fallback
    } else {
        direction
    }
}

/// The end tangents of a polyline: the first points back, the last forward.
pub(super) fn polyline_tangents(points: &[Point]) -> (Point, Point) {
    let fallback = Point { x: 1.0, y: 0.0 };

    if points.len() < 2 {
        return (fallback, fallback);
    }

    let first = points[0];
    let last = points[points.len() - 1];
    let mut source_tangent = Point {
        x: first.x - points[1].x,
        y: first.y - points[1].y,
    };
    let mut target_tangent = Point {
        x: last.x - points[points.len() - 2].x,
        y: last.y - points[points.len() - 2].y,
    };

    for window in points.windows(2) {
        let candidate = Point {
            x: window[0].x - window[1].x,
            y: window[0].y - window[1].y,
        };

        if candidate.x.hypot(candidate.y) > f64::MIN_POSITIVE {
            source_tangent = candidate;
            break;
        }
    }

    for window in points.windows(2).rev() {
        let candidate = Point {
            x: window[1].x - window[0].x,
            y: window[1].y - window[0].y,
        };

        if candidate.x.hypot(candidate.y) > f64::MIN_POSITIVE {
            target_tangent = candidate;
            break;
        }
    }

    (source_tangent, target_tangent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::edges::tests::assert_golden;
    use crate::core::edges::{EdgeEndpoint, FlowPosition, SmoothStepOptions};
    use crate::core::viewport::Point;

    #[test]
    fn smoothstep_bottom_to_top() {
        let edge = smoothstep_path(
            EdgeEndpoint {
                point: Point { x: 0.0, y: 0.0 },
                side: FlowPosition::Bottom,
            },
            EdgeEndpoint {
                point: Point { x: 0.0, y: 100.0 },
                side: FlowPosition::Top,
            },
            SmoothStepOptions::default(),
        );

        assert_golden(
            &edge,
            "M0 0L0 100",
            (0.0, 50.0),
            (0.0, 50.0),
            "smoothstep bottom-to-top",
        );
    }

    #[test]
    fn smoothstep_right_to_left() {
        let edge = smoothstep_path(
            EdgeEndpoint {
                point: Point { x: 0.0, y: 0.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: Point { x: 100.0, y: 100.0 },
                side: FlowPosition::Left,
            },
            SmoothStepOptions::default(),
        );

        assert_golden(
            &edge,
            "M0 0L 45,0Q 50,0 50,5L 50,95Q 50,100 55,100L100 100",
            (50.0, 50.0),
            (50.0, 50.0),
            "smoothstep right-to-left",
        );
    }

    #[test]
    fn smoothstep_same_side_overlap() {
        let edge = smoothstep_path(
            EdgeEndpoint {
                point: Point { x: 0.0, y: 0.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: Point { x: 10.0, y: 60.0 },
                side: FlowPosition::Right,
            },
            SmoothStepOptions::default(),
        );

        assert_golden(
            &edge,
            "M0 0L 25,0Q 30,0 30,5L 30,55Q 30,60 25,60L10 60",
            (30.0, 30.0),
            (5.0, 30.0),
            "smoothstep same-side overlap",
        );
    }

    #[test]
    fn smoothstep_mixed_positions() {
        let edge = smoothstep_path(
            EdgeEndpoint {
                point: Point { x: 0.0, y: 0.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: Point { x: 100.0, y: 50.0 },
                side: FlowPosition::Bottom,
            },
            SmoothStepOptions::default(),
        );

        assert_golden(
            &edge,
            "M0 0L 15,0Q 20,0 20,5L 20,65Q 20,70 25,70L 95,70Q 100,70 100,65L100 50",
            (60.0, 70.0),
            (50.0, 25.0),
            "smoothstep mixed positions",
        );
    }

    #[test]
    fn smoothstep_custom_options() {
        let edge = smoothstep_path(
            EdgeEndpoint {
                point: Point { x: 0.0, y: 0.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: Point { x: 100.0, y: 100.0 },
                side: FlowPosition::Left,
            },
            SmoothStepOptions {
                border_radius: 8.0,
                offset: 24.0,
                step_position: 0.2,
                center: None,
            },
        );

        assert_golden(
            &edge,
            "M0 0L 26.4,0Q 34.4,0 34.4,8L 34.4,92Q 34.4,100 42.4,100L100 100",
            (34.4, 50.0),
            (50.0, 50.0),
            "smoothstep custom options",
        );
    }

    #[test]
    fn smoothstep_explicit_center() {
        let edge = smoothstep_path(
            EdgeEndpoint {
                point: Point { x: 0.0, y: 0.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: Point { x: 100.0, y: 100.0 },
                side: FlowPosition::Left,
            },
            SmoothStepOptions {
                center: Some(Point { x: 20.0, y: 50.0 }),
                ..SmoothStepOptions::default()
            },
        );

        assert_golden(
            &edge,
            "M0 0L 15,0Q 20,0 20,5L 20,95Q 20,100 25,100L100 100",
            (20.0, 50.0),
            (50.0, 50.0),
            "smoothstep with an explicit center override",
        );
    }

    #[test]
    fn smoothstep_clamped_bends() {
        let edge = smoothstep_path(
            EdgeEndpoint {
                point: Point { x: 0.0, y: 0.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: Point { x: 30.0, y: 0.0 },
                side: FlowPosition::Left,
            },
            SmoothStepOptions {
                border_radius: 20.0,
                ..SmoothStepOptions::default()
            },
        );

        assert_golden(
            &edge,
            "M0 0L20 0L10 0L30 0",
            (15.0, 0.0),
            (15.0, 0.0),
            "smoothstep with bends collapsing to straight lines",
        );
    }

    #[test]
    fn smoothstep_clamped_bends_corner() {
        let edge = smoothstep_path(
            EdgeEndpoint {
                point: Point { x: 0.0, y: 0.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: Point { x: 100.0, y: 20.0 },
                side: FlowPosition::Left,
            },
            SmoothStepOptions {
                border_radius: 20.0,
                ..SmoothStepOptions::default()
            },
        );

        assert_golden(
            &edge,
            "M0 0L 40,0Q 50,0 50,10L 50,10Q 50,20 60,20L100 20",
            (50.0, 10.0),
            (50.0, 10.0),
            "smoothstep with bend sizes clamped by short segments",
        );
    }

    #[test]
    fn sampled_rounded_route_follows_the_painted_arcs() {
        // The canonical right-to-left route: radius 5 rounds the (50, 0)
        // corner between tangents (45, 0) and (50, 5), so the arc midpoint
        // is 0.25 * (45, 0) + 0.5 * (50, 0) + 0.25 * (50, 5) = (48.75, 1.25).
        let route = vec![
            Point { x: 0.0, y: 0.0 },
            Point { x: 50.0, y: 0.0 },
            Point { x: 50.0, y: 100.0 },
            Point { x: 100.0, y: 100.0 },
        ];

        let sampled = sample_rounded_route(&route, 5.0);

        assert_eq!(
            sampled.first(),
            Some(&route[0]),
            "sampling keeps the route start exactly",
        );
        assert_eq!(
            sampled.last(),
            Some(&route[route.len() - 1]),
            "sampling keeps the route end exactly",
        );
        assert!(
            sampled.contains(&Point { x: 48.75, y: 1.25 }),
            "the first corner's arc midpoint must be sampled; got {sampled:?}",
        );
        assert!(
            sampled.contains(&Point { x: 51.25, y: 98.75 }),
            "the second corner's arc midpoint must be sampled; got {sampled:?}",
        );
        assert!(
            !sampled.contains(&Point { x: 50.0, y: 0.0 }),
            "the sharp corner the paint cuts must not be sampled; got {sampled:?}",
        );

        for pair in sampled.windows(2) {
            assert_ne!(
                pair[0], pair[1],
                "sampling must not emit consecutive duplicates; got {sampled:?}",
            );
        }

        // A zero radius collapses both tangents onto the corner, so the
        // sharp polyline comes back (with duplicates folded away).
        let sharp = sample_rounded_route(&route, 0.0);

        assert_eq!(sharp, route, "a zero radius keeps the sharp corners");
    }

    #[test]
    fn sampled_rounded_route_passes_nan_coordinates_through() {
        // A NaN corner coordinate makes every hull bound on that axis NaN,
        // and `f64::clamp` panics on a NaN bound; sampling must pass the
        // axis through (and let NaN propagate) instead of panicking.
        let route = vec![
            Point { x: 0.0, y: 0.0 },
            Point {
                x: 50.0,
                y: f64::NAN,
            },
            Point { x: 50.0, y: 100.0 },
            Point { x: 100.0, y: 100.0 },
        ];

        let sampled = sample_rounded_route(&route, 5.0);

        assert!(
            sampled.iter().any(|point| point.y.is_nan()),
            "the NaN coordinate must propagate into the samples; got {sampled:?}",
        );
    }
}
