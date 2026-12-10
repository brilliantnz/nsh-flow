//! Controller micro-benchmarks (Phase 0 baseline).
//!
//! Covers `Controller::measure` through the public root API: 1,000 ids read
//! from a controller holding 2,000 nodes arranged as nested parent chains.
//! `measure` resolves each id through the sub-flow resolver today, so this
//! bench records the repeated-resolution cost before it is removed.
//!
//! The controller is a plain Rust value (`Controller::new(ControllerConfig)`)
//! and needs no NSH harness, so the bench measures the real public entry
//! point rather than a helper underneath it.

use std::hint::black_box;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use nsh_core::JsonValue;
use nsh_flow::{Controller, ControllerConfig, ControllerNode};

/// Node count the controller starts with.
const NODES: usize = 2000;

/// Links per nested chain; the nodes split into chains of this depth.
const CHAIN: usize = 20;

/// Builds one controller node at a small offset from its parent.
fn controller_node(id: String, parent_id: Option<String>) -> ControllerNode {
    ControllerNode {
        id,
        x: 10.0,
        y: 5.0,
        width: None,
        height: None,
        selected: false,
        label: None,
        draggable: None,
        kind: None,
        data: JsonValue::Null,
        hidden: false,
        connectable: None,
        selectable: None,
        deletable: None,
        focusable: None,
        dragging: false,
        resizing: false,
        z_index: None,
        source_position: None,
        target_position: None,
        aria_label: None,
        aria_role: None,
        parent_id,
        extent: None,
        expand_parent: false,
        origin: None,
        initial_width: Some(150.0),
        initial_height: Some(56.0),
    }
}

/// Builds `count` nodes as chains of `chain` links, each chain rooted.
fn nested_nodes(count: usize, chain: usize) -> Vec<ControllerNode> {
    let mut built = Vec::with_capacity(count);

    for index in 0..count {
        let parent = (index % chain != 0).then(|| format!("n{}", index - 1));

        built.push(controller_node(format!("n{index}"), parent));
    }

    built
}

/// Measures half the nodes of a controller holding nested chains.
fn measure(criterion: &mut Criterion) {
    let nodes = nested_nodes(NODES, CHAIN);
    let ids: Vec<String> = nodes
        .iter()
        .step_by(2)
        .map(|node| node.id.clone())
        .collect();
    let controller = Controller::new(ControllerConfig {
        initial_nodes: nodes,
        ..ControllerConfig::default()
    });

    criterion.bench_function("controller/measure_1000_of_2000", |bench| {
        bench.iter_batched(
            || black_box(ids.clone()),
            |sample| black_box(controller.measure(sample)),
            BatchSize::SmallInput,
        );
    });
}

criterion_group!(controller, measure);
criterion_main!(controller);
