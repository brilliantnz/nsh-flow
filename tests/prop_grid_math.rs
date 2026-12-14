//! Grid-math properties.
//!
//! Pins the background coarsening contracts through local mirrors of the
//! spacing/mark-count math in `src/components/background/canvas.rs`:
//! `first_mark` keeps the offset phase, doubled spacing stays a subset of the
//! fine grid, fitted spacing fits one frame, and marks fit the screen-space
//! bound. Those helpers are private and the painter is `pub(crate)`, so the
//! math is replicated here instead of called; no visibility was widened for
//! this. If the painter's coarsening constants change, this mirror must
//! change with it. Every run uses a fixed seed with a limited case count, so
//! a failure replays byte-identically without a seed file.

use nsh_flow::BackgroundVariant;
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

/// Local mirror of `first_mark` in `background.rs` (see module docs).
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

/// Local mirror of `mark_count` in `background.rs` (see module docs).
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

/// Local mirror of `fitted_spacing` in `background.rs` (see module docs).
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

/// The overscanned flow rectangle a 900x600 screen shows at `zoom`.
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

/// The wrapped distance of a residue to the nearest grid multiple.
fn phase_distance(residue: f64, spacing: f64) -> f64 {
    residue.min(spacing - residue)
}

#[test]
fn first_mark_keeps_offset_phase() {
    let result = runner().run(
        &(
            -5000.0f64..5000.0f64,
            -5000.0f64..5000.0f64,
            1.0f64..512.0f64,
        ),
        |(start, offset, spacing)| {
            let first = first_mark(start, offset, spacing);

            prop_assert!(
                first >= start,
                "first mark {first} must not precede the window at {start}"
            );
            prop_assert!(
                first < start + spacing,
                "first mark {first} must lie within one spacing of {start}"
            );

            let residue = (offset - first).rem_euclid(spacing);
            prop_assert!(
                phase_distance(residue, spacing) <= 1e-9 * spacing.max(1.0),
                "first mark {first} must sit on the offset phase for offset {offset}"
            );

            Ok(())
        },
    );

    assert!(
        result.is_ok(),
        "first_mark must keep the offset phase: {result:?}"
    );
}

#[test]
fn doubled_spacing_is_a_subset() {
    let result = runner().run(
        &(
            -5000.0f64..5000.0f64,
            -5000.0f64..5000.0f64,
            1.0f64..256.0f64,
        ),
        |(start, offset, spacing)| {
            let fine = first_mark(start, offset, spacing);
            let coarse = first_mark(start, offset, spacing * 2.0);

            let residue = (coarse - fine).rem_euclid(spacing);
            prop_assert!(
                phase_distance(residue, spacing) <= 1e-9 * spacing.max(1.0),
                "coarse mark {coarse} must coincide with the fine grid at {fine}"
            );

            Ok(())
        },
    );

    assert!(
        result.is_ok(),
        "doubled spacing must stay a subset of the fine grid: {result:?}"
    );
}

#[test]
fn fitted_spacing_fits_one_frame() {
    let result = runner().run(
        &(0..4usize, 0..2usize, 0..3usize),
        |(zoom_i, gap_i, variant_i)| {
            let zoom = [0.25f64, 0.5f64, 1.0f64, 2.0f64][zoom_i];
            let gap = [4.0f64, 20.0f64][gap_i];
            let variant = [
                BackgroundVariant::Dots,
                BackgroundVariant::Lines,
                BackgroundVariant::Cross,
            ][variant_i];
            let (left, top, right, bottom) = overscanned_rect(zoom);

            if let Some(spacing) = fitted_spacing(left, top, right, bottom, gap, zoom, variant) {
                let marks = mark_count(left, top, right, bottom, spacing, variant);
                prop_assert!(
                    marks <= MAX_MARKS,
                    "fitted spacing {spacing} must fit one frame, got {marks} marks"
                );
                prop_assert!(
                    spacing * zoom >= MIN_SCREEN_GAP,
                    "fitted spacing {spacing} at zoom {zoom} must keep a screen gap of at least {MIN_SCREEN_GAP}"
                );
            }

            Ok(())
        },
    );

    assert!(
        result.is_ok(),
        "fitted spacing must fit one frame: {result:?}"
    );
}

#[test]
fn screen_space_marks_fit_the_bound() {
    let result = runner().run(
        &(
            100.0f64..1600.0f64,
            100.0f64..1200.0f64,
            0..2usize,
            0..4usize,
        ),
        |(width, height, gap_i, zoom_i)| {
            let gap = [4.0f64, 20.0f64][gap_i];
            let zoom = [0.25f64, 0.5f64, 1.0f64, 2.0f64][zoom_i];
            let screen_spacing = (gap * zoom).max(1.0);

            let columns = (width / screen_spacing).ceil() + 1.0;
            let rows = (height / screen_spacing).ceil() + 1.0;
            let bound = (width / screen_spacing + 2.0) * (height / screen_spacing + 2.0);

            prop_assert!(
                columns * rows <= bound,
                "dots marks {} must fit the screen-space bound {bound}",
                columns * rows
            );
            prop_assert!(
                columns + rows <= bound,
                "lines marks {} must fit the screen-space bound {bound}",
                columns + rows
            );

            Ok(())
        },
    );

    assert!(result.is_ok(), "marks must fit (w/g+2)*(h/g+2): {result:?}");
}
