//! Viewport arithmetic for the flow canvas.
//!
//! The controller value, zoom clamping, wheel panning and pinch zoom settle
//! here so gesture wiring reads one small vocabulary.

use crate::core::viewport::Viewport;

use super::{
    Controller, ControllerHandle, PanOnScrollMode, WHEEL_LINE_POINTS, WheelDelta, ZoomRange,
};

/// The controller's current viewport.
pub(super) fn stored_controller_value(handle: &ControllerHandle) -> Viewport {
    handle.with(Controller::get_viewport).into()
}

/// Clamps a viewport's zoom to `limits`, leaving its translation alone.
pub(super) fn clamp_viewport(viewport: Viewport, limits: &ZoomRange) -> Viewport {
    Viewport {
        zoom: limits.clamp_zoom(viewport.zoom),
        ..viewport
    }
}

/// The translation a wheel pans by, filtered to the requested axes.
///
/// A line delta is normalized to `WHEEL_LINE_POINTS` points per line, the
/// reference's factor for pan-on-scroll.
pub(super) fn wheel_pan_delta(delta: WheelDelta, mode: PanOnScrollMode) -> (f64, f64) {
    let (delta_x, delta_y) = delta.xy();
    let per_unit = if delta.precise() {
        1.0
    } else {
        WHEEL_LINE_POINTS
    };
    let (mut delta_x, mut delta_y) = (f64::from(delta_x) * per_unit, f64::from(delta_y) * per_unit);

    match mode {
        PanOnScrollMode::Vertical => delta_x = 0.0,
        PanOnScrollMode::Horizontal => delta_y = 0.0,
        PanOnScrollMode::Free => {}
    }

    (delta_x, delta_y)
}

/// The smallest pinch zoom change that still applies, in zoom units.
///
/// Sub-threshold deltas are rounding noise from the platform's cumulative
/// scale factor, not an intentional zoom; dropping them keeps a resting
/// gesture from reporting moves without changing the picture.
pub(super) const PINCH_STEP_EPSILON: f64 = 1e-4;

/// `current` scaled by one step's multiplicative `factor`, unchanged for
/// non-finite input.
///
/// Every pinch-like source normalizes into a factor first - a native
/// pinch's incremental scale (`1 + delta`) or a wheel's reference
/// normalization (`flow_view::wheel_zoom_factor`) - so the finite guard
/// lives once.
pub(super) fn zoom_after_factor(current: f64, factor: f64) -> f64 {
    if !current.is_finite() || !factor.is_finite() {
        return current;
    }

    current * factor
}

/// Zoom after one pinch step: the reported delta is the scale change since
/// the last event, so its factor is `1 + delta`.
///
/// Callers clamp the result: the Move handler runs it through
/// `clamp_zoom` and `zoomed_around`, so a non-finite pass-through still
/// lands inside the zoom range at the composed outcome.
pub(super) fn pinch_step_zoom(current: f64, delta: f64) -> f64 {
    zoom_after_factor(current, 1.0 + delta)
}

/// The viewport a native-visual pinch settles to: the starting zoom times
/// the gesture's cumulative scale factor, clamped to `limits`, with the
/// pan unchanged.
///
/// Native pinch writes only the zoom scalar, leaving the pan where the
/// gesture found it, and `screen = pan + zoom * flow` keeps the content
/// under the gesture when the pan is kept. A Rust-driven pinch never
/// reaches this helper: its per-step `zoomed_around` commits already carry
/// the anchored transform, and the gesture end finishes from the committed
/// viewport instead of recomputing one. The platform's native anchor is
/// unknown to Rust, so keep-pan is exact only in the pan-plus-zoom model,
/// with no pixel-exact claim against the last native frame beyond that.
pub(super) fn pinch_settled_viewport(start: Viewport, factor: f64, limits: &ZoomRange) -> Viewport {
    if !factor.is_finite() {
        return start;
    }

    Viewport {
        x: start.x,
        y: start.y,
        zoom: limits.clamp_zoom(zoom_after_factor(start.zoom, factor)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::prelude::{point, px};

    #[test]
    fn wheel_pan_filters_the_axis_and_normalizes_lines() {
        let points = WheelDelta::Points(point(px(40.0), px(20.0)));

        assert_eq!(
            wheel_pan_delta(points, PanOnScrollMode::Free),
            (40.0, 20.0),
            "free mode must pass both axes",
        );
        assert_eq!(
            wheel_pan_delta(points, PanOnScrollMode::Vertical),
            (0.0, 20.0),
            "vertical mode must drop the horizontal axis",
        );
        assert_eq!(
            wheel_pan_delta(points, PanOnScrollMode::Horizontal),
            (40.0, 0.0),
            "horizontal mode must drop the vertical axis",
        );

        let lines = WheelDelta::Lines(point(1.0, 2.0));
        assert_eq!(
            wheel_pan_delta(lines, PanOnScrollMode::Free),
            (WHEEL_LINE_POINTS, 2.0 * WHEEL_LINE_POINTS),
            "line deltas must normalize to points, as the reference does",
        );
    }

    #[test]
    fn pinch_steps_add_the_delta_to_the_factor() {
        let step = pinch_step_zoom(1.5, 0.1);
        assert!(
            (step - 1.65).abs() < 1e-9,
            "a 0.1 pinch delta must scale 1.5 to 1.65; got {step}"
        );

        let none = pinch_step_zoom(2.0, 0.0);
        assert!(
            (none - 2.0).abs() < 1e-9,
            "a zero pinch delta must not zoom; got {none}"
        );
    }

    #[test]
    fn sub_threshold_pinch_deltas_fall_below_the_gate() {
        let tiny = pinch_step_zoom(1.0, 1e-5) - 1.0;
        assert!(
            tiny.abs() < PINCH_STEP_EPSILON,
            "a 1e-5 delta must fall below the step gate; got {tiny}"
        );

        let real = pinch_step_zoom(1.0, 0.01) - 1.0;
        assert!(
            real.abs() >= PINCH_STEP_EPSILON,
            "a 0.01 delta must clear the step gate; got {real}"
        );
    }

    #[test]
    fn non_finite_pinch_inputs_leave_the_viewport() {
        let nan_delta = pinch_step_zoom(1.5, f64::NAN);
        assert!(
            (nan_delta - 1.5).abs() < 1e-9,
            "a NaN pinch delta must leave the zoom unchanged; got {nan_delta}"
        );

        // The step helper passes non-finite zoom through; the caller clamps
        // the composed outcome, so an infinite zoom still lands at the max.
        let limits = ZoomRange::default();
        let composed = limits.clamp_zoom(pinch_step_zoom(f64::INFINITY, 0.1));
        assert_eq!(
            composed,
            limits.max_zoom(),
            "an infinite zoom must compose to the maximum zoom; got {composed}"
        );

        let start = Viewport {
            x: -10.0,
            y: 8.0,
            zoom: 1.0,
        };
        let nan_factor = pinch_settled_viewport(start, f64::NAN, &limits);
        assert_eq!(
            nan_factor, start,
            "a NaN settle factor must return the start unchanged; got {nan_factor:?}",
        );
    }

    #[test]
    fn pinch_settled_keeps_the_pan_and_scales_the_zoom() {
        let limits = ZoomRange::default();
        let start = Viewport {
            x: -10.0,
            y: 8.0,
            zoom: 1.0,
        };

        let settled = pinch_settled_viewport(start, 2.0, &limits);
        assert_eq!(
            settled,
            Viewport {
                x: -10.0,
                y: 8.0,
                zoom: 2.0,
            },
            "a settled pinch must double the start zoom and keep the pan; got {settled:?}",
        );

        let same = pinch_settled_viewport(start, 1.0, &limits);
        assert_eq!(
            same, start,
            "a factor of one must leave the viewport unchanged; got {same:?}",
        );

        let clamped_max = pinch_settled_viewport(start, 10.0, &limits);
        assert_eq!(
            clamped_max,
            Viewport {
                x: -10.0,
                y: 8.0,
                zoom: 2.0,
            },
            "the pinch end must clamp to the zoom limits and keep the pan; got {clamped_max:?}",
        );

        let clamped_min = pinch_settled_viewport(start, 0.1, &limits);
        assert_eq!(
            clamped_min,
            Viewport {
                x: -10.0,
                y: 8.0,
                zoom: 0.5,
            },
            "a factor below the range must clamp to the minimum and keep the pan; got {clamped_min:?}",
        );
    }
}
