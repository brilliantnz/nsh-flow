//! Viewport arithmetic for the flow canvas.
//!
//! The controller value, zoom clamping, wheel panning and pinch zoom settle
//! here so gesture wiring reads one small vocabulary.

use super::{
    Controller, ControllerHandle, PanOnScrollMode, Viewport, WHEEL_LINE_POINTS, WheelDelta,
    ZoomRange,
};
use crate::core::viewport::Point;

/// The controller's current viewport.
pub(super) fn stored_controller_value(handle: &ControllerHandle) -> Viewport {
    handle.with(Controller::get_viewport)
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

/// Zoom after one pinch step: the reported delta is the scale change since
/// the last event, added onto the running factor.
pub(super) fn pinch_step_zoom(current: f64, delta: f64) -> f64 {
    current * (1.0 + delta)
}

/// The viewport a settled pinch leaves: the starting zoom times the
/// gesture's scale factor, zoomed around the view's center.
pub(super) fn pinch_end_viewport(
    start: Viewport,
    scale: f64,
    size: (f64, f64),
    limits: &ZoomRange,
) -> Viewport {
    let center = Point {
        x: size.0 * 0.5,
        y: size.1 * 0.5,
    };

    start.zoomed_around(center, start.zoom * scale, limits)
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
    fn pinch_end_scales_the_start_around_the_center() {
        let limits = ZoomRange::default();
        let start = Viewport {
            x: -10.0,
            y: 8.0,
            zoom: 1.0,
        };
        let size = (800.0, 600.0);

        let settled = pinch_end_viewport(start, 2.0, size, &limits);
        assert_eq!(
            settled,
            Viewport {
                x: -420.0,
                y: -284.0,
                zoom: 2.0,
            },
            "a settled pinch must double the start zoom around the view center (400, 300); got {settled:?}",
        );

        let clamped = pinch_end_viewport(start, 10.0, size, &limits);
        assert_eq!(
            clamped.zoom, 2.0,
            "the pinch end must clamp to the zoom limits; got {clamped:?}"
        );
    }
}
