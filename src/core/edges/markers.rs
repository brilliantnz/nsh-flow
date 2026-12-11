//! Edge marker geometry: the triangle a marker draws at an edge end.

use crate::core::viewport::Point;

/// The three points of an arrow marker: tip, left wing, and right wing.
///
/// `direction` is where the arrow points; `width` is its length and `height`
/// its span. A zero, negative or non-finite size, or a zero direction, draws
/// nothing.
#[must_use]
pub fn marker_triangle(
    tip: Point,
    direction: Point,
    width: f64,
    height: f64,
) -> Option<[Point; 3]> {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return None;
    }

    let length = (direction.x * direction.x + direction.y * direction.y).sqrt();
    if !length.is_finite() || length <= f64::MIN_POSITIVE {
        return None;
    }

    let unit = Point {
        x: direction.x / length,
        y: direction.y / length,
    };
    let base = Point {
        x: tip.x - unit.x * width,
        y: tip.y - unit.y * width,
    };
    let normal = Point {
        x: -unit.y,
        y: unit.x,
    };
    let half = height * 0.5;

    Some([
        tip,
        Point {
            x: base.x + normal.x * half,
            y: base.y + normal.y * half,
        },
        Point {
            x: base.x - normal.x * half,
            y: base.y - normal.y * half,
        },
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::viewport::Point;

    #[test]
    fn marker_triangle_geometry_at_a_known_direction() {
        let tip = Point { x: 100.0, y: 0.0 };
        let direction = Point { x: 1.0, y: 0.0 };
        // Explicit probe size, not the marker viewport default (20).
        let [tip, left, right] = marker_triangle(tip, direction, 12.5, 12.5)
            .expect("a positive size and direction draw a triangle");

        assert_eq!(tip, Point { x: 100.0, y: 0.0 });
        assert_eq!(left, Point { x: 87.5, y: 6.25 });
        assert_eq!(right, Point { x: 87.5, y: -6.25 });

        let reversed = marker_triangle(
            Point { x: 0.0, y: 0.0 },
            Point { x: 0.0, y: 1.0 },
            10.0,
            20.0,
        )
        .expect("a vertical direction draws a triangle");
        assert_eq!(reversed[0], Point { x: 0.0, y: 0.0 });
        assert_eq!(reversed[1], Point { x: -10.0, y: -10.0 });
        assert_eq!(reversed[2], Point { x: 10.0, y: -10.0 });

        assert_eq!(
            marker_triangle(tip, direction, 0.0, 12.5),
            None,
            "a zero width draws nothing",
        );
        assert_eq!(
            marker_triangle(tip, direction, 12.5, -1.0),
            None,
            "a negative height draws nothing",
        );
        assert_eq!(
            marker_triangle(tip, Point { x: 0.0, y: 0.0 }, 12.5, 12.5),
            None,
            "a zero direction draws nothing",
        );
    }
}
