//! Per-frame reporting cost of a headless `NshFlowView` with no handlers.
//!
//! The presence gate in the view skips live `NodeDrag`/`SelectionDrag` payload
//! building and `Move` reports when the host registered no handler for the
//! component's events. These benches measure that path end to end in a real
//! headless view: mount (untimed setup), then one pointer drag whose frames
//! run the follow loops. A multi-selection drag carries every node, so the
//! skipped payload is a full node list per frame rather than one small event.
//!
//! The scene is fixed: [`NODES`] selected nodes in a grid inside the 900x600
//! headless viewport. The node-drag case presses one selected node (the whole
//! selection follows); the pan case disables node dragging so the same press
//! point pans the pane instead.

use std::hint::black_box;

use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group, criterion_main};
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_flow::{NodeRender, nsh_flow_view};
use nsh_testing::{DragOptions, Headless};

/// The headless viewport width every case uses, in points.
const VIEW_WIDTH: f32 = 900.0;

/// The headless viewport height every case uses, in points.
const VIEW_HEIGHT: f32 = 600.0;

/// The selected nodes a drag carries.
const NODES: usize = 60;

/// The drag distance, in points: ten display frames at the driver's ten
/// points per frame.
const DRAG: f32 = 100.0;

/// Grid columns for [`NODES`] nodes at the view's 3:2 aspect.
const COLS: usize = 10;

/// A node box the grid leaves room for.
const NODE_WIDTH: f64 = 70.0;

const NODE_HEIGHT: f64 = 30.0;

/// One node per grid cell, all selected so a press drags the whole set.
fn scene_nodes() -> Vec<NodeRender> {
    (0..NODES)
        .map(|index| {
            let col = index % COLS;
            let row = index / COLS;
            let mut node = NodeRender::new(
                format!("n{index}"),
                10.0 + f64::from(u32::try_from(col).expect("columns fit a u32")) * 85.0,
                10.0 + f64::from(u32::try_from(row).expect("rows fit a u32")) * 85.0,
                format!("Node {index}"),
            );
            node.width = Some(NODE_WIDTH);
            node.height = Some(NODE_HEIGHT);
            node.selected = true;
            node
        })
        .collect()
}

/// The host component for `draggable`: the scene, its node renderer, and no
/// event handlers at all, so the presence gate stays closed.
macro_rules! gate_host {
    ($name:ident, $draggable:expr) => {
        #[component]
        fn $name() -> impl IntoElement {
            view().flex_1().child(
                nsh_flow_view()
                    .nodes(scene_nodes())
                    .nodes_draggable($draggable)
                    .render_node(|node: &NodeRender| text(node.label.clone())),
            )
        }
    };
}

gate_host!(NodeDragHost, true);
gate_host!(PanHost, false);

/// Starts the headless app for `root` and waits for its first node frame.
fn start_app(root: Root) -> Headless {
    let mut config = EngineConfig::new(root);
    config.viewport = Size::new(Points(VIEW_WIDTH), Points(VIEW_HEIGHT));
    config.environment.os = nsh_core::platform::Os::Web;
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;
    // A manual clock runs the drag's frames as fast as the engine can, so
    // the timing is the frame work instead of the display's real-time pace.
    config.clock = nsh_core::time::Clock::manual(std::time::SystemTime::UNIX_EPOCH);

    let mut app = Headless::start(config).expect("headless app starts");
    // A debug build mounts the grid well past the default 5 s wait.
    app.wait_for_within("Node 0", std::time::Duration::from_secs(60))
        .expect("first frame mounts the nodes");

    app
}

/// The timed routine: one drag of [`DRAG`] points on `selector`.
fn drive(app: &mut Headless, selector: &str) {
    app.drag(selector, point(px(DRAG), px(0.0)), DragOptions::default())
        .expect("the drag dispatches");
    black_box(app.screen().texts().len());
}

/// Node drag: the follow loop reports the carried selection per frame.
fn node_drag(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("presence_gate/node_drag");
    group.sample_size(10);

    group.bench_with_input(
        BenchmarkId::new("carried_nodes", NODES),
        &NODES,
        |bench, _| {
            bench.iter_batched(
                || start_app(Root::of::<NodeDragHost>()),
                |mut app| drive(&mut app, "label:node n0"),
                BatchSize::SmallInput,
            );
        },
    );

    group.finish();
}

/// Pane pan: the follow loop mirrors and reports the viewport per frame.
fn pan(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("presence_gate/pan");
    group.sample_size(10);

    group.bench_function("pane_drag", |bench| {
        bench.iter_batched(
            || start_app(Root::of::<PanHost>()),
            |mut app| drive(&mut app, "flow"),
            BatchSize::SmallInput,
        );
    });

    group.finish();
}

criterion_group!(presence_gate, node_drag, pan);
criterion_main!(presence_gate);
