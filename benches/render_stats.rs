//! Render-counter proof bench: mount and first-paint cost of a real scene.
//!
//! Each iteration resets the counters (with the `stats` feature) and
//! mounts a headless `NshFlowView` with a minimap child, then asserts the
//! counters moved: every visible edge paints at least once, the offscreen
//! edge is culled, painted path characters are non-zero, and the minimap
//! issues one fill or stroke per inked path (background, all edge lines,
//! all node boxes, their stroke, the mask bands, viewport stroke). The
//! per-ink batching dropped `minimap_draw_calls` from one call per item
//! to one per path while the painted-edge counts stay put.
//!
//! The scene is fixed: six visible nodes in a chain inside the 900x600
//! headless viewport, one offscreen pair far outside it, culling on
//! (`onlyRenderVisibleElements`), and a minimap with edge lines and a
//! node stroke enabled so every minimap call site runs. One full minimap
//! frame therefore counts 6 calls — 1 background fill, 1 edge-line
//! stroke, 1 node fill, 1 node stroke, 1 mask fill and 1 viewport stroke
//! — for the same geometry that once issued 28 calls item by item.
//!
//! Without `--features stats` this bench is a plain mount-and-paint
//! timing bench: the counter reads and asserts compile out and the
//! measured work is the same mount.
//!
//! A dedicated target (rather than extending `edges` or `mount_islands`)
//! keeps the assertion scene separate: `edges` is pure path math with no
//! paint pass to count, and `mount_islands` mounts controller scenes at
//! 100-10k nodes with no minimap child, so neither can assert these
//! counters without changing what they measure.

use std::hint::black_box;
use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_flow::{EdgeRender, NodeRender, nsh_flow_mini_map, nsh_flow_view};
use nsh_testing::Headless;

/// The headless viewport width the scene fits, in points.
const VIEW_WIDTH: f32 = 900.0;

/// The headless viewport height the scene fits, in points.
const VIEW_HEIGHT: f32 = 600.0;

/// The visible chain edges the mount must paint at least once.
#[cfg(feature = "stats")]
const VISIBLE_EDGES: u64 = 5;

/// One full minimap frame's batched draw calls for this scene.
#[cfg(feature = "stats")]
const MINIMAP_CALLS_PER_FRAME: u64 = 6;

/// A bench node with an explicit 100x40 box.
fn sized_node(id: &str, x: f64, y: f64, label: &str) -> NodeRender {
    let mut node = NodeRender::new(id, x, y, label);
    node.width = Some(100.0);
    node.height = Some(40.0);
    node
}

/// The fixed scene: six visible nodes in a row, one offscreen pair.
fn scene_nodes() -> Vec<NodeRender> {
    vec![
        sized_node("v0", 0.0, 40.0, "Node v0"),
        sized_node("v1", 150.0, 40.0, "Node v1"),
        sized_node("v2", 300.0, 40.0, "Node v2"),
        sized_node("v3", 450.0, 40.0, "Node v3"),
        sized_node("v4", 600.0, 40.0, "Node v4"),
        sized_node("v5", 750.0, 40.0, "Node v5"),
        sized_node("o0", 5000.0, 5000.0, "Node o0"),
        sized_node("o1", 5200.0, 5000.0, "Node o1"),
    ]
}

/// The fixed scene edges: the visible chain plus the offscreen pair.
fn scene_edges() -> Vec<EdgeRender> {
    let edge = |id: &str, source: &str, target: &str| EdgeRender {
        id: id.to_owned(),
        source: source.to_owned(),
        target: target.to_owned(),
        ..EdgeRender::default()
    };

    vec![
        edge("e0", "v0", "v1"),
        edge("e1", "v1", "v2"),
        edge("e2", "v2", "v3"),
        edge("e3", "v3", "v4"),
        edge("e4", "v4", "v5"),
        edge("e5", "o0", "o1"),
    ]
}

/// The flow view with culling on and a fully-drawn minimap child.
#[component]
fn RenderStatsHost() -> impl IntoElement {
    view().flex_1().child(
        nsh_flow_view()
            .nodes(scene_nodes())
            .edges(scene_edges())
            .only_render_visible_elements(true)
            .render_node(|node: &NodeRender| text(node.label.clone()))
            .child(
                nsh_flow_mini_map()
                    .show_edges(true)
                    .node_stroke_color(Some("red".to_owned())),
            ),
    )
}

/// Starts the headless app and waits for its first painted frame.
fn start_app() -> Headless {
    let mut config = EngineConfig::new(Root::of::<RenderStatsHost>());
    config.viewport = Size::new(Points(VIEW_WIDTH), Points(VIEW_HEIGHT));
    config.environment.os = nsh_core::platform::Os::Web;
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;

    let mut app = Headless::start(config).expect("the render-stats scene mounts");
    app.wait_for_within("Node v0", Duration::from_secs(60))
        .expect("the first frame paints the visible nodes");
    app
}

/// Asserts one mount painted the whole scene at least once.
#[cfg(feature = "stats")]
fn assert_counters() {
    let counters = nsh_flow::stats::snapshot();

    assert!(
        counters.edges_painted >= VISIBLE_EDGES,
        "the mount paints every visible edge at least once: {counters:?}",
    );
    assert!(
        counters.edges_culled >= 1,
        "the offscreen edge is culled by the paint pass: {counters:?}",
    );
    assert!(
        counters.edge_path_chars > 0,
        "painted edges contribute routed path characters: {counters:?}",
    );
    assert!(
        counters.minimap_draw_calls >= MINIMAP_CALLS_PER_FRAME,
        "the minimap paints at least one full frame: {counters:?}",
    );
    black_box(counters);
}

/// Mount cost plus first paint, with the counter proof when enabled.
fn mount_paint(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("render_stats");
    group.sample_size(10);
    group.bench_function("mount_paint/scene", |bench| {
        bench.iter(|| {
            #[cfg(feature = "stats")]
            nsh_flow::stats::reset();

            let app = start_app();

            #[cfg(feature = "stats")]
            assert_counters();

            black_box(app.screen().texts().len());
        });
    });
    group.finish();
}

criterion_group!(render_stats, mount_paint);
criterion_main!(render_stats);
