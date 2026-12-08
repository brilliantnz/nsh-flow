//! Sub-flow placement micro-benchmarks (Phase 0 baseline).
//!
//! Covers `absolute_boxes`, `node_size`, and `absolute_box_of` through the
//! crate's public root API only, over synthetic forests whose leaves sit at
//! depths 1 / 3 / 8. Each stack is a root with `depth` nested children, so
//! the benches measure chain resolution without any view tree.

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use nsh_flow::core::subflows::{PlacementNode, absolute_box_of, absolute_boxes, node_size};
use nsh_flow::{Node, Point, Size};

#[path = "common.rs"]
mod common;

/// The stack counts the plan asks every collection-sized bench to cover.
const SCALES: [usize; 3] = [100, 500, 2000];

/// The nesting depths every sub-flow bench covers.
const DEPTHS: [usize; 3] = [1, 3, 8];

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

criterion_group!(subflows, boxes, boxed, sizes);
criterion_main!(subflows);
