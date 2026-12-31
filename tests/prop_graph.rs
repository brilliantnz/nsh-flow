//! Graph-utility properties (Phase 0 baseline).
//!
//! Covers the pure graph helpers through the crate's public root API only:
//! bounds containment, intersection modes, and outgoer/incomer/connection
//! consistency. Every run uses a fixed seed with a limited case count, so a
//! failure replays byte-identically without a seed file.

use nsh_flow::core::viewport::{Point, Rect};
use nsh_flow::{
    Edge, IntersectionMode, Node, Size, get_bounds_of_rects, get_connected_edges, get_incomers,
    get_intersecting_nodes, get_nodes_bounds, get_nodes_bounds_for_ids, get_outgoers,
    is_node_intersecting, node_rect,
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

/// Builds one deterministic node per index with a measured size.
fn node(id: &str, x: f64, y: f64, width: f64, height: f64) -> Node<()> {
    Node {
        id: id.to_owned(),
        position: Point { x, y },
        measured: Some(Size { width, height }),
        ..Default::default()
    }
}

/// The ids of the reported nodes, in input order.
fn node_ids<'a>(reported: &[&'a Node<()>]) -> Vec<&'a str> {
    reported.iter().map(|node| node.id.as_str()).collect()
}

/// Asserts that `outer` contains `inner`, edge-inclusive within 1 ulp.
///
/// Widths are differences of the same coordinates the check re-adds, so the
/// comparison needs a small epsilon even though every value is exact.
fn contains(
    outer: Rect,
    inner: Rect,
    context: &str,
) -> Result<(), proptest::test_runner::TestCaseError> {
    const EPSILON: f64 = 1e-9;

    prop_assert!(
        outer.x <= inner.x + EPSILON
            && outer.y <= inner.y + EPSILON
            && outer.x + outer.width + EPSILON >= inner.x + inner.width
            && outer.y + outer.height + EPSILON >= inner.y + inner.height,
        "{context} must contain {inner:?} in {outer:?}"
    );

    Ok(())
}

#[test]
fn bounds_contain_every_node_rect() {
    let result = runner().run(
        &(
            -1000.0f64..1000.0f64,
            -1000.0f64..1000.0f64,
            0.0f64..300.0f64,
            0.0f64..300.0f64,
        ),
        |(x, y, width, height)| {
            let built = [
                node("a", x, y, width, height),
                node("b", x + 200.0, y + 100.0, 50.0, 25.0),
                node("c", x - 400.0, y - 50.0, 10.0, 10.0),
            ];
            let bounds = get_nodes_bounds(&built, Point::default());

            for member in &built {
                contains(
                    bounds,
                    node_rect(member, Point::default()),
                    "the union bounds",
                )?;
            }

            let united = get_bounds_of_rects(
                node_rect(&built[0], Point::default()),
                node_rect(&built[1], Point::default()),
            );
            contains(
                united,
                node_rect(&built[0], Point::default()),
                "the rect union",
            )?;
            contains(
                united,
                node_rect(&built[1], Point::default()),
                "the rect union",
            )?;

            Ok(())
        },
    );

    assert!(
        result.is_ok(),
        "bounds must contain every node rect: {result:?}"
    );
}

#[test]
fn intersecting_modes_nest_and_empty_queries_match_nothing() {
    let result = runner().run(
        &(
            -500.0f64..500.0f64,
            -500.0f64..500.0f64,
            1.0f64..900.0f64,
            1.0f64..600.0f64,
        ),
        |(x, y, width, height)| {
            let built = [
                node("inside", 0.0, 0.0, 10.0, 10.0),
                node("edge", 5.0, 5.0, 10.0, 10.0),
                node("outside", 2000.0, 2000.0, 5.0, 5.0),
            ];
            let query = Rect {
                x,
                y,
                width,
                height,
            };

            let partial =
                get_intersecting_nodes(query, &built, Point::default(), IntersectionMode::Partial);
            let contained = get_intersecting_nodes(
                query,
                &built,
                Point::default(),
                IntersectionMode::Contained,
            );
            let partial_ids = node_ids(&partial);
            let contained_ids = node_ids(&contained);

            for id in &contained_ids {
                prop_assert!(
                    partial_ids.contains(id),
                    "contained {id} must also intersect partially"
                );
            }

            for member in &built {
                let expected = is_node_intersecting(
                    member,
                    query,
                    Point::default(),
                    IntersectionMode::Partial,
                );
                prop_assert!(
                    partial_ids.contains(&member.id.as_str()) == expected,
                    "partial mode must agree with is_node_intersecting for {}",
                    member.id
                );
            }

            let empty = Rect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            };
            prop_assert!(
                get_intersecting_nodes(empty, &built, Point::default(), IntersectionMode::Partial)
                    .is_empty(),
                "a zero-area query must match nothing partially"
            );
            prop_assert!(
                get_intersecting_nodes(
                    empty,
                    &built,
                    Point::default(),
                    IntersectionMode::Contained
                )
                .is_empty(),
                "a zero-area query must match nothing contained"
            );

            Ok(())
        },
    );

    assert!(result.is_ok(), "intersecting modes must nest: {result:?}");
}

#[test]
fn connectivity_agrees_with_the_edge_list() {
    let result = runner().run(&(0..4usize, 0..4usize, 0..4usize), |(s, t, u)| {
        let names = ["a", "b", "c", "d"];
        let built = [
            Node {
                id: names[0].to_owned(),
                ..Default::default()
            },
            Node {
                id: names[1].to_owned(),
                ..Default::default()
            },
            Node {
                id: names[2].to_owned(),
                ..Default::default()
            },
            Node {
                id: names[3].to_owned(),
                ..Default::default()
            },
        ];
        let edges = [
            Edge {
                id: "e1".to_owned(),
                source: names[s].to_owned(),
                target: names[t].to_owned(),
                ..Default::default()
            },
            Edge {
                id: "e2".to_owned(),
                source: names[t].to_owned(),
                target: names[u].to_owned(),
                ..Default::default()
            },
        ];

        let outgoers = node_ids(&get_outgoers(names[s], &built, &edges));
        prop_assert!(
            outgoers.contains(&names[t]),
            "the edge target must be an outgoer"
        );

        let incomers = node_ids(&get_incomers(names[t], &built, &edges));
        prop_assert!(
            incomers.contains(&names[s]),
            "the edge source must be an incomer"
        );

        let connected = get_connected_edges(&built[..2], &edges);
        let connected_ids: Vec<&str> = connected.iter().map(|edge| edge.id.as_str()).collect();
        for edge in &edges {
            let touches = built[..2]
                .iter()
                .any(|node| node.id == edge.source || node.id == edge.target);
            prop_assert!(
                connected_ids.contains(&edge.id.as_str()) == touches,
                "connected edges must be exactly the touching ones for {}",
                edge.id
            );
        }

        Ok(())
    });

    assert!(
        result.is_ok(),
        "connectivity must agree with the edge list: {result:?}"
    );
}

#[test]
fn bounds_for_ids_stay_inside_the_full_bounds() {
    let result = runner().run(
        &(-1000.0f64..1000.0f64, -1000.0f64..1000.0f64, 0..4usize),
        |(x, y, count)| {
            let built = [
                node("a", x, y, 100.0, 50.0),
                node("b", x + 50.0, y + 60.0, 20.0, 10.0),
                node("c", x - 300.0, y - 100.0, 10.0, 10.0),
            ];
            let full = get_nodes_bounds(&built, Point::default());
            let names = ["a", "b", "c", "missing"];
            let ids: Vec<String> = names[..count.min(4)]
                .iter()
                .map(|name| (*name).to_owned())
                .collect();

            let selected = get_nodes_bounds_for_ids(&ids, &built, Point::default());
            let known: Vec<&str> = ids
                .iter()
                .filter(|id| ["a", "b", "c"].contains(&id.as_str()))
                .map(String::as_str)
                .collect();

            if known.is_empty() {
                prop_assert!(
                    selected == Rect::default(),
                    "unknown ids must produce a zero rectangle"
                );
            } else {
                contains(full, selected, "the id selection")?;
            }

            Ok(())
        },
    );

    assert!(
        result.is_ok(),
        "bounds for ids must stay inside the full bounds: {result:?}"
    );
}
