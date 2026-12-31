//! Orthogonal step routes: the route-point builder, square-corner bends,
//! and the dispatcher that paints every [`PathKind`](super::PathKind).

use super::bezier::{
    bezier_control_points, bezier_path, simple_bezier_control_points, simple_bezier_path,
};
use super::smoothstep::{
    cubic_tangents, polyline_tangents, sample_cubic, sample_rounded_route, smoothstep_parts,
};
use super::straight::straight_path;
use super::{
    Axis, DEFAULT_CURVATURE, EdgeEndpoint, FlowPosition, PathKind, PathOptions, RoutedPath,
    SmoothStepOptions, edge_center, handle_direction, is_between, round_coord,
};
use crate::core::viewport::{Point, Rect};

/// Chooses the dominant travel direction between two gapped points.
fn get_direction(source: Point, source_position: FlowPosition, target: Point) -> Point {
    if matches!(source_position, FlowPosition::Left | FlowPosition::Right) {
        if source.x < target.x {
            Point { x: 1.0, y: 0.0 }
        } else {
            Point { x: -1.0, y: 0.0 }
        }
    } else if source.y < target.y {
        Point { x: 0.0, y: 1.0 }
    } else {
        Point { x: 0.0, y: -1.0 }
    }
}

/// Builds the points of an orthogonal route, its label data, and its bend center.
#[expect(
    clippy::float_cmp,
    clippy::manual_midpoint,
    clippy::too_many_lines,
    reason = "the route builder mirrors the reference function: exact float comparisons and 0.5 * (a + b) are observable behavior"
)]
pub(super) fn points_for_route(
    source: Point,
    source_position: FlowPosition,
    target: Point,
    target_position: FlowPosition,
    center: Option<Point>,
    offset: f64,
    step_position: f64,
) -> (Vec<Point>, f64, f64, f64, f64) {
    let source_dir = handle_direction(source_position);
    let target_dir = handle_direction(target_position);

    let source_gapped = Point {
        x: source.x + source_dir.x * offset,
        y: source.y + source_dir.y * offset,
    };
    let target_gapped = Point {
        x: target.x + target_dir.x * offset,
        y: target.y + target_dir.y * offset,
    };

    let dir = get_direction(source_gapped, source_position, target_gapped);
    let axis = if dir.x == 0.0 { Axis::Y } else { Axis::X };
    let curr_dir = axis.of(dir);

    let center_x: f64;
    let center_y: f64;
    let mut source_gap_offset = Point::default();
    let mut target_gap_offset = Point::default();

    let (_, _, default_offset_x, default_offset_y) = edge_center(source, target);

    let mut route_points: Vec<Point>;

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
            Point {
                x: center_x,
                y: source_gapped.y,
            },
            Point {
                x: center_x,
                y: target_gapped.y,
            },
        ];
        let horizontal_split = vec![
            Point {
                x: source_gapped.x,
                y: center_y,
            },
            Point {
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
        let source_target = Point {
            x: source_gapped.x,
            y: target_gapped.y,
        };
        let target_source = Point {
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

        let source_gap_point = Point {
            x: source_gapped.x + source_gap_offset.x,
            y: source_gapped.y + source_gap_offset.y,
        };
        let target_gap_point = Point {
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

    let gapped_source = Point {
        x: source_gapped.x + source_gap_offset.x,
        y: source_gapped.y + source_gap_offset.y,
    };
    let gapped_target = Point {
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

/// The tangent points where the rounded corner at `b` meets its adjoining
/// segments: an arc starts at the first and ends at the second, with `b`
/// itself as the quadratic control point. `None` when the triple is
/// collinear, so the painted path runs straight through `b`.
///
/// This is the single source of truth for corner geometry: [`bend`]
/// formats these points into the path string and the hit sampler walks
/// the same arc, so paint and hit testing cannot drift apart. A zero
/// `size` makes both tangents coincide with `b`, the sharp corner.
#[expect(
    clippy::float_cmp,
    reason = "the reference branches on exact coordinate equality; a tolerance would round different corners"
)]
pub(super) fn bend_tangents(a: Point, b: Point, c: Point, size: f64) -> Option<(Point, Point)> {
    let bend_size = (a.distance(b) / 2.0).min(b.distance(c) / 2.0).min(size);
    let Point { x, y } = b;

    if (a.x == x && x == c.x) || (a.y == y && y == c.y) {
        return None;
    }

    if a.y == y {
        let x_dir = if a.x < c.x { -1.0 } else { 1.0 };
        let y_dir = if a.y < c.y { 1.0 } else { -1.0 };

        return Some((
            Point {
                x: x + bend_size * x_dir,
                y,
            },
            Point {
                x,
                y: y + bend_size * y_dir,
            },
        ));
    }

    let x_dir = if a.x < c.x { 1.0 } else { -1.0 };
    let y_dir = if a.y < c.y { -1.0 } else { 1.0 };

    Some((
        Point {
            x,
            y: y + bend_size * y_dir,
        },
        Point {
            x: x + bend_size * x_dir,
            y,
        },
    ))
}

/// Formats one rounded corner of an orthogonal path.
pub(super) fn bend(a: Point, b: Point, c: Point, size: f64) -> String {
    let Point { x, y } = b;

    let Some((tangent_in, tangent_out)) = bend_tangents(a, b, c, size) else {
        return format!("L{} {}", round_coord(x), round_coord(y));
    };

    // Every rounded bend emits the corner twice; round it once here.
    let (rx, ry) = (round_coord(x), round_coord(y));

    format!(
        "L {},{}Q {},{} {},{}",
        round_coord(tangent_in.x),
        round_coord(tangent_in.y),
        rx,
        ry,
        round_coord(tangent_out.x),
        round_coord(tangent_out.y),
    )
}

/// How much of a route [`routed_path_inner`] materializes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RouteSampling {
    /// The full sampling polyline, for hit testing.
    Sampled,

    /// Path string, tangents and label data only; `points` stays empty.
    PathOnly,
}

/// The smallest rectangle covering every candidate point.
///
/// Every route caller passes at least the two endpoints, so the empty case
/// only keeps this helper total: it falls back to a zero-area rectangle at
/// the origin and never panics.
fn bounds_of_points(points: impl IntoIterator<Item = Point>) -> Rect {
    let mut candidates = points.into_iter();
    let first = candidates.next().unwrap_or_default();

    let mut bounds = Rect::from_points(first, first);

    for point in candidates {
        bounds = bounds.union(Rect::from_points(point, point));
    }

    bounds
}

/// `bounds` grown by a few ulps of its largest coordinate.
///
/// A sampled cubic evaluates its Bernstein weights in floating point, so a
/// sample on a hull edge can land an ulp outside the exact hull (a
/// horizontal curve at `y = 50` samples at `y = 50.00000000000001`). The
/// growth covers that rounding. It can only admit extra points to a
/// distance check, never change one, so the result is unchanged at any
/// size; 32 ulps is far past the handful a four-term weighted sum rounds
/// by, and far below any interaction width.
fn padded_for_sampling(bounds: Rect) -> Rect {
    if !bounds.is_finite() {
        return bounds;
    }

    let scale = bounds
        .x
        .abs()
        .max((bounds.x + bounds.width).abs())
        .max(bounds.y.abs())
        .max((bounds.y + bounds.height).abs())
        .max(1.0);
    let padding = scale * f64::EPSILON * 32.0;

    Rect {
        x: bounds.x - padding,
        y: bounds.y - padding,
        width: bounds.width + 2.0 * padding,
        height: bounds.height + 2.0 * padding,
    }
}

/// Paints the route `kind` asks for, with its sampling polyline and end
/// tangents.
///
/// `PathOptions` fields only apply to the kinds that use them. An orthogonal
/// route uses the endpoints' handle sides; a straight route ignores them.
#[must_use = "the routed path is returned; no state is changed"]
pub fn routed_path(
    kind: PathKind,
    source: EdgeEndpoint,
    target: EdgeEndpoint,
    options: PathOptions,
) -> RoutedPath {
    routed_path_inner(kind, source, target, options, RouteSampling::Sampled).0
}

/// The path-only route `kind` asks for: its [`RoutedPath`] plus the route
/// bounds computed in the same pass.
///
/// Paint, labels, focus stops and custom edge content read only the path
/// string, the tangents and the label point, so they route through here and
/// skip the curve sampling (49 points on the curved kinds) that only hit
/// testing measures. A consumer that needs a marker tip reads the resolved
/// endpoint instead: the sampled polyline's first and last points are
/// exactly the source and target endpoints for every kind (pinned by the
/// parity test below).
///
/// The bounds are a candidate-hull superset for the curved kinds and exact
/// for the orthogonal kinds:
///
/// - `Bezier` and `SimpleBezier`: the source, both control points the cubic
///   sampling interpolates, and the target, grown by a few ulps for the
///   sampling arithmetic. A cubic point is a convex combination of those
///   four points, so the rectangle spans the curve.
/// - `Straight`: the two endpoints, which span the segment exactly.
/// - `Step` and `SmoothStep`: every route point `smoothstep_parts` builds.
///   The sampled polyline walks those points, replacing each rounded
///   corner with samples along the quadratic arc between its tangent
///   points on the adjoining segments (a zero radius leaves the sharp
///   corner itself), so every sampled point lies on a segment between
///   route points or on such an arc. Route-point containment is also
///   pinned by the containment test below; that every arc point lies
///   inside the rectangle follows by the convexity argument (an arc
///   point is a convex combination of its tangent points and the corner),
///   not by the test. Distance measurement uses this sampled form, so it
///   measures the painted rounded geometry.
///
/// Degenerate routes still produce a valid rectangle: coincident endpoints
/// give a zero-area rectangle at that point.
#[must_use = "the routed path and its bounds are returned; no state is changed"]
pub(crate) fn routed_path_only_with_bounds(
    kind: PathKind,
    source: EdgeEndpoint,
    target: EdgeEndpoint,
    options: PathOptions,
) -> (RoutedPath, Rect) {
    let (path, bounds) = routed_path_inner(kind, source, target, options, RouteSampling::PathOnly);

    (
        path,
        bounds.expect("the path-only route always computes its bounds"),
    )
}

/// The one route builder behind [`routed_path`] and
/// [`routed_path_only_with_bounds`].
///
/// The kinds share this implementation so the two variants cannot drift:
/// `PathOnly` runs the identical path, tangent and label computation and
/// only drops the sampled polyline. The orthogonal kinds still build their
/// route points internally (the path string bends around them and the
/// tangents read them); dropping the vec afterwards saves only its
/// retention, while the curved kinds skip the sampling itself.
///
/// The bounds are computed in this same pass from the candidate points each
/// arm already builds, and returned as `Some` only on the path-only form;
/// see [`routed_path_only_with_bounds`] for the candidate sets, where
/// route-point containment is test-proven and rounded-corner arc
/// containment is by the convexity argument stated there. The sampled form
/// returns `None`: its callers discard the rectangle, so it must not charge
/// the public sampled route for a hull nobody reads — and `None` makes any
/// future misuse loud instead of silently reading a zero rectangle.
#[expect(
    clippy::too_many_lines,
    reason = "one match builds every kind so the sampled and path-only variants cannot drift"
)]
fn routed_path_inner(
    kind: PathKind,
    source: EdgeEndpoint,
    target: EdgeEndpoint,
    options: PathOptions,
    sampling: RouteSampling,
) -> (RoutedPath, Option<Rect>) {
    match kind {
        PathKind::Bezier => {
            let curvature = options.curvature.unwrap_or(DEFAULT_CURVATURE);
            let (source_control, target_control) = bezier_control_points(source, target, curvature);
            let (source_tangent, target_tangent) =
                cubic_tangents(source.point, target.point, source_control, target_control);

            // The candidate hull uses the same control points `sample_cubic`
            // interpolates below, so the curve can never leave it.
            let bounds = match sampling {
                RouteSampling::PathOnly => Some(padded_for_sampling(bounds_of_points([
                    source.point,
                    source_control,
                    target_control,
                    target.point,
                ]))),
                RouteSampling::Sampled => None,
            };

            (
                RoutedPath {
                    path: bezier_path(source, target, curvature),
                    points: match sampling {
                        RouteSampling::Sampled => {
                            sample_cubic(source.point, source_control, target_control, target.point)
                        }
                        RouteSampling::PathOnly => Vec::new(),
                    },
                    source_tangent,
                    target_tangent,
                },
                bounds,
            )
        }
        PathKind::SimpleBezier => {
            let (source_control, target_control) = simple_bezier_control_points(source, target);
            let (source_tangent, target_tangent) =
                cubic_tangents(source.point, target.point, source_control, target_control);

            let bounds = match sampling {
                RouteSampling::PathOnly => Some(padded_for_sampling(bounds_of_points([
                    source.point,
                    source_control,
                    target_control,
                    target.point,
                ]))),
                RouteSampling::Sampled => None,
            };

            (
                RoutedPath {
                    path: simple_bezier_path(source, target),
                    points: match sampling {
                        RouteSampling::Sampled => {
                            sample_cubic(source.point, source_control, target_control, target.point)
                        }
                        RouteSampling::PathOnly => Vec::new(),
                    },
                    source_tangent,
                    target_tangent,
                },
                bounds,
            )
        }
        PathKind::Straight => {
            let (source_tangent, target_tangent) = polyline_tangents(&[source.point, target.point]);

            let bounds = match sampling {
                RouteSampling::PathOnly => Some(Rect::from_points(source.point, target.point)),
                RouteSampling::Sampled => None,
            };

            (
                RoutedPath {
                    path: straight_path(source.point, target.point),
                    points: match sampling {
                        RouteSampling::Sampled => vec![source.point, target.point],
                        RouteSampling::PathOnly => Vec::new(),
                    },
                    source_tangent,
                    target_tangent,
                },
                bounds,
            )
        }
        PathKind::Step => {
            let smooth = SmoothStepOptions {
                border_radius: 0.0,
                offset: options
                    .offset
                    .unwrap_or_else(|| SmoothStepOptions::default().offset),
                step_position: 0.5,
                center: options.center,
            };
            let (path, points) = smoothstep_parts(source, target, smooth);
            let (source_tangent, target_tangent) = polyline_tangents(&points);

            // With a zero border radius the rounded-route sampler
            // degenerates to the sharp route points (consecutive
            // duplicates collapse), so there are no arcs to span beyond
            // them.
            let bounds = match sampling {
                RouteSampling::PathOnly => Some(bounds_of_points(points.iter().copied())),
                RouteSampling::Sampled => None,
            };

            (
                RoutedPath {
                    path,
                    points: match sampling {
                        RouteSampling::Sampled => sample_rounded_route(&points, 0.0),
                        RouteSampling::PathOnly => Vec::new(),
                    },
                    source_tangent,
                    target_tangent,
                },
                bounds,
            )
        }
        PathKind::SmoothStep => {
            let default = SmoothStepOptions::default();
            let smooth = SmoothStepOptions {
                border_radius: options.border_radius.unwrap_or(default.border_radius),
                offset: options.offset.unwrap_or(default.offset),
                step_position: options.step_position.unwrap_or(default.step_position),
                center: options.center,
            };
            let (path, points) = smoothstep_parts(source, target, smooth);
            let (source_tangent, target_tangent) = polyline_tangents(&points);

            // The sampled form expands the sharp route points into the
            // painted geometry: straight runs to each tangent point, then
            // samples along the quadratic arc through the corner (see
            // `sample_rounded_route`). Arc points are convex combinations
            // of their tangent points and the corner, so they stay inside
            // the route-point rectangle by the convexity argument in
            // `routed_path_only_with_bounds`.
            let bounds = match sampling {
                RouteSampling::PathOnly => Some(bounds_of_points(points.iter().copied())),
                RouteSampling::Sampled => None,
            };

            (
                RoutedPath {
                    path,
                    points: match sampling {
                        RouteSampling::Sampled => {
                            sample_rounded_route(&points, smooth.border_radius)
                        }
                        RouteSampling::PathOnly => Vec::new(),
                    },
                    source_tangent,
                    target_tangent,
                },
                bounds,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::edges::{EdgeEndpoint, FlowPosition, PathKind, PathOptions};
    use crate::core::viewport::Point;

    #[test]
    fn routed_path_matches_each_kind_golden() {
        let source = EdgeEndpoint {
            point: Point { x: 0.0, y: 0.0 },
            side: FlowPosition::Right,
        };
        let target = EdgeEndpoint {
            point: Point { x: 100.0, y: 100.0 },
            side: FlowPosition::Left,
        };

        let cases = [
            (
                PathKind::Bezier,
                "M0,0 C50,0 50,100 100,100",
                "bezier routes through the cubic control offsets",
            ),
            (
                PathKind::Straight,
                "M 0,0L 100,100",
                "a straight edge joins the endpoints",
            ),
            (
                PathKind::Step,
                "M0 0L 50,0Q 50,0 50,0L 50,100Q 50,100 50,100L100 100",
                "a step is the smoothstep route with square corners",
            ),
            (
                PathKind::SmoothStep,
                "M0 0L 45,0Q 50,0 50,5L 50,95Q 50,100 55,100L100 100",
                "a smoothstep rounds its corners at the reference radius",
            ),
        ];

        for (kind, path, context) in cases {
            let routed = routed_path(kind, source, target, PathOptions::default());

            assert_eq!(
                routed.path.path, path,
                "{context}: got {}",
                routed.path.path
            );
            assert!(
                routed.points.len() >= 2,
                "{context}: a route keeps at least its two endpoints",
            );
        }

        let simple = routed_path(
            PathKind::SimpleBezier,
            EdgeEndpoint {
                point: Point { x: 0.0, y: 0.0 },
                side: FlowPosition::Bottom,
            },
            EdgeEndpoint {
                point: Point { x: 0.0, y: 100.0 },
                side: FlowPosition::Top,
            },
            PathOptions::default(),
        );
        assert_eq!(
            simple.path.path, "M0,0 C0,50 0,50 0,100",
            "a simple bezier uses midpoint controls",
        );
    }

    #[test]
    fn path_only_route_matches_the_sampled_route_except_points() {
        let endpoint = |x: f64, y: f64, side: FlowPosition| EdgeEndpoint {
            point: Point { x, y },
            side,
        };
        let fixtures = [
            (
                endpoint(0.0, 0.0, FlowPosition::Right),
                endpoint(100.0, 100.0, FlowPosition::Left),
                "right to left, diagonal",
            ),
            (
                endpoint(0.0, 0.0, FlowPosition::Bottom),
                endpoint(0.0, 100.0, FlowPosition::Top),
                "bottom to top, vertical",
            ),
            (
                endpoint(0.0, 0.0, FlowPosition::Right),
                endpoint(10.0, 60.0, FlowPosition::Right),
                "right to right, same-side overlap",
            ),
            (
                endpoint(200.0, 50.0, FlowPosition::Left),
                endpoint(100.0, 50.0, FlowPosition::Left),
                "left to left, facing away",
            ),
            (
                endpoint(50.0, 50.0, FlowPosition::Right),
                endpoint(50.0, 50.0, FlowPosition::Right),
                "same point, same side",
            ),
        ];
        let kinds = [
            PathKind::Bezier,
            PathKind::SimpleBezier,
            PathKind::Straight,
            PathKind::Step,
            PathKind::SmoothStep,
        ];

        let options_cases = [
            ("default options", PathOptions::default()),
            (
                "non-default options",
                PathOptions {
                    curvature: Some(0.5),
                    border_radius: Some(8.0),
                    offset: Some(30.0),
                    step_position: Some(0.25),
                    center: Some(Point { x: 7.0, y: 9.0 }),
                },
            ),
        ];

        for (options_name, options) in options_cases {
            for (source, target, fixture) in fixtures {
                for kind in kinds {
                    let sampled = routed_path(kind, source, target, options);
                    let (only, _bounds) =
                        routed_path_only_with_bounds(kind, source, target, options);

                    assert_eq!(
                        only.path, sampled.path,
                        "{kind:?} ({fixture}, {options_name}): the path-only route keeps the sampled path string and label data",
                    );
                    assert_eq!(
                        only.source_tangent, sampled.source_tangent,
                        "{kind:?} ({fixture}, {options_name}): the path-only route keeps the source tangent",
                    );
                    assert_eq!(
                        only.target_tangent, sampled.target_tangent,
                        "{kind:?} ({fixture}, {options_name}): the path-only route keeps the target tangent",
                    );
                    assert!(
                        only.points.is_empty(),
                        "{kind:?} ({fixture}, {options_name}): the path-only route carries no sampled points",
                    );
                    assert_eq!(
                        sampled.points.first(),
                        Some(&source.point),
                        "{kind:?} ({fixture}, {options_name}): the sampled polyline starts exactly at the source endpoint, so a marker tip may read the endpoint",
                    );
                    assert_eq!(
                        sampled.points.last(),
                        Some(&target.point),
                        "{kind:?} ({fixture}, {options_name}): the sampled polyline ends exactly at the target endpoint, so a marker tip may read the endpoint",
                    );
                }
            }
        }
    }

    #[test]
    fn route_bounds_contain_every_sampled_point() {
        let endpoint = |x: f64, y: f64, side: FlowPosition| EdgeEndpoint {
            point: Point { x, y },
            side,
        };
        let fixtures = [
            (
                endpoint(0.0, 0.0, FlowPosition::Right),
                endpoint(100.0, 100.0, FlowPosition::Left),
                "right to left, diagonal",
            ),
            (
                endpoint(0.0, 0.0, FlowPosition::Bottom),
                endpoint(0.0, 100.0, FlowPosition::Top),
                "bottom to top, vertical",
            ),
            (
                endpoint(0.0, 0.0, FlowPosition::Right),
                endpoint(10.0, 60.0, FlowPosition::Right),
                "right to right, same-side overlap",
            ),
            (
                endpoint(200.0, 50.0, FlowPosition::Left),
                endpoint(100.0, 50.0, FlowPosition::Left),
                "left to left, facing away",
            ),
            (
                endpoint(50.0, 50.0, FlowPosition::Right),
                endpoint(50.0, 50.0, FlowPosition::Right),
                "same point, same side",
            ),
            (
                endpoint(100.0, 100.0, FlowPosition::Left),
                endpoint(0.0, 0.0, FlowPosition::Right),
                "reversed endpoints",
            ),
            (
                endpoint(300.0, 200.0, FlowPosition::Top),
                endpoint(50.0, 20.0, FlowPosition::Bottom),
                "top to bottom, reversed travel",
            ),
            (
                endpoint(-40.0, -30.0, FlowPosition::Right),
                endpoint(-40.0, 90.0, FlowPosition::Left),
                "negative coordinates, shared x",
            ),
        ];
        let kinds = [
            PathKind::Bezier,
            PathKind::SimpleBezier,
            PathKind::Straight,
            PathKind::Step,
            PathKind::SmoothStep,
        ];
        let options_cases = [
            ("default options", PathOptions::default()),
            (
                "large radius and curvature",
                PathOptions {
                    curvature: Some(1.5),
                    border_radius: Some(80.0),
                    offset: Some(30.0),
                    step_position: Some(0.25),
                    center: Some(Point { x: 7.0, y: 9.0 }),
                },
            ),
            (
                "zero radius",
                PathOptions {
                    border_radius: Some(0.0),
                    ..PathOptions::default()
                },
            ),
        ];

        for (options_name, options) in options_cases {
            for (source, target, fixture) in fixtures {
                for kind in kinds {
                    let sampled = routed_path(kind, source, target, options);
                    let (only, bounds) =
                        routed_path_only_with_bounds(kind, source, target, options);

                    assert!(
                        only.points.is_empty(),
                        "{kind:?} ({fixture}, {options_name}): the bounds route carries no sampled points",
                    );
                    assert_eq!(
                        only.path, sampled.path,
                        "{kind:?} ({fixture}, {options_name}): the bounds route keeps the sampled path",
                    );
                    assert!(
                        bounds.is_finite(),
                        "{kind:?} ({fixture}, {options_name}): the bounds stay finite, got {bounds:?}",
                    );

                    for point in &sampled.points {
                        assert!(
                            bounds.contains_point(*point),
                            "{kind:?} ({fixture}, {options_name}): sampled point {point:?} lies outside bounds {bounds:?}",
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn path_options_only_apply_where_the_kind_uses_them() {
        let source = EdgeEndpoint {
            point: Point { x: 0.0, y: 0.0 },
            side: FlowPosition::Right,
        };
        let target = EdgeEndpoint {
            point: Point { x: 100.0, y: 100.0 },
            side: FlowPosition::Left,
        };
        let options = PathOptions {
            curvature: Some(0.5),
            border_radius: Some(10.0),
            offset: Some(30.0),
            step_position: Some(0.25),
            center: None,
        };

        let close = |kind| {
            routed_path(
                kind,
                EdgeEndpoint {
                    point: Point { x: 200.0, y: 50.0 },
                    side: FlowPosition::Left,
                },
                EdgeEndpoint {
                    point: Point { x: 100.0, y: 50.0 },
                    side: FlowPosition::Left,
                },
                options,
            )
        };
        let default_curved = routed_path(
            PathKind::Bezier,
            EdgeEndpoint {
                point: Point { x: 200.0, y: 50.0 },
                side: FlowPosition::Left,
            },
            EdgeEndpoint {
                point: Point { x: 100.0, y: 50.0 },
                side: FlowPosition::Left,
            },
            PathOptions {
                curvature: None,
                ..options
            },
        );
        assert_ne!(
            close(PathKind::Bezier).path.path,
            default_curved.path.path,
            "a negative control distance scales with curvature",
        );

        let straight = routed_path(PathKind::Straight, source, target, options);
        assert_eq!(
            straight.path.path, "M 0,0L 100,100",
            "a straight edge ignores every route option",
        );

        let smooth = routed_path(PathKind::SmoothStep, source, target, options);
        assert_eq!(
            smooth.path.path, "M0 0L 30,0Q 40,0 40,10L 40,90Q 40,100 50,100L100 100",
            "border radius, offset and step position shape a smoothstep",
        );
    }
}
