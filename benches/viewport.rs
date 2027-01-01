//! Viewport math micro-benchmarks (Phase 0 baseline).
//!
//! Covers the hot viewport helpers through the crate's public root API only:
//! `flow_to_screen` / `screen_to_flow` roundtrips, `zoomed_around`,
//! `constrain_viewport`, and `get_viewport_for_bounds` on a 900x600 view,
//! plus `centered_on`, `fit_padding` / `fit_zoom_range`, and the `ZoomRange`
//! validation, clamp, and contains helpers.

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use nsh_flow::core::viewport::{Point, Rect, Viewport};
use nsh_flow::{
    DEFAULT_FIT_PADDING, Size, ZoomRange, constrain_viewport, fit_padding, fit_zoom_range,
    get_viewport_for_bounds,
};

/// A 900x600 view, the Phase 0 reference size.
const VIEW_WIDTH: f64 = 900.0;

/// A 900x600 view, the Phase 0 reference size.
const VIEW_HEIGHT: f64 = 600.0;

/// The zooms the plan asks the fit bench to cover.
const ZOOMS: [f64; 4] = [0.25, 0.5, 1.0, 2.0];

/// A few representative viewports: panned, zoomed, and offset.
fn viewports() -> [Viewport; 4] {
    [
        Viewport {
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
        },
        Viewport {
            x: 40.0,
            y: -10.0,
            zoom: 0.5,
        },
        Viewport {
            x: -120.0,
            y: 75.0,
            zoom: 2.0,
        },
        Viewport {
            x: 13.0,
            y: 5.0,
            zoom: 1.7,
        },
    ]
}

/// A few flow points spread over a typical scene.
fn flow_points() -> [Point; 4] {
    [
        Point { x: 0.0, y: 0.0 },
        Point {
            x: 123.5,
            y: -47.25,
        },
        Point { x: 450.0, y: 300.0 },
        Point {
            x: -800.0,
            y: 1200.0,
        },
    ]
}

/// The default zoom limits every viewport operation clamps through.
fn limits() -> ZoomRange {
    ZoomRange::default()
}

/// Converts a flow point to screen space and back.
fn roundtrip(criterion: &mut Criterion) {
    let viewports = viewports();
    let points = flow_points();

    criterion.bench_function("viewport/flow_screen_roundtrip", |bench| {
        bench.iter(|| {
            let mut sink = 0.0;

            for viewport in viewports {
                for point in points {
                    let screen = black_box(viewport).flow_to_screen(black_box(point));
                    let back = black_box(viewport).screen_to_flow(black_box(screen));
                    sink += back.x + back.y;
                }
            }

            black_box(sink);
        });
    });
}

/// Zooms around the view center for each plan zoom.
fn zoomed_around(criterion: &mut Criterion) {
    let anchor = Point {
        x: VIEW_WIDTH / 2.0,
        y: VIEW_HEIGHT / 2.0,
    };
    let viewport = Viewport {
        x: 30.0,
        y: 15.0,
        zoom: 1.0,
    };
    let range = limits();

    for zoom in ZOOMS {
        criterion.bench_with_input(
            BenchmarkId::new("viewport/zoomed_around", zoom),
            &zoom,
            |bench, zoom| {
                bench.iter(|| {
                    black_box(black_box(viewport).zoomed_around(
                        black_box(anchor),
                        black_box(*zoom),
                        &range,
                    ));
                });
            },
        );
    }
}

/// Keeps a panned viewport inside a translate extent.
fn constrained(criterion: &mut Criterion) {
    let extent = Rect {
        x: -200.0,
        y: -200.0,
        width: 1400.0,
        height: 1000.0,
    };
    let size = Size {
        width: VIEW_WIDTH,
        height: VIEW_HEIGHT,
    };
    let viewport = Viewport {
        x: 1000.0,
        y: 800.0,
        zoom: 2.0,
    };

    criterion.bench_function("viewport/constrain_viewport", |bench| {
        bench.iter(|| {
            black_box(constrain_viewport(
                black_box(viewport),
                black_box(size),
                black_box(Some(extent)),
            ));
        });
    });
}

/// Fits flow bounds into the 900x600 view, one single-zoom range per plan zoom.
///
/// A single-point range pins the fitted zoom to that value, so each bench
/// covers the clamp path at its zoom instead of only the ratio path.
fn fit_for_bounds(criterion: &mut Criterion) {
    let bounds = Rect {
        x: 100.0,
        y: 200.0,
        width: 400.0,
        height: 300.0,
    };

    for zoom in ZOOMS {
        let range = ZoomRange::try_new(zoom, zoom).expect("a single zoom is a valid range");

        criterion.bench_with_input(
            BenchmarkId::new("viewport/fit_viewport_for_bounds", zoom),
            &range,
            |bench, range| {
                bench.iter(|| {
                    black_box(get_viewport_for_bounds(
                        black_box(bounds),
                        black_box(VIEW_WIDTH),
                        black_box(VIEW_HEIGHT),
                        black_box(range),
                        black_box(DEFAULT_FIT_PADDING),
                    ));
                });
            },
        );
    }
}

/// Builds a viewport that centers a flow point in the 900x600 view.
fn centered(criterion: &mut Criterion) {
    let flow = Point { x: 250.0, y: 100.0 };
    let range = limits();

    for zoom in ZOOMS {
        criterion.bench_with_input(
            BenchmarkId::new("viewport/centered_on", zoom),
            &zoom,
            |bench, zoom| {
                bench.iter(|| {
                    black_box(Viewport::centered_on(
                        black_box(flow),
                        black_box(*zoom),
                        black_box(VIEW_WIDTH),
                        black_box(VIEW_HEIGHT),
                        black_box(&range),
                    ));
                });
            },
        );
    }
}

/// Resolves the fit padding and the fit zoom range from view options.
fn padding_and_range(criterion: &mut Criterion) {
    let range = limits();
    let paddings: [Option<f64>; 4] = [None, Some(0.1), Some(0.9), Some(f64::NAN)];

    criterion.bench_function("viewport/fit_padding", |bench| {
        bench.iter(|| {
            let mut sink = 0.0;

            for padding in paddings {
                sink += black_box(fit_padding(black_box(padding)));
            }

            black_box(sink);
        });
    });

    criterion.bench_function("viewport/fit_zoom_range", |bench| {
        bench.iter(|| {
            let mut sink = 0.0;

            for bound in [None, Some(1.0), Some(3.0), Some(f64::NAN)] {
                let fitted = fit_zoom_range(black_box(&range), black_box(bound), black_box(None));
                sink += fitted.min_zoom() + fitted.max_zoom();
            }

            black_box(sink);
        });
    });
}

/// Validates, clamps, and tests zoom bounds.
fn range_ops(criterion: &mut Criterion) {
    let range = limits();

    criterion.bench_function("viewport/zoom_range_ops", |bench| {
        bench.iter(|| {
            let mut sink = 0.0;
            let mut hits = 0;

            for zoom in ZOOMS {
                let built = ZoomRange::try_new(black_box(0.5), black_box(zoom.max(0.5)));

                if built.is_some() {
                    sink += 1.0;
                }

                let clamped = black_box(range).clamp_zoom(black_box(zoom));
                sink += clamped;

                if black_box(range).contains_zoom(black_box(zoom)) {
                    hits += 1;
                }
            }

            black_box((sink, hits));
        });
    });
}

criterion_group!(
    viewport,
    roundtrip,
    zoomed_around,
    constrained,
    fit_for_bounds,
    centered,
    padding_and_range,
    range_ops
);
criterion_main!(viewport);
