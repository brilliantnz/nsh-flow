//! Node resize math: the box a gesture produces from its start, its control
//! position, and the pointer's flow-space delta.
//!
//! The rules are the reference implementation's `getDimensionsAfterResize`
//! without the parent and child extents: size limits, aspect ratio, and the
//! origin of a left or top control are the only restrictions. A test module
//! below pins every branch to values recorded from that implementation.

use crate::core::viewport::{Point, Rect};

/// The eight control positions around a node box.
///
/// A corner affects both axes; a side line affects one. A left or top
/// control moves the box's origin, a right or bottom one keeps it.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ResizePosition {
    /// The top-left corner.
    TopLeft,

    /// The top-right corner.
    TopRight,

    /// The bottom-left corner.
    BottomLeft,

    /// The bottom-right corner, the default of a handle control.
    #[default]
    BottomRight,

    /// The top edge's line.
    Top,

    /// The right edge's line.
    Right,

    /// The bottom edge's line.
    Bottom,

    /// The left edge's line.
    Left,
}

impl ResizePosition {
    /// Whether the control changes the width.
    #[must_use]
    pub const fn is_horizontal(self) -> bool {
        matches!(
            self,
            Self::TopLeft
                | Self::TopRight
                | Self::BottomLeft
                | Self::BottomRight
                | Self::Right
                | Self::Left
        )
    }

    /// Whether the control changes the height.
    #[must_use]
    pub const fn is_vertical(self) -> bool {
        matches!(
            self,
            Self::TopLeft
                | Self::TopRight
                | Self::BottomLeft
                | Self::BottomRight
                | Self::Top
                | Self::Bottom
        )
    }

    /// Whether the control moves the box's left edge.
    #[must_use]
    pub const fn affects_left(self) -> bool {
        matches!(self, Self::TopLeft | Self::BottomLeft | Self::Left)
    }

    /// Whether the control moves the box's top edge.
    #[must_use]
    pub const fn affects_top(self) -> bool {
        matches!(self, Self::TopLeft | Self::TopRight | Self::Top)
    }
}

/// The one axis a control may resize on.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeDirection {
    /// Width only; the height and the vertical origin stay.
    Horizontal,

    /// Height only; the width and the horizontal origin stay.
    Vertical,
}

/// The smallest size a resize may produce, in flow points.
pub const DEFAULT_MIN_SIZE: f64 = 10.0;

/// The size limits of a resize, in flow points.
///
/// Only [`ResizeLimits::new`] and [`ResizeLimits::resolve`] build one, so an
/// unusable number (negative, non-finite) never reaches the math: a negative
/// or non-finite minimum falls back to [`DEFAULT_MIN_SIZE`], a negative or
/// non-finite maximum means no limit, and a maximum below the minimum takes
/// the minimum.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResizeLimits {
    /// The smallest width, at least zero.
    min_width: f64,

    /// The smallest height, at least zero.
    min_height: f64,

    /// The largest width, or infinity.
    max_width: f64,

    /// The largest height, or infinity.
    max_height: f64,
}

impl Default for ResizeLimits {
    /// The reference's defaults: ten points on each side, no maximum.
    fn default() -> Self {
        Self {
            min_width: DEFAULT_MIN_SIZE,
            min_height: DEFAULT_MIN_SIZE,
            max_width: f64::INFINITY,
            max_height: f64::INFINITY,
        }
    }
}

impl ResizeLimits {
    /// The limits `min_width` × `min_height` to `max_width` × `max_height`,
    /// with unusable numbers resolved the way [`ResizeLimits::resolve`]
    /// resolves them.
    #[must_use]
    pub fn new(min_width: f64, min_height: f64, max_width: f64, max_height: f64) -> Self {
        Self::resolve(
            Some(min_width),
            Some(min_height),
            Some(max_width),
            Some(max_height),
        )
    }

    /// The limits an app asks for, with absent or unusable values replaced
    /// by the defaults.
    #[must_use]
    pub fn resolve(
        min_width: Option<f64>,
        min_height: Option<f64>,
        max_width: Option<f64>,
        max_height: Option<f64>,
    ) -> Self {
        let min_width = minimum(min_width);
        let min_height = minimum(min_height);

        Self {
            min_width,
            min_height,
            max_width: maximum(max_width, min_width),
            max_height: maximum(max_height, min_height),
        }
    }

    /// The smallest width.
    #[must_use]
    pub fn min_width(self) -> f64 {
        self.min_width
    }

    /// The smallest height.
    #[must_use]
    pub fn min_height(self) -> f64 {
        self.min_height
    }

    /// The largest width, or infinity.
    #[must_use]
    pub fn max_width(self) -> f64 {
        self.max_width
    }

    /// The largest height, or infinity.
    #[must_use]
    pub fn max_height(self) -> f64 {
        self.max_height
    }
}

/// A minimum: a negative or non-finite request keeps the default.
fn minimum(request: Option<f64>) -> f64 {
    match request {
        Some(value) if value.is_finite() && value >= 0.0 => value,
        _ => DEFAULT_MIN_SIZE,
    }
}

/// A maximum: a negative or non-finite request means no limit, and a maximum
/// below `min` takes the minimum.
fn maximum(request: Option<f64>, min: f64) -> f64 {
    match request {
        Some(value) if value.is_finite() && value >= 0.0 => value.max(min),
        _ => f64::INFINITY,
    }
}

/// The box `start` becomes when a control at `position` follows a pointer
/// that moved by `delta` flow points, plus the direction the pointer went.
///
/// Left and top controls move the origin; right and bottom ones keep it. The
/// limits clamp the size without moving the fixed edge. `keep_aspect` keeps
/// the start box's width-to-height ratio (a control on one axis also resizes
/// the other), and `direction` restricts the control to that axis, in which
/// case the ratio cannot be kept. A zero-size start box wastes no ratio and
/// is treated as having none.
///
/// The returned direction is `(x, y)`, each `-1`, `0` or `1`, telling which
/// way the pointer went after a left or top control's inverted motion is
/// corrected.
#[must_use]
pub fn resized_box(
    start: Rect,
    position: ResizePosition,
    delta: Point,
    limits: ResizeLimits,
    keep_aspect: bool,
    direction: Option<ResizeDirection>,
) -> (Rect, Point) {
    if !is_usable_rect(start) || !delta.x.is_finite() || !delta.y.is_finite() {
        return (start, Point::default());
    }

    let (mut horizontal, mut vertical, mut affects_x, mut affects_y) = (
        position.is_horizontal(),
        position.is_vertical(),
        position.affects_left(),
        position.affects_top(),
    );

    match direction {
        Some(ResizeDirection::Horizontal) => {
            vertical = false;
            affects_y = false;
        }
        Some(ResizeDirection::Vertical) => {
            horizontal = false;
            affects_x = false;
        }
        None => {}
    }

    let keep_aspect = keep_aspect && direction.is_none() && has_aspect(start);
    let aspect = start.width / start.height;

    // The reference floors the pointer's flow-space delta, not its size.
    let mut dist_x = if horizontal { delta.x.floor() } else { 0.0 };
    let mut dist_y = if vertical { delta.y.floor() } else { 0.0 };

    let new_width = start.width + if affects_x { -dist_x } else { dist_x };
    let new_height = start.height + if affects_y { -dist_y } else { dist_y };

    let mut clamp_x = size_clamp(new_width, limits.min_width(), limits.max_width());
    let mut clamp_y = size_clamp(new_height, limits.min_height(), limits.max_height());

    if keep_aspect {
        if horizontal {
            let height_clamp =
                size_clamp(new_width / aspect, limits.min_height(), limits.max_height()) * aspect;
            clamp_x = clamp_x.max(height_clamp);
        }

        if vertical {
            let width_clamp =
                size_clamp(new_height * aspect, limits.min_width(), limits.max_width()) / aspect;
            clamp_y = clamp_y.max(width_clamp);
        }
    }

    dist_y += if dist_y < 0.0 { clamp_y } else { -clamp_y };
    dist_x += if dist_x < 0.0 { clamp_x } else { -clamp_x };

    if keep_aspect {
        if horizontal && vertical {
            // The comparison uses the sizes before the clamps, as the
            // reference does: the axis the box is proportionally ahead on
            // drives the other one.
            if new_width > new_height * aspect {
                dist_y = if xor(affects_x, affects_y) {
                    -dist_x
                } else {
                    dist_x
                } / aspect;
            } else {
                dist_x = if xor(affects_x, affects_y) {
                    -dist_y
                } else {
                    dist_y
                } * aspect;
            }
        } else if horizontal {
            dist_y = dist_x / aspect;
            affects_y = affects_x;
        } else {
            dist_x = dist_y * aspect;
            affects_x = affects_y;
        }
    }

    let width = (start.width + if affects_x { -dist_x } else { dist_x })
        .clamp(limits.min_width(), limits.max_width());
    let height = (start.height + if affects_y { -dist_y } else { dist_y })
        .clamp(limits.min_height(), limits.max_height());

    // The clamping above can move a size the subtractive minimum stopped just
    // short of; the fixed edge stays put while the affected one settles.
    let x = if affects_x {
        start.x + start.width - width
    } else {
        start.x
    };
    let y = if affects_y {
        start.y + start.height - height
    } else {
        start.y
    };

    let resized = Rect {
        x,
        y,
        width,
        height,
    };

    if !is_usable_rect(resized) {
        return (start, Point::default());
    }

    let direction = Point {
        x: direction_axis(width - start.width, affects_x),
        y: direction_axis(height - start.height, affects_y),
    };

    (resized, direction)
}

/// How much `size` exceeds its limits, zero when it is inside them.
fn size_clamp(size: f64, min: f64, max: f64) -> f64 {
    (min - size).max(size - max).max(0.0)
}

/// A box the math can work with: finite fields. A zero size is allowed.
fn is_usable_rect(rect: Rect) -> bool {
    rect.x.is_finite()
        && rect.y.is_finite()
        && rect.width.is_finite()
        && rect.height.is_finite()
        && rect.width >= 0.0
        && rect.height >= 0.0
}

/// Whether the start box has a ratio to keep.
fn has_aspect(start: Rect) -> bool {
    start.width > 0.0 && start.height > 0.0
}

/// `a ? !b : b`, the reference's asymmetry between the two corners.
fn xor(a: bool, b: bool) -> bool {
    if a { !b } else { b }
}

/// The sign of a change, inverted for a left or top control so a positive
/// direction always means the pointer moved right or down.
fn direction_axis(change: f64, inverted: bool) -> f64 {
    let sign = if change > 0.0 {
        1.0
    } else if change < 0.0 {
        -1.0
    } else {
        0.0
    };

    if inverted { -sign } else { sign }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixture box: 150 × 56 at (100, 100), the reference's default node
    /// size at a known origin, so an origin move is visible.
    fn start() -> Rect {
        Rect {
            x: 100.0,
            y: 100.0,
            width: 150.0,
            height: 56.0,
        }
    }

    fn delta(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    fn boxed(
        position: ResizePosition,
        delta: Point,
        limits: ResizeLimits,
        keep_aspect: bool,
    ) -> Rect {
        resized_box(start(), position, delta, limits, keep_aspect, None).0
    }

    fn assert_box(got: Rect, want: Rect, context: &str) {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-3;

        assert!(
            close(got.x, want.x)
                && close(got.y, want.y)
                && close(got.width, want.width)
                && close(got.height, want.height),
            "{context}: got {got:?}, want {want:?}",
        );
    }

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    /// Values recorded by executing the reference's math on the fixture box.
    #[test]
    fn the_eight_positions_match_the_reference() {
        let cases = [
            (
                ResizePosition::TopLeft,
                delta(-40.0, -20.0),
                rect(60.0, 80.0, 190.0, 76.0),
            ),
            (
                ResizePosition::TopRight,
                delta(-40.0, -20.0),
                rect(100.0, 80.0, 110.0, 76.0),
            ),
            (
                ResizePosition::BottomLeft,
                delta(-40.0, -20.0),
                rect(60.0, 100.0, 190.0, 36.0),
            ),
            (
                ResizePosition::BottomRight,
                delta(40.0, 20.0),
                rect(100.0, 100.0, 190.0, 76.0),
            ),
            (
                ResizePosition::Top,
                delta(-40.0, -20.0),
                rect(100.0, 80.0, 150.0, 76.0),
            ),
            (
                ResizePosition::Right,
                delta(40.0, 20.0),
                rect(100.0, 100.0, 190.0, 56.0),
            ),
            (
                ResizePosition::Bottom,
                delta(40.0, 20.0),
                rect(100.0, 100.0, 150.0, 76.0),
            ),
            (
                ResizePosition::Left,
                delta(-40.0, -20.0),
                rect(60.0, 100.0, 190.0, 56.0),
            ),
        ];

        for (position, delta, want) in cases {
            assert_box(
                boxed(position, delta, ResizeLimits::default(), false),
                want,
                &format!("{position:?} without aspect"),
            );
        }
    }

    #[test]
    fn the_eight_positions_keep_the_aspect_ratio() {
        let cases = [
            (
                ResizePosition::TopLeft,
                delta(-40.0, -20.0),
                rect(46.428_6, 80.0, 203.571_4, 76.0),
            ),
            (
                ResizePosition::TopRight,
                delta(-40.0, -20.0),
                rect(100.0, 80.0, 203.571_4, 76.0),
            ),
            (
                ResizePosition::BottomLeft,
                delta(-40.0, -20.0),
                rect(60.0, 100.0, 190.0, 70.933_3),
            ),
            (
                ResizePosition::BottomRight,
                delta(40.0, 20.0),
                rect(100.0, 100.0, 203.571_4, 76.0),
            ),
            (
                ResizePosition::Top,
                delta(-40.0, -20.0),
                rect(46.428_6, 80.0, 203.571_4, 76.0),
            ),
            (
                ResizePosition::Right,
                delta(40.0, 20.0),
                rect(100.0, 100.0, 190.0, 70.933_3),
            ),
            (
                ResizePosition::Bottom,
                delta(40.0, 20.0),
                rect(100.0, 100.0, 203.571_4, 76.0),
            ),
            (
                ResizePosition::Left,
                delta(-40.0, -20.0),
                rect(60.0, 85.066_7, 190.0, 70.933_3),
            ),
        ];

        for (position, delta, want) in cases {
            assert_box(
                boxed(position, delta, ResizeLimits::default(), true),
                want,
                &format!("{position:?} with aspect"),
            );
        }
    }

    #[test]
    fn limits_clamp_without_moving_the_fixed_edge() {
        let max = ResizeLimits::new(10.0, 10.0, 200.0, 100.0);
        assert_box(
            boxed(ResizePosition::BottomRight, delta(400.0, 400.0), max, false),
            rect(100.0, 100.0, 200.0, 100.0),
            "the bottom-right corner keeps its origin",
        );

        let min = ResizeLimits::new(120.0, 80.0, f64::INFINITY, f64::INFINITY);
        assert_box(
            boxed(
                ResizePosition::BottomRight,
                delta(-400.0, -400.0),
                min,
                false,
            ),
            rect(100.0, 100.0, 120.0, 80.0),
            "the bottom-right corner stops at the minimum",
        );

        assert_box(
            boxed(ResizePosition::TopLeft, delta(-400.0, -400.0), max, false),
            rect(50.0, 56.0, 200.0, 100.0),
            "the top-left corner moves its origin past the maximum",
        );

        assert_box(
            boxed(ResizePosition::TopLeft, delta(400.0, 400.0), min, false),
            rect(130.0, 76.0, 120.0, 80.0),
            "the top-left corner keeps the bottom-right edge at the minimum",
        );
    }

    #[test]
    fn each_axis_clamps_on_its_own() {
        let wide = ResizeLimits::new(10.0, 10.0, 200.0, f64::INFINITY);
        assert_box(
            boxed(ResizePosition::BottomRight, delta(400.0, 20.0), wide, false),
            rect(100.0, 100.0, 200.0, 76.0),
            "the width clamps while the height grows",
        );

        assert_box(
            boxed(ResizePosition::Right, delta(400.0, 0.0), wide, false),
            rect(100.0, 100.0, 200.0, 56.0),
            "a side line clamps its one axis",
        );

        let tall = ResizeLimits::new(10.0, 80.0, f64::INFINITY, f64::INFINITY);
        assert_box(
            boxed(
                ResizePosition::BottomRight,
                delta(-400.0, -20.0),
                tall,
                false,
            ),
            rect(100.0, 100.0, 10.0, 80.0),
            "the height clamps while the width reaches its minimum",
        );
    }

    #[test]
    fn aspect_lookups_round_trip_through_the_size_clamps() {
        let min_height = ResizeLimits::new(10.0, 80.0, f64::INFINITY, f64::INFINITY);
        assert_box(
            boxed(ResizePosition::Right, delta(-100.0, 0.0), min_height, true),
            rect(100.0, 100.0, 214.285_7, 80.0),
            "a side line grows the other axis to the minimum height",
        );

        let max_height = ResizeLimits::new(10.0, 10.0, f64::INFINITY, 100.0);
        assert_box(
            boxed(
                ResizePosition::BottomRight,
                delta(200.0, 0.0),
                max_height,
                true,
            ),
            rect(100.0, 100.0, 267.857_1, 100.0),
            "the corner stops at the maximum height",
        );

        assert_box(
            boxed(
                ResizePosition::Top,
                delta(0.0, -40.0),
                ResizeLimits::default(),
                true,
            ),
            rect(-7.142_9, 60.0, 257.142_9, 96.0),
            "a top line grows both axes from its fixed bottom edge",
        );
    }

    #[test]
    fn the_reference_aspect_quirks_are_preserved() {
        // The reference's aspect branch picks its driving axis from the box
        // before the clamps, so a drag on only the shrinking axis changes
        // nothing. Recorded, not invented.
        assert_box(
            boxed(
                ResizePosition::BottomRight,
                delta(-50.0, 0.0),
                ResizeLimits::default(),
                true,
            ),
            start(),
            "shrinking only the width with aspect is a no-op in the reference",
        );

        assert_box(
            boxed(
                ResizePosition::BottomRight,
                delta(0.0, -20.0),
                ResizeLimits::default(),
                true,
            ),
            start(),
            "shrinking only the height with aspect is a no-op in the reference",
        );

        assert_box(
            boxed(
                ResizePosition::BottomRight,
                delta(50.0, 0.0),
                ResizeLimits::default(),
                true,
            ),
            rect(100.0, 100.0, 200.0, 74.666_7),
            "growing only the width with aspect grows the height",
        );

        assert_box(
            boxed(
                ResizePosition::BottomRight,
                delta(10.0, 10.0),
                ResizeLimits::new(200.0, 10.0, f64::INFINITY, f64::INFINITY),
                true,
            ),
            rect(100.0, 100.0, 200.0, 57.333_3),
            "the final width clamp wins over this aspect branch",
        );
    }

    #[test]
    fn growing_clamps_to_the_minimum() {
        // The fixture box's 56-point height is already under an 80-point
        // minimum. The subtractive clamp stops just short of the minimum, so
        // the final box is clamped to it: 20 points of drag reach 80.
        let min_height = ResizeLimits::new(10.0, 80.0, f64::INFINITY, f64::INFINITY);

        assert_box(
            boxed(
                ResizePosition::BottomRight,
                delta(40.0, 20.0),
                min_height,
                false,
            ),
            rect(100.0, 100.0, 190.0, 80.0),
            "a start box below the minimum settles on it",
        );
    }

    #[test]
    fn a_start_below_the_minimum_settles_on_it() {
        let min_height = ResizeLimits::new(10.0, 80.0, f64::INFINITY, f64::INFINITY);
        assert_box(
            boxed(
                ResizePosition::BottomRight,
                delta(-100.0, 0.0),
                min_height,
                true,
            ),
            rect(100.0, 100.0, 85.714_3, 80.0),
            "the final height is clamped to the minimum",
        );
    }

    #[test]
    fn negative_deltas_floor_away_from_zero() {
        let (resized, _) = resized_box(
            start(),
            ResizePosition::TopLeft,
            delta(-40.9, -20.1),
            ResizeLimits::default(),
            false,
            None,
        );

        assert_box(
            resized,
            rect(59.0, 79.0, 191.0, 77.0),
            "a negative delta floors away from zero, so the origin passes the pointer by a point",
        );
    }

    #[test]
    fn left_and_top_controls_move_the_origin() {
        let (resized, _) = resized_box(
            start(),
            ResizePosition::TopLeft,
            delta(-40.0, -20.0),
            ResizeLimits::default(),
            false,
            None,
        );

        assert_eq!(resized.x, 60.0, "the left edge moves with the pointer");
        assert_eq!(resized.y, 80.0, "the top edge moves with the pointer");
        assert_eq!(resized.x + resized.width, 250.0, "the right edge stays");
        assert_eq!(resized.y + resized.height, 156.0, "the bottom edge stays");
    }

    #[test]
    fn the_direction_follows_the_pointer() {
        let (_, direction) = resized_box(
            start(),
            ResizePosition::BottomRight,
            delta(40.0, 20.0),
            ResizeLimits::default(),
            false,
            None,
        );
        assert_eq!(direction, delta(1.0, 1.0));

        let (_, direction) = resized_box(
            start(),
            ResizePosition::TopLeft,
            delta(40.0, 20.0),
            ResizeLimits::default(),
            false,
            None,
        );
        assert_eq!(
            direction,
            delta(1.0, 1.0),
            "a shrinking top-left drag points down and right",
        );

        let (_, direction) = resized_box(
            start(),
            ResizePosition::Left,
            delta(-40.0, -20.0),
            ResizeLimits::default(),
            false,
            None,
        );
        assert_eq!(direction, delta(-1.0, 0.0));

        let (_, direction) = resized_box(
            start(),
            ResizePosition::Top,
            delta(0.0, -40.0),
            ResizeLimits::default(),
            false,
            None,
        );
        assert_eq!(direction, delta(0.0, -1.0));
    }

    #[test]
    fn a_restricted_direction_ignores_the_other_axis() {
        let (resized, direction) = resized_box(
            start(),
            ResizePosition::TopLeft,
            delta(-40.0, -20.0),
            ResizeLimits::default(),
            true,
            Some(ResizeDirection::Horizontal),
        );

        assert_eq!(
            resized,
            rect(60.0, 100.0, 190.0, 56.0),
            "a horizontal control keeps the height and the top",
        );
        assert_eq!(direction, delta(-1.0, 0.0));

        let (resized, direction) = resized_box(
            start(),
            ResizePosition::BottomRight,
            delta(40.0, 20.0),
            ResizeLimits::default(),
            true,
            Some(ResizeDirection::Vertical),
        );

        assert_eq!(
            resized,
            rect(100.0, 100.0, 150.0, 76.0),
            "a vertical control keeps the width and the left",
        );
        assert_eq!(direction, delta(0.0, 1.0));
    }

    #[test]
    fn unusable_limits_fall_back_to_the_defaults() {
        let limits = ResizeLimits::new(f64::NAN, -5.0, -1.0, f64::INFINITY);

        assert_eq!(limits.min_width(), DEFAULT_MIN_SIZE);
        assert_eq!(limits.min_height(), DEFAULT_MIN_SIZE);
        assert_eq!(limits.max_width(), f64::INFINITY);
        assert_eq!(limits.max_height(), f64::INFINITY);

        let reversed = ResizeLimits::new(20.0, 30.0, 10.0, 15.0);
        assert_eq!(reversed.max_width(), 20.0);
        assert_eq!(reversed.max_height(), 30.0);
    }

    #[test]
    fn a_zero_size_start_box_has_no_aspect_to_keep() {
        let zero = rect(10.0, 20.0, 0.0, 0.0);
        let (resized, _) = resized_box(
            zero,
            ResizePosition::BottomRight,
            delta(40.0, 20.0),
            ResizeLimits::default(),
            true,
            None,
        );

        assert_eq!(
            resized,
            rect(10.0, 20.0, 40.0, 20.0),
            "a zero-size box is treated as having no ratio",
        );
    }

    #[test]
    fn an_unusable_start_box_is_left_alone() {
        let bad = rect(f64::NAN, 0.0, 100.0, 50.0);
        let (got, direction) = resized_box(
            bad,
            ResizePosition::BottomRight,
            delta(40.0, 20.0),
            ResizeLimits::default(),
            false,
            None,
        );

        assert!(got.x.is_nan(), "an unusable start box keeps its value");
        assert_eq!(
            (got.y, got.width, got.height),
            (0.0, 100.0, 50.0),
            "an unusable start box comes back unchanged; got {got:?}",
        );
        assert_eq!(direction, Point::default());

        let negative = rect(0.0, 0.0, -10.0, 50.0);
        assert_eq!(
            resized_box(
                negative,
                ResizePosition::BottomRight,
                delta(40.0, 20.0),
                ResizeLimits::default(),
                false,
                None,
            )
            .0,
            negative,
        );
    }

    #[test]
    fn a_non_finite_delta_leaves_the_box_alone() {
        assert_eq!(
            resized_box(
                start(),
                ResizePosition::BottomRight,
                delta(f64::INFINITY, 20.0),
                ResizeLimits::default(),
                false,
                None,
            )
            .0,
            start(),
        );
    }

    #[test]
    fn the_delta_is_floored_in_flow_points() {
        let (resized, _) = resized_box(
            start(),
            ResizePosition::BottomRight,
            delta(40.9, 20.9),
            ResizeLimits::default(),
            false,
            None,
        );

        assert_eq!(resized, rect(100.0, 100.0, 190.0, 76.0));
    }
}
