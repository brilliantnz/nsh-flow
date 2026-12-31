//! Sub-flow placement properties (Phase 0 baseline).
//!
//! Covers the pure sub-flow helpers through the public `core::subflows`
//! module: child boxes add the parent corner to the local position, depth
//! order is preserved down a chain, `node_size` prefers measured over
//! declared over initial sizes, and `absolute_box_of` agrees with
//! `absolute_boxes`. Every run uses a fixed seed with a limited case count,
//! so a failure replays byte-identically without a seed file.

use approx::abs_diff_eq;
use nsh_flow::core::subflows::{PlacementNode, absolute_box_of, absolute_boxes, node_size};
use nsh_flow::core::viewport::Point;
use nsh_flow::{Node, Size};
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

/// Finite coordinates for the placement strategies.
const COORD: std::ops::Range<f64> = -1.0e3..1.0e3;

/// Builds a chain of `depth` nested children under one root.
///
/// Every level steps (10, 5) further into its parent, so level N sits at the
/// root corner plus N steps.
fn chain(root_x: f64, root_y: f64, depth: usize) -> Vec<Node<()>> {
    let mut built = Vec::with_capacity(depth.saturating_add(1));
    let mut parent: Option<String> = None;

    for level in 0..=depth {
        let id = format!("n{level}");

        built.push(Node {
            id: id.clone(),
            position: Point {
                x: if level == 0 { root_x } else { 10.0 },
                y: if level == 0 { root_y } else { 5.0 },
            },
            measured: Some(Size {
                width: 150.0,
                height: 56.0,
            }),
            parent_id: parent,
            ..Default::default()
        });
        parent = Some(id);
    }

    built
}

#[test]
fn children_add_the_parent_corner_to_their_position() {
    let result = runner().run(&(COORD, COORD, 1..6usize), |(root_x, root_y, depth)| {
        let built = chain(root_x, root_y, depth);
        let placements: Vec<_> = built.iter().map(PlacementNode::placement).collect();
        let resolved = absolute_boxes(&placements, Point::default());
        let mut want = Point {
            x: root_x,
            y: root_y,
        };

        for member in &built {
            let Some(current) = resolved.get(member.id.as_str()) else {
                prop_assert!(false, "every node resolves: {}", member.id);
                return Ok(());
            };
            prop_assert!(
                (current.x - want.x).abs() < 1e-9 && (current.y - want.y).abs() < 1e-9,
                "{} must sit at ({}, {}): got ({}, {})",
                member.id,
                want.x,
                want.y,
                current.x,
                current.y
            );

            let single = absolute_box_of(member.id.as_str(), &built, Point::default());
            prop_assert!(
                single == Some(*current),
                "absolute_box_of must agree with absolute_boxes for {}",
                member.id
            );

            want.x += 10.0;
            want.y += 5.0;
        }

        Ok(())
    });

    assert!(
        result.is_ok(),
        "children must add the parent corner: {result:?}"
    );
}

#[test]
fn node_size_prefers_measured_over_declared_over_initial() {
    let measured = Node::<()> {
        measured: Some(Size {
            width: 200.0,
            height: 90.0,
        }),
        width: Some(70.0),
        initial_width: Some(120.0),
        ..Node::default()
    };
    assert!(
        node_size(&measured)
            == Size {
                width: 200.0,
                height: 90.0
            },
        "a measurement wins over every declared size"
    );

    let declared = Node::<()> {
        width: Some(70.0),
        initial_width: Some(120.0),
        ..Node::default()
    };
    assert!(
        node_size(&declared)
            == Size {
                width: 70.0,
                height: 0.0
            },
        "a declared width wins over the initial one"
    );

    let initial = Node::<()> {
        initial_width: Some(120.0),
        initial_height: Some(40.0),
        ..Node::default()
    };
    assert!(
        node_size(&initial)
            == Size {
                width: 120.0,
                height: 40.0
            },
        "initial sizes fill in before a zero box"
    );

    assert!(
        abs_diff_eq!(
            node_size(&Node::<()>::default()).width,
            0.0,
            epsilon = 1e-12
        ),
        "a sizeless node measures zero"
    );
}

#[test]
fn a_missing_parent_leaves_the_node_at_its_position() {
    let orphan = Node::<()> {
        id: "orphan".to_owned(),
        position: Point { x: 30.0, y: 40.0 },
        parent_id: Some("gone".to_owned()),
        measured: Some(Size {
            width: 150.0,
            height: 56.0,
        }),
        ..Node::default()
    };

    let found = absolute_box_of("orphan", &[orphan], Point::default());
    assert!(
        found.is_some_and(|rect| abs_diff_eq!(rect.x, 30.0, epsilon = 1e-12)
            && abs_diff_eq!(rect.y, 40.0, epsilon = 1e-12)),
        "an orphan paints where its payload puts it: got {found:?}"
    );
}
