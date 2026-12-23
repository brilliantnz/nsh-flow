//! Auto-pan helpers: edge-band pan movement for drag interactions.
//!
//! Near a canvas edge the pan velocity ramps from the band's inner edge up to
//! full speed, pointing away from the nearest edge.

use super::{AUTO_PAN_DISTANCE, Point, is_positive_finite};

/// The screen-space pan movement a pointer at `point` asks for, in screen
/// points per 60 Hz frame.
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

    // Two bands or narrower leave no inner (non-panning) region; below two
    // bands `min` would exceed `max` and even the centre would pan. There is
    // nothing to pan toward, so hold still.
    if width <= 2.0 * distance || height <= 2.0 * distance {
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

#[cfg(test)]
mod tests {
    use super::super::DEFAULT_AUTO_PAN_SPEED;
    use super::*;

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
    fn a_canvas_no_wider_than_two_bands_does_not_auto_pan() {
        let speed = DEFAULT_AUTO_PAN_SPEED;

        assert_eq!(
            auto_pan_movement(Point { x: 30.0, y: 30.0 }, 60.0, 60.0, speed),
            Point::default(),
            "a 60-point canvas is all band; its centre must not pan",
        );
        assert_eq!(
            auto_pan_movement(Point { x: 20.0, y: 300.0 }, 80.0, 600.0, speed),
            Point::default(),
            "a canvas exactly two bands wide has no inner region",
        );
        assert_eq!(
            auto_pan_movement(Point { x: 0.0, y: 0.0 }, 60.0, 600.0, speed),
            Point::default(),
            "one narrow axis holds both axes still",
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
}
