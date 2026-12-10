//! Shared point conversions for component painting: pure helpers, no behavior.

use nsh_core::element::{Bounds, Points};

/// A flow length as renderer points.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "renderer coordinates are f32 points"
)]
pub(crate) fn points(value: f64) -> Points {
    Points(value as f32)
}

/// A flow length as a bare `f32`, for canvas coordinates.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "renderer coordinates are f32 points"
)]
pub(crate) fn px(value: f64) -> f32 {
    value as f32
}

/// A flow-space box as renderer bounds; a negative size becomes zero.
pub(crate) fn bounds_of(x: f64, y: f64, width: f64, height: f64) -> Bounds<Points> {
    Bounds {
        origin: nsh_core::Point::new(points(x), points(y)),
        size: nsh_core::Size::new(points(width.max(0.0)), points(height.max(0.0))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn px_and_points_agree_on_the_same_length() {
        assert_eq!(points(12.5).0, px(12.5));
    }

    #[test]
    fn bounds_of_normalizes_a_negative_size_to_zero() {
        let bounds = bounds_of(1.0, 2.0, -3.0, -4.0);

        assert_eq!(
            bounds.origin,
            nsh_core::Point::new(points(1.0), points(2.0))
        );
        assert_eq!(bounds.size, nsh_core::Size::new(points(0.0), points(0.0)));
    }
}
