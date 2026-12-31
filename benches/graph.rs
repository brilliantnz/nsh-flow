//! Graph micro-benchmarks (Phase 0 baseline).
//!
//! Covers `get_nodes_bounds`, `get_outgoers` / `get_incomers`, and
//! `get_connected_edges` through the crate's public root API only, at
//! 100 / 500 / 2k nodes with a matching edge chain.

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use nsh_flow::core::viewport::Point;
use nsh_flow::{
    Edge, Node, Size, get_connected_edges, get_incomers, get_nodes_bounds, get_outgoers,
};

#[path = "common.rs"]
mod common;

/// The node scales the plan asks every graph bench to cover.
const SCALES: [usize; 3] = [100, 500, 2000];

/// Builds `count` deterministic nodes with measured sizes, plus a chain of
/// `count` edges linking each node to its successor.
fn fixtures(count: usize) -> (Vec<Node<()>>, Vec<Edge<()>>) {
    let mut built_nodes = Vec::with_capacity(count);
    let mut built_edges = Vec::with_capacity(count);

    for index in 0..count {
        let (x, y) = common::scene_point(index);

        built_nodes.push(Node {
            id: format!("n{index}"),
            position: Point { x, y },
            measured: Some(Size {
                width: 150.0,
                height: 56.0,
            }),
            ..Default::default()
        });
        built_edges.push(Edge {
            id: format!("e{index}"),
            source: format!("n{index}"),
            target: format!("n{}", (index + 1) % count.max(1)),
            ..Default::default()
        });
    }

    (built_nodes, built_edges)
}

/// The union bounds of every node, per scale.
fn bounds(criterion: &mut Criterion) {
    for scale in SCALES {
        let (built_nodes, _) = fixtures(scale);

        criterion.bench_with_input(
            BenchmarkId::new("graph/get_nodes_bounds", scale),
            &scale,
            |bench, _| {
                bench.iter(|| {
                    black_box(get_nodes_bounds(
                        black_box(&built_nodes),
                        black_box(Point::default()),
                    ));
                });
            },
        );
    }
}

/// The outgoers and incomers of a middle node, per scale.
fn neighbours(criterion: &mut Criterion) {
    for scale in SCALES {
        let (built_nodes, built_edges) = fixtures(scale);
        let middle = format!("n{}", scale / 2);

        criterion.bench_with_input(
            BenchmarkId::new("graph/get_outgoers", scale),
            &scale,
            |bench, _| {
                bench.iter(|| {
                    black_box(get_outgoers(
                        black_box(middle.as_str()),
                        black_box(&built_nodes),
                        black_box(&built_edges),
                    ));
                });
            },
        );
        criterion.bench_with_input(
            BenchmarkId::new("graph/get_incomers", scale),
            &scale,
            |bench, _| {
                bench.iter(|| {
                    black_box(get_incomers(
                        black_box(middle.as_str()),
                        black_box(&built_nodes),
                        black_box(&built_edges),
                    ));
                });
            },
        );
    }
}

/// The edges touching the first half of the nodes, per scale.
fn connected(criterion: &mut Criterion) {
    for scale in SCALES {
        let (built_nodes, built_edges) = fixtures(scale);
        let half = scale / 2;

        criterion.bench_with_input(
            BenchmarkId::new("graph/get_connected_edges", scale),
            &scale,
            |bench, _| {
                bench.iter(|| {
                    black_box(get_connected_edges(
                        black_box(&built_nodes[..half]),
                        black_box(&built_edges),
                    ));
                });
            },
        );
    }
}

criterion_group!(graph, bounds, neighbours, connected);
criterion_main!(graph);
