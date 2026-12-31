//! Resize-math properties (Phase 0 baseline).
//!
//! Covers the pure resize helpers through the crate's public root API and the
//! public `core::resize` module: the resized box respects its limits, limit
//! resolution clamps unusable requests, and fixed edges stay put. Every run
//! uses a fixed seed with a limited case count, so a failure replays
//! byte-identically without a seed file.

use approx::abs_diff_eq;
use nsh_flow::core::resize::{ResizeDirection, ResizePosition};
use nsh_flow::core::viewport::{Point, Rect};
use nsh_flow::{DEFAULT_MIN_SIZE, ResizeLimits, resized_box};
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

/// Finite coordinates for the box strategies.
const COORD: std::ops::Range<f64> = -1.0e3..1.0e3;

/// Non-negative finite sizes for the start-box strategies.
const SIZE: std::ops::Range<f64> = 0.0..500.0;

/// Finite pointer deltas for the drag strategies.
const DELTA: std::ops::Range<f64> = -300.0..300.0;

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

#[test]
fn resized_boxes_respect_their_limits() {
    let result = runner().run(
        &(
            COORD,
            COORD,
            SIZE,
            SIZE,
            DELTA,
            DELTA,
            0..8usize,
            0..2usize,
            0.0f64..500.0f64,
        ),
        |(x, y, width, height, dx, dy, position_i, aspect_i, max_extra)| {
            let start = Rect {
                x,
                y,
                width,
                height,
            };
            let limits = ResizeLimits::new(10.0, 10.0, 200.0 + max_extra, 100.0 + max_extra);
            let keep_aspect = aspect_i == 1;

            let (resized, _) = resized_box(
                start,
                POSITIONS[position_i],
                Point { x: dx, y: dy },
                limits,
                keep_aspect,
                None,
            );

            prop_assert!(
                resized.width >= limits.min_width() - 1e-9
                    && resized.width <= limits.max_width() + 1e-9,
                "width {} must respect [{}, {}]",
                resized.width,
                limits.min_width(),
                limits.max_width()
            );
            prop_assert!(
                resized.height >= limits.min_height() - 1e-9
                    && resized.height <= limits.max_height() + 1e-9,
                "height {} must respect [{}, {}]",
                resized.height,
                limits.min_height(),
                limits.max_height()
            );
            prop_assert!(
                resized.x.is_finite()
                    && resized.y.is_finite()
                    && resized.width.is_finite()
                    && resized.height.is_finite(),
                "a usable start must resize to a finite box: got {resized:?}"
            );

            Ok(())
        },
    );

    assert!(
        result.is_ok(),
        "resized boxes must respect their limits: {result:?}"
    );
}

#[test]
fn fixed_edges_stay_put() {
    let start = Rect {
        x: 100.0,
        y: 100.0,
        width: 150.0,
        height: 56.0,
    };

    let (resized, _) = resized_box(
        start,
        ResizePosition::BottomRight,
        Point { x: 40.0, y: 20.0 },
        ResizeLimits::default(),
        false,
        None,
    );
    assert!(
        abs_diff_eq!(resized.x, 100.0, epsilon = 1e-12),
        "a bottom-right drag keeps the left edge: got {}",
        resized.x
    );
    assert!(
        abs_diff_eq!(resized.y, 100.0, epsilon = 1e-12),
        "a bottom-right drag keeps the top edge: got {}",
        resized.y
    );

    let (resized, _) = resized_box(
        start,
        ResizePosition::TopLeft,
        Point { x: -40.0, y: -20.0 },
        ResizeLimits::default(),
        false,
        None,
    );
    assert!(
        abs_diff_eq!(resized.x + resized.width, 250.0, epsilon = 1e-9),
        "a top-left drag keeps the right edge: got {}",
        resized.x + resized.width
    );
    assert!(
        abs_diff_eq!(resized.y + resized.height, 156.0, epsilon = 1e-9),
        "a top-left drag keeps the bottom edge: got {}",
        resized.y + resized.height
    );

    let (resized, _) = resized_box(
        start,
        ResizePosition::TopLeft,
        Point { x: -40.0, y: -20.0 },
        ResizeLimits::default(),
        true,
        Some(ResizeDirection::Horizontal),
    );
    assert!(
        abs_diff_eq!(resized.height, 56.0, epsilon = 1e-9),
        "a horizontal restriction keeps the height: got {}",
        resized.height
    );
}

#[test]
fn resolve_clamps_unusable_requests() {
    assert!(
        abs_diff_eq!(
            ResizeLimits::resolve(None, None, None, None).min_width(),
            DEFAULT_MIN_SIZE,
            epsilon = 1e-12
        ),
        "an absent minimum falls back to the default"
    );

    let bad = ResizeLimits::resolve(Some(f64::NAN), Some(-5.0), Some(-1.0), Some(f64::INFINITY));
    assert!(
        abs_diff_eq!(bad.min_width(), DEFAULT_MIN_SIZE, epsilon = 1e-12),
        "a NaN minimum falls back to the default: got {}",
        bad.min_width()
    );
    assert!(
        bad.max_width().is_infinite(),
        "a negative maximum means no limit: got {}",
        bad.max_width()
    );

    let reversed = ResizeLimits::new(20.0, 30.0, 10.0, 15.0);
    assert!(
        abs_diff_eq!(reversed.max_width(), 20.0, epsilon = 1e-12),
        "a maximum below the minimum takes the minimum: got {}",
        reversed.max_width()
    );
    assert!(
        abs_diff_eq!(reversed.max_height(), 30.0, epsilon = 1e-12),
        "a maximum below the minimum takes the minimum: got {}",
        reversed.max_height()
    );

    let result = runner().run(
        &(
            0.0f64..500.0f64,
            0.0f64..500.0f64,
            0.0f64..1000.0f64,
            0.0f64..1000.0f64,
        ),
        |(min_w, min_h, max_w, max_h)| {
            let limits = ResizeLimits::new(min_w, min_h, max_w, max_h);

            prop_assert!(
                limits.min_width() >= 0.0 && limits.min_height() >= 0.0,
                "minima must be non-negative"
            );
            prop_assert!(
                limits.max_width() >= limits.min_width()
                    && limits.max_height() >= limits.min_height(),
                "maxima must cover the minima"
            );

            Ok(())
        },
    );

    assert!(
        result.is_ok(),
        "resolve must clamp unusable requests: {result:?}"
    );
}
