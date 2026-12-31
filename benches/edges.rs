//! Edge path micro-benchmarks (Phase 0 baseline).
//!
//! Builds `bezier_path`, `smoothstep_path`, `straight_path`, and `routed_path`
//! through the crate's public root API only, at 1 / 100 / 500 edges. Each bench
//! folds the SVG-string lengths into a sink so an allocation regression also
//! moves the measured bytes. Control-point and marker-triangle benches cover
//! the remaining pure edge helpers. The `stroke_svg` bench parses the routed
//! path strings exactly as the edge paint pass does, with fractional endpoints
//! so a coordinate-formatting change actually moves the string length.

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use nsh_core::canvas::CanvasOp;
use nsh_core::prelude::Painter;
use nsh_flow::core::viewport::Point;
use nsh_flow::{
    DEFAULT_CURVATURE, EdgeEndpoint, FlowPosition, PathKind, PathOptions, SmoothStepOptions,
    bezier_control_points, bezier_path, marker_triangle, routed_path, simple_bezier_control_points,
    smoothstep_path, straight_path,
};

#[path = "common.rs"]
mod common;

/// The edge counts the plan asks every edge bench to cover.
const SCALES: [usize; 3] = [1, 100, 500];

/// The handle sides fixtures cycle through, deterministically.
const SIDES: [FlowPosition; 4] = [
    FlowPosition::Right,
    FlowPosition::Left,
    FlowPosition::Bottom,
    FlowPosition::Top,
];

/// Builds `count` deterministic endpoint pairs spread over a scene.
///
/// Positions come from a fixed modular sequence, so every run benches the
/// same geometry with no RNG and no extra dependency.
fn endpoint_pairs(count: usize) -> Vec<(EdgeEndpoint, EdgeEndpoint)> {
    let mut pairs = Vec::with_capacity(count);

    for index in 0..count {
        let ((source_x, source_y), (target_x, target_y)) = common::endpoint_pair(index);
        let sides = SIDES[index % SIDES.len()];

        pairs.push((
            EdgeEndpoint {
                point: Point {
                    x: source_x,
                    y: source_y,
                },
                side: sides,
            },
            EdgeEndpoint {
                point: Point {
                    x: target_x,
                    y: target_y,
                },
                side: SIDES[(index + 1) % SIDES.len()],
            },
        ));
    }

    pairs
}

/// Fractional endpoint pairs for the `stroke_svg` bench.
///
/// The integer scene geometry plus a long decimal fraction on each
/// coordinate, as routed coordinates get from divisions and curvature
/// arithmetic. Integer fixtures would leave a 0.1-unit rounding with
/// nothing to shorten, so the bench could not see its effect.
fn fractional_endpoint_pairs(count: usize) -> Vec<(EdgeEndpoint, EdgeEndpoint)> {
    let mut pairs = endpoint_pairs(count);

    for (index, (source, target)) in pairs.iter_mut().enumerate() {
        let seed = u32::try_from(index).expect("bench scales fit in a u32");
        // A fraction with a long shortest-round-trip form (n/997 repeats in
        // decimal), so every coordinate formats with many digits.
        let fraction = f64::from(seed.wrapping_mul(89).wrapping_add(17) % 997) / 997.0;

        source.point.x += fraction;
        source.point.y += fraction / 3.0;
        target.point.x += fraction / 7.0;
        target.point.y += fraction;
    }

    pairs
}

/// The smoothstep options the benches route with: the reference defaults.
fn smooth_options() -> SmoothStepOptions {
    SmoothStepOptions::default()
}

/// Benches one path builder over every scale, sinking SVG-string lengths.
fn bench_builder(
    criterion: &mut Criterion,
    id: &str,
    build: impl Fn(EdgeEndpoint, EdgeEndpoint) -> usize + Copy,
) {
    for scale in SCALES {
        let pairs = endpoint_pairs(scale);

        criterion.bench_with_input(BenchmarkId::new(id, scale), &scale, |bench, _| {
            bench.iter(|| {
                let mut bytes = 0;

                for (source, target) in &pairs {
                    bytes += build(black_box(*source), black_box(*target));
                }

                black_box(bytes);
            });
        });
    }
}

/// Cubic bezier paths at 1 / 100 / 500 edges.
fn bezier(criterion: &mut Criterion) {
    bench_builder(criterion, "edges/bezier_path", |source, target| {
        bezier_path(source, target, DEFAULT_CURVATURE).path.len()
    });
}

/// Rounded orthogonal paths at 1 / 100 / 500 edges.
fn smoothstep(criterion: &mut Criterion) {
    let options = smooth_options();

    bench_builder(criterion, "edges/smoothstep_path", |source, target| {
        smoothstep_path(source, target, options).path.len()
    });
}

/// Straight segments at 1 / 100 / 500 edges.
fn straight(criterion: &mut Criterion) {
    bench_builder(criterion, "edges/straight_path", |source, target| {
        straight_path(source.point, target.point).path.len()
    });
}

/// The full routed path (SVG string plus sampling polyline) per kind.
fn routed(criterion: &mut Criterion) {
    const KINDS: [PathKind; 5] = [
        PathKind::Bezier,
        PathKind::Straight,
        PathKind::Step,
        PathKind::SmoothStep,
        PathKind::SimpleBezier,
    ];

    for kind in KINDS {
        for scale in SCALES {
            let pairs = endpoint_pairs(scale);
            let id = BenchmarkId::new("edges/routed_path", format!("{kind:?}/{scale}"));

            criterion.bench_with_input(id, &scale, |bench, _| {
                bench.iter(|| {
                    let mut bytes = 0;
                    let mut points = 0;

                    for (source, target) in &pairs {
                        let routed = routed_path(
                            black_box(kind),
                            black_box(*source),
                            black_box(*target),
                            black_box(PathOptions::default()),
                        );
                        bytes += routed.path.path.len();
                        points += routed.points.len();
                    }

                    black_box((bytes, points));
                });
            });
        }
    }
}

/// Cubic and simple-bezier control points at 1 / 100 / 500 edges.
fn control_points(criterion: &mut Criterion) {
    for scale in SCALES {
        let pairs = endpoint_pairs(scale);

        criterion.bench_with_input(
            BenchmarkId::new("edges/bezier_control_points", scale),
            &scale,
            |bench, _| {
                bench.iter(|| {
                    let mut sink = 0.0;

                    for (source, target) in &pairs {
                        let (first, second) = bezier_control_points(
                            black_box(*source),
                            black_box(*target),
                            black_box(DEFAULT_CURVATURE),
                        );
                        let (third, fourth) =
                            simple_bezier_control_points(black_box(*source), black_box(*target));
                        sink += first.x + second.y + third.x + fourth.y;
                    }

                    black_box(sink);
                });
            },
        );
    }
}

/// Arrowhead triangles at 1 / 100 / 500 edges, sinking the tip coordinates.
fn markers(criterion: &mut Criterion) {
    for scale in SCALES {
        let pairs = endpoint_pairs(scale);

        criterion.bench_with_input(
            BenchmarkId::new("edges/marker_triangle", scale),
            &scale,
            |bench, _| {
                bench.iter(|| {
                    let mut sink = 0.0;
                    let mut hits = 0;

                    for (source, target) in &pairs {
                        let direction = Point {
                            x: target.point.x - source.point.x,
                            y: target.point.y - source.point.y,
                        };

                        if let Some(triangle) = marker_triangle(
                            black_box(target.point),
                            black_box(direction),
                            black_box(12.5),
                            black_box(12.5),
                        ) {
                            sink += triangle[0].x + triangle[1].y + triangle[2].x;
                            hits += 1;
                        }
                    }

                    black_box((sink, hits));
                });
            },
        );
    }
}

/// The SVG parse `Painter::stroke_svg` runs per edge, on long fractional paths.
///
/// `stroke_svg` parses its path string eagerly (`nsh_core::canvas::svg_path`),
/// so this benches the exact call the edge paint pass makes for every painted
/// edge: parse the routed path string and record the stroke. The strings are
/// built once per case from the same `routed_path` the paint pass reads, with
/// fractional endpoints (see `fractional_endpoint_pairs`) so a 0.1-unit
/// coordinate rounding actually shortens them. The black-boxed character
/// count ties the timings to the string length the rounding changes.
fn stroke_svg(criterion: &mut Criterion) {
    const KINDS: [PathKind; 5] = [
        PathKind::Bezier,
        PathKind::Straight,
        PathKind::Step,
        PathKind::SmoothStep,
        PathKind::SimpleBezier,
    ];

    for kind in KINDS {
        for scale in SCALES {
            let pairs = fractional_endpoint_pairs(scale);
            let paths: Vec<String> = pairs
                .iter()
                .map(|&(source, target)| {
                    routed_path(kind, source, target, PathOptions::default())
                        .path
                        .path
                })
                .collect();
            let chars: usize = paths.iter().map(String::len).sum();

            criterion.bench_with_input(
                BenchmarkId::new("edges/stroke_svg", format!("{kind:?}/{scale}")),
                &scale,
                |bench, _| {
                    bench.iter(|| {
                        let mut ops = 0;

                        for path in &paths {
                            let drawing = Painter::new().stroke_svg(black_box(path)).finish();

                            for op in &drawing.ops {
                                if let CanvasOp::Stroke(Some(parsed)) = op {
                                    ops += parsed.len();
                                }
                            }
                        }

                        // Sink both values so the parse work cannot be
                        // optimized away; `chars` records the string length
                        // the rounding shortens.
                        black_box((ops, chars));
                    });
                },
            );
        }
    }
}

criterion_group!(
    edges,
    bezier,
    smoothstep,
    straight,
    routed,
    control_points,
    markers,
    stroke_svg
);
criterion_main!(edges);
