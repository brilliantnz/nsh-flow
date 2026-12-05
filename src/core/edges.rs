//! Edge path construction: bezier, straight, and orthogonal routes.
//!
//! Paths are built in flow coordinates, following the reference implementation
//! of the edge path helpers. All geometry is computed with `f64`.

use std::fmt::Write;

use super::viewport::FlowPoint;

/// Which side of a node a handle is attached to.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FlowPosition {
    /// Handle on the left edge of the node, pointing in the negative x direction.
    Left,

    /// Handle on the right edge of the node, pointing in the positive x direction.
    Right,

    /// Handle on the top edge of the node, pointing in the negative y direction.
    Top,

    /// Handle on the bottom edge of the node, pointing in the positive y direction.
    Bottom,
}

/// One end of an edge: a handle point in flow coordinates plus the side it sits on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeEndpoint {
    /// Handle position in flow coordinates.
    pub point: FlowPoint,

    /// Side of the node that the handle is attached to.
    pub side: FlowPosition,
}

/// An edge path ready to render, with label placement data.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgePath {
    /// SVG path string (`d` attribute shape: M/C/L/Q commands).
    pub path: String,

    /// X position of the path's midpoint, for edge labels.
    pub label_x: f64,

    /// Y position of the path's midpoint, for edge labels.
    pub label_y: f64,

    /// Horizontal distance from the source handle to the label position.
    pub offset_x: f64,

    /// Vertical distance from the source handle to the label position.
    pub offset_y: f64,
}

/// Knobs for the smoothstep path, with the reference defaults.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SmoothStepOptions {
    /// Corner rounding in points. Reference default: 5.
    pub border_radius: f64,

    /// How far the path leaves the handle before turning. Reference default: 20.
    pub offset: f64,

    /// Where the bend happens along the route: 0 at the source, 1 at the target. Reference default: 0.5.
    pub step_position: f64,

    /// Overrides the derived bend center when set.
    pub center: Option<FlowPoint>,
}

impl Default for SmoothStepOptions {
    fn default() -> Self {
        Self {
            border_radius: 5.0,
            offset: 20.0,
            step_position: 0.5,
            center: None,
        }
    }
}

/// Curvature of the bezier edge. Reference default: 0.25.
pub const DEFAULT_CURVATURE: f64 = 0.25;

/// Coordinate axis addressed by a direction or an offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    X,
    Y,
}

impl Axis {
    /// Reads the coordinate of `point` on this axis.
    fn of(self, point: FlowPoint) -> f64 {
        match self {
            Self::X => point.x,
            Self::Y => point.y,
        }
    }

    /// Writes `value` into the coordinate of `point` on this axis.
    fn set(self, point: &mut FlowPoint, value: f64) {
        match self {
            Self::X => point.x = value,
            Self::Y => point.y = value,
        }
    }

    /// Returns the axis perpendicular to this one.
    fn opposite(self) -> Self {
        match self {
            Self::X => Self::Y,
            Self::Y => Self::X,
        }
    }
}

/// Unit direction in which a handle leaves its node.
fn handle_direction(position: FlowPosition) -> FlowPoint {
    match position {
        FlowPosition::Left => FlowPoint { x: -1.0, y: 0.0 },
        FlowPosition::Right => FlowPoint { x: 1.0, y: 0.0 },
        FlowPosition::Top => FlowPoint { x: 0.0, y: -1.0 },
        FlowPosition::Bottom => FlowPoint { x: 0.0, y: 1.0 },
    }
}

/// Chooses the dominant travel direction between two gapped points.
fn get_direction(source: FlowPoint, source_position: FlowPosition, target: FlowPoint) -> FlowPoint {
    if matches!(source_position, FlowPosition::Left | FlowPosition::Right) {
        if source.x < target.x {
            FlowPoint { x: 1.0, y: 0.0 }
        } else {
            FlowPoint { x: -1.0, y: 0.0 }
        }
    } else if source.y < target.y {
        FlowPoint { x: 0.0, y: 1.0 }
    } else {
        FlowPoint { x: 0.0, y: -1.0 }
    }
}

/// Straight-line distance between two points.
fn distance(a: FlowPoint, b: FlowPoint) -> f64 {
    ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt()
}

/// Reports whether `b` lies on the straight segment between `a` and `c`.
#[expect(
    clippy::float_cmp,
    reason = "the reference compares coordinates exactly; a tolerance would drop route points"
)]
fn is_between(a: FlowPoint, b: FlowPoint, c: FlowPoint) -> bool {
    (a.x == b.x && b.x == c.x && (b.y - a.y) * (c.y - b.y) >= 0.0)
        || (a.y == b.y && b.y == c.y && (b.x - a.x) * (c.x - b.x) >= 0.0)
}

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
) -> FlowPoint {
    match position {
        FlowPosition::Left => FlowPoint {
            x: x1 - control_offset(x1 - x2, curvature),
            y: y1,
        },
        FlowPosition::Right => FlowPoint {
            x: x1 + control_offset(x2 - x1, curvature),
            y: y1,
        },
        FlowPosition::Top => FlowPoint {
            x: x1,
            y: y1 - control_offset(y1 - y2, curvature),
        },
        FlowPosition::Bottom => FlowPoint {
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
fn get_control(position: FlowPosition, x1: f64, y1: f64, x2: f64, y2: f64) -> FlowPoint {
    if matches!(position, FlowPosition::Left | FlowPosition::Right) {
        FlowPoint {
            x: 0.5 * (x1 + x2),
            y: y1,
        }
    } else {
        FlowPoint {
            x: x1,
            y: 0.5 * (y1 + y2),
        }
    }
}

/// Midpoint of a cubic bezier, with its distances from the source handle.
fn bezier_edge_center(
    source: FlowPoint,
    target: FlowPoint,
    source_control: FlowPoint,
    target_control: FlowPoint,
) -> (f64, f64, f64, f64) {
    let center_x =
        source.x * 0.125 + source_control.x * 0.375 + target_control.x * 0.375 + target.x * 0.125;

    let center_y =
        source.y * 0.125 + source_control.y * 0.375 + target_control.y * 0.375 + target.y * 0.125;

    let offset_x = (center_x - source.x).abs();
    let offset_y = (center_y - source.y).abs();

    (center_x, center_y, offset_x, offset_y)
}

/// Midpoint of a straight segment, with its distances from the source handle.
fn edge_center(source: FlowPoint, target: FlowPoint) -> (f64, f64, f64, f64) {
    let x_offset = (target.x - source.x).abs() / 2.0;
    let center_x = if target.x < source.x {
        target.x + x_offset
    } else {
        target.x - x_offset
    };

    let y_offset = (target.y - source.y).abs() / 2.0;
    let center_y = if target.y < source.y {
        target.y + y_offset
    } else {
        target.y - y_offset
    };

    (center_x, center_y, x_offset, y_offset)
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
) -> (FlowPoint, FlowPoint) {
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
        source.point.x,
        source.point.y,
        source_control.x,
        source_control.y,
        target_control.x,
        target_control.y,
        target.point.x,
        target.point.y,
    );

    EdgePath {
        path,
        label_x,
        label_y,
        offset_x,
        offset_y,
    }
}

/// Simple bezier path with side-based control points (reference `getSimpleBezierPath`).
#[must_use = "the generated path is returned; no state is changed"]
pub fn simple_bezier_path(source: EdgeEndpoint, target: EdgeEndpoint) -> EdgePath {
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

    let (label_x, label_y, offset_x, offset_y) =
        bezier_edge_center(source.point, target.point, source_control, target_control);

    let path = format!(
        "M{},{} C{},{} {},{} {},{}",
        source.point.x,
        source.point.y,
        source_control.x,
        source_control.y,
        target_control.x,
        target_control.y,
        target.point.x,
        target.point.y,
    );

    EdgePath {
        path,
        label_x,
        label_y,
        offset_x,
        offset_y,
    }
}

/// Straight line between two points (reference `getStraightPath`).
#[must_use = "the generated path is returned; no state is changed"]
pub fn straight_path(source: FlowPoint, target: FlowPoint) -> EdgePath {
    let (label_x, label_y, offset_x, offset_y) = edge_center(source, target);

    let path = format!("M {},{}L {},{}", source.x, source.y, target.x, target.y);

    EdgePath {
        path,
        label_x,
        label_y,
        offset_x,
        offset_y,
    }
}

/// Builds the points of an orthogonal route, its label data, and its bend center.
#[expect(
    clippy::float_cmp,
    clippy::manual_midpoint,
    clippy::too_many_lines,
    reason = "the route builder mirrors the reference function: exact float comparisons and 0.5 * (a + b) are observable behavior"
)]
fn points_for_route(
    source: FlowPoint,
    source_position: FlowPosition,
    target: FlowPoint,
    target_position: FlowPosition,
    center: Option<FlowPoint>,
    offset: f64,
    step_position: f64,
) -> (Vec<FlowPoint>, f64, f64, f64, f64) {
    let source_dir = handle_direction(source_position);
    let target_dir = handle_direction(target_position);

    let source_gapped = FlowPoint {
        x: source.x + source_dir.x * offset,
        y: source.y + source_dir.y * offset,
    };
    let target_gapped = FlowPoint {
        x: target.x + target_dir.x * offset,
        y: target.y + target_dir.y * offset,
    };

    let dir = get_direction(source_gapped, source_position, target_gapped);
    let axis = if dir.x == 0.0 { Axis::Y } else { Axis::X };
    let curr_dir = axis.of(dir);

    let center_x: f64;
    let center_y: f64;
    let mut source_gap_offset = FlowPoint::default();
    let mut target_gap_offset = FlowPoint::default();

    let (_, _, default_offset_x, default_offset_y) = edge_center(source, target);

    let mut route_points: Vec<FlowPoint>;

    if axis.of(source_dir) * axis.of(target_dir) == -1.0 {
        if axis == Axis::X {
            center_x = center.map_or(
                source_gapped.x + (target_gapped.x - source_gapped.x) * step_position,
                |point| point.x,
            );
            center_y = center.map_or((source_gapped.y + target_gapped.y) / 2.0, |point| point.y);
        } else {
            center_x = center.map_or((source_gapped.x + target_gapped.x) / 2.0, |point| point.x);
            center_y = center.map_or(
                source_gapped.y + (target_gapped.y - source_gapped.y) * step_position,
                |point| point.y,
            );
        }

        let vertical_split = vec![
            FlowPoint {
                x: center_x,
                y: source_gapped.y,
            },
            FlowPoint {
                x: center_x,
                y: target_gapped.y,
            },
        ];
        let horizontal_split = vec![
            FlowPoint {
                x: source_gapped.x,
                y: center_y,
            },
            FlowPoint {
                x: target_gapped.x,
                y: center_y,
            },
        ];

        route_points = if axis.of(source_dir) == curr_dir {
            if axis == Axis::X {
                vertical_split
            } else {
                horizontal_split
            }
        } else if axis == Axis::X {
            horizontal_split
        } else {
            vertical_split
        };
    } else {
        let source_target = FlowPoint {
            x: source_gapped.x,
            y: target_gapped.y,
        };
        let target_source = FlowPoint {
            x: target_gapped.x,
            y: source_gapped.y,
        };

        if axis == Axis::X {
            let corner = if source_dir.x == curr_dir {
                target_source
            } else {
                source_target
            };
            route_points = vec![corner];
        } else {
            let corner = if source_dir.y == curr_dir {
                source_target
            } else {
                target_source
            };
            route_points = vec![corner];
        }

        if source_position == target_position {
            let diff = (axis.of(source) - axis.of(target)).abs();
            if diff <= offset {
                let gap_offset = (offset - 1.0).min(offset - diff);
                if axis.of(source_dir) == curr_dir {
                    let sign = if axis.of(source_gapped) > axis.of(source) {
                        -1.0
                    } else {
                        1.0
                    };
                    axis.set(&mut source_gap_offset, sign * gap_offset);
                } else {
                    let sign = if axis.of(target_gapped) > axis.of(target) {
                        -1.0
                    } else {
                        1.0
                    };
                    axis.set(&mut target_gap_offset, sign * gap_offset);
                }
            }
        }

        if source_position != target_position {
            let axis_opposite = axis.opposite();
            let is_same_dir = axis.of(source_dir) == axis_opposite.of(target_dir);
            let ahead = axis_opposite.of(source_gapped) > axis_opposite.of(target_gapped);
            let behind = axis_opposite.of(source_gapped) < axis_opposite.of(target_gapped);
            let flip_source_target = (axis.of(source_dir) == 1.0
                && ((!is_same_dir && ahead) || (is_same_dir && behind)))
                || (axis.of(source_dir) != 1.0
                    && ((!is_same_dir && behind) || (is_same_dir && ahead)));

            if flip_source_target {
                let corner = if axis == Axis::X {
                    source_target
                } else {
                    target_source
                };
                route_points = vec![corner];
            }
        }

        let source_gap_point = FlowPoint {
            x: source_gapped.x + source_gap_offset.x,
            y: source_gapped.y + source_gap_offset.y,
        };
        let target_gap_point = FlowPoint {
            x: target_gapped.x + target_gap_offset.x,
            y: target_gapped.y + target_gap_offset.y,
        };

        let horizontal_reach = (source_gap_point.x - route_points[0].x)
            .abs()
            .max((target_gap_point.x - route_points[0].x).abs());
        let vertical_reach = (source_gap_point.y - route_points[0].y)
            .abs()
            .max((target_gap_point.y - route_points[0].y).abs());

        if horizontal_reach >= vertical_reach {
            center_x = (source_gap_point.x + target_gap_point.x) / 2.0;
            center_y = route_points[0].y;
        } else {
            center_x = route_points[0].x;
            center_y = (source_gap_point.y + target_gap_point.y) / 2.0;
        }
    }

    let gapped_source = FlowPoint {
        x: source_gapped.x + source_gap_offset.x,
        y: source_gapped.y + source_gap_offset.y,
    };
    let gapped_target = FlowPoint {
        x: target_gapped.x + target_gap_offset.x,
        y: target_gapped.y + target_gap_offset.y,
    };

    let mut candidates = vec![source, gapped_source];
    candidates.extend(route_points);
    candidates.extend([gapped_target, target]);

    let mut path_points = Vec::new();
    for point in candidates {
        if path_points.len() >= 2 {
            let a = path_points[path_points.len() - 2];
            let b = path_points[path_points.len() - 1];

            if is_between(a, b, point) {
                path_points.pop();
            }
        }

        path_points.push(point);
    }

    (
        path_points,
        center_x,
        center_y,
        default_offset_x,
        default_offset_y,
    )
}

/// Formats one rounded corner of an orthogonal path.
#[expect(
    clippy::float_cmp,
    reason = "the reference branches on exact coordinate equality; a tolerance would round different corners"
)]
fn bend(a: FlowPoint, b: FlowPoint, c: FlowPoint, size: f64) -> String {
    let bend_size = (distance(a, b) / 2.0).min(distance(b, c) / 2.0).min(size);
    let FlowPoint { x, y } = b;

    if (a.x == x && x == c.x) || (a.y == y && y == c.y) {
        return format!("L{x} {y}");
    }

    if a.y == y {
        let x_dir = if a.x < c.x { -1.0 } else { 1.0 };
        let y_dir = if a.y < c.y { 1.0 } else { -1.0 };

        return format!(
            "L {},{}Q {},{} {},{}",
            x + bend_size * x_dir,
            y,
            x,
            y,
            x,
            y + bend_size * y_dir,
        );
    }

    let x_dir = if a.x < c.x { 1.0 } else { -1.0 };
    let y_dir = if a.y < c.y { -1.0 } else { 1.0 };

    format!(
        "L {},{}Q {},{} {},{}",
        x,
        y + bend_size * y_dir,
        x,
        y,
        x + bend_size * x_dir,
        y,
    )
}

/// Orthogonal route with rounded corners (reference `getSmoothStepPath`).
#[must_use = "the generated path is returned; no state is changed"]
pub fn smoothstep_path(
    source: EdgeEndpoint,
    target: EdgeEndpoint,
    options: SmoothStepOptions,
) -> EdgePath {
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

    fn assert_close(got: f64, want: f64, context: &str) {
        assert!(
            (got - want).abs() < 1e-9,
            "{context}: got {got}, want {want}",
        );
    }

    fn assert_golden(
        edge: &EdgePath,
        path: &str,
        label: (f64, f64),
        offset: (f64, f64),
        context: &str,
    ) {
        assert_eq!(edge.path, path, "{context}: got {}", edge.path);
        assert_close(edge.label_x, label.0, &format!("{context}: label x"));
        assert_close(edge.label_y, label.1, &format!("{context}: label y"));
        assert_close(edge.offset_x, offset.0, &format!("{context}: offset x"));
        assert_close(edge.offset_y, offset.1, &format!("{context}: offset y"));
    }

    #[test]
    fn bezier_right_to_left() {
        let edge = bezier_path(
            EdgeEndpoint {
                point: FlowPoint { x: 0.0, y: 20.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: FlowPoint { x: 150.0, y: 100.0 },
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
                point: FlowPoint { x: 0.0, y: 20.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: FlowPoint { x: 150.0, y: 100.0 },
                side: FlowPosition::Left,
            },
            DEFAULT_CURVATURE,
        );

        assert_eq!(
            source_control,
            FlowPoint { x: 75.0, y: 20.0 },
            "the source control must match the golden path's first control",
        );
        assert_eq!(
            target_control,
            FlowPoint { x: 75.0, y: 100.0 },
            "the target control must match the golden path's second control",
        );
    }

    #[test]
    fn bezier_default_positions() {
        let edge = bezier_path(
            EdgeEndpoint {
                point: FlowPoint { x: 0.0, y: 0.0 },
                side: FlowPosition::Bottom,
            },
            EdgeEndpoint {
                point: FlowPoint { x: 100.0, y: 100.0 },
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
                point: FlowPoint { x: 200.0, y: 50.0 },
                side: FlowPosition::Left,
            },
            EdgeEndpoint {
                point: FlowPoint { x: 100.0, y: 50.0 },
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
                point: FlowPoint { x: 0.0, y: 0.0 },
                side: FlowPosition::Bottom,
            },
            EdgeEndpoint {
                point: FlowPoint { x: 0.0, y: 100.0 },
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
                point: FlowPoint { x: 0.0, y: 0.0 },
                side: FlowPosition::Left,
            },
            EdgeEndpoint {
                point: FlowPoint { x: 200.0, y: 80.0 },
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

    #[test]
    fn straight_between_points() {
        let edge = straight_path(
            FlowPoint { x: 0.0, y: 20.0 },
            FlowPoint { x: 150.0, y: 100.0 },
        );

        assert_golden(
            &edge,
            "M 0,20L 150,100",
            (75.0, 60.0),
            (75.0, 40.0),
            "straight path",
        );
    }

    #[test]
    fn smoothstep_bottom_to_top() {
        let edge = smoothstep_path(
            EdgeEndpoint {
                point: FlowPoint { x: 0.0, y: 0.0 },
                side: FlowPosition::Bottom,
            },
            EdgeEndpoint {
                point: FlowPoint { x: 0.0, y: 100.0 },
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
                point: FlowPoint { x: 0.0, y: 0.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: FlowPoint { x: 100.0, y: 100.0 },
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
                point: FlowPoint { x: 0.0, y: 0.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: FlowPoint { x: 10.0, y: 60.0 },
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
                point: FlowPoint { x: 0.0, y: 0.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: FlowPoint { x: 100.0, y: 50.0 },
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
                point: FlowPoint { x: 0.0, y: 0.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: FlowPoint { x: 100.0, y: 100.0 },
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
                point: FlowPoint { x: 0.0, y: 0.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: FlowPoint { x: 100.0, y: 100.0 },
                side: FlowPosition::Left,
            },
            SmoothStepOptions {
                center: Some(FlowPoint { x: 20.0, y: 50.0 }),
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
                point: FlowPoint { x: 0.0, y: 0.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: FlowPoint { x: 30.0, y: 0.0 },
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
                point: FlowPoint { x: 0.0, y: 0.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: FlowPoint { x: 100.0, y: 20.0 },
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
    fn defaults_match_reference() {
        let options = SmoothStepOptions::default();

        assert_close(options.border_radius, 5.0, "reference border radius");
        assert_close(options.offset, 20.0, "reference handle offset");
        assert_close(options.step_position, 0.5, "reference step position");
        assert_eq!(
            options.center, None,
            "the reference center is unset by default"
        );
        assert_close(DEFAULT_CURVATURE, 0.25, "reference bezier curvature");
    }
}
