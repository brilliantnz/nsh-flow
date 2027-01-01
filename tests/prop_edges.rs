//! Edge-path properties (Phase 0 baseline).
//!
//! Covers the pure edge builders through the crate's public root API only:
//! byte-identical SVG for identical inputs, and finite control points, route
//! points, label data, and marker triangles for finite inputs. Every run uses
//! a fixed seed with a limited case count, so a failure replays
//! byte-identically without a seed file.

use nsh_flow::core::viewport::Point;
use nsh_flow::{
    DEFAULT_CURVATURE, EdgeEndpoint, FlowPosition, PathKind, PathOptions, SmoothStepOptions,
    bezier_control_points, bezier_path, marker_triangle, routed_path, simple_bezier_control_points,
    simple_bezier_path, smoothstep_path, straight_path,
};
use proptest::prop_assert;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

/// A small deterministic runner: fixed seed, limited cases.
fn runner() -> TestRunner {
    TestRunner::new_with_rng(
        Config {
            cases: 64,
            failure_persistence: None,
            ..Config::default()
        },
        TestRng::deterministic_rng(RngAlgorithm::XorShift),
    )
}

/// Finite coordinates for the endpoint strategies.
const COORD: std::ops::Range<f64> = -1.0e4..1.0e4;

/// The handle sides the strategies cycle through.
const SIDES: [FlowPosition; 4] = [
    FlowPosition::Left,
    FlowPosition::Right,
    FlowPosition::Top,
    FlowPosition::Bottom,
];

/// Builds an endpoint from finite coordinates and a side index.
fn endpoint(x: f64, y: f64, side: usize) -> EdgeEndpoint {
    EdgeEndpoint {
        point: Point { x, y },
        side: SIDES[side % SIDES.len()],
    }
}

/// Asserts that every coordinate of `points` is finite.
fn all_finite(points: &[Point], context: &str) -> Result<(), proptest::test_runner::TestCaseError> {
    for point in points {
        prop_assert!(
            point.x.is_finite() && point.y.is_finite(),
            "{context} must stay finite: got ({}, {})",
            point.x,
            point.y
        );
    }

    Ok(())
}

#[test]
fn same_inputs_produce_byte_identical_svg() {
    let result = runner().run(
        &(COORD, COORD, COORD, COORD, 0..4usize, 0..4usize),
        |(x1, y1, x2, y2, s1, s2)| {
            let source = endpoint(x1, y1, s1);
            let target = endpoint(x2, y2, s2);

            let first = bezier_path(source, target, DEFAULT_CURVATURE);
            let second = bezier_path(source, target, DEFAULT_CURVATURE);
            prop_assert!(
                first.path == second.path,
                "bezier must be byte-identical: {} vs {}",
                first.path,
                second.path
            );

            let first = simple_bezier_path(source, target);
            let second = simple_bezier_path(source, target);
            prop_assert!(
                first.path == second.path,
                "simple bezier must be byte-identical"
            );

            let straight_first = straight_path(source.point, target.point);
            let straight_second = straight_path(source.point, target.point);
            prop_assert!(
                straight_first.path == straight_second.path,
                "straight must be byte-identical"
            );

            let smooth_first = smoothstep_path(source, target, SmoothStepOptions::default());
            let smooth_second = smoothstep_path(source, target, SmoothStepOptions::default());
            prop_assert!(
                smooth_first.path == smooth_second.path,
                "smoothstep must be byte-identical"
            );

            for kind in [
                PathKind::Bezier,
                PathKind::Straight,
                PathKind::Step,
                PathKind::SmoothStep,
                PathKind::SimpleBezier,
            ] {
                let routed_first = routed_path(kind, source, target, PathOptions::default());
                let routed_second = routed_path(kind, source, target, PathOptions::default());
                prop_assert!(
                    routed_first.path.path == routed_second.path.path,
                    "{kind:?} must be byte-identical"
                );
                prop_assert!(
                    routed_first.points == routed_second.points,
                    "{kind:?} polylines must be identical"
                );
            }

            Ok(())
        },
    );

    assert!(
        result.is_ok(),
        "same edge inputs must produce byte-identical SVG: {result:?}"
    );
}

#[test]
fn finite_inputs_keep_every_output_finite() {
    let result = runner().run(
        &(
            COORD,
            COORD,
            COORD,
            COORD,
            0..4usize,
            0..4usize,
            0.01f64..2.0f64,
        ),
        |(x1, y1, x2, y2, s1, s2, curvature)| {
            let source = endpoint(x1, y1, s1);
            let target = endpoint(x2, y2, s2);

            let (first, second) = bezier_control_points(source, target, curvature);
            all_finite(&[first, second], "bezier control points")?;

            let (first, second) = simple_bezier_control_points(source, target);
            all_finite(&[first, second], "simple bezier control points")?;

            for kind in [
                PathKind::Bezier,
                PathKind::Straight,
                PathKind::Step,
                PathKind::SmoothStep,
                PathKind::SimpleBezier,
            ] {
                let routed = routed_path(kind, source, target, PathOptions::default());
                all_finite(&routed.points, "the routed polyline")?;
                all_finite(
                    &[routed.source_tangent, routed.target_tangent],
                    "the route tangents",
                )?;
                prop_assert!(
                    routed.path.label_x.is_finite()
                        && routed.path.label_y.is_finite()
                        && routed.path.offset_x.is_finite()
                        && routed.path.offset_y.is_finite(),
                    "{kind:?} label data must stay finite"
                );
                prop_assert!(
                    !routed.path.path.is_empty(),
                    "{kind:?} must emit a path string"
                );
            }

            let straight = straight_path(source.point, target.point);
            prop_assert!(
                straight.label_x.is_finite() && straight.label_y.is_finite(),
                "straight label data must stay finite"
            );

            let direction = Point {
                x: x2 - x1,
                y: y2 - y1,
            };
            if let Some(triangle) = marker_triangle(target.point, direction, 12.5, 12.5) {
                all_finite(&triangle, "the marker triangle")?;
            }

            Ok(())
        },
    );

    assert!(
        result.is_ok(),
        "finite inputs must keep every edge output finite: {result:?}"
    );
}

#[test]
fn degenerate_markers_draw_nothing() {
    let tip = Point { x: 10.0, y: 20.0 };
    let direction = Point { x: 1.0, y: 0.0 };

    assert!(
        marker_triangle(tip, direction, 0.0, 12.5).is_none(),
        "a zero width must draw nothing"
    );
    assert!(
        marker_triangle(tip, direction, -4.0, 12.5).is_none(),
        "a negative width must draw nothing"
    );
    assert!(
        marker_triangle(tip, direction, f64::NAN, 12.5).is_none(),
        "a NaN width must draw nothing"
    );
    assert!(
        marker_triangle(tip, Point::default(), 12.5, 12.5).is_none(),
        "a zero direction must draw nothing"
    );
}
