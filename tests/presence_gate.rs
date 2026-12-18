//! Presence-gated per-frame reporting in a real headless view.
//!
//! Runs only with the `stats` feature, which exposes the emission counters
//! (`nsh_flow::stats`); the default build carries no counters. The file is
//! its own test binary so the process-global counters see no other test's
//! emissions while a case reads them.
//!
//! Each host mounts a two-node, fully selected canvas. A drag of one node
//! carries both (one `NodeDrag` and one `SelectionDrag` per changed frame),
//! a drag of the pane runs the pan follow loop (one `Move` per frame), and a
//! wheel reports one `Move` per tick. The quiet host registers no handler at
//! all: nothing per-frame may be built, while the drag still moves geometry
//! (the one-off `MoveStart`/`MoveEnd` emission with no listener is covered
//! by the pairing's counting-emitter unit tests). The stop-only host
//! registers just `onMoveEnd` and `onNodeDragStop`: presence is
//! whole-event-type, so every gate must open and the same counters advance.
//! Pinch is not covered: the headless driver cannot synthesize a pinch.

#![cfg(feature = "stats")]

use std::time::Duration;

use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_flow::{MoveEvent, NodeDragEvent, NodeRender, nsh_flow_view, stats};
use nsh_testing::{DragOptions, Headless};

/// The headless viewport width, in points.
const VIEW_WIDTH: f32 = 900.0;

/// The headless viewport height, in points.
const VIEW_HEIGHT: f32 = 600.0;

/// Two selected 150x56 nodes near the top-left: the pane's center stays
/// empty for a pan press, and a drag of one node carries both.
fn scene_nodes() -> Vec<NodeRender> {
    let mut a = NodeRender::new("a", 60.0, 60.0, "Node A");
    a.width = Some(150.0);
    a.height = Some(56.0);
    a.selected = true;

    let mut b = NodeRender::new("b", 260.0, 60.0, "Node B");
    b.width = Some(150.0);
    b.height = Some(56.0);
    b.selected = true;

    vec![a, b]
}

/// A canvas with no event handler at all: presence is false.
#[component]
fn QuietHost() -> impl IntoElement {
    view().flex_1().child(
        nsh_flow_view()
            .nodes(scene_nodes())
            .render_node(|node: &NodeRender| text(node.label.clone())),
    )
}

/// A canvas hearing only one-off end events: whole-event-type presence.
#[component]
fn StopOnlyHost() -> impl IntoElement {
    view().flex_1().child(
        nsh_flow_view()
            .nodes(scene_nodes())
            .render_node(|node: &NodeRender| text(node.label.clone()))
            .on_move_end(|_event: &MoveEvent| {})
            .on_node_drag_stop(|_event: &NodeDragEvent| {}),
    )
}

/// Starts the headless app and waits for its first node frame.
fn start_app(root: Root) -> Result<Headless, String> {
    let mut config = EngineConfig::new(root);
    config.viewport = Size::new(Points(VIEW_WIDTH), Points(VIEW_HEIGHT));
    config.environment.os = nsh_core::platform::Os::Web;
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;
    // A manual clock runs the driven frames as fast as the engine can.
    config.clock = nsh_core::time::Clock::manual(std::time::SystemTime::UNIX_EPOCH);

    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("Node A")?;

    Ok(app)
}

/// The left edge of `label`, in screen points.
fn node_x(app: &Headless, label: &str) -> Result<f64, String> {
    let layout = app
        .screen()
        .layout(label)?
        .ok_or_else(|| format!("`{label}` is not laid out"))?;

    Ok(f64::from(layout.bounds.origin.x.0))
}

/// Drags the selection one node step and drops it.
fn drag_nodes(app: &mut Headless) -> Result<(), String> {
    app.drag_and_hold(
        "label:node a",
        point(px(60.0), px(0.0)),
        DragOptions::default(),
    )?;
    app.drop_held()?;

    Ok(())
}

/// Pans the pane and ticks the wheel, then waits out the burst's idle timer.
fn pan_and_wheel(app: &mut Headless) -> Result<(), String> {
    app.drag("flow", point(px(80.0), px(0.0)), DragOptions::default())?;
    app.wheel("flow", point(px(0.0), px(-16.0)))?;
    // The wheel's idle timer ends its burst, so no report outlives the case.
    app.wait(Duration::from_millis(200))?;

    Ok(())
}

/// Drives the reporting paths once: a multi-node drag, a pane pan, a wheel.
fn drive(app: &mut Headless) -> Result<(), String> {
    drag_nodes(app)?;
    pan_and_wheel(app)?;

    Ok(())
}

#[test]
fn presence_gates_per_frame_reports() -> Result<(), String> {
    // No handler: no per-frame payload may be built, while the drag still
    // moves geometry and commits.
    stats::reset();
    {
        let mut app = start_app(Root::of::<QuietHost>())?;
        let before = node_x(&app, "label:node a")?;

        drag_nodes(&mut app)?;

        let after = node_x(&app, "label:node a")?;

        if after - before < 0.5 {
            return Err(format!(
                "a quiet host's drag must still move the node right: {before} -> {after}"
            ));
        }

        pan_and_wheel(&mut app)?;
    }
    let quiet = stats::snapshot();

    if (
        quiet.move_events,
        quiet.node_drag_events,
        quiet.selection_drag_events,
    ) != (0, 0, 0)
    {
        return Err(format!(
            "a host with no handler must build no per-frame payloads: {quiet:?}"
        ));
    }

    // Only one-off end handlers: whole-event-type presence opens every gate,
    // so the same drive reports the same kinds of per-frame events.
    stats::reset();
    {
        let mut app = start_app(Root::of::<StopOnlyHost>())?;
        drive(&mut app)?;
    }
    let stop_only = stats::snapshot();

    if stop_only.move_events == 0 {
        return Err(format!(
            "a MoveEnd-only host still gets Move reports: {stop_only:?}"
        ));
    }

    if stop_only.node_drag_events == 0 {
        return Err(format!(
            "a NodeDragStop-only host still gets NodeDrag reports: {stop_only:?}"
        ));
    }

    if stop_only.selection_drag_events == 0 {
        return Err(format!(
            "a NodeDragStop-only host still gets SelectionDrag reports: {stop_only:?}"
        ));
    }

    Ok(())
}
