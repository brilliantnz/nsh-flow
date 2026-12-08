//! Pure viewport math for the flow canvas.
//!
//! This module has no NSH dependencies and uses only the standard library.
//! Coordinates follow `screen = viewport_offset + zoom * flow`: flow coordinates
//! describe graph space, and screen coordinates describe view space in points.

mod auto_pan;
mod constrain;
mod fit;

pub use auto_pan::*;
pub use constrain::*;
pub use fit::*;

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

/// The distance from a canvas edge where auto-panning starts, in screen
/// points (the reference's `distance`).
pub const AUTO_PAN_DISTANCE: f64 = 40.0;

/// The default auto-pan speed in screen points per frame (the reference's
/// `speed`), about 900 pt/s at 60 frames a second.
pub const DEFAULT_AUTO_PAN_SPEED: f64 = 15.0;

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn assert_scalar_close(got: f64, want: f64, context: &str) {
        assert!(
            (got - want).abs() < 1e-9,
            "{context}: got {got}, want {want}",
        );
    }

    pub(super) fn assert_point_close(got: Point, want: Point, context: &str) {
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
}
