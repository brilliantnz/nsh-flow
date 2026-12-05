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
    FlowSnapshot, Point, Rect, Viewport, node_bounds,
};
pub use components::flow_view::{FlowView, FlowViewEvent, FlowViewProps, flow_view};
pub use controller::{FlowController, FlowGeometry};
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
    use nsh_core::prelude::*;
    use nsh_engine::{EngineConfig, Root};
    use nsh_testing::{DragOptions, Headless};

    use crate::bridge::{FlowEdgeRender, FlowNodeRender, Viewport};
    use crate::flow_view;

    fn sample_nodes() -> Vec<FlowNodeRender> {
        vec![
            FlowNodeRender::new("a", 20.0, 40.0, "Node A"),
            FlowNodeRender::new("b", 240.0, 140.0, "Node B"),
            FlowNodeRender::new("c", 470.0, 70.0, "Node C"),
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
        let viewport = signal(Viewport {
            x: -10.0,
            y: 8.0,
            zoom: 2.0,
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

    #[test]
    fn pure_rust_host_renders_the_component() -> Result<(), String> {
        let mut app = start()?;

        app.wait_for("Node A")?;
        app.wait_for("Node B")?;
        app.wait_for("Node C")?;
        app.wait_for("Rust host")?;
        app.wait_for("vp -10,8,2.00")?;

        Ok(())
    }

    #[test]
    fn dragging_pans_the_shared_viewport() -> Result<(), String> {
        let mut app = start()?;
        app.wait_for("vp -10,8,2.00")?;

        app.drag("Node A", point(px(40.0), px(20.0)), DragOptions::default())?;

        app.wait_until(
            "the pan to reach the app",
            Duration::from_secs(1),
            |screen| screen.texts().contains(&"vp 30,28,2.00"),
        )?;

        Ok(())
    }

    #[test]
    fn controlled_viewport_prop_moves_the_layers() -> Result<(), String> {
        let mut app = start()?;
        app.wait_for("vp -10,8,2.00")?;

        app.press("Move the viewport")?;
        app.wait_for("vp 60,20,1.00")?;

        Ok(())
    }
}
