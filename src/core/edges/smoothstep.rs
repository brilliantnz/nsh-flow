//! Rounded orthogonal (smoothstep) paths, plus the curve sampling and
//! tangent helpers shared by every routed kind.

use std::fmt::Write;

use super::step::{bend, points_for_route};
use super::{CURVE_SAMPLES, EdgeEndpoint, EdgePath, SmoothStepOptions};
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

    let mut path = format!("M{} {}", path_points[0].x, path_points[0].y);

    for window in path_points.windows(3) {
        path.push_str(&bend(
            window[0],
            window[1],
            window[2],
            options.border_radius,
        ));
    }

    let last = path_points[path_points.len() - 1];
    let _ = write!(path, "L{} {}", last.x, last.y);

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
        let inverse = 1.0 - t;
        let source_weight = inverse * inverse * inverse;
        let source_control_weight = 3.0 * inverse * inverse * t;
        let target_control_weight = 3.0 * inverse * t * t;
        let target_weight = t * t * t;

        points.push(Point {
            x: source.x * source_weight
                + source_control.x * source_control_weight
                + target_control.x * target_control_weight
                + target.x * target_weight,
            y: source.y * source_weight
                + source_control.y * source_control_weight
                + target_control.y * target_control_weight
                + target.y * target_weight,
        });
    }

    points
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
}
