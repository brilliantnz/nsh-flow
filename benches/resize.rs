//! Resize-math micro-benchmarks (Phase 0 baseline).
//!
//! Covers `resized_box` across all eight control positions, aspect on/off,
//! and restricted directions, plus `ResizeLimits::resolve` across usable and
//! unusable min/max requests, through the crate's public root API only. Each
//! bench loops its case matrix inside one iteration so one bench covers the
//! whole branch surface.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use nsh_flow::core::resize::{ResizeDirection, ResizePosition};
use nsh_flow::core::viewport::{Point, Rect};
use nsh_flow::{ResizeLimits, resized_box};

/// All eight control positions around a node box.
const POSITIONS: [ResizePosition; 8] = [
    ResizePosition::TopLeft,
    ResizePosition::TopRight,
    ResizePosition::BottomLeft,
    ResizePosition::BottomRight,
    ResizePosition::Top,
    ResizePosition::Right,
    ResizePosition::Bottom,
    ResizePosition::Left,
];

/// The direction restrictions a control may carry.
const DIRECTIONS: [Option<ResizeDirection>; 3] = [
    None,
    Some(ResizeDirection::Horizontal),
    Some(ResizeDirection::Vertical),
];

/// The fixture box: 150 x 56 at (100, 100), the reference's default node size.
fn start() -> Rect {
    Rect {
        x: 100.0,
        y: 100.0,
        width: 150.0,
        height: 56.0,
    }
}

/// One resize per position, aspect setting, and direction restriction.
fn boxes(criterion: &mut Criterion) {
    let limits = ResizeLimits::default();

    criterion.bench_function("resize/resized_box_cases", |bench| {
        bench.iter(|| {
            let mut sink = 0.0;

            for position in POSITIONS {
                for keep_aspect in [false, true] {
                    for direction in DIRECTIONS {
                        let (resized, moved) = resized_box(
                            black_box(start()),
                            black_box(position),
                            black_box(Point { x: 40.0, y: 20.0 }),
                            black_box(limits),
                            black_box(keep_aspect),
                            black_box(direction),
                        );
                        sink += resized.x + resized.width + moved.x + moved.y;
                    }
                }
            }

            black_box(sink);
        });
    });
}

/// One min/max request: width and height minima, then maxima.
type MinMax = (Option<f64>, Option<f64>, Option<f64>, Option<f64>);

/// Limit resolution across usable, missing, and unusable requests.
fn resolved(criterion: &mut Criterion) {
    const CASES: [MinMax; 6] = [
        (None, None, None, None),
        (Some(10.0), Some(10.0), Some(200.0), Some(100.0)),
        (
            Some(120.0),
            Some(80.0),
            Some(f64::INFINITY),
            Some(f64::INFINITY),
        ),
        (Some(f64::NAN), Some(-5.0), Some(-1.0), Some(f64::INFINITY)),
        (Some(20.0), Some(30.0), Some(10.0), Some(15.0)),
        (Some(0.0), Some(0.0), Some(0.0), Some(0.0)),
    ];

    criterion.bench_function("resize/limits_resolve_cases", |bench| {
        bench.iter(|| {
            let mut sink = 0.0;

            for (min_width, min_height, max_width, max_height) in CASES {
                let limits = ResizeLimits::resolve(
                    black_box(min_width),
                    black_box(min_height),
                    black_box(max_width),
                    black_box(max_height),
                );
                sink += limits.min_width()
                    + limits.min_height()
                    + limits.max_width()
                    + limits.max_height();
            }

            black_box(sink);
        });
    });
}

criterion_group!(resize, boxes, resolved);
criterion_main!(resize);
