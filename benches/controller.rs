//! Controller micro-benchmarks (Phase 0 baseline).
//!
//! Covers `Controller::measure` through the public root API: 1,000 ids read
//! from a controller holding 2,000 nodes arranged as nested parent chains.
//! `measure` resolves the graph once per call, so this bench records the cost
//! of reading 1,000 ids from a controller holding 2,000 nodes.
//!
//! The controller is a plain Rust value (`Controller::new(ControllerConfig)`)
//! and needs no NSH harness, so the bench measures the real public entry
//! point rather than a helper underneath it.
//!
//! The bulk benches cover `set_nodes` and `add_nodes` at 1,000 and 10,000
//! fresh nodes through the same public API. Each iteration builds its
//! controller and node batch in the untimed setup, so the timing is the call
//! itself. `bulk_set_nodes` is the baseline that bypasses the changeset;
//! `bulk_add_nodes` exercises `Changeset::add`.

use std::hint::black_box;
use std::time::Duration;

use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group, criterion_main};
use nsh_core::JsonValue;
use nsh_flow::{Controller, ControllerConfig, ControllerNode, ControllerNodePatch};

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

/// A bench count as an `f64` coordinate.
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "bench counts are small exact integers"
)]
fn points_of(value: usize) -> f64 {
    value as f64
}

/// Builds `count` parent-free nodes on a deterministic grid.
fn flat_nodes(count: usize) -> Vec<ControllerNode> {
    (0..count)
        .map(|index| {
            let mut node = controller_node(format!("n{index}"), None);

            node.x = points_of(index % 100) * 10.0;
            node.y = points_of(index / 100) * 10.0;

            node
        })
        .collect()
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

/// Builds the multi-key payload every node carries in the update bench.
///
/// Eight keys, one holding a ~200-byte string, so the bench exercises
/// realistic per-node payload sizes under the per-node `notify_nodes` cost.
#[expect(
    clippy::default_trait_access,
    reason = "serde_json's map type is not nameable from this crate"
)]
fn heavy_payload() -> JsonValue {
    let mut value = JsonValue::Object(Default::default());

    let Some(map) = value.as_object_mut() else {
        return value;
    };

    map.insert("label".to_owned(), JsonValue::from("Bench node"));
    map.insert("kind".to_owned(), JsonValue::from("task"));
    map.insert("description".to_owned(), JsonValue::from("x".repeat(200)));
    map.insert("priority".to_owned(), JsonValue::from(3));
    map.insert("estimate".to_owned(), JsonValue::from(5));
    map.insert("assignee".to_owned(), JsonValue::from("bench"));
    map.insert(
        "tags".to_owned(),
        JsonValue::Array(vec![JsonValue::from("bench"), JsonValue::from("payload")]),
    );
    map.insert("done".to_owned(), JsonValue::from(false));

    value
}

/// Builds the ~1 MiB payload the single-node update bench carries.
///
/// A few keys, one holding a ~1 MiB string, so one extra clone of the
/// payload allocates a megabyte and cannot hide in the timing.
#[expect(
    clippy::default_trait_access,
    reason = "serde_json's map type is not nameable from this crate"
)]
fn large_payload() -> JsonValue {
    let mut value = JsonValue::Object(Default::default());

    let Some(map) = value.as_object_mut() else {
        return value;
    };

    map.insert("label".to_owned(), JsonValue::from("Bench node"));
    map.insert("kind".to_owned(), JsonValue::from("task"));
    map.insert(
        "description".to_owned(),
        JsonValue::from("x".repeat(1024 * 1024)),
    );
    map.insert("done".to_owned(), JsonValue::from(false));

    value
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

/// Measures a `selected`-only `update_node` on 2,000 nodes with heavy payloads.
///
/// The patch sets neither `data` nor `label`, so `resolve_data` pushes no data
/// change; the timing is dominated by `notify_nodes` cloning every node view.
/// This guards the scaled cost; `update_node_selected_large_payload` is the
/// bench that isolates a reintroduced payload clone.
fn update_node_selected(criterion: &mut Criterion) {
    let mut nodes = nested_nodes(NODES, CHAIN);

    let payload = heavy_payload();

    for node in &mut nodes {
        node.data = payload.clone();
    }

    let id = nodes
        .first()
        .expect("nested_nodes builds at least one node")
        .id
        .clone();

    let mut controller = Controller::new(ControllerConfig {
        initial_nodes: nodes,
        ..ControllerConfig::default()
    });

    let patch = ControllerNodePatch {
        selected: true.into(),
        ..ControllerNodePatch::default()
    };

    criterion.bench_function("controller/update_node_selected_2000", |bench| {
        bench.iter(|| {
            controller.update_node(black_box(id.clone()), black_box(patch.clone()));
        });
    });
}

/// Measures a `selected`-only `update_node` on one node with a ~1 MiB payload.
///
/// With a single node, `notify_nodes` clones that node's payload once per
/// call either way, so a second unconditional clone of the current payload
/// (the old `update_node`) roughly doubles the allocation and shows clearly
/// here. The 2,000-node bench hides the same clone under the per-node
/// notify cost. The patch sets neither `data` nor `label`, so the update
/// itself must not clone the payload at all.
fn update_node_selected_large_payload(criterion: &mut Criterion) {
    let mut node = controller_node("n0".to_owned(), None);

    node.data = large_payload();

    let id = node.id.clone();

    let mut controller = Controller::new(ControllerConfig {
        initial_nodes: vec![node],
        ..ControllerConfig::default()
    });

    let patch = ControllerNodePatch {
        selected: true.into(),
        ..ControllerNodePatch::default()
    };

    criterion.bench_function("controller/update_node_selected_large_payload", |bench| {
        bench.iter(|| {
            controller.update_node(black_box(id.clone()), black_box(patch.clone()));
        });
    });
}

/// Measures bulk `set_nodes` with fresh nodes on a fresh controller.
fn bulk_set_nodes(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("controller");

    // Bound the wall time explicitly: `sample_size` alone does not cap how
    // long a bench runs, so the warm-up and measurement budgets keep both
    // counts watchable for a quadratic regression without long runs.
    group.sample_size(10);
    group.warm_up_time(Duration::from_millis(200));
    group.measurement_time(Duration::from_secs(1));

    for count in [1_000_usize, 10_000] {
        let template = flat_nodes(count);

        group.bench_function(BenchmarkId::new("set_nodes", count), |bench| {
            bench.iter_batched(
                || {
                    (
                        Controller::new(ControllerConfig::default()),
                        template.clone(),
                    )
                },
                |(mut controller, nodes)| {
                    controller.set_nodes(nodes);

                    black_box(controller)
                },
                BatchSize::PerIteration,
            );
        });
    }

    group.finish();
}

/// Measures bulk `add_nodes` with fresh nodes on a fresh empty controller.
///
/// Every node is a first add, so this is the path whose cost grew
/// quadratically when each add scanned every queued change id.
fn bulk_add_nodes(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("controller");

    group.sample_size(10);
    group.warm_up_time(Duration::from_millis(200));
    group.measurement_time(Duration::from_secs(1));

    for count in [1_000_usize, 10_000] {
        let template = flat_nodes(count);

        group.bench_function(BenchmarkId::new("add_nodes", count), |bench| {
            bench.iter_batched(
                || {
                    (
                        Controller::new(ControllerConfig::default()),
                        template.clone(),
                    )
                },
                |(mut controller, nodes)| {
                    controller.add_nodes(nodes);

                    black_box(controller)
                },
                BatchSize::PerIteration,
            );
        });
    }

    group.finish();
}

criterion_group!(
    controller,
    measure,
    update_node_selected,
    update_node_selected_large_payload,
    bulk_set_nodes,
    bulk_add_nodes
);
criterion_main!(controller);
