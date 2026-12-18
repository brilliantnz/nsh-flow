//! Straight edge paths: a single line segment between two points.

use super::{EdgePath, edge_center, round_coord};
use crate::core::viewport::Point;

/// Straight line between two points (reference `getStraightPath`).
#[must_use = "the generated path is returned; no state is changed"]
pub fn straight_path(source: Point, target: Point) -> EdgePath {
    let (label_x, label_y, offset_x, offset_y) = edge_center(source, target);

    let path = format!(
        "M {},{}L {},{}",
        round_coord(source.x),
        round_coord(source.y),
        round_coord(target.x),
        round_coord(target.y),
    );

    EdgePath {
        path,
        label_x,
        label_y,
        offset_x,
        offset_y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::edges::tests::assert_golden;
    use crate::core::viewport::Point;

    #[test]
    fn straight_between_points() {
        let edge = straight_path(Point { x: 0.0, y: 20.0 }, Point { x: 150.0, y: 100.0 });

        assert_golden(
            &edge,
            "M 0,20L 150,100",
            (75.0, 60.0),
            (75.0, 40.0),
            "straight path",
        );
    }
}
