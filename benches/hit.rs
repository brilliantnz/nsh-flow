//! Handle-registry hit-testing micro-benchmarks (Phase 0 baseline).
//!
//! Covers the `core::hit` helpers through the public `core::hit` module and
//! the crate root: `get_closest_handle` over a synthetic registry,
//! `connection_valid` rule evaluation, `creates_cycle`, and
//! `get_intersecting_nodes` at 100 / 500 / 2k nodes. The edge-distance
//! helpers (`distance_to_bezier`, `distance_to_edge`, `closest_edge`) live in
//! `benches/select.rs`. Criterion reports per-query nanoseconds directly.

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use nsh_flow::core::hit::{
    ConnectionMode, ConnectionRule, HandleKind, RegisteredHandle, connection_valid, creates_cycle,
    get_closest_handle,
};
use nsh_flow::core::viewport::{Point, Rect};
use nsh_flow::{FlowPosition, IntersectionMode, Node, Size, get_intersecting_nodes};

#[path = "common.rs"]
mod common;

/// The node scales the plan asks every hit bench to cover.
const SCALES: [usize; 3] = [100, 500, 2000];

/// Builds `count` deterministic nodes with measured sizes.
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

/// Builds a synthetic handle registry: two handles per node on a grid.
fn handles(count: usize) -> Vec<RegisteredHandle> {
    let mut built = Vec::with_capacity(count.saturating_mul(2));

    for index in 0..count {
        let (x, y) = common::scene_point(index);

        for (kind, side) in [
            (HandleKind::Source, FlowPosition::Right),
            (HandleKind::Target, FlowPosition::Left),
        ] {
            built.push(RegisteredHandle {
                node_id: format!("n{index}"),
                id: None,
                kind,
                position: side,
                rect: Rect {
                    x: x - 3.0,
                    y: y - 3.0,
                    width: 6.0,
                    height: 6.0,
                },
            });
        }
    }

    built
}

/// The nearest handle to the query within the radius, per registry scale.
fn closest_handle(criterion: &mut Criterion) {
    let point = Point { x: 450.0, y: 305.0 };

    for scale in SCALES {
        let registry = handles(scale);
        let from = registry
            .first()
            .expect("the registry holds two handles per node");

        criterion.bench_with_input(
            BenchmarkId::new("hit/get_closest_handle", scale),
            &scale,
            |bench, _| {
                bench.iter(|| {
                    black_box(get_closest_handle(
                        black_box(point),
                        black_box(20.0),
                        black_box(&registry),
                        black_box(from),
                    ));
                });
            },
        );
    }
}

/// The rule evaluation for a proposed connection over an edge chain.
fn rules(criterion: &mut Criterion) {
    let registry = handles(2);
    let (from, to) = (
        registry
            .first()
            .expect("the registry holds a source handle"),
        registry.get(1).expect("the registry holds a target handle"),
    );
    let rule = ConnectionRule {
        mode: ConnectionMode::Strict,
        ..ConnectionRule::default()
    };

    for scale in SCALES {
        let owned: Vec<(String, String)> = (0..scale)
            .map(|index| (format!("n{index}"), format!("n{}", index + 1)))
            .collect();
        let pairs: Vec<(&str, &str)> = owned
            .iter()
            .map(|(from, to)| (from.as_str(), to.as_str()))
            .collect();

        criterion.bench_with_input(
            BenchmarkId::new("hit/connection_valid", scale),
            &scale,
            |bench, _| {
                bench.iter(|| {
                    black_box(connection_valid(
                        black_box(&rule),
                        black_box(None),
                        black_box(from),
                        black_box(to),
                        black_box(None),
                        black_box(None),
                        black_box(&pairs),
                        black_box(0),
                    ));
                });
            },
        );
    }
}

/// The cycle check over a chain of `scale` edges plus one back edge.
fn cycle(criterion: &mut Criterion) {
    for scale in SCALES {
        let owned: Vec<(String, String)> = (0..scale)
            .map(|index| (format!("n{index}"), format!("n{}", index + 1)))
            .collect();
        let pairs: Vec<(&str, &str)> = owned
            .iter()
            .map(|(from, to)| (from.as_str(), to.as_str()))
            .collect();
        let last = format!("n{scale}");

        criterion.bench_with_input(
            BenchmarkId::new("hit/creates_cycle", scale),
            &scale,
            |bench, _| {
                bench.iter(|| {
                    black_box(creates_cycle(
                        black_box(&pairs),
                        black_box(last.as_str()),
                        black_box("n0"),
                    ));
                });
            },
        );
    }
}

/// The nodes intersecting a center query box, per scale.
fn intersecting(criterion: &mut Criterion) {
    let area = Rect {
        x: 300.0,
        y: 200.0,
        width: 300.0,
        height: 200.0,
    };

    for scale in SCALES {
        let built = nodes(scale);

        criterion.bench_with_input(
            BenchmarkId::new("hit/get_intersecting_nodes", scale),
            &scale,
            |bench, _| {
                bench.iter(|| {
                    black_box(get_intersecting_nodes(
                        black_box(area),
                        black_box(&built),
                        black_box(Point::default()),
                        black_box(IntersectionMode::Partial),
                    ));
                });
            },
        );
    }
}

criterion_group!(hit, closest_handle, rules, cycle, intersecting);
criterion_main!(hit);
