//! Mount, teardown, and rebuild cost of the node and edge islands.
//!
//! The scene is a chain of `count` nodes (and `count - 1` edges) laid out
//! inside the 900x600 headless viewport. Culling is off (the view default), so
//! every island builds every node and edge: the worst case for their builders.
//! Measured through the headless engine like a real app mount:
//!
//! - mount: `Headless::start` plus the first frame containing a node label
//! - rebuild: one pane drag, which commits a new viewport and re-runs the
//!   island builders, plus one committed screen read
//! - teardown: dropping the `Headless` app
//!
//! These numbers guard the two O(n * visible) / O(nodes * edges) scans that
//! used to dominate mounting at 10k nodes: regressing either shows up here
//! first.

use std::hint::black_box;
use std::time::{Duration, Instant};

use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group, criterion_main};
use nsh_core::JsonValue;
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_flow::{
    Controller, ControllerConfig, ControllerEdge, ControllerHandle, ControllerNode, EdgeIdFormat,
    NodeRender, nsh_flow_view,
};
use nsh_testing::{DragOptions, Headless};

/// The headless viewport width every mount bench uses, in points.
const VIEW_WIDTH: f32 = 900.0;

/// The headless viewport height every mount bench uses, in points.
const VIEW_HEIGHT: f32 = 600.0;

/// The node scales every mount bench covers.
const COUNTS: [usize; 3] = [100, 1_000, 10_000];

/// A bench count as the scene's `f64` coordinate.
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "bench counts are small exact integers"
)]
fn points_of(value: usize) -> f64 {
    value as f64
}

/// The grid column count for `count` nodes at the view's 3:2 aspect.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "bench counts are small positive integers"
)]
fn grid_cols(count: usize) -> usize {
    ((count as f64 * 1.5).sqrt().ceil() as usize).max(1)
}

/// Deterministic grid layout fitting every node inside the 900x600 view.
fn bench_nodes(count: usize) -> Vec<ControllerNode> {
    let cols = grid_cols(count);
    let rows = count.div_ceil(cols).max(1);
    // The scene keeps a 10-point margin on each side of the viewport.
    let cell_w = (f64::from(VIEW_WIDTH) - 20.0) / points_of(cols);
    let cell_h = (f64::from(VIEW_HEIGHT) - 20.0) / points_of(rows);

    (0..count)
        .map(|index| ControllerNode {
            id: format!("n{index}"),
            x: points_of(index % cols) * cell_w,
            y: points_of(index / cols) * cell_h,
            width: Some(150.0),
            height: Some(56.0),
            selected: false,
            label: Some(format!("n{index}")),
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
            parent_id: None,
            extent: None,
            expand_parent: false,
            origin: None,
            initial_width: None,
            initial_height: None,
        })
        .collect()
}

/// A chain of `count - 1` edges linking the bench nodes in id order.
fn bench_edges(count: usize) -> Vec<ControllerEdge> {
    (0..count.saturating_sub(1))
        .map(|index| ControllerEdge {
            id: format!("e{index}"),
            source: format!("n{index}"),
            target: format!("n{}", index + 1),
            source_handle: None,
            target_handle: None,
            selected: false,
            data: JsonValue::Null,
            ..ControllerEdge::default()
        })
        .collect()
}

/// The flow view host for one scale, with every node and edge mounted.
fn mount_host(count: usize) -> impl IntoElement {
    let mut controller = Controller::new(ControllerConfig {
        node_origin: None,
        initial_nodes: bench_nodes(count),
        initial_edges: bench_edges(count),
        viewport: None,
        min_zoom: None,
        max_zoom: None,
        translate_extent: None,
        edge_id_format: EdgeIdFormat::Injective,
    });
    controller.set_view_size(f64::from(VIEW_WIDTH), f64::from(VIEW_HEIGHT));

    let flow = Instance::new(controller);

    view().flex_1().child(
        nsh_flow_view()
            .controller(Some(ControllerHandle::new(flow)))
            // Nodes disabled so a drag on one falls through to the canvas
            // pan even where a node covers the grab point at dense scales.
            .nodes_draggable(false)
            .render_node(|node: &NodeRender| text(node.label.clone())),
    )
}

/// One monomorphic host component per scale: `Root::of` needs a concrete type.
macro_rules! mount_host_component {
    ($name:ident, $count:expr) => {
        #[component]
        fn $name() -> impl IntoElement {
            mount_host($count)
        }
    };
}

mount_host_component!(Mount100Host, 100);
mount_host_component!(Mount1kHost, 1_000);
mount_host_component!(Mount10kHost, 10_000);

/// Starts the headless app for `count` and waits for its first node frame.
fn start_app(count: usize) -> Headless {
    let root = match count {
        100 => Root::of::<Mount100Host>(),
        1_000 => Root::of::<Mount1kHost>(),
        10_000 => Root::of::<Mount10kHost>(),
        other => unreachable!("mount_islands scales are 100 / 1000 / 10000, got {other}"),
    };

    let mut config = EngineConfig::new(root);
    config.viewport = Size::new(Points(VIEW_WIDTH), Points(VIEW_HEIGHT));
    config.environment.os = nsh_core::platform::Os::Web;
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;

    let mut app = Headless::start(config).expect("headless app starts");
    // A debug build mounts 10k nodes well past the default 5 s wait.
    app.wait_for_within("n0", Duration::from_secs(60))
        .expect("first frame mounts the nodes");
    app
}

/// Mount cost: app start plus the first frame that shows a node label,
/// including the scene-vector construction.
fn mount(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("mount");
    group.sample_size(10);

    for count in COUNTS {
        group.bench_with_input(BenchmarkId::new("nodes", count), &count, |bench, &count| {
            bench.iter_custom(|iterations| {
                let mut total = Duration::ZERO;

                for _ in 0..iterations {
                    let started = Instant::now();
                    let app = start_app(count);
                    total += started.elapsed();

                    black_box(app.screen().texts().len());
                    drop(app);
                }

                total
            });
        });
    }

    group.finish();
}

/// Teardown cost: dropping a fully mounted app.
fn teardown(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("teardown");
    group.sample_size(10);

    for count in COUNTS {
        group.bench_with_input(BenchmarkId::new("nodes", count), &count, |bench, &count| {
            bench.iter_batched(
                || start_app(count),
                |app| {
                    drop(app);
                },
                // Setup mounts a full scene per iteration; SmallInput keeps
                // the per-sample setup count explicit for the 10k case.
                BatchSize::SmallInput,
            );
        });
    }

    group.finish();
}

/// Rebuild cost: one pane drag committing a new viewport, plus a screen read.
fn rebuild(criterion: &mut Criterion) {
    // A pane drag commits a new viewport; the islands read the viewport, so
    // the drag re-runs their builders.
    let mut group = criterion.benchmark_group("rebuild_pan_drag");
    group.sample_size(10);

    for count in COUNTS {
        group.bench_with_input(BenchmarkId::new("nodes", count), &count, |bench, &count| {
            bench.iter_batched(
                || start_app(count),
                |mut app| {
                    // 10pt exceeds the default 1pt pane-drag threshold, so
                    // this commits a viewport.
                    app.drag("flow", point(px(10.0), px(0.0)), DragOptions::default())
                        .expect("pane drag dispatches");
                    black_box(app.screen().texts().len());
                },
                // Setup mounts a full scene per iteration; SmallInput keeps
                // the per-sample setup count explicit for the 10k case.
                BatchSize::SmallInput,
            );
        });
    }

    group.finish();
}

criterion_group!(mount_islands, mount, teardown, rebuild);
criterion_main!(mount_islands);
