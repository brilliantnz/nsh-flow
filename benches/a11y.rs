//! Keyboard-navigation micro-benchmarks (Phase 0 baseline).
//!
//! Covers `next_node_in_direction` through the public `core::a11y` module
//! over synthetic focus lists at 100 / 500 / 2k nodes, one bench per arrow
//! direction. Focus ids are deterministic (`n{index}`), so every run walks
//! the same list with no RNG and no extra dependency.

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use nsh_flow::core::a11y::{Direction, FocusNode, next_node_in_direction};

#[path = "common.rs"]
mod common;

/// The focus-list scales the plan asks every collection-sized bench to cover.
const SCALES: [usize; 3] = [100, 500, 2000];

/// The arrow directions every a11y bench covers.
const DIRECTIONS: [Direction; 4] = [
    Direction::Left,
    Direction::Right,
    Direction::Up,
    Direction::Down,
];

/// Builds `count` deterministic focus rows: owned ids plus grid coordinates.
fn focus_rows(count: usize) -> Vec<(String, f64, f64)> {
    let mut built = Vec::with_capacity(count);

    for index in 0..count {
        let (x, y) = common::scene_point(index);
        built.push((format!("n{index}"), x, y));
    }

    built
}

/// Lifts owned rows into focus nodes borrowing the row ids.
fn focus_nodes(rows: &[(String, f64, f64)]) -> Vec<FocusNode<'_>> {
    rows.iter()
        .map(|(id, x, y)| FocusNode {
            id: id.as_str(),
            x: *x,
            y: *y,
            width: 100.0,
            height: 50.0,
        })
        .collect()
}

/// The neighbour of the middle node in each direction, per scale.
fn neighbours(criterion: &mut Criterion) {
    for direction in DIRECTIONS {
        for scale in SCALES {
            let rows = focus_rows(scale);
            let built = focus_nodes(&rows);
            let from = format!("n{}", scale / 2);
            let id = BenchmarkId::new(
                "a11y/next_node_in_direction",
                format!("{direction:?}/{scale}"),
            );

            criterion.bench_with_input(id, &scale, |bench, _| {
                bench.iter(|| {
                    black_box(next_node_in_direction(
                        black_box(&built),
                        black_box(from.as_str()),
                        black_box(direction),
                    ));
                });
            });
        }
    }
}

criterion_group!(a11y, neighbours);
criterion_main!(a11y);
