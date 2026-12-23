//! Pure viewport math for the flow canvas.
//!
//! The math here is pure and uses only the standard library; the plain
//! value types (`Point`, `Rect`, `Viewport`) additionally derive their
//! NSH bridge conversions via `JsObject`.
//!
//! Bridge note: the derived `from_js` converters report NSH's canonical
//! errors — a missing or null field yields `` `x` is missing `` and a
//! wrong-typed field yields `` `x`: expected a number, … ``. The accepted
//! value shapes and the objects `to_js` writes are unchanged.
//!
//! Coordinates follow `screen = viewport_offset + zoom * flow`: flow coordinates
//! describe graph space, and screen coordinates describe view space in points.

use nsh_core::element::JsObject;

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

/// The reference implementation's default snap grid, in flow points.
pub(crate) const DEFAULT_SNAP_GRID: Point = Point { x: 15.0, y: 15.0 };

/// One zoom-in step's factor; zoom-out divides by it.
pub(crate) const ZOOM_STEP: f64 = 1.2;

// The `JsObject` derive copies literal-string doc comments into the
// generated TypeScript declaration, which for these types must stay
// doc-free to keep the emitted `.d.ts` byte-identical; a `concat!` doc
// still renders in rustdoc but is invisible to the derive's collector.
#[doc = concat!("A point in flow or screen coordinates (interpretation is per call site).")]
#[derive(Debug, Clone, Copy, PartialEq, Default, JsObject)]
pub struct Point {
    /// Horizontal coordinate in the chosen space.
    pub x: f64,

    /// Vertical coordinate in the chosen space.
    pub y: f64,
}

impl Point {
    /// The Euclidean distance between this point and `other`.
    #[must_use]
    pub fn distance(self, other: Point) -> f64 {
        self.distance_squared(other).sqrt()
    }

    /// The squared Euclidean distance between this point and `other`.
    #[must_use]
    pub fn distance_squared(self, other: Point) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;

        dx * dx + dy * dy
    }
}

/// Which side of a node a handle is attached to.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FlowPosition {
    /// A handle on the left edge of the node, pointing in the negative x direction.
    Left,

    /// A handle on the right edge of the node, pointing in the positive x direction.
    Right,

    /// A handle on the top edge of the node, pointing in the negative y direction.
    Top,

    /// A handle on the bottom edge of the node, pointing in the positive y direction.
    Bottom,
}

#[doc = concat!("The canvas viewport: translation in screen points plus zoom scale.")]
#[derive(Debug, Clone, Copy, PartialEq, JsObject)]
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

#[doc = concat!("An axis-aligned rectangle used for node/graph bounds, in flow coordinates.")]
#[derive(Debug, Clone, Copy, PartialEq, Default, JsObject)]
pub struct Rect {
    /// Horizontal coordinate of the rectangle's left edge.
    pub x: f64,

    /// Vertical coordinate of the rectangle's top edge.
    pub y: f64,

    /// Extent of the rectangle along the x axis.
    pub width: f64,

    /// Extent of the rectangle along the y axis.
    pub height: f64,
}

impl Rect {
    /// The smallest normalized rectangle containing both `self` and `other`.
    ///
    /// Each rectangle is first normalized by its corner points, so an input
    /// with a negative width or height is treated by its corners. The width
    /// and height of the result are non-negative.
    #[must_use]
    pub fn union(self, other: Rect) -> Rect {
        let this = Self::from_points(
            Point {
                x: self.x,
                y: self.y,
            },
            Point {
                x: self.x + self.width,
                y: self.y + self.height,
            },
        );
        let that = Self::from_points(
            Point {
                x: other.x,
                y: other.y,
            },
            Point {
                x: other.x + other.width,
                y: other.y + other.height,
            },
        );

        let x = this.x.min(that.x);
        let y = this.y.min(that.y);
        let right = (this.x + this.width).max(that.x + that.width);
        let bottom = (this.y + this.height).max(that.y + that.height);

        Self {
            x,
            y,
            width: right - x,
            height: bottom - y,
        }
    }

    /// The normalized rectangle spanning the points `a` and `b`.
    ///
    /// The origin is the component-wise minimum of the two points, and the
    /// width and height are the absolute differences between them, so the
    /// result does not depend on the drag direction.
    #[must_use]
    pub fn from_points(a: Point, b: Point) -> Rect {
        Self {
            x: a.x.min(b.x),
            y: a.y.min(b.y),
            width: (a.x - b.x).abs(),
            height: (a.y - b.y).abs(),
        }
    }

    /// Whether `point` lies inside this rectangle, edges included.
    #[must_use]
    pub fn contains_point(self, point: Point) -> bool {
        point.x >= self.x
            && point.x <= self.x + self.width
            && point.y >= self.y
            && point.y <= self.y + self.height
    }

    /// The center point of this rectangle.
    #[must_use]
    pub fn center(self) -> Point {
        Point {
            x: self.x + self.width / 2.0,
            y: self.y + self.height / 2.0,
        }
    }

    /// Whether every field of this rectangle is finite.
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.width.is_finite()
            && self.height.is_finite()
    }

    /// The midpoint of the side named by `side`.
    #[must_use]
    pub fn side_midpoint(self, side: FlowPosition) -> Point {
        match side {
            FlowPosition::Left => Point {
                x: self.x,
                y: self.y + self.height / 2.0,
            },
            FlowPosition::Right => Point {
                x: self.x + self.width,
                y: self.y + self.height / 2.0,
            },
            FlowPosition::Top => Point {
                x: self.x + self.width / 2.0,
                y: self.y,
            },
            FlowPosition::Bottom => Point {
                x: self.x + self.width / 2.0,
                y: self.y + self.height,
            },
        }
    }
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
pub(crate) fn is_positive_finite(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

/// A zoom a computation may divide by: the zoom when it is finite and
/// positive, else `fallback`, which is used as-is.
#[must_use]
pub(crate) fn usable_zoom(zoom: f64, fallback: f64) -> f64 {
    if is_positive_finite(zoom) {
        zoom
    } else {
        fallback
    }
}

/// Clamps `value` by `min` first and then by `max`.
///
/// The reference implementation clamps in that order, so a reversed range
/// settles at `max`.
#[must_use]
pub(crate) fn clamp_axis(value: f64, min: f64, max: f64) -> f64 {
    value.max(min).min(max)
}

/// Snaps `value` to the nearest multiple of a positive `step`.
///
/// A non-positive or non-finite step returns the value unchanged.
#[must_use]
pub(crate) fn snap_to(value: f64, step: f64) -> f64 {
    if is_positive_finite(step) {
        step * (value / step).round()
    } else {
        value
    }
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

    #[test]
    fn point_distance_and_distance_squared_agree() {
        let cases = [
            (Point { x: 0.0, y: 0.0 }, Point { x: 3.0, y: 4.0 }, 5.0),
            (Point { x: -1.0, y: -1.0 }, Point { x: 2.0, y: 3.0 }, 5.0),
            (Point { x: 7.5, y: -2.5 }, Point { x: 7.5, y: -2.5 }, 0.0),
        ];

        for (a, b, want) in cases {
            assert_scalar_close(
                a.distance_squared(b),
                want * want,
                &format!(
                    "the squared distance between {a:?} and {b:?} must be the square of the distance"
                ),
            );
            assert_scalar_close(
                a.distance(b),
                want,
                &format!("the distance between {a:?} and {b:?} must be {want}"),
            );
            assert_scalar_close(
                a.distance(b),
                a.distance_squared(b).sqrt(),
                &format!(
                    "the distance between {a:?} and {b:?} must be the square root of the squared distance"
                ),
            );
            assert_scalar_close(
                b.distance(a),
                want,
                &format!("the distance must not depend on the argument order for {a:?} and {b:?}"),
            );
        }
    }

    #[test]
    fn rect_union_normalizes_negative_size_input() {
        // Corners (10, 20) and (4, 12): normalized to x = 4, y = 12,
        // width = 6, height = 8.
        let negative = Rect {
            x: 10.0,
            y: 20.0,
            width: -6.0,
            height: -8.0,
        };
        let other = Rect {
            x: 0.0,
            y: 0.0,
            width: 5.0,
            height: 5.0,
        };
        let want = Rect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 20.0,
        };

        assert_eq!(
            negative.union(other),
            want,
            "a negative-size input must be normalized by its corners before unioning; got {:?}",
            negative.union(other),
        );
        assert_eq!(
            other.union(negative),
            want,
            "the union must not depend on the argument order; got {:?}",
            other.union(negative),
        );
        assert!(
            negative.union(other).width >= 0.0 && negative.union(other).height >= 0.0,
            "the union's width and height must be non-negative",
        );
    }

    #[test]
    fn rect_from_points_spans_both_drag_directions() {
        let a = Point { x: 30.0, y: 10.0 };
        let b = Point { x: 10.0, y: 40.0 };
        let want = Rect {
            x: 10.0,
            y: 10.0,
            width: 20.0,
            height: 30.0,
        };

        assert_eq!(
            Rect::from_points(a, b),
            want,
            "from_points must span both points; got {:?}",
            Rect::from_points(a, b),
        );
        assert_eq!(
            Rect::from_points(b, a),
            want,
            "from_points must not depend on the drag direction; got {:?}",
            Rect::from_points(b, a),
        );
    }

    #[test]
    fn rect_side_midpoint_for_each_side() {
        let rect = Rect {
            x: 10.0,
            y: 20.0,
            width: 40.0,
            height: 20.0,
        };

        let cases = [
            (FlowPosition::Left, Point { x: 10.0, y: 30.0 }),
            (FlowPosition::Right, Point { x: 50.0, y: 30.0 }),
            (FlowPosition::Top, Point { x: 30.0, y: 20.0 }),
            (FlowPosition::Bottom, Point { x: 30.0, y: 40.0 }),
        ];

        for (side, want) in cases {
            assert_point_close(
                rect.side_midpoint(side),
                want,
                &format!("the {side:?} side midpoint must be {want:?}"),
            );
        }
    }

    #[test]
    fn rect_contains_point_includes_the_edges() {
        let rect = Rect {
            x: 10.0,
            y: 20.0,
            width: 40.0,
            height: 20.0,
        };

        for point in [
            Point { x: 10.0, y: 20.0 },
            Point { x: 50.0, y: 40.0 },
            Point { x: 30.0, y: 30.0 },
        ] {
            assert!(
                rect.contains_point(point),
                "point {point:?} on or inside the rect must be contained",
            );
        }

        for point in [
            Point { x: 9.0, y: 30.0 },
            Point { x: 51.0, y: 30.0 },
            Point { x: 30.0, y: 19.0 },
            Point { x: 30.0, y: 41.0 },
        ] {
            assert!(
                !rect.contains_point(point),
                "point {point:?} outside the rect must not be contained",
            );
        }
    }

    #[test]
    fn rect_center_and_is_finite() {
        let rect = Rect {
            x: 10.0,
            y: 20.0,
            width: 40.0,
            height: 20.0,
        };

        assert_point_close(
            rect.center(),
            Point { x: 30.0, y: 30.0 },
            "the center must sit halfway across both extents",
        );
        assert!(rect.is_finite(), "an ordinary rect is finite");

        let nan_rect = Rect {
            width: f64::NAN,
            ..rect
        };
        assert!(
            !nan_rect.is_finite(),
            "a NaN width makes the rect non-finite"
        );

        let infinite_rect = Rect {
            y: f64::INFINITY,
            ..rect
        };
        assert!(
            !infinite_rect.is_finite(),
            "an infinite y makes the rect non-finite",
        );
    }

    #[test]
    fn usable_zoom_falls_back_unless_finite_and_positive() {
        assert_eq!(usable_zoom(1.5, 1.0), 1.5);
        assert_eq!(usable_zoom(0.0, 1.0), 1.0);
        assert_eq!(usable_zoom(-2.0, 1.0), 1.0);
        assert_eq!(usable_zoom(f64::NAN, 1.0), 1.0);
        assert_eq!(usable_zoom(f64::INFINITY, 1.0), 1.0);
        assert_eq!(usable_zoom(f64::NAN, 0.5), 0.5);
    }

    #[test]
    fn snap_to_handles_positive_non_positive_and_non_finite_steps() {
        assert_scalar_close(
            snap_to(37.0, 15.0),
            30.0,
            "a value must snap down to the nearest lower multiple of the step",
        );
        assert_scalar_close(
            snap_to(38.0, 15.0),
            45.0,
            "a value must snap up to the nearest upper multiple of the step",
        );
        assert_scalar_close(
            snap_to(-37.0, 15.0),
            -30.0,
            "negative values must snap to the nearest multiple of the step",
        );
        assert_scalar_close(
            snap_to(37.0, 0.0),
            37.0,
            "a zero step must return the value unchanged",
        );
        assert_scalar_close(
            snap_to(37.0, -15.0),
            37.0,
            "a negative step must return the value unchanged",
        );
        assert_scalar_close(
            snap_to(37.0, f64::INFINITY),
            37.0,
            "an infinite step must return the value unchanged",
        );
        assert_scalar_close(
            snap_to(37.0, f64::NAN),
            37.0,
            "a NaN step must return the value unchanged",
        );
    }

    #[test]
    fn clamp_axis_reversed_range_settles_at_max() {
        for value in [-100.0, 5.0, 100.0] {
            assert_scalar_close(
                clamp_axis(value, 10.0, 0.0),
                0.0,
                &format!("a reversed range must settle at max for the value {value}"),
            );
        }

        assert_scalar_close(
            clamp_axis(5.0, 0.0, 10.0),
            5.0,
            "an in-range value must be unchanged",
        );
        assert_scalar_close(
            clamp_axis(-1.0, 0.0, 10.0),
            0.0,
            "a value below the range must clamp to min",
        );
        assert_scalar_close(
            clamp_axis(11.0, 0.0, 10.0),
            10.0,
            "a value above the range must clamp to max",
        );
    }
}
