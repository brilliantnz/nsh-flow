//! Cubic bezier edge paths: the curvature-scaled bezier and the simple bezier.
//!
//! Control points leave each handle along its side; the curved bezier scales
//! the offset with curvature, while the simple bezier uses axis midpoints.

use super::{EdgeEndpoint, EdgePath, FlowPosition, round_coord};
use crate::core::viewport::Point;

/// Control point offset along a handle's axis, including the negative-distance branch.
fn control_offset(distance: f64, curvature: f64) -> f64 {
    if distance >= 0.0 {
        0.5 * distance
    } else {
        curvature * 25.0 * (-distance).sqrt()
    }
}

/// Control point for a curved edge, offset according to the handle side.
fn get_control_with_curvature(
    position: FlowPosition,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    curvature: f64,
) -> Point {
    match position {
        FlowPosition::Left => Point {
            x: x1 - control_offset(x1 - x2, curvature),
            y: y1,
        },
        FlowPosition::Right => Point {
            x: x1 + control_offset(x2 - x1, curvature),
            y: y1,
        },
        FlowPosition::Top => Point {
            x: x1,
            y: y1 - control_offset(y1 - y2, curvature),
        },
        FlowPosition::Bottom => Point {
            x: x1,
            y: y1 + control_offset(y2 - y1, curvature),
        },
    }
}

/// Control point for a simple bezier: the midpoint of the handle-pair axis.
#[expect(
    clippy::manual_midpoint,
    reason = "the reference uses 0.5 * (a + b); f64::midpoint can round differently"
)]
fn get_control(position: FlowPosition, x1: f64, y1: f64, x2: f64, y2: f64) -> Point {
    if matches!(position, FlowPosition::Left | FlowPosition::Right) {
        Point {
            x: 0.5 * (x1 + x2),
            y: y1,
        }
    } else {
        Point {
            x: x1,
            y: 0.5 * (y1 + y2),
        }
    }
}

/// Midpoint of a cubic bezier, with its distances from the source handle.
fn bezier_edge_center(
    source: Point,
    target: Point,
    source_control: Point,
    target_control: Point,
) -> (f64, f64, f64, f64) {
    let center_x =
        source.x * 0.125 + source_control.x * 0.375 + target_control.x * 0.375 + target.x * 0.125;

    let center_y =
        source.y * 0.125 + source_control.y * 0.375 + target_control.y * 0.375 + target.y * 0.125;

    let offset_x = (center_x - source.x).abs();
    let offset_y = (center_y - source.y).abs();

    (center_x, center_y, offset_x, offset_y)
}

/// The two control points of the cubic bezier between two handle endpoints.
///
/// Each control leaves its handle along the handle's side, offset by half the
/// distance to the other end (or the reference's curvature-scaled offset when
/// the ends face away). These are the points [`bezier_path`] draws, so a hit
/// test samples the same curve the canvas paints.
#[must_use = "the control points are returned; no state is changed"]
pub fn bezier_control_points(
    source: EdgeEndpoint,
    target: EdgeEndpoint,
    curvature: f64,
) -> (Point, Point) {
    let source_control = get_control_with_curvature(
        source.side,
        source.point.x,
        source.point.y,
        target.point.x,
        target.point.y,
        curvature,
    );
    let target_control = get_control_with_curvature(
        target.side,
        target.point.x,
        target.point.y,
        source.point.x,
        source.point.y,
        curvature,
    );

    (source_control, target_control)
}

/// Cubic bezier path between two handle endpoints (reference `getBezierPath`).
#[must_use = "the generated path is returned; no state is changed"]
pub fn bezier_path(source: EdgeEndpoint, target: EdgeEndpoint, curvature: f64) -> EdgePath {
    let (source_control, target_control) = bezier_control_points(source, target, curvature);

    let (label_x, label_y, offset_x, offset_y) =
        bezier_edge_center(source.point, target.point, source_control, target_control);

    let path = format!(
        "M{},{} C{},{} {},{} {},{}",
        round_coord(source.point.x),
        round_coord(source.point.y),
        round_coord(source_control.x),
        round_coord(source_control.y),
        round_coord(target_control.x),
        round_coord(target_control.y),
        round_coord(target.point.x),
        round_coord(target.point.y),
    );

    EdgePath {
        path,
        label_x,
        label_y,
        offset_x,
        offset_y,
    }
}

/// The two control points of a simple bezier: each is the midpoint of its
/// handle's axis.
#[must_use = "the control points are returned; no state is changed"]
pub fn simple_bezier_control_points(source: EdgeEndpoint, target: EdgeEndpoint) -> (Point, Point) {
    let source_control = get_control(
        source.side,
        source.point.x,
        source.point.y,
        target.point.x,
        target.point.y,
    );
    let target_control = get_control(
        target.side,
        target.point.x,
        target.point.y,
        source.point.x,
        source.point.y,
    );

    (source_control, target_control)
}

/// Simple bezier path with side-based control points (reference `getSimpleBezierPath`).
#[must_use = "the generated path is returned; no state is changed"]
pub fn simple_bezier_path(source: EdgeEndpoint, target: EdgeEndpoint) -> EdgePath {
    let (source_control, target_control) = simple_bezier_control_points(source, target);

    let (label_x, label_y, offset_x, offset_y) =
        bezier_edge_center(source.point, target.point, source_control, target_control);

    let path = format!(
        "M{},{} C{},{} {},{} {},{}",
        round_coord(source.point.x),
        round_coord(source.point.y),
        round_coord(source_control.x),
        round_coord(source_control.y),
        round_coord(target_control.x),
        round_coord(target_control.y),
        round_coord(target.point.x),
        round_coord(target.point.y),
    );

    EdgePath {
        path,
        label_x,
        label_y,
        offset_x,
        offset_y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::edges::tests::assert_golden;
    use crate::core::edges::{DEFAULT_CURVATURE, EdgeEndpoint, FlowPosition};
    use crate::core::viewport::Point;

    #[test]
    fn bezier_right_to_left() {
        let edge = bezier_path(
            EdgeEndpoint {
                point: Point { x: 0.0, y: 20.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: Point { x: 150.0, y: 100.0 },
                side: FlowPosition::Left,
            },
            DEFAULT_CURVATURE,
        );

        assert_golden(
            &edge,
            "M0,20 C75,20 75,100 150,100",
            (75.0, 60.0),
            (75.0, 40.0),
            "bezier right-to-left",
        );
    }

    #[test]
    fn bezier_control_points_match_the_painted_path() {
        let (source_control, target_control) = bezier_control_points(
            EdgeEndpoint {
                point: Point { x: 0.0, y: 20.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: Point { x: 150.0, y: 100.0 },
                side: FlowPosition::Left,
            },
            DEFAULT_CURVATURE,
        );

        assert_eq!(
            source_control,
            Point { x: 75.0, y: 20.0 },
            "the source control must match the golden path's first control",
        );
        assert_eq!(
            target_control,
            Point { x: 75.0, y: 100.0 },
            "the target control must match the golden path's second control",
        );
    }

    #[test]
    fn bezier_default_positions() {
        let edge = bezier_path(
            EdgeEndpoint {
                point: Point { x: 0.0, y: 0.0 },
                side: FlowPosition::Bottom,
            },
            EdgeEndpoint {
                point: Point { x: 100.0, y: 100.0 },
                side: FlowPosition::Top,
            },
            DEFAULT_CURVATURE,
        );

        assert_golden(
            &edge,
            "M0,0 C0,50 100,50 100,100",
            (50.0, 50.0),
            (50.0, 50.0),
            "bezier default positions",
        );
    }

    #[test]
    fn bezier_negative_distance_control_offset() {
        let edge = bezier_path(
            EdgeEndpoint {
                point: Point { x: 200.0, y: 50.0 },
                side: FlowPosition::Left,
            },
            EdgeEndpoint {
                point: Point { x: 100.0, y: 50.0 },
                side: FlowPosition::Left,
            },
            DEFAULT_CURVATURE,
        );

        assert_golden(
            &edge,
            "M200,50 C150,50 37.5,50 100,50",
            (107.8125, 50.0),
            (92.1875, 0.0),
            "bezier with negative control distance",
        );
    }

    #[test]
    fn simple_bezier_bottom_to_top() {
        let edge = simple_bezier_path(
            EdgeEndpoint {
                point: Point { x: 0.0, y: 0.0 },
                side: FlowPosition::Bottom,
            },
            EdgeEndpoint {
                point: Point { x: 0.0, y: 100.0 },
                side: FlowPosition::Top,
            },
        );

        assert_golden(
            &edge,
            "M0,0 C0,50 0,50 0,100",
            (0.0, 50.0),
            (0.0, 50.0),
            "simple bezier bottom-to-top",
        );
    }

    #[test]
    fn simple_bezier_left_to_right() {
        let edge = simple_bezier_path(
            EdgeEndpoint {
                point: Point { x: 0.0, y: 0.0 },
                side: FlowPosition::Left,
            },
            EdgeEndpoint {
                point: Point { x: 200.0, y: 80.0 },
                side: FlowPosition::Right,
            },
        );

        assert_golden(
            &edge,
            "M0,0 C100,0 100,80 200,80",
            (100.0, 40.0),
            (100.0, 40.0),
            "simple bezier left-to-right",
        );
    }
}
