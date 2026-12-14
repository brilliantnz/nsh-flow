//! Grid spacing/mark-count math micro-benchmarks.
//!
//! Mirrors the math shapes of `src/components/background/canvas.rs`
//! (`fitted_spacing` / `mark_count` / `first_mark` / `axis_marks`) at 900x600,
//! gaps 4 / 20, and zooms 0.25-2.0.
//!
//! Divergence (deliberate): those helpers are private functions, and the full
//! `paint_background` is `pub(crate)`, so this bench replicates the minimal
//! math locally instead of calling it. No visibility was widened for
//! benching. If the painter's coarsening constants (`MAX_MARKS`,
//! `MIN_SCREEN_GAP`, `COARSEN_STEP`, `MAX_COARSEN`, `PATTERN_OVERSCAN`)
//! change, this mirror must change with them; the property tests in
//! `tests/prop_grid_math.rs` pin the observable contracts (offset phase,
//! doubled-spacing subset, mark bound) so drift fails loudly. The actual
//! `Painter` recording cost is measured separately in `benches/grid_paint.rs`.

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use nsh_flow::BackgroundVariant;

/// The most pattern marks one frame may draw (mirrors `background.rs`).
const MAX_MARKS: f64 = 262_144.0;

/// How much one coarsening step grows the spacing (mirrors `background.rs`).
const COARSEN_STEP: f64 = 2.0;

/// How many coarsening steps one frame may take (mirrors `background.rs`).
const MAX_COARSEN: u32 = 32;

/// The overscan multiple per side (mirrors `background.rs`).
const PATTERN_OVERSCAN: f64 = 0.5;

/// The smallest gap the pattern keeps on screen, in screen points (mirrors
/// `background.rs`).
const MIN_SCREEN_GAP: f64 = 8.0;

/// The number of marks a grid with `spacing` fills the rectangle with.
///
/// Mirrors `mark_count` in `background.rs`.
fn mark_count(
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    spacing: f64,
    variant: BackgroundVariant,
) -> f64 {
    if !spacing.is_finite() || spacing <= 0.0 {
        return f64::INFINITY;
    }

    let columns = ((right - left) / spacing).ceil() + 1.0;
    let rows = ((bottom - top) / spacing).ceil() + 1.0;

    if !columns.is_finite() || !rows.is_finite() {
        return f64::INFINITY;
    }

    match variant {
        BackgroundVariant::Lines => columns + rows,
        BackgroundVariant::Dots | BackgroundVariant::Cross => columns * rows,
        _ => f64::INFINITY,
    }
}

/// The spacing the pattern is painted at: `gap`, doubled until one screen
/// step is at least [`MIN_SCREEN_GAP`] and one frame stays within
/// [`MAX_MARKS`].
///
/// Mirrors `fitted_spacing` in `background.rs`.
fn fitted_spacing(
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    gap: f64,
    zoom: f64,
    variant: BackgroundVariant,
) -> Option<f64> {
    if !gap.is_finite() || gap <= 0.0 || !zoom.is_finite() || zoom <= 0.0 {
        return None;
    }

    let mut spacing = gap;

    for _ in 0..MAX_COARSEN {
        if !spacing.is_finite() {
            return None;
        }

        let screen_gap = spacing * zoom;

        if screen_gap >= MIN_SCREEN_GAP
            && mark_count(left, top, right, bottom, spacing, variant) <= MAX_MARKS
        {
            return Some(spacing);
        }

        spacing *= COARSEN_STEP;
    }

    None
}

/// The first pattern origin at or after `start` that keeps `offset`'s phase.
///
/// Mirrors `first_mark` in `background.rs`.
fn first_mark(start: f64, offset: f64, spacing: f64) -> f64 {
    let phase = offset.rem_euclid(spacing);

    if !phase.is_finite() {
        return start;
    }

    let shift = (phase - start).rem_euclid(spacing);

    if shift.is_finite() {
        start + shift
    } else {
        start
    }
}

/// How many steps of `spacing` fit between `start` and `end`.
///
/// Mirrors `axis_marks` in `background.rs`, including its clamp.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the count is clamped to 0..=MAX_MARKS before the cast, as in the painter"
)]
fn axis_marks(start: f64, end: f64, spacing: f64) -> u32 {
    let steps = ((end - start) / spacing).ceil();

    if !steps.is_finite() || steps < 0.0 {
        return 0;
    }

    steps.min(MAX_MARKS) as u32
}

/// The overscanned flow rectangle a 900x600 screen shows at `zoom`.
///
/// The painter pads the visible flow rectangle by `PATTERN_OVERSCAN` on every
/// side; this bench feeds the same shape to the mirrored math.
fn overscanned_rect(zoom: f64) -> (f64, f64, f64, f64) {
    let flow_width = 900.0 / zoom;
    let flow_height = 600.0 / zoom;

    (
        -flow_width * PATTERN_OVERSCAN,
        -flow_height * PATTERN_OVERSCAN,
        flow_width * (1.0 + PATTERN_OVERSCAN),
        flow_height * (1.0 + PATTERN_OVERSCAN),
    )
}

/// One frame of grid math: spacing, phase, and per-axis counts.
fn frame_math(zoom: f64, gap: f64, variant: BackgroundVariant) -> Option<(f64, f64, u32, u32)> {
    let (left, top, right, bottom) = overscanned_rect(zoom);
    let spacing = fitted_spacing(left, top, right, bottom, gap, zoom, variant)?;
    let start_x = first_mark(left, 0.0, spacing);
    let start_y = first_mark(top, 0.0, spacing);
    let columns = axis_marks(start_x, right, spacing);
    let rows = axis_marks(start_y, bottom, spacing);

    Some((spacing, start_x + start_y, columns, rows))
}

/// The full grid-math shape for every plan zoom, gap, and variant.
fn grid_shapes(criterion: &mut Criterion) {
    const ZOOMS: [f64; 4] = [0.25, 0.5, 1.0, 2.0];
    const GAPS: [f64; 2] = [4.0, 20.0];
    const VARIANTS: [BackgroundVariant; 3] = [
        BackgroundVariant::Dots,
        BackgroundVariant::Lines,
        BackgroundVariant::Cross,
    ];

    for zoom in ZOOMS {
        for gap in GAPS {
            for variant in VARIANTS {
                let id = BenchmarkId::new(
                    "grid_math/frame",
                    format!("zoom{zoom}/gap{gap}/{variant:?}"),
                );

                criterion.bench_with_input(id, &(zoom, gap, variant), |bench, input| {
                    bench.iter(|| {
                        black_box(frame_math(
                            black_box(input.0),
                            black_box(input.1),
                            black_box(input.2),
                        ))
                    });
                });
            }
        }
    }
}

criterion_group!(grid_math, grid_shapes);
criterion_main!(grid_math);
