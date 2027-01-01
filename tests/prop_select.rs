//! Selection-math properties (Phase 0 baseline).
//!
//! Covers the pure selection helpers through the crate's public root API
//! only: rectangle normalization, non-negative finite distances, closest-edge
//! minimality, and box-selection subsets. Every run uses a fixed seed with a
//! limited case count, so a failure replays byte-identically without a seed
//! file.

use nsh_flow::core::select::SelectionMode;
use nsh_flow::core::viewport::{Point, Rect};
use nsh_flow::{
    EdgeEndpoint, EdgeHit, FlowPosition, Node, PathKind, PathOptions, Size, closest_edge,
    distance_to_bezier, distance_to_edge, node_fully_inside, nodes_in_box, rect_from_points,
};
use proptest::prop_assert;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

/// A small deterministic runner: fixed seed, limited cases.
fn runner() -> TestRunner {
    TestRunner::new_with_rng(
        Config {
            cases: 64,
            failure_persistence: None,
            ..Config::default()
        },
        TestRng::deterministic_rng(RngAlgorithm::XorShift),
    )
}

/// Finite coordinates for the strategies.
const COORD: std::ops::Range<f64> = -1.0e3..1.0e3;

/// Builds one deterministic node per index with a measured size.
fn node(id: &str, x: f64, y: f64) -> Node<()> {
    Node {
        id: id.to_owned(),
        position: Point { x, y },
        measured: Some(Size {
            width: 150.0,
            height: 56.0,
        }),
        ..Default::default()
    }
}

/// The ids of the covered nodes, in input order.
fn covered_ids<'a>(covered: &[&'a Node<()>]) -> Vec<&'a str> {
    covered.iter().map(|node| node.id.as_str()).collect()
}

#[test]
fn rect_from_points_normalizes_both_drag_directions() {
    let result = runner().run(&(COORD, COORD, COORD, COORD), |(x1, y1, x2, y2)| {
        let first = Point { x: x1, y: y1 };
        let second = Point { x: x2, y: y2 };

        let rect = rect_from_points(first, second);
        prop_assert!(
            rect.width >= 0.0 && rect.height >= 0.0,
            "sizes must be non-negative: got {rect:?}"
        );
        prop_assert!(
            rect.x <= x1.min(x2) + 1e-9 && rect.x + rect.width >= x1.max(x2) - 1e-9,
            "the rect must span both corners on x: got {rect:?}"
        );

        let flipped = rect_from_points(second, first);
        prop_assert!(
            flipped == rect,
            "the rect must not depend on the drag direction"
        );

        Ok(())
    });

    assert!(
        result.is_ok(),
        "rect_from_points must normalize both drag directions: {result:?}"
    );
}

#[test]
fn node_fully_inside_is_inclusive() {
    let outer = Rect {
        x: 0.0,
        y: 0.0,
        width: 100.0,
        height: 100.0,
    };

    assert!(
        node_fully_inside(outer, outer),
        "a rectangle flush with the outer edges must be contained"
    );
    assert!(
        node_fully_inside(
            outer,
            Rect {
                x: 10.0,
                y: 10.0,
                width: 50.0,
                height: 50.0,
            }
        ),
        "a box inside the outer rectangle must be contained"
    );
    assert!(
        !node_fully_inside(
            outer,
            Rect {
                x: 80.0,
                y: 10.0,
                width: 30.0,
                height: 50.0,
            }
        ),
        "a box crossing the right edge must not be contained"
    );
}

#[test]
fn distances_are_non_negative_and_finite() {
    let result = runner().run(
        &(COORD, COORD, COORD, COORD, 0.01f64..2.0f64),
        |(px, py, x1, y1, curvature)| {
            let point = Point { x: px, y: py };
            let source = EdgeEndpoint {
                point: Point { x: x1, y: y1 },
                side: FlowPosition::Right,
            };
            let target = EdgeEndpoint {
                point: Point {
                    x: x1 + 150.0,
                    y: y1 + 100.0,
                },
                side: FlowPosition::Left,
            };

            let bezier = distance_to_bezier(point, source, target, curvature, 48);
            prop_assert!(
                bezier.is_finite() && bezier >= 0.0,
                "bezier distance must be non-negative and finite: got {bezier}"
            );

            for kind in [
                PathKind::Bezier,
                PathKind::Straight,
                PathKind::Step,
                PathKind::SmoothStep,
                PathKind::SimpleBezier,
            ] {
                let edge = EdgeHit {
                    id: "e",
                    source,
                    target,
                    kind,
                    options: PathOptions::default(),
                };
                let distance = distance_to_edge(point, edge);
                prop_assert!(
                    distance.is_finite() && distance >= 0.0,
                    "{kind:?} distance must be non-negative and finite: got {distance}"
                );
            }

            Ok(())
        },
    );

    assert!(
        result.is_ok(),
        "distances must be non-negative and finite: {result:?}"
    );
}

#[test]
fn closest_edge_is_minimal_or_absent() {
    let result = runner().run(&(COORD, COORD, 1.0f64..300.0f64), |(px, py, width)| {
        let point = Point { x: px, y: py };
        let lines = [("low", 0.0), ("mid", 100.0), ("high", 200.0)];
        let edges: Vec<EdgeHit<'_>> = lines
            .iter()
            .map(|(id, y)| EdgeHit {
                id,
                source: EdgeEndpoint {
                    point: Point { x: 0.0, y: *y },
                    side: FlowPosition::Right,
                },
                target: EdgeEndpoint {
                    point: Point { x: 100.0, y: *y },
                    side: FlowPosition::Left,
                },
                kind: PathKind::Straight,
                options: PathOptions::default(),
            })
            .collect();

        let distances: Vec<f64> = edges
            .iter()
            .map(|edge| distance_to_edge(point, *edge))
            .collect();
        let minimum = distances
            .iter()
            .fold(f64::INFINITY, |best, distance| best.min(*distance));

        match closest_edge(point, edges.iter().copied(), width) {
            None => prop_assert!(
                minimum > width,
                "no edge within {width} must mean every distance exceeds it, min was {minimum}"
            ),
            Some(id) => {
                let Some(position) = lines.iter().position(|(known, _)| *known == id) else {
                    prop_assert!(false, "the winner {id} names a fixture edge");
                    return Ok(());
                };
                prop_assert!(
                    distances[position] <= minimum + 1e-9,
                    "the winner {id} must be minimal: got {}, min {minimum}",
                    distances[position]
                );
                prop_assert!(
                    distances[position] <= width + 1e-9,
                    "the winner {id} must be within the width {width}"
                );
            }
        }

        Ok(())
    });

    assert!(
        result.is_ok(),
        "closest_edge must be minimal or absent: {result:?}"
    );
}

#[test]
fn box_selection_stays_within_the_input() {
    let result = runner().run(
        &(
            -500.0f64..500.0f64,
            -500.0f64..500.0f64,
            0.0f64..900.0f64,
            0.0f64..600.0f64,
        ),
        |(base_x, base_y, box_w, box_h)| {
            let built = [
                node("a", base_x, base_y),
                node("b", base_x + 200.0, base_y + 100.0),
                node("c", base_x + 2000.0, base_y + 2000.0),
            ];
            let rect = Rect {
                x: 0.0,
                y: 0.0,
                width: box_w,
                height: box_h,
            };

            let partial = nodes_in_box(&built, rect, Point::default(), SelectionMode::Partial);
            let full = nodes_in_box(&built, rect, Point::default(), SelectionMode::Full);
            let partial_ids = covered_ids(&partial);
            let full_ids = covered_ids(&full);

            for id in partial_ids.iter().chain(full_ids.iter()) {
                prop_assert!(
                    ["a", "b", "c"].contains(id),
                    "covered nodes must come from the input: got {id}"
                );
            }

            for id in &full_ids {
                prop_assert!(
                    partial_ids.contains(id),
                    "full mode {id} must also be covered by partial mode"
                );
            }

            prop_assert!(
                !partial_ids.contains(&"c") || (box_w >= 2000.0 && box_h >= 2000.0),
                "the far node must only be covered by a huge box"
            );

            Ok(())
        },
    );

    assert!(
        result.is_ok(),
        "box selection must stay within the input: {result:?}"
    );
}
