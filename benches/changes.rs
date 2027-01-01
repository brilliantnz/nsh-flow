//! Changeset micro-benchmarks (Phase 0 baseline).
//!
//! Covers `NodeChangeset` / `EdgeChangeset` through the crate's public root
//! API only: `add` / `add_all` queueing and `to_changes` / `apply_to`
//! reads are measured separately so queueing cost never hides apply cost.
//! Fixtures are deterministic synthetic nodes and edges at 1 / 100 / 500 /
//! 2000 entries; every per-iteration clone is part of the measured `add`
//! path and is noted, not hidden.
//!
//! `node_apply_to_large_payload` applies a one-element changeset over 2,000
//! nodes whose payloads are multi-key maps, so the per-element clone in the
//! apply loop copies real data even though one element changes.

use std::hint::black_box;

use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group, criterion_main};
use nsh_flow::core::viewport::Point;
use nsh_flow::{
    Edge, EdgeChange, EdgeChangeset, ElementData, Node, NodeChange, NodeChangeset, Size,
};

#[path = "common.rs"]
mod common;

/// The entry scales the plan asks every collection-sized bench to cover.
const SCALES: [usize; 4] = [1, 100, 500, 2000];

/// Builds `count` deterministic synthetic nodes with measured sizes.
fn nodes(count: usize) -> Vec<Node<()>> {
    let mut built = Vec::with_capacity(count);

    for index in 0..count {
        let (x, y) = common::scene_point(index);

        built.push(Node {
            id: format!("n{index}"),
            position: Point { x, y },
            measured: Some(Size {
                width: 150.0,
                height: 56.0,
            }),
            ..Default::default()
        });
    }

    built
}

/// Builds `count` deterministic synthetic edges chaining the node ids.
fn edges(count: usize) -> Vec<Edge<()>> {
    (0..count)
        .map(|index| Edge {
            id: format!("e{index}"),
            source: format!("n{index}"),
            target: format!("n{}", (index + 1) % count.max(1)),
            ..Default::default()
        })
        .collect()
}

/// A payload with many keys, so cloning one copies real data.
#[derive(Debug, Clone, PartialEq, Default)]
struct Payload(Vec<(String, String)>);

impl ElementData for Payload {
    fn merge(&self, patch: &Self) -> Self {
        let mut merged = self.clone();

        for (key, value) in &patch.0 {
            match merged.0.iter_mut().find(|(existing, _)| existing == key) {
                Some(entry) => entry.1.clone_from(value),
                None => merged.0.push((key.clone(), value.clone())),
            }
        }

        merged
    }
}

/// Builds a payload with `keys` deterministic string pairs.
fn payload(keys: usize) -> Payload {
    Payload(
        (0..keys)
            .map(|key| {
                (
                    format!("key{key}"),
                    format!("value-{key}-{}", "x".repeat(48)),
                )
            })
            .collect(),
    )
}

/// Builds `count` nodes each carrying a `keys`-entry payload.
fn payload_nodes(count: usize, keys: usize) -> Vec<Node<Payload>> {
    let mut built = Vec::with_capacity(count);

    for index in 0..count {
        let (x, y) = common::scene_point(index);

        built.push(Node {
            id: format!("n{index}"),
            position: Point { x, y },
            data: payload(keys),
            measured: Some(Size {
                width: 150.0,
                height: 56.0,
            }),
            ..Default::default()
        });
    }

    built
}

/// Position changes moving every fixture node by a fixed delta.
fn node_moves(built: &[Node<()>]) -> Vec<NodeChange<()>> {
    built
        .iter()
        .enumerate()
        .map(|(index, node)| {
            let seed = u32::try_from(index).expect("the changeset scales fit in a u32");

            NodeChange::Position {
                id: node.id.clone(),
                position: Some(Point {
                    x: node.position.x + f64::from(seed % 40),
                    y: node.position.y + f64::from(seed % 20),
                }),
                dragging: Some(false),
            }
        })
        .collect()
}

/// Selection changes toggling every fixture edge.
fn edge_toggles(built: &[Edge<()>]) -> Vec<EdgeChange<()>> {
    built
        .iter()
        .enumerate()
        .map(|(index, edge)| EdgeChange::Select {
            id: edge.id.clone(),
            selected: index % 2 == 0,
        })
        .collect()
}

/// Queues one position change per node; cloning the change list per iteration
/// is the measured `add` path, not setup hiding.
fn node_add(criterion: &mut Criterion) {
    for scale in SCALES {
        let built = nodes(scale);
        let moves = node_moves(&built);

        criterion.bench_with_input(
            BenchmarkId::new("changes/node_add", scale),
            &scale,
            |bench, _| {
                bench.iter(|| {
                    let mut changeset = NodeChangeset::new();

                    for change in black_box(&moves) {
                        changeset.add(black_box(change.clone()));
                    }

                    black_box(changeset);
                });
            },
        );
    }
}

/// Applies a prebuilt move changeset to the fixture nodes.
fn node_apply(criterion: &mut Criterion) {
    for scale in SCALES {
        let built = nodes(scale);
        let mut changeset = NodeChangeset::new();
        changeset.add_all(node_moves(&built));

        criterion.bench_with_input(
            BenchmarkId::new("changes/node_apply_to", scale),
            &scale,
            |bench, _| {
                bench.iter(|| {
                    black_box(changeset.apply_to(black_box(&built)));
                });
            },
        );
    }
}

/// Applies a one-element changeset over 2,000 nodes with large payloads.
///
/// The apply loop clones every element, so each iteration copies 2,000
/// multi-key payloads even though only one element changes.
fn node_apply_large_payload(criterion: &mut Criterion) {
    let built = payload_nodes(2000, 64);
    let mut changeset = NodeChangeset::<Payload>::new();
    changeset.add(NodeChange::Select {
        id: built[0].id.clone(),
        selected: true,
    });

    criterion.bench_function("changes/node_apply_to_large_payload", |bench| {
        bench.iter(|| black_box(changeset.apply_to(black_box(&built))));
    });
}

/// Applies the same one-element changeset to an owned node list.
///
/// The fresh list is setup, excluded from the timing: the owned path exists
/// for callers that already own their elements, so it never clones them.
fn node_apply_large_payload_owned(criterion: &mut Criterion) {
    let built = payload_nodes(2000, 64);
    let mut changeset = NodeChangeset::<Payload>::new();
    changeset.add(NodeChange::Select {
        id: built[0].id.clone(),
        selected: true,
    });

    criterion.bench_function("changes/node_apply_to_owned_large_payload", |bench| {
        bench.iter_batched(
            || built.clone(),
            |elements| black_box(changeset.apply_to_owned(elements)),
            BatchSize::PerIteration,
        );
    });
}

/// Reads back the queued node changes.
fn node_changes(criterion: &mut Criterion) {
    for scale in SCALES {
        let built = nodes(scale);
        let mut changeset = NodeChangeset::new();
        changeset.add_all(node_moves(&built));

        criterion.bench_with_input(
            BenchmarkId::new("changes/node_to_changes", scale),
            &scale,
            |bench, _| {
                bench.iter(|| {
                    black_box(changeset.to_changes());
                });
            },
        );
    }
}

/// Queues one selection change per edge, as for the nodes.
fn edge_add(criterion: &mut Criterion) {
    for scale in SCALES {
        let built = edges(scale);
        let toggles = edge_toggles(&built);

        criterion.bench_with_input(
            BenchmarkId::new("changes/edge_add", scale),
            &scale,
            |bench, _| {
                bench.iter(|| {
                    let mut changeset = EdgeChangeset::new();

                    for change in black_box(&toggles) {
                        changeset.add(black_box(change.clone()));
                    }

                    black_box(changeset);
                });
            },
        );
    }
}

/// Applies a prebuilt toggle changeset to the fixture edges.
fn edge_apply(criterion: &mut Criterion) {
    for scale in SCALES {
        let built = edges(scale);
        let mut changeset = EdgeChangeset::new();
        changeset.add_all(edge_toggles(&built));

        criterion.bench_with_input(
            BenchmarkId::new("changes/edge_apply_to", scale),
            &scale,
            |bench, _| {
                bench.iter(|| {
                    black_box(changeset.apply_to(black_box(&built)));
                });
            },
        );
    }
}

criterion_group!(
    changes,
    node_add,
    node_apply,
    node_apply_large_payload,
    node_apply_large_payload_owned,
    node_changes,
    edge_add,
    edge_apply
);
criterion_main!(changes);
