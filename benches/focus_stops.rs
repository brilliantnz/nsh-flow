//! Selection-toggle cost through the whole flow view: one controller batch
//! flips `selected` on every edge, settled until the view reports it.
//!
//! Why: this guards the focus-stop memo trade-off. A memo over the edges that
//! clones every edge and compares equal keeps its consumers suppressed on
//! each selection change, while rebuilding the focus stops does the rebuild
//! and reconcile work instead. This bench drives the select-all /
//! deselect-all worst case that makes the difference visible: one rewrite of
//! every edge, so the memo does its full clone-and-compare and a rebuild path
//! does its full rebuild-and-reconcile. Compare numbers only before/after on
//! the same machine, with the same command and the same surrounding load.
//!
//! Scene: the mount scene (a chain of `edges + 1` nodes laid out in a grid
//! inside the 900x600 headless viewport, one chain edge between consecutive
//! nodes), with culling off (the view default) so every edge is mounted at
//! every scale.
//!
//! Toggle: read the controller's edges, build one `ControllerEdgeUpdate` per
//! edge with `selected: !current` (the same patch shape the selection commit
//! writes), and apply them in one `update_edges` batch. The view's mirror
//! task then rewrites the edge layer and the committed selection.
//!
//! Injection: the host component registers a `"toggle"` host event whose
//! listener owns the controller and runs the batch, and the bench sends that
//! event with `Headless::send_host_event`. The headless engine runs the app on
//! its own thread, so the controller (`Instance<Controller>`, `Rc`-backed and
//! not `Send`) cannot cross back to the bench; a host event is the supported
//! way to run app code there, and it runs the same `with_mut` call a press
//! handler does. The listener registration is owned by the mount, so it goes
//! with the app.
//!
//! Settle: an `on_selection_change` handler bumps a counter and stores the
//! event's selected-edge count, both rendered as `changes {n} edges {m}`.
//! The counter only increases within one app (1 and 2 in setup, 3..12 in a
//! timed iteration), so every expected string is unique and an earlier frame
//! can never satisfy the wait. Every timed toggle waits for its exact
//! expected text, which proves the controller write ran through the mirror
//! task into the view's committed selection before timing stops.
//! `send_host_event` settles the app (bounded) and `wait_for_within` applies
//! the batches that settle produced.
//!
//! Timed region: setup (mount) is untimed; the timed routine covers the ten
//! toggles plus dropping the app when it returns, matching the mount bench
//! convention.

use std::hint::black_box;
use std::time::Duration;

use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group, criterion_main};
use nsh_base::theme;
use nsh_core::JsonValue;
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_flow::bridge::ControllerEdgeUpdate;
use nsh_flow::{
    Controller, ControllerConfig, ControllerEdge, ControllerEdgePatch, ControllerHandle,
    ControllerNode, EdgeIdFormat, NodeRender, SelectionEvent, nsh_flow_view,
};
use nsh_testing::Headless;

/// The headless viewport width every mount bench uses, in points.
const VIEW_WIDTH: f32 = 900.0;

/// The headless viewport height every mount bench uses, in points.
const VIEW_HEIGHT: f32 = 600.0;

/// The edge scales this bench covers; each scene has `edges + 1` nodes.
const SCALES: [usize; 3] = [100, 1_000, 10_000];

/// Toggles per timed iteration: an even count returns the scene to its
/// start selection, so one iteration is ten full select-all round trips.
const TOGGLES_PER_ITER: usize = 10;

/// How long one toggle may take to reach the readout.
const SETTLE_TIMEOUT: Duration = Duration::from_secs(60);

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

/// The flow view host for one scale, with `edges` chain edges, a `"toggle"`
/// host event, and a readout of the committed selection changes.
fn mount_host(edges: usize) -> impl IntoElement {
    let nodes = edges + 1;
    let mut controller = Controller::new(ControllerConfig {
        node_origin: None,
        initial_nodes: bench_nodes(nodes),
        initial_edges: bench_edges(nodes),
        viewport: None,
        min_zoom: None,
        max_zoom: None,
        translate_extent: None,
        edge_id_format: EdgeIdFormat::Injective,
    });
    controller.set_view_size(f64::from(VIEW_WIDTH), f64::from(VIEW_HEIGHT));

    let flow = Instance::new(controller);

    // The listener runs on the engine's thread, where the controller lives,
    // and owns a second handle of the same instance. The bench only sends the
    // event; the subscription ends with the mount.
    let toggle_flow = flow.clone();
    on_host_event("toggle", move |_data: &JsonValue| {
        toggle_all_edges(&toggle_flow);
    });

    let changes = signal(0_u32);
    let selected_edges = signal(0_usize);

    view()
        .flex_1()
        .flex_col()
        .child(
            text(move || format!("changes {} edges {}", changes.get(), selected_edges.get()))
                .text_color(move || theme().foreground),
        )
        .child(
            nsh_flow_view()
                .controller(Some(ControllerHandle::new(flow)))
                .nodes_draggable(false)
                .render_node(|node: &NodeRender| text(node.label.clone()))
                .on_selection_change(move |event: &SelectionEvent| {
                    changes.update(|count| *count += 1);
                    selected_edges.set(event.edges.len());
                }),
        )
}

/// One monomorphic host component per scale: `Root::of` needs a concrete type.
macro_rules! toggle_host_component {
    ($name:ident, $edges:expr) => {
        #[component]
        fn $name() -> impl IntoElement {
            mount_host($edges)
        }
    };
}

toggle_host_component!(Toggle100Host, 100);
toggle_host_component!(Toggle1kHost, 1_000);
toggle_host_component!(Toggle10kHost, 10_000);

/// Flips `selected` on every edge through one controller batch.
///
/// This is the production commit shape: read the current edges, build the
/// changed patches, then apply them with one `update_edges` (one list rebuild
/// and one notify) instead of one call per edge.
fn toggle_all_edges(flow: &Instance<Controller>) {
    let updates: Vec<ControllerEdgeUpdate> = flow.with(|controller| {
        controller
            .get_edges()
            .into_iter()
            .map(|edge| ControllerEdgeUpdate {
                id: edge.id,
                patch: ControllerEdgePatch {
                    selected: (!edge.selected).into(),
                    ..ControllerEdgePatch::default()
                },
            })
            .collect()
    });

    flow.with_mut(|controller| controller.update_edges(updates));
}

/// Sends one toggle into the app and waits for its readout, `changes` being
/// the expected counter value and `selected` the expected selected edges.
fn toggle_and_settle(app: &mut Headless, changes: u32, selected: usize) {
    app.send_host_event("toggle", JsonValue::Null)
        .expect("the toggle host event is dispatched");

    app.wait_for_within(
        &format!("changes {changes} edges {selected}"),
        SETTLE_TIMEOUT,
    )
    .expect("a toggle settles through the view");
}

/// Starts the headless app for `edges` and self-checks one select-all and one
/// deselect-all toggle against the readout, leaving it at `changes 2`.
fn start_app(edges: usize) -> (Headless, u32) {
    let root = match edges {
        100 => Root::of::<Toggle100Host>(),
        1_000 => Root::of::<Toggle1kHost>(),
        10_000 => Root::of::<Toggle10kHost>(),
        other => unreachable!("focus_stops scales are 100 / 1000 / 10000, got {other}"),
    };

    let mut config = EngineConfig::new(root);
    config.viewport = Size::new(Points(VIEW_WIDTH), Points(VIEW_HEIGHT));
    config.environment.os = nsh_core::platform::Os::Web;
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;

    let mut app = Headless::start(config).expect("headless app starts");
    // A debug build mounts 10k nodes well past the default 5 s wait.
    app.wait_for_within("n0", Duration::from_secs(60))
        .expect("first frame mounts the nodes");

    // Untimed self-check: each toggle must round-trip to the readout before
    // anything is timed, so a broken settle fails here, not inside a sample.
    toggle_and_settle(&mut app, 1, edges);
    toggle_and_settle(&mut app, 2, 0);

    (app, 2)
}

/// The select-all / deselect-all toggle cost, per edge scale.
fn selection_toggle(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("selection_toggle");
    group.sample_size(10);

    for edges in SCALES {
        group.bench_with_input(BenchmarkId::new("edges", edges), &edges, |bench, &edges| {
            bench.iter_batched(
                || start_app(edges),
                |(mut app, mut changes)| {
                    for _ in 0..TOGGLES_PER_ITER {
                        changes += 1;
                        let selected = if changes % 2 == 0 { 0 } else { edges };

                        toggle_and_settle(&mut app, changes, selected);
                    }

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

criterion_group!(focus_stops, selection_toggle);
criterion_main!(focus_stops);
