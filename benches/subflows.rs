//! Sub-flow placement micro-benchmarks (Phase 0 baseline).
//!
//! Covers `absolute_boxes`, `node_size`, and `absolute_box_of` through the
//! crate's public root API only, over synthetic forests whose leaves sit at
//! depths 1 / 3 / 8. Each stack is a root with `depth` nested children, so
//! the benches measure chain resolution without any view tree.
//!
//! `expand_chain` covers the parent-expansion path on a single deep chain:
//! `absolute_boxes` with `expand_parent` off and on at chain depths up to
//! 1,000, which the shallow `forest` benches cannot see.

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use nsh_flow::core::subflows::{PlacementNode, absolute_box_of, absolute_boxes, node_size};
use nsh_flow::core::viewport::Point;
use nsh_flow::{Node, Size};

#[path = "common.rs"]
mod common;

/// The stack counts the plan asks every collection-sized bench to cover.
const SCALES: [usize; 3] = [100, 500, 2000];

/// The nesting depths every sub-flow bench covers.
const DEPTHS: [usize; 3] = [1, 3, 8];

/// The chain depths the expansion bench covers, up to a deep chain that
/// exposes the quadratic ordering pass.
const CHAIN_DEPTHS: [usize; 4] = [8, 64, 256, 1000];

/// Builds `stacks` parent chains of `depth` nested children each.
///
/// Every node carries a measured size; positions are fixed modular values so
/// every run resolves the same forest with no RNG and no extra dependency.
fn forest(stacks: usize, depth: usize) -> Vec<Node<()>> {
    let mut built = Vec::with_capacity(stacks.saturating_mul(depth.saturating_add(1)));

    for stack in 0..stacks {
        let (base_x, base_y) = common::scene_point(stack);
        let mut parent: Option<String> = None;

        for level in 0..=depth {
            let id = format!("s{stack}l{level}");

            built.push(Node {
                id: id.clone(),
                position: Point {
                    x: base_x
                        + f64::from(u32::try_from(level).expect("levels fit in a u32")) * 10.0,
                    y: base_y + 5.0,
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
    }

    built
}

/// Builds one parent chain of `depth` links (depth + 1 nodes).
///
/// Every node carries a measured size and a fixed small offset from its
/// parent. With `expand_parent`, every node grows to hold its direct child,
/// which exercises the expansion pass along the whole chain; without it, the
/// chain has no expanding node at all.
fn chain(depth: usize, expand_parent: bool) -> Vec<Node<()>> {
    let mut built = Vec::with_capacity(depth.saturating_add(1));
    let mut parent: Option<String> = None;

    for level in 0..=depth {
        let id = format!("c{level}");

        built.push(Node {
            id: id.clone(),
            position: Point { x: 10.0, y: 5.0 },
            measured: Some(Size {
                width: 150.0,
                height: 56.0,
            }),
            parent_id: parent,
            expand_parent,
            ..Default::default()
        });
        parent = Some(id);
    }

    built
}

/// Resolves every box in the forest, per depth and stack scale.
fn boxes(criterion: &mut Criterion) {
    for depth in DEPTHS {
        for scale in SCALES {
            let built = forest(scale, depth);
            let id = BenchmarkId::new("subflows/absolute_boxes", format!("depth{depth}/{scale}"));

            criterion.bench_with_input(id, &scale, |bench, _| {
                bench.iter(|| {
                    let placements: Vec<_> = black_box(&built)
                        .iter()
                        .map(PlacementNode::placement)
                        .collect();
                    black_box(absolute_boxes(
                        black_box(&placements),
                        black_box(Point::default()),
                    ));
                });
            });
        }
    }
}

/// Resolves one deep chain with the expansion pass off and on.
fn expand_chain(criterion: &mut Criterion) {
    for expand in [false, true] {
        for depth in CHAIN_DEPTHS {
            let built = chain(depth, expand);
            let mode = if expand { "expand" } else { "flat" };
            let id = BenchmarkId::new("subflows/expand_chain", format!("{mode}/depth{depth}"));

            criterion.bench_with_input(id, &depth, |bench, _| {
                bench.iter(|| {
                    let placements: Vec<_> = black_box(&built)
                        .iter()
                        .map(PlacementNode::placement)
                        .collect();
                    black_box(absolute_boxes(
                        black_box(&placements),
                        black_box(Point::default()),
                    ));
                });
            });
        }
    }
}

/// Looks up one deep leaf per forest, per depth and stack scale.
fn boxed(criterion: &mut Criterion) {
    for depth in DEPTHS {
        for scale in SCALES {
            let built = forest(scale, depth);
            let leaf = format!("s{}l{depth}", scale.saturating_sub(1));
            let id = BenchmarkId::new("subflows/absolute_box_of", format!("depth{depth}/{scale}"));

            criterion.bench_with_input(id, &scale, |bench, _| {
                bench.iter(|| {
                    black_box(absolute_box_of(
                        black_box(leaf.as_str()),
                        black_box(&built),
                        black_box(Point::default()),
                    ));
                });
            });
        }
    }
}

/// Reads every node's size, per depth and stack scale.
fn sizes(criterion: &mut Criterion) {
    for depth in DEPTHS {
        for scale in SCALES {
            let built = forest(scale, depth);
            let id = BenchmarkId::new("subflows/node_size", format!("depth{depth}/{scale}"));

            criterion.bench_with_input(id, &scale, |bench, _| {
                bench.iter(|| {
                    let mut sink = 0.0;

                    for node in black_box(&built) {
                        let size = node_size(black_box(node));
                        sink += size.width + size.height;
                    }

                    black_box(sink);
                });
            });
        }
    }
}

criterion_group!(subflows, boxes, expand_chain, boxed, sizes);
criterion_main!(subflows);
