//! nsh-flow: a flow/graph canvas library for NSH apps.
//!
//! One Rust implementation, two entries:
//! - TSX: `import { ... } from "nsh-flow"`
//! - Rust: `use nsh_flow::{...}`

/// TSX-facing mirrors of the core types and the render payloads.
pub mod bridge;

/// The components the library exports to TSX and Rust.
pub mod components;

/// The `FlowController` class and the `FlowGeometry` module.
pub mod controller;

/// Pure flow-canvas core: viewport math, edge paths, elements, and changes.
// The core element module's outer and inner docs are merged, so its
// `FlowData` link resolves in the parent module's scope.
pub mod core;

pub use bridge::{
    ControllerEdge, ControllerEdgePatch, ControllerNode, ControllerNodePatch, FALLBACK_NODE_SIZE,
    FlowConnection, FlowControllerConfig, FlowDeletion, FlowEdgeRender, FlowNodeRender,
    FlowSnapshot, NodeDragEvent, Point, Rect, Viewport, node_bounds,
};
pub use components::flow_view::{FlowView, FlowViewEvent, FlowViewProps, flow_view};
pub use controller::{ControllerHandle, FlowController, FlowGeometry};
pub use core::changes::{
    DimensionAttribute, EdgeChange, EdgeChangeset, EdgePatch, NodeChange, NodeChangeset, NodePatch,
    apply_edge_changes, apply_node_changes,
};
pub use core::edges::{
    DEFAULT_CURVATURE, EdgeEndpoint, EdgePath, FlowPosition, SmoothStepOptions, bezier_path,
    simple_bezier_path, smoothstep_path, straight_path,
};
pub use core::elements::{FlowData, FlowEdge, FlowNode, FlowSize};
pub use core::graph::{
    IntersectionMode, get_bounds_of_rects, get_connected_edges, get_incomers,
    get_intersecting_nodes, get_nodes_bounds, get_outgoers, is_node_intersecting, node_rect,
};
pub use core::viewport::{
    DEFAULT_FIT_PADDING, DEFAULT_MAX_ZOOM, DEFAULT_MIN_ZOOM, FlowPoint, FlowRect, FlowViewport,
    ZoomRange, get_viewport_for_bounds,
};

use nsh_core::prelude::*;

/// The library's UI set: what TSX imports from `nsh-flow`.
#[native_module("nsh-flow")]
fn native(registry: &mut Registry) {
    registry
        .register::<FlowView>()
        .class::<FlowController>()
        .module::<FlowGeometry>();
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use nsh_base::{button, theme};
    use nsh_core::JsonValue;
    use nsh_core::prelude::*;
    use nsh_engine::{EngineConfig, Root};
    use nsh_testing::{DragOptions, Headless};

    use crate::bridge::{
        ControllerNode, FlowControllerConfig, FlowEdgeRender, FlowNodeRender, NodeDragEvent,
        Viewport,
    };
    use crate::controller::{ControllerHandle, FlowController};
    use crate::flow_view;

    fn sample_nodes() -> Vec<FlowNodeRender> {
        vec![
            FlowNodeRender::new("a", 20.0, 40.0, "Node A"),
            FlowNodeRender::new("b", 120.0, 140.0, "Node B"),
            FlowNodeRender::new("c", 230.0, 70.0, "Node C"),
        ]
    }

    fn sample_edges() -> Vec<FlowEdgeRender> {
        vec![
            FlowEdgeRender {
                id: "e1".into(),
                source: "a".into(),
                target: "b".into(),
            },
            FlowEdgeRender {
                id: "e2".into(),
                source: "b".into(),
                target: "c".into(),
            },
        ]
    }

    fn readout(viewport: Viewport) -> String {
        format!(
            "vp {:.0},{:.0},{:.2}",
            viewport.x, viewport.y, viewport.zoom
        )
    }

    /// A Rust host of the same component, with a readout above it that
    /// proves viewport changes reach the app.
    #[component]
    fn RustHost() -> impl IntoElement {
        // The sample nodes fit the headless phone surface, so their texts
        // are on screen.
        let viewport = signal(Viewport {
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
        });

        view()
            .flex_1()
            .bg(move || theme().background)
            .child(text(move || readout(viewport.get())).test_id("flow-readout"))
            .child(
                button()
                    .on_press(move || {
                        viewport.set(Viewport {
                            x: 60.0,
                            y: 20.0,
                            zoom: 1.0,
                        });
                    })
                    .child(text("Move the viewport")),
            )
            .child(
                flow_view()
                    .nodes(sample_nodes())
                    .edges(sample_edges())
                    .viewport(move || Some(viewport.get()))
                    // Nodes disabled: a drag on one falls through to the
                    // canvas pan this host mirrors.
                    .nodes_draggable(false)
                    .render_node(|node: &FlowNodeRender| text(node.label.clone()))
                    .on_viewport_change(move |next: &Viewport| {
                        viewport.set(*next);
                    })
                    .child(text("Rust host")),
            )
    }

    fn start() -> Result<Headless, String> {
        Headless::start(EngineConfig::new(Root::of::<RustHost>()))
            .map_err(|error| error.to_string())
    }

    /// The node payloads as `id x,y`, joined by `; `.
    fn positions(nodes: &[ControllerNode]) -> String {
        nodes
            .iter()
            .map(|node| format!("{} {},{}", node.id, node.x, node.y))
            .collect::<Vec<_>>()
            .join("; ")
    }

    fn drag_payload(kind: &str, event: &NodeDragEvent) -> String {
        format!(
            "{kind} {} {},{} x{}",
            event.node.id,
            event.node.x,
            event.node.y,
            event.nodes.len(),
        )
    }

    /// A host that gives `FlowView` a controller and shows what the
    /// controller reports back, so a drag proves both the commit and the
    /// mirror.
    #[component]
    fn ControllerHost() -> impl IntoElement {
        let flow = Instance::new(FlowController::new(FlowControllerConfig {
            initial_nodes: vec![
                ControllerNode {
                    id: "a".into(),
                    x: 20.0,
                    y: 40.0,
                    width: Some(150.0),
                    height: Some(56.0),
                    selected: false,
                    label: Some("Node A".into()),
                    draggable: None,
                    data: JsonValue::Null,
                },
                ControllerNode {
                    id: "b".into(),
                    x: 240.0,
                    y: 140.0,
                    width: Some(150.0),
                    height: Some(56.0),
                    selected: true,
                    label: Some("Node B".into()),
                    draggable: None,
                    data: JsonValue::Null,
                },
            ],
            initial_edges: Vec::new(),
            viewport: Some(Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            }),
            min_zoom: None,
            max_zoom: None,
        }));

        let position_text = signal(String::new());
        position_text.set(positions(&flow.with(FlowController::get_nodes)));
        let viewport_text = signal(String::new());
        viewport_text.set(format!(
            "vp {}",
            viewport_readout(flow.with(FlowController::get_viewport))
        ));

        let drag_start_text = signal(String::new());
        let drag_stop_text = signal(String::new());
        let stops = stored(Vec::<crate::controller::NativeStop>::new());
        let node_stop = flow.with(|controller| {
            let target = position_text;
            controller.on_nodes_change_native(move |nodes| target.set(positions(nodes)))
        });
        let viewport_stop = flow.with(|controller| {
            let target = viewport_text;
            controller.on_viewport_change_native(move |next| {
                target.set(format!("vp {}", viewport_readout(*next)));
            })
        });
        stops.with(|stops| {
            stops.push(node_stop);
            stops.push(viewport_stop);
        });

        view()
            .flex_1()
            .bg(move || theme().background)
            .child(
                text(move || position_text.get())
                    .test_id("ctrl-positions")
                    .text_color(move || theme().foreground),
            )
            .child(
                text(move || viewport_text.get())
                    .test_id("ctrl-viewport")
                    .text_color(move || theme().foreground),
            )
            .child(text(move || drag_start_text.get()).text_color(move || theme().foreground))
            .child(text(move || drag_stop_text.get()).text_color(move || theme().foreground))
            .child(
                flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .render_node(|node: &FlowNodeRender| text(node.label.clone()))
                    .on_node_drag_start(move |event: &NodeDragEvent| {
                        drag_start_text.set(drag_payload("start", event));
                    })
                    .on_node_drag_stop(move |event: &NodeDragEvent| {
                        drag_stop_text.set(drag_payload("stop", event));
                    })
                    .child(text("Controller host")),
            )
    }

    fn viewport_readout(viewport: Viewport) -> String {
        format!("{:.0},{:.0},{:.2}", viewport.x, viewport.y, viewport.zoom)
    }

    fn start_controller() -> Result<Headless, String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<ControllerHost>()))
            .map_err(|error| error.to_string())?;
        app.wait_for("Controller host")?;

        Ok(app)
    }

    #[test]
    fn pure_rust_host_renders_the_component() -> Result<(), String> {
        let mut app = start()?;

        app.wait_for("Node A")?;
        app.wait_for("Node B")?;
        app.wait_for("Node C")?;
        app.wait_for("Rust host")?;
        app.wait_for("vp 0,0,1.00")?;

        Ok(())
    }

    #[test]
    fn dragging_pans_the_shared_viewport() -> Result<(), String> {
        let mut app = start()?;
        app.wait_for("vp 0,0,1.00")?;

        app.drag(
            "label:node a",
            point(px(40.0), px(20.0)),
            DragOptions::default(),
        )?;

        app.wait_until(
            "the pan to reach the app",
            Duration::from_secs(1),
            |screen| screen.texts().contains(&"vp 40,20,1.00"),
        )?;

        Ok(())
    }

    #[test]
    fn controlled_viewport_prop_moves_the_layers() -> Result<(), String> {
        let mut app = start()?;
        app.wait_for("vp 0,0,1.00")?;

        app.press("Move the viewport")?;
        app.wait_for("vp 60,20,1.00")?;

        Ok(())
    }

    #[test]
    fn controller_host_renders_the_controllers_nodes() -> Result<(), String> {
        let mut app = start_controller()?;

        app.wait_for("Node A")?;
        app.wait_for("Node B")?;
        app.wait_for("a 20,40; b 240,140")?;

        Ok(())
    }

    #[test]
    fn a_node_drag_commits_through_the_controller_without_panning() -> Result<(), String> {
        let mut app = start_controller()?;
        app.wait_for("a 20,40; b 240,140")?;
        app.wait_for("vp 0,0,1.00")?;

        app.drag(
            "label:node a",
            point(px(40.0), px(20.0)),
            DragOptions::default(),
        )?;

        // The controller listener is what fills this readout, so the text
        // proves the drag wrote the node's final flow position through it.
        app.wait_until(
            "the drag commit to reach the controller listener",
            Duration::from_secs(1),
            |screen| screen.texts().contains(&"a 60,60; b 240,140"),
        )?;

        // The node's own pan values took the gesture; the canvas values the
        // viewport follows did not move.
        app.wait_for("vp 0,0,1.00")?;

        Ok(())
    }

    /// A host whose drag opt-out must leave the reference's reset semantics
    /// observable: pressing an unselected node with `selectNodesOnDrag`
    /// disabled clears the selection before the drag.
    #[component]
    fn OptOutHost() -> impl IntoElement {
        let flow = Instance::new(FlowController::new(FlowControllerConfig {
            initial_nodes: vec![
                ControllerNode {
                    id: "a".into(),
                    x: 20.0,
                    y: 40.0,
                    width: Some(150.0),
                    height: Some(56.0),
                    selected: false,
                    label: Some("Node A".into()),
                    draggable: None,
                    data: JsonValue::Null,
                },
                ControllerNode {
                    id: "b".into(),
                    x: 240.0,
                    y: 40.0,
                    width: Some(150.0),
                    height: Some(56.0),
                    selected: true,
                    label: Some("Node B".into()),
                    draggable: None,
                    data: JsonValue::Null,
                },
            ],
            initial_edges: Vec::new(),
            viewport: Some(Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            }),
            min_zoom: None,
            max_zoom: None,
        }));

        let selection_text = signal(String::new());
        selection_text.set(selection_readout(&flow.with(FlowController::get_nodes)));
        let position_text = signal(String::new());
        position_text.set(positions(&flow.with(FlowController::get_nodes)));

        let stops = stored(Vec::<crate::controller::NativeStop>::new());
        let node_stop = flow.with(|controller| {
            let selection = selection_text;
            let target = position_text;
            controller.on_nodes_change_native(move |nodes| {
                selection.set(selection_readout(nodes));
                target.set(positions(nodes));
            })
        });
        stops.with(|stops| stops.push(node_stop));

        view()
            .flex_1()
            .bg(move || theme().background)
            .child(text(move || selection_text.get()).text_color(move || theme().foreground))
            .child(text(move || position_text.get()).text_color(move || theme().foreground))
            .child(
                flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .select_nodes_on_drag(false)
                    .render_node(|node: &FlowNodeRender| text(node.label.clone()))
                    .child(text("Opt-out host")),
            )
    }

    fn selection_readout(nodes: &[ControllerNode]) -> String {
        let selected: Vec<&str> = nodes
            .iter()
            .filter(|node| node.selected)
            .map(|node| node.id.as_str())
            .collect();

        if selected.is_empty() {
            "sel none".to_owned()
        } else {
            format!("sel {}", selected.join(","))
        }
    }

    #[test]
    fn drag_payloads_carry_the_pressed_node_and_the_drag_set() -> Result<(), String> {
        let mut app = start_controller()?;
        app.wait_for("a 20,40; b 240,140")?;

        app.drag(
            "label:node a",
            point(px(40.0), px(20.0)),
            DragOptions::default(),
        )?;

        // Start: the pressed node at its base position, one node in the set.
        app.wait_for("start a 20,40 x1")?;
        // Stop: the same node at its committed position.
        app.wait_until("the drag stop payload", Duration::from_secs(1), |screen| {
            screen.texts().contains(&"stop a 60,60 x1")
        })?;

        Ok(())
    }

    #[test]
    fn an_opt_out_drag_resets_the_selection() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<OptOutHost>()))
            .map_err(|error| error.to_string())?;
        app.wait_for("sel b")?;
        app.wait_for("a 20,40; b 240,40")?;

        app.drag(
            "label:node a",
            point(px(40.0), px(20.0)),
            DragOptions::default(),
        )?;

        // The reference clears the selection when a drag opts out of
        // selecting and presses an unselected node.
        app.wait_until(
            "the opt-out drag to reset the selection",
            Duration::from_secs(1),
            |screen| screen.texts().contains(&"sel none"),
        )?;
        app.wait_for("a 60,60; b 240,40")?;

        Ok(())
    }

    #[test]
    fn a_tiny_drag_leaves_the_node_in_place() -> Result<(), String> {
        let mut app = start_controller()?;
        app.wait_for("a 20,40; b 240,140")?;

        app.drag(
            "label:node a",
            point(px(0.5), px(0.5)),
            DragOptions::default(),
        )?;
        app.wait_for("a 20,40; b 240,140")?;

        Ok(())
    }
}
