//! Keyboard focus navigation for the canvas.
//!
//! The reference implementation moves the focus between nodes with the arrow
//! keys, choosing the nearest node in that direction. This module holds the
//! pure choice so it is testable without a view tree.

/// One node's box, as keyboard navigation sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FocusNode<'a> {
    /// The node's id.
    pub id: &'a str,

    /// The box's left edge in flow coordinates.
    pub x: f64,

    /// The box's top edge in flow coordinates.
    pub y: f64,

    /// The box's width.
    pub width: f64,

    /// The box's height.
    pub height: f64,
}

impl FocusNode<'_> {
    /// The box's center.
    fn center(&self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
}

/// The direction an arrow key moves the focus.
///
/// The set is exhausted by the four arrows today, but the enum stays
/// non-exhaustive so a diagonal can join it without breaking a caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Direction {
    /// Towards smaller x.
    Left,

    /// Towards larger x.
    Right,

    /// Towards smaller y.
    Up,

    /// Towards larger y.
    Down,
}

impl Direction {
    /// Whether the direction runs along the x axis.
    fn is_horizontal(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    /// The direction's unit step on each axis.
    fn step(self) -> (f64, f64) {
        match self {
            Self::Left => (-1.0, 0.0),
            Self::Right => (1.0, 0.0),
            Self::Up => (0.0, -1.0),
            Self::Down => (0.0, 1.0),
        }
    }
}

/// The node whose center lies nearest `from` in `direction`.
///
/// A candidate must lie past the starting node on that axis; the distance
/// along the axis plus half the distance across it picks the nearest one, so
/// the focus prefers the row or column the user is already in. An exact tie
/// goes to the smaller id, which keeps the choice stable.
#[must_use]
pub fn next_node_in_direction<'a>(
    nodes: &[FocusNode<'a>],
    from: &str,
    direction: Direction,
) -> Option<&'a str> {
    let origin = nodes.iter().find(|node| node.id == from)?;
    let (origin_x, origin_y) = origin.center();
    let (dx, dy) = direction.step();

    let mut best: Option<(f64, &'a str)> = None;

    for node in nodes {
        if node.id == from {
            continue;
        }

        let (center_x, center_y) = node.center();
        let (along, across) = if direction.is_horizontal() {
            (
                (center_x - origin_x) * dx.signum(),
                (center_y - origin_y).abs(),
            )
        } else {
            (
                (center_y - origin_y) * dy.signum(),
                (center_x - origin_x).abs(),
            )
        };

        // The center must be past the starting node on the chosen axis;
        // half a point absorbs floating-point noise in a flush row.
        if along <= 0.5 {
            continue;
        }

        let score = along + across / 2.0;
        let better = match best {
            None => true,
            Some((best_score, best_id)) => {
                score < best_score || ((score - best_score).abs() < 1e-9 && node.id < best_id)
            }
        };

        if better {
            best = Some((score, node.id));
        }
    }

    best.map(|(_, id)| id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, x: f64, y: f64) -> FocusNode<'_> {
        FocusNode {
            id,
            x,
            y,
            width: 100.0,
            height: 50.0,
        }
    }

    #[test]
    fn the_nearest_node_in_the_direction_wins() {
        let nodes = [
            node("a", 0.0, 0.0),
            node("b", 300.0, 0.0),
            node("c", 900.0, 0.0),
            node("d", 300.0, 300.0),
        ];

        assert_eq!(
            next_node_in_direction(&nodes, "a", Direction::Right),
            Some("b"),
        );
        assert_eq!(
            next_node_in_direction(&nodes, "c", Direction::Left),
            Some("b"),
        );
        assert_eq!(
            next_node_in_direction(&nodes, "b", Direction::Down),
            Some("d"),
        );
        assert_eq!(
            next_node_in_direction(&nodes, "d", Direction::Up),
            Some("b"),
        );
    }

    #[test]
    fn a_node_behind_the_direction_is_not_a_candidate() {
        let nodes = [node("a", 0.0, 0.0), node("b", -200.0, 0.0)];

        assert_eq!(next_node_in_direction(&nodes, "a", Direction::Right), None,);
        assert_eq!(
            next_node_in_direction(&nodes, "b", Direction::Right),
            Some("a"),
        );
    }

    #[test]
    fn the_row_the_focus_is_in_wins_over_a_slightly_closer_other_row() {
        let nodes = [
            node("a", 0.0, 0.0),
            // Past the start on the right, one row down.
            node("lower", 200.0, 200.0),
            // Further right, but in the same row: 260 scores below 300.
            node("same_row", 260.0, 0.0),
        ];

        assert_eq!(
            next_node_in_direction(&nodes, "a", Direction::Right),
            Some("same_row"),
            "half the across distance still lets a row-mate win",
        );
    }

    #[test]
    fn an_exact_tie_goes_to_the_smaller_id() {
        let nodes = [
            node("a", 0.0, 0.0),
            node("z", 300.0, 0.0),
            node("m", 300.0, 0.0),
        ];

        assert_eq!(
            next_node_in_direction(&nodes, "a", Direction::Right),
            Some("m"),
        );
    }

    #[test]
    fn a_flush_neighbor_counts_but_a_hair_behind_does_not() {
        let nodes = [
            node("a", 0.0, 0.0),
            // Centers 0.6 apart on the axis: past the start.
            node("past", 0.6, 0.0),
            // Centers 0.4 apart: still flush, so it is not past.
            node("flush", 0.4, 0.0),
        ];

        assert_eq!(
            next_node_in_direction(&nodes, "a", Direction::Right),
            Some("past"),
            "the half-point tolerance absorbs a flush row but not a real step",
        );
    }

    #[test]
    fn a_vertical_tie_goes_to_the_smaller_id() {
        let nodes = [
            node("a", 0.0, 0.0),
            node("z", 0.0, 300.0),
            node("m", 0.0, 300.0),
        ];

        assert_eq!(
            next_node_in_direction(&nodes, "a", Direction::Down),
            Some("m"),
        );
    }

    #[test]
    fn stacked_nodes_are_not_their_own_neighbour() {
        let nodes = [node("a", 0.0, 0.0), node("a_copy", 0.0, 0.0)];

        assert_eq!(
            next_node_in_direction(&nodes, "a", Direction::Right),
            None,
            "a node at the same center is not past the start",
        );
    }

    #[test]
    fn an_unknown_node_has_no_neighbour() {
        let nodes = [node("a", 0.0, 0.0)];

        assert_eq!(
            next_node_in_direction(&nodes, "missing", Direction::Right),
            None,
        );
    }
}
