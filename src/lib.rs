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
    ConnectEndEvent, ConnectStartEvent, ConnectionLineKind, ConnectionMode, ConnectionRule,
    ControllerEdge, ControllerEdgePatch, ControllerNode, ControllerNodePatch, FALLBACK_NODE_SIZE,
    FlowConnection, FlowControllerConfig, FlowDeletion, FlowEdgeRender, FlowNodeRender,
    FlowSnapshot, HandleSide, HandleType, NodeDragEvent, Point, ReconnectEndEvent, ReconnectEvent,
    Rect, Viewport, node_bounds,
};
pub use components::flow_view::{FlowView, FlowViewEvent, FlowViewProps, flow_view};
pub use components::handle::{Handle, HandleProps};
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
        .register::<crate::components::handle::Handle>()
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
        ConnectEndEvent, ConnectStartEvent, ConnectionMode, ConnectionRule, ControllerEdge,
        ControllerNode, FlowConnection, FlowControllerConfig, FlowEdgeRender, FlowNodeRender,
        HandleType, NodeDragEvent, ReconnectEvent, Viewport,
    };
    use crate::controller::{ControllerHandle, FlowController, FlowGeometry};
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
                source_handle: None,
                target: "b".into(),
                target_handle: None,
                selected: false,
            },
            FlowEdgeRender {
                id: "e2".into(),
                source: "b".into(),
                source_handle: None,
                target: "c".into(),
                target_handle: None,
                selected: false,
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
                    kind: None,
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
                    kind: None,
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
    fn pressing_outside_cancels_an_armed_click_connection() -> Result<(), String> {
        let mut app = start_connections()?;
        app.wait_for("edges e1 a>- b>- · e2 a>- c>-")?;

        app.press("label:handle a source default")?;
        app.wait_for("start a source default")?;

        app.press_at("flow", point(px(700.0), px(500.0)))?;
        app.wait_for("end none")?;

        if !app
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("connect -"))
        {
            return Err("a cancelled click connection must not connect".to_owned());
        }
        app.wait_for("edges e1 a>- b>- · e2 a>- c>-")?;

        Ok(())
    }

    #[test]
    fn pressing_the_armed_handle_again_cancels_the_click_connection() -> Result<(), String> {
        let mut app = start_connections()?;
        app.wait_for("edges e1 a>- b>- · e2 a>- c>-")?;

        app.press("label:handle a source default")?;
        app.wait_for("start a source default")?;
        app.press("label:handle a source default")?;
        app.wait_for("end none")?;

        app.wait_for("edges e1 a>- b>- · e2 a>- c>-")?;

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
                    kind: None,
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
                    kind: None,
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
    /// Nodes for the connection hosts: four boxes with the fallback handles,
    /// plus the kinds the rule whitelists could use.
    fn connection_nodes() -> Vec<ControllerNode> {
        [
            ("a", 40.0, 60.0, "input"),
            ("b", 200.0, 200.0, "default"),
            ("c", 40.0, 300.0, "default"),
            ("d", 200.0, 400.0, "output"),
        ]
        .into_iter()
        .map(|(id, x, y, kind)| ControllerNode {
            id: id.to_owned(),
            x,
            y,
            width: Some(150.0),
            height: Some(56.0),
            selected: false,
            label: Some(id.to_uppercase()),
            draggable: None,
            kind: Some(kind.to_owned()),
            data: JsonValue::Null,
        })
        .collect()
    }

    fn connection_edges() -> Vec<ControllerEdge> {
        vec![
            ControllerEdge {
                id: "e1".into(),
                source: "a".into(),
                source_handle: None,
                target: "b".into(),
                target_handle: None,
                selected: true,
                data: JsonValue::Null,
            },
            ControllerEdge {
                id: "e2".into(),
                source: "a".into(),
                source_handle: None,
                target: "c".into(),
                target_handle: None,
                selected: false,
                data: JsonValue::Null,
            },
        ]
    }

    fn edge_readout(edges: &[ControllerEdge]) -> String {
        let parts: Vec<String> = edges
            .iter()
            .map(|edge| {
                format!(
                    "{} {}>{} {}>{}",
                    edge.id,
                    edge.source,
                    edge.source_handle.as_deref().unwrap_or("-"),
                    edge.target,
                    edge.target_handle.as_deref().unwrap_or("-"),
                )
            })
            .collect();

        format!("edges {}", parts.join(" · "))
    }

    fn connection_readout(connection: &FlowConnection) -> String {
        format!(
            "connect {} {} > {} {}",
            connection.source,
            connection.source_handle.as_deref().unwrap_or("-"),
            connection.target,
            connection.target_handle.as_deref().unwrap_or("-"),
        )
    }

    /// A host that draws the controller's graph with the fallback handles,
    /// applies accepted connections like an app, and reports every event so a
    /// test can see what the view decided.
    #[component]
    fn ConnectionHost() -> impl IntoElement {
        let flow = Instance::new(FlowController::new(FlowControllerConfig {
            initial_nodes: connection_nodes(),
            initial_edges: connection_edges(),
            viewport: Some(Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            }),
            min_zoom: None,
            max_zoom: None,
        }));

        let positions_text = signal(positions(&flow.with(FlowController::get_nodes)));
        let edges_text = signal(edge_readout(&flow.with(FlowController::get_edges)));
        let start_text = signal("start -".to_owned());
        let connect_text = signal("connect -".to_owned());
        let end_text = signal("end -".to_owned());
        let reconnect_text = signal("reconnect -".to_owned());
        let reconnect_end_text = signal("reconnect-end -".to_owned());

        let stops = stored(Vec::<crate::controller::NativeStop>::new());
        let node_stop = flow.with(|controller| {
            let target = positions_text;
            controller.on_nodes_change_native(move |nodes| target.set(positions(nodes)))
        });
        let edge_stop = flow.with(|controller| {
            let target = edges_text;
            controller.on_edges_change_native(move |edges| target.set(edge_readout(edges)))
        });
        stops.with(|stops| {
            stops.push(node_stop);
            stops.push(edge_stop);
        });

        let connect_flow = flow.clone();
        let reconnect_flow = flow.clone();

        view()
            .flex_1()
            .bg(move || theme().background)
            .child(text(move || positions_text.get()).test_id("conn-positions"))
            .child(text(move || edges_text.get()).test_id("conn-edges"))
            .child(text(move || start_text.get()).test_id("conn-start"))
            .child(text(move || connect_text.get()).test_id("conn-connect"))
            .child(text(move || end_text.get()).test_id("conn-end"))
            .child(text(move || reconnect_text.get()).test_id("conn-reconnect"))
            .child(text(move || reconnect_end_text.get()).test_id("conn-reconnect-end"))
            .child(
                flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .connection_rule(Some(ConnectionRule {
                        mode: Some(ConnectionMode::Strict),
                        max_connections: Some(2),
                        allow_cycles: Some(false),
                        source_kinds: None,
                        target_kinds: None,
                    }))
                    .connect_on_click(true)
                    .on_connect_start(move |event: &ConnectStartEvent| {
                        start_text.set(format!(
                            "start {} {} {}",
                            event.node,
                            match event.kind {
                                HandleType::Source => "source",
                                HandleType::Target => "target",
                            },
                            event.handle.as_deref().unwrap_or("default"),
                        ));
                    })
                    .on_connect(move |connection: &FlowConnection| {
                        connect_text.set(connection_readout(connection));

                        let edges = FlowGeometry::add_edge(
                            connection.clone(),
                            connect_flow.with(FlowController::get_edges),
                        );
                        connect_flow.with_mut(|controller| controller.set_edges(edges));
                    })
                    .on_connect_end(move |event: &ConnectEndEvent| {
                        let accepted = event
                            .connection
                            .as_ref()
                            .map_or_else(|| "none".to_owned(), connection_readout);
                        end_text.set(format!("end {accepted}"));
                    })
                    .on_reconnect(move |event: &ReconnectEvent| {
                        reconnect_text.set(format!(
                            "reconnect {} {} -> {}",
                            event.edge.id, event.connection.source, event.connection.target,
                        ));

                        let old = reconnect_flow
                            .with(|controller| controller.get_edge(event.edge.id.clone()));

                        let Some(old) = old else {
                            return;
                        };

                        let edges = FlowGeometry::reconnect_edge(
                            old,
                            event.connection.clone(),
                            reconnect_flow.with(FlowController::get_edges),
                        );
                        reconnect_flow.with_mut(|controller| controller.set_edges(edges));
                    })
                    .on_reconnect_end(move |event: &crate::bridge::ReconnectEndEvent| {
                        reconnect_end_text.set(format!(
                            "reconnect-end {} {}",
                            event.edge.id,
                            event.connection.is_some(),
                        ));
                    }),
            )
    }

    fn start_connections() -> Result<Headless, String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<ConnectionHost>()))
            .map_err(|error| error.to_string())?;
        app.wait_for("a 40,60; b 200,200; c 40,300; d 200,400")?;
        app.wait_for("edges e1 a>- b>- · e2 a>- c>-")?;

        Ok(app)
    }

    #[test]
    fn dragging_a_source_handle_onto_a_target_connects() -> Result<(), String> {
        let mut app = start_connections()?;

        app.drag(
            "label:handle b source default",
            point(px(-310.0), px(100.0)),
            DragOptions::default(),
        )?;

        app.wait_until(
            "the accepted connection",
            Duration::from_secs(1),
            |screen| screen.texts().contains(&"connect b - > c -"),
        )?;
        app.wait_until(
            "the app to add the edge",
            Duration::from_secs(1),
            |screen| {
                screen
                    .texts()
                    .iter()
                    .any(|text| text.contains("flow-edge__b-c"))
            },
        )?;
        app.wait_for("end connect b - > c -")?;

        Ok(())
    }

    #[test]
    fn dropping_a_connection_on_empty_space_ends_without_connecting() -> Result<(), String> {
        let mut app = start_connections()?;

        app.drag(
            "label:handle b source default",
            point(px(-100.0), px(250.0)),
            DragOptions::default(),
        )?;

        app.wait_until("the empty drop", Duration::from_secs(1), |screen| {
            screen.texts().contains(&"end none")
        })?;
        app.wait_for("connect -")?;

        Ok(())
    }

    #[test]
    fn strict_mode_rejects_target_to_target() -> Result<(), String> {
        let mut app = start_connections()?;

        app.drag(
            "label:handle c target default",
            point(px(160.0), px(100.0)),
            DragOptions::default(),
        )?;

        app.wait_until("the rejected drop", Duration::from_secs(1), |screen| {
            screen.texts().contains(&"end none")
        })?;
        app.wait_for("connect -")?;

        Ok(())
    }

    #[test]
    fn max_connections_rejects_the_third_edge_on_one_handle() -> Result<(), String> {
        let mut app = start_connections()?;

        app.drag(
            "label:handle a source default",
            point(px(160.0), px(340.0)),
            DragOptions::default(),
        )?;

        app.wait_until("the capped drop", Duration::from_secs(1), |screen| {
            screen.texts().contains(&"end none")
        })?;
        app.wait_for("connect -")?;

        Ok(())
    }

    #[test]
    fn a_handle_drag_does_not_move_the_node() -> Result<(), String> {
        let mut app = start_connections()?;

        app.drag(
            "label:handle b source default",
            point(px(-40.0), px(40.0)),
            DragOptions::default(),
        )?;

        app.wait_until(
            "the connection attempt to end",
            Duration::from_secs(1),
            |screen| screen.texts().contains(&"end none"),
        )?;
        app.wait_for("a 40,60; b 200,200; c 40,300; d 200,400")?;

        Ok(())
    }

    #[test]
    fn a_target_source_drag_orders_the_connection_by_kind() -> Result<(), String> {
        let mut app = start_connections()?;

        app.drag(
            "label:handle c target default",
            point(px(310.0), px(100.0)),
            DragOptions::default(),
        )?;

        app.wait_until("the flipped connection", Duration::from_secs(1), |screen| {
            screen.texts().contains(&"connect d - > c -")
        })?;
        app.wait_for("end connect d - > c -")?;

        Ok(())
    }

    #[test]
    fn click_click_connects() -> Result<(), String> {
        let mut app = start_connections()?;

        app.press("label:handle b source default")?;
        app.press("label:handle c target default")?;

        app.wait_until("the click connection", Duration::from_secs(1), |screen| {
            screen.texts().contains(&"connect b - > c -")
        })?;
        app.wait_for("end connect b - > c -")?;

        Ok(())
    }

    #[test]
    fn reconnecting_the_selected_edge_keeps_its_id() -> Result<(), String> {
        let mut app = start_connections()?;

        app.drag(
            "label:reconnect e1 target default",
            point(px(-160.0), px(100.0)),
            DragOptions::default(),
        )?;

        app.wait_until("the reconnect", Duration::from_secs(1), |screen| {
            screen.texts().contains(&"reconnect e1 a -> c")
        })?;
        app.wait_until("the edge rewrite", Duration::from_secs(1), |screen| {
            screen
                .texts()
                .iter()
                .any(|text| text.contains("e1 a>- c>-"))
        })?;
        app.wait_for("reconnect-end e1 true")?;

        Ok(())
    }
    /// A view placed at flow-like coordinates under a translated and scaled
    /// layer, reporting where `on_layout` says it is.
    #[component]
    fn LayoutProbeHost() -> impl IntoElement {
        let origin = signal("none".to_owned());
        let x = animated_value(30.0);
        let y = animated_value(40.0);
        let scale = animated_value(2.0);

        view()
            .flex_1()
            .child(text(move || origin.get()).test_id("probe"))
            .child(
                view()
                    .absolute()
                    .inset_0()
                    .origin_top_left()
                    .bind_translate_x(&x)
                    .bind_translate_y(&y)
                    .bind_scale(&scale)
                    .child(
                        view()
                            .absolute()
                            .left(px(100.0))
                            .top(px(200.0))
                            .size(px(10.0))
                            .on_layout(move |bounds: &Bounds<Points>| {
                                origin.set(format!(
                                    "{:.0},{:.0}",
                                    bounds.origin.x.0, bounds.origin.y.0
                                ));
                            }),
                    ),
            )
    }

    #[test]
    fn on_layout_reports_parent_relative_untransformed_points() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<LayoutProbeHost>()))
            .map_err(|error| error.to_string())?;

        // The view's own 100,200 offsets are reported unchanged: the layer's
        // 30,40 translation and 2x scale do not move layout, so a handle's
        // box is in the same flow coordinates its node's left/top use.
        app.wait_for("100,200")?;

        Ok(())
    }
}
