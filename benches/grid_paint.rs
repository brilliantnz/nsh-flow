//! Grid painter recording-cost benchmarks.
//!
//! Measures the actual `Painter` path-building cost of one grid frame: the
//! per-mark `move_to`/`arc` (dots), `move_to`/`line_to` (lines, crosses)
//! recording loops `paint_background` runs in
//! `src/components/background/canvas.rs`.
//! `paint_background` is `pub(crate)`, so the loops are mirrored here with
//! constant coordinates and constant mark sizes: recording cost is per
//! recorded op, not per rasterized pixel, so a constant radius or arm
//! keeps the op count (two ops per dot, four per cross) identical at a
//! fraction of the bookkeeping — the animated transform is likewise a
//! constant number of slot ops per frame, not per mark. The `clone_*`
//! cases measure reusing a recorded frame instead: cloning the recorded
//! `Painter` (its op list plus the live animated nodes it holds) per
//! replay. The `record_clone_*` cases measure the retained-canvas miss
//! path (record one frame, then clone it into the cache) for dots; the
//! lines and cross miss paths are future bench work, since recording
//! dominates them the same way.
//!
//! Field shapes mirror the painter at 900x600: the visible flow rectangle
//! plus half a viewport of overscan per side (`PATTERN_OVERSCAN = 0.5`),
//! spacing fitted by the eight-point screen-gap floor. The mirror's
//! `fitted_spacing` omits the painter's 262144-mark cap term: under the
//! screen floor the densest frame here (gap 4 at 0.25 zoom, spacing 32)
//! paints about 34k marks — the floor bounds the count at every zoom, so
//! the cap never binds at these shapes. If those constants or the
//! per-mark loop shapes change, this mirror must change with them;
//! `tests/prop_grid_math.rs` pins the spacing contracts.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use nsh_core::element::{Painter, Radians};

/// A flow length as a bare `f32` canvas coordinate, as the painter's
/// `points()` helper computes it.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "bench coordinates are small canvas values, exact in f32 for these shapes"
)]
fn pt(value: f64) -> f32 {
    value as f32
}

/// The overscan multiple per side (mirrors `background.rs`).
const PATTERN_OVERSCAN: f64 = 0.5;

/// The smallest gap the pattern keeps on screen, in screen points (mirrors
/// `background.rs`).
const MIN_SCREEN_GAP: f64 = 8.0;

/// The fitted spacing for `gap` at `zoom` over a field of the given size:
/// doubled until the screen step clears [`MIN_SCREEN_GAP`].
fn fitted_spacing(width: f64, height: f64, gap: f64, zoom: f64) -> f64 {
    let mut spacing = gap;

    while spacing * zoom < MIN_SCREEN_GAP {
        spacing *= 2.0;
    }

    // The mark cap never binds at 900x600 under the screen floor; the loop
    // above is the whole fit for these shapes.
    let _ = (width, height);

    spacing
}

/// The overscanned flow field a 900x600 screen shows at `zoom`, as
/// `(left, top, right, bottom)`.
fn field(zoom: f64) -> (f64, f64, f64, f64) {
    let visible_w = 900.0 / zoom;
    let visible_h = 600.0 / zoom;

    (
        -visible_w * PATTERN_OVERSCAN,
        -visible_h * PATTERN_OVERSCAN,
        visible_w * (1.0 + PATTERN_OVERSCAN),
        visible_h * (1.0 + PATTERN_OVERSCAN),
    )
}

/// Records one dots frame: a `move_to` and an `arc` per mark in one path,
/// then one fill, as the painter's dots branch does.
fn record_dots(zoom: f64, gap: f64) -> Painter {
    let (left, top, right, bottom) = field(zoom);
    let spacing = fitted_spacing(right - left, bottom - top, gap, zoom);
    let radius = 1.5;

    let mut painter = Painter::new().begin_path();

    let mut y = top;

    while y <= bottom {
        let mut x = left;

        while x <= right {
            painter = painter.move_to(pt(x + radius), pt(y)).arc(
                pt(x),
                pt(y),
                pt(radius),
                Radians(0.0),
                Radians(std::f32::consts::TAU),
            );
            x += spacing;
        }

        y += spacing;
    }

    painter.fill()
}

/// Records one lines frame: one path of full-width and full-height lines,
/// then one stroke, as the painter's lines branch does.
fn record_lines(zoom: f64, gap: f64) -> Painter {
    let (left, top, right, bottom) = field(zoom);
    let spacing = fitted_spacing(right - left, bottom - top, gap, zoom);

    let mut painter = Painter::new().begin_path();

    let mut x = left;

    while x <= right {
        painter = painter.move_to(pt(x), pt(top)).line_to(pt(x), pt(bottom));
        x += spacing;
    }

    let mut y = top;

    while y <= bottom {
        painter = painter.move_to(pt(left), pt(y)).line_to(pt(right), pt(y));
        y += spacing;
    }

    painter.stroke()
}

/// Records one cross frame: two arms per mark in one path, then one
/// stroke, as the painter's cross branch does.
fn record_cross(zoom: f64, gap: f64) -> Painter {
    let (left, top, right, bottom) = field(zoom);
    let spacing = fitted_spacing(right - left, bottom - top, gap, zoom);
    let arm = 2.0;

    let mut painter = Painter::new().begin_path();

    let mut y = top;

    while y <= bottom {
        let mut x = left;

        while x <= right {
            painter = painter
                .move_to(pt(x - arm), pt(y))
                .line_to(pt(x + arm), pt(y))
                .move_to(pt(x), pt(y - arm))
                .line_to(pt(x), pt(y + arm));
            x += spacing;
        }

        y += spacing;
    }

    painter.stroke()
}

/// One recorded frame per replay shape, and the clone of a recorded frame.
fn bench_grid_paint(criterion: &mut Criterion) {
    criterion.bench_function("grid_paint/record/dots_default", |bench| {
        bench.iter(|| black_box(record_dots(1.0, 24.0)));
    });
    criterion.bench_function("grid_paint/record/lines_default", |bench| {
        bench.iter(|| black_box(record_lines(1.0, 24.0)));
    });
    criterion.bench_function("grid_paint/record/cross_default", |bench| {
        bench.iter(|| black_box(record_cross(1.0, 24.0)));
    });

    // The dense low-zoom frame the screen-gap floor bounds: gap 4 at 0.25
    // zoom fits to a 32-point flow spacing over the overscanned field.
    criterion.bench_function("grid_paint/record/dots_dense_zoom025_gap4", |bench| {
        bench.iter(|| black_box(record_dots(0.25, 4.0)));
    });
    criterion.bench_function("grid_paint/record/lines_dense_zoom025_gap4", |bench| {
        bench.iter(|| black_box(record_lines(0.25, 4.0)));
    });
    criterion.bench_function("grid_paint/record/cross_dense_zoom025_gap4", |bench| {
        bench.iter(|| black_box(record_cross(0.25, 4.0)));
    });

    // Reusing a recorded frame: the clone a retained-canvas replay pays
    // per frame instead of rebuilding the path.
    let recorded_default = record_dots(1.0, 24.0);
    let recorded_dense = record_dots(0.25, 4.0);

    criterion.bench_function("grid_paint/clone_dots_default", |bench| {
        bench.iter(|| black_box(recorded_default.clone()));
    });
    criterion.bench_function("grid_paint/clone_dots_dense_zoom025_gap4", |bench| {
        bench.iter(|| black_box(recorded_dense.clone()));
    });

    // The miss path: record one frame and clone it into the retained
    // cache, the cost a cache miss pays beyond the recording itself.
    criterion.bench_function("grid_paint/record_clone_dots_default", |bench| {
        bench.iter(|| {
            let painter = record_dots(1.0, 24.0);

            black_box(painter.clone());
            black_box(painter)
        });
    });
    criterion.bench_function("grid_paint/record_clone_dots_dense_zoom025_gap4", |bench| {
        bench.iter(|| {
            let painter = record_dots(0.25, 4.0);

            black_box(painter.clone());
            black_box(painter)
        });
    });
}

criterion_group!(grid_paint, bench_grid_paint);
criterion_main!(grid_paint);
