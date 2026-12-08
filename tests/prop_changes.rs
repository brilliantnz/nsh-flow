//! Changeset properties (Phase 0 baseline).
//!
//! Covers the batched node and edge changesets through the crate's public
//! root API only: `add` hands out increasing ids, `to_changes` round-trips
//! the queue length, and `apply_to` reflects adds and removals in the result.
//! Every run uses a fixed seed with a limited case count, so a failure
//! replays byte-identically without a seed file.

use nsh_flow::{Edge, EdgeChange, EdgeChangeset, Node, NodeChange, NodeChangeset, Point, Size};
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

/// Builds `count` deterministic synthetic nodes.
fn nodes(count: usize) -> Vec<Node<()>> {
    (0..count)
        .map(|index| {
            let step = f64::from(u32::try_from(index).expect("changeset scales fit in a u32"));

            Node {
                id: format!("n{index}"),
                position: Point {
                    x: 10.0 * step,
                    y: 5.0 * step,
                },
                measured: Some(Size {
                    width: 150.0,
                    height: 56.0,
                }),
                ..Default::default()
            }
        })
        .collect()
}

/// Builds `count` deterministic synthetic edges chaining the node ids.
fn edges(count: usize) -> Vec<Edge<()>> {
    (0..count)
        .map(|index| Edge {
            id: format!("e{index}"),
            source: format!("n{index}"),
            target: format!("n{}", index + 1),
            ..Default::default()
        })
        .collect()
}

#[test]
fn node_add_then_apply_reflects_the_changeset() {
    let result = runner().run(&(1..33usize,), |(count,)| {
        let built = nodes(count);
        let mut changeset = NodeChangeset::new();

        for member in &built {
            changeset.add(NodeChange::Position {
                id: member.id.clone(),
                position: Some(Point {
                    x: member.position.x + 40.0,
                    y: member.position.y + 20.0,
                }),
                dragging: Some(false),
            });
        }

        prop_assert!(
            changeset.to_changes().len() == count,
            "to_changes must round-trip the queue length"
        );

        let applied = changeset.apply_to(&built);
        prop_assert!(
            applied.len() == count,
            "apply_to must keep every node: got {}",
            applied.len()
        );

        for member in &built {
            let Some(moved) = applied.iter().find(|node| node.id == member.id) else {
                prop_assert!(false, "apply_to must keep {}", member.id);
                return Ok(());
            };
            prop_assert!(
                (moved.position.x - (member.position.x + 40.0)).abs() < 1e-9,
                "the move must land on {} for {}",
                member.position.x + 40.0,
                member.id
            );
        }

        Ok(())
    });

    assert!(
        result.is_ok(),
        "node add then apply must reflect the changeset: {result:?}"
    );
}

#[test]
fn node_remove_drops_the_change_and_the_element() {
    let built = nodes(4);
    let mut changeset = NodeChangeset::<()>::new();

    let first = changeset.add(NodeChange::Select {
        id: "n0".to_owned(),
        selected: true,
    });
    let second = changeset.add(NodeChange::Remove {
        id: "n3".to_owned(),
    });
    assert!(
        second > first,
        "add must hand out increasing ids: got {first} then {second}"
    );

    changeset.remove_for_node("n0");
    assert!(
        changeset.get_for_node("n0").is_empty(),
        "remove_for_node must drop the queued change"
    );

    let applied = changeset.apply_to(&built);
    assert!(
        applied.len() == built.len() - 1,
        "apply_to must drop the removed node: got {}",
        applied.len()
    );
    assert!(
        applied.iter().all(|node| node.id != "n3"),
        "the removed node must be gone"
    );
    assert!(
        applied.iter().all(|node| !node.selected),
        "the dropped select must not leak through"
    );
}

#[test]
fn edge_add_then_apply_reflects_the_changeset() {
    let result = runner().run(&(1..33usize,), |(count,)| {
        let built = edges(count);
        let mut changeset = EdgeChangeset::new();

        for member in &built {
            changeset.add(EdgeChange::Select {
                id: member.id.clone(),
                selected: true,
            });
        }

        prop_assert!(
            changeset.to_changes().len() == count,
            "to_changes must round-trip the queue length"
        );

        let applied = changeset.apply_to(&built);
        prop_assert!(
            applied.len() == count,
            "apply_to must keep every edge: got {}",
            applied.len()
        );

        for member in &applied {
            prop_assert!(
                member.selected,
                "every edge must be selected: {}",
                member.id
            );
        }

        changeset.remove_for_edge("e0");
        let dropped = changeset.apply_to(&built);
        prop_assert!(
            dropped.len() == count,
            "removing a select must not drop the edge itself"
        );
        prop_assert!(
            dropped.iter().filter(|edge| edge.selected).count() + 1 == count,
            "removing the select must leave e0 unselected"
        );

        Ok(())
    });

    assert!(
        result.is_ok(),
        "edge add then apply must reflect the changeset: {result:?}"
    );
}

#[test]
fn edge_remove_drops_the_element() {
    let built = edges(4);
    let mut changeset = EdgeChangeset::<()>::new();

    changeset.add(EdgeChange::Remove {
        id: "e1".to_owned(),
    });

    let applied = changeset.apply_to(&built);
    assert!(
        applied.len() == built.len() - 1,
        "apply_to must drop the removed edge: got {}",
        applied.len()
    );
    assert!(
        applied.iter().all(|edge| edge.id != "e1"),
        "the removed edge must be gone"
    );
}
