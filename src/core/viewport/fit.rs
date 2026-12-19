//! Fit-view helpers: padding, zoom-range options, and bounds fitting.
//!
//! These functions compute the viewport that fits flow-space bounds inside a
//! padded view, without changing the zoom limits they are given.

use super::{DEFAULT_FIT_PADDING, Rect, Viewport, ZoomRange, is_positive_finite};

/// A fit padding the view can use: the option when it lies in the valid
/// range, else the default. A NaN or out-of-range padding would otherwise
/// turn the whole fit into a silent no-op.
#[must_use]
pub fn fit_padding(padding: Option<f64>) -> f64 {
    padding
        .filter(|padding| (0.0..0.5).contains(padding))
        .unwrap_or(DEFAULT_FIT_PADDING)
}

/// The zoom range a fit may choose: the view's limits, with each bound the
/// options set replacing it. An invalid pair falls back to the view's range,
/// and an unset bound keeps the view's.
#[must_use]
pub fn fit_zoom_range(
    limits: &ZoomRange,
    min_zoom: Option<f64>,
    max_zoom: Option<f64>,
) -> ZoomRange {
    ZoomRange::try_new(
        min_zoom.unwrap_or(limits.min_zoom()),
        max_zoom.unwrap_or(limits.max_zoom()),
    )
    .unwrap_or(*limits)
}

/// Builds a viewport that fits flow-space bounds inside a padded view.
///
/// `padding` is a fraction of each view dimension removed from every side, so
/// it must be at least `0.0` and less than `0.5`; the negated range check also
/// rejects a NaN padding. `width`, `height`, and both bounds dimensions must
/// be finite and positive: NaN compares false against every ordering and slips
/// past a plain `<= 0.0` check, and an infinite view would produce a viewport
/// with an infinite translation. The bounds origin (`x`, `y`) must also be
/// finite (either coordinate may be negative). When any condition fails there
/// is no meaningful fitted viewport and the function returns `None`.
pub fn get_viewport_for_bounds(
    bounds: Rect,
    width: f64,
    height: f64,
    limits: &ZoomRange,
    padding: f64,
) -> Option<Viewport> {
    if !is_positive_finite(width) || !is_positive_finite(height) {
        return None;
    }

    if !is_positive_finite(bounds.width) || !is_positive_finite(bounds.height) {
        return None;
    }

    if !bounds.x.is_finite() || !bounds.y.is_finite() {
        return None;
    }

    // Range::contains checks `0.0 <= padding && padding < 0.5`, so it also rejects NaN.
    if !(0.0..0.5).contains(&padding) {
        return None;
    }

    let inner_width = width * (1.0 - 2.0 * padding);
    let inner_height = height * (1.0 - 2.0 * padding);

    let fitted_zoom = f64::min(inner_width / bounds.width, inner_height / bounds.height);
    let zoom = limits.clamp_zoom(fitted_zoom);

    let center = bounds.center();

    Some(Viewport::centered_on(center, zoom, width, height, limits))
}

#[cfg(test)]
mod tests {
    use super::super::Point;
    use super::super::tests::{assert_point_close, assert_scalar_close};
    use super::*;

    #[test]
    fn a_fit_padding_outside_the_valid_range_falls_back() {
        assert_eq!(fit_padding(None), DEFAULT_FIT_PADDING);
        assert_eq!(fit_padding(Some(0.1)), 0.1);
        assert_eq!(fit_padding(Some(0.9)), DEFAULT_FIT_PADDING);
        assert_eq!(fit_padding(Some(-0.1)), DEFAULT_FIT_PADDING);
        assert_eq!(fit_padding(Some(f64::NAN)), DEFAULT_FIT_PADDING);
        assert_eq!(fit_padding(Some(0.5)), DEFAULT_FIT_PADDING);
    }

    #[test]
    fn a_fit_zoom_range_takes_each_bound_the_options_set() {
        let limits = ZoomRange::try_new(0.5, 2.0).expect("valid limits");

        assert_eq!(fit_zoom_range(&limits, None, None), limits);
        assert_eq!(
            fit_zoom_range(&limits, Some(1.0), None),
            ZoomRange::try_new(1.0, 2.0).expect("valid")
        );
        assert_eq!(
            fit_zoom_range(&limits, None, Some(3.0)),
            ZoomRange::try_new(0.5, 3.0).expect("valid"),
            "an option bound replaces the view's, even when it widens it"
        );
        assert_eq!(
            fit_zoom_range(&limits, Some(4.0), Some(1.0)),
            limits,
            "an invalid pair falls back to the view's range"
        );
        assert_eq!(
            fit_zoom_range(&limits, Some(f64::NAN), None),
            limits,
            "a NaN bound falls back too"
        );
    }

    #[test]
    fn get_viewport_for_bounds_centers_and_fits() {
        let limits = ZoomRange::try_new(0.5, 2.0).expect("valid zoom range for the fit tests");
        let bounds = Rect {
            x: 100.0,
            y: 200.0,
            width: 400.0,
            height: 300.0,
        };
        let padding = DEFAULT_FIT_PADDING;
        let width = 800.0;
        let height = 600.0;

        let viewport = get_viewport_for_bounds(bounds, width, height, &limits, padding)
            .expect("positive bounds, view, and padding must produce a viewport");

        let inner_width = width * (1.0 - 2.0 * padding);
        let inner_height = height * (1.0 - 2.0 * padding);
        let expected_zoom = f64::min(inner_width / bounds.width, inner_height / bounds.height);

        assert_scalar_close(
            viewport.zoom,
            expected_zoom,
            "the fitted zoom must be the smaller ratio",
        );

        let center = viewport.flow_to_screen(Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y + bounds.height / 2.0,
        });
        assert_point_close(
            center,
            Point { x: 400.0, y: 300.0 },
            "the bounds center must map to the view center",
        );

        let top_left = viewport.flow_to_screen(Point {
            x: bounds.x,
            y: bounds.y,
        });
        let bottom_right = viewport.flow_to_screen(Point {
            x: bounds.x + bounds.width,
            y: bounds.y + bounds.height,
        });

        assert_point_close(
            top_left,
            Point {
                x: 800.0 * padding,
                y: 600.0 * padding,
            },
            "the fitted left and top edges must start at the padding margin",
        );
        assert_point_close(
            bottom_right,
            Point {
                x: width - width * padding,
                y: height - height * padding,
            },
            "the fitted right and bottom edges must end at the padding margin",
        );
    }

    #[test]
    fn get_viewport_for_bounds_clamps_zoom() {
        let limits = ZoomRange::try_new(0.5, 2.0).expect("valid zoom range for the clamp tests");

        let huge = get_viewport_for_bounds(
            Rect {
                x: 0.0,
                y: 0.0,
                width: 10_000.0,
                height: 10_000.0,
            },
            800.0,
            600.0,
            &limits,
            DEFAULT_FIT_PADDING,
        )
        .expect("huge but valid bounds must produce a viewport");
        assert_scalar_close(
            huge.zoom,
            limits.min_zoom(),
            "a huge bounds must clamp to min zoom",
        );

        let tiny = get_viewport_for_bounds(
            Rect {
                x: 0.0,
                y: 0.0,
                width: 10.0,
                height: 10.0,
            },
            800.0,
            600.0,
            &limits,
            DEFAULT_FIT_PADDING,
        )
        .expect("tiny but valid bounds must produce a viewport");
        assert_scalar_close(
            tiny.zoom,
            limits.max_zoom(),
            "tiny bounds must clamp to max zoom",
        );
    }

    #[test]
    fn get_viewport_for_bounds_rejects_degenerate_input() {
        let limits =
            ZoomRange::try_new(0.5, 2.0).expect("valid zoom range for the rejection tests");
        let bounds = Rect {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
        };

        let empty = Rect {
            width: 0.0,
            ..bounds
        };
        assert!(
            get_viewport_for_bounds(empty, 800.0, 600.0, &limits, DEFAULT_FIT_PADDING).is_none(),
            "empty bounds with width {empty:?} must be rejected",
        );
        assert!(
            get_viewport_for_bounds(
                Rect {
                    width: f64::NAN,
                    ..bounds
                },
                800.0,
                600.0,
                &limits,
                DEFAULT_FIT_PADDING,
            )
            .is_none(),
            "NaN bounds width must be rejected",
        );
        assert!(
            get_viewport_for_bounds(
                Rect {
                    height: -50.0,
                    ..bounds
                },
                800.0,
                600.0,
                &limits,
                DEFAULT_FIT_PADDING,
            )
            .is_none(),
            "negative bounds height must be rejected",
        );
        assert!(
            get_viewport_for_bounds(bounds, 0.0, 600.0, &limits, DEFAULT_FIT_PADDING).is_none(),
            "a non-positive view width must be rejected",
        );
        assert!(
            get_viewport_for_bounds(bounds, 800.0, -1.0, &limits, DEFAULT_FIT_PADDING).is_none(),
            "a non-positive view height must be rejected",
        );
        assert!(
            get_viewport_for_bounds(bounds, f64::NAN, 600.0, &limits, DEFAULT_FIT_PADDING)
                .is_none(),
            "NaN view width must be rejected",
        );
        assert!(
            get_viewport_for_bounds(bounds, f64::INFINITY, 600.0, &limits, DEFAULT_FIT_PADDING,)
                .is_none(),
            "an infinite view width must be rejected",
        );
        assert!(
            get_viewport_for_bounds(bounds, 800.0, 600.0, &limits, 0.5).is_none(),
            "padding of 0.5 leaves no view area and must be rejected",
        );
        assert!(
            get_viewport_for_bounds(bounds, 800.0, 600.0, &limits, -0.1).is_none(),
            "negative padding must be rejected",
        );
        assert!(
            get_viewport_for_bounds(bounds, 800.0, 600.0, &limits, f64::NAN).is_none(),
            "NaN padding must be rejected",
        );
    }

    #[test]
    fn get_viewport_for_bounds_rejects_non_finite_origin() {
        let limits =
            ZoomRange::try_new(0.5, 2.0).expect("valid zoom range for the rejection tests");
        let bounds = Rect {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
        };

        let negative = Rect {
            x: -250.0,
            y: -75.0,
            ..bounds
        };
        assert!(
            get_viewport_for_bounds(negative, 800.0, 600.0, &limits, DEFAULT_FIT_PADDING).is_some(),
            "a finite negative origin is a valid rect and must still fit",
        );

        for origin in [
            Rect {
                x: f64::NAN,
                ..bounds
            },
            Rect {
                x: f64::INFINITY,
                ..bounds
            },
            Rect {
                x: f64::NEG_INFINITY,
                ..bounds
            },
            Rect {
                y: f64::NAN,
                ..bounds
            },
            Rect {
                y: f64::INFINITY,
                ..bounds
            },
            Rect {
                y: f64::NEG_INFINITY,
                ..bounds
            },
        ] {
            assert!(
                get_viewport_for_bounds(origin, 800.0, 600.0, &limits, DEFAULT_FIT_PADDING)
                    .is_none(),
                "non-finite origin {origin:?} must be rejected",
            );
        }
    }
}
