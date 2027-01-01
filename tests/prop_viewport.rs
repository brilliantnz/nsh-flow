//! Viewport properties (Phase 0 baseline).
//!
//! Covers the pure viewport helpers through the crate's public root API
//! only: flow/screen roundtrips, zoom clamping, fit-view centering and zoom
//! selection, constrain finiteness, and `ZoomRange` validation. Every run uses
//! a fixed seed with a limited case count, so a failure replays
//! byte-identically without a seed file.

use nsh_flow::core::viewport::{Point, Rect, Viewport};
use nsh_flow::{DEFAULT_FIT_PADDING, Size, ZoomRange, constrain_viewport, get_viewport_for_bounds};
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

/// Finite flow or screen coordinates for the strategies.
const COORD: std::ops::Range<f64> = -1.0e4..1.0e4;

/// A finite, non-zero zoom for the roundtrip strategy.
const ZOOM: std::ops::Range<f64> = 0.25..4.0;

#[test]
fn roundtrip_preserves_finite_points() {
    let result = runner().run(
        &(COORD, COORD, ZOOM, COORD, COORD),
        |(x, y, zoom, fx, fy)| {
            let viewport = Viewport { x, y, zoom };
            let flow = Point { x: fx, y: fy };

            let back = viewport.screen_to_flow(viewport.flow_to_screen(flow));
            prop_assert!(
                (back.x - flow.x).abs() < 1e-6,
                "roundtrip x drifted: got {}, want {}",
                back.x,
                flow.x
            );
            prop_assert!(
                (back.y - flow.y).abs() < 1e-6,
                "roundtrip y drifted: got {}, want {}",
                back.y,
                flow.y
            );

            Ok(())
        },
    );

    assert!(
        result.is_ok(),
        "flow -> screen -> flow must return the original point: {result:?}"
    );
}

#[test]
fn zoom_stays_inside_its_range() {
    let result = runner().run(
        &(0.1f64..5.0f64, 0.1f64..5.0f64, COORD, COORD, COORD, COORD),
        |(lo, hi, x, y, zoom, target)| {
            let (min_zoom, max_zoom): (f64, f64) = if lo <= hi { (lo, hi) } else { (hi, lo) };
            let range = ZoomRange::try_new(min_zoom.max(0.01), max_zoom.max(0.01))
                .expect("clamped finite bounds form a range");
            let viewport = Viewport { x, y, zoom };
            let anchor = Point { x, y };

            let zoomed = viewport.zoomed_around(anchor, target, &range);
            prop_assert!(
                zoomed.zoom >= range.min_zoom() && zoomed.zoom <= range.max_zoom(),
                "zoomed {} must stay inside [{}, {}]",
                zoomed.zoom,
                range.min_zoom(),
                range.max_zoom()
            );
            prop_assert!(
                range.contains_zoom(range.clamp_zoom(target)),
                "clamp_zoom({target}) must be contained"
            );

            Ok(())
        },
    );

    assert!(
        result.is_ok(),
        "zooming must clamp inside the range: {result:?}"
    );
}

#[test]
fn fit_centers_bounds_and_selects_the_clamped_zoom() {
    let result = runner().run(
        &(
            1.0f64..2000.0f64,
            1.0f64..2000.0f64,
            100.0f64..1600.0f64,
            100.0f64..1200.0f64,
        ),
        |(bounds_w, bounds_h, view_w, view_h)| {
            let range = ZoomRange::default();
            let bounds = Rect {
                x: 10.0,
                y: 20.0,
                width: bounds_w,
                height: bounds_h,
            };

            let Some(viewport) =
                get_viewport_for_bounds(bounds, view_w, view_h, &range, DEFAULT_FIT_PADDING)
            else {
                return Ok(());
            };

            let inner_w = view_w * (1.0 - 2.0 * DEFAULT_FIT_PADDING);
            let inner_h = view_h * (1.0 - 2.0 * DEFAULT_FIT_PADDING);
            let fitted = (inner_w / bounds_w).min(inner_h / bounds_h);
            let want_zoom = fitted.clamp(range.min_zoom(), range.max_zoom());
            prop_assert!(
                (viewport.zoom - want_zoom).abs() < 1e-9,
                "fit zoom {} must be the clamped ratio {want_zoom}",
                viewport.zoom
            );

            let center = Point {
                x: bounds.x + bounds.width / 2.0,
                y: bounds.y + bounds.height / 2.0,
            };
            let mapped = viewport.flow_to_screen(center);
            prop_assert!(
                (mapped.x - view_w / 2.0).abs() < 1e-6,
                "the bounds center must map to the view center x: got {}",
                mapped.x
            );
            prop_assert!(
                (mapped.y - view_h / 2.0).abs() < 1e-6,
                "the bounds center must map to the view center y: got {}",
                mapped.y
            );

            if fitted > range.min_zoom() && fitted < range.max_zoom() {
                let width_ratio = inner_w / bounds_w;
                let height_ratio = inner_h / bounds_h;
                let top_left = viewport.flow_to_screen(Point {
                    x: bounds.x,
                    y: bounds.y,
                });

                if width_ratio <= height_ratio {
                    prop_assert!(
                        (top_left.x - view_w * DEFAULT_FIT_PADDING).abs() < 1e-6,
                        "the fitted left edge must start at the padding: got {}",
                        top_left.x
                    );
                }

                if height_ratio <= width_ratio {
                    prop_assert!(
                        (top_left.y - view_h * DEFAULT_FIT_PADDING).abs() < 1e-6,
                        "the fitted top edge must start at the padding: got {}",
                        top_left.y
                    );
                }
            }

            Ok(())
        },
    );

    assert!(
        result.is_ok(),
        "fit must center the bounds with the clamped zoom: {result:?}"
    );
}

#[test]
fn constrain_keeps_finite_viewports_finite() {
    let result = runner().run(
        &(
            COORD,
            COORD,
            0.1f64..10.0f64,
            1.0f64..2000.0f64,
            1.0f64..1600.0f64,
            COORD,
            COORD,
        ),
        |(x, y, zoom, view_w, view_h, ex, ey)| {
            let viewport = Viewport { x, y, zoom };
            let extent = Rect {
                x: ex,
                y: ey,
                width: 1400.0,
                height: 1000.0,
            };

            let constrained = constrain_viewport(
                viewport,
                Size {
                    width: view_w,
                    height: view_h,
                },
                Some(extent),
            );
            prop_assert!(
                constrained.x.is_finite()
                    && constrained.y.is_finite()
                    && constrained.zoom.is_finite(),
                "a finite viewport must stay finite: got {constrained:?}"
            );

            Ok(())
        },
    );

    assert!(
        result.is_ok(),
        "constrain must keep finite viewports finite: {result:?}"
    );
}

#[test]
fn invalid_zoom_ranges_are_rejected() {
    assert!(
        ZoomRange::try_new(0.0, 2.0).is_none(),
        "a zero minimum zoom must be rejected"
    );
    assert!(
        ZoomRange::try_new(-1.0, 2.0).is_none(),
        "a negative minimum zoom must be rejected"
    );
    assert!(
        ZoomRange::try_new(2.0, 1.0).is_none(),
        "a descending range must be rejected"
    );
    assert!(
        ZoomRange::try_new(f64::NAN, 2.0).is_none(),
        "a NaN minimum zoom must be rejected"
    );
    assert!(
        ZoomRange::try_new(0.5, f64::INFINITY).is_none(),
        "an infinite maximum zoom must be rejected"
    );
    assert!(
        ZoomRange::try_new(f64::INFINITY, f64::INFINITY).is_none(),
        "an infinite range must be rejected"
    );

    let result = runner().run(&(0.01f64..10.0f64, 0.01f64..10.0f64), |(first, second)| {
        let (lo, hi) = if first <= second {
            (first, second)
        } else {
            (second, first)
        };

        prop_assert!(
            ZoomRange::try_new(lo, hi).is_some(),
            "a positive ascending range [{lo}, {hi}] must be accepted"
        );

        Ok(())
    });

    assert!(result.is_ok(), "valid ranges must be accepted: {result:?}");
}
