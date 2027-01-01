//! Handle-registry hit-testing properties (Phase 0 baseline).
//!
//! Covers the pure `core::hit` helpers through the public `core::hit` module:
//! cycle detection, nearest-handle lookup, and connection-rule evaluation.
//! Every run uses a fixed seed with a limited case count, so a failure
//! replays byte-identically without a seed file.

use nsh_flow::FlowPosition;
use nsh_flow::core::hit::{
    ConnectionMode, ConnectionRule, HandleKind, RegisteredHandle, connection_allowed,
    connection_valid, creates_cycle, get_closest_handle, handle_anchor,
};
use nsh_flow::core::viewport::{Point, Rect};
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

/// Builds a handle at a fixed anchor with the given identity.
fn handle(node: &str, id: Option<&str>, kind: HandleKind, x: f64, y: f64) -> RegisteredHandle {
    RegisteredHandle {
        node_id: node.to_owned(),
        id: id.map(str::to_owned),
        kind,
        position: match kind {
            HandleKind::Target => FlowPosition::Left,
            _ => FlowPosition::Right,
        },
        rect: Rect {
            x: x - 3.0,
            y: y - 3.0,
            width: 6.0,
            height: 6.0,
        },
    }
}

/// A small fixed registry around the origin plus one far handle.
fn registry() -> Vec<RegisteredHandle> {
    vec![
        handle("a", None, HandleKind::Source, 0.0, 0.0),
        handle("b", None, HandleKind::Target, 10.0, 0.0),
        handle("c", None, HandleKind::Target, 0.0, 10.0),
        handle("far", None, HandleKind::Target, 500.0, 500.0),
    ]
}

/// The squared anchor distance from the query to a handle.
fn anchor_distance_squared(point: Point, candidate: &RegisteredHandle) -> f64 {
    let anchor = handle_anchor(candidate);
    let dx = anchor.x - point.x;
    let dy = anchor.y - point.y;

    dx * dx + dy * dy
}

#[test]
fn cycle_checks_cover_self_loops_empty_dags_and_back_edges() {
    assert!(
        creates_cycle(&[("a", "b"), ("b", "c")], "c", "c"),
        "a self edge is a cycle"
    );
    assert!(!creates_cycle(&[], "a", "b"), "an empty graph has no cycle");
    assert!(
        !creates_cycle(&[("a", "b"), ("b", "c")], "a", "b"),
        "an edge already in the chain does not create a cycle"
    );
    assert!(
        creates_cycle(&[("a", "b"), ("b", "c")], "c", "a"),
        "a back edge closes the chain into a cycle"
    );

    let result = runner().run(&(1..9usize,), |(length,)| {
        let owned: Vec<(String, String)> = (0..length)
            .map(|index| (format!("n{index}"), format!("n{}", index + 1)))
            .collect();
        let chain: Vec<(&str, &str)> = owned
            .iter()
            .map(|(from, to)| (from.as_str(), to.as_str()))
            .collect();
        let last = format!("n{length}");

        prop_assert!(
            creates_cycle(&chain, last.as_str(), "n0"),
            "closing a chain of {length} must be a cycle"
        );
        prop_assert!(
            !creates_cycle(&chain, "n0", last.as_str()),
            "extending a chain of {length} must not be a cycle"
        );

        Ok(())
    });

    assert!(
        result.is_ok(),
        "chain cycle checks must hold for every length: {result:?}"
    );
}

#[test]
fn closest_handle_is_nearest_within_the_radius() {
    let result = runner().run(
        &(-50.0f64..550.0f64, -50.0f64..550.0f64, 1.0f64..600.0f64),
        |(x, y, radius)| {
            let stored = registry();
            let from = stored.first().expect("the registry is not empty");
            let point = Point { x, y };

            let others: Vec<&RegisteredHandle> = stored
                .iter()
                .filter(|candidate| {
                    candidate.node_id != from.node_id
                        || candidate.kind != from.kind
                        || candidate.id != from.id
                })
                .collect();
            let mut best = f64::INFINITY;

            for candidate in &others {
                best = best.min(anchor_distance_squared(point, candidate));
            }

            match get_closest_handle(point, radius, &stored, from) {
                None => prop_assert!(
                    best > radius * radius,
                    "no handle within {radius} must mean every distance exceeds it"
                ),
                Some(found) => {
                    let distance = anchor_distance_squared(point, found);
                    prop_assert!(
                        distance <= radius * radius + 1e-6,
                        "the winner must be within the radius {radius}"
                    );
                    prop_assert!(
                        distance <= best + 1e-6,
                        "the winner must be nearest: got {distance}, best {best}"
                    );
                    prop_assert!(
                        found.node_id != from.node_id
                            || found.kind != from.kind
                            || found.id != from.id,
                        "the gesture's own handle must never be the drop target"
                    );
                }
            }

            Ok(())
        },
    );

    assert!(
        result.is_ok(),
        "closest_handle must be nearest within the radius: {result:?}"
    );
}

#[test]
fn connection_rules_follow_the_mode_truth_table() {
    let kinds = [HandleKind::Source, HandleKind::Target];

    let result = runner().run(
        &(0..2usize, 0..2usize, 0..2usize),
        |(from_i, to_i, name_i)| {
            let from_kind = kinds[from_i];
            let to_kind = kinds[to_i];
            let (from_node, to_node) = if name_i == 0 { ("a", "a") } else { ("a", "b") };
            let from = handle(from_node, None, from_kind, 0.0, 0.0);
            let to = handle(to_node, None, to_kind, 20.0, 0.0);

            let strict = connection_allowed(&from, &to, ConnectionMode::Strict);
            prop_assert!(
                strict == (from_kind != to_kind),
                "strict must allow exactly opposite kinds"
            );

            let same = from.node_id == to.node_id && from.kind == to.kind && from.id == to.id;
            let loose = connection_allowed(&from, &to, ConnectionMode::Loose);
            prop_assert!(
                loose != same,
                "loose must allow every two different handles"
            );

            Ok(())
        },
    );

    assert!(
        result.is_ok(),
        "connection rules must follow the mode truth table: {result:?}"
    );
}

#[test]
fn default_rule_accepts_a_free_connection() {
    let from = handle("a", None, HandleKind::Source, 0.0, 0.0);
    let to = handle("b", None, HandleKind::Target, 20.0, 0.0);

    assert!(
        connection_valid(
            &ConnectionRule::default(),
            None,
            &from,
            &to,
            Some("input"),
            Some("default"),
            &[],
            0,
        ),
        "the default rule allows a free source to target"
    );
    assert!(
        !connection_valid(
            &ConnectionRule::default(),
            None,
            &from,
            &to,
            Some("input"),
            Some("default"),
            &[("b", "a")],
            0,
        ),
        "the default rule rejects a closing edge"
    );
}
