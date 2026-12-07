//! Pure viewport math for the flow canvas.
//!
//! This module has no NSH dependencies and uses only the standard library.
//! Coordinates follow `screen = viewport_offset + zoom * flow`: flow coordinates
//! describe graph space, and screen coordinates describe view space in points.

use crate::core::elements::Size;

/// Default minimum zoom, matching the upstream flow library default.
///
/// The reference default is `0.5`; [`ZoomRange::default`] uses it as the lower
/// bound of the inclusive range used by every viewport operation here.
pub const DEFAULT_MIN_ZOOM: f64 = 0.5;

/// Default maximum zoom, matching the upstream flow library default.
///
/// The reference default is `2.0`; [`ZoomRange::default`] uses it as the upper
/// bound of the inclusive range used by every viewport operation here.
pub const DEFAULT_MAX_ZOOM: f64 = 2.0;

/// Default fit-view padding as a fraction of the view size on each side.
///
/// The reference default is five percent per side, leaving ninety percent of
/// the view for the fitted bounds; see [`get_viewport_for_bounds`].
pub const DEFAULT_FIT_PADDING: f64 = 0.05;

/// A point in flow or screen coordinates (interpretation is per call site).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    /// Horizontal coordinate in the chosen space.
    pub x: f64,

    /// Vertical coordinate in the chosen space.
    pub y: f64,
}

/// The canvas viewport: translation in screen points plus zoom scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    /// Horizontal translation in screen points.
    pub x: f64,

    /// Vertical translation in screen points.
    pub y: f64,

    /// Scale applied to flow coordinates before translation.
    pub zoom: f64,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
        }
    }
}

impl Viewport {
    /// Converts a flow point into screen coordinates.
    ///
    /// This applies `self.zoom` first and then adds the viewport translation.
    #[must_use = "the converted point is returned; the viewport is unchanged"]
    pub fn flow_to_screen(self, flow: Point) -> Point {
        Point {
            x: self.x + self.zoom * flow.x,
            y: self.y + self.zoom * flow.y,
        }
    }

    /// Converts a screen point into flow coordinates.
    ///
    /// `self.zoom` must be non-zero and finite; a zero zoom makes this
    /// division undefined, and an infinite zoom collapses every flow point.
    #[must_use = "the converted point is returned; the viewport is unchanged"]
    pub fn screen_to_flow(self, screen: Point) -> Point {
        Point {
            x: (screen.x - self.x) / self.zoom,
            y: (screen.y - self.y) / self.zoom,
        }
    }

    /// Zooms around a screen-space anchor, keeping the point under it fixed.
    ///
    /// The flow point beneath `anchor` stays at `anchor` after the change: the
    /// translation is adjusted by the ratio of the clamped zoom to `self.zoom`.
    /// `self.zoom` must be non-zero and finite so that ratio is well defined.
    #[must_use = "zooming returns a new viewport and leaves the original unchanged"]
    pub fn zoomed_around(self, anchor: Point, target_zoom: f64, limits: &ZoomRange) -> Self {
        let zoom = limits.clamp_zoom(target_zoom);
        let zoom_ratio = zoom / self.zoom;

        Self {
            x: anchor.x - (anchor.x - self.x) * zoom_ratio,
            y: anchor.y - (anchor.y - self.y) * zoom_ratio,
            zoom,
        }
    }

    /// Builds a viewport that places a flow point at the center of the view.
    ///
    /// `zoom` is clamped to `limits` first. `width` and `height` must be
    /// positive screen dimensions in points.
    #[must_use = "centering returns a new viewport; no existing one is modified"]
    pub fn centered_on(
        flow: Point,
        zoom: f64,
        width: f64,
        height: f64,
        limits: &ZoomRange,
    ) -> Self {
        let zoom = limits.clamp_zoom(zoom);

        Self {
            x: width / 2.0 - zoom * flow.x,
            y: height / 2.0 - zoom * flow.y,
            zoom,
        }
    }
}

/// An axis-aligned rectangle used for node/graph bounds, in flow coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    /// Flow-space x coordinate of the rectangle's left edge.
    pub x: f64,

    /// Flow-space y coordinate of the rectangle's top edge.
    pub y: f64,

    /// Extent of the rectangle along the flow x axis.
    pub width: f64,

    /// Extent of the rectangle along the flow y axis.
    pub height: f64,
}

/// An inclusive zoom range with validated bounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZoomRange {
    min_zoom: f64,
    max_zoom: f64,
}

impl Default for ZoomRange {
    fn default() -> Self {
        Self {
            min_zoom: DEFAULT_MIN_ZOOM,
            max_zoom: DEFAULT_MAX_ZOOM,
        }
    }
}

impl ZoomRange {
    /// Creates an inclusive zoom range from two validated bounds.
    ///
    /// Returns `None` when either bound is not finite, `min_zoom` is not
    /// strictly positive, or `min_zoom` is greater than `max_zoom`.
    pub fn try_new(min_zoom: f64, max_zoom: f64) -> Option<Self> {
        if !min_zoom.is_finite() || !max_zoom.is_finite() {
            return None;
        }

        if min_zoom <= 0.0 || min_zoom > max_zoom {
            return None;
        }

        Some(Self { min_zoom, max_zoom })
    }

    /// Returns the smallest zoom allowed by this range.
    pub fn min_zoom(&self) -> f64 {
        self.min_zoom
    }

    /// Returns the largest zoom allowed by this range.
    pub fn max_zoom(&self) -> f64 {
        self.max_zoom
    }

    /// Clamps a zoom value into the inclusive range.
    #[must_use = "the clamped value is returned; the range is unchanged"]
    pub fn clamp_zoom(&self, zoom: f64) -> f64 {
        zoom.clamp(self.min_zoom, self.max_zoom)
    }

    /// Reports whether a zoom value lies inside the inclusive range.
    #[must_use = "the answer to the query is the return value"]
    pub fn contains_zoom(&self, zoom: f64) -> bool {
        zoom >= self.min_zoom && zoom <= self.max_zoom
    }
}

/// Reports whether a value is a usable dimension: finite and positive.
fn is_positive_finite(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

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
/// with an infinite translation. When any condition fails there is no
/// meaningful fitted viewport and the function returns `None`.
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

    // Range::contains checks `0.0 <= padding && padding < 0.5`, so it also rejects NaN.
    if !(0.0..0.5).contains(&padding) {
        return None;
    }

    let inner_width = width * (1.0 - 2.0 * padding);
    let inner_height = height * (1.0 - 2.0 * padding);

    let fitted_zoom = f64::min(inner_width / bounds.width, inner_height / bounds.height);
    let zoom = limits.clamp_zoom(fitted_zoom);

    let center = Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    };

    Some(Viewport::centered_on(center, zoom, width, height, limits))
}

/// The distance from a canvas edge where auto-panning starts, in screen
/// points (the reference's `distance`).
pub const AUTO_PAN_DISTANCE: f64 = 40.0;

/// The default auto-pan speed in screen points per frame (the reference's
/// `speed`), about 900 pt/s at 60 frames a second.
pub const DEFAULT_AUTO_PAN_SPEED: f64 = 15.0;

/// The screen-space pan movement a pointer at `point` asks for, in screen
/// points per frame.
///
/// `point` is the pointer in canvas-local screen points and the canvas is
/// `width` by `height`. Inside [`AUTO_PAN_DISTANCE`] of an edge the velocity
/// ramps from `1 / distance` to 1 and is scaled by `speed`, the reference's
/// law; the result points away from the nearest edge (positive x pans the
/// content right, which means the pointer is near the left edge).
#[must_use]
pub fn auto_pan_movement(point: Point, width: f64, height: f64, speed: f64) -> Point {
    let distance = AUTO_PAN_DISTANCE;

    if !point.x.is_finite() || !point.y.is_finite() || !speed.is_finite() {
        return Point::default();
    }

    if !is_positive_finite(width) || !is_positive_finite(height) {
        return Point::default();
    }

    Point {
        x: auto_pan_velocity(point.x, distance, width - distance) * speed,
        y: auto_pan_velocity(point.y, distance, height - distance) * speed,
    }
}

/// The velocity of one axis: positive near the low edge, negative near the
/// high edge, zero between the bands, and full speed outside the canvas.
///
/// The reference clamps the distance from the edge into `1..=distance` and
/// divides by `distance`, so the closest point moves at full `speed`.
fn auto_pan_velocity(value: f64, min: f64, max: f64) -> f64 {
    if value < min {
        clamp_number((min - value).clamp(1.0, min), min) / min
    } else if value > max {
        -clamp_number((value - max).clamp(1.0, min), min) / min
    } else {
        0.0
    }
}

/// `value` clamped to at most `limit`, and to zero for a non-positive
/// distance.
fn clamp_number(value: f64, limit: f64) -> f64 {
    if limit <= 0.0 {
        return 0.0;
    }

    value.min(limit)
}

/// Keeps `viewport` inside `translate_extent` (flow coordinates), the way
/// d3-zoom's default constrain does: the visible view cannot leave the
/// extents.
///
/// `view_size` is the canvas size in screen points. A missing extent, a view
/// that is not positive, a zoom that is not positive and finite, or a
/// non-finite viewport or extent leaves `viewport` unchanged.
///
/// When the visible view is narrower than the extent, it is centered inside
/// it; otherwise it is clamped against the nearest edge. The zoom is never
/// changed.
#[must_use]
#[expect(
    clippy::manual_midpoint,
    reason = "the reference computes (a + b) / 2; f64::midpoint can round differently"
)]
pub fn constrain_viewport(
    viewport: Viewport,
    view_size: Size,
    translate_extent: Option<Rect>,
) -> Viewport {
    let Some(extent) = translate_extent else {
        return viewport;
    };

    if !is_positive_finite(view_size.width) || !is_positive_finite(view_size.height) {
        return viewport;
    }

    if !viewport.x.is_finite() || !viewport.y.is_finite() {
        return viewport;
    }

    if !is_positive_finite(viewport.zoom) {
        return viewport;
    }

    if ![extent.x, extent.y, extent.width, extent.height]
        .iter()
        .all(|value| value.is_finite())
    {
        return viewport;
    }

    let zoom = viewport.zoom;

    // The translation each axis must add so the visible flow rectangle stays
    // inside the extent; `dx1 > dx0` means the view is narrower than the
    // extent, so the two edges can meet in the middle.
    let dx0 = (0.0 - viewport.x) / zoom - extent.x;
    let dx1 = (view_size.width - viewport.x) / zoom - (extent.x + extent.width);
    let dy0 = (0.0 - viewport.y) / zoom - extent.y;
    let dy1 = (view_size.height - viewport.y) / zoom - (extent.y + extent.height);

    let tx = if dx1 > dx0 {
        (dx0 + dx1) / 2.0
    } else {
        clamp_translation(dx0, dx1)
    };
    let ty = if dy1 > dy0 {
        (dy0 + dy1) / 2.0
    } else {
        clamp_translation(dy0, dy1)
    };

    Viewport {
        x: viewport.x + tx * zoom,
        y: viewport.y + ty * zoom,
        zoom,
    }
}

/// d3-zoom's `Math.min(0, low) || Math.max(0, high)`: the low bound unless it
/// is zero (or would be, as `-0` is), in which case the high bound.
fn clamp_translation(low: f64, high: f64) -> f64 {
    let low = 0.0_f64.min(low);

    if low == 0.0 { 0.0_f64.max(high) } else { low }
}

#[cfg(test)]
mod tests {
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

    fn assert_scalar_close(got: f64, want: f64, context: &str) {
        assert!(
            (got - want).abs() < 1e-9,
            "{context}: got {got}, want {want}",
        );
    }

    fn assert_point_close(got: Point, want: Point, context: &str) {
        assert!(
            (got.x - want.x).abs() < 1e-9 && (got.y - want.y).abs() < 1e-9,
            "{context}: got ({}, {}), want ({}, {})",
            got.x,
            got.y,
            want.x,
            want.y,
        );
    }

    #[test]
    fn zoomed_around_keeps_anchor_fixed() {
        let limits = ZoomRange::try_new(0.5, 2.0).expect("valid zoom range for the anchor tests");

        let cases = [
            (
                Viewport {
                    x: 40.0,
                    y: -10.0,
                    zoom: 1.0,
                },
                Point { x: 120.0, y: 90.0 },
                1.75,
            ),
            (
                Viewport {
                    x: -25.0,
                    y: 60.0,
                    zoom: 1.7,
                },
                Point { x: 310.0, y: 220.0 },
                0.75,
            ),
            (
                Viewport {
                    x: 0.0,
                    y: 0.0,
                    zoom: 0.5,
                },
                Point { x: 400.0, y: 300.0 },
                2.0,
            ),
        ];

        for (viewport, anchor, target_zoom) in cases {
            let before = viewport.screen_to_flow(anchor);
            let after = viewport.zoomed_around(anchor, target_zoom, &limits);

            assert_point_close(
                after.screen_to_flow(anchor),
                before,
                "the flow point under the anchor must not move while zooming",
            );
        }
    }

    #[test]
    fn zoomed_around_clamps_to_range() {
        let limits = ZoomRange::try_new(0.5, 2.0).expect("valid zoom range for the clamp tests");
        let viewport = Viewport {
            x: 40.0,
            y: -10.0,
            zoom: 1.0,
        };
        let anchor = Point { x: 250.0, y: 150.0 };
        let before = viewport.screen_to_flow(anchor);

        let zoomed_in = viewport.zoomed_around(anchor, 10.0, &limits);
        assert_scalar_close(
            zoomed_in.zoom,
            2.0,
            "zoom above the range must clamp to max",
        );
        assert_point_close(
            zoomed_in.screen_to_flow(anchor),
            before,
            "the anchor must stay fixed at the maximum zoom",
        );

        let zoomed_out = viewport.zoomed_around(anchor, 0.01, &limits);
        assert_scalar_close(
            zoomed_out.zoom,
            0.5,
            "zoom below the range must clamp to min",
        );
        assert_point_close(
            zoomed_out.screen_to_flow(anchor),
            before,
            "the anchor must stay fixed at the minimum zoom",
        );
    }

    #[test]
    fn flow_screen_round_trip() {
        let viewports = [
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
        ];
        let flow = Point {
            x: 123.5,
            y: -47.25,
        };
        let screen = Point { x: 305.75, y: 88.5 };

        for viewport in viewports {
            assert_point_close(
                viewport.screen_to_flow(viewport.flow_to_screen(flow)),
                flow,
                "flow -> screen -> flow must return the original flow point",
            );
            assert_point_close(
                viewport.flow_to_screen(viewport.screen_to_flow(screen)),
                screen,
                "screen -> flow -> screen must return the original screen point",
            );
        }
    }

    #[test]
    fn pan_shifts_screen_by_translation() {
        let before = Viewport {
            x: 40.0,
            y: -10.0,
            zoom: 1.7,
        };
        let after = Viewport {
            x: 40.0 + 13.0,
            y: -10.0 + 5.0,
            zoom: 1.7,
        };
        let flow = Point { x: 10.0, y: 20.0 };

        let before_screen = before.flow_to_screen(flow);
        let after_screen = after.flow_to_screen(flow);

        assert_eq!(
            after_screen,
            Point {
                x: before_screen.x + 13.0,
                y: before_screen.y + 5.0,
            },
            "a pure translation of ({}, {}) must shift the projected endpoint exactly; got {:?}",
            13.0,
            5.0,
            after_screen,
        );
    }

    #[test]
    fn zoom_sequence_keeps_endpoint_under_pointer() {
        let limits = ZoomRange::try_new(0.5, 2.0).expect("valid zoom range for the chain test");
        let viewport = Viewport {
            x: 30.0,
            y: 15.0,
            zoom: 1.0,
        };
        let anchor = Point { x: 250.0, y: 180.0 };
        let target_zoom = 1.8;

        let after_first = viewport.zoomed_around(anchor, 1.5, &limits);
        let after_second = after_first.zoomed_around(anchor, target_zoom, &limits);
        let single_shot = viewport.zoomed_around(anchor, target_zoom, &limits);

        assert_scalar_close(
            after_second.zoom,
            limits.clamp_zoom(target_zoom),
            "two chained zooms must end at the clamped target zoom",
        );
        assert_point_close(
            after_second.screen_to_flow(anchor),
            single_shot.screen_to_flow(anchor),
            "the endpoint under the pointer must match a single zoom to the final zoom",
        );
        assert_point_close(
            Point {
                x: after_second.x,
                y: after_second.y,
            },
            Point {
                x: single_shot.x,
                y: single_shot.y,
            },
            "chained and single-shot zoom offsets must agree",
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
    fn centered_on_places_flow_point_at_view_center() {
        let limits = ZoomRange::try_new(0.5, 2.0).expect("valid zoom range for the center test");
        let flow = Point { x: 250.0, y: 100.0 };

        let viewport = Viewport::centered_on(flow, 1.25, 800.0, 600.0, &limits);

        assert_scalar_close(viewport.zoom, 1.25, "an in-range zoom must not be clamped");
        assert_point_close(
            viewport.flow_to_screen(flow),
            Point { x: 400.0, y: 300.0 },
            "the supplied flow point must land at the center of the view",
        );
    }

    #[test]
    fn zoom_range_try_new_validates_bounds() {
        let valid = ZoomRange::try_new(0.5, 2.0);
        assert!(
            valid.is_some(),
            "a positive ascending range must be accepted"
        );
        assert!(
            ZoomRange::try_new(1.0, 1.0).is_some(),
            "equal bounds describe a single allowed zoom and must be accepted",
        );
        assert_eq!(
            valid,
            Some(ZoomRange::default()),
            "the default range must match the reference bounds of 0.5 and 2.0",
        );

        assert!(
            ZoomRange::try_new(2.0, 0.5).is_none(),
            "a descending range must be rejected",
        );
        assert!(
            ZoomRange::try_new(0.0, 2.0).is_none(),
            "a zero minimum zoom must be rejected",
        );
        assert!(
            ZoomRange::try_new(f64::NAN, 2.0).is_none(),
            "a NaN minimum zoom must be rejected",
        );
        assert!(
            ZoomRange::try_new(0.5, f64::INFINITY).is_none(),
            "an infinite maximum zoom must be rejected",
        );
    }

    #[test]
    fn clamp_zoom_and_contains_agree() {
        let limits = ZoomRange::try_new(0.5, 2.0).expect("valid zoom range for the clamp test");

        let below = limits.clamp_zoom(0.25);
        assert_scalar_close(below, 0.5, "values below the range must clamp to min");
        assert!(
            !limits.contains_zoom(below - 0.01),
            "0.49 must be outside the range"
        );

        for zoom in [0.5, 1.0, 2.0] {
            assert_scalar_close(
                limits.clamp_zoom(zoom),
                zoom,
                "in-range zoom must be unchanged",
            );
            assert!(
                limits.contains_zoom(zoom),
                "in-range zoom {zoom} must be contained"
            );
        }

        let above = limits.clamp_zoom(3.0);
        assert_scalar_close(above, 2.0, "values above the range must clamp to max");
        assert!(
            !limits.contains_zoom(2.01),
            "2.01 must be outside the range"
        );
    }

    #[test]
    fn default_viewport_is_identity_transform() {
        let viewport = Viewport::default();
        let flow = Point { x: 12.5, y: -3.25 };

        assert_scalar_close(
            viewport.zoom,
            1.0,
            "the identity viewport must have unit zoom",
        );
        assert_eq!(
            viewport.flow_to_screen(flow),
            flow,
            "the identity viewport must map {flow:?} to itself",
        );
    }

    /// The fixtures below were derived by running d3-zoom's default
    /// `constrain` on the same inputs.
    fn assert_viewport_close(got: Viewport, want: Viewport, context: &str) {
        assert!(
            (got.x - want.x).abs() < 1e-9
                && (got.y - want.y).abs() < 1e-9
                && (got.zoom - want.zoom).abs() < 1e-9,
            "{context}: got ({}, {}, {}), want ({}, {}, {})",
            got.x,
            got.y,
            got.zoom,
            want.x,
            want.y,
            want.zoom,
        );
    }

    fn view_size(width: f64, height: f64) -> Size {
        Size { width, height }
    }

    fn extent(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn auto_pan_movement_ramps_from_the_band_to_full_speed() {
        let speed = DEFAULT_AUTO_PAN_SPEED;
        let (width, height) = (800.0, 600.0);

        assert_eq!(
            auto_pan_movement(Point { x: 400.0, y: 300.0 }, width, height, speed),
            Point::default(),
            "the middle of the canvas does not pan",
        );

        assert_eq!(
            auto_pan_movement(Point { x: 0.0, y: 300.0 }, width, height, speed),
            Point { x: speed, y: 0.0 },
            "the left edge pans right at full speed",
        );

        assert_eq!(
            auto_pan_movement(Point { x: 20.0, y: 300.0 }, width, height, speed),
            Point {
                x: speed * 0.5,
                y: 0.0
            },
            "half the band gives half the speed",
        );

        assert_eq!(
            auto_pan_movement(Point { x: 40.0, y: 300.0 }, width, height, speed),
            Point::default(),
            "the band's inner edge does not pan",
        );

        assert_eq!(
            auto_pan_movement(Point { x: 800.0, y: 300.0 }, width, height, speed).x,
            -speed,
            "the right edge pans left at full speed",
        );

        let near_right = auto_pan_movement(Point { x: 761.0, y: 300.0 }, width, height, speed);
        assert!(
            (near_right.x + speed / AUTO_PAN_DISTANCE).abs() < 1e-6,
            "one point into the band is the slowest pan; got {}",
            near_right.x,
        );

        let beyond = auto_pan_movement(Point { x: -50.0, y: 900.0 }, width, height, speed);
        assert_eq!(
            beyond,
            Point {
                x: speed,
                y: -speed
            },
            "a pointer outside the canvas keeps full speed",
        );
    }

    #[test]
    fn auto_pan_movement_ignores_a_degenerate_canvas() {
        assert_eq!(
            auto_pan_movement(Point { x: 0.0, y: 0.0 }, 0.0, 600.0, 15.0),
            Point::default(),
            "a zero-width canvas does not pan",
        );
        assert_eq!(
            auto_pan_movement(
                Point {
                    x: f64::NAN,
                    y: 0.0
                },
                800.0,
                600.0,
                15.0
            ),
            Point::default(),
            "a non-finite pointer does not pan",
        );
    }

    #[test]
    fn constrain_viewport_leaves_an_inside_view_unchanged() {
        let viewport = Viewport {
            x: 100.0,
            y: 50.0,
            zoom: 1.0,
        };
        let got = constrain_viewport(
            viewport,
            view_size(800.0, 600.0),
            Some(extent(-200.0, -200.0, 1400.0, 1000.0)),
        );

        assert_viewport_close(got, viewport, "a view inside the extent must not move");
    }

    #[test]
    fn constrain_viewport_clamps_each_side_at_unit_zoom() {
        let te = extent(-200.0, -200.0, 1400.0, 1000.0);

        let past_left = constrain_viewport(
            Viewport {
                x: 500.0,
                y: 0.0,
                zoom: 1.0,
            },
            view_size(800.0, 600.0),
            Some(te),
        );
        assert_viewport_close(
            past_left,
            Viewport {
                x: 200.0,
                y: 0.0,
                zoom: 1.0,
            },
            "a view panned far past the left edge must clamp its left edge to the extent",
        );

        let past_right = constrain_viewport(
            Viewport {
                x: -1500.0,
                y: 0.0,
                zoom: 1.0,
            },
            view_size(800.0, 600.0),
            Some(te),
        );
        assert_viewport_close(
            past_right,
            Viewport {
                x: -400.0,
                y: 0.0,
                zoom: 1.0,
            },
            "a view panned far past the right edge must clamp its right edge to the extent",
        );

        let past_top = constrain_viewport(
            Viewport {
                x: 0.0,
                y: 500.0,
                zoom: 1.0,
            },
            view_size(800.0, 600.0),
            Some(te),
        );
        assert_viewport_close(
            past_top,
            Viewport {
                x: 0.0,
                y: 200.0,
                zoom: 1.0,
            },
            "a view panned far past the top edge must clamp its top edge to the extent",
        );

        let past_bottom = constrain_viewport(
            Viewport {
                x: 0.0,
                y: -1500.0,
                zoom: 1.0,
            },
            view_size(800.0, 600.0),
            Some(te),
        );
        assert_viewport_close(
            past_bottom,
            Viewport {
                x: 0.0,
                y: -200.0,
                zoom: 1.0,
            },
            "a view panned far past the bottom edge must clamp its bottom edge to the extent",
        );
    }

    #[test]
    fn constrain_viewport_clamps_at_zoom_two() {
        let got = constrain_viewport(
            Viewport {
                x: 1000.0,
                y: 800.0,
                zoom: 2.0,
            },
            view_size(800.0, 600.0),
            Some(extent(-200.0, -200.0, 1400.0, 1000.0)),
        );

        assert_viewport_close(
            got,
            Viewport {
                x: 400.0,
                y: 400.0,
                zoom: 2.0,
            },
            "the translation added must scale by the zoom",
        );
    }

    #[test]
    fn constrain_viewport_centers_an_extent_smaller_than_the_view() {
        let got = constrain_viewport(
            Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            },
            view_size(800.0, 600.0),
            Some(extent(100.0, 100.0, 200.0, 100.0)),
        );

        assert_viewport_close(
            got,
            Viewport {
                x: 200.0,
                y: 150.0,
                zoom: 1.0,
            },
            "an extent smaller than the view must be centered in it",
        );
    }

    #[test]
    fn constrain_viewport_returns_unchanged_without_a_usable_extent_or_view() {
        let viewport = Viewport {
            x: 5000.0,
            y: -5000.0,
            zoom: 1.5,
        };
        let te = Some(extent(-200.0, -200.0, 1400.0, 1000.0));

        assert_eq!(
            constrain_viewport(viewport, view_size(800.0, 600.0), None),
            viewport,
            "a missing extent must leave the viewport unchanged",
        );
        assert_eq!(
            constrain_viewport(viewport, view_size(0.0, 600.0), te),
            viewport,
            "a zero view width must leave the viewport unchanged",
        );
        assert_eq!(
            constrain_viewport(viewport, view_size(800.0, -1.0), te),
            viewport,
            "a negative view height must leave the viewport unchanged",
        );

        let nan_zoom = Viewport {
            x: 0.0,
            y: 0.0,
            zoom: f64::NAN,
        };
        let unchanged = constrain_viewport(nan_zoom, view_size(800.0, 600.0), te);
        assert!(
            unchanged.zoom.is_nan() && unchanged.x == 0.0 && unchanged.y == 0.0,
            "a NaN zoom must leave the viewport unchanged; got {unchanged:?}",
        );

        let nan_extent = Some(extent(f64::NAN, 0.0, 10.0, 10.0));
        assert_eq!(
            constrain_viewport(viewport, view_size(800.0, 600.0), nan_extent),
            viewport,
            "a NaN extent must leave the viewport unchanged",
        );
    }
}
