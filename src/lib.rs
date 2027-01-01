//! nsh-flow: a flow/graph canvas library for NSH apps.
//!
//! One Rust implementation, two entries:
//! - TSX: `import { ... } from "nsh-flow"`
//! - Rust: `use nsh_flow::{...}`

/// TSX-facing mirrors of the core types and the render payloads.
pub mod bridge;

/// The components the library exports to TSX and Rust.
pub mod components;

/// The `Controller` class and the `Geometry` module.
pub mod controller;

/// Pure flow-canvas core: viewport math, edge paths, elements, and changes.
// The core element module's outer and inner docs are merged, so its
// `ElementData` link resolves in the parent module's scope.
pub mod core;

/// Render counters for tests and benchmarks, behind the `stats` feature.
///
/// Hidden test/bench instrumentation only: off by default, so this module
/// is not part of the default public surface and default builds contain
/// no counter code.
#[cfg(feature = "stats")]
#[doc(hidden)]
pub mod stats;

pub use bridge::{
    AriaLabelConfig, AuxClickButton, AuxClickEvent, BeforeDelete, ClickConnectEndEvent,
    ConnectEndEvent, ConnectStartEvent, Connection, ConnectionLineKind, ConnectionLineRender,
    ConnectionLineStyle, ConnectionMode, ConnectionRule, ControlHandler, ControllerConfig,
    ControllerEdge, ControllerEdgePatch, ControllerNode, ControllerNodePatch, DefaultEdgeOptions,
    DeleteDecision, DeleteEvent, DeleteRequest, DeleteSet, Deletion, EdgeContextMenuEvent,
    EdgeIdFormat, EdgeKind, EdgeMarker, EdgePathOptions, EdgePointerEvent, EdgeRender,
    EdgesDeleteEvent, ErrorHandler, Extent, FALLBACK_NODE_SIZE, FitViewOptions, FlowError,
    FlowErrorCode, HandleSide, HandleType, HandleVariant, InitEvent, KeySpec, LabelCollision,
    MarkerType, MoveEvent, NodeConnection, NodeContextMenuEvent, NodeDragEvent, NodePointerEvent,
    NodeRender, NodeResizeEvent, NodesDeleteEvent, PanOnScrollMode, PaneEvent, PaneScrollEvent,
    PanelPosition, Point, ReconnectEndEvent, ReconnectEvent, ReconnectOptions, ReconnectStartEvent,
    Rect, ResizeControlVariant, ResizeDirection, ResizeHandler, ResizeParams,
    ResizeParamsWithDirection, ResizePosition, SelectionContextMenuEvent, SelectionDragEvent,
    SelectionEvent, SelectionMode, ShouldResize, Snapshot, ToggleHandler, Viewport, ZIndexMode,
    node_bounds,
};
pub use components::background::{
    BackgroundVariant, NshFlowBackground, NshFlowBackgroundProps, nsh_flow_background,
};
pub use components::controls::{
    ControlOrientation, NshFlowControlButton, NshFlowControlButtonProps, NshFlowControls,
    NshFlowControlsProps, nsh_flow_control_button, nsh_flow_controls,
};
pub use components::flow_view::{NshFlowView, NshFlowViewEvent, NshFlowViewProps, nsh_flow_view};
pub use components::handle::{NshFlowHandle, NshFlowHandleProps};
pub use components::minimap::{
    MiniMapNodePress, NshFlowMiniMap, NshFlowMiniMapProps, nsh_flow_mini_map,
};
pub use components::overlays::{
    NshFlowAttribution, NshFlowAttributionProps, NshFlowEdgeLabelRenderer, NshFlowEdgeText,
    NshFlowEdgeTextProps, NshFlowEdgeToolbar, NshFlowEdgeToolbarProps, NshFlowNodeToolbar,
    NshFlowNodeToolbarProps, NshFlowPanel, NshFlowPanelProps, NshFlowViewportPortal, PortalProps,
    ToolbarAlign, ToolbarPosition,
};
pub use components::resizer::{
    NshFlowNodeResizeControl, NshFlowNodeResizeControlProps, NshFlowNodeResizer,
    NshFlowNodeResizerProps, nsh_flow_node_resize_control, nsh_flow_node_resizer,
};
pub use components::types::{
    NshFlowEdgeType, NshFlowEdgeTypeProps, NshFlowNodeType, NshFlowNodeTypeProps,
    nsh_flow_edge_type, nsh_flow_node_type,
};
pub use controller::{Controller, ControllerHandle, Geometry};
pub use core::changes::{
    DimensionAttribute, EdgeChange, EdgeChangeset, EdgePatch, NodeChange, NodeChangeset, NodePatch,
    PatchField,
};
pub use core::edges::{
    DEFAULT_CURVATURE, EdgeEndpoint, EdgePath, FlowPosition, MarkerKind, MarkerSpec, PathKind,
    PathOptions, RoutedPath, SmoothStepOptions, bezier_control_points, bezier_path,
    marker_triangle, routed_path, simple_bezier_control_points, simple_bezier_path,
    smoothstep_path, straight_path,
};
pub use core::elements::{Edge, ElementData, Node, NodeExtent, Size};
pub use core::graph::{
    IntersectionMode, get_bounds_of_rects, get_connected_edges, get_incomers,
    get_intersecting_nodes, get_nodes_bounds, get_nodes_bounds_for_ids, get_outgoers,
    is_node_intersecting, node_rect,
};
pub use core::resize::{DEFAULT_MIN_SIZE, ResizeLimits, resized_box};
pub use core::select::{
    EdgeHit, closest_edge, distance_to_bezier, distance_to_edge, node_fully_inside, nodes_in_box,
    rect_from_points,
};
// Core math functions keep the pure core geometry types; the crate-root
// `Point`, `Rect`, and `Viewport` are the bridge mirrors, convertible through
// `From`/`Into`.
pub use core::viewport::{
    DEFAULT_FIT_PADDING, DEFAULT_MAX_ZOOM, DEFAULT_MIN_ZOOM, ZoomRange, constrain_viewport,
    fit_padding, fit_zoom_range, get_viewport_for_bounds,
};

use nsh_core::prelude::*;

/// The library's UI set: what TSX imports from `nsh-flow`.
#[native_module("nsh-flow")]
fn native(registry: &mut Registry) {
    registry
        .register::<NshFlowView>()
        .register::<NshFlowBackground>()
        .register::<NshFlowControls>()
        .register::<NshFlowControlButton>()
        .register::<NshFlowMiniMap>()
        .register::<NshFlowPanel>()
        .register::<NshFlowViewportPortal>()
        .register::<NshFlowEdgeLabelRenderer>()
        .register::<NshFlowEdgeText>()
        .register::<NshFlowNodeToolbar>()
        .register::<NshFlowEdgeToolbar>()
        .register::<NshFlowAttribution>()
        .register::<NshFlowNodeResizer>()
        .register::<NshFlowNodeResizeControl>()
        .register::<crate::components::handle::NshFlowHandle>()
        .register::<crate::components::types::NshFlowNodeType>()
        .register::<crate::components::types::NshFlowEdgeType>()
        .class::<Controller>()
        .module::<Geometry>();
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use std::fmt::Write;

    use nsh_base::{button, theme};
    use nsh_core::Command;
    use nsh_core::JsonValue;
    use nsh_core::prelude::*;
    use nsh_engine::{Clock, EngineConfig, Root};
    use nsh_testing::{DragOptions, Headless};

    use crate::bridge::{
        AriaLabelConfig, AuxClickEvent, BeforeDelete, ClickConnectEndEvent, ConnectEndEvent,
        ConnectStartEvent, Connection, ConnectionLineRender, ConnectionMode, ConnectionRule,
        ControlHandler, ControllerConfig, ControllerEdge, ControllerEdgePatch, ControllerNode,
        ControllerNodePatch, DeleteEvent, DeleteSet, EdgeContextMenuEvent, EdgeIdFormat, EdgeKind,
        EdgePointerEvent, EdgeRender, EdgesDeleteEvent, ErrorHandler, Extent, FALLBACK_NODE_SIZE,
        FitViewOptions, FlowError, FlowErrorCode, HandleType, InitEvent, KeySpec, LabelCollision,
        MoveEvent, NodeContextMenuEvent, NodeDragEvent, NodePointerEvent, NodeRender,
        NodesDeleteEvent, PanOnScrollMode, PaneEvent, PaneScrollEvent, PanelPosition, Point,
        ReconnectEvent, Rect, ResizeHandler, SelectionContextMenuEvent, SelectionDragEvent,
        SelectionEvent, SelectionMode, ShouldResize, ToggleHandler, Viewport, ZIndexMode,
    };
    use crate::controller::{Controller, ControllerHandle, Geometry};
    use crate::core::elements::NodeExtent;
    use crate::{
        nsh_flow_control_button, nsh_flow_controls, nsh_flow_edge_type, nsh_flow_mini_map,
        nsh_flow_node_resizer, nsh_flow_node_type, nsh_flow_view,
    };

    #[expect(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        reason = "the timing harness converts its grid indices to flow coordinates"
    )]
    fn perf08_nodes(count: usize) -> Vec<ControllerNode> {
        let cols = (count * 3 / 2).isqrt().max(1);
        let cell_w = 880.0 / cols as f64;
        (0..count)
            .map(|index| ControllerNode {
                id: format!("n{index}"),
                x: (index % cols) as f64 * cell_w,
                y: (index / cols) as f64 * 30.0,
                width: Some(80.0),
                height: Some(24.0),
                selected: false,
                label: Some(format!("n{index}")),
                draggable: None,
                kind: None,
                data: JsonValue::Null,
                ..Default::default()
            })
            .collect()
    }

    fn perf08_edges(count: usize) -> Vec<ControllerEdge> {
        (0..count.saturating_sub(1))
            .map(|index| ControllerEdge {
                id: format!("e{index}"),
                source: format!("n{index}"),
                target: format!("n{}", index + 1),
                ..Default::default()
            })
            .collect()
    }

    fn perf08_host(count: usize) -> impl IntoElement {
        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: perf08_nodes(count),
            initial_edges: perf08_edges(count),
            viewport: None,
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));
        let selected = signal(false);
        let toggle = flow.clone();

        view()
            .flex_1()
            .child(
                button()
                    .test_id("sel-toggle")
                    .on_press(move || {
                        let next = !selected.get_untracked();
                        selected.set(next);
                        toggle.with_mut(|controller| {
                            controller.update_node(
                                "n0".to_owned(),
                                ControllerNodePatch {
                                    selected: next.into(),
                                    ..Default::default()
                                },
                            );
                        });
                    })
                    .child(text("Toggle selection")),
            )
            .child(
                nsh_flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .nodes_draggable(false)
                    .render_node(|node: &NodeRender| text(node.label.clone())),
            )
    }

    macro_rules! perf08_hosts {
        ($($name:ident: $count:expr),* $(,)?) => {
            $(
                #[component]
                fn $name() -> impl IntoElement {
                    perf08_host($count)
                }
            )*
        };
    }

    perf08_hosts!(
        Perf08Host1k: 1_000,
        Perf08Host10k: 10_000,
        Perf08Host50k: 50_000,
    );

    #[test]
    #[ignore = "manual selection-change timing harness"]
    #[expect(
        clippy::print_stderr,
        reason = "the ignored timing harness prints its measurements when run manually"
    )]
    fn perf08_selection_timing() -> Result<(), String> {
        use std::hint::black_box;
        use std::time::Instant;

        for (count, root) in [
            (1_000, Root::of::<Perf08Host1k>()),
            (10_000, Root::of::<Perf08Host10k>()),
            (50_000, Root::of::<Perf08Host50k>()),
        ] {
            let mut app = start_desktop(root)?;
            app.wait_for_within("n0", Duration::from_secs(60))?;
            let mut samples = Vec::new();
            for _ in 0..3 {
                let started = Instant::now();
                app.press("id:sel-toggle")?;
                samples.push(started.elapsed());
            }
            black_box(app.screen().texts().len());
            eprintln!("perf08_selection count={count} samples={samples:?}");
        }

        Ok(())
    }

    fn sample_nodes() -> Vec<NodeRender> {
        vec![
            NodeRender::new("a", 20.0, 40.0, "Node A"),
            NodeRender::new("b", 120.0, 140.0, "Node B"),
            NodeRender::new("c", 230.0, 70.0, "Node C"),
        ]
    }

    fn sample_edges() -> Vec<EdgeRender> {
        vec![
            EdgeRender {
                id: "e1".into(),
                source: "a".into(),
                source_handle: None,
                target: "b".into(),
                target_handle: None,
                selected: false,
                ..EdgeRender::default()
            },
            EdgeRender {
                id: "e2".into(),
                source: "b".into(),
                source_handle: None,
                target: "c".into(),
                target_handle: None,
                selected: false,
                ..EdgeRender::default()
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
                nsh_flow_view()
                    .nodes(sample_nodes())
                    .edges(sample_edges())
                    .viewport(move || Some(viewport.get()))
                    // Nodes disabled: a drag on one falls through to the
                    // canvas pan this host mirrors.
                    .nodes_draggable(false)
                    .render_node(|node: &NodeRender| text(node.label.clone()))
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

    /// A host that unmounts the canvas: its cleanup must not touch a
    /// signal the owner already disposed.
    #[component]
    fn UnmountHost() -> impl IntoElement {
        let shown = signal(true);

        view()
            .size_full()
            .child(
                button()
                    .test_id("unmount-toggle")
                    .on_press(move || shown.set(!shown.get()))
                    .child(text("toggle")),
            )
            .child(when(
                move || shown.get(),
                || {
                    nsh_flow_view()
                        .nodes(sample_nodes())
                        .edges(sample_edges())
                        .render_node(|node: &NodeRender| text(node.label.clone()))
                },
            ))
    }

    #[test]
    fn unmounting_the_flow_view_does_not_panic() -> Result<(), String> {
        use std::sync::Once;
        use std::sync::atomic::{AtomicUsize, Ordering};

        static DISPOSED: AtomicUsize = AtomicUsize::new(0);
        static HOOK: Once = Once::new();

        // A component's panic is caught by the engine and printed, so the
        // test only sees it through the hook.
        HOOK.call_once(|| {
            let previous = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                let payload = info.payload();
                let message = payload
                    .downcast_ref::<&str>()
                    .copied()
                    .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                    .unwrap_or_default();

                if message.contains("after its owner was disposed") {
                    DISPOSED.fetch_add(1, Ordering::SeqCst);
                }

                previous(info);
            }));
        });

        let before = DISPOSED.load(Ordering::SeqCst);
        let mut app = Headless::start(EngineConfig::new(Root::of::<UnmountHost>()))
            .map_err(|error| error.to_string())?;

        app.wait_for("Node A")?;
        app.press("unmount-toggle")?;
        app.wait_for_gone("Node A", Duration::from_secs(5))?;
        app.wait(Duration::from_millis(100))?;

        if DISPOSED.load(Ordering::SeqCst) != before {
            return Err(
                "unmounting read or wrote a signal after its owner was disposed".to_owned(),
            );
        }

        Ok(())
    }

    /// The nodes of the hover host: an edge between them crosses the middle
    /// of a 900x600 canvas.
    fn hover_nodes() -> Vec<NodeRender> {
        vec![
            NodeRender::new("a", 250.0, 272.0, "Node A"),
            NodeRender::new("b", 500.0, 272.0, "Node B"),
        ]
    }

    fn hover_edges() -> Vec<EdgeRender> {
        vec![
            EdgeRender {
                id: "e1".into(),
                source: "a".into(),
                target: "b".into(),
                ..EdgeRender::default()
            },
            // Hidden: it must never report a hover.
            EdgeRender {
                id: "e2".into(),
                source: "a".into(),
                target: "b".into(),
                hidden: true,
                ..EdgeRender::default()
            },
        ]
    }

    /// Appends a hover event to `log`, keeping the last ten.
    fn record_hover(log: Signal<Vec<String>>, entry: String) {
        log.update(|entries| {
            entries.push(entry);
            if entries.len() > 20 {
                entries.remove(0);
            }
        });
    }

    /// A host that records every hover event the canvas reports.
    #[component]
    fn HoverHost() -> impl IntoElement {
        let log = signal(Vec::<String>::new());

        view()
            .size_full()
            .bg(move || theme().background)
            .child(
                nsh_flow_view()
                    .nodes(hover_nodes())
                    .edges(hover_edges())
                    .render_node(|node: &NodeRender| text(node.label.clone()))
                    .on_node_mouse_enter(move |event: &NodePointerEvent| {
                        record_hover(log, format!("node enter {}", event.node.id));
                    })
                    .on_node_mouse_leave(move |event: &NodePointerEvent| {
                        record_hover(log, format!("node leave {}", event.node.id));
                    })
                    .on_node_mouse_move(move |event: &NodePointerEvent| {
                        record_hover(log, format!("node move {}", event.node.id));
                    })
                    .on_edge_mouse_enter(move |event: &EdgePointerEvent| {
                        record_hover(log, format!("edge enter {}", event.edge.id));
                    })
                    .on_edge_mouse_leave(move |event: &EdgePointerEvent| {
                        record_hover(log, format!("edge leave {}", event.edge.id));
                    })
                    .on_edge_mouse_move(move |event: &EdgePointerEvent| {
                        record_hover(log, format!("edge move {}", event.edge.id));
                    })
                    .on_pane_mouse_enter(move |_event: &PaneEvent| {
                        record_hover(log, "pane enter".to_owned());
                    })
                    .on_pane_mouse_leave(move |_event: &PaneEvent| {
                        record_hover(log, "pane leave".to_owned());
                    })
                    .on_pane_mouse_move(move |_event: &PaneEvent| {
                        record_hover(log, "pane move".to_owned());
                    }),
            )
            .child(
                view()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .child(text(move || log.get().join(" | ")).test_id("hover-readout")),
            )
    }

    fn wait_for_hover(app: &mut Headless, needle: &str) -> Result<(), String> {
        app.wait_until("the hover readout", Duration::from_secs(2), |screen| {
            screen.texts().iter().any(|text| text.contains(needle))
        })
    }

    fn wait_for_hover_count(app: &mut Headless, needle: &str, count: usize) -> Result<(), String> {
        app.wait_until("the hover count", Duration::from_secs(2), |screen| {
            screen
                .texts()
                .iter()
                .any(|text| text.matches(needle).count() == count)
        })
    }

    fn hover_readout(app: &Headless) -> String {
        app.screen().texts().join(" | ")
    }

    #[test]
    fn hovering_a_node_reports_enter_and_leave() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<HoverHost>())?;
        app.wait_for("Node A")?;

        app.hover("Node A")?;
        wait_for_hover(&mut app, "node enter a")?;

        let seen = hover_readout(&app);
        if seen.contains("edge enter") {
            return Err(format!("a node hover reported an edge: {seen}"));
        }

        app.hover("flow")?;
        wait_for_hover(&mut app, "node leave a")?;

        Ok(())
    }

    #[test]
    fn hovering_the_pane_reports_enter_move_and_leave() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<HoverHost>())?;
        app.wait_for("Node A")?;

        app.hover("flow")?;
        wait_for_hover(&mut app, "pane enter")?;
        wait_for_hover(&mut app, "pane move")?;

        // The readout sits beside the canvas, so hovering it leaves the pane.
        app.hover("hover-readout")?;
        wait_for_hover(&mut app, "pane leave")?;

        Ok(())
    }

    #[test]
    fn hovering_an_edge_reports_enter_move_and_leave() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<HoverHost>())?;
        app.wait_for("Node A")?;

        // The canvas middle lies on the edge between the two nodes.
        app.hover("flow")?;
        wait_for_hover_count(&mut app, "edge enter e1", 1)?;
        wait_for_hover(&mut app, "edge move e1")?;

        let seen = hover_readout(&app);
        let (Some(enter_at), Some(move_at), Some(pane_at)) = (
            seen.find("edge enter e1"),
            seen.find("edge move e1"),
            seen.find("pane move"),
        ) else {
            return Err(format!("missing the hovered edge sequence: {seen}"));
        };

        if !(enter_at < move_at && move_at < pane_at) {
            return Err(format!("edge events must precede the pane move: {seen}"));
        }

        if seen.contains("edge enter e2") {
            return Err(format!("a hidden edge reported a hover: {seen}"));
        }

        app.hover("Node A")?;
        wait_for_hover(&mut app, "edge leave e1")?;

        Ok(())
    }

    #[test]
    fn leaving_the_pane_clears_the_hovered_edge() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<HoverHost>())?;
        app.wait_for("Node A")?;

        app.hover("flow")?;
        wait_for_hover(&mut app, "edge enter e1")?;

        app.hover("hover-readout")?;
        wait_for_hover(&mut app, "edge leave e1")?;
        wait_for_hover(&mut app, "pane leave")?;

        Ok(())
    }

    /// The cross-layer hit graph: container `g` with child `k`, regular node
    /// `r` over `g`, an above-nodes edge `above` (`k` -> `b`) and a
    /// below-nodes edge `below` (`a` -> `d`) crossing `g`.
    ///
    /// The 1 x 1 probes sit at exact flow points so a selector-centered
    /// hover or right click lands where the test wants: on `above` over the
    /// container, on `below` over the container, and on `above` over `r`.
    /// The `probe-in-g-*` probes render inside the container's own node view
    /// at the same two edge-crossing points, so a selector press on them is
    /// delivered through the node view itself. `initial_viewport` seeds the
    /// canvas: unset (identity) for `CrossLayerHitHost`, zoomed and panned
    /// for `ZoomedCrossLayerHitHost`.
    #[expect(
        clippy::too_many_lines,
        reason = "one fixture host builds the whole cross-layer graph and its readouts"
    )]
    fn cross_layer_graph_host(initial_viewport: Option<Viewport>) -> impl IntoElement {
        let log = signal(Vec::<String>::new());
        let push = move |entry: String| {
            log.update(|entries| entries.push(entry));
        };

        let node = |id: &str, x: f64, y: f64, w: f64, h: f64, z: i32, parent: Option<&str>| {
            let mut node = NodeRender::new(id, x, y, id.to_uppercase());
            node.width = Some(w);
            node.height = Some(h);
            node.z_index = Some(z);
            node.parent_id = parent.map(str::to_owned);

            node
        };
        let edge = |id: &str, source: &str, target: &str| EdgeRender {
            id: id.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            kind: Some(crate::bridge::EdgeKind::Straight),
            ..EdgeRender::default()
        };

        let nodes = vec![
            node("g", 0.0, 0.0, 400.0, 300.0, 1000, None),
            node("k", 10.0, 10.0, 50.0, 20.0, 0, Some("g")),
            node("r", 300.0, 60.0, 100.0, 60.0, 0, None),
            node("a", -100.0, 150.0, 50.0, 20.0, 0, None),
            node("b", 600.0, 150.0, 50.0, 20.0, 0, None),
            node("d", 700.0, 150.0, 50.0, 20.0, 0, None),
        ];
        let edges = vec![edge("above", "k", "b"), edge("below", "a", "d")];
        let probe = |id: &str, x: f32, y: f32| {
            view()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(1.0))
                .h(px(1.0))
                .test_id(id)
        };

        view()
            .size_full()
            .bg(move || theme().background)
            .child(
                nsh_flow_view()
                    .nodes(nodes)
                    .edges(edges)
                    .default_viewport(initial_viewport)
                    .render_node(|node: &NodeRender| {
                        let probe = |id: &str, x: f32, y: f32| {
                            view()
                                .absolute()
                                .left(px(x))
                                .top(px(y))
                                .w(px(1.0))
                                .h(px(1.0))
                                .test_id(id)
                        };
                        let content = view().child(text(node.label.clone()));

                        // Only the container carries the in-node probes, at
                        // the same flow points as the outer probes (`g` sits
                        // at the flow origin, so local == global here).
                        if node.id == "g" {
                            content
                                .child(probe("probe-in-g-above", 195.0, 55.0))
                                .child(probe("probe-in-g-below", 150.0, 160.0))
                                .into_element()
                        } else {
                            content.into_element()
                        }
                    })
                    .on_edge_mouse_enter(move |event: &EdgePointerEvent| {
                        push(format!("edge enter {}", event.edge.id));
                    })
                    .on_edge_mouse_leave(move |event: &EdgePointerEvent| {
                        push(format!("edge leave {}", event.edge.id));
                    })
                    .on_node_click(move |event: &NodePointerEvent| {
                        push(format!("nodeclick {}", event.node.id));
                    })
                    .on_edge_click(move |event: &EdgePointerEvent| {
                        push(format!("edgeclick {}", event.edge.id));
                    })
                    .on_node_context_menu(move |event: &NodeContextMenuEvent| {
                        push(format!("nodecontext {}", event.node.id));
                    })
                    .on_edge_context_menu(move |event: &EdgeContextMenuEvent| {
                        push(format!("edgecontext {}", event.edge.id));
                    })
                    .on_pane_context_menu(move |_event: &PaneEvent| {
                        push("panecontext".to_owned());
                    })
                    .on_aux_click(move |event: &AuxClickEvent| {
                        let target = event
                            .node
                            .as_ref()
                            .map(|node| node.id.clone())
                            .or_else(|| event.edge.as_ref().map(|edge| edge.id.clone()))
                            .unwrap_or_else(|| "pane".to_owned());

                        push(format!("aux {target}"));
                    })
                    .on_pane_press(move |_event: &PaneEvent| {
                        push("panepress".to_owned());
                    })
                    .child(probe("probe-above", 195.0, 55.0))
                    .child(probe("probe-below", 150.0, 160.0))
                    .child(probe("probe-regular", 330.0, 90.0)),
            )
            .child(
                view()
                    .absolute()
                    .top(px(500.0))
                    .left(px(0.0))
                    .child(text(move || log.get().join(" | ")).test_id("hit-readout")),
            )
    }

    /// The cross-layer graph at the identity viewport.
    #[component]
    fn CrossLayerHitHost() -> impl IntoElement {
        cross_layer_graph_host(None)
    }

    /// The cross-layer graph at zoom 2 over a (100, 50) pan, for the
    /// zoomed node-press deferral test.
    #[component]
    fn ZoomedCrossLayerHitHost() -> impl IntoElement {
        cross_layer_graph_host(Some(Viewport {
            x: 100.0,
            y: 50.0,
            zoom: 2.0,
        }))
    }

    #[test]
    fn cross_layer_targets_agree_across_pointer_paths() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<CrossLayerHitHost>())?;
        app.wait_for("G")?;

        let readout = |app: &Headless| app.screen().texts().join(" | ");

        // Hover: the above-nodes edge beats the container; the below-nodes
        // edge does not, and the regular node band wins over every edge.
        app.hover("probe-above")?;
        wait_log(&mut app, "edge enter above")?;
        app.hover("probe-regular")?;
        app.hover("probe-below")?;
        wait_log(&mut app, "edge leave above")?;
        let seen = readout(&app);
        if seen.matches("edge enter").count() != 1 {
            return Err(format!("a node hover entered an edge below it: {seen}"));
        }

        // Context menu: the same targets.
        app.right_click("probe-above")?;
        wait_log(&mut app, "edgecontext above")?;
        app.right_click("probe-below")?;
        wait_log(&mut app, "nodecontext g")?;
        app.right_click("probe-regular")?;
        wait_log(&mut app, "nodecontext r")?;
        let seen = readout(&app);
        if seen.contains("panecontext") {
            return Err(format!(
                "a context menu over a target reported the pane: {seen}"
            ));
        }

        // Aux click: the same targets.
        app.press_button(
            "flow",
            Some(point(px(195.0), px(55.0))),
            MouseButton::Middle,
        )?;
        wait_log(&mut app, "aux above")?;
        app.press_button(
            "flow",
            Some(point(px(150.0), px(160.0))),
            MouseButton::Middle,
        )?;
        wait_log(&mut app, "aux g")?;
        app.press_button(
            "flow",
            Some(point(px(330.0), px(90.0))),
            MouseButton::Middle,
        )?;
        wait_log(&mut app, "aux r")?;

        // Primary press: the pane resolves the above-nodes edge and owns it
        // alone (no node click under the edge). At the below-edge probe the
        // pane side resolves the container and stays silent; headless
        // `press_at("flow", ..)` reaches only the root canvas handler, so it
        // never delivers to the node view there — node-view delivery of a
        // container click is proven by the selector press below, and
        // press-gate agreement at that exact point is covered by the unit
        // tests (`an_edge_hit_follows_the_canvas_band_order` Press gate /
        // HitTables).
        app.press_at("flow", point(px(195.0), px(55.0)))?;
        wait_log(&mut app, "edgeclick above")?;
        let seen = readout(&app);
        if seen.matches("edgeclick").count() != 1
            || !seen.contains("edgeclick above")
            || seen.matches("nodeclick").count() != 0
        {
            return Err(format!(
                "the above-nodes press was not owned by the edge alone: {seen}"
            ));
        }

        app.press_at("flow", point(px(150.0), px(160.0)))?;
        let seen = readout(&app);
        if seen.matches("edgeclick").count() != 1 || seen.contains("panepress") {
            return Err(format!(
                "the below-nodes press did not stay silent on the pane side: {seen}"
            ));
        }

        app.press_at("flow", point(px(800.0), px(500.0)))?;
        wait_log(&mut app, "panepress")?;

        // The selector press lands on the container node itself (not on the
        // below-edge probe point) and reaches its node-view handler.
        app.press("label:node g")?;
        wait_log(&mut app, "nodeclick g")?;
        let seen = readout(&app);
        if seen.matches("edgeclick").count() != 1 {
            return Err(format!("the below-nodes press acted on an edge: {seen}"));
        }
        if seen.matches("nodeclick").count() != 1 || !seen.contains("nodeclick g") {
            return Err(format!(
                "the container press was not owned by the container alone: {seen}"
            ));
        }

        // Maximal node-side probes: presses delivered through the container's
        // own node view at the edge-crossing points. The above-nodes edge
        // owns the press there too (the node view defers: no new node
        // click), and under the below-nodes edge the container's click
        // lands (exactly one new node click).
        let nodeclicks_before = readout(&app).matches("nodeclick").count();
        app.press("probe-in-g-above")?;
        app.wait(Duration::from_millis(100))?;
        let seen = readout(&app);
        if seen.matches("nodeclick").count() != nodeclicks_before {
            return Err(format!(
                "the in-container above press reported a node click: {seen}"
            ));
        }

        let nodeclicks_before = readout(&app).matches("nodeclick").count();
        app.press("probe-in-g-below")?;
        app.wait_until(
            "the in-container below press",
            Duration::from_secs(2),
            |screen| screen.texts().join(" | ").matches("nodeclick").count() > nodeclicks_before,
        )?;
        let seen = readout(&app);
        if seen.matches("nodeclick").count() != nodeclicks_before + 1 {
            return Err(format!(
                "the in-container below press was not owned by the container: {seen}"
            ));
        }

        Ok(())
    }

    /// At zoom 2 over a (100, 50) pan, the container's press deferral still
    /// resolves the flow point: the in-container above probe defers to the
    /// above-nodes edge (no node click), and the below probe lands on the
    /// container (exactly one new node click).
    #[test]
    fn cross_layer_node_presses_defer_at_zoom() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<ZoomedCrossLayerHitHost>())?;
        app.wait_for("G")?;

        let readout = |app: &Headless| app.screen().texts().join(" | ");

        // The zoom actually applied: a pane press at screen (490, 160) is
        // flow (195, 55) only under zoom 2 over a (100, 50) pan, where the
        // above-nodes edge owns it over the container.
        app.press_at("flow", point(px(490.0), px(160.0)))?;
        wait_log(&mut app, "edgeclick above")?;

        let nodeclicks_before = readout(&app).matches("nodeclick").count();
        app.press("probe-in-g-above")?;
        app.wait(Duration::from_millis(100))?;
        let seen = readout(&app);
        if seen.matches("nodeclick").count() != nodeclicks_before {
            return Err(format!(
                "the zoomed in-container above press reported a node click: {seen}"
            ));
        }

        let nodeclicks_before = readout(&app).matches("nodeclick").count();
        app.press("probe-in-g-below")?;
        app.wait_until(
            "the zoomed in-container below press",
            Duration::from_secs(2),
            |screen| screen.texts().join(" | ").matches("nodeclick").count() > nodeclicks_before,
        )?;
        let seen = readout(&app);
        if seen.matches("nodeclick").count() != nodeclicks_before + 1
            || !seen.contains("nodeclick g")
        {
            return Err(format!(
                "the zoomed in-container below press was not owned by the container: {seen}"
            ));
        }

        Ok(())
    }

    /// A host whose canvas uses a 20-point threshold for pane and node drags.
    #[component]
    fn ThresholdHost() -> impl IntoElement {
        let panned = signal(false);
        let dragged = signal(false);
        let connected = signal(false);

        view()
            .size_full()
            .bg(move || theme().background)
            .child(
                text(move || {
                    format!(
                        "pane {} node {} connect {}",
                        panned.get(),
                        dragged.get(),
                        connected.get()
                    )
                })
                .test_id("threshold-readout"),
            )
            .child(
                nsh_flow_view()
                    .nodes(vec![NodeRender::new("a", 200.0, 150.0, "Node A")])
                    .pane_drag_threshold(20.0)
                    .node_drag_threshold(20.0)
                    .connection_drag_threshold(20.0)
                    .on_viewport_change(move |next: &Viewport| {
                        if next.x != 0.0 || next.y != 0.0 {
                            panned.set(true);
                        }
                    })
                    .on_node_drag_stop(move |_event: &NodeDragEvent| {
                        dragged.set(true);
                    })
                    .on_connect_start(move |_event: &ConnectStartEvent| {
                        connected.set(true);
                    }),
            )
    }

    #[test]
    fn thresholds_gate_pane_and_node_drags() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<ThresholdHost>())?;
        app.wait_for("Node A")?;
        app.wait_for("pane false node false connect false")?;

        // Below the threshold: nothing moves.
        app.drag("flow", point(px(10.0), px(0.0)), DragOptions::default())?;
        app.wait(Duration::from_millis(100))?;
        app.wait_for("pane false node false connect false")?;

        // Above it: the pane pans.
        app.drag("flow", point(px(30.0), px(0.0)), DragOptions::default())?;
        app.wait_for("pane true node false connect false")?;

        // The same threshold gates a node drag.
        app.drag("Node A", point(px(10.0), px(0.0)), DragOptions::default())?;
        app.wait(Duration::from_millis(100))?;
        app.wait_for("pane true node false connect false")?;

        app.drag("Node A", point(px(30.0), px(0.0)), DragOptions::default())?;
        app.wait_for("pane true node true connect false")?;

        // And a connection drag from a handle.
        app.drag(
            "handle a source default",
            point(px(10.0), px(0.0)),
            DragOptions::default(),
        )?;
        app.wait(Duration::from_millis(100))?;
        app.wait_for("pane true node true connect false")?;

        app.drag(
            "handle a source default",
            point(px(30.0), px(0.0)),
            DragOptions::default(),
        )?;
        app.wait_for("pane true node true connect true")?;

        Ok(())
    }

    /// A readout host for per-frame reports. With handlers it counts
    /// `onNodeDrag`/`onMove` reports; without, it registers neither (the
    /// stop handler always registers, so commits stay observable). A
    /// probe edge rides along so geometry following is observable
    /// either way (its layout corner is the straight edge's midpoint).
    fn live_report_view(with_handlers: bool) -> impl IntoElement {
        let drags = signal(0_u32);
        let moves = signal(0_u32);
        let last_drag = signal(String::from("-"));
        let committed = signal(false);

        let mut b = NodeRender::new("b", 500.0, 150.0, "Node B");
        b.width = Some(150.0);
        b.height = Some(56.0);
        let edge = EdgeRender {
            id: "e1".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            edge_type: Some("probe".to_owned()),
            kind: Some(crate::bridge::EdgeKind::Straight),
            ..EdgeRender::default()
        };

        let mut flow = nsh_flow_view()
            .nodes(vec![NodeRender::new("a", 200.0, 150.0, "Node A"), b])
            .edges(vec![edge]);

        if with_handlers {
            flow = flow
                .on_node_drag(move |event: &NodeDragEvent| {
                    drags.update(|count| *count += 1);
                    last_drag.set(format!("{:.0},{:.0}", event.node.x, event.node.y));
                })
                .on_move(move |_event: &MoveEvent| {
                    moves.update(|count| *count += 1);
                });
        }

        flow = flow
            .on_node_drag_stop(move |_event: &NodeDragEvent| {
                committed.set(true);
            })
            .child(
                nsh_flow_edge_type()
                    .kind("probe".to_owned())
                    .render(|_edge: &EdgeRender| text("probe").test_id("probe-edge")),
            );

        view()
            .size_full()
            .bg(move || theme().background)
            .child(
                text(move || {
                    format!(
                        "drags {} moves {} last {} committed {}",
                        drags.get(),
                        moves.get(),
                        last_drag.get(),
                        committed.get()
                    )
                })
                .test_id("live-report"),
            )
            .child(flow)
    }

    /// A host listening to the per-frame drag and move reports.
    #[component]
    fn LiveReportHost() -> impl IntoElement {
        live_report_view(true)
    }

    /// The same host registering no per-frame handlers.
    #[component]
    fn LiveReportOffHost() -> impl IntoElement {
        live_report_view(false)
    }

    /// One count out of a live-report readout (`drags N moves M ...`).
    fn report_count(readout: &str, label: &str) -> u32 {
        readout
            .split(label)
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .and_then(|count| count.parse().ok())
            .unwrap_or(0)
    }

    /// The live-report readout's text.
    fn live_text(app: &Headless) -> String {
        app.screen()
            .texts()
            .iter()
            .find(|text| text.starts_with("drags "))
            .map_or_else(String::new, |text| (*text).to_owned())
    }

    #[test]
    fn a_listening_host_receives_per_frame_reports_while_gestures_run() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<LiveReportHost>())?;
        app.wait_for("Node A")?;
        wait_log(&mut app, "drags 0 moves 0 last - committed false")?;

        // Per-frame drag reports arrive while the gesture is still held:
        // no stop has fired, so a moved readout can only be a live report.
        app.drag_and_hold(
            "label:node a",
            point(px(60.0), px(40.0)),
            DragOptions::default(),
        )?;
        app.wait_until("per-frame drag reports", Duration::from_secs(2), |screen| {
            screen
                .texts()
                .iter()
                .any(|text| report_count(text, "drags ") >= 2 && text.contains("committed false"))
        })?;

        app.drop_held()?;
        wait_log(&mut app, "committed true")?;

        // A pane pan reports its moves per frame too, through the one
        // pairing sink.
        app.drag("flow", point(px(80.0), px(60.0)), DragOptions::default())?;
        app.wait_until("per-frame pan reports", Duration::from_secs(2), |screen| {
            screen
                .texts()
                .iter()
                .any(|text| report_count(text, "moves ") >= 2)
        })?;

        Ok(())
    }

    #[test]
    fn geometry_follows_without_any_live_handlers() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<LiveReportOffHost>())?;
        app.wait_for("Node A")?;
        let before = probe_corner(&app)?;

        app.drag_and_hold(
            "label:node a",
            point(px(60.0), px(40.0)),
            DragOptions::default(),
        )?;

        // Geometry follows unconditionally: the probe label rides the
        // drag before any commit. (Whether the per-frame emits were
        // suppressed is not observable from outside — with no handler
        // registered the readout simply never moves either way.)

        // A straight edge's label is its midpoint: the node moved 60,40,
        // so the midpoint moves half of it while the gesture is held. The
        // drag applies over several frames, so wait for the full
        // half-offset (a weaker condition would assert mid-drag), then
        // assert it strictly.
        let expected = (30.0, 20.0);
        app.wait_until("the live label offset", Duration::from_secs(2), |screen| {
            screen
                .layout("id:probe-edge")
                .ok()
                .flatten()
                .is_some_and(|layout| {
                    offset_matches(
                        before,
                        (
                            f64::from(layout.bounds.origin.x.0),
                            f64::from(layout.bounds.origin.y.0),
                        ),
                        expected,
                    )
                })
        })?;

        let during = probe_corner(&app)?;
        assert_offset(before, during, expected, "the live label")?;

        let readout = live_text(&app);
        if !readout.starts_with("drags 0 moves 0 ") {
            return Err(format!(
                "expected no per-frame reports without handlers, got {readout}"
            ));
        }

        app.drop_held()?;
        wait_log(&mut app, "committed true")?;

        let after = probe_corner(&app)?;
        assert_offset(
            during,
            after,
            (0.0, 0.0),
            "the committed label settles where the live one was",
        )?;

        Ok(())
    }

    /// Two nodes joined by a straight edge whose content is a registered
    /// edge kind, so the label's layout position is the edge's midpoint.
    fn live_edge_view() -> impl IntoElement {
        let mut a = NodeRender::new("a", 100.0, 100.0, "Node A");
        a.width = Some(150.0);
        a.height = Some(56.0);
        let mut b = NodeRender::new("b", 400.0, 100.0, "Node B");
        b.width = Some(150.0);
        b.height = Some(56.0);
        let edge = EdgeRender {
            id: "e1".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            edge_type: Some("probe".to_owned()),
            kind: Some(crate::bridge::EdgeKind::Straight),
            ..EdgeRender::default()
        };

        view().flex_1().child(
            nsh_flow_view()
                .nodes(vec![a, b])
                .edges(vec![edge])
                .render_node(|node: &NodeRender| text(node.label.clone()))
                .child(
                    nsh_flow_edge_type()
                        .kind("probe".to_owned())
                        .render(|_edge: &EdgeRender| text("probe").test_id("probe-edge")),
                ),
        )
    }

    /// A default host whose edge content follows a node drag.
    #[component]
    fn DefaultEdgeLabelHost() -> impl IntoElement {
        live_edge_view()
    }

    /// The laid-out corner of the probe edge's content.
    fn probe_corner(app: &Headless) -> Result<(f64, f64), String> {
        corner(app, "id:probe-edge")
    }

    #[test]
    fn a_dragged_node_carries_its_edge_label_by_default() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<DefaultEdgeLabelHost>())?;
        app.wait_for("Node A")?;
        let before = probe_corner(&app)?;

        app.drag_and_hold(
            "label:node a",
            point(px(60.0), px(40.0)),
            DragOptions::default(),
        )?;
        // A straight edge's label is its midpoint: the node moved 60,40, so
        // the midpoint moves half of it while the gesture is held. The drag
        // applies over several frames, so wait for the full half-offset (a
        // weaker condition would assert mid-drag), then assert it strictly.
        let expected = (30.0, 20.0);
        app.wait_until("the live label offset", Duration::from_secs(2), |screen| {
            screen
                .layout("id:probe-edge")
                .ok()
                .flatten()
                .is_some_and(|layout| {
                    offset_matches(
                        before,
                        (
                            f64::from(layout.bounds.origin.x.0),
                            f64::from(layout.bounds.origin.y.0),
                        ),
                        expected,
                    )
                })
        })?;

        let during = probe_corner(&app)?;
        assert_offset(before, during, expected, "the live label")?;

        app.drop_held()?;
        let after = probe_corner(&app)?;
        assert_offset(
            during,
            after,
            (0.0, 0.0),
            "the committed label settles where the live one was",
        )?;

        Ok(())
    }

    /// Two nodes joined by a straight edge whose content is a registered
    /// edge kind, so its laid-out position shows the live drag's offset.
    fn live_snap_view(extent: Option<Extent>) -> impl IntoElement {
        let mut a = NodeRender::new("a", 100.0, 100.0, "Node A");
        a.width = Some(150.0);
        a.height = Some(56.0);
        let mut b = NodeRender::new("b", 400.0, 100.0, "Node B");
        b.width = Some(150.0);
        b.height = Some(56.0);
        let edge = EdgeRender {
            id: "e1".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            edge_type: Some("probe".to_owned()),
            kind: Some(crate::bridge::EdgeKind::Straight),
            ..EdgeRender::default()
        };

        let mut builder = nsh_flow_view()
            .nodes(vec![a, b])
            .edges(vec![edge])
            .snap_to_grid(true)
            .snap_grid(Some(Point { x: 50.0, y: 50.0 }))
            .render_node(|node: &NodeRender| text(node.label.clone()).test_id("live-node-content"));

        if let Some(extent) = extent {
            builder = builder.node_extent(Some(extent));
        }

        view().flex_1().child(
            builder.child(
                nsh_flow_edge_type()
                    .kind("probe".to_owned())
                    .render(|_edge: &EdgeRender| text("probe").test_id("probe-edge")),
            ),
        )
    }

    /// A host whose live drag snaps to the grid.
    #[component]
    fn LiveSnapHost() -> impl IntoElement {
        live_snap_view(None)
    }

    /// A controller-backed host with one labeled edge, for the live drag's
    /// label after the commit.
    #[component]
    fn LiveControllerLabelHost() -> impl IntoElement {
        let selection_text = signal("sel -".to_owned());
        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: vec![
                ControllerNode {
                    id: "a".into(),
                    x: 100.0,
                    y: 100.0,
                    width: Some(150.0),
                    height: Some(56.0),
                    selected: true,
                    label: Some("Node A".into()),
                    ..Default::default()
                },
                ControllerNode {
                    id: "b".into(),
                    x: 400.0,
                    y: 100.0,
                    width: Some(150.0),
                    height: Some(56.0),
                    label: Some("Node B".into()),
                    ..Default::default()
                },
            ],
            initial_edges: vec![ControllerEdge {
                id: "e1".into(),
                source: "a".into(),
                target: "b".into(),
                label: Some("L".into()),
                ..Default::default()
            }],
            viewport: Some(Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            }),
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));

        view()
            .flex_1()
            .child(
                text(move || selection_text.get())
                    .test_id("sel-out")
                    .text_color(move || theme().foreground),
            )
            .child(
                nsh_flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .on_selection_change(move |event: &crate::bridge::SelectionEvent| {
                        selection_text.set(format!(
                            "sel {}n {}e",
                            event.nodes.len(),
                            event.edges.len()
                        ));
                    })
                    .render_node(|node: &NodeRender| {
                        let id = if node.id == "a" { "node-a" } else { "node-b" };
                        text(node.label.clone()).test_id(id)
                    }),
            )
    }

    #[test]
    fn a_controller_drag_keeps_the_label_at_the_committed_box() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<LiveControllerLabelHost>())?;
        app.wait_for("Node A")?;
        let before = corner(&app, "text:L")?;

        app.drag_and_hold(
            "label:node a",
            point(px(60.0), px(40.0)),
            DragOptions::default(),
        )?;

        app.wait_until("the live label", Duration::from_secs(2), |screen| {
            screen
                .layout("text:L")
                .ok()
                .flatten()
                .is_some_and(|layout| f64::from(layout.bounds.origin.x.0) > before.0 + 1.0)
        })?;

        app.drop_held()?;
        app.wait(Duration::from_millis(300))?;

        let after = corner(&app, "text:L")?;
        assert_offset(before, after, (30.0, 20.0), "the committed label")?;

        Ok(())
    }

    /// A host whose live drag is clamped by a node extent.
    #[component]
    fn LiveExtentHost() -> impl IntoElement {
        live_snap_view(Some(Extent::Rect(Rect {
            x: 0.0,
            y: 0.0,
            width: 300.0,
            height: 300.0,
        })))
    }

    /// A host that reports the running node drag's positions.
    #[component]
    fn LiveDragEventHost() -> impl IntoElement {
        let readout = signal("move -".to_owned());
        let nodes = vec![NodeRender::new("a", 100.0, 100.0, "Node A")];

        view()
            .flex_1()
            .child(
                text(move || readout.get())
                    .test_id("live-move")
                    .text_color(move || theme().foreground),
            )
            .child(
                nsh_flow_view()
                    .nodes(nodes)
                    .render_node(|node: &NodeRender| text(node.label.clone()))
                    .on_node_drag(move |event: &NodeDragEvent| {
                        readout.set(format!(
                            "move {} {},{} x{}",
                            event.node.id,
                            event.node.x.round(),
                            event.node.y.round(),
                            event.nodes.len(),
                        ));
                    }),
            )
    }

    #[test]
    fn a_live_node_drag_reports_moves_while_the_drag_runs() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<LiveDragEventHost>())?;
        app.wait_for("move -")?;

        app.drag_and_hold(
            "label:node a",
            point(px(40.0), px(30.0)),
            DragOptions::default(),
        )?;

        // The gesture is still held: no stop has fired yet, so a position
        // report here can only come from the per-move event.
        app.wait_until("a live move report", Duration::from_secs(2), |screen| {
            screen
                .texts()
                .iter()
                .any(|text| text.starts_with("move a ") && *text != "move a 100,100")
        })?;

        app.drop_held()?;

        Ok(())
    }

    #[test]
    fn a_live_node_drag_snaps_before_the_commit() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<LiveSnapHost>())?;
        app.wait_for("Node A")?;
        let before = corner(&app, "id:probe-edge")?;

        app.drag_and_hold(
            "label:node a",
            point(px(37.0), px(23.0)),
            DragOptions::default(),
        )?;

        // 37,23 snaps to 50,0 on the 50-point grid while the gesture is held;
        // a straight edge's midpoint takes half of that.
        app.wait_until("the live snapped label", Duration::from_secs(2), |screen| {
            screen
                .layout("id:probe-edge")
                .ok()
                .flatten()
                .is_some_and(|layout| f64::from(layout.bounds.origin.x.0) >= before.0 + 24.0)
        })?;

        let during = corner(&app, "id:probe-edge")?;
        assert_offset(before, during, (25.0, 0.0), "the live snapped label")?;

        app.drop_held()?;
        let after = corner(&app, "id:probe-edge")?;
        assert_offset(
            during,
            after,
            (0.0, 0.0),
            "the commit lands on the live offset",
        )?;

        // A second drag starts from the committed box with no stale live
        // offset: a small move that snaps back to the same box leaves the
        // label where the commit put it.
        app.drag_and_hold(
            "label:node a",
            point(px(20.0), px(20.0)),
            DragOptions::default(),
        )?;
        app.wait(Duration::from_millis(50))?;
        let second = corner(&app, "id:probe-edge")?;
        assert_offset(
            after,
            second,
            (0.0, 0.0),
            "the next drag starts from the commit",
        )?;
        app.drop_held()?;

        Ok(())
    }

    #[test]
    fn a_live_drag_clamps_at_the_extent() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<LiveExtentHost>())?;
        app.wait_for("Node A")?;
        let before = corner(&app, "id:probe-edge")?;

        app.drag_and_hold(
            "label:node a",
            point(px(200.0), px(200.0)),
            DragOptions::default(),
        )?;
        app.wait_until("the live clamped label", Duration::from_secs(2), |screen| {
            screen
                .layout("id:probe-edge")
                .ok()
                .flatten()
                .is_some_and(|layout| f64::from(layout.bounds.origin.x.0) >= before.0 + 24.0)
        })?;

        // The 150 x 56 box cannot pass a 300 x 300 extent: its corner stops
        // at 150,244 from a base of 100,100, so the midpoint takes 25,72.
        let during = corner(&app, "id:probe-edge")?;
        assert_offset(before, during, (25.0, 72.0), "the live clamped label")?;

        app.drop_held()?;
        let after = corner(&app, "id:probe-edge")?;
        assert_offset(during, after, (0.0, 0.0), "the commit keeps the live box")?;

        Ok(())
    }

    /// Two selected nodes under a view extent: a narrow reference and a
    /// wide carried node whose clamps differ, so a shared-offset frame
    /// would ride the reference delta while its own commit delta differs.
    #[component]
    fn LiveClampFrameHost() -> impl IntoElement {
        let mut a = NodeRender::new("a", 10.0, 20.0, "Node A");
        a.width = Some(20.0);
        a.height = Some(56.0);
        a.selected = true;

        let mut b = NodeRender::new("b", 100.0, 20.0, "Node B");
        b.width = Some(150.0);
        b.height = Some(56.0);
        b.selected = true;

        let readout = signal("clampmove -".to_owned());

        view()
            .flex_1()
            .child(
                text(move || readout.get())
                    .test_id("clamp-move")
                    .text_color(move || theme().foreground),
            )
            .child(
                nsh_flow_view()
                    .nodes(vec![a, b])
                    .node_extent(Some(Extent::Rect(Rect {
                        x: 0.0,
                        y: 0.0,
                        width: 300.0,
                        height: 200.0,
                    })))
                    .render_node(|node: &NodeRender| text(node.label.clone()))
                    .on_node_drag(move |event: &NodeDragEvent| {
                        if let Some(carried) = event.nodes.iter().find(|node| node.id == "b") {
                            readout.set(format!(
                                "clampmove {},{}",
                                carried.x.round(),
                                carried.y.round()
                            ));
                        }
                    }),
            )
    }

    #[test]
    fn a_carried_nodes_live_report_rides_its_own_clamped_delta() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<LiveClampFrameHost>())?;
        // Node A's 20pt frame clips its own text headless, so Node B is
        // the mounted proof; A's frame is still pressable by label below.
        app.wait_for("Node B")?;
        let before_a = corner(&app, "label:node a")?;
        let before_b = corner(&app, "label:node b")?;

        app.drag_and_hold(
            "label:node a",
            point(px(500.0), px(0.0)),
            DragOptions::default(),
        )?;

        // Headless layout bounds are layout bounds: they exclude the
        // animated frame transforms, so a frame's mid-drag corner is not
        // observable there (verified: corners stay at their committed
        // layout spots throughout the hold, then jump to the commit).
        // What is observable mid-drag is the per-frame report the follow
        // loop threads from the same commits it stamps into the frames'
        // per-node offsets: the carried node's reported position clamps
        // at its own 150, never the reference delta's 370. The pair-write
        // itself is covered by the shared-function invariant — one
        // `live_deltas` map feeds both the folded generation and the
        // frame offsets — pinned directly by the fold tests
        // (`the_live_fold_clamps_a_carried_box_like_the_commit`, the
        // descendant fold test) and `live_deltas_matches_the_commits`.
        app.wait_until(
            "the carried node's clamped live position",
            Duration::from_secs(2),
            |screen| {
                screen
                    .texts()
                    .iter()
                    .any(|text| text.starts_with("clampmove 150,"))
            },
        )?;

        app.drop_held()?;
        app.wait(Duration::from_millis(100))?;

        // Post-commit the layout corners land on the same per-item
        // clamps: reference +270 (base 10 → 280), carried +50 (100 → 150).
        let after_a = corner(&app, "label:node a")?;
        assert_offset(before_a, after_a, (270.0, 0.0), "the committed reference")?;

        let after_b = corner(&app, "label:node b")?;
        assert_offset(before_b, after_b, (50.0, 0.0), "the committed carried node")?;

        Ok(())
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

    /// A host that gives `NshFlowView` a controller and shows what the
    /// controller reports back, so a drag proves both the commit and the
    /// mirror.
    #[component]
    fn ControllerHost() -> impl IntoElement {
        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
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
                    ..Default::default()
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
                    ..Default::default()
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
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));

        let position_text = signal(String::new());
        position_text.set(positions(&flow.with(Controller::get_nodes)));
        let viewport_text = signal(String::new());
        viewport_text.set(format!(
            "vp {}",
            viewport_readout(flow.with(Controller::get_viewport))
        ));

        let drag_start_text = signal(String::new());
        let drag_stop_text = signal(String::new());
        let stops = stored(Vec::<Stop>::new());
        let node_instance = flow.clone();
        let node_stop = flow.with(|controller| {
            let target = position_text;
            controller.on_nodes_change_native(move |nodes| target.set(positions(nodes)))
        });
        let viewport_stop = flow.with(|controller| {
            let target = viewport_text;
            controller.on_viewport_change_native(move |next| {
                target.set(format!("vp {}", viewport_readout((*next).into())));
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
                nsh_flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .render_node(|node: &NodeRender| text(node.label.clone()))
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

    /// A canvas with an `EdgeText` child, to prove the label mounts and
    /// reads its props.
    #[component]
    fn EventLogHost() -> impl IntoElement {
        let log = signal("events -".to_owned());
        let push = move |line: String| {
            log.update(|text| {
                text.push_str(" · ");
                text.push_str(&line);
            });
        };

        let mut nodes = sample_nodes();
        for node in &mut nodes {
            if node.id == "a" || node.id == "b" {
                node.selected = true;
            }
        }

        view()
            .flex_1()
            .child(text(move || log.get()).test_id("event-log"))
            .child(
                nsh_flow_view()
                    .nodes(nodes)
                    .edges(sample_edges())
                    .connect_on_click(true)
                    .selection_on_drag(true)
                    .on_init(move |event: &InitEvent| {
                        push(format!("init {}", event.viewport.zoom));
                    })
                    .on_node_click(move |event: &NodePointerEvent| {
                        push(format!("nodeclick {}", event.node.id));
                    })
                    .on_node_double_click(move |event: &NodePointerEvent| {
                        push(format!("nodedbl {}", event.node.id));
                    })
                    .on_edge_click(move |event: &EdgePointerEvent| {
                        push(format!("edgeclick {}", event.edge.id));
                    })
                    .on_edge_double_click(move |event: &EdgePointerEvent| {
                        push(format!("edgedbl {}", event.edge.id));
                    })
                    .on_pane_scroll(move |event: &PaneScrollEvent| {
                        push(format!("scroll {:.0}", event.delta.y));
                    })
                    .on_selection_start(move |event: &PaneEvent| {
                        push(format!("selstart {:.0}", event.position.x));
                    })
                    .on_selection_end(move |event: &PaneEvent| {
                        push(format!("selend {:.0}", event.position.x));
                    })
                    .on_selection_drag_start(move |event: &SelectionDragEvent| {
                        push(format!("seldragstart {}", event.nodes.len()));
                    })
                    .on_selection_drag(move |event: &SelectionDragEvent| {
                        push(format!("seldrag {}", event.nodes.len()));
                    })
                    .on_selection_drag_stop(move |event: &SelectionDragEvent| {
                        push(format!("seldragstop {}", event.nodes.len()));
                    })
                    .on_node_drag_stop(move |event: &NodeDragEvent| {
                        push(format!("nodedragstop {}", event.nodes.len()));
                    })
                    .on_nodes_delete(move |event: &NodesDeleteEvent| {
                        push(format!("nodesdelete {}", event.nodes.len()));
                    })
                    .on_delete(move |event: &DeleteEvent| {
                        push(format!(
                            "delete {} {}",
                            event.nodes.len(),
                            event.edges.len()
                        ));
                    })
                    .on_edges_delete(move |event: &EdgesDeleteEvent| {
                        push(format!("edgesdelete {}", event.edges.len()));
                    })
                    .on_pane_context_menu(move |_event: &PaneEvent| {
                        push("panecontext".to_owned());
                    })
                    .on_node_context_menu(move |event: &NodeContextMenuEvent| {
                        push(format!("nodecontext {}", event.node.id));
                    })
                    .on_edge_context_menu(move |event: &EdgeContextMenuEvent| {
                        push(format!("edgecontext {}", event.edge.id));
                    })
                    .on_selection_context_menu(move |event: &SelectionContextMenuEvent| {
                        push(format!("selcontext {}", event.nodes.len()));
                    })
                    .on_aux_click(move |event: &AuxClickEvent| {
                        let target = event
                            .node
                            .as_ref()
                            .map(|node| node.id.clone())
                            .or_else(|| event.edge.as_ref().map(|edge| edge.id.clone()))
                            .unwrap_or_else(|| "pane".to_owned());

                        push(format!("aux {target}"));
                    })
                    .on_click_connect_start(move |event: &ConnectStartEvent| {
                        push(format!("clickconnectstart {}", event.node));
                    })
                    .on_click_connect_end(move |event: &ClickConnectEndEvent| {
                        push(format!("clickconnectend {}", event.connection.is_some()));
                    }),
            )
    }

    #[test]
    fn node_and_init_events_carry_their_payloads() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<EventLogHost>())?;
        wait_log(&mut app, "init 1")?;

        app.press("label:node a")?;
        wait_log(&mut app, "nodeclick a")?;
        app.press("label:node a")?;
        wait_log(&mut app, "nodedbl a")?;

        Ok(())
    }

    #[test]
    fn edge_and_pane_scroll_events_carry_their_payloads() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<EventLogHost>())?;
        wait_log(&mut app, "init 1")?;

        app.press_at("flow", point(px(145.0), px(118.0)))?;
        wait_log(&mut app, "edgeclick e1")?;
        app.press_at("flow", point(px(145.0), px(118.0)))?;
        wait_log(&mut app, "edgedbl e1")?;

        app.wheel("flow", point(px(0.0), px(-10.0)))?;
        wait_log(&mut app, "scroll -10")?;

        Ok(())
    }

    #[test]
    fn selection_events_follow_the_marquee() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<EventLogHost>())?;
        wait_log(&mut app, "init 1")?;

        app.drag("flow", point(px(120.0), px(120.0)), DragOptions::default())?;
        wait_log(&mut app, "selstart")?;
        wait_log(&mut app, "selend")?;

        Ok(())
    }

    #[test]
    fn selection_drag_events_follow_a_multi_node_drag() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<EventLogHost>())?;
        wait_log(&mut app, "init 1")?;

        app.drag_and_hold(
            "label:node a",
            { point(px(60.0), px(40.0)) },
            DragOptions::default(),
        )?;
        wait_log(&mut app, "seldragstart 2")?;

        // Per-move selection reports arrive while the gesture is still
        // held, before any stop has fired.
        app.wait_until(
            "per-move selection drag reports",
            Duration::from_secs(2),
            |screen| {
                let joined = screen.texts().join(" ");
                joined.matches("seldrag 2").count() >= 2 && !joined.contains("seldragstop")
            },
        )?;

        app.drop_held()?;
        wait_log(&mut app, "nodedragstop 2")?;
        wait_log(&mut app, "seldragstop 2")?;

        Ok(())
    }

    #[test]
    fn delete_events_report_each_kind() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<EventLogHost>())?;
        wait_log(&mut app, "init 1")?;

        app.press("label:node c")?;
        app.press_key("Backspace")?;
        wait_log(&mut app, "edgesdelete 1")?;
        wait_log(&mut app, "nodesdelete 1")?;
        wait_log(&mut app, "delete 1 1")?;

        let log = app
            .screen()
            .texts()
            .into_iter()
            .find(|text| text.contains("edgesdelete"))
            .unwrap_or_default();
        let edges_at = log.find("edgesdelete").unwrap_or(usize::MAX);
        let nodes_at = log.find("nodesdelete").unwrap_or(0);
        let delete_at = log.find("delete 1 1").unwrap_or(0);

        if !(edges_at < nodes_at && nodes_at < delete_at) {
            return Err(format!("delete event order was {log}"));
        }

        Ok(())
    }

    #[test]
    fn context_menu_events_name_the_target() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<EventLogHost>())?;
        wait_log(&mut app, "init 1")?;

        app.right_click("label:node a")?;
        wait_log(&mut app, "nodecontext a")?;
        wait_log(&mut app, "selcontext 2")?;

        app.right_click("label:edge e1")?;
        wait_log(&mut app, "edgecontext e1")?;

        app.right_click("flow")?;
        wait_log(&mut app, "selcontext 2")?;
        wait_log(&mut app, "panecontext")?;

        Ok(())
    }

    #[test]
    fn an_edge_only_delete_skips_the_node_event() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<EventLogHost>())?;
        wait_log(&mut app, "init 1")?;

        app.press_at("flow", point(px(145.0), px(118.0)))?;
        wait_log(&mut app, "edgeclick e1")?;
        app.press_key("Backspace")?;
        wait_log(&mut app, "edgesdelete 1")?;
        wait_log(&mut app, "delete 0 1")?;

        if app
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("nodesdelete"))
        {
            return Err("an edge-only delete emitted NodesDelete".to_owned());
        }

        Ok(())
    }

    #[test]
    fn context_on_an_unselected_node_skips_the_selection_menu() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<EventLogHost>())?;
        wait_log(&mut app, "init 1")?;

        app.right_click("label:node c")?;
        wait_log(&mut app, "nodecontext c")?;

        if app
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("selcontext"))
        {
            return Err("an unselected node reported a selection context menu".to_owned());
        }

        Ok(())
    }

    #[test]
    fn context_on_empty_pane_with_no_selection_reports_only_the_pane() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<EventLogHost>())?;
        wait_log(&mut app, "init 1")?;

        app.press_at("flow", point(px(700.0), px(500.0)))?;
        app.right_click("flow")?;
        wait_log(&mut app, "panecontext")?;

        if app
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("selcontext"))
        {
            return Err("an empty selection reported a selection context menu".to_owned());
        }

        Ok(())
    }

    #[test]
    fn click_connect_events_bracket_the_gesture() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<EventLogHost>())?;
        wait_log(&mut app, "init 1")?;

        app.press("label:handle b source default")?;
        wait_log(&mut app, "clickconnectstart b")?;
        app.press("label:handle c target default")?;
        wait_log(&mut app, "clickconnectend true")?;

        // Pressing the armed handle again cancels with a null connection.
        app.press("label:handle b source default")?;
        wait_log(&mut app, "clickconnectstart b")?;
        app.press("label:handle b source default")?;
        wait_log(&mut app, "clickconnectend false")?;

        // A node press while armed cancels the connection too.
        app.press("label:handle b source default")?;
        app.press("label:node a")?;
        app.wait_until("second cancel", Duration::from_secs(2), |screen| {
            screen
                .texts()
                .iter()
                .any(|text| text.matches("clickconnectend false").count() >= 2)
        })?;

        Ok(())
    }

    #[component]
    fn EdgeLabelHost() -> impl IntoElement {
        let mut edges = sample_edges();
        edges[0].label = Some("Approved".to_owned());

        view().flex_1().child(
            nsh_flow_view()
                .nodes(sample_nodes())
                .edges(edges)
                .render_node(|node: &NodeRender| text(node.label.clone())),
        )
    }

    #[test]
    fn edge_labels_paint_their_text() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<EdgeLabelHost>())?;
        app.wait_for("Approved")?;

        Ok(())
    }

    /// Parallel straight labels between two fixed-size nodes, with an
    /// optional flow-space blocker node over the route's midpoint.
    fn label_collision_host(mode: Option<LabelCollision>, has_blocker: bool) -> impl IntoElement {
        let mut first = NodeRender::new("a", 20.0, 100.0, "A");
        first.width = Some(150.0);
        first.height = Some(56.0);
        let mut second = NodeRender::new("b", 720.0, 100.0, "B");
        second.width = Some(150.0);
        second.height = Some(56.0);
        let mut nodes = vec![first, second];
        if has_blocker {
            let mut cover = NodeRender::new("c", 300.0, 118.0, "C");
            cover.width = Some(320.0);
            cover.height = Some(20.0);
            nodes.push(cover);
        }
        let edge = |id: &str, label: &str| EdgeRender {
            id: id.to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            kind: Some(EdgeKind::Straight),
            label: Some(label.to_owned()),
            ..EdgeRender::default()
        };

        let edges = if has_blocker {
            vec![edge("e1", "Label")]
        } else {
            vec![edge("e1", "One"), edge("e2", "Two"), edge("e3", "Three")]
        };

        view().flex_1().child(
            nsh_flow_view()
                .nodes(nodes)
                .edges(edges)
                .label_collision(mode)
                .render_node(|node: &NodeRender| text(node.label.clone())),
        )
    }

    #[component]
    fn LabelCollisionOffHost() -> impl IntoElement {
        label_collision_host(None, false)
    }

    #[component]
    fn LabelCollisionHideHost() -> impl IntoElement {
        label_collision_host(Some(LabelCollision::Hide), false)
    }

    #[component]
    fn LabelCollisionBlockedOffHost() -> impl IntoElement {
        label_collision_host(None, true)
    }

    #[component]
    fn LabelCollisionBlockedHideHost() -> impl IntoElement {
        label_collision_host(Some(LabelCollision::Hide), true)
    }

    #[component]
    fn LabelCollisionBlockedDodgeHost() -> impl IntoElement {
        label_collision_host(Some(LabelCollision::Dodge), true)
    }

    #[component]
    fn LabelCollisionCustomEdgeHost() -> impl IntoElement {
        let mut first = NodeRender::new("a", 20.0, 100.0, "A");
        first.width = Some(150.0);
        first.height = Some(56.0);
        let mut second = NodeRender::new("b", 720.0, 100.0, "B");
        second.width = Some(150.0);
        second.height = Some(56.0);
        let edge = EdgeRender {
            id: "e1".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            kind: Some(EdgeKind::Straight),
            edge_type: Some("custom".to_owned()),
            label: Some("Built-in".to_owned()),
            ..EdgeRender::default()
        };

        view().flex_1().child(
            nsh_flow_view()
                .nodes(vec![first, second])
                .edges(vec![edge])
                .label_collision(Some(LabelCollision::Hide))
                .render_node(|node: &NodeRender| text(node.label.clone()))
                .child(
                    nsh_flow_edge_type()
                        .kind("custom".to_owned())
                        .render(|edge: &EdgeRender| text(format!("custom {}", edge.id))),
                ),
        )
    }

    fn layout_box(app: &Headless, selector: &str) -> Result<(f64, f64, f64, f64), String> {
        let (x, y) = corner(app, selector)?;
        let (width, height) = layout_size(app, selector)?;

        Ok((x, y, width, height))
    }

    fn boxes_overlap(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
        a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
    }

    fn box_center_y(rect: (f64, f64, f64, f64)) -> f64 {
        rect.1 + rect.3 * 0.5
    }

    #[test]
    fn label_collision_moves_overlapping_labels_apart() -> Result<(), String> {
        let mut off = start_desktop(Root::of::<LabelCollisionOffHost>())?;
        off.wait_for("One")?;
        off.wait_for("Two")?;
        off.wait_for("Three")?;
        let one_off = layout_box(&off, "text:One")?;
        let two_off = layout_box(&off, "text:Two")?;
        let three_off = layout_box(&off, "text:Three")?;

        if !boxes_overlap(one_off, two_off) && !boxes_overlap(one_off, three_off) {
            return Err("the off fixture must stack its labels on the midpoint".to_owned());
        }

        let mut app = start_desktop(Root::of::<LabelCollisionHideHost>())?;
        app.wait_for("One")?;
        app.wait_for("Two")?;
        app.wait_for("Three")?;
        let one = layout_box(&app, "text:One")?;
        let two = layout_box(&app, "text:Two")?;
        let three = layout_box(&app, "text:Three")?;

        for (left, right, name) in [
            (one, two, "One/Two"),
            (one, three, "One/Three"),
            (two, three, "Two/Three"),
        ] {
            if boxes_overlap(left, right) {
                return Err(format!("{name} labels still overlap with the prop on"));
            }
        }

        if (box_center_y(three) - box_center_y(three_off)).abs() > 1.0 {
            return Err("the largest label must keep the route midpoint".to_owned());
        }

        Ok(())
    }

    #[test]
    fn label_collision_hides_or_dodges_a_blocked_label() -> Result<(), String> {
        let mut off = start_desktop(Root::of::<LabelCollisionBlockedOffHost>())?;
        off.wait_for("Label")?;
        let off_box = layout_box(&off, "text:Label")?;

        let mut hidden = start_desktop(Root::of::<LabelCollisionBlockedHideHost>())?;
        hidden.wait_for("C")?;
        if hidden.screen().shows("Label") {
            return Err("a label blocked along every route point must be hidden".to_owned());
        }

        // Hiding the label must not remove the edge's keyboard focus stop.
        let mut announcements = Vec::new();
        for _ in 0..8 {
            announcements.extend(tab_stop_announcements(&mut hidden, "tab")?);
        }

        if !announcements.iter().any(|name| name == "edge e1") {
            return Err("a collision-hidden label must keep its edge focus stop".to_owned());
        }

        let mut dodged = start_desktop(Root::of::<LabelCollisionBlockedDodgeHost>())?;
        dodged.wait_for("Label")?;
        let dodge_box = layout_box(&dodged, "text:Label")?;

        if (box_center_y(dodge_box) - box_center_y(off_box)).abs() < 10.0 {
            return Err("dodge must move the label clear of the blocked midpoint".to_owned());
        }

        Ok(())
    }

    #[test]
    fn label_collision_leaves_custom_edge_content_alone() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<LabelCollisionCustomEdgeHost>())?;
        app.wait_for("custom e1")?;

        if app.screen().shows("Built-in") {
            return Err("a custom edge type must keep its own label content".to_owned());
        }

        Ok(())
    }

    #[component]
    fn HiddenEdgeHost() -> impl IntoElement {
        let mut edges = sample_edges();
        edges[0].hidden = true;

        view().flex_1().child(
            nsh_flow_view()
                .nodes(sample_nodes())
                .edges(edges)
                .render_node(|node: &NodeRender| text(node.label.clone())),
        )
    }

    #[test]
    fn hidden_edges_keep_no_focus_stop() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<HiddenEdgeHost>())?;
        app.wait_for("Node B")?;

        if app.screen().accessibility(Some("label:edge e1"))?.is_some() {
            return Err("a hidden edge kept a focus stop".to_owned());
        }

        if app.screen().accessibility(Some("label:edge e2"))?.is_none() {
            return Err("a visible edge lost its focus stop".to_owned());
        }

        Ok(())
    }

    #[component]
    fn SubstituteDeleteHost() -> impl IntoElement {
        let mut nodes = sample_nodes();
        for node in &mut nodes {
            node.selected = true;
        }

        view().flex_1().child(
            nsh_flow_view()
                .nodes(nodes)
                .edges(sample_edges())
                .before_delete(Some(BeforeDelete::native_decide(|_set| {
                    crate::bridge::DeleteDecision::Substitute {
                        nodes: vec!["b".to_owned()],
                        edges: Vec::new(),
                    }
                })))
                .render_node(|node: &NodeRender| text(node.label.clone())),
        )
    }

    #[test]
    fn a_substituting_delete_guard_removes_only_its_set() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SubstituteDeleteHost>())?;
        app.wait_for("Node A")?;

        app.press_key("Backspace")?;
        app.wait_for_gone("label:Node B", Duration::from_secs(2))?;

        if !app.screen().texts().contains(&"Node A") {
            return Err("the substituting guard removed a node outside its set".to_owned());
        }

        Ok(())
    }

    #[component]
    fn HiddenHost() -> impl IntoElement {
        let nodes: Vec<NodeRender> = sample_nodes()
            .into_iter()
            .map(|mut node| {
                if node.id == "a" {
                    node.hidden = true;
                }
                node
            })
            .collect();

        view().flex_1().child(
            nsh_flow_view()
                .nodes(nodes)
                .edges(sample_edges())
                .render_node(|node: &NodeRender| text(node.label.clone())),
        )
    }

    #[component]
    fn NodeConnectableHost() -> impl IntoElement {
        use crate::components::handle::nsh_flow_handle;

        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: vec![
                ControllerNode {
                    connectable: Some(true),
                    ..sample_controller_node("a", 40.0, 60.0, "A")
                },
                ControllerNode {
                    connectable: Some(true),
                    ..sample_controller_node("b", 300.0, 60.0, "B")
                },
                sample_controller_node("c", 560.0, 60.0, "C"),
            ],
            initial_edges: Vec::new(),
            viewport: None,
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));
        let connect = signal("connect -".to_owned());

        view()
            .flex_1()
            .child(text(move || connect.get()).test_id("connect-readout"))
            .child(
                nsh_flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .nodes_connectable(false)
                    .connect_on_click(true)
                    .render_node(move |node: &NodeRender| {
                        view()
                            .child(
                                nsh_flow_handle()
                                    .node(node.id.clone())
                                    .kind(HandleType::Target)
                                    .position(crate::bridge::HandleSide::Left)
                                    .id(Some("in".to_owned())),
                            )
                            .child(text(node.label.clone()))
                            .child(
                                nsh_flow_handle()
                                    .node(node.id.clone())
                                    .kind(HandleType::Source)
                                    .position(crate::bridge::HandleSide::Right)
                                    .id(Some("out".to_owned())),
                            )
                    })
                    .on_connect(move |connection: &Connection| {
                        connect.set(format!(
                            "connect {} {}",
                            connection.source, connection.target
                        ));
                    }),
            )
    }

    #[component]
    fn RuntimeConnectableHost() -> impl IntoElement {
        use crate::components::handle::nsh_flow_handle;

        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: vec![
                ControllerNode {
                    connectable: Some(true),
                    ..sample_controller_node("a", 40.0, 60.0, "A")
                },
                ControllerNode {
                    connectable: Some(true),
                    ..sample_controller_node("b", 300.0, 60.0, "B")
                },
            ],
            initial_edges: Vec::new(),
            viewport: None,
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));
        let handle = ControllerHandle::new(flow);
        let patch_handle = handle.clone();
        let connect = signal("connect -".to_owned());

        view()
            .flex_1()
            .child(text(move || connect.get()).test_id("connect-readout"))
            .child(
                button()
                    .test_id("gate-b")
                    .child(text("Gate B"))
                    .on_press(move || {
                        patch_handle.with_mut(|flow| {
                            flow.update_node(
                                "b".to_owned(),
                                ControllerNodePatch {
                                    connectable: false.into(),
                                    ..ControllerNodePatch::default()
                                },
                            );
                        });
                    }),
            )
            .child(
                nsh_flow_view()
                    .controller(Some(handle))
                    .nodes_connectable(false)
                    .connect_on_click(true)
                    .render_node(move |node: &NodeRender| {
                        view()
                            .child(
                                nsh_flow_handle()
                                    .node(node.id.clone())
                                    .kind(HandleType::Target)
                                    .position(crate::bridge::HandleSide::Left)
                                    .id(Some("in".to_owned())),
                            )
                            .child(text(node.label.clone()))
                            .child(
                                nsh_flow_handle()
                                    .node(node.id.clone())
                                    .kind(HandleType::Source)
                                    .position(crate::bridge::HandleSide::Right)
                                    .id(Some("out".to_owned())),
                            )
                    })
                    .on_connect(move |connection: &Connection| {
                        connect.set(format!(
                            "connect {} {}",
                            connection.source, connection.target
                        ));
                    }),
            )
    }

    #[test]
    fn a_runtime_connectable_flip_blocks_the_next_gesture() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<RuntimeConnectableHost>())?;
        app.wait_for("A")?;

        app.press("id:gate-b")?;
        app.press("label:handle a source out")?;
        app.press("label:handle b target in")?;

        if app
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("connect a b"))
        {
            return Err("a node gated at runtime still accepted a connection".to_owned());
        }

        Ok(())
    }

    fn sample_controller_node(id: &str, x: f64, y: f64, label: &str) -> ControllerNode {
        ControllerNode {
            id: id.to_owned(),
            x,
            y,
            width: Some(150.0),
            height: Some(56.0),
            label: Some(label.to_owned()),
            ..Default::default()
        }
    }

    #[component]
    fn EdgeTextHost() -> impl IntoElement {
        view().flex_1().child(
            nsh_flow_view()
                .nodes(sample_nodes())
                .edges(sample_edges())
                .render_node(|node: &NodeRender| text(node.label.clone()))
                .child(
                    crate::components::overlays::nsh_flow_edge_text()
                        .x(75.0)
                        .y(60.0)
                        .label("Edge label")
                        .show_bg(true),
                ),
        )
    }

    #[test]
    fn edge_text_renders_its_label() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<EdgeTextHost>()))
            .map_err(|error| error.to_string())?;

        app.wait_for("Edge label")?;

        Ok(())
    }

    /// A canvas whose node content declares its own handles, like the gallery.
    #[component]
    fn CustomHandleHost() -> impl IntoElement {
        use crate::components::handle::nsh_flow_handle;

        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: vec![
                ControllerNode {
                    id: "a".into(),
                    x: 40.0,
                    y: 60.0,
                    width: Some(150.0),
                    height: Some(56.0),
                    selected: false,
                    label: Some("A".into()),
                    draggable: None,
                    kind: None,
                    data: JsonValue::Null,
                    ..Default::default()
                },
                ControllerNode {
                    id: "b".into(),
                    x: 300.0,
                    y: 60.0,
                    width: Some(150.0),
                    height: Some(56.0),
                    selected: false,
                    label: Some("B".into()),
                    draggable: None,
                    kind: None,
                    data: JsonValue::Null,
                    ..Default::default()
                },
            ],
            initial_edges: Vec::new(),
            viewport: None,
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));
        let start = signal("start -".to_owned());
        let connect = signal("connect -".to_owned());

        view()
            .flex_1()
            .child(text(move || start.get()).test_id("custom-start"))
            .child(text(move || connect.get()).test_id("custom-connect"))
            .child(
                nsh_flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .connect_on_click(true)
                    .render_node(move |node: &NodeRender| {
                        view()
                            .child(
                                nsh_flow_handle()
                                    .node(node.id.clone())
                                    .kind(HandleType::Target)
                                    .position(crate::bridge::HandleSide::Left)
                                    .id(Some("in".to_owned())),
                            )
                            .child(text(node.label.clone()))
                            .child(
                                nsh_flow_handle()
                                    .node(node.id.clone())
                                    .kind(HandleType::Source)
                                    .position(crate::bridge::HandleSide::Right)
                                    .id(Some("out".to_owned())),
                            )
                    })
                    .on_click_connect_start(move |event: &ConnectStartEvent| {
                        start.set(format!("start {}", event.node));
                    })
                    .on_connect(move |connection: &Connection| {
                        connect.set(format!(
                            "connect {} {}",
                            connection.source, connection.target
                        ));
                    }),
            )
    }

    #[test]
    fn custom_handles_connect() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<CustomHandleHost>()))
            .map_err(|error| error.to_string())?;
        app.wait_for("A")?;

        app.press("label:handle a source out")?;
        app.wait_for("start a")?;
        app.press("label:handle b target in")?;
        app.wait_for("connect a b")?;

        Ok(())
    }

    #[test]
    fn hidden_nodes_are_not_rendered_or_reachable() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<HiddenHost>())?;
        app.wait_for("Node B")?;

        if app
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("Node A"))
        {
            return Err("a hidden node still painted".to_owned());
        }

        if app.screen().accessibility(Some("label:Node A"))?.is_some() {
            return Err("a hidden node kept an accessibility stop".to_owned());
        }

        Ok(())
    }

    #[test]
    fn node_connectable_override_wins_over_the_view_switch() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<NodeConnectableHost>())?;
        app.wait_for("A")?;

        // a carries connectable: true, so it connects despite the view's
        // nodes_connectable={false}.
        app.press("label:handle a source out")?;
        app.press("label:handle b target in")?;
        app.wait_for("connect a b")?;

        // c has no override, so the view's switch closes both its handles.
        app.press("label:handle a source out")?;
        app.press("label:handle c target in")?;

        if app
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("connect a c"))
        {
            return Err("a gated handle still accepted a connection".to_owned());
        }

        Ok(())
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
    fn a_pane_pan_reports_moves_while_the_drag_runs() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<WheelZoomHost>())?;
        app.wait_for("text:moves:")?;

        app.drag("flow", point(px(120.0), px(80.0)), DragOptions::default())?;

        let moves = app
            .screen()
            .texts()
            .iter()
            .find(|text| text.starts_with("moves:"))
            .map_or_else(String::new, |text| (*text).to_owned());
        let count = moves.matches(" move ").count();

        if count < 2 {
            return Err(format!(
                "a pan must report its viewport while it runs, not only at the end: {moves}"
            ));
        }

        Ok(())
    }

    /// A controller canvas whose viewport and move readouts sit beside the
    /// flow view, so a test can hover out of the pane mid-gesture.
    #[component]
    fn PanLeaveHost() -> impl IntoElement {
        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: vec![sized("a", 40.0, 60.0, "A")],
            initial_edges: Vec::new(),
            viewport: None,
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));

        let viewport_text = signal(format!(
            "vp {}",
            precise_viewport(flow.with(Controller::get_viewport))
        ));
        let move_text = signal("moves:".to_owned());
        let pan_on = signal(true);

        let stops = stored(Vec::<Stop>::new());
        let viewport_stop = flow.with(|controller| {
            let target = viewport_text;
            controller.on_viewport_change_native(move |next| {
                target.set(format!("vp {}", precise_viewport((*next).into())));
            })
        });
        stops.with(|stops| stops.push(viewport_stop));

        view()
            .flex_1()
            .bg(move || theme().background)
            .child(text(move || viewport_text.get()).test_id("leave-vp"))
            .child(text(move || move_text.get()).test_id("leave-moves"))
            .child(
                button()
                    .test_id("pan-toggle")
                    .on_press(move || pan_on.set(!pan_on.get()))
                    .child(text("toggle pan")),
            )
            .child(
                nsh_flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .auto_pan_on_selection(false)
                    .pan_on_drag(move || pan_on.get())
                    .render_node(|node: &NodeRender| text(node.label.clone()))
                    .on_move_start(move |event: &MoveEvent| {
                        move_text.update(|text| {
                            let _ = write!(text, " start {}", precise_viewport(event.viewport));
                        });
                    })
                    .on_move(move |event: &MoveEvent| {
                        move_text.update(|text| {
                            let _ = write!(text, " move {}", precise_viewport(event.viewport));
                        });
                    })
                    .on_move_end(move |event: &MoveEvent| {
                        move_text.update(|text| {
                            let _ = write!(text, " end {}", precise_viewport(event.viewport));
                        });
                    }),
            )
    }

    /// The `moves:` readout of the pane-leave host.
    fn leave_moves(app: &Headless) -> String {
        app.screen()
            .texts()
            .iter()
            .find(|text| text.starts_with("moves:"))
            .map_or_else(String::new, |text| (*text).to_owned())
    }

    #[test]
    fn leaving_the_pane_settles_a_primary_pan_once() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<PanLeaveHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        // Enter the pane, then hold a pan: the live translation reports
        // moves while the committed viewport stays put.
        app.hover("flow")?;
        app.drag_and_hold("flow", point(px(120.0), px(80.0)), DragOptions::default())?;
        app.wait_until("the live pan moves", Duration::from_secs(2), |screen| {
            screen
                .texts()
                .iter()
                .any(|text| text.starts_with("moves:") && text.contains(" move "))
        })?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        // Leaving the pane mid-gesture settles it: the live offset commits
        // once and the pair ends there.
        app.hover("leave-moves")?;
        app.wait_for("vp 120.00,80.00,1.0000")?;

        let settled = leave_moves(&app);

        if settled.matches(" start ").count() != 1 {
            return Err(format!("leaving must settle one started pan: {settled}"));
        }

        if settled.matches(" end ").count() != 1 {
            return Err(format!("leaving must end the pan exactly once: {settled}"));
        }

        // The release after the settle only cleans up: no second end and no
        // jump past the settled viewport.
        app.drop_held()?;
        app.wait(Duration::from_millis(300))?;
        app.wait_for("vp 120.00,80.00,1.0000")?;

        let after = leave_moves(&app);

        if after.matches(" start ").count() != 1 || after.matches(" end ").count() != 1 {
            return Err(format!(
                "the release after a settle must report no new pair: {after}"
            ));
        }

        Ok(())
    }

    #[test]
    fn a_window_resize_at_rest_commits_nothing_and_announces_nothing() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<PanLeaveHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        // A window resize at rest runs the layout funnel (whose mirror
        // reassert is a no-op at rest: the mirror is already 0, so equal
        // writes propagate nothing) but commits nothing and announces
        // no pair.
        app.set_viewport(nsh_core::Size::new(Points(800.0), Points(500.0)))?;
        app.wait(Duration::from_millis(300))?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        if leave_moves(&app) != "moves:" {
            return Err(format!(
                "a resize at rest must report no pair: {}",
                leave_moves(&app)
            ));
        }

        Ok(())
    }

    #[test]
    fn a_window_resize_during_a_pan_leaves_the_gesture_alone() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<PanLeaveHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        // Hold a pan, then resize the window mid-gesture: the layout funnel
        // must not park the mirror or the scratch the running pan reads, so
        // the live viewport never dips and the release commits the drag.
        app.drag_and_hold("flow", point(px(120.0), px(80.0)), DragOptions::default())?;
        app.wait_until("the live pan moves", Duration::from_secs(2), |screen| {
            screen
                .texts()
                .iter()
                .any(|text| text.starts_with("moves:") && text.contains(" move "))
        })?;

        app.set_viewport(nsh_core::Size::new(Points(800.0), Points(500.0)))?;
        app.wait(Duration::from_millis(300))?;

        app.drop_held()?;
        app.wait_for("vp 120.00,80.00,1.0000")?;

        let moves = leave_moves(&app);

        if moves.matches(" start ").count() != 1 || moves.matches(" end ").count() != 1 {
            return Err(format!("one held pan brackets exactly one pair: {moves}"));
        }

        if moves.contains("move 0.00,0.00,1.0000") {
            return Err(format!(
                "a mid-pan resize must not dip the live viewport: {moves}"
            ));
        }

        Ok(())
    }

    #[test]
    fn a_committed_pan_matches_its_last_live_move() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<PanLeaveHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;
        app.wait_for("A")?;

        // A full drag commits the translation its live moves reported: the
        // commit neither jumps past them nor falls short of them.
        app.drag("flow", point(px(120.0), px(80.0)), DragOptions::default())?;
        app.wait_for("vp 120.00,80.00,1.0000")?;

        let moves = leave_moves(&app);

        if moves.matches(" start ").count() != 1 || moves.matches(" end ").count() != 1 {
            return Err(format!("one drag brackets exactly one pair: {moves}"));
        }

        if !moves.contains("move 120.00,80.00,1.0000") {
            return Err(format!("the live moves must reach the drag: {moves}"));
        }

        Ok(())
    }

    #[test]
    fn a_box_drag_moves_no_viewport_and_reports_no_pan_pair() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;
        let before = corner(&app, "label:node a")?;

        // Hold a box over node a without lifting: the headless mouse reports
        // pan events only, so nothing commits while the gesture runs.
        app.drag_and_hold(
            "anchor",
            point(px(150.0), px(100.0)),
            DragOptions::default(),
        )?;
        app.wait(Duration::from_millis(300))?;

        // The live viewport never moves and no pan pair is announced.
        app.wait_for("pan 0,0")?;
        app.wait_for("starts 0")?;
        app.wait_for("ends 0")?;

        // The nodes stay where they are while the box runs: no live offset
        // leaks into their layer for a frame.
        let during = corner(&app, "label:node a")?;
        assert_offset(before, during, (0.0, 0.0), "the nodes during a box")?;

        app.drop_held()?;
        app.wait_for("sel a / -")?;

        Ok(())
    }

    #[test]
    fn a_background_drag_with_pan_on_drag_off_moves_nothing() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<PanLeaveHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        // Turn the background pan off, then hold a drag: the gesture is
        // claimed but moves nothing, commits nothing, and announces no
        // pair — during the hold and at the release. A node-corner check
        // would prove nothing here: the headless layout is pre-transform,
        // so it cannot see the layer mirror either way (a held primary pan
        // reporting live moves leaves every corner exactly where it was).
        app.press("pan-toggle")?;

        app.drag_and_hold("flow", point(px(120.0), px(80.0)), DragOptions::default())?;
        app.wait(Duration::from_millis(300))?;

        app.wait_for("vp 0.00,0.00,1.0000")?;

        if leave_moves(&app) != "moves:" {
            return Err(format!(
                "a switched-off pan must report no pair: {}",
                leave_moves(&app)
            ));
        }

        app.drop_held()?;
        app.wait(Duration::from_millis(300))?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        if leave_moves(&app) != "moves:" {
            return Err(format!(
                "the release of a switched-off pan must report no pair: {}",
                leave_moves(&app)
            ));
        }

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

    /// An uncontrolled canvas whose `viewport` prop the app can clear.
    #[component]
    fn ViewportPropClearHost() -> impl IntoElement {
        let viewport = signal(Some(Viewport {
            x: 60.0,
            y: 20.0,
            zoom: 1.0,
        }));
        let reported = signal("vp -".to_owned());

        view()
            .flex_1()
            .child(
                button()
                    .test_id("viewport-b")
                    .child(text("Set viewport B"))
                    .on_press(move || {
                        viewport.set(Some(Viewport {
                            x: 5.0,
                            y: 5.0,
                            zoom: 1.0,
                        }));
                    }),
            )
            .child(
                button()
                    .test_id("viewport-clear")
                    .child(text("Clear viewport"))
                    .on_press(move || viewport.set(None)),
            )
            .child(text(move || reported.get()).test_id("viewport-clear-readout"))
            .child(
                nsh_flow_view()
                    .test_id("flow")
                    .viewport(move || viewport.get())
                    .render_node(|node: &NodeRender| text(node.label.clone()))
                    .on_init(move |event: &InitEvent| {
                        reported.set(format!(
                            "init {:.2},{:.2},{:.2}",
                            event.viewport.x, event.viewport.y, event.viewport.zoom
                        ));
                    })
                    .on_viewport_change(move |next: &Viewport| {
                        reported.set(format!("vp {:.2},{:.2},{:.2}", next.x, next.y, next.zoom));
                    }),
            )
    }

    /// An uncontrolled canvas with a `viewport` prop the app can move, so a
    /// prop-driven animation's frame and a runtime ambient flip can be held
    /// still; the node's label shows while the layers place it on screen.
    #[component]
    fn PropViewportMotionHost() -> impl IntoElement {
        let viewport = signal(Some(Viewport {
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
        }));

        view()
            .flex_1()
            .child(
                button()
                    .test_id("prop-vp-far")
                    .child(text("Far viewport"))
                    .on_press(move || {
                        viewport.set(Some(Viewport {
                            x: 5000.0,
                            y: 5000.0,
                            zoom: 1.0,
                        }));
                    }),
            )
            .child(
                nsh_flow_view()
                    .test_id("flow")
                    .viewport(move || viewport.get())
                    .nodes(vec![NodeRender::new("a", 40.0, 60.0, "A")])
                    .render_node(|node: &NodeRender| text(node.label.clone())),
            )
    }

    #[test]
    fn a_cleared_viewport_prop_keeps_the_current_viewport() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<ViewportPropClearHost>())?;
        app.wait_for("init 60.00,20.00,1.00")?;

        // The prop turns None; the canvas keeps the viewport the prop set, so
        // a 10-point pan adds to (60, 20) rather than starting over.
        app.press("id:viewport-clear")?;
        app.drag("flow", point(px(10.0), px(10.0)), DragOptions::default())?;
        app.wait_for("vp 70.00,30.00,1.00")?;

        Ok(())
    }

    #[test]
    fn a_viewport_prop_change_supersedes_a_local_pan() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<ViewportPropClearHost>())?;
        app.wait_for("init 60.00,20.00,1.00")?;

        // A local pan writes the viewport; a following prop change takes over.
        app.drag("flow", point(px(10.0), px(0.0)), DragOptions::default())?;
        app.wait_for("vp 70.00,20.00,1.00")?;
        app.press("id:viewport-b")?;
        app.wait(Duration::from_millis(260))?;
        app.drag("flow", point(px(10.0), px(0.0)), DragOptions::default())?;
        app.wait_for("vp 15.00,5.00,1.00")?;

        Ok(())
    }

    /// A controller-backed canvas whose app also sets a `viewport` prop.
    #[component]
    fn ControllerViewportPropHost() -> impl IntoElement {
        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: Vec::new(),
            initial_edges: Vec::new(),
            viewport: Some(Viewport {
                x: 1.0,
                y: 2.0,
                zoom: 1.0,
            }),
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));
        let viewport = signal(Some(Viewport {
            x: 100.0,
            y: 50.0,
            zoom: 1.0,
        }));
        let reported = signal("vp -".to_owned());

        view()
            .flex_1()
            .child(
                button()
                    .test_id("controller-prop-set")
                    .child(text("Set prop"))
                    .on_press(move || {
                        viewport.set(Some(Viewport {
                            x: 120.0,
                            y: 70.0,
                            zoom: 1.0,
                        }));
                    }),
            )
            .child(text(move || reported.get()).test_id("controller-prop-readout"))
            .child(
                nsh_flow_view()
                    .test_id("flow")
                    .controller(Some(ControllerHandle::new(flow)))
                    .viewport(move || viewport.get())
                    .on_viewport_change(move |next: &Viewport| {
                        reported.set(format!("vp {:.2},{:.2},{:.2}", next.x, next.y, next.zoom));
                    }),
            )
    }

    #[test]
    fn a_controller_canvas_ignores_the_viewport_prop() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<ControllerViewportPropHost>())?;
        app.wait_for("vp -")?;

        app.press("id:controller-prop-set")?;
        app.wait(Duration::from_millis(260))?;
        app.drag("flow", point(px(10.0), px(10.0)), DragOptions::default())?;
        app.wait_for("vp 11.00,12.00,1.00")?;

        Ok(())
    }

    /// An uncontrolled canvas whose app can remove/re-add a node and lock input.
    #[component]
    fn FocusFollowHost() -> impl IntoElement {
        let nodes = signal(vec![
            NodeRender::new("a", 40.0, 60.0, "A"),
            NodeRender::new("b", 300.0, 60.0, "B"),
        ]);
        let interactive = signal(true);

        view()
            .flex_1()
            .child(
                button()
                    .test_id("focus-remove-a")
                    .child(text("Remove A"))
                    .on_press(move || {
                        nodes.set(vec![NodeRender::new("b", 300.0, 60.0, "B")]);
                    }),
            )
            .child(
                button()
                    .test_id("focus-readd-a")
                    .child(text("Re-add A"))
                    .on_press(move || {
                        nodes.set(vec![
                            NodeRender::new("a", 40.0, 60.0, "A"),
                            NodeRender::new("b", 300.0, 60.0, "B"),
                        ]);
                    }),
            )
            .child(
                button()
                    .test_id("focus-lock")
                    .child(text("Lock"))
                    .on_press(move || interactive.update(|locked| *locked = !*locked)),
            )
            .child(
                nsh_flow_view()
                    .test_id("flow")
                    .nodes(move || nodes.get())
                    .interactive(move || interactive.get())
                    .render_node(|node: &NodeRender| text(node.label.clone())),
            )
    }

    /// Tabs until a stop announces `target`; returns whether it was reached.
    fn tab_to(app: &mut Headless, target: &str) -> Result<bool, String> {
        for _ in 0..8 {
            if tab_stop_announcements(app, "tab")?
                .iter()
                .any(|spoken| spoken == target)
            {
                return Ok(true);
            }
        }

        Ok(false)
    }

    #[test]
    fn a_focused_node_cleared_by_removal_stays_cleared_when_readded() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<FocusFollowHost>())?;
        app.wait_for("label:node a")?;

        if !tab_to(&mut app, "node a")? {
            return Err("Tab never reached node a".to_owned());
        }
        app.wait_for("id:node-focus-ring")?;

        app.press("id:focus-remove-a")?;
        app.wait_for_gone("id:node-focus-ring", Duration::from_secs(2))?;

        app.press("id:focus-readd-a")?;
        app.wait(Duration::from_millis(150))?;
        if app.screen().view_style("id:node-focus-ring")?.is_some() {
            return Err("a cleared focus must not return with the same node id".to_owned());
        }

        Ok(())
    }

    #[test]
    fn a_focus_acquired_while_locked_clears() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<FocusFollowHost>())?;
        app.wait_for("label:node a")?;

        app.press("id:focus-lock")?;
        if !tab_to(&mut app, "node a")? {
            return Err("Tab never reached node a while locked".to_owned());
        }
        app.wait(Duration::from_millis(150))?;
        if app.screen().view_style("id:node-focus-ring")?.is_some() {
            return Err("a focus acquired while locked must be cleared".to_owned());
        }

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
        app.wait_for("click-start a")?;

        app.press_at("flow", point(px(700.0), px(500.0)))?;
        app.wait_for("click-end none")?;

        let texts = app.screen().texts();

        if !texts.iter().any(|text| text.contains("connect -")) {
            return Err("a cancelled click connection must not connect".to_owned());
        }

        // A click that ends on empty pane cancels, so no drag end fires and an
        // app that adds a node on an empty drop never sees it.
        if texts.contains(&"end none") {
            return Err("a cancelled click connection reported a drag end".to_owned());
        }

        app.wait_for("edges e1 a>- b>- · e2 a>- c>-")?;

        Ok(())
    }

    #[test]
    fn pressing_the_armed_handle_again_cancels_the_click_connection() -> Result<(), String> {
        let mut app = start_connections()?;
        app.wait_for("edges e1 a>- b>- · e2 a>- c>-")?;

        app.press("label:handle a source default")?;
        app.wait_for("click-start a")?;
        app.press("label:handle a source default")?;
        app.wait_for("click-end none")?;

        app.wait_for("edges e1 a>- b>- · e2 a>- c>-")?;

        Ok(())
    }

    /// At zoom 2 over a (100, 50) pan, a press inside a node near its
    /// target handle must not cancel an armed click connection: the press
    /// position is view-local with transforms undone, so the node handler
    /// converts it by adding the node's placed origin. Converting it as a
    /// screen point instead double-applies the inverse viewport transform
    /// and cancels at a flow point far from every handle.
    #[test]
    fn an_armed_press_on_a_node_handle_at_zoom_does_not_cancel() -> Result<(), String> {
        let mut app = start_zoomed_connections()?;

        // Arm a click connection from b's source handle at zoom 2.
        app.press("label:handle b source default")?;
        app.wait_for("click-start b")?;

        // The probe sits inside c's view near its target handle, within
        // the handle's connection slop: pressing it does not finish the
        // connection, but `press_outside` exempts a point on a handle, so
        // the armed connection survives until c's real handle is pressed.
        app.press("probe-in-c-target")?;
        app.wait(Duration::from_millis(100))?;

        let texts = app.screen().texts();

        if texts.contains(&"click-end none") {
            return Err(
                "a press on a target handle inside a node cancelled the armed connection at zoom"
                    .to_owned(),
            );
        }

        if !texts.contains(&"click-end -") {
            return Err(format!(
                "the press on the target handle area ended the armed connection: {texts:?}"
            ));
        }

        if !texts.contains(&"connect -") {
            return Err("the press on the target handle area resolved a connection".to_owned());
        }

        // The connection is still armed: pressing c's target handle itself
        // resolves it.
        app.press("label:handle c target default")?;
        app.wait_until("the click connection", Duration::from_secs(1), |screen| {
            screen.texts().contains(&"connect b - > c -")
        })?;
        app.wait_for("click-end connect b - > c -")?;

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
        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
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
                    ..Default::default()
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
                    ..Default::default()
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
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));

        let selection_text = signal(String::new());
        selection_text.set(selection_readout(&flow.with(Controller::get_nodes)));
        let position_text = signal(String::new());
        position_text.set(positions(&flow.with(Controller::get_nodes)));

        let stops = stored(Vec::<Stop>::new());
        let node_instance = flow.clone();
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
                nsh_flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .select_nodes_on_drag(false)
                    .render_node(|node: &NodeRender| text(node.label.clone()))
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
        // Kinds stay unset: this host tests connection rules, and the
        // built-in kind handles have their own test.
        [
            ("a", 40.0, 60.0),
            ("b", 200.0, 200.0),
            ("c", 40.0, 300.0),
            ("d", 200.0, 400.0),
        ]
        .into_iter()
        .map(|(id, x, y)| ControllerNode {
            id: id.to_owned(),
            x,
            y,
            width: Some(150.0),
            height: Some(56.0),
            selected: false,
            label: Some(id.to_uppercase()),
            draggable: None,
            kind: None,
            data: JsonValue::Null,
            ..Default::default()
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
                ..ControllerEdge::default()
            },
            ControllerEdge {
                id: "e2".into(),
                source: "a".into(),
                source_handle: None,
                target: "c".into(),
                target_handle: None,
                selected: false,
                data: JsonValue::Null,
                ..ControllerEdge::default()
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

    fn connection_readout(connection: &Connection) -> String {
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
    /// test can see what the view decided. `probe_in_c` renders every node
    /// with explicit handles for the fallback pair and adds a probe inside
    /// node `c` near its target handle, for the zoomed armed-press test.
    #[expect(
        clippy::too_many_lines,
        reason = "one builder for the shared connection test host"
    )]
    fn build_connection_host(initial_viewport: Viewport, probe_in_c: bool) -> impl IntoElement {
        use crate::components::handle::nsh_flow_handle;

        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: connection_nodes(),
            initial_edges: connection_edges(),
            viewport: Some(initial_viewport),
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));

        let positions_text = signal(positions(&flow.with(Controller::get_nodes)));
        let edges_text = signal(edge_readout(&flow.with(Controller::get_edges)));
        let start_text = signal("start -".to_owned());
        let connect_text = signal("connect -".to_owned());
        let end_text = signal("end -".to_owned());
        let end_pos_text = signal("endpos -".to_owned());
        let reconnect_text = signal("reconnect -".to_owned());
        let reconnect_end_text = signal("reconnect-end -".to_owned());
        let reconnect_start_text = signal("reconnect-start -".to_owned());
        let click_start_text = signal("click-start -".to_owned());
        let click_end_text = signal("click-end -".to_owned());

        let stops = stored(Vec::<Stop>::new());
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

        let mut flow_view = nsh_flow_view()
            .controller(Some(ControllerHandle::new(flow)))
            .connection_rule(Some(ConnectionRule {
                mode: Some(ConnectionMode::Strict),
                max_connections: Some(2),
                allow_cycles: Some(false),
                source_kinds: None,
                target_kinds: None,
            }))
            .connect_on_click(true)
            // These hosts assert connection resolution on a narrow
            // canvas, where the target sits inside the auto-pan band;
            // auto-pan has its own test.
            .auto_pan_on_connect(false)
            // The live target a held connection would accept, so a
            // test can watch it before the drop.
            .connection_line_component(|render: &ConnectionLineRender| {
                text(if render.valid {
                    "line valid"
                } else {
                    "line invalid"
                })
            })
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
            .on_connect(move |connection: &Connection| {
                connect_text.set(connection_readout(connection));

                let edges = Geometry::add_edge(
                    connection.clone(),
                    connect_flow.with(Controller::get_edges),
                );
                connect_flow.with_mut(|controller| controller.set_edges(edges));
            })
            .on_connect_end(move |event: &ConnectEndEvent| {
                let accepted = event
                    .connection
                    .as_ref()
                    .map_or_else(|| "none".to_owned(), connection_readout);
                end_text.set(format!("end {accepted}"));
                end_pos_text.set(format!(
                    "endpos {:.0},{:.0}",
                    event.position.x, event.position.y
                ));
            })
            .on_click_connect_start(move |event: &ConnectStartEvent| {
                click_start_text.set(format!("click-start {}", event.node));
            })
            .on_click_connect_end(move |event: &ClickConnectEndEvent| {
                let accepted = event
                    .connection
                    .as_ref()
                    .map_or_else(|| "none".to_owned(), connection_readout);
                click_end_text.set(format!("click-end {accepted}"));
            })
            .on_reconnect_start(move |event: &crate::bridge::ReconnectStartEvent| {
                reconnect_start_text.set(format!(
                    "reconnect-start {} {}",
                    event.edge.id,
                    match event.side {
                        HandleType::Source => "source",
                        HandleType::Target => "target",
                    },
                ));
            })
            .on_reconnect(move |event: &ReconnectEvent| {
                reconnect_text.set(format!(
                    "reconnect {} {} -> {}",
                    event.old_edge.id, event.connection.source, event.connection.target,
                ));

                let old = reconnect_flow
                    .with(|controller| controller.get_edge(event.old_edge.id.clone()));

                let Some(old) = old else {
                    return;
                };

                let edges = Geometry::reconnect_edge(
                    old,
                    event.connection.clone(),
                    reconnect_flow.with(Controller::get_edges),
                    crate::bridge::ReconnectOptions::default(),
                );
                reconnect_flow.with_mut(|controller| controller.set_edges(edges));
            })
            .on_reconnect_end(move |event: &crate::bridge::ReconnectEndEvent| {
                reconnect_end_text.set(format!(
                    "reconnect-end {} {}",
                    event.edge.id,
                    event.connection.is_some(),
                ));
            });

        // The zoomed armed-press test renders explicit handles plus a
        // probe inside node `c` near its target handle; the identity host
        // keeps the fallback handles, so `render_node` stays unset there.
        // The `render_node` setter takes a closure, not an `Option`, so
        // the renderer is applied conditionally after the chain.
        if probe_in_c {
            flow_view = flow_view.render_node(move |node: &NodeRender| {
                let content = view()
                    .child(
                        nsh_flow_handle()
                            .node(node.id.clone())
                            .kind(HandleType::Source)
                            .position(crate::bridge::HandleSide::Right),
                    )
                    .child(
                        nsh_flow_handle()
                            .node(node.id.clone())
                            .kind(HandleType::Target)
                            .position(crate::bridge::HandleSide::Left),
                    )
                    .child(text(node.label.clone()));

                // The probe's centre sits a few points inside `c`'s left
                // edge at mid-height, within the target handle's
                // connection slop.
                if node.id == "c" {
                    content
                        .child(
                            view()
                                .absolute()
                                .left(px(6.0))
                                .top(px(27.0))
                                .w(px(1.0))
                                .h(px(1.0))
                                .test_id("probe-in-c-target"),
                        )
                        .into_element()
                } else {
                    content.into_element()
                }
            });
        }

        view()
            .flex_1()
            .bg(move || theme().background)
            .child(text(move || positions_text.get()).test_id("conn-positions"))
            .child(text(move || edges_text.get()).test_id("conn-edges"))
            .child(text(move || start_text.get()).test_id("conn-start"))
            .child(text(move || connect_text.get()).test_id("conn-connect"))
            .child(text(move || end_text.get()).test_id("conn-end"))
            .child(text(move || end_pos_text.get()).test_id("conn-end-pos"))
            .child(text(move || reconnect_text.get()).test_id("conn-reconnect"))
            .child(text(move || reconnect_end_text.get()).test_id("conn-reconnect-end"))
            .child(text(move || reconnect_start_text.get()).test_id("conn-reconnect-start"))
            .child(text(move || click_start_text.get()).test_id("conn-click-start"))
            .child(text(move || click_end_text.get()).test_id("conn-click-end"))
            .child(flow_view)
    }

    /// The connection graph at the identity viewport, with fallback handles.
    #[component]
    fn ConnectionHost() -> impl IntoElement {
        build_connection_host(
            Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            },
            false,
        )
    }

    /// The connection graph at zoom 2 over a (100, 50) pan, with explicit
    /// handles and the in-node probe, for the armed node-press test.
    #[component]
    fn ZoomedConnectionHost() -> impl IntoElement {
        build_connection_host(
            Viewport {
                x: 100.0,
                y: 50.0,
                zoom: 2.0,
            },
            true,
        )
    }

    /// The zoomed connection host on a surface large enough for every
    /// node at zoom 2 under the readout texts.
    fn start_zoomed_connections() -> Result<Headless, String> {
        let mut config = EngineConfig::new(Root::of::<ZoomedConnectionHost>());
        config.viewport = nsh_core::Size::new(Points(1200.0), Points(1200.0));
        config.environment.os = nsh_core::platform::Os::Web;
        config.environment.idiom = nsh_core::platform::Idiom::Desktop;

        let mut app = Headless::start(config).map_err(|error| error.to_string())?;
        app.wait_for("a 40,60; b 200,200; c 40,300; d 200,400")?;
        app.wait_for("edges e1 a>- b>- · e2 a>- c>-")?;

        Ok(app)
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
                    .any(|text| text.contains("nshf-edge__b[]->c[]"))
            },
        )?;
        app.wait_for("end connect b - > c -")?;

        Ok(())
    }

    /// One node on a small canvas, with the committed pan on screen.
    fn auto_pan_view(enabled: bool, tracking: bool) -> impl IntoElement {
        let pan_text = signal("pan 0,0".to_owned());
        let stop_text = signal("drag -".to_owned());
        let nodes = vec![NodeRender::new("a", 120.0, 200.0, "Auto")];

        view()
            .flex_1()
            .child(text(move || pan_text.get()).test_id("auto-pan"))
            .child(text(move || stop_text.get()).test_id("auto-pan-stop"))
            .child(
                nsh_flow_view()
                    .nodes(nodes)
                    .auto_pan_on_node_drag(enabled)
                    .auto_pan_on_selection(false)
                    .live_tracking(tracking)
                    .on_viewport_change(move |next: &Viewport| {
                        pan_text.set(format!("pan {},{}", next.x.round(), next.y.round()));
                    })
                    .on_node_drag_stop(move |event: &NodeDragEvent| {
                        stop_text.set(format!("drag {}", event.node.id));
                    })
                    .render_node(|node: &NodeRender| text(node.label.clone())),
            )
    }

    #[component]
    fn AutoPanHost() -> impl IntoElement {
        auto_pan_view(true, true)
    }

    #[component]
    fn AutoPanOffHost() -> impl IntoElement {
        auto_pan_view(false, true)
    }

    #[component]
    fn LiveOffHost() -> impl IntoElement {
        auto_pan_view(true, false)
    }

    #[test]
    fn the_live_tracking_switch_keeps_the_view_still() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<LiveOffHost>())?;
        app.wait_for("pan 0,0")?;

        app.drag(
            "label:node a",
            point(px(800.0), px(0.0)),
            DragOptions::default(),
        )?;

        // The settled drag proves the gesture's deferred events ran, so no
        // pan folded after this point.
        app.wait_for("drag a")?;
        app.wait_for("pan 0,0")?;

        Ok(())
    }

    #[test]
    fn a_node_dragged_past_the_edge_pans_the_view() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<AutoPanHost>())?;
        app.wait_for("pan 0,0")?;

        // The pointer leaves the canvas on the right, so the band pans.
        app.drag(
            "label:node a",
            point(px(800.0), px(0.0)),
            DragOptions::default(),
        )?;

        app.wait_until("the folded auto-pan", Duration::from_secs(2), |screen| {
            screen
                .texts()
                .iter()
                .any(|text| text.starts_with("pan ") && *text != "pan 0,0")
        })?;

        Ok(())
    }

    #[test]
    fn the_auto_pan_switch_keeps_the_view_still() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<AutoPanOffHost>())?;
        app.wait_for("pan 0,0")?;

        app.drag(
            "label:node a",
            point(px(800.0), px(0.0)),
            DragOptions::default(),
        )?;

        app.wait_for("drag a")?;
        app.wait_for("pan 0,0")?;

        Ok(())
    }

    #[test]
    fn a_held_connection_reports_its_live_target() -> Result<(), String> {
        let mut app = start_connections()?;

        app.drag_and_hold(
            "label:handle b source default",
            point(px(-310.0), px(100.0)),
            DragOptions::default(),
        )?;
        app.wait_until("the live valid target", Duration::from_secs(2), |screen| {
            screen.texts().contains(&"line valid")
        })?;
        app.drop_held()?;
        app.wait_for("end connect b - > c -")?;

        Ok(())
    }

    /// The snap-lock geometry: every node carries one left-side target handle
    /// and the drag runs from s's handle straight right, passing t1's anchor
    /// first and ending nearer t2's. Nodes carry only the handles the
    /// scenario needs, so no fallback handle competes in the closest search.
    #[component]
    fn SnapLockHost() -> impl IntoElement {
        use crate::components::handle::nsh_flow_handle;

        let connect = signal("connect -".to_owned());

        // Small boxes keep every handle on the phone-sized headless surface.
        let node = |id: &str, x: f64, y: f64| NodeRender {
            width: Some(60.0),
            height: Some(40.0),
            ..NodeRender::new(id, x, y, id.to_uppercase())
        };

        view()
            .flex_1()
            .child(text(move || connect.get()).test_id("snap-connect"))
            .child(
                nsh_flow_view()
                    .nodes(vec![
                        node("s", 84.0, 100.0),
                        node("t1", 250.0, 100.0),
                        node("t2", 268.0, 112.0),
                    ])
                    // Loose pairing lets the gesture run between two target
                    // handles, so one identical handle per node suffices.
                    .connection_rule(Some(ConnectionRule {
                        mode: Some(ConnectionMode::Loose),
                        ..ConnectionRule::default()
                    }))
                    // The drag stays on the canvas; auto-pan has its own test.
                    .auto_pan_on_connect(false)
                    .render_node(move |node: &NodeRender| {
                        view()
                            .child(
                                nsh_flow_handle()
                                    .node(node.id.clone())
                                    .kind(HandleType::Target)
                                    .position(crate::bridge::HandleSide::Left)
                                    .id(Some("h".to_owned())),
                            )
                            .child(text(node.label.clone()))
                    })
                    // The line's free end as a text: the pin is observable
                    // before the drop, not only through the connection it makes.
                    .connection_line_component(|render: &ConnectionLineRender| {
                        text(format!(
                            "line {} {:.0},{:.0}",
                            if render.valid { "valid" } else { "invalid" },
                            render.to.x,
                            render.to.y,
                        ))
                    })
                    .on_connect(move |connection: &Connection| {
                        connect.set(connection_readout(connection));
                    }),
            )
    }

    #[test]
    fn the_snap_lock_holds_its_target_past_a_nearer_handle() -> Result<(), String> {
        let mut app = Headless::start(EngineConfig::new(Root::of::<SnapLockHost>()))
            .map_err(|error| error.to_string())?;
        app.wait_for("S")?;

        // The drag leaves s's handle dot (84, 120) straight right in
        // 10-point steps to (265, 120). t1's anchor (246, 120) is the only
        // handle in radius from x≈227 and the nearest until x≈259; at the
        // drop t1 is 19 away (still in radius) while t2's anchor
        // (264, 132) is only about 12 away. Without the lock the nearest
        // handle at the drop is t2, so the line would end there and the
        // connection would name t2. A loose pairing from a target handle
        // reverses the endpoints, so the dropped node is the source.
        app.drag_and_hold(
            "label:handle s target h",
            point(px(181.0), px(0.0)),
            DragOptions::default(),
        )?;
        app.wait_until("the locked line", Duration::from_secs(2), |screen| {
            screen.texts().contains(&"line valid 246,120")
        })?;
        app.drop_held()?;
        app.wait_until("the locked connection", Duration::from_secs(2), |screen| {
            screen.texts().contains(&"connect t1 h > s h")
        })?;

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
    fn a_connection_drop_on_empty_space_reports_the_cursor_point() -> Result<(), String> {
        let mut app = start_connections()?;

        // The drag starts at the handle dot centre (350, 228) in flow
        // coordinates: node b sits at (200, 200) sized 150x56, and the
        // identity viewport keeps screen and flow deltas equal. Basing
        // the drop on the handle anchor instead would report x=254.
        app.drag(
            "label:handle b source default",
            point(px(-100.0), px(250.0)),
            DragOptions::default(),
        )?;

        app.wait_for("endpos 250,478")?;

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
        app.wait_for("click-end connect b - > c -")?;

        // A click connection reports its own pair, never the drag pair, so an
        // app that creates a node on a drag's empty drop cannot fire here.
        let texts = app.screen().texts();

        if texts
            .iter()
            .any(|text| text.starts_with("start ") && *text != "start -")
            || texts
                .iter()
                .any(|text| text.starts_with("end ") && *text != "end -")
        {
            return Err("a click connection reported the drag pair".to_owned());
        }

        Ok(())
    }

    #[test]
    fn reconnecting_the_selected_edge_regenerates_its_id() -> Result<(), String> {
        let mut app = start_connections()?;

        app.drag(
            "label:reconnect e1 target default",
            point(px(-160.0), px(100.0)),
            DragOptions::default(),
        )?;

        app.wait_for("reconnect-start e1 target")?;
        app.wait_until("the reconnect", Duration::from_secs(1), |screen| {
            screen.texts().contains(&"reconnect e1 a -> c")
        })?;
        app.wait_until("the edge rewrite", Duration::from_secs(1), |screen| {
            screen
                .texts()
                .iter()
                .any(|text| text.contains("nshf-edge__a[]->c[] a>- c>-"))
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

    /// The viewport hosts below run as a desktop browser so the wheel and
    /// the context menu are delivered without hiding the root view; the
    /// headless default is a phone. `Web` plus the desktop idiom reports a
    /// desktop while the root stays the screen, unlike a native desktop
    /// app whose root is a hidden host window.
    /// Waits until any on-screen text contains `needle`.
    fn wait_log(app: &mut Headless, needle: &str) -> Result<(), String> {
        app.wait_until(needle, Duration::from_secs(2), |screen| {
            screen.texts().iter().any(|text| text.contains(needle))
        })
    }

    /// The 900 × 600 desktop browser surface the viewport hosts run on.
    fn desktop_config(root: Root) -> EngineConfig {
        let mut config = EngineConfig::new(root);
        config.viewport = nsh_core::Size::new(Points(900.0), Points(600.0));
        config.environment.os = nsh_core::platform::Os::Web;
        config.environment.idiom = nsh_core::platform::Idiom::Desktop;

        config
    }

    fn start_desktop(root: Root) -> Result<Headless, String> {
        Headless::start(desktop_config(root)).map_err(|error| error.to_string())
    }

    /// A desktop surface on a manual clock, with the user's reduced-motion
    /// setting chosen by the test, so an animation's frame can be held still.
    fn start_desktop_with_clock(root: Root, reduce_motion: bool) -> Result<Headless, String> {
        let mut config = desktop_config(root);
        config.environment.reduce_motion = reduce_motion;
        config.clock = Clock::manual(std::time::SystemTime::UNIX_EPOCH);

        Headless::start(config).map_err(|error| error.to_string())
    }

    /// A viewport as the hosts below report it: `x,y,zoom` with enough
    /// precision to pin the wheel math.
    fn precise_viewport(viewport: Viewport) -> String {
        format!("{:.2},{:.2},{:.4}", viewport.x, viewport.y, viewport.zoom)
    }

    /// The options a viewport host varies.
    #[derive(Clone)]
    #[expect(
        clippy::struct_excessive_bools,
        reason = "a test fixture's config mirrors the view's independent switches"
    )]
    struct ViewportHostConfig {
        pan_on_scroll: bool,
        pan_on_scroll_mode: PanOnScrollMode,
        pan_on_scroll_speed: f64,
        zoom_on_scroll: bool,
        zoom_on_double_click: bool,
        animate: bool,
        culling: bool,
        extent: Option<Extent>,
        /// Constrains only through the view prop, leaving the controller
        /// extent unset.
        extent_prop_only: bool,
        initial_viewport: Option<Viewport>,
        nodes: Vec<ControllerNode>,
    }

    impl Default for ViewportHostConfig {
        fn default() -> Self {
            Self {
                pan_on_scroll: false,
                pan_on_scroll_mode: PanOnScrollMode::Free,
                pan_on_scroll_speed: 1.0,
                zoom_on_scroll: true,
                zoom_on_double_click: true,
                animate: true,
                culling: false,
                extent: None,
                extent_prop_only: false,
                initial_viewport: None,
                nodes: Vec::new(),
            }
        }
    }

    fn sized(id: &str, x: f64, y: f64, label: &str) -> ControllerNode {
        ControllerNode {
            id: id.to_owned(),
            x,
            y,
            width: Some(150.0),
            height: Some(56.0),
            selected: false,
            label: Some(label.to_owned()),
            draggable: None,
            kind: None,
            data: JsonValue::Null,
            ..Default::default()
        }
    }

    /// Two near nodes and three far ones, for the culling hosts.
    fn near_and_far_nodes() -> Vec<ControllerNode> {
        vec![
            sized("near-a", 20.0, 20.0, "Near A"),
            sized("near-b", 200.0, 20.0, "Near B"),
            sized("far-1", 1200.0, 700.0, "Far 1"),
            sized("far-2", 1400.0, 700.0, "Far 2"),
            sized("far-3", 1600.0, 700.0, "Far 3"),
        ]
    }

    /// The flow rectangle the extent hosts allow.
    fn extent_bounds() -> Rect {
        Rect {
            x: -200.0,
            y: -200.0,
            width: 1400.0,
            height: 1000.0,
        }
    }

    /// One canvas filling a 900 × 600 desktop surface, with viewport, move,
    /// pane, and menu readouts over it and controller-action buttons below.
    #[expect(
        clippy::too_many_lines,
        reason = "one fixture host sets up every readout the viewport tests assert"
    )]
    fn viewport_host(config: ViewportHostConfig) -> impl IntoElement {
        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: config.nodes,
            initial_edges: Vec::new(),
            viewport: config.initial_viewport,
            min_zoom: None,
            max_zoom: None,
            translate_extent: if config.extent_prop_only {
                None
            } else {
                config.extent
            },
            edge_id_format: EdgeIdFormat::Injective,
        }));

        let viewport_text = signal(format!(
            "vp {}",
            precise_viewport(flow.with(Controller::get_viewport))
        ));
        let move_text = signal("moves:".to_owned());
        let pane_text = signal("pane none".to_owned());
        let menu_text = signal("menu none".to_owned());
        // The ids whose node content laid out, which proves what the culling
        // run mounted: a culled node never lays out.
        let mounted_text = signal(String::new());

        let stops = stored(Vec::<Stop>::new());
        let viewport_stop = flow.with(|controller| {
            let target = viewport_text;
            controller.on_viewport_change_native(move |next| {
                target.set(format!("vp {}", precise_viewport((*next).into())));
            })
        });
        stops.with(|stops| stops.push(viewport_stop));

        let fit_flow = flow.clone();
        let far_flow = flow.clone();
        let reset_flow = flow.clone();

        let readouts = view()
            .absolute()
            .left(px(8.0))
            .top(px(8.0))
            .flex_col()
            .gap_1()
            .pointer_events(PointerEvents::None)
            .child(text(move || viewport_text.get()).test_id("vp"))
            .child(text(move || move_text.get()).test_id("moves"))
            .child(text(move || pane_text.get()).test_id("pane"))
            .child(text(move || menu_text.get()).test_id("menu"))
            .child(text(move || mounted_text.get()).test_id("rendered"));

        let actions = view()
            .absolute()
            .left(px(8.0))
            .bottom(px(8.0))
            .flex_row()
            .gap_2()
            .child(
                button()
                    .on_press(move || fit_flow.with_mut(|controller| controller.fit_view(None)))
                    .child(text("Fit view")),
            )
            .child(
                button()
                    .on_press(move || {
                        far_flow.with_mut(|controller| {
                            controller.set_viewport(Viewport {
                                x: 5000.0,
                                y: 5000.0,
                                zoom: 1.0,
                            });
                        });
                    })
                    .child(text("Set far")),
            )
            .child(
                button()
                    .on_press(move || {
                        reset_flow.with_mut(|controller| {
                            controller.set_viewport(Viewport::default());
                        });
                    })
                    .child(text("Reset view")),
            );

        view().flex_1().bg(move || theme().background).child(
            nsh_flow_view()
                .controller(Some(ControllerHandle::new(flow)))
                .pan_on_scroll(config.pan_on_scroll)
                .pan_on_scroll_mode(config.pan_on_scroll_mode)
                .pan_on_scroll_speed(config.pan_on_scroll_speed)
                .zoom_on_scroll(config.zoom_on_scroll)
                .zoom_on_double_click(config.zoom_on_double_click)
                .animate_viewport(config.animate)
                .only_render_visible_elements(config.culling)
                .translate_extent(config.extent)
                .render_node(move |node: &NodeRender| {
                    let id = node.id.clone();

                    view()
                        // A culled node is never built, so its content
                        // never lays out; this records what mounted.
                        .on_layout(move |_bounds: &Bounds<Points>| {
                            mounted_text.update(|text| {
                                if !text.split(',').any(|part| part == id) {
                                    if !text.is_empty() {
                                        text.push(',');
                                    }
                                    text.push_str(&id);
                                }
                            });
                        })
                        .child(
                            text(node.label.clone())
                                .text_sm()
                                .text_color(move || theme().card_foreground),
                        )
                })
                .on_move_start(move |event: &MoveEvent| {
                    move_text.update(|text| {
                        let _ = write!(text, " start {}", precise_viewport(event.viewport));
                    });
                })
                .on_move(move |event: &MoveEvent| {
                    move_text.update(|text| {
                        let _ = write!(text, " move {}", precise_viewport(event.viewport));
                    });
                })
                .on_move_end(move |event: &MoveEvent| {
                    move_text.update(|text| {
                        let _ = write!(text, " end {}", precise_viewport(event.viewport));
                    });
                })
                .on_pane_press(move |event: &PaneEvent| {
                    pane_text.set(format!(
                        "pane {:.0},{:.0}",
                        event.position.x, event.position.y
                    ));
                })
                .on_pane_scroll(move |event: &PaneScrollEvent| {
                    pane_text.set(format!("scroll {:.0}", event.delta.y));
                })
                .on_pane_context_menu(move |event: &PaneEvent| {
                    menu_text.set(format!(
                        "menu {:.0},{:.0}",
                        event.position.x, event.position.y
                    ));
                })
                .child(readouts)
                .child(actions),
        )
    }

    #[component]
    fn WheelZoomHost() -> impl IntoElement {
        viewport_host(ViewportHostConfig::default())
    }

    /// A canvas whose background-drag pan switch flips at runtime, so a
    /// test can turn it off mid-gesture.
    #[component]
    fn PanOnDragFlipHost() -> impl IntoElement {
        let pan_on = signal(true);
        let move_text = signal("moves:".to_owned());

        view().flex_1().bg(move || theme().background).child(
            nsh_flow_view()
                .pan_on_drag(move || pan_on.get())
                .on_move_start(move |event: &MoveEvent| {
                    move_text.update(|text| {
                        let _ = write!(text, " start {}", precise_viewport(event.viewport));
                    });
                })
                .on_move(move |event: &MoveEvent| {
                    move_text.update(|text| {
                        let _ = write!(text, " move {}", precise_viewport(event.viewport));
                    });
                })
                .on_move_end(move |event: &MoveEvent| {
                    move_text.update(|text| {
                        let _ = write!(text, " end {}", precise_viewport(event.viewport));
                    });
                })
                .child(
                    view()
                        .absolute()
                        .left(px(8.0))
                        .top(px(8.0))
                        .child(
                            button()
                                .test_id("pan-toggle")
                                .on_press(move || pan_on.set(!pan_on.get()))
                                .child(text("toggle pan")),
                        )
                        .child(text(move || move_text.get()).test_id("moves")),
                ),
        )
    }

    #[component]
    fn ZoomedPanHost() -> impl IntoElement {
        viewport_host(ViewportHostConfig {
            pan_on_scroll: true,
            initial_viewport: Some(Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 2.0,
            }),
            ..ViewportHostConfig::default()
        })
    }

    #[component]
    fn PropOnlyExtentHost() -> impl IntoElement {
        viewport_host(ViewportHostConfig {
            extent: Some(Extent::Rect(Rect {
                x: -200.0,
                y: -200.0,
                width: 1400.0,
                height: 1000.0,
            })),
            extent_prop_only: true,
            ..ViewportHostConfig::default()
        })
    }

    #[component]
    fn WheelOffHost() -> impl IntoElement {
        viewport_host(ViewportHostConfig {
            zoom_on_scroll: false,
            ..ViewportHostConfig::default()
        })
    }

    #[component]
    fn DoubleOffHost() -> impl IntoElement {
        viewport_host(ViewportHostConfig {
            zoom_on_double_click: false,
            ..ViewportHostConfig::default()
        })
    }

    #[component]
    fn InstantFitHost() -> impl IntoElement {
        viewport_host(ViewportHostConfig {
            animate: false,
            nodes: vec![ControllerNode {
                id: "a".into(),
                x: 40.0,
                y: 60.0,
                width: Some(150.0),
                height: Some(56.0),
                selected: false,
                label: Some("A".into()),
                draggable: None,
                kind: None,
                data: JsonValue::Null,
                ..Default::default()
            }],
            ..ViewportHostConfig::default()
        })
    }

    /// The viewport-options host with a controller node visible at the
    /// default viewport, so the animated layers' position can be read from
    /// whether the node's label shows on screen.
    #[component]
    fn AnimatedViewportHost() -> impl IntoElement {
        viewport_host(ViewportHostConfig {
            nodes: vec![sized("a", 40.0, 60.0, "A")],
            ..ViewportHostConfig::default()
        })
    }

    /// A controller viewport far from its node, with a button that queues a
    /// `fitView` prop with `animate: true` after mount.
    #[component]
    fn AnimatedFitHost() -> impl IntoElement {
        let flow = Instance::new(Controller::new(ControllerConfig {
            initial_nodes: vec![sized("a", 0.0, 0.0, "A")],
            viewport: Some(Viewport {
                x: 5000.0,
                y: 5000.0,
                zoom: 1.0,
            }),
            ..ControllerConfig::default()
        }));
        let fit_enabled = signal(false);
        let viewport_text = signal(format!(
            "vp {}",
            precise_viewport(flow.with(Controller::get_viewport))
        ));
        let stops = stored(Vec::<Stop>::new());
        let viewport_stop = flow.with(|controller| {
            let target = viewport_text;
            controller.on_viewport_change_native(move |next| {
                target.set(format!("vp {}", precise_viewport((*next).into())));
            })
        });
        stops.with(|stops| stops.push(viewport_stop));

        view().flex_1().child(
            nsh_flow_view()
                .controller(Some(ControllerHandle::new(flow)))
                .fit_view(move || fit_enabled.get())
                .fit_view_options(Some(FitViewOptions {
                    padding: Some(0.0),
                    include_hidden_nodes: None,
                    min_zoom: Some(0.5),
                    max_zoom: Some(1.0),
                    animate: Some(true),
                }))
                .render_node(|node: &NodeRender| text(node.label.clone()))
                .child(
                    view()
                        .absolute()
                        .left(px(8.0))
                        .top(px(8.0))
                        .child(text(move || viewport_text.get()).test_id("vp")),
                )
                .child(
                    view().absolute().left(px(8.0)).bottom(px(8.0)).child(
                        button()
                            .test_id("fit-animated")
                            .on_press(move || fit_enabled.set(true))
                            .child(text("Fit animated")),
                    ),
                ),
        )
    }

    /// A controller viewport far from its node, with `fitView` on at mount
    /// and `animate: true`: the mount fit itself starts an ease.
    #[component]
    fn AnimatedMountFitHost() -> impl IntoElement {
        let flow = Instance::new(Controller::new(ControllerConfig {
            initial_nodes: vec![sized("a", 0.0, 0.0, "A")],
            viewport: Some(Viewport {
                x: 5000.0,
                y: 5000.0,
                zoom: 1.0,
            }),
            ..ControllerConfig::default()
        }));
        let init_text = signal("init -".to_owned());

        view().flex_1().child(
            nsh_flow_view()
                .controller(Some(ControllerHandle::new(flow)))
                .fit_view(true)
                .fit_view_options(Some(FitViewOptions {
                    padding: Some(0.0),
                    include_hidden_nodes: None,
                    min_zoom: Some(0.5),
                    max_zoom: Some(1.0),
                    animate: Some(true),
                }))
                .on_init(move |event: &InitEvent| {
                    init_text.set(format!(
                        "init {:.2} @ {:.0},{:.0}",
                        event.viewport.zoom, event.viewport.x, event.viewport.y
                    ));
                })
                .render_node(|node: &NodeRender| text(node.label.clone()))
                .child(
                    view()
                        .absolute()
                        .left(px(8.0))
                        .top(px(8.0))
                        .child(text(move || init_text.get()).test_id("init")),
                ),
        )
    }

    #[component]
    fn PanFreeHost() -> impl IntoElement {
        viewport_host(ViewportHostConfig {
            pan_on_scroll: true,
            ..ViewportHostConfig::default()
        })
    }

    #[component]
    fn PanVerticalHost() -> impl IntoElement {
        viewport_host(ViewportHostConfig {
            pan_on_scroll: true,
            pan_on_scroll_mode: PanOnScrollMode::Vertical,
            ..ViewportHostConfig::default()
        })
    }

    #[component]
    fn PanHorizontalHost() -> impl IntoElement {
        viewport_host(ViewportHostConfig {
            pan_on_scroll: true,
            pan_on_scroll_mode: PanOnScrollMode::Horizontal,
            ..ViewportHostConfig::default()
        })
    }

    #[component]
    fn PanSpeedHost() -> impl IntoElement {
        viewport_host(ViewportHostConfig {
            pan_on_scroll: true,
            pan_on_scroll_speed: 2.0,
            ..ViewportHostConfig::default()
        })
    }

    #[component]
    fn InteractionHost() -> impl IntoElement {
        viewport_host(ViewportHostConfig::default())
    }

    /// A culling canvas with one draggable node and one node offscreen to
    /// its right, with the committed pan and the drag-stop payload on
    /// screen, for the auto-pan culling test.
    fn auto_pan_culling_view() -> impl IntoElement {
        let pan_text = signal("pan 0,0".to_owned());
        let stop_text = signal("drag -".to_owned());
        // The ids whose node content laid out, which proves what the
        // culling run mounted: a culled node never lays out.
        let mounted_text = signal(String::new());
        let nodes = vec![
            NodeRender::new("drag", 120.0, 200.0, "DragMe"),
            NodeRender::new("far", 1000.0, 200.0, "FarNode"),
        ];

        view().flex_1().bg(move || theme().background).child(
            nsh_flow_view()
                .nodes(nodes)
                .only_render_visible_elements(true)
                .auto_pan_on_node_drag(true)
                .auto_pan_on_selection(false)
                .on_viewport_change(move |next: &Viewport| {
                    pan_text.set(format!("pan {:.0},{:.0}", next.x.round(), next.y.round()));
                })
                .on_node_drag_stop(move |event: &NodeDragEvent| {
                    stop_text.set(format!(
                        "drag {} {:.0},{:.0}",
                        event.node.id,
                        event.node.x.round(),
                        event.node.y.round()
                    ));
                })
                .render_node(move |node: &NodeRender| {
                    let id = node.id.clone();

                    view()
                        .on_layout(move |_bounds: &Bounds<Points>| {
                            mounted_text.update(|text| {
                                if !text.split(',').any(|part| part == id) {
                                    if !text.is_empty() {
                                        text.push(',');
                                    }
                                    text.push_str(&id);
                                }
                            });
                        })
                        .child(text(node.label.clone()))
                })
                .child(
                    view()
                        .absolute()
                        .left(px(8.0))
                        .top(px(8.0))
                        .flex_col()
                        .gap_1()
                        .pointer_events(PointerEvents::None)
                        .child(text(move || pan_text.get()).test_id("cull-pan"))
                        .child(text(move || stop_text.get()).test_id("cull-drag-stop"))
                        .child(text(move || mounted_text.get()).test_id("cull-mounted")),
                ),
        )
    }

    #[component]
    fn AutoPanCullingHost() -> impl IntoElement {
        auto_pan_culling_view()
    }

    #[component]
    fn CullingHost() -> impl IntoElement {
        viewport_host(ViewportHostConfig {
            culling: true,
            nodes: near_and_far_nodes(),
            ..ViewportHostConfig::default()
        })
    }

    #[component]
    fn VisibilityHost() -> impl IntoElement {
        viewport_host(ViewportHostConfig {
            nodes: near_and_far_nodes(),
            ..ViewportHostConfig::default()
        })
    }

    #[component]
    fn ExtentHost() -> impl IntoElement {
        viewport_host(ViewportHostConfig {
            extent: Some(Extent::Rect(extent_bounds())),
            ..ViewportHostConfig::default()
        })
    }

    fn wait_for_text(app: &mut Headless, needle: &str) -> Result<(), String> {
        app.wait_until(
            &format!("`{needle}` on screen"),
            Duration::from_secs(2),
            |screen| screen.texts().iter().any(|text| text.contains(needle)),
        )
    }

    #[test]
    fn wheel_zoom_keeps_the_point_under_the_cursor() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<WheelZoomHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        // -16 points at the canvas center (450, 300): 2^0.032 is the target
        // zoom, and the anchor stays fixed.
        app.wheel("flow", point(px(0.0), px(-16.0)))?;
        app.wait_for("vp -10.09,-6.73,1.0224")?;

        Ok(())
    }

    #[test]
    fn control_wheel_still_zooms_as_a_pinch() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<WheelZoomHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        app.hold_keys("ctrl", true)?;
        app.wheel("flow", point(px(0.0), px(-16.0)))?;
        app.hold_keys("ctrl", false)?;

        // A Control-wheel is a pinch: it zooms, not pans, with the
        // reference's tenfold factor on every platform.
        app.wait_for("vp -111.75,-74.50,1.2483")?;

        Ok(())
    }

    #[test]
    fn wheel_pans_when_pan_on_scroll_is_on() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<PanFreeHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        app.wheel("flow", point(px(40.0), px(20.0)))?;
        app.wait_for("vp -40.00,-20.00,1.0000")?;

        Ok(())
    }

    #[test]
    fn wheel_pan_modes_filter_the_axis() -> Result<(), String> {
        let mut vertical = start_desktop(Root::of::<PanVerticalHost>())?;
        vertical.wait_for("vp 0.00,0.00,1.0000")?;
        vertical.wheel("flow", point(px(40.0), px(20.0)))?;
        vertical.wait_for("vp 0.00,-20.00,1.0000")?;

        let mut horizontal = start_desktop(Root::of::<PanHorizontalHost>())?;
        horizontal.wait_for("vp 0.00,0.00,1.0000")?;
        horizontal.wheel("flow", point(px(40.0), px(20.0)))?;
        horizontal.wait_for("vp -40.00,0.00,1.0000")?;

        Ok(())
    }

    #[test]
    fn wheel_pan_speed_multiplies() -> Result<(), String> {
        let mut normal = start_desktop(Root::of::<PanFreeHost>())?;
        normal.wait_for("vp 0.00,0.00,1.0000")?;
        normal.wheel("flow", point(px(40.0), px(20.0)))?;
        normal.wait_for("vp -40.00,-20.00,1.0000")?;

        let mut fast = start_desktop(Root::of::<PanSpeedHost>())?;
        fast.wait_for("vp 0.00,0.00,1.0000")?;
        fast.wheel("flow", point(px(40.0), px(20.0)))?;
        fast.wait_for("vp -80.00,-40.00,1.0000")?;

        Ok(())
    }

    #[test]
    fn a_wheel_burst_brackets_the_move_events() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<WheelZoomHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        app.wheel("flow", point(px(0.0), px(-16.0)))?;

        // The first wheel starts and moves; the 150 ms idle timer ends it.
        app.wait_until("the debounced move end", Duration::from_secs(2), |screen| {
            screen
                .texts()
                .iter()
                .any(|text| text.ends_with("end -10.09,-6.73,1.0224"))
        })?;

        let moves = app
            .screen()
            .texts()
            .into_iter()
            .find(|text| text.starts_with("moves: "))
            .expect("the move log's text must be on screen");

        if moves
            != "moves: start -10.09,-6.73,1.0224 move -10.09,-6.73,1.0224 end -10.09,-6.73,1.0224"
        {
            return Err(format!(
                "one wheel must bracket exactly one start, move, and end: {moves}"
            ));
        }

        Ok(())
    }

    #[test]
    fn a_wheel_during_a_box_commits_the_box_then_zooms() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;

        // Hold a box over node a without lifting: the headless mouse reports
        // pan events only, so nothing commits while the gesture runs.
        app.drag_and_hold(
            "anchor",
            point(px(150.0), px(100.0)),
            DragOptions::default(),
        )?;
        app.wait_for("sel - / -")?;

        // A wheel during the marquee settles the box where the wheel lands,
        // then zooms in the same turn: the box commits its selection and
        // the wheel burst still brackets exactly one start and one end.
        app.wheel("flow", point(px(0.0), px(-16.0)))?;
        app.wait_for("zoom 1.02")?;
        app.wait_for("sel a,b / -")?;
        app.wait_until(
            "the settled wheel burst",
            Duration::from_secs(2),
            |screen| screen.texts().contains(&"ends 1"),
        )?;
        app.wait_for("starts 1")?;

        // Lifting the settled box ends quietly: the drop starts no pair.
        app.drop_held()?;
        app.wait_for("starts 1")?;
        app.wait_for("ends 1")?;

        Ok(())
    }

    #[test]
    fn a_wheel_during_an_auto_pan_box_freezes_the_totals() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SelectionPanHost>())?;
        app.wait_for("pan 0,0")?;

        // Hold a box out past the canvas edge: the auto-pan loop keeps
        // totalling while the gesture runs, but nothing commits yet, so the
        // committed pan readout stays put.
        app.drag_and_hold(
            "anchor",
            point(px(900.0), px(600.0)),
            DragOptions::default(),
        )?;
        app.wait(Duration::from_secs(1))?;
        app.wait_for("pan 0,0")?;

        // A wheel settles the box: the loop stops, its totals fold into the
        // committed viewport once, and the new burst zooms. The zoom factor
        // is deterministic; the folded totals are not (they depend on frame
        // timing), so the freeze below asserts stability, not a value.
        app.wheel("flow", point(px(0.0), px(-16.0)))?;
        app.wait_for("zoom 1.02")?;
        app.wait_until("the settled wheel end", Duration::from_secs(2), |screen| {
            screen.texts().contains(&"ends 1")
        })?;

        // The fold must have applied a real total: otherwise the loop never
        // ran and the freeze below would prove nothing.
        let frozen = app
            .screen()
            .texts()
            .into_iter()
            .find(|text| text.starts_with("pan "))
            .expect("the folded pan total must be on screen")
            .to_owned();

        if frozen == "pan 0,0" {
            return Err("settling must fold the running auto-pan total".to_owned());
        }

        app.wait(Duration::from_millis(700))?;

        let later = app
            .screen()
            .texts()
            .into_iter()
            .find(|text| text.starts_with("pan "))
            .expect("the folded pan total must still be on screen")
            .to_owned();

        if frozen != later {
            return Err(format!(
                "settling the box stops its auto-pan loop: {frozen} against {later}",
            ));
        }

        Ok(())
    }

    #[test]
    fn a_wheel_during_a_pan_settles_the_pan_first() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<WheelZoomHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        // Hold a pan: the live translation is uncommitted.
        app.drag_and_hold("flow", point(px(120.0), px(80.0)), DragOptions::default())?;

        // A wheel settles the running pan before zooming: the discarded
        // translation keeps the committed viewport clean for the zoom.
        app.wheel("flow", point(px(0.0), px(-16.0)))?;
        app.wait_for("vp -10.09,-6.73,1.0224")?;
        app.wait_until(
            "the settled burst to end",
            Duration::from_secs(2),
            |screen| {
                screen
                    .texts()
                    .iter()
                    .find(|text| text.starts_with("moves: "))
                    .is_some_and(|moves| moves.matches(" end ").count() == 2)
            },
        )?;

        let moves = app
            .screen()
            .texts()
            .into_iter()
            .find(|text| text.starts_with("moves: "))
            .expect("the move log's text must be on screen")
            .to_owned();
        let pan_end = moves
            .find("end 0.00,0.00,1.0000")
            .ok_or_else(|| format!("the settled pan must report its end: {moves}"))?;
        let wheel_start = moves
            .rfind("start -10.09,-6.73,1.0224")
            .ok_or_else(|| format!("the wheel burst must start after the settle: {moves}"))?;

        if pan_end > wheel_start {
            return Err(format!(
                "the pan's end must precede the wheel's start: {moves}",
            ));
        }

        if moves.matches(" start ").count() != 2 || moves.matches(" end ").count() != 2 {
            return Err(format!("settle plus burst must stay balanced: {moves}"));
        }

        // Lifting the settled pan ends quietly: the drop starts no pair.
        app.drop_held()?;
        app.wait(Duration::from_millis(300))?;

        let moves = app
            .screen()
            .texts()
            .into_iter()
            .find(|text| text.starts_with("moves: "))
            .expect("the move log's text must still be on screen")
            .to_owned();

        if moves.matches(" start ").count() != 2 || moves.matches(" end ").count() != 2 {
            return Err(format!("the settled drop must add no pair: {moves}"));
        }

        Ok(())
    }

    #[test]
    fn a_pan_during_a_wheel_burst_settles_the_burst_first() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<WheelZoomHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        // Open a wheel burst, then pan before its idle timer fires: the pan
        // settles the burst, then commits its own translation on top.
        app.wheel("flow", point(px(0.0), px(-16.0)))?;
        app.drag_and_hold("flow", point(px(120.0), px(80.0)), DragOptions::default())?;
        app.drop_held()?;
        app.wait_for("vp 109.91,73.27,1.0224")?;

        let moves = app
            .screen()
            .texts()
            .into_iter()
            .find(|text| text.starts_with("moves: "))
            .expect("the move log's text must be on screen")
            .to_owned();
        let wheel_end = moves
            .find("end -10.09,-6.73,1.0224")
            .ok_or_else(|| format!("the settled burst must report its end: {moves}"))?;
        let pan_start = moves
            .rfind("start -10.09,-6.73,1.0224")
            .ok_or_else(|| format!("the pan must start after the settle: {moves}"))?;

        if wheel_end > pan_start {
            return Err(format!(
                "the burst's end must precede the pan's start: {moves}",
            ));
        }

        if moves.matches(" start ").count() != 2 || moves.matches(" end ").count() != 2 {
            return Err(format!("settle plus gesture must stay balanced: {moves}"));
        }

        Ok(())
    }

    #[test]
    fn consecutive_wheels_extend_one_burst() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<WheelZoomHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        // Two wheels inside one debounce window extend the same burst: the
        // second reports only its move, and the idle timer ends the burst
        // once.
        app.wheel("flow", point(px(0.0), px(-16.0)))?;
        app.wheel("flow", point(px(0.0), px(-16.0)))?;
        app.wait_until(
            "the extended burst's end",
            Duration::from_secs(2),
            |screen| {
                screen
                    .texts()
                    .iter()
                    .find(|text| text.starts_with("moves: "))
                    .is_some_and(|moves| moves.contains(" end "))
            },
        )?;

        let moves = app
            .screen()
            .texts()
            .into_iter()
            .find(|text| text.starts_with("moves: "))
            .expect("the move log's text must be on screen")
            .to_owned();

        if moves.matches(" start ").count() != 1 {
            return Err(format!("an extended burst starts once: {moves}"));
        }

        if moves.matches(" move ").count() != 2 {
            return Err(format!("each wheel in the burst reports its move: {moves}"));
        }

        if moves.matches(" end ").count() != 1 {
            return Err(format!("an extended burst ends once: {moves}"));
        }

        Ok(())
    }

    #[test]
    fn flipping_pan_on_drag_mid_pan_ends_with_lock_semantics() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<PanOnDragFlipHost>())?;
        app.wait_for("text:moves:")?;

        // Hold a pan so its start is announced, then flip the prop off
        // mid-gesture: the drop ends the running pan with lock semantics
        // instead of committing its translation.
        app.drag_and_hold("flow", point(px(120.0), px(80.0)), DragOptions::default())?;
        app.wait_until(
            "the announced pan start",
            Duration::from_secs(2),
            |screen| {
                screen
                    .texts()
                    .iter()
                    .find(|text| text.starts_with("moves:"))
                    .is_some_and(|moves| moves.contains("start"))
            },
        )?;
        app.press("pan-toggle")?;
        app.drop_held()?;
        app.wait(Duration::from_millis(300))?;

        let moves = app
            .screen()
            .texts()
            .into_iter()
            .find(|text| text.starts_with("moves:"))
            .expect("the move log's text must be on screen")
            .to_owned();

        if moves.matches("start").count() != 1 || moves.matches("end").count() != 1 {
            return Err(format!(
                "a flipped pan still meets exactly one end: {moves}"
            ));
        }

        Ok(())
    }

    #[test]
    fn double_press_zooms_twice_around_the_pointer() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<InteractionHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        app.press_at("flow", point(px(100.0), px(100.0)))?;
        app.press_at("flow", point(px(100.0), px(100.0)))?;

        app.wait_for("vp -100.00,-100.00,2.0000")?;

        Ok(())
    }

    #[test]
    fn pane_press_reports_the_flow_point() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<InteractionHost>())?;
        app.wait_for("pane none")?;

        app.press_at("flow", point(px(120.0), px(80.0)))?;
        app.wait_for("pane 120,80")?;

        Ok(())
    }

    #[test]
    fn context_menu_reports_the_flow_point() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<InteractionHost>())?;
        app.wait_for("menu none")?;

        app.right_click("flow")?;
        app.wait_for("menu 450,300")?;

        Ok(())
    }

    #[test]
    fn wheel_pan_divides_by_zoom() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<ZoomedPanHost>())?;
        app.wait_for("vp 0.00,0.00,2.0000")?;

        // At zoom 2 a screen delta pans half as far in flow points.
        app.wheel("flow", point(px(-40.0), px(-20.0)))?;
        app.wait_until("the zoomed pan", Duration::from_secs(2), |screen| {
            screen
                .texts()
                .iter()
                .any(|text| text == &"vp 20.00,10.00,2.0000")
        })?;

        Ok(())
    }

    #[test]
    fn a_prop_only_extent_still_clamps() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<PropOnlyExtentHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        app.drag("flow", point(px(300.0), px(300.0)), DragOptions::default())?;
        app.wait_for("vp 200.00,200.00,1.0000")?;

        Ok(())
    }

    #[test]
    fn wheel_does_nothing_when_zooming_is_off() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<WheelOffHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        // The viewport cannot move, but the wheel still scrolled the pane,
        // so the event is reported.
        app.wheel("flow", point(px(0.0), px(-16.0)))?;
        app.wait_for("scroll -16")?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        Ok(())
    }

    #[test]
    fn double_press_zooms_only_when_enabled() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<DoubleOffHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        app.press_at("flow", point(px(200.0), px(150.0)))?;
        app.press_at("flow", point(px(200.0), px(150.0)))?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        Ok(())
    }

    #[test]
    fn an_instant_fit_reaches_its_final_viewport() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<InstantFitHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        app.press("Fit view")?;
        app.wait_until("the instant fit", Duration::from_secs(2), |screen| {
            screen.texts().iter().any(|text| text.starts_with("vp "))
        })?;

        // The final viewport is the same the animated path reaches.
        app.wait_until("the fitted viewport", Duration::from_secs(2), |screen| {
            screen
                .texts()
                .iter()
                .any(|text| text.starts_with("vp ") && !text.contains("0.00,0.00,1.0000"))
        })?;

        Ok(())
    }

    #[test]
    fn a_reduced_motion_prop_viewport_lands_at_once() -> Result<(), String> {
        let mut app = start_desktop_with_clock(Root::of::<PropViewportMotionHost>(), true)?;
        app.wait_for("A")?;

        app.pause_clock()?;
        app.press("Far viewport")?;

        if app.screen().shows("A") {
            return Err(format!(
                "a reduced-motion prop viewport change must land at once; node A still shows: {:?}",
                app.screen().texts()
            ));
        }

        Ok(())
    }

    #[test]
    fn flipping_reduced_motion_keeps_a_local_pan() -> Result<(), String> {
        let mut app = start_desktop_with_clock(Root::of::<PropViewportMotionHost>(), false)?;
        app.wait_for("A")?;

        app.drag(
            "flow",
            point(px(-250.0), px(-150.0)),
            DragOptions::default(),
        )?;
        if app.screen().shows("A") {
            return Err(format!(
                "the pan must carry node A off screen before the setting flips: {:?}",
                app.screen().texts()
            ));
        }

        // The prop is unchanged; flipping the ambient setting must not
        // subscribe the prop mirror and re-apply the prop over the pan.
        app.set_environment("lock", |env| env.reduce_motion = true)?;
        app.settle();
        if app.screen().shows("A") {
            return Err(format!(
                "flipping reduced motion must not re-apply the prop viewport over the pan: {:?}",
                app.screen().texts()
            ));
        }

        Ok(())
    }

    #[test]
    fn a_reduced_motion_viewport_change_lands_at_once() -> Result<(), String> {
        let mut app = start_desktop_with_clock(Root::of::<AnimatedViewportHost>(), true)?;
        app.wait_for("vp 0.00,0.00,1.0000")?;
        app.wait_for("A")?;

        // Pause the manual clock so a native animation cannot advance between
        // the press and the check: the frame the press lands on is the one
        // asserted.
        app.pause_clock()?;

        app.press("Set far")?;
        app.wait_for("vp 5000.00,5000.00,1.0000")?;
        if app.screen().shows("A") {
            return Err(format!(
                "a reduced-motion viewport change must land at once; node A still shows: {:?}",
                app.screen().texts()
            ));
        }

        // A fit lands at once too.
        app.press("Fit view")?;
        app.wait_for("A")?;

        Ok(())
    }

    #[test]
    fn a_motion_welcome_viewport_change_still_eases() -> Result<(), String> {
        let mut app = start_desktop_with_clock(Root::of::<AnimatedViewportHost>(), false)?;
        app.wait_for("vp 0.00,0.00,1.0000")?;
        app.wait_for("A")?;

        app.pause_clock()?;
        app.press("Set far")?;
        app.wait_for("vp 5000.00,5000.00,1.0000")?;

        // The 180 ms ease has started, not jumped: the layers stay at the
        // starting viewport on the press's frame.
        if !app.screen().shows("A") {
            return Err(format!(
                "the eased viewport change must not jump to its end; node A is gone: {:?}",
                app.screen().texts()
            ));
        }

        // Stepping past the 180 ms ease moves the layers to the new viewport.
        app.run_for(Duration::from_millis(250))?;
        if app.screen().shows("A") {
            return Err(format!(
                "the eased viewport change must reach the new viewport; node A still shows: {:?}",
                app.screen().texts()
            ));
        }

        Ok(())
    }

    #[test]
    fn a_view_originated_animated_fit_keeps_its_ease() -> Result<(), String> {
        let mut app = start_desktop_with_clock(Root::of::<AnimatedFitHost>(), false)?;
        app.wait_for("vp 5000.00,5000.00,1.0000")?;

        app.pause_clock()?;
        app.press("id:fit-animated")?;
        app.wait_for("vp 375.00,272.00,1.0000")?;

        // The ease started, not jumped: node A stays off screen on the
        // press's frame even though the committed viewport is the fitted one.
        if app.screen().shows("A") {
            return Err(format!(
                "the eased fit must not jump to its end; node A shows: {:?}",
                app.screen().texts()
            ));
        }

        // Stepping past the ease brings the fitted node on screen.
        app.run_for(Duration::from_millis(250))?;
        if !app.screen().shows("A") {
            return Err("the eased fit must reach the fitted viewport".to_owned());
        }

        Ok(())
    }

    #[test]
    fn an_animated_mount_fit_keeps_its_ease() -> Result<(), String> {
        let mut app = start_desktop_with_clock(Root::of::<AnimatedMountFitHost>(), false)?;
        app.pause_clock()?;
        app.wait_for("text:init 1.00 @ 375,272")?;

        // The mount fit starts an ease: Init already reports the fitted
        // viewport while the layers stay at the starting viewport.
        if app.screen().shows("A") {
            return Err(format!(
                "the animated mount fit must not jump to its end; node A shows: {:?}",
                app.screen().texts()
            ));
        }

        app.run_for(Duration::from_millis(250))?;
        if !app.screen().shows("A") {
            return Err("the animated mount fit must reach the fitted viewport".to_owned());
        }

        Ok(())
    }

    #[test]
    fn a_single_press_does_not_zoom() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<InteractionHost>())?;
        app.wait_for("pane none")?;

        app.press_at("flow", point(px(120.0), px(80.0)))?;
        app.wait_for("pane 120,80")?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        Ok(())
    }

    fn selection_positions(nodes: &[ControllerNode]) -> String {
        nodes
            .iter()
            .map(|node| {
                format!(
                    "{}{} {},{}",
                    node.id,
                    if node.selected { "*" } else { "" },
                    node.x,
                    node.y,
                )
            })
            .collect::<Vec<_>>()
            .join("; ")
    }

    fn selection_edges(edges: &[ControllerEdge]) -> String {
        edges
            .iter()
            .map(|edge| format!("{}{}", edge.id, if edge.selected { "*" } else { "" }))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn selected_ids_of(nodes: &[ControllerNode], edges: &[ControllerEdge]) -> String {
        let nodes: Vec<&str> = nodes
            .iter()
            .filter(|node| node.selected)
            .map(|node| node.id.as_str())
            .collect();
        let edges: Vec<&str> = edges
            .iter()
            .filter(|edge| edge.selected)
            .map(|edge| edge.id.as_str())
            .collect();

        format!(
            "sel {} / {}",
            if nodes.is_empty() {
                "-".to_owned()
            } else {
                nodes.join(",")
            },
            if edges.is_empty() {
                "-".to_owned()
            } else {
                edges.join(",")
            },
        )
    }

    /// A controlled host whose custom node renderer prints the live
    /// `NodeRender.selected` flag, for the renderer selection contract test.
    #[component]
    fn RendererSelectionHost() -> impl IntoElement {
        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: vec![
                selection_node("a", 40.0, 60.0, false),
                selection_node("b", 300.0, 60.0, false),
            ],
            initial_edges: vec![],
            viewport: None,
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));

        view().flex_1().child(
            nsh_flow_view()
                .controller(Some(ControllerHandle::new(flow)))
                .render_node(|node: &NodeRender| text(format!("{}={}", node.id, node.selected))),
        )
    }

    #[test]
    fn render_node_receives_live_selected_on_selection_only_changes() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<RendererSelectionHost>())?;
        app.wait_for("a=false")?;
        app.wait_for("b=false")?;

        app.press("label:node a")?;
        app.wait_for("a=true")?;

        // A replacement selection flips both nodes without any geometry write.
        app.press("label:node b")?;
        app.wait_for("a=false")?;
        app.wait_for("b=true")?;

        Ok(())
    }

    /// A controlled host whose registered edge type prints the live
    /// `EdgeRender.selected` flag, for the edge renderer contract test.
    #[component]
    fn EdgeRendererSelectionHost() -> impl IntoElement {
        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: vec![
                selection_node("a", 40.0, 60.0, false),
                selection_node("b", 300.0, 60.0, false),
            ],
            initial_edges: vec![ControllerEdge {
                id: "e".into(),
                source: "a".into(),
                target: "b".into(),
                selected: false,
                data: JsonValue::Null,
                edge_type: Some("fancy".into()),
                ..ControllerEdge::default()
            }],
            viewport: None,
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));

        view().flex_1().child(
            nsh_flow_view()
                .controller(Some(ControllerHandle::new(flow)))
                .render_node(|node: &NodeRender| text(node.label.clone()))
                .child(
                    nsh_flow_edge_type()
                        .kind("fancy".to_owned())
                        .render(|edge: &EdgeRender| text(format!("e={}", edge.selected))),
                ),
        )
    }

    #[test]
    fn registered_edge_type_receives_live_selected_on_selection_only_changes() -> Result<(), String>
    {
        let mut app = start_desktop(Root::of::<EdgeRendererSelectionHost>())?;
        app.wait_for("e=false")?;

        // e runs from a's right midpoint (190,88) to b's left (300,88).
        app.press_at("flow", point(px(245.0), px(88.0)))?;
        app.wait_for("e=true")?;

        app.press("label:node a")?;
        app.wait_for("e=false")?;

        Ok(())
    }

    /// The selection fixture: three nodes and two edges on a desktop surface.
    fn selection_controller() -> Instance<Controller> {
        let mut controller = Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: vec![
                selection_node("a", 40.0, 60.0, false),
                selection_node("b", 300.0, 60.0, false),
                selection_node("c", 40.0, 240.0, false),
            ],
            initial_edges: vec![
                ControllerEdge {
                    id: "e1".into(),
                    source: "a".into(),
                    target: "b".into(),
                    source_handle: None,
                    target_handle: None,
                    selected: false,
                    data: JsonValue::Null,
                    ..ControllerEdge::default()
                },
                ControllerEdge {
                    id: "e2".into(),
                    source: "b".into(),
                    target: "c".into(),
                    source_handle: None,
                    target_handle: None,
                    selected: false,
                    data: JsonValue::Null,
                    ..ControllerEdge::default()
                },
            ],
            viewport: None,
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        });

        controller.set_view_size(900.0, 600.0);

        Instance::new(controller)
    }

    fn selection_node(id: &str, x: f64, y: f64, selected: bool) -> ControllerNode {
        ControllerNode {
            id: id.into(),
            x,
            y,
            width: Some(150.0),
            height: Some(56.0),
            selected,
            label: Some(id.to_uppercase()),
            draggable: None,
            kind: None,
            data: JsonValue::Null,
            ..Default::default()
        }
    }

    /// The knobs the selection hosts set on the canvas.
    #[derive(Clone)]
    #[expect(
        clippy::struct_excessive_bools,
        reason = "the test host's option bag mirrors the props it sets"
    )]
    struct SelectionHostOptions {
        /// The delete veto, when the host has one.
        guard: Option<BeforeDelete>,
        /// Whether presses may change the selection.
        selectable: bool,
        /// How a box counts a node; `None` leaves the prop unset, so the
        /// canvas's own default applies.
        mode: Option<SelectionMode>,
        /// Whether the delete key is configured.
        delete_key: bool,
        /// The delete shortcuts, when the host lists several.
        delete_keys: Option<KeySpec>,
        /// Whether a background drag box-selects.
        drag: bool,
        /// The multi-selection key; `None` leaves the default and an empty
        /// string turns multi selection off.
        multi_key: Option<String>,
        /// The zoom activation key, when the host gates the wheel.
        zoom_key: Option<String>,
        /// The pan activation key, when the host gates wheel panning.
        pan_key: Option<String>,
        /// The accessible strings, when the host overrides them.
        aria: Option<AriaLabelConfig>,
        /// Whether keyboard accessibility is on.
        a11y: bool,
        /// Whether the canvas accepts gestures.
        interactive: bool,
        /// Whether a gesture near the edge pans the view.
        auto_pan: bool,
    }

    impl Default for SelectionHostOptions {
        fn default() -> Self {
            Self {
                guard: None,
                selectable: true,
                mode: Some(SelectionMode::Partial),
                delete_key: true,
                delete_keys: None,
                drag: true,
                multi_key: None,
                zoom_key: None,
                pan_key: None,
                aria: None,
                a11y: true,
                interactive: true,
                auto_pan: false,
            }
        }
    }

    /// A host whose readouts show the selection, its changes, and deletions.
    #[component]
    fn DeleteAlternativesHost() -> impl IntoElement {
        selection_host_inner(
            selection_controller(),
            SelectionHostOptions {
                delete_keys: Some(KeySpec::from(vec![
                    "shift+backspace".to_owned(),
                    "backspace".to_owned(),
                ])),
                ..SelectionHostOptions::default()
            },
        )
    }

    /// Three nodes with explicit roles: two known and one not.
    #[component]
    fn AriaRoleHost() -> impl IntoElement {
        let mut first = NodeRender::new("a", 40.0, 60.0, "A");
        first.aria_role = Some("region".to_owned());
        let mut second = NodeRender::new("b", 300.0, 60.0, "B");
        second.aria_role = Some("widget".to_owned());
        let mut third = NodeRender::new("c", 560.0, 60.0, "C");
        third.aria_role = Some("splitter".to_owned());

        view().flex_1().child(
            nsh_flow_view()
                .nodes(vec![first, second, third])
                .render_node(|node: &NodeRender| text(node.label.clone())),
        )
    }

    /// The same payloads without a registry.
    #[component]
    fn FallbackHost() -> impl IntoElement {
        let mut card = NodeRender::new("a", 40.0, 60.0, "A");
        card.kind = Some("card".to_owned());

        view().flex_1().child(
            nsh_flow_view()
                .nodes(vec![card])
                .render_node(|node: &NodeRender| text(format!("fallback {}", node.id))),
        )
    }

    /// A node kind and an edge kind with their own renderers, plus a node
    /// kind nobody registered.
    #[component]
    fn TypeRegistryHost() -> impl IntoElement {
        let mut card = NodeRender::new("a", 40.0, 60.0, "A");
        card.kind = Some("card".to_owned());
        let plain = NodeRender::new("b", 300.0, 60.0, "B");
        let mut hidden = NodeRender::new("c", 500.0, 60.0, "C");
        hidden.hidden = true;
        let edge = EdgeRender {
            id: "e1".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            edge_type: Some("fancy".to_owned()),
            ..EdgeRender::default()
        };
        let hidden_edge = EdgeRender {
            id: "e2".to_owned(),
            source: "a".to_owned(),
            target: "c".to_owned(),
            edge_type: Some("fancy".to_owned()),
            ..EdgeRender::default()
        };

        view().flex_1().child(
            nsh_flow_view()
                .nodes(vec![card, plain, hidden])
                .edges(vec![edge, hidden_edge])
                .render_node(|node: &NodeRender| text(format!("fallback {}", node.id)))
                .child(
                    nsh_flow_node_type()
                        .kind("card".to_owned())
                        .render(|node: &NodeRender| text(format!("card {}", node.id))),
                )
                .child(
                    nsh_flow_edge_type()
                        .kind("fancy".to_owned())
                        .render(|edge: &EdgeRender| text(format!("fancy {}", edge.id))),
                ),
        )
    }

    #[test]
    fn a_registered_kind_renders_before_the_single_renderer() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<TypeRegistryHost>())?;

        app.wait_for("card a")?;
        app.wait_for("fallback b")?;
        app.wait_for("fancy e1")?;

        // An edge with a hidden endpoint keeps no content.
        if app.screen().texts().contains(&"fancy e2") {
            return Err("a hidden edge kept its registered content".to_owned());
        }

        Ok(())
    }

    #[test]
    fn an_unregistered_kind_falls_through_to_the_renderer() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<FallbackHost>())?;

        app.wait_for("fallback a")?;

        Ok(())
    }

    #[test]
    fn an_aria_role_maps_to_the_platform_role() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<AriaRoleHost>())?;
        app.wait_for("A")?;

        let screen = app.screen();
        if screen.accessibility(Some("role:region[node a]"))?.is_none() {
            return Err("a region role did not map".to_owned());
        }

        if screen
            .accessibility(Some("role:splitter[node c]"))?
            .is_none()
        {
            return Err("a splitter role did not map".to_owned());
        }

        // An unmapped name keeps the built-in group role.
        if screen.accessibility(Some("role:group[node b]"))?.is_none() {
            return Err("an unknown role must keep the built-in role".to_owned());
        }

        Ok(())
    }

    #[test]
    fn a_shortcut_takes_any_of_its_alternatives() -> Result<(), String> {
        let mut app = start_selection(Root::of::<DeleteAlternativesHost>())?;

        // The second alternative alone fires the shortcut.
        app.press("label:node a")?;
        app.wait_for("sel a / -")?;
        app.press_key("backspace")?;
        app.wait_for("deleted a,e1")?;

        // And so does the first.
        app.press("label:node b")?;
        app.wait_for("sel b / -")?;
        app.press_key("shift+backspace")?;
        app.wait_for("deleted b,e2")?;

        Ok(())
    }

    #[component]
    fn SelectionPanHost() -> impl IntoElement {
        selection_host_inner(
            selection_controller(),
            SelectionHostOptions {
                mode: Some(SelectionMode::Full),
                drag: true,
                auto_pan: true,
                ..SelectionHostOptions::default()
            },
        )
    }

    #[test]
    fn a_box_dragged_past_the_edge_pans_the_view() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SelectionPanHost>())?;
        app.wait_for("pan 0,0")?;

        // A box dragged out of the canvas pans, and the pan commits with the
        // gesture instead of leaving the layers shifted.
        app.drag(
            "anchor",
            point(px(900.0), px(600.0)),
            DragOptions::default(),
        )?;
        app.wait_until(
            "the folded selection pan",
            Duration::from_secs(2),
            |screen| {
                screen
                    .texts()
                    .iter()
                    .any(|text| text.starts_with("pan ") && *text != "pan 0,0")
            },
        )?;

        Ok(())
    }

    #[component]
    fn SelectionHost() -> impl IntoElement {
        selection_host_inner(selection_controller(), SelectionHostOptions::default())
    }

    /// The same host with a veto guard that always refuses.
    #[component]
    fn SelectionVetoHost() -> impl IntoElement {
        let controller = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: vec![selection_node("a", 40.0, 60.0, true)],
            initial_edges: Vec::new(),
            viewport: None,
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));

        selection_host_inner(
            controller,
            SelectionHostOptions {
                guard: Some(BeforeDelete::native(|_set: &DeleteSet| false)),
                ..SelectionHostOptions::default()
            },
        )
    }

    /// The same host with the full selection mode.
    #[component]
    fn SelectionFullHost() -> impl IntoElement {
        selection_host_inner(
            selection_controller(),
            SelectionHostOptions {
                mode: Some(SelectionMode::Full),
                ..SelectionHostOptions::default()
            },
        )
    }

    /// The same host with the selection mode left unset, so the canvas's
    /// own default applies.
    #[component]
    fn SelectionDefaultHost() -> impl IntoElement {
        selection_host_inner(
            selection_controller(),
            SelectionHostOptions {
                mode: None,
                ..SelectionHostOptions::default()
            },
        )
    }

    /// The same host with selection disabled.
    #[component]
    fn SelectionOffHost() -> impl IntoElement {
        selection_host_inner(
            selection_controller(),
            SelectionHostOptions {
                selectable: false,
                ..SelectionHostOptions::default()
            },
        )
    }

    /// The same host with no delete key configured.
    #[component]
    fn SelectionNoKeyHost() -> impl IntoElement {
        selection_host_inner(
            selection_controller(),
            SelectionHostOptions {
                delete_key: false,
                ..SelectionHostOptions::default()
            },
        )
    }

    /// The same host with the box available only through the selection key.
    #[component]
    fn SelectionKeyHost() -> impl IntoElement {
        selection_host_inner(
            selection_controller(),
            SelectionHostOptions {
                drag: false,
                ..SelectionHostOptions::default()
            },
        )
    }

    /// The same host with Shift as the multi-selection key.
    #[component]
    fn SelectionMultiKeyHost() -> impl IntoElement {
        selection_host_inner(
            selection_controller(),
            SelectionHostOptions {
                multi_key: Some("Shift".to_owned()),
                ..SelectionHostOptions::default()
            },
        )
    }

    /// The same host whose wheel only zooms with Shift held.
    #[component]
    fn SelectionZoomKeyHost() -> impl IntoElement {
        selection_host_inner(
            selection_controller(),
            SelectionHostOptions {
                zoom_key: Some("Shift".to_owned()),
                ..SelectionHostOptions::default()
            },
        )
    }

    /// The same host with the canvas locked against gestures.
    #[component]
    fn SelectionLockedHost() -> impl IntoElement {
        selection_host_inner(
            selection_controller(),
            SelectionHostOptions {
                drag: false,
                interactive: false,
                ..SelectionHostOptions::default()
            },
        )
    }

    /// A canvas locked at mount, with a toggle so a test can unlock it.
    #[component]
    fn SelectionLockedToggleHost() -> impl IntoElement {
        let flow = selection_controller();
        let interactive = signal(false);
        let nodes_view = signal(flow.with(Controller::get_nodes));
        let edges_view = signal(flow.with(Controller::get_edges));

        let _stops = watch_selection(&flow, nodes_view, edges_view);

        view()
            .flex_1()
            .bg(move || theme().background)
            .child(
                button()
                    .on_press(move || interactive.update(|open| *open = !*open))
                    .child(text("toggle-lock")),
            )
            .child(
                text(move || selected_ids_of(&nodes_view.get(), &edges_view.get()))
                    .text_color(move || theme().foreground),
            )
            .child(
                nsh_flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .selection_on_drag(true)
                    .auto_pan_on_selection(false)
                    .interactive(move || interactive.get())
                    .child(
                        view()
                            .absolute()
                            .left(px(0.0))
                            .top(px(0.0))
                            .size(px(2.0))
                            .test_id("anchor"),
                    ),
            )
    }

    /// The same host whose wheel pans only with Shift held.
    #[component]
    fn SelectionPanKeyHost() -> impl IntoElement {
        selection_host_inner(
            selection_controller(),
            SelectionHostOptions {
                pan_key: Some("Shift".to_owned()),
                ..SelectionHostOptions::default()
            },
        )
    }

    /// The same host with French accessible strings.
    #[component]
    fn SelectionAriaHost() -> impl IntoElement {
        selection_host_inner(
            selection_controller(),
            SelectionHostOptions {
                aria: Some(AriaLabelConfig {
                    flow: Some("Zone de flux".to_owned()),
                    node: Some("Étape {id}".to_owned()),
                    edge: Some("Lien {id}".to_owned()),
                    selection: Some("{nodes} et {edges} sélectionnés".to_owned()),
                    deletion: Some("{nodes} et {edges} supprimés".to_owned()),
                    nothing: Some("Rien de sélectionné".to_owned()),
                    ..AriaLabelConfig::default()
                }),
                ..SelectionHostOptions::default()
            },
        )
    }

    /// The same host with keyboard accessibility turned off.
    #[component]
    fn SelectionNoA11yHost() -> impl IntoElement {
        selection_host_inner(
            selection_controller(),
            SelectionHostOptions {
                a11y: false,
                ..SelectionHostOptions::default()
            },
        )
    }

    /// A host whose delete key flips between Backspace and Shift+Backspace.
    #[component]
    fn DeleteKeyFlipHost() -> impl IntoElement {
        let flow = selection_controller();
        let nodes_view = signal(flow.with(Controller::get_nodes));
        let edges_view = signal(flow.with(Controller::get_edges));
        let deleted_text = signal("deleted -".to_owned());
        let custom_delete = signal(false);

        let _stops = watch_selection(&flow, nodes_view, edges_view);

        view()
            .flex_1()
            .bg(move || theme().background)
            .child(text(move || selection_positions(&nodes_view.get())))
            .child(text(move || {
                selected_ids_of(&nodes_view.get(), &edges_view.get())
            }))
            .child(text(move || deleted_text.get()))
            .child(text(move || {
                if custom_delete.get() {
                    "key shift+backspace"
                } else {
                    "key backspace"
                }
            }))
            .child(
                button()
                    .test_id("flip-delete-key")
                    .on_press(move || custom_delete.set(!custom_delete.get()))
                    .child(text("flip delete key")),
            )
            .child(
                nsh_flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .delete_key_code(move || {
                        if custom_delete.get() {
                            Some(KeySpec::single("shift+backspace"))
                        } else {
                            Some(KeySpec::single("Backspace"))
                        }
                    })
                    .render_node(|node: &NodeRender| text(node.label.clone()))
                    .on_delete(move |event: &DeleteEvent| {
                        let mut ids: Vec<&str> =
                            event.nodes.iter().map(|node| node.id.as_str()).collect();
                        ids.extend(event.edges.iter().map(|edge| edge.id.as_str()));
                        deleted_text.set(format!("deleted {}", ids.join(",")));
                    }),
            )
    }

    #[test]
    fn delete_key_code_rebinds_when_the_prop_changes() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<DeleteKeyFlipHost>())?;
        app.wait_for("a 40,60; b 300,60; c 40,240")?;
        app.wait_for("sel - / -")?;
        app.wait_for("key backspace")?;

        // The default binding deletes the selection.
        app.press("label:node a")?;
        app.wait_for("sel a / -")?;
        app.press_key("Backspace")?;
        app.wait_for("deleted a,e1")?;
        app.wait_for("b 300,60; c 40,240")?;

        app.press("label:node b")?;
        app.wait_for("sel b / -")?;
        app.press("flip-delete-key")?;
        app.wait_for("key shift+backspace")?;

        // Re-select after the flip, so the canvas holds the focus again.
        app.press("label:node b")?;
        app.wait_for("sel b / -")?;

        // The old binding is gone: Backspace alone no longer deletes.
        app.press_key("Backspace")?;
        app.wait_for("sel b / -")?;
        app.wait_for("b* 300,60; c 40,240")?;
        app.wait_for("deleted a,e1")?;

        // The new binding deletes under the active spec only.
        app.press_key("shift+backspace")?;
        app.wait_for("deleted b,e2")?;
        app.wait_for("c 40,240")?;

        Ok(())
    }

    /// A host whose keyboard accessibility flips on and off at runtime.
    #[component]
    fn KeyboardA11yFlipHost() -> impl IntoElement {
        let flow = selection_controller();
        let nodes_view = signal(flow.with(Controller::get_nodes));
        let edges_view = signal(flow.with(Controller::get_edges));
        let keyboard_a11y_off = signal(true);

        let _stops = watch_selection(&flow, nodes_view, edges_view);

        view()
            .flex_1()
            .bg(move || theme().background)
            .child(text(move || selection_positions(&nodes_view.get())))
            .child(text(move || {
                selected_ids_of(&nodes_view.get(), &edges_view.get())
            }))
            .child(text(move || {
                if keyboard_a11y_off.get() {
                    "a11y off"
                } else {
                    "a11y on"
                }
            }))
            .child(
                button()
                    .test_id("flip-a11y")
                    .on_press(move || keyboard_a11y_off.set(!keyboard_a11y_off.get()))
                    .child(text("flip a11y")),
            )
            .child(
                nsh_flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .delete_key_code(Some(KeySpec::single("Backspace")))
                    .disable_keyboard_a11y(move || keyboard_a11y_off.get())
                    .render_node(|node: &NodeRender| text(node.label.clone())),
            )
    }

    #[test]
    fn arrows_register_when_keyboard_accessibility_turns_on() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<KeyboardA11yFlipHost>())?;
        app.wait_for("a 40,60; b 300,60; c 40,240")?;
        app.wait_for("sel - / -")?;
        app.wait_for("a11y off")?;

        // With accessibility off at setup, the arrows move nothing.
        app.press("label:node a")?;
        app.wait_for("sel a / -")?;
        app.press_key("up")?;
        app.wait_for("a* 40,60; b 300,60; c 40,240")?;

        app.press("flip-a11y")?;
        app.wait_for("a11y on")?;

        // Once on, the arrows are registered and move the selection.
        app.press("label:node a")?;
        app.wait_for("sel a / -")?;
        app.press_key("up")?;
        app.wait_for("a* 40,55; b 300,60; c 40,240")?;

        // Turning accessibility back off removes them again.
        app.press("flip-a11y")?;
        app.wait_for("a11y off")?;
        app.press("label:node a")?;
        app.wait_for("sel a / -")?;
        app.press_key("up")?;
        app.wait_for("a* 40,55; b 300,60; c 40,240")?;

        Ok(())
    }

    /// The announcements one Tab (or Shift+Tab) produces: the label of the
    /// stop it lands on, or nothing for the silent canvas root.
    ///
    /// `press_key` pumps the engine synchronously, so the focus announcement
    /// (if any) is already in the command log on return; there is no text
    /// readout to `wait_for` here the way the selection tests have.
    fn tab_stop_announcements(app: &mut Headless, key: &str) -> Result<Vec<String>, String> {
        app.clear_commands();
        app.press_key(key)?;

        Ok(announcements(app))
    }

    #[test]
    fn tab_order_walks_each_node_then_its_outgoing_edges() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;

        // The observed order, one Tab at a time. The canvas root announces
        // nothing (it has no focus label to speak), so its stop shows as an
        // empty step between the last node and the first node again.
        //
        // That is the logical tree order: the root, then each band in
        // graph order, each node followed by its outgoing edge stops (after
        // its handles, when it has them). Paint stacks through `zIndex`, so
        // a selection's elevation is not a tree move; the headless
        // simulator mirrors painted children for Tab, so this walk keeps
        // the selection empty. Culled items have no stop (see BACKLOG B27).
        let mut observed: Vec<Vec<String>> = Vec::new();
        for _ in 0..8 {
            observed.push(tab_stop_announcements(&mut app, "tab")?);
        }

        let expected: Vec<Vec<String>> = vec![
            Vec::new(),
            vec!["node a".to_owned()],
            vec!["edge e1".to_owned()],
            vec!["node b".to_owned()],
            vec!["edge e2".to_owned()],
            vec!["node c".to_owned()],
            Vec::new(),
            vec!["node a".to_owned()],
        ];

        if observed != expected {
            return Err(format!("the tab order was {observed:?}"));
        }

        // Tab moves focus only: the selection stays empty, so no elevation
        // reorders the stops during the walk.
        app.wait_for("sel - / -")?;

        // Shift+Tab walks the same stops back: the root, node c, then edge
        // e2 again.
        let mut backwards: Vec<Vec<String>> = Vec::new();
        for _ in 0..3 {
            backwards.push(tab_stop_announcements(&mut app, "shift+tab")?);
        }

        let expected_backwards: Vec<Vec<String>> = vec![
            Vec::new(),
            vec!["node c".to_owned()],
            vec!["edge e2".to_owned()],
        ];

        if backwards != expected_backwards {
            return Err(format!("the backward tab order was {backwards:?}"));
        }

        Ok(())
    }

    /// The selection host with paint elevation off, so selecting a node
    /// cannot rebuild the tree in a new paint order and masquerade as a tab
    /// reorder: only the pointer focus shim could move the stops here. The
    /// views stack paint with `zIndex` (not a tree move) so platforms that
    /// track logical tree order keep Tab in graph order; the headless
    /// simulator mirrors painted children for Tab.
    #[component]
    fn PointerFocusTabHost() -> impl IntoElement {
        let flow = selection_controller();
        let nodes_view = signal(flow.with(Controller::get_nodes));
        let edges_view = signal(flow.with(Controller::get_edges));

        let _stops = watch_selection(&flow, nodes_view, edges_view);

        view()
            .flex_1()
            .bg(move || theme().background)
            .child(text(move || selection_positions(&nodes_view.get())))
            .child(text(move || {
                selected_ids_of(&nodes_view.get(), &edges_view.get())
            }))
            .child(
                nsh_flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .elevate_nodes_on_select(false)
                    .render_node(|node: &NodeRender| text(node.label.clone())),
            )
    }

    #[test]
    fn a_pointer_press_does_not_change_the_tab_order() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<PointerFocusTabHost>())?;
        app.wait_for("a 40,60; b 300,60; c 40,240")?;
        app.wait_for("sel - / -")?;

        // The pointer press focuses node b through the shim, so Tab goes on
        // from b; the stops themselves keep the order the tab-order test
        // observed without any press.
        app.press("label:node b")?;
        app.wait_for("sel b / -")?;

        let mut observed: Vec<Vec<String>> = Vec::new();
        for _ in 0..6 {
            observed.push(tab_stop_announcements(&mut app, "tab")?);
        }

        let expected: Vec<Vec<String>> = vec![
            vec!["edge e2".to_owned()],
            vec!["node c".to_owned()],
            Vec::new(),
            vec!["node a".to_owned()],
            vec!["edge e1".to_owned()],
            vec!["node b".to_owned()],
        ];

        if observed != expected {
            return Err(format!(
                "the tab order after a pointer press was {observed:?}"
            ));
        }

        Ok(())
    }

    /// The canvas used by the handle Tab-order tests: two nodes whose
    /// custom content draws a target and a source handle, joined by an edge
    /// from `a`'s `out` to `b`'s `in`.
    fn handle_order_view(disable_keyboard_a11y: impl Fn() -> bool + 'static) -> impl IntoElement {
        use crate::bridge::HandleSide;
        use crate::components::handle::nsh_flow_handle;

        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: vec![
                selection_node("a", 40.0, 60.0, false),
                selection_node("b", 300.0, 60.0, false),
            ],
            initial_edges: vec![ControllerEdge {
                id: "e1".into(),
                source: "a".into(),
                target: "b".into(),
                source_handle: Some("out".into()),
                target_handle: Some("in".into()),
                selected: false,
                data: JsonValue::Null,
                ..ControllerEdge::default()
            }],
            viewport: None,
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));

        view().flex_1().child(
            nsh_flow_view()
                .controller(Some(ControllerHandle::new(flow)))
                .disable_keyboard_a11y(disable_keyboard_a11y)
                .render_node(|node: &NodeRender| {
                    view()
                        .child(
                            nsh_flow_handle()
                                .node(node.id.clone())
                                .kind(HandleType::Target)
                                .position(HandleSide::Left)
                                .id(Some("in".to_owned())),
                        )
                        .child(text(node.label.clone()))
                        .child(
                            nsh_flow_handle()
                                .node(node.id.clone())
                                .kind(HandleType::Source)
                                .position(HandleSide::Right)
                                .id(Some("out".to_owned())),
                        )
                }),
        )
    }

    #[component]
    fn TabHandleHost() -> impl IntoElement {
        handle_order_view(|| false)
    }

    #[component]
    fn DisabledTabHandleHost() -> impl IntoElement {
        handle_order_view(|| true)
    }

    #[component]
    fn HandleA11yToggleHost() -> impl IntoElement {
        let disabled = signal(false);

        // A global shortcut flips the prop without moving focus off the
        // handle the way pressing another view would.
        on_key("F2", move |_keys: &str| {
            disabled.update(|on| *on = !*on);
        });

        view()
            .flex_1()
            .child(handle_order_view(move || disabled.get()))
    }

    #[test]
    fn tab_order_walks_a_node_its_handles_then_its_outgoing_edges() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<TabHandleHost>())?;
        app.wait_for("label:handle a source out")?;
        app.wait_for("label:edge e1")?;

        // The logical tree: the root, node a, its custom handles (target
        // then source, in content order), its outgoing edge stop, node b,
        // its handles, then the root again.
        let mut observed: Vec<Vec<String>> = Vec::new();
        for _ in 0..9 {
            observed.push(tab_stop_announcements(&mut app, "tab")?);
        }

        let expected: Vec<Vec<String>> = vec![
            Vec::new(),
            vec!["node a".to_owned()],
            Vec::new(),
            Vec::new(),
            vec!["edge e1".to_owned()],
            vec!["node b".to_owned()],
            Vec::new(),
            Vec::new(),
            Vec::new(),
        ];

        if observed != expected {
            return Err(format!(
                "the handle tab order was {observed:?}, expected {expected:?}"
            ));
        }

        Ok(())
    }

    #[test]
    fn a_focused_handle_rings_only_on_keyboard_focus() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<TabHandleHost>())?;
        app.wait_for("label:handle a source out")?;

        // Tab reaches the root, node a, then handle a target in.
        tab_stop_announcements(&mut app, "tab")?;
        tab_stop_announcements(&mut app, "tab")?;
        let spoken = tab_stop_announcements(&mut app, "tab")?;
        if !spoken.is_empty() {
            return Err(format!("a handle focus announced {spoken:?}"));
        }

        app.wait_for("id:handle-focus-ring")?;
        let ring = app
            .screen()
            .view_style("id:handle-focus-ring")?
            .ok_or_else(|| "the focused handle has no ring view".to_owned())?;
        if ring
            .border_widths
            .iter()
            .any(|width| (width.0 - 3.0).abs() > 0.01)
        {
            return Err(format!(
                "the keyboard-focused handle ring widths were {:?}",
                ring.border_widths
            ));
        }

        // A pointer press clears the focus back to the pane and unmounts
        // the ring.
        app.press_at("flow", point(px(700.0), px(500.0)))?;
        app.wait_for_gone("id:handle-focus-ring", Duration::from_secs(2))?;

        // Pressing a handle with the pointer mounts no ring, and leaves no
        // pointer intent behind: a later keyboard focus on the handle still
        // shows the ring.
        app.press("label:handle a source out")?;
        if app.screen().view_style("id:handle-focus-ring")?.is_some() {
            return Err("a pointer press mounted a handle focus ring".to_owned());
        }
        tab_stop_announcements(&mut app, "tab")?; // root
        tab_stop_announcements(&mut app, "tab")?; // node a
        tab_stop_announcements(&mut app, "tab")?; // handle a target in
        app.wait_for("id:handle-focus-ring")?;

        Ok(())
    }

    #[test]
    fn disable_keyboard_a11y_removes_the_handle_tab_stops_too() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<DisabledTabHandleHost>())?;
        app.wait_for("label:handle a source out")?;

        for _ in 0..5 {
            let spoken = tab_stop_announcements(&mut app, "tab")?;
            if !spoken.is_empty() {
                return Err(format!("a stop survived disable_keyboard_a11y: {spoken:?}"));
            }
            if app.screen().view_style("id:handle-focus-ring")?.is_some() {
                return Err("a handle stayed a focus stop with keyboard a11y off".to_owned());
            }
            if app.screen().view_style("id:node-focus-ring")?.is_some() {
                return Err("a node stayed a focus stop with keyboard a11y off".to_owned());
            }
        }

        Ok(())
    }

    #[test]
    fn disabling_keyboard_a11y_hides_a_focused_handle_ring() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<HandleA11yToggleHost>())?;
        app.wait_for("label:handle a source out")?;

        // The root, node a, then handle a target in.
        tab_stop_announcements(&mut app, "tab")?;
        tab_stop_announcements(&mut app, "tab")?;
        tab_stop_announcements(&mut app, "tab")?;
        app.wait_for("id:handle-focus-ring")?;

        // The shortcut flips the prop without moving focus: the ring hides
        // while the handle still holds the keyboard focus, and appears again
        // when the prop returns (so the handle really kept the focus).
        app.press_key("F2")?;
        app.wait_for_gone("id:handle-focus-ring", Duration::from_secs(2))?;
        app.press_key("F2")?;
        app.wait_for("id:handle-focus-ring")?;

        Ok(())
    }

    /// The canvas used by the container and culled-edge Tab-order tests:
    /// a parent container `g`, its child `c1`, and a plain node `p`.
    #[component]
    fn TabContainerHost() -> impl IntoElement {
        let mut group = subflow_node("g", 100.0, 60.0, None);
        group.width = Some(300.0);
        group.height = Some(200.0);
        let child = subflow_node("c1", 20.0, 20.0, Some("g"));
        let plain = subflow_node("p", 450.0, 60.0, None);

        view().flex_1().child(
            nsh_flow_view()
                .nodes(vec![group, child, plain])
                .render_node(|node: &NodeRender| text(node.label.clone())),
        )
    }

    #[test]
    fn tab_order_covers_a_container_and_its_child() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<TabContainerHost>())?;
        app.wait_for("label:node g")?;
        app.wait_for("label:node c1")?;
        app.wait_for("label:node p")?;

        let mut observed: Vec<Vec<String>> = Vec::new();
        for _ in 0..5 {
            observed.push(tab_stop_announcements(&mut app, "tab")?);
        }

        // The headless simulator mirrors painted children for Tab: the
        // container band paints below the node band, so g comes first, and
        // within the node band the child's parent-derived z-index lifts c1
        // above the plain node p. Logical-tree platforms walk the regular
        // band first instead (c1, p, then g); the headless harness cannot
        // observe that layer order.
        let expected: Vec<Vec<String>> = vec![
            Vec::new(),
            vec!["node g".to_owned()],
            vec!["node p".to_owned()],
            vec!["node c1".to_owned()],
            Vec::new(),
        ];

        if observed != expected {
            return Err(format!(
                "the container tab order was {observed:?}, expected {expected:?}"
            ));
        }

        Ok(())
    }

    /// A culled source node (`far`, left of the viewport) joined to a
    /// visible target (`near`): the edge crosses the viewport with its
    /// midpoint on screen and keeps a fallback focus stop after the
    /// regular-node band. A mounted readout proves `far` never mounted.
    #[component]
    fn TabCulledFallbackHost() -> impl IntoElement {
        let mut far = NodeRender::new("far", -300.0, 100.0, "Far");
        far.width = Some(150.0);
        far.height = Some(56.0);
        let mut near = NodeRender::new("near", 300.0, 100.0, "Near");
        near.width = Some(150.0);
        near.height = Some(56.0);
        let mounted = signal("mounted -".to_owned());

        view().flex_1().child(
            nsh_flow_view()
                .nodes(vec![far, near])
                .edges(vec![EdgeRender {
                    id: "e1".into(),
                    source: "far".into(),
                    target: "near".into(),
                    ..EdgeRender::default()
                }])
                .only_render_visible_elements(true)
                .render_node(move |node: &NodeRender| {
                    let id = node.id.clone();
                    view()
                        .on_layout(move |_bounds: &Bounds<Points>| {
                            mounted.update(|text| {
                                if !text.split(',').any(|part| part == id) {
                                    if !text.is_empty() {
                                        text.push(',');
                                    }
                                    text.push_str(&id);
                                }
                            });
                        })
                        .child(text(node.label.clone()))
                })
                .child(
                    view()
                        .absolute()
                        .left(px(0.0))
                        .top(px(0.0))
                        .pointer_events(PointerEvents::None)
                        .child(text(move || mounted.get()).test_id("culled-mounted")),
                ),
        )
    }

    #[test]
    fn a_culled_sources_edge_keeps_a_fallback_focus_stop_after_the_nodes() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<TabCulledFallbackHost>())?;
        app.wait_for("label:node near")?;

        let mounted = app
            .screen()
            .texts()
            .into_iter()
            .find(|text| text.starts_with("mounted "))
            .ok_or_else(|| "the mounted readout must be on screen".to_owned())?
            .to_owned();
        if mounted.contains("far") {
            return Err(format!("the far source node mounted: {mounted}"));
        }
        if !mounted.contains("near") {
            return Err(format!("the near target node did not mount: {mounted}"));
        }
        app.wait_for("label:edge e1")?;

        let mut observed: Vec<Vec<String>> = Vec::new();
        for _ in 0..4 {
            observed.push(tab_stop_announcements(&mut app, "tab")?);
        }

        let expected: Vec<Vec<String>> = vec![
            Vec::new(),
            vec!["node near".to_owned()],
            vec!["edge e1".to_owned()],
            Vec::new(),
        ];

        if observed != expected {
            return Err(format!(
                "the culled fallback tab order was {observed:?}, expected {expected:?}"
            ));
        }

        Ok(())
    }

    #[test]
    fn the_root_focus_ring_mounts_last_and_hidden_from_assistive_tech() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;
        app.wait_for("id:flow-root-ring")?;

        let screen = app.screen();
        let ring_id = screen.id("id:flow-root-ring")?;
        let anchor_id = screen.id("id:anchor")?;
        let nodes = screen.layout_nodes();
        let ring_at = nodes
            .iter()
            .position(|node| node.id == ring_id)
            .ok_or_else(|| "the root ring has no layout node".to_owned())?;
        let anchor_at = nodes
            .iter()
            .position(|node| node.id == anchor_id)
            .ok_or_else(|| "the app child has no layout node".to_owned())?;

        if anchor_at >= ring_at {
            return Err("the root ring mounts before the app children".to_owned());
        }
        if ring_at + 1 != nodes.len() {
            return Err(format!(
                "the root ring is not the last view in tree order ({} of {})",
                ring_at + 1,
                nodes.len()
            ));
        }
        if screen.accessibility(Some("id:flow-root-ring"))?.is_some() {
            return Err("the root ring leaked into the accessibility tree".to_owned());
        }

        Ok(())
    }

    #[component]
    fn NegativeZNodeHost() -> impl IntoElement {
        let mut node = NodeRender::new("a", 40.0, 60.0, "A");
        node.width = Some(150.0);
        node.height = Some(56.0);
        node.z_index = Some(-5);

        view().flex_1().child(
            nsh_flow_view()
                .nodes(vec![node])
                .render_node(|node: &NodeRender| text(node.label.clone())),
        )
    }

    #[test]
    fn a_negative_z_node_mounts_the_shared_focus_ring() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<NegativeZNodeHost>())?;
        app.wait_for("label:node a")?;

        // Tab reaches the root, then node a.
        tab_stop_announcements(&mut app, "tab")?;
        let spoken = tab_stop_announcements(&mut app, "tab")?;
        if spoken != ["node a"] {
            return Err(format!("Tab reached {spoken:?} instead of node a"));
        }
        app.wait_for("id:node-focus-ring")?;
        let ring = app
            .screen()
            .view_style("id:node-focus-ring")?
            .ok_or_else(|| "the focused negative-z node has no ring".to_owned())?;
        if ring
            .border_widths
            .iter()
            .any(|width| (width.0 - 3.0).abs() > 0.01)
        {
            return Err(format!(
                "the negative-z node ring widths were {:?}",
                ring.border_widths
            ));
        }

        Ok(())
    }

    /// The canvas with a minimap child, to prove the minimap's press area is
    /// neither a Tab stop nor a second accessible surface.
    #[component]
    fn MiniMapTabHost() -> impl IntoElement {
        let flow = selection_controller();

        view().flex_1().child(
            nsh_flow_view()
                .controller(Some(ControllerHandle::new(flow)))
                .render_node(|node: &NodeRender| text(node.label.clone()))
                .child(nsh_flow_mini_map().width(140.0).height(90.0)),
        )
    }

    #[test]
    fn the_minimap_press_area_is_no_tab_stop_or_accessible_surface() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<MiniMapTabHost>())?;
        app.wait_for("label:node a")?;
        app.wait_for("id:minimap-press")?;

        if app
            .screen()
            .accessibility(Some("id:minimap-press"))?
            .is_some()
        {
            return Err("the minimap press area stayed in the accessibility tree".to_owned());
        }

        let mut observed: Vec<Vec<String>> = Vec::new();
        for _ in 0..8 {
            observed.push(tab_stop_announcements(&mut app, "tab")?);
        }

        let expected: Vec<Vec<String>> = vec![
            Vec::new(),
            vec!["node a".to_owned()],
            vec!["edge e1".to_owned()],
            vec!["node b".to_owned()],
            vec!["edge e2".to_owned()],
            vec!["node c".to_owned()],
            Vec::new(),
            vec!["node a".to_owned()],
        ];

        if observed != expected {
            return Err(format!("the minimap changed the tab order: {observed:?}"));
        }

        Ok(())
    }

    #[test]
    fn selected_edge_reconnect_dots_stay_out_of_the_tab_order() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;

        // e1 runs from a's right midpoint (190,88) to b's left (300,88):
        // pressing the line selects it and focuses its stop silently.
        app.press_at("flow", point(px(245.0), px(88.0)))?;
        app.wait_for("sel - / e1")?;
        app.wait_until(
            "the reconnect dots to mount",
            Duration::from_secs(2),
            |screen| reconnect_dot_present(screen, "e1", "target"),
        )?;

        // From e1 forward: node b, e2, node c, root, node a, e1. The
        // reconnect dots in the regular-node island are skipped; they are
        // not Tab stops.
        let mut observed: Vec<Vec<String>> = Vec::new();
        for _ in 0..6 {
            observed.push(tab_stop_announcements(&mut app, "tab")?);
        }

        let expected: Vec<Vec<String>> = vec![
            vec!["node b".to_owned()],
            vec!["edge e2".to_owned()],
            vec!["node c".to_owned()],
            Vec::new(),
            vec!["node a".to_owned()],
            vec!["edge e1".to_owned()],
        ];

        if observed != expected {
            return Err(format!(
                "the reconnect dots changed the tab order: {observed:?}"
            ));
        }

        Ok(())
    }

    #[test]
    fn a_pointer_press_paints_no_edge_focus_ring_and_keyboard_focus_does() -> Result<(), String> {
        use std::collections::HashMap;
        use std::sync::{Arc, Mutex};

        use nsh_core::MountItem;
        use nsh_core::canvas::{CanvasOp, Drawing, Num};

        let captured: Arc<Mutex<HashMap<nsh_core::NodeId, Arc<Drawing>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let collect = Arc::clone(&captured);
        let mut app = start_selection(Root::of::<SelectionHost>())?;
        app.observe(move |_step, batch| {
            let mut drawings = collect.lock().expect("drawing observer lock");
            for item in &batch.items {
                if let MountItem::Canvas { id, drawing } = item {
                    drawings.insert(*id, Arc::clone(drawing));
                }
            }
        });

        let has_stroke = |drawing: &Drawing| {
            drawing
                .ops
                .iter()
                .any(|op| matches!(op, CanvasOp::Stroke(_)))
        };
        let edge_line_width = |drawings: &HashMap<nsh_core::NodeId, Arc<Drawing>>| -> Option<f32> {
            drawings
                .values()
                .filter(|drawing| has_stroke(drawing))
                .map(|drawing| {
                    drawing
                        .ops
                        .iter()
                        .filter_map(|op| match op {
                            CanvasOp::LineWidth(Num::Const(width)) => Some(*width),
                            _ => None,
                        })
                        .fold(0.0_f32, f32::max)
                })
                .reduce(f32::max)
        };

        // A pointer press selects e1 and focuses its stop silently: no
        // focus ring stroke (the bright selected stroke stays 1 point).
        captured.lock().expect("drawing observer lock").clear();
        app.press_at("flow", point(px(245.0), px(88.0)))?;
        app.wait_for("sel - / e1")?;
        app.wait_until(
            "the edge canvas to repaint after the press",
            Duration::from_secs(2),
            |_| edge_line_width(&captured.lock().expect("drawing observer lock")).is_some(),
        )?;
        let pointer_width = edge_line_width(&captured.lock().expect("drawing observer lock"))
            .ok_or_else(|| "no edge canvas after the press".to_owned())?;
        if pointer_width >= 2.5 {
            return Err(format!(
                "a pointer press painted a {pointer_width}-point edge focus ring"
            ));
        }

        // Move focus to the pane (the root), then Tab to the edge with the
        // keyboard: its ring re-strokes the path 2 points wider than the
        // 1-point edge.
        app.press_at("flow", point(px(700.0), px(500.0)))?;
        app.wait_for("sel - / -")?;
        captured.lock().expect("drawing observer lock").clear();

        let first = tab_stop_announcements(&mut app, "tab")?;
        if first != ["node a"] {
            return Err(format!("keyboard Tab reached {first:?} instead of node a"));
        }
        let spoken = tab_stop_announcements(&mut app, "tab")?;
        if spoken != ["edge e1"] {
            return Err(format!("keyboard Tab reached {spoken:?} instead of e1"));
        }
        app.wait_until(
            "the focused edge focus ring to paint",
            Duration::from_secs(2),
            |_| {
                edge_line_width(&captured.lock().expect("drawing observer lock"))
                    .is_some_and(|width| width >= 2.5)
            },
        )?;

        Ok(())
    }

    /// A host whose canvas sits inside a disabled ancestor.
    #[component]
    fn DisabledAncestorHost() -> impl IntoElement {
        let flow = selection_controller();
        let nodes_view = signal(flow.with(Controller::get_nodes));
        let edges_view = signal(flow.with(Controller::get_edges));

        let _stops = watch_selection(&flow, nodes_view, edges_view);

        view()
            .flex_1()
            .bg(move || theme().background)
            .child(text(move || selection_positions(&nodes_view.get())))
            .child(text(move || {
                selected_ids_of(&nodes_view.get(), &edges_view.get())
            }))
            .child(
                view().flex_1().disabled(true).child(
                    nsh_flow_view()
                        .controller(Some(ControllerHandle::new(flow)))
                        .render_node(|node: &NodeRender| text(node.label.clone())),
                ),
            )
    }

    #[test]
    fn a_disabled_ancestor_removes_every_flow_tab_stop_but_a_pointer_press_still_selects()
    -> Result<(), String> {
        let mut app = start_desktop(Root::of::<DisabledAncestorHost>())?;
        app.wait_for("a 40,60; b 300,60; c 40,240")?;
        app.wait_for("sel - / -")?;

        // Disabled propagates from the ancestor: no flow stop is enabled,
        // the root included.
        for selector in ["id:flow", "label:node a", "label:edge e1"] {
            if app.screen().enabled(selector)? {
                return Err(format!(
                    "{selector} stayed enabled under a disabled ancestor"
                ));
            }
        }

        // The nodes and edges stay in the accessibility tree.
        for selector in ["role:region", "label:node a", "label:edge e1"] {
            if app.screen().accessibility(Some(selector))?.is_none() {
                return Err(format!("{selector} left the accessibility tree"));
            }
        }

        // And a pointer press still selects.
        app.press("label:node a")?;
        app.wait_for("sel a / -")?;

        // Tab lands nowhere: every press of the whole seven-stop cycle
        // announces nothing, and Space has no focused stop to toggle or to
        // clear the selection with (a node stop would toggle node a off,
        // the root would clear it).
        for _ in 0..7 {
            let spoken = tab_stop_announcements(&mut app, "tab")?;
            if !spoken.is_empty() {
                return Err(format!(
                    "tab announced {spoken:?} under a disabled ancestor"
                ));
            }
        }

        // Space found no enabled stop: the readout still shows node a (the
        // press is synchronous, so there is no frame to wait out).
        app.press_key("space")?;
        app.wait_for("sel a / -")?;

        Ok(())
    }

    /// A host with keyboard accessibility off and a button inside node a's
    /// custom content.
    #[component]
    fn InnerControlHost() -> impl IntoElement {
        let flow = selection_controller();
        let nodes_view = signal(flow.with(Controller::get_nodes));
        let edges_view = signal(flow.with(Controller::get_edges));
        let hits = signal(0_u32);

        let _stops = watch_selection(&flow, nodes_view, edges_view);

        view()
            .flex_1()
            .bg(move || theme().background)
            .child(text(move || selection_positions(&nodes_view.get())))
            .child(text(move || {
                selected_ids_of(&nodes_view.get(), &edges_view.get())
            }))
            .child(text(move || format!("inner {}", hits.get())))
            .child(
                nsh_flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .disable_keyboard_a11y(true)
                    .render_node(move |node: &NodeRender| {
                        if node.id == "a" {
                            button()
                                .test_id("inner-button")
                                .on_press(move || hits.update(|count| *count += 1))
                                .child(text("Inner action"))
                                .into_element()
                        } else {
                            text(node.label.clone()).into_element()
                        }
                    }),
            )
    }

    #[test]
    fn disable_keyboard_a11y_keeps_a_control_inside_a_node_tab_reachable() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<InnerControlHost>())?;
        app.wait_for("inner 0")?;
        app.wait_for("sel - / -")?;

        // The app's own button stays enabled and in reach: keyboard
        // accessibility gates the flow's stops per stop, so turning it off
        // does not disable the subtree the way a disabled ancestor would.
        if !app.screen().enabled("id:inner-button")? {
            return Err("the inner button was disabled by disable_keyboard_a11y".to_owned());
        }

        if app.screen().accessibility(Some("label:node a"))?.is_none() {
            return Err("node a left the accessibility tree".to_owned());
        }

        // The only stops left are the silent root and the button, in a
        // two-stop cycle: Space on the root hits nothing, Space on the
        // button counts. A node or edge stop would take a Space instead
        // and change the selection, which never moves.
        for expected in ["inner 0", "inner 1", "inner 1", "inner 2"] {
            app.press_key("tab")?;
            app.press_key("space")?;
            app.wait_for(expected)?;
            app.wait_for("sel - / -")?;
        }

        Ok(())
    }

    /// Subscribes the host's node and edge readouts to the controller, and
    /// keeps the listeners alive for the host's lifetime.
    fn watch_selection(
        flow: &Instance<Controller>,
        nodes_view: Signal<Vec<ControllerNode>>,
        edges_view: Signal<Vec<ControllerEdge>>,
    ) -> Stored<Vec<Stop>> {
        let stops = stored(Vec::<Stop>::new());

        let node_stop = flow.with(|controller| {
            controller.on_nodes_change_native(move |nodes| nodes_view.set(nodes.to_vec()))
        });
        let edge_stop = flow.with(|controller| {
            controller.on_edges_change_native(move |edges| edges_view.set(edges.to_vec()))
        });

        stops.with(|stops| {
            stops.push(node_stop);
            stops.push(edge_stop);
        });

        stops
    }

    fn selection_host_inner(
        flow: Instance<Controller>,
        options: SelectionHostOptions,
    ) -> impl IntoElement {
        let nodes_view = signal(flow.with(Controller::get_nodes));
        let edges_view = signal(flow.with(Controller::get_edges));
        let changes_text = signal("changes 0".to_owned());
        let deleted_text = signal("deleted -".to_owned());
        let zoom_text = signal("zoom 1.00".to_owned());
        let pan_text = signal("pan 0,0".to_owned());
        let starts_text = signal("starts 0".to_owned());
        let ends_text = signal("ends 0".to_owned());

        // The stops live with the owner, so the binding only records intent.
        let _stops = watch_selection(&flow, nodes_view, edges_view);

        let mode = options.mode;

        let mut canvas = nsh_flow_view()
            .controller(Some(ControllerHandle::new(flow)))
            // These hosts assert box geometry; auto-pan has its own
            // tests, and panning during a full-canvas box would change
            // which nodes the box covers.
            .auto_pan_on_selection(options.auto_pan)
            .selection_on_drag(options.drag)
            .elements_selectable(options.selectable)
            .delete_key_code(
                options
                    .delete_keys
                    .clone()
                    .or_else(|| options.delete_key.then(|| KeySpec::single("Backspace"))),
            )
            .multi_selection_key_code(options.multi_key.clone().map(KeySpec::from))
            .zoom_activation_key_code(options.zoom_key.clone().map(KeySpec::from))
            .pan_activation_key_code(options.pan_key.clone().map(KeySpec::from))
            .pan_on_scroll(options.pan_key.is_some())
            .zoom_on_scroll(options.pan_key.is_none())
            .aria_label_config(options.aria.clone())
            .disable_keyboard_a11y(!options.a11y)
            .interactive(options.interactive)
            .before_delete(options.guard)
            .render_node(|node: &NodeRender| text(node.label.clone()))
            .on_selection_change(move |_event: &SelectionEvent| {
                changes_text.update(|text| {
                    let count = text
                        .strip_prefix("changes ")
                        .and_then(|count| count.parse::<u32>().ok())
                        .unwrap_or(0);
                    *text = format!("changes {}", count + 1);
                });
            })
            .on_move_start(move |_event: &MoveEvent| {
                starts_text.update(|text| *text = count_up(text, "starts"));
            })
            .on_move_end(move |_event: &MoveEvent| {
                ends_text.update(|text| *text = count_up(text, "ends"));
            })
            .on_viewport_change(move |viewport: &Viewport| {
                zoom_text.set(format!("zoom {:.2}", viewport.zoom));
                pan_text.set(format!("pan {:.0},{:.0}", viewport.x, viewport.y));
            })
            .on_delete(move |event: &DeleteEvent| {
                let mut ids: Vec<&str> = event.nodes.iter().map(|node| node.id.as_str()).collect();
                ids.extend(event.edges.iter().map(|edge| edge.id.as_str()));
                deleted_text.set(format!("deleted {}", ids.join(",")));
            });

        // An unset mode omits the prop entirely, so the canvas's own
        // default selection mode applies.
        if let Some(mode) = mode {
            canvas = canvas.selection_mode(mode);
        }

        view()
            .flex_1()
            .bg(move || theme().background)
            .child(
                text(move || selection_positions(&nodes_view.get()))
                    .text_color(move || theme().foreground),
            )
            .child(
                text(move || selection_edges(&edges_view.get()))
                    .text_color(move || theme().foreground),
            )
            .child(
                text(move || selected_ids_of(&nodes_view.get(), &edges_view.get()))
                    .text_color(move || theme().foreground),
            )
            .child(text(move || changes_text.get()).text_color(move || theme().foreground))
            .child(text(move || deleted_text.get()).text_color(move || theme().foreground))
            .child(text(move || zoom_text.get()).text_color(move || theme().foreground))
            .child(text(move || pan_text.get()).text_color(move || theme().foreground))
            .child(text(move || starts_text.get()).text_color(move || theme().foreground))
            .child(text(move || ends_text.get()).text_color(move || theme().foreground))
            .child(
                // A drag target at the canvas's top-left corner, so a box
                // can start where a test needs it.
                canvas.child(
                    view()
                        .absolute()
                        .left(px(0.0))
                        .top(px(0.0))
                        .size(px(2.0))
                        .test_id("anchor"),
                ),
            )
    }

    /// The next readout of a `"<label> <count>"` line.
    fn count_up(text: &str, label: &str) -> String {
        let count = text
            .strip_prefix(label)
            .and_then(|rest| rest.trim().parse::<u32>().ok())
            .unwrap_or(0);

        format!("{label} {}", count + 1)
    }

    fn start_selection(root: Root) -> Result<Headless, String> {
        let mut app = start_desktop(root)?;
        app.wait_for("a 40,60; b 300,60; c 40,240")?;
        app.wait_for("e1, e2")?;
        app.wait_for("sel - / -")?;

        Ok(app)
    }

    #[test]
    fn pressing_a_node_selects_it_replacing_the_selection() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;

        app.press("label:node b")?;
        app.wait_for("a 40,60; b* 300,60; c 40,240")?;
        app.wait_for("sel b / -")?;

        app.press("label:node a")?;
        app.wait_for("sel a / -")?;
        app.wait_for("a* 40,60; b 300,60; c 40,240")?;

        Ok(())
    }

    #[test]
    fn a_multi_modifier_press_toggles_membership() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;

        app.press("label:node a")?;
        app.wait_for("sel a / -")?;

        app.hold_keys("Control", true)?;
        app.press("label:node b")?;
        app.wait_for("sel a,b / -")?;
        app.wait_for("a* 40,60; b* 300,60; c 40,240")?;

        app.press("label:node b")?;
        app.wait_for("sel a / -")?;
        app.hold_keys("Control", false)?;

        Ok(())
    }

    #[test]
    fn pressing_the_pane_clears_the_selection() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;

        app.press("label:node a")?;
        app.wait_for("sel a / -")?;

        app.press_at("flow", point(px(700.0), px(500.0)))?;
        app.wait_for("sel - / -")?;

        Ok(())
    }

    #[test]
    fn pressing_an_edge_selects_it_and_clears_the_nodes() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;

        app.press("label:node a")?;
        app.wait_for("sel a / -")?;

        // e1 runs from a's right midpoint (190,88) to b's left (300,88).
        app.press_at("flow", point(px(245.0), px(88.0)))?;
        app.wait_for("sel - / e1")?;
        app.wait_for("e1*, e2")?;
        app.wait_for("a 40,60; b 300,60; c 40,240")?;

        Ok(())
    }

    #[test]
    fn pressing_an_edge_line_focuses_its_stop_so_tab_continues_from_it() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;

        // e1 runs from a's right midpoint (190,88) to b's left (300,88).
        app.press_at("flow", point(px(245.0), px(88.0)))?;
        app.wait_for("sel - / e1")?;

        // A press on the line focuses e1's focus stop: Tab goes on to the
        // next stop in tree order (node b), not back to the first node of
        // the canvas.
        let next = tab_stop_announcements(&mut app, "tab")?;
        if next != vec!["node b".to_owned()] {
            return Err(format!("after pressing edge e1, Tab reached {next:?}"));
        }

        Ok(())
    }

    #[test]
    fn an_edge_press_beyond_the_default_width_misses_it() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;

        app.press("label:node a")?;
        app.wait_for("sel a / -")?;

        // e1 runs along y=88. Fifteen points off the route is beyond the
        // default 10-point interaction width: the press lands on empty
        // pane and clears instead of selecting e1.
        app.press_at("flow", point(px(245.0), px(103.0)))?;
        app.wait_for("sel - / -")?;

        // Five points off the route is inside it: e1 selects.
        app.press_at("flow", point(px(245.0), px(93.0)))?;
        app.wait_for("sel - / e1")?;

        Ok(())
    }

    #[test]
    fn a_partial_box_selects_every_node_it_overlaps() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;

        // A box (0,0)-(150,100) clips node a only.
        app.drag(
            "anchor",
            point(px(150.0), px(100.0)),
            DragOptions::default(),
        )?;
        app.wait_for("sel a / -")?;
        app.wait_for("a* 40,60; b 300,60; c 40,240")?;

        app.wait(Duration::from_millis(400))?;
        app.press_at("flow", point(px(700.0), px(500.0)))?;
        app.wait_for("sel - / -")?;

        // A box (0,0)-(500,300) touches every node.
        app.drag(
            "anchor",
            point(px(500.0), px(300.0)),
            DragOptions::default(),
        )?;
        app.wait_for("sel a,b,c / -")?;

        Ok(())
    }

    #[test]
    fn a_default_box_selects_a_node_it_only_clips() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionDefaultHost>())?;

        // The host omits the selection mode, so this clipping box
        // (0,0)-(150,100) selects node a only under the default mode.
        app.drag(
            "anchor",
            point(px(150.0), px(100.0)),
            DragOptions::default(),
        )?;
        app.wait_for("sel a / -")?;
        app.wait_for("a* 40,60; b 300,60; c 40,240")?;

        Ok(())
    }

    #[test]
    fn a_full_box_selects_only_contained_nodes() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SelectionFullHost>())?;
        app.wait_for("sel - / -")?;

        // The same clipping box contains no node whole.
        app.drag(
            "anchor",
            point(px(150.0), px(100.0)),
            DragOptions::default(),
        )?;
        app.wait_for("sel - / -")?;

        // (0,0)-(500,300) contains all three.
        app.drag(
            "anchor",
            point(px(500.0), px(300.0)),
            DragOptions::default(),
        )?;
        app.wait_for("sel a,b,c / -")?;

        Ok(())
    }

    #[test]
    fn a_multi_modifier_box_adds_to_the_selection() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;

        app.press("label:node b")?;
        app.wait_for("sel b / -")?;

        // Ctrl held at the press: the box adds to the selection.
        app.hold_keys("ctrl", true)?;
        app.drag(
            "anchor",
            point(px(150.0), px(100.0)),
            DragOptions::default(),
        )?;
        app.wait_for("sel a,b / -")?;
        app.hold_keys("ctrl", false)?;

        Ok(())
    }

    #[test]
    fn a_multi_modifier_edge_press_toggles_it() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;

        app.press_at("flow", point(px(245.0), px(88.0)))?;
        app.wait_for("sel - / e1")?;

        app.hold_keys("ctrl", true)?;
        app.press_at("flow", point(px(245.0), px(88.0)))?;
        app.wait_for("sel - / -")?;
        app.hold_keys("ctrl", false)?;

        Ok(())
    }

    #[test]
    fn no_delete_key_configured_leaves_the_selection() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SelectionNoKeyHost>())?;
        app.wait_for("sel - / -")?;

        app.press("label:node a")?;
        app.wait_for("sel a / -")?;
        app.press_key("Backspace")?;
        app.wait_for("sel a / -")?;
        app.wait_for("deleted -")?;

        Ok(())
    }

    #[test]
    fn elements_selectable_false_gates_boxes_and_delete() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SelectionOffHost>())?;
        app.wait_for("sel - / -")?;

        app.drag(
            "anchor",
            point(px(500.0), px(300.0)),
            DragOptions::default(),
        )?;
        app.wait_for("sel - / -")?;

        // A press cannot select, so the delete key has nothing to remove.
        app.press("label:node b")?;
        app.press_key("Backspace")?;
        app.wait_for("a 40,60; b 300,60; c 40,240")?;

        Ok(())
    }

    #[test]
    fn the_selection_key_draws_a_box_without_selection_on_drag() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionKeyHost>())?;

        // Shift held at the press: the drag is a box, not a pan.
        app.hold_keys("shift", true)?;
        app.drag(
            "anchor",
            point(px(500.0), px(300.0)),
            DragOptions::default(),
        )?;
        app.hold_keys("shift", false)?;
        app.wait_for("sel a,b,c / -")?;

        // Without Shift the same drag pans and selects nothing.
        let mut panning = start_selection(Root::of::<SelectionKeyHost>())?;
        panning.drag(
            "anchor",
            point(px(500.0), px(300.0)),
            DragOptions::default(),
        )?;
        panning.wait_for("sel - / -")?;

        Ok(())
    }

    #[test]
    fn an_edge_focus_stop_toggles_the_edge_with_activation() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;

        app.press("label:edge e1")?;
        app.wait_for("sel - / e1")?;

        // The stop took the focus; Space is its activation, which toggles.
        app.press_key("space")?;
        app.wait_for("sel - / -")?;

        Ok(())
    }

    #[test]
    fn the_multi_selection_key_is_configurable() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionMultiKeyHost>())?;

        app.press("label:node a")?;
        app.wait_for("sel a / -")?;

        app.hold_keys("shift", true)?;
        app.press("label:node b")?;
        app.wait_for("sel a,b / -")?;
        app.hold_keys("shift", false)?;

        Ok(())
    }

    #[test]
    fn a_zoom_activation_key_gates_the_wheel() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SelectionZoomKeyHost>())?;
        app.wait_for("zoom 1.00")?;

        // No Shift: the wheel is ignored.
        app.wheel("flow", point(px(0.0), px(-16.0)))?;
        app.wait_for("zoom 1.00")?;

        app.hold_keys("shift", true)?;
        app.wheel("flow", point(px(0.0), px(-16.0)))?;
        app.wait_for("zoom 1.02")?;
        app.hold_keys("shift", false)?;

        Ok(())
    }

    #[test]
    fn aria_label_config_overrides_the_accessible_names() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SelectionAriaHost>())?;
        app.wait_for("sel - / -")?;

        let region = app
            .screen()
            .accessibility(Some("role:region"))?
            .expect("the canvas landmark is on screen");
        if region.label.as_deref() != Some("Zone de flux") {
            return Err(format!("the landmark label was {:?}", region.label));
        }

        let node = app
            .screen()
            .accessibility(Some("label:Étape a"))?
            .expect("the renamed node a is on screen");
        if node.name != "Étape a" {
            return Err(format!("the node name was {:?}", node.name));
        }

        Ok(())
    }

    #[test]
    fn disable_keyboard_a11y_keeps_pointer_selection_without_keyboard_focus() -> Result<(), String>
    {
        let mut app = start_desktop(Root::of::<SelectionNoA11yHost>())?;
        app.wait_for("sel - / -")?;

        app.press("label:node a")?;
        app.wait_for("sel a / -")?;

        // No focus stop, so the arrow key moves nothing and Space changes
        // nothing.
        app.press_key("ArrowRight")?;
        app.press_key("space")?;
        app.wait_for("sel a / -")?;

        Ok(())
    }

    #[test]
    fn selection_changes_are_reported() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;
        app.wait_for("changes 0")?;

        app.press("label:node a")?;
        app.wait_for("changes 1")?;

        app.press("label:node b")?;
        app.wait_for("changes 2")?;

        Ok(())
    }

    #[test]
    fn the_delete_key_removes_the_selection_and_touching_edges() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;

        app.press("label:node a")?;
        app.wait_for("sel a / -")?;
        app.press_key("Backspace")?;

        app.wait_for("b 300,60; c 40,240")?;
        app.wait_for("e2")?;
        app.wait_for("deleted a,e1")?;

        Ok(())
    }

    /// The screen-reader announcements the app sent since the last
    /// [`Headless::clear_commands`].
    fn announcements(app: &Headless) -> Vec<String> {
        app.screen()
            .commands()
            .iter()
            .filter_map(|(_, command)| match command {
                Command::Announce(text) => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_pointer_press_announces_the_selection_and_not_the_focus() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;
        app.clear_commands();

        app.press("label:node a")?;
        app.wait_for("sel a / -")?;

        let spoken = announcements(&app);
        if spoken != ["1 node and no edges selected"] {
            return Err(format!("a pointer press announced {spoken:?}"));
        }

        // Pressing another node moves the keyboard focus silently too: the
        // previous node's blur must not take the pointer-focus record meant
        // for the incoming node and turn that focus into a keyboard focus.
        app.clear_commands();
        app.press("label:node b")?;
        app.wait_for("sel b / -")?;

        let spoken = announcements(&app);
        if spoken != ["1 node and no edges selected"] {
            return Err(format!(
                "a pointer press moving focus to another node announced {spoken:?}"
            ));
        }

        Ok(())
    }

    #[test]
    fn the_delete_key_announces_the_deletion_once() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;
        app.press("label:node a")?;
        app.wait_for("sel a / -")?;
        app.clear_commands();

        app.press_key("Backspace")?;
        app.wait_for("deleted a,e1")?;

        let spoken = announcements(&app);
        if spoken != ["1 node and 1 edge deleted"] {
            return Err(format!(
                "a deletion announced {spoken:?}, the clear must stay silent",
            ));
        }

        Ok(())
    }

    #[test]
    fn an_arrow_key_moves_the_selection_and_announces_it() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionHost>())?;
        app.press("label:node a")?;
        app.wait_for("sel a / -")?;
        app.clear_commands();

        app.press_key("up")?;

        app.wait_for("a* 40,55; b 300,60; c 40,240")?;
        let spoken = announcements(&app);
        if spoken != ["Moved selected node up. New position, x: 40, y: 55"] {
            return Err(format!("a move announced {spoken:?}"));
        }

        app.clear_commands();
        app.press_key("shift+right")?;

        app.wait_for("a* 60,55; b 300,60; c 40,240")?;
        let spoken = announcements(&app);
        if spoken != ["Moved selected node right. New position, x: 60, y: 55"] {
            return Err(format!("a shift move announced {spoken:?}"));
        }

        Ok(())
    }

    #[test]
    fn deleting_with_keyboard_a11y_off_still_removes_the_selection() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionNoA11yHost>())?;
        app.clear_commands();

        app.press("label:node a")?;
        app.wait_for("sel a / -")?;
        app.press_key("Backspace")?;
        app.wait_for("deleted a,e1")?;

        let spoken = announcements(&app);
        if !spoken.is_empty() {
            return Err(format!(
                "keyboard accessibility is off, yet the app announced {spoken:?}",
            ));
        }

        Ok(())
    }

    #[test]
    fn a_pan_activation_key_gates_the_wheel_pan() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SelectionPanKeyHost>())?;
        app.wait_for("pan 0,0")?;

        // No Shift: the wheel neither pans nor zooms.
        app.wheel("flow", point(px(0.0), px(-16.0)))?;
        app.wait_for("pan 0,0")?;

        app.hold_keys("shift", true)?;
        app.wheel("flow", point(px(0.0), px(-16.0)))?;
        app.wait_for("pan 0,16")?;
        app.hold_keys("shift", false)?;

        Ok(())
    }

    #[test]
    fn a_locked_canvas_ignores_presses_and_the_wheel() -> Result<(), String> {
        let mut app = start_selection(Root::of::<SelectionLockedHost>())?;

        // Node and edge presses are selection presses: both are gated.
        app.press("label:node a")?;
        app.wait_for("sel - / -")?;
        app.press("label:edge e1")?;
        app.wait_for("sel - / -")?;

        // So are the wheel and a background drag.
        app.wheel("flow", point(px(0.0), px(-16.0)))?;
        app.wait_for("zoom 1.00")?;
        app.wait_for("pan 0,0")?;

        app.drag("flow", point(px(-100.0), px(0.0)), DragOptions::default())?;
        app.wait_for("pan 0,0")?;
        app.wait_for("a 40,60; b 300,60; c 40,240")?;

        // No gesture opened, so no move or drag event pair was ever reported.
        app.wait_for("starts 0")?;
        app.wait_for("ends 0")?;

        Ok(())
    }

    #[test]
    fn a_before_delete_veto_blocks_the_deletion() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SelectionVetoHost>())?;
        app.wait_for("sel a / -")?;

        app.press("label:node a")?;
        app.press_key("Backspace")?;
        app.wait_for("deleted -")?;
        app.wait_for("a* 40,60")?;

        Ok(())
    }

    #[test]
    fn unlocking_a_canvas_mounted_locked_re_enables_the_background_box() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SelectionLockedToggleHost>())?;
        app.wait_for("sel - / -")?;

        // Locked at mount, the box never starts: the drag selects nothing.
        app.drag(
            "anchor",
            point(px(150.0), px(100.0)),
            DragOptions::default(),
        )?;
        app.wait_for("sel - / -")?;

        // Unlocking re-enables the gesture: the same drag now selects a.
        app.press("toggle-lock")?;
        app.drag(
            "anchor",
            point(px(150.0), px(100.0)),
            DragOptions::default(),
        )?;
        app.wait_for("sel a / -")?;

        Ok(())
    }

    #[test]
    fn elements_selectable_false_gates_selection() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SelectionOffHost>())?;
        app.wait_for("a 40,60; b 300,60; c 40,240")?;
        app.wait_for("sel - / -")?;

        app.press("label:node b")?;
        app.wait_for("sel - / -")?;
        app.wait_for("a 40,60; b 300,60; c 40,240")?;

        Ok(())
    }

    /// Formats an `on_selection_change` payload with its flags, so a test
    /// pins that every listed node and edge carries `selected: true`.
    fn selection_payload_text(event: &SelectionEvent) -> String {
        let nodes = if event.nodes.is_empty() {
            "-".to_owned()
        } else {
            event
                .nodes
                .iter()
                .map(|node| format!("{}:{}", node.id, node.selected))
                .collect::<Vec<_>>()
                .join(",")
        };

        let edges = if event.edges.is_empty() {
            "-".to_owned()
        } else {
            event
                .edges
                .iter()
                .map(|edge| format!("{}:{}", edge.id, edge.selected))
                .collect::<Vec<_>>()
                .join(",")
        };

        format!("payload n:{nodes} e:{edges}")
    }

    /// Whether the reconnect dot for `id` on `side` is on screen: the dots
    /// mount only for selected edges, so their presence is the view-side
    /// proof an edge selection landed.
    fn reconnect_dot_present(screen: &nsh_testing::Screen, id: &str, side: &str) -> bool {
        screen
            .accessibility(Some(&format!("label:reconnect {id} {side} default")))
            .is_ok_and(|node| node.is_some())
    }

    /// A controlled host with app-side buttons that rewrite selection while
    /// mounted, a `SelectionChange` payload readout, and a lock toggle for
    /// the box-restore test. It draws the fallback boxes (no `render_node`),
    /// so a selected edge resolves reconnect dots a test can see.
    #[component]
    fn SelectionPinHost() -> impl IntoElement {
        let flow = selection_controller();
        let interactive = signal(true);
        let nodes_view = signal(flow.with(Controller::get_nodes));
        let edges_view = signal(flow.with(Controller::get_edges));
        let payload_text = signal("payload -".to_owned());
        let selection_changes = signal(0_u32);
        let node_click_text = signal("node-click -".to_owned());
        let edge_click_text = signal("edge-click -".to_owned());

        let _stops = watch_selection(&flow, nodes_view, edges_view);

        let pin_b = flow.clone();
        let pin_c = flow.clone();
        let pin_e1 = flow.clone();
        let pin_e2 = flow.clone();
        let pin_off = flow.clone();

        view()
            .flex_1()
            .bg(move || theme().background)
            .child(
                view()
                    .flex_row()
                    .gap_2()
                    .child(
                        button()
                            .on_press(move || {
                                pin_b.with_mut(|controller| {
                                    controller.set_nodes(vec![
                                        selection_node("a", 40.0, 60.0, false),
                                        selection_node("b", 300.0, 60.0, true),
                                        selection_node("c", 40.0, 240.0, false),
                                    ]);
                                });
                            })
                            .child(text("pin-node-b")),
                    )
                    .child(
                        button()
                            .on_press(move || {
                                pin_c.with_mut(|controller| {
                                    controller.update_node(
                                        "c".to_owned(),
                                        ControllerNodePatch {
                                            selected: true.into(),
                                            ..ControllerNodePatch::default()
                                        },
                                    );
                                });
                            })
                            .child(text("pin-node-c")),
                    )
                    .child(
                        button()
                            .on_press(move || {
                                pin_e1.with_mut(|controller| {
                                    controller.update_edge(
                                        "e1".to_owned(),
                                        ControllerEdgePatch {
                                            selected: true.into(),
                                            ..ControllerEdgePatch::default()
                                        },
                                    );
                                });
                            })
                            .child(text("pin-edge-e1")),
                    )
                    .child(
                        button()
                            .on_press(move || {
                                pin_e2.with_mut(|controller| {
                                    controller.update_edge(
                                        "e2".to_owned(),
                                        ControllerEdgePatch {
                                            selected: true.into(),
                                            ..ControllerEdgePatch::default()
                                        },
                                    );
                                });
                            })
                            .child(text("pin-edge-e2")),
                    )
                    .child(
                        button()
                            .on_press(move || {
                                pin_off.with_mut(|controller| {
                                    for id in ["e1", "e2"] {
                                        controller.update_edge(
                                            id.to_owned(),
                                            ControllerEdgePatch {
                                                selected: false.into(),
                                                ..ControllerEdgePatch::default()
                                            },
                                        );
                                    }
                                });
                            })
                            .child(text("pin-edge-off")),
                    )
                    .child(
                        button()
                            .on_press(move || interactive.update(|open| *open = !*open))
                            .child(text("pin-lock")),
                    ),
            )
            .child(
                text(move || selection_positions(&nodes_view.get()))
                    .text_color(move || theme().foreground),
            )
            .child(
                text(move || selection_edges(&edges_view.get()))
                    .text_color(move || theme().foreground),
            )
            .child(
                text(move || selected_ids_of(&nodes_view.get(), &edges_view.get()))
                    .text_color(move || theme().foreground),
            )
            .child(text(move || payload_text.get()).text_color(move || theme().foreground))
            .child(
                text(move || format!("changes {}", selection_changes.get()))
                    .text_color(move || theme().foreground),
            )
            .child(text(move || node_click_text.get()).text_color(move || theme().foreground))
            .child(text(move || edge_click_text.get()).text_color(move || theme().foreground))
            .child(
                nsh_flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .selection_on_drag(true)
                    .selection_mode(SelectionMode::Partial)
                    .auto_pan_on_selection(false)
                    .interactive(move || interactive.get())
                    .on_selection_change(move |event: &SelectionEvent| {
                        payload_text.set(selection_payload_text(event));
                        selection_changes.update(|count| *count += 1);
                    })
                    .on_node_click(move |event: &NodePointerEvent| {
                        node_click_text.set(format!(
                            "node-click {}:{}",
                            event.node.id, event.node.selected
                        ));
                    })
                    .on_edge_click(move |event: &EdgePointerEvent| {
                        edge_click_text.set(format!(
                            "edge-click {}:{}",
                            event.edge.id, event.edge.selected
                        ));
                    })
                    // A drag target at the canvas's top-left corner, so a box
                    // can start where a test needs it.
                    .child(
                        view()
                            .absolute()
                            .left(px(0.0))
                            .top(px(0.0))
                            .size(px(2.0))
                            .test_id("anchor"),
                    ),
            )
    }

    /// An uncontrolled host with the stock controls and a props write: the
    /// controls' lock press must clear the selection, and a props write while
    /// it is locked must clear too.
    #[component]
    fn SelectionControlsUncontrolledHost() -> impl IntoElement {
        let nodes = signal(vec![
            NodeRender::new("a", 40.0, 60.0, "A"),
            NodeRender::new("b", 300.0, 60.0, "B"),
        ]);
        let changes = signal(0_u32);
        let write_b = nodes;

        view()
            .flex_1()
            .child(text(move || format!("changes {}", changes.get())))
            .child(text(move || {
                let nodes = nodes.get();
                let flag = |id: &str| nodes.iter().any(|node| node.id == id && node.selected);

                format!("props a:{} b:{}", flag("a"), flag("b"))
            }))
            .child(
                nsh_flow_view()
                    .nodes(move || nodes.get())
                    .on_selection_change(move |_event: &SelectionEvent| {
                        changes.update(|count| *count += 1);
                    })
                    .child(nsh_flow_controls()),
            )
            .child(
                button()
                    .on_press(move || {
                        write_b.update(|list| {
                            for node in list {
                                node.selected = node.id == "b";
                            }
                        });
                    })
                    .child(text("pin-node-b")),
            )
    }

    /// An uncontrolled host (no controller): the nodes and edges props are
    /// signals, and one button rewrites both after mount.
    #[component]
    fn SelectionUncontrolledPinHost() -> impl IntoElement {
        let nodes_sig = signal(vec![
            NodeRender::new("a", 40.0, 60.0, "A"),
            NodeRender::new("b", 300.0, 60.0, "B"),
            NodeRender::new("c", 40.0, 240.0, "C"),
        ]);
        let edges_sig = signal(vec![
            EdgeRender {
                id: "e1".into(),
                source: "a".into(),
                target: "b".into(),
                ..EdgeRender::default()
            },
            EdgeRender {
                id: "e2".into(),
                source: "b".into(),
                target: "c".into(),
                ..EdgeRender::default()
            },
        ]);
        let payload_text = signal("payload -".to_owned());
        let edge_click_text = signal("edge-click -".to_owned());

        let apply_nodes = nodes_sig;
        let apply_edges = edges_sig;

        view()
            .flex_1()
            .bg(move || theme().background)
            .child(
                button()
                    .on_press(move || {
                        let mut b = NodeRender::new("b", 300.0, 60.0, "B");
                        b.selected = true;

                        apply_nodes.set(vec![
                            NodeRender::new("a", 40.0, 60.0, "A"),
                            b,
                            NodeRender::new("c", 40.0, 240.0, "C"),
                        ]);

                        apply_edges.set(vec![
                            EdgeRender {
                                id: "e1".into(),
                                source: "a".into(),
                                target: "b".into(),
                                selected: true,
                                ..EdgeRender::default()
                            },
                            EdgeRender {
                                id: "e2".into(),
                                source: "b".into(),
                                target: "c".into(),
                                ..EdgeRender::default()
                            },
                        ]);
                    })
                    .child(text("pin-props")),
            )
            .child(
                text(move || {
                    let nodes = nodes_sig
                        .get()
                        .iter()
                        .map(|node| format!("{}:{}", node.id, node.selected))
                        .collect::<Vec<_>>()
                        .join(",");
                    let edges = edges_sig
                        .get()
                        .iter()
                        .map(|edge| format!("{}:{}", edge.id, edge.selected))
                        .collect::<Vec<_>>()
                        .join(",");

                    format!("props n:{nodes} e:{edges}")
                })
                .text_color(move || theme().foreground),
            )
            .child(text(move || payload_text.get()).text_color(move || theme().foreground))
            .child(text(move || edge_click_text.get()).text_color(move || theme().foreground))
            .child(
                nsh_flow_view()
                    .nodes(move || nodes_sig.get())
                    .edges(move || edges_sig.get())
                    .selection_on_drag(true)
                    .selection_mode(SelectionMode::Partial)
                    .auto_pan_on_selection(false)
                    .on_selection_change(move |event: &SelectionEvent| {
                        payload_text.set(selection_payload_text(event));
                    })
                    .on_edge_click(move |event: &EdgePointerEvent| {
                        edge_click_text.set(format!(
                            "edge-click {}:{}",
                            event.edge.id, event.edge.selected
                        ));
                    })
                    .child(
                        view()
                            .absolute()
                            .left(px(0.0))
                            .top(px(0.0))
                            .size(px(2.0))
                            .test_id("anchor"),
                    ),
            )
    }

    /// A controlled host where a node and an edge share the id `"same"`.
    #[component]
    fn SelectionSameIdHost() -> impl IntoElement {
        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: vec![
                selection_node("a", 40.0, 60.0, false),
                selection_node("b", 300.0, 60.0, false),
                selection_node("same", 40.0, 240.0, false),
            ],
            initial_edges: vec![
                ControllerEdge {
                    id: "e1".into(),
                    source: "a".into(),
                    target: "b".into(),
                    selected: false,
                    data: JsonValue::Null,
                    ..ControllerEdge::default()
                },
                ControllerEdge {
                    id: "same".into(),
                    source: "b".into(),
                    target: "same".into(),
                    selected: false,
                    data: JsonValue::Null,
                    ..ControllerEdge::default()
                },
            ],
            viewport: None,
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));

        flow.with_mut(|controller| controller.set_view_size(900.0, 600.0));

        let nodes_view = signal(flow.with(Controller::get_nodes));
        let edges_view = signal(flow.with(Controller::get_edges));
        let payload_text = signal("payload -".to_owned());

        let _stops = watch_selection(&flow, nodes_view, edges_view);

        view()
            .flex_1()
            .bg(move || theme().background)
            .child(
                text(move || selected_ids_of(&nodes_view.get(), &edges_view.get()))
                    .text_color(move || theme().foreground),
            )
            .child(text(move || payload_text.get()).text_color(move || theme().foreground))
            .child(
                nsh_flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .selection_on_drag(true)
                    .selection_mode(SelectionMode::Partial)
                    .auto_pan_on_selection(false)
                    .on_selection_change(move |event: &SelectionEvent| {
                        payload_text.set(selection_payload_text(event));
                    })
                    .child(
                        view()
                            .absolute()
                            .left(px(0.0))
                            .top(px(0.0))
                            .size(px(2.0))
                            .test_id("anchor"),
                    ),
            )
    }

    fn start_pin(root: Root) -> Result<Headless, String> {
        let mut app = start_desktop(root)?;
        app.wait_for("sel - / -")?;

        Ok(app)
    }

    #[test]
    fn controlled_parent_overwrites_node_selection_while_mounted() -> Result<(), String> {
        let mut app = start_pin(Root::of::<SelectionPinHost>())?;

        // Baseline: neither layer selects anything.
        if app.screen().selected("label:node a")? {
            return Err("an unselected node must not report selected".to_owned());
        }

        // `setNodes` with `b` selected replaces the view's node selection.
        app.press("pin-node-b")?;
        app.wait_for("sel b / -")?;
        app.wait_for("a 40,60; b* 300,60; c 40,240")?;
        app.wait_until(
            "the view to follow the controller node write",
            Duration::from_secs(2),
            |screen| screen.selected("label:node b").unwrap_or(false),
        )?;

        if app.screen().selected("label:node a")? {
            return Err("a controller overwrite must clear the old node".to_owned());
        }

        // `updateNode` adds `c` while mounted, keeping `b`.
        app.press("pin-node-c")?;
        app.wait_for("sel b,c / -")?;
        app.wait_until(
            "the view to follow the controller node patch",
            Duration::from_secs(2),
            |screen| screen.selected("label:node c").unwrap_or(false),
        )?;

        Ok(())
    }

    #[test]
    fn controlled_parent_selects_an_edge_while_mounted() -> Result<(), String> {
        let mut app = start_pin(Root::of::<SelectionPinHost>())?;

        if reconnect_dot_present(app.screen(), "e1", "target") {
            return Err("an unselected edge must mount no reconnect dots".to_owned());
        }

        // `updateEdge(selected: true)` makes the view's edge selection
        // follow: the controller readout and the view-side dots agree.
        app.press("pin-edge-e1")?;
        app.wait_for("sel - / e1")?;
        app.wait_for("e1*, e2")?;
        app.wait_until(
            "the view to follow the controller edge write",
            Duration::from_secs(2),
            |screen| reconnect_dot_present(screen, "e1", "target"),
        )?;

        // Clearing from the app removes the view-side dots again.
        app.press("pin-edge-off")?;
        app.wait_for("sel - / -")?;
        app.wait_until(
            "the view to follow the controller edge clear",
            Duration::from_secs(2),
            |screen| !reconnect_dot_present(screen, "e1", "target"),
        )?;

        Ok(())
    }

    #[test]
    fn uncontrolled_prop_writes_drive_nodes_and_edges_after_mount() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SelectionUncontrolledPinHost>())?;
        app.wait_for("props n:a:false,b:false,c:false e:e1:false,e2:false")?;
        app.wait_for("payload -")?;

        if app.screen().selected("label:node b")? {
            return Err("an unselected node must not report selected".to_owned());
        }

        if reconnect_dot_present(app.screen(), "e1", "target") {
            return Err("an unselected edge must mount no reconnect dots".to_owned());
        }

        // One prop write selects a node and an edge together.
        app.press("pin-props")?;
        app.wait_for("props n:a:false,b:true,c:false e:e1:true,e2:false")?;
        app.wait_for("payload n:b:true e:e1:true")?;
        app.wait_until(
            "the view to follow the node prop write",
            Duration::from_secs(2),
            |screen| screen.selected("label:node b").unwrap_or(false),
        )?;
        app.wait_until(
            "the view to follow the edge prop write",
            Duration::from_secs(2),
            |screen| reconnect_dot_present(screen, "e1", "target"),
        )?;

        if app.screen().selected("label:node a")? {
            return Err("a prop write must clear the old node".to_owned());
        }

        Ok(())
    }

    #[test]
    fn an_uncontrolled_drag_end_clears_the_edge_payload_flag() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SelectionUncontrolledPinHost>())?;
        app.wait_for("props n:a:false,b:false,c:false e:e1:false,e2:false")?;

        // An edge selected through props carries the flag everywhere: the
        // dots mount and a press reports it set.
        app.press("pin-props")?;
        app.wait_for("payload n:b:true e:e1:true")?;
        app.press_at("flow", point(px(245.0), px(88.0)))?;
        app.wait_for("edge-click e1:true")?;

        // Dragging an unselected node selects it and clears the value's edge
        // half at drag start; the end converges the payload flags, so a
        // later press reports the edge cleared.
        app.drag(
            "label:node a",
            point(px(30.0), px(0.0)),
            DragOptions::default(),
        )?;
        app.wait_for("payload n:a:true e:-")?;
        app.wait_until(
            "the reconnect dots to follow the cleared value",
            Duration::from_secs(2),
            |screen| !reconnect_dot_present(screen, "e1", "target"),
        )?;

        // Node a moved right by 30 points, so e1 runs from (220,88) to
        // (300,88); (260,88) sits on its straight run, clear of both nodes.
        app.press_at("flow", point(px(260.0), px(88.0)))?;
        app.wait_for("edge-click e1:false")?;

        Ok(())
    }

    #[test]
    fn a_multi_node_press_preserves_selected_edges() -> Result<(), String> {
        let mut app = start_pin(Root::of::<SelectionPinHost>())?;

        app.press("label:edge e1")?;
        app.wait_for("sel - / e1")?;

        // A multi press adds the node while keeping the edge.
        app.hold_keys("Control", true)?;
        app.press("label:node a")?;
        app.wait_for("sel a / e1")?;
        app.wait_for("payload n:a:true e:e1:true")?;
        app.hold_keys("Control", false)?;

        if !app.screen().selected("label:node a")? {
            return Err("a multi node press must select the node".to_owned());
        }

        if !reconnect_dot_present(app.screen(), "e1", "target") {
            return Err("a multi node press must preserve the selected edge".to_owned());
        }

        Ok(())
    }

    #[test]
    fn locking_clears_selection_and_does_not_restore_it() -> Result<(), String> {
        let mut app = start_pin(Root::of::<SelectionPinHost>())?;

        app.press("label:node a")?;
        app.wait_for("sel a / -")?;
        app.wait_for("payload n:a:true e:-")?;
        app.wait_for("changes 1")?;

        // Turning interactive off clears the actual state, not just its paint.
        app.press("pin-lock")?;
        app.wait_for("sel - / -")?;
        app.wait_for("payload n:- e:-")?;
        app.wait_for("changes 2")?;

        if app.screen().selected("label:node a")? {
            return Err("a locked canvas must clear the node selection".to_owned());
        }

        // An app write while locked cannot repaint a selection: the clear
        // effect also tracks the selection, so it clears the new one too.
        app.press("pin-node-b")?;
        app.wait_for("sel - / -")?;
        app.wait_for("payload n:- e:-")?;
        app.wait_for("changes 4")?;

        if app.screen().selected("label:node b")? {
            return Err("a locked canvas must clear an app-written selection".to_owned());
        }

        // Turning it back on restores nothing.
        app.press("pin-lock")?;
        app.wait_for("sel - / -")?;
        app.wait_for("payload n:- e:-")?;
        app.wait_for("changes 4")?;

        if app.screen().selected("label:node a")? {
            return Err("unlocking must not resurrect the old selection".to_owned());
        }

        // Locking an already-clear canvas emits no selection change.
        app.press("pin-lock")?;
        app.wait_for("changes 4")?;

        Ok(())
    }

    #[test]
    fn a_locked_controller_write_reentry_reaches_the_view_payload() -> Result<(), String> {
        let mut app = start_pin(Root::of::<SelectionPinHost>())?;
        app.wait_for("node-click -")?;
        app.wait_for("edge-click -")?;

        app.press("label:node a")?;
        app.wait_for("sel a / -")?;
        app.wait_for("changes 1")?;

        app.press("pin-lock")?;
        app.wait_for("sel - / -")?;
        app.wait_for("changes 2")?;

        // A controller write while locked re-enters the mirror task: its
        // selection write runs the lock-clear effect synchronously, which
        // commits the cleared nodes back through the controller, whose
        // nodes listener writes the mirror task's pending slot again. If
        // the task still holds that borrow, the listener panics `RefCell
        // already borrowed`, the cleared list is lost, and the mirror
        // finishes writing the `b` list, leaving the view's stored payload
        // flag for `b` set even though the selection is empty. `changes 4`
        // (the transient `b` selection, then its clear) proves the
        // re-entry ran (same sync point as the locking test above).
        app.press("pin-node-b")?;
        app.wait_for("sel - / -")?;
        app.wait_for("changes 4")?;

        // Unlock and press `b`: the click payload snapshots the view's
        // stored node before the press applies its selection, so it reads
        // `false` only if the re-entrant cleared list was delivered.
        app.press("pin-lock")?;
        app.press("label:node b")?;
        app.wait_for("node-click b:false")?;

        // The edges slot has the same re-entry path; clear the selected
        // node, then write an edge through the controller while locked. The
        // edge listener's cleared list must reach the view's stored payload
        // too, so a later press snapshots `e1` as unselected.
        app.press("pin-lock")?;
        app.wait_for("changes 6")?;
        app.press("pin-edge-e1")?;
        app.wait_for("sel - / -")?;
        app.wait_for("changes 8")?;

        app.press("pin-lock")?;
        app.press_at("flow", point(px(245.0), px(88.0)))?;
        app.wait_for("edge-click e1:false")?;

        Ok(())
    }

    #[test]
    fn a_press_lock_clears_the_selection_and_a_locked_props_write_too() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SelectionControlsUncontrolledHost>())?;
        app.wait_for("changes 0")?;

        app.press("label:node a")?;
        app.wait_for("changes 1")?;

        // The controls' lock press clears through the shared reaction, in the
        // listener rather than in an effect run.
        app.press("label:Lock canvas")?;
        app.wait_for("changes 2")?;

        // A props write while locked still cannot repaint a selection: the
        // effect stays subscribed to the selection after a press lock and
        // clears it again. The props keep the app's value; only the view's
        // own selection is cleared.
        app.press("pin-node-b")?;
        app.wait_for("props a:false b:true")?;
        if app.screen().selected("label:node b")? {
            return Err("a locked canvas must clear a props-written selection".to_owned());
        }

        Ok(())
    }

    #[test]
    fn a_plain_node_press_clears_selected_edges() -> Result<(), String> {
        let mut app = start_pin(Root::of::<SelectionPinHost>())?;

        app.press("label:edge e1")?;
        app.wait_for("sel - / e1")?;

        // A plain press replaces the selection, dropping the edge.
        app.press("label:node b")?;
        app.wait_for("sel b / -")?;
        app.wait_for("payload n:b:true e:-")?;

        if reconnect_dot_present(app.screen(), "e1", "target") {
            return Err("a plain node press must clear the selected edge".to_owned());
        }

        Ok(())
    }

    #[test]
    fn a_box_commit_clears_the_edge_selection() -> Result<(), String> {
        let mut app = start_pin(Root::of::<SelectionPinHost>())?;

        app.press("label:edge e1")?;
        app.wait_for("sel - / e1")?;

        // A box selects nodes only, so the commit drops the edge. The box
        // (0,0)-(150,100) clips node a in partial mode.
        app.drag(
            "anchor",
            point(px(150.0), px(100.0)),
            DragOptions::default(),
        )?;
        app.wait_for("sel a / -")?;
        app.wait_for("payload n:a:true e:-")?;

        if reconnect_dot_present(app.screen(), "e1", "target") {
            return Err("a box commit must clear the selected edge".to_owned());
        }

        Ok(())
    }

    #[test]
    fn a_box_lock_restores_the_press_time_edge_selection() -> Result<(), String> {
        let mut app = start_pin(Root::of::<SelectionPinHost>())?;

        app.press("label:edge e1")?;
        app.wait_for("sel - / e1")?;

        // Hold a box over node a, then lock the canvas before the drop: the
        // end restores the press-time edge set instead of committing.
        app.drag_and_hold(
            "anchor",
            point(px(150.0), px(100.0)),
            DragOptions::default(),
        )?;
        app.press("pin-lock")?;
        app.drop_held()?;
        app.wait_for("sel - / e1")?;

        // A cancelled box has no headless path: the harness never fabricates
        // a platform-cancelled pan, so only the lock restore is pinned here.
        app.wait_until(
            "the lock to restore the press-time edge",
            Duration::from_secs(2),
            |screen| reconnect_dot_present(screen, "e1", "target"),
        )?;

        if app.screen().selected("label:node a")? {
            return Err("a locked box must not commit its node coverage".to_owned());
        }

        Ok(())
    }

    #[test]
    fn selection_change_payload_carries_selected_flags() -> Result<(), String> {
        let mut app = start_pin(Root::of::<SelectionPinHost>())?;
        app.wait_for("payload -")?;

        // A node press reports its node selected and no edges.
        app.press("label:node a")?;
        app.wait_for("payload n:a:true e:-")?;

        // An edge press reports its edge selected and no nodes.
        app.press("label:edge e1")?;
        app.wait_for("payload n:- e:e1:true")?;

        // A multi node press reports both sides selected together.
        app.hold_keys("Control", true)?;
        app.press("label:node b")?;
        app.wait_for("payload n:b:true e:e1:true")?;
        app.hold_keys("Control", false)?;

        Ok(())
    }

    #[test]
    fn a_node_and_an_edge_sharing_an_id_stay_independent() -> Result<(), String> {
        let mut app = start_pin(Root::of::<SelectionSameIdHost>())?;

        // Selecting the node does not select the same-id edge.
        app.press("label:node same")?;
        app.wait_for("sel same / -")?;
        app.wait_for("payload n:same:true e:-")?;

        if reconnect_dot_present(app.screen(), "same", "target") {
            return Err("selecting a node must not select the same-id edge".to_owned());
        }

        app.press_at("flow", point(px(700.0), px(500.0)))?;
        app.wait_for("sel - / -")?;

        // Selecting the edge does not select the same-id node.
        app.press("label:edge same")?;
        app.wait_for("sel - / same")?;

        if app.screen().selected("label:node same")? {
            return Err("selecting an edge must not select the same-id node".to_owned());
        }

        // Both can hold the same id at once, one per list.
        app.hold_keys("Control", true)?;
        app.press("label:node same")?;
        app.wait_for("sel same / same")?;
        app.wait_for("payload n:same:true e:same:true")?;
        app.hold_keys("Control", false)?;

        if !app.screen().selected("label:node same")? {
            return Err("the node half of a shared id must stay selected".to_owned());
        }

        if !reconnect_dot_present(app.screen(), "same", "target") {
            return Err("the edge half of a shared id must stay selected".to_owned());
        }

        Ok(())
    }

    #[test]
    fn app_driven_edge_selection_moves_each_edge_dot_pair() -> Result<(), String> {
        let mut app = start_pin(Root::of::<SelectionPinHost>())?;

        // Each edge's dots track only its own flag: selecting e1 leaves e2
        // without dots, and clearing e1 keeps e2's dots up.
        app.press("pin-edge-e1")?;
        app.wait_until("the e1 dots to mount", Duration::from_secs(2), |screen| {
            reconnect_dot_present(screen, "e1", "target")
        })?;

        if reconnect_dot_present(app.screen(), "e2", "target") {
            return Err("selecting e1 must not mount the e2 dots".to_owned());
        }

        app.press("pin-edge-e2")?;
        app.wait_until("the e2 dots to mount", Duration::from_secs(2), |screen| {
            reconnect_dot_present(screen, "e2", "target")
        })?;

        app.press("pin-edge-off")?;
        app.wait_until(
            "both dot pairs to unmount",
            Duration::from_secs(2),
            |screen| {
                !reconnect_dot_present(screen, "e1", "target")
                    && !reconnect_dot_present(screen, "e2", "target")
            },
        )?;

        // Edge stroke ink and paint z-order have no headless readout (the
        // canvas painter exposes no readable output), and the edge toolbar
        // shares this same selected-edge anchor without a Rust-hosted
        // mount here, so the dots pin the app-driven reaction.
        Ok(())
    }

    #[test]
    fn a_background_pan_does_not_press_the_pane() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<InteractionHost>())?;
        app.wait_for("pane none")?;

        app.drag("flow", point(px(100.0), px(100.0)), DragOptions::default())?;
        app.wait_for("vp 100.00,100.00,1.0000")?;

        // The platform cancelled the press once the pan started.
        app.wait_for("pane none")?;

        Ok(())
    }

    #[test]
    fn the_extent_clamps_a_drag_pan_and_set_viewport() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<ExtentHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        app.drag("flow", point(px(300.0), px(300.0)), DragOptions::default())?;
        app.wait_for("vp 200.00,200.00,1.0000")?;

        app.press("Reset view")?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        app.press("Set far")?;
        app.wait_for("vp 200.00,200.00,1.0000")?;

        Ok(())
    }

    #[test]
    fn culling_hides_far_nodes_until_fit() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<CullingHost>())?;
        app.wait_for("Near A")?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        app.wait_until(
            "the near nodes to mount",
            Duration::from_secs(2),
            |screen| screen.texts().iter().any(|text| text.contains("near-a")),
        )?;

        if app
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("far-1"))
        {
            return Err("a culling host must not mount the far nodes before fit".to_owned());
        }

        app.press("Fit view")?;
        wait_for_text(&mut app, "far-1")?;
        app.wait_for("vp 7.50,106.00,0.5000")?;

        Ok(())
    }

    #[test]
    fn without_culling_the_far_nodes_render() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<VisibilityHost>())?;
        wait_for_text(&mut app, "far-1")?;

        Ok(())
    }

    /// Whether the `cull-mounted` readout lists `id` (the layout ids it
    /// joins with commas).
    fn mounted(texts: &[&str], id: &str) -> bool {
        texts
            .iter()
            .any(|text| text.split(',').any(|part| part == id))
    }

    /// Parses the `pan {x},{y}` readout the auto-pan culling host shows.
    fn read_pan_x(app: &Headless) -> Result<f64, String> {
        let text = app
            .screen()
            .texts()
            .into_iter()
            .find(|text| text.starts_with("pan "))
            .ok_or_else(|| "the pan readout must be on screen".to_owned())?;
        let coords = text
            .strip_prefix("pan ")
            .ok_or_else(|| format!("the pan readout is malformed: {text}"))?;
        let x = coords
            .split(',')
            .next()
            .ok_or_else(|| format!("the pan readout is malformed: {text}"))?;

        x.parse::<f64>()
            .map_err(|_| format!("the pan readout is malformed: {text}"))
    }

    #[test]
    fn auto_pan_reveals_offscreen_nodes_during_a_held_drag() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<AutoPanCullingHost>())?;
        app.wait_for("DragMe")?;

        if app
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("FarNode"))
        {
            return Err("the far node must be culled before the drag".to_owned());
        }

        // Hold the node past the right edge: auto-pan scrolls the view
        // under it while the gesture still runs.
        app.drag_and_hold(
            "label:node drag",
            point(px(800.0), px(0.0)),
            DragOptions::default(),
        )?;

        // The offscreen node mounts mid-drag, before any drop commits the
        // pan: culling followed the quantized live viewport. The mounted
        // readout records layout (a culled node never lays out), because
        // the screen snapshot does not refresh node labels while the
        // platform holds the pan and, from 0.12, `screen().texts()` lists
        // drawn geometry only (a label drawn past the edge leaves it).
        app.wait_until(
            "the far node to mount during the held drag",
            Duration::from_secs(3),
            |screen| mounted(&screen.texts(), "far"),
        )?;

        // Keep dwelling: auto-pan runs well past the far node, and the
        // dragged node's committed rect is far behind the live rect. The
        // drag must survive every quantized rebuild with both nodes
        // mounted (the monotonic accumulation and force-keep above keep
        // them in the island), which the drop below proves by landing.
        //
        // The dwell polls state in bounded increments instead of sleeping
        // blind: neither the pan readout (committed-only until the fold)
        // nor node layouts/labels refresh while the platform holds the
        // pan in headless, so the mounted readout — the one live signal —
        // is the observable. The readout is append-only (`on_layout` adds
        // each id once), so it proves each node mounted during the hold;
        // the drop landing below proves the drag survived. The total
        // dwell is what carries the fold past the far node, which the
        // final pan assert below verifies by distance (past −1150 is at
        // least fifteen further 64px quantized steps after the reveal).
        let mut dwelt = Duration::ZERO;

        while dwelt < Duration::from_millis(1800) {
            app.wait(Duration::from_millis(200))?;
            dwelt += Duration::from_millis(200);

            let texts = app.screen().texts();
            let far_mounted = mounted(&texts, "far");
            // 0.12 `screen().texts()` lists drawn geometry only, so the dragged
            // label leaves the readout past the viewport edge; the mount readout
            // records layout instead.
            let drag_mounted = mounted(&texts, "drag");

            if !far_mounted || !drag_mounted {
                return Err("both nodes must mount during the whole held drag".to_owned());
            }
        }

        if !mounted(&app.screen().texts(), "drag") {
            return Err("the dragged node must mount before the drop".to_owned());
        }

        app.drop_held()?;

        // The gesture survived every quantized rebuild: the stop reports
        // the dragged node at the place the pointer left it. Its screen
        // x (committed pan plus committed node x) sits at the held pointer
        // near the right edge.
        app.wait_until(
            "the drag stop after the auto-pan",
            Duration::from_secs(3),
            |screen| {
                screen
                    .texts()
                    .iter()
                    .any(|text| text.starts_with("drag drag "))
            },
        )?;
        app.wait_until("the folded auto-pan", Duration::from_secs(3), |screen| {
            screen
                .texts()
                .iter()
                .any(|text| text.starts_with("pan ") && *text != "pan 0,0")
        })?;

        let pan_x = read_pan_x(&app)?;
        let stop_text = app
            .screen()
            .texts()
            .into_iter()
            .find(|text| text.starts_with("drag drag "))
            .ok_or_else(|| "the drag stop must be on screen".to_owned())?;
        let stop_x: f64 = stop_text
            .strip_prefix("drag drag ")
            .and_then(|coords| coords.split(',').next())
            .and_then(|x| x.parse().ok())
            .ok_or_else(|| format!("the drag stop readout is malformed: {stop_text}"))?;

        let screen_x = stop_x + pan_x;
        if !(700.0..=1100.0).contains(&screen_x) {
            return Err(format!(
                "the dropped node must land at the held pointer: stop x {stop_x}, pan x {pan_x}, screen x {screen_x}",
            ));
        }

        // The dwell ran the pan past the far node at the committed
        // viewport (visible left edge beyond its right edge), so the
        // monotonic accumulation is gone after the drop and it unmounts
        // again. A leaked accumulation would keep it mounted here.
        if pan_x > -1150.0 {
            return Err(format!(
                "the held auto-pan must run past the far node before the drop: pan x {pan_x}",
            ));
        }

        if app
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("FarNode"))
        {
            return Err(
                "the far node must unmount after the drop once it is offscreen again".to_owned(),
            );
        }

        Ok(())
    }

    /// The readout a resize host shows: each node's position, rounded.
    fn position_readout(nodes: &[ControllerNode]) -> String {
        nodes
            .iter()
            .map(|node| format!("{} {:.0},{:.0}", node.id, node.x, node.y))
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// The readout a resize host shows: each node's size, rounded.
    fn size_readout(nodes: &[ControllerNode]) -> String {
        nodes
            .iter()
            .map(|node| {
                let width = node
                    .width
                    .or(node.initial_width)
                    .unwrap_or(FALLBACK_NODE_SIZE.width)
                    .round();
                let height = node
                    .height
                    .or(node.initial_height)
                    .unwrap_or(FALLBACK_NODE_SIZE.height)
                    .round();

                format!("{} {width}x{height}", node.id)
            })
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// The readout column a resize host shows: size, position, event counts,
    /// controller updates and the last resize payload.
    /// The `(starts, resizes, ends)` counts out of a resize lifecycle
    /// readout (`s1 r3 e1`), when the text is one.
    fn resize_lifecycle_counts(text: &str) -> Option<(u32, u32, u32)> {
        let mut parts = text.split(' ');
        let starts = parts.next()?.strip_prefix('s')?.parse().ok()?;
        let resizes = parts.next()?.strip_prefix('r')?.parse().ok()?;
        let ends = parts.next()?.strip_prefix('e')?.parse().ok()?;

        Some((starts, resizes, ends))
    }

    fn resize_readouts(
        size_text: Signal<String>,
        position_text: Signal<String>,
        starts: Signal<u32>,
        resizes: Signal<u32>,
        ends: Signal<u32>,
        updates: Signal<u32>,
        payload: Signal<String>,
    ) -> Vec<AnyElement> {
        vec![
            text(move || size_text.get())
                .test_id("resize-size")
                .text_color(move || theme().foreground)
                .into_element(),
            text(move || position_text.get())
                .test_id("resize-position")
                .text_color(move || theme().foreground)
                .into_element(),
            text(move || format!("s{} r{} e{}", starts.get(), resizes.get(), ends.get()))
                .test_id("resize-events")
                .text_color(move || theme().foreground)
                .into_element(),
            text(move || format!("updates {}", updates.get()))
                .test_id("resize-updates")
                .text_color(move || theme().foreground)
                .into_element(),
            text(move || payload.get())
                .test_id("resize-payload")
                .text_color(move || theme().foreground)
                .into_element(),
        ]
    }

    /// One resizable node, with a `NshFlowNodeResizer` mounted in its content and
    /// readouts for its size, its callbacks and the controller's updates.
    #[derive(Clone, Copy)]
    struct ResizeHostConfig {
        /// Whether the canvas accepts input.
        interactive: bool,

        /// Whether a resize keeps the aspect ratio.
        keep_aspect: bool,

        /// Whether the app's guard refuses every resize.
        guarded: bool,
    }

    impl Default for ResizeHostConfig {
        fn default() -> Self {
            Self {
                interactive: true,
                keep_aspect: false,
                guarded: false,
            }
        }
    }

    fn build_resize_host(config: ResizeHostConfig) -> impl IntoElement {
        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: vec![ControllerNode {
                id: "a".into(),
                x: 20.0,
                y: 40.0,
                width: Some(150.0),
                height: Some(56.0),
                selected: true,
                label: Some("Node A".into()),
                draggable: None,
                kind: None,
                data: JsonValue::Null,
                ..Default::default()
            }],
            initial_edges: Vec::new(),
            viewport: Some(Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            }),
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));

        let nodes_now = flow.with(Controller::get_nodes);
        let size_text = signal(size_readout(&nodes_now));
        let position_text = signal(position_readout(&nodes_now));
        let starts = signal(0_u32);
        let resizes = signal(0_u32);
        let ends = signal(0_u32);
        let updates = signal(0_u32);
        let payload = signal(String::new());
        let stops = stored(Vec::<Stop>::new());

        let update_stop = flow.with(|controller| {
            let target = size_text;
            let positions = position_text;
            controller.on_nodes_change_native(move |nodes| {
                target.set(size_readout(nodes));
                positions.set(position_readout(nodes));
                updates.update(|count| *count += 1);
            })
        });
        stops.with(|stops| stops.push(update_stop));

        view()
            .flex_1()
            .bg(move || theme().background)
            .children(resize_readouts(
                size_text,
                position_text,
                starts,
                resizes,
                ends,
                updates,
                payload,
            ))
            .child(
                nsh_flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .interactive(config.interactive)
                    .render_node(move |node: &NodeRender| {
                        let mut resize_control = nsh_flow_node_resizer()
                            .node_id(Some("a".to_owned()))
                            .min_width(Some(100.0))
                            .min_height(Some(40.0))
                            .keep_aspect_ratio(config.keep_aspect)
                            .on_resize_start(Some(ResizeHandler::native(move |_event| {
                                starts.update(|count| *count += 1);
                            })))
                            .on_resize(Some(ResizeHandler::native(move |event| {
                                resizes.update(|count| *count += 1);
                                payload.set(format!(
                                    "resize {}x{}",
                                    event.params.width.round(),
                                    event.params.height.round(),
                                ));
                            })))
                            .on_resize_end(Some(ResizeHandler::native(move |_event| {
                                ends.update(|count| *count += 1);
                            })));

                        if config.guarded {
                            resize_control =
                                resize_control.should_resize(Some(ShouldResize::native(|_| false)));
                        }

                        view()
                            .child(resize_control)
                            .child(text(node.label.clone()))
                            .into_element()
                    })
                    .child(text("Resize host")),
            )
    }

    #[component]
    fn ResizeHost() -> impl IntoElement {
        build_resize_host(ResizeHostConfig::default())
    }

    #[component]
    fn AspectResizeHost() -> impl IntoElement {
        build_resize_host(ResizeHostConfig {
            keep_aspect: true,
            ..ResizeHostConfig::default()
        })
    }

    #[component]
    fn LockedResizeHost() -> impl IntoElement {
        build_resize_host(ResizeHostConfig {
            interactive: false,
            ..ResizeHostConfig::default()
        })
    }

    #[component]
    fn GuardedResizeHost() -> impl IntoElement {
        build_resize_host(ResizeHostConfig {
            guarded: true,
            ..ResizeHostConfig::default()
        })
    }

    fn start_resize(root: Root) -> Result<Headless, String> {
        let mut app = start_desktop(root)?;
        app.wait_for("Node A")?;

        Ok(app)
    }

    #[test]
    fn dragging_a_corner_handle_commits_the_new_box() -> Result<(), String> {
        let mut app = start_resize(Root::of::<ResizeHost>())?;
        app.wait_for("a 150x56")?;

        app.press("label:node a")?;
        app.drag(
            "id:resize-a-handle-bottom-right",
            point(px(40.0), px(20.0)),
            DragOptions::default(),
        )?;
        app.wait_until(
            "the resize commit to reach the controller",
            Duration::from_secs(1),
            |screen| screen.texts().contains(&"a 190x76"),
        )?;
        // One start, one end, and at least the commit's resize report
        // (per-frame preview reports may add more).
        app.wait_until(
            "resize lifecycle counts",
            Duration::from_secs(2),
            |screen| {
                screen.texts().iter().any(|text| {
                    resize_lifecycle_counts(text)
                        .is_some_and(|(s, r, e)| s == 1 && r >= 1 && e == 1)
                })
            },
        )?;
        app.wait_for("resize 190x76")?;

        Ok(())
    }

    #[test]
    fn a_top_left_control_moves_the_origin() -> Result<(), String> {
        let mut app = start_resize(Root::of::<ResizeHost>())?;
        app.wait_for("a 150x56")?;

        app.drag(
            "id:resize-a-handle-top-left",
            point(px(-40.0), px(-20.0)),
            DragOptions::default(),
        )?;

        app.wait_until(
            "the origin to move with the resize",
            Duration::from_secs(1),
            |screen| screen.texts().contains(&"a -20,20"),
        )?;
        app.wait_for("a 190x76")?;

        Ok(())
    }

    #[test]
    fn a_corner_resize_clamps_to_the_minimum() -> Result<(), String> {
        let mut app = start_resize(Root::of::<ResizeHost>())?;
        app.wait_for("a 150x56")?;

        app.drag(
            "id:resize-a-handle-bottom-right",
            point(px(-200.0), px(-200.0)),
            DragOptions::default(),
        )?;

        app.wait_until(
            "the minimum size to commit",
            Duration::from_secs(1),
            |screen| screen.texts().contains(&"a 100x40"),
        )?;
        app.wait_for("resize 100x40")?;

        Ok(())
    }

    #[test]
    fn keep_aspect_ratio_grows_the_tighter_axis() -> Result<(), String> {
        let mut app = start_resize(Root::of::<AspectResizeHost>())?;
        app.wait_for("a 150x56")?;

        app.drag(
            "id:resize-a-handle-bottom-right",
            point(px(0.0), px(20.0)),
            DragOptions::default(),
        )?;

        app.wait_until(
            "the aspect-preserving box to commit",
            Duration::from_secs(1),
            |screen| screen.texts().contains(&"a 204x76"),
        )?;

        Ok(())
    }

    #[test]
    fn a_locked_canvas_ignores_resize_gestures() -> Result<(), String> {
        let mut app = start_resize(Root::of::<LockedResizeHost>())?;
        app.wait_for("a 150x56")?;

        app.drag(
            "id:resize-a-handle-bottom-right",
            point(px(40.0), px(20.0)),
            DragOptions::default(),
        )?;

        app.wait_for("a 150x56")?;
        app.wait_for("s0 r0 e0")?;

        Ok(())
    }

    #[test]
    fn a_should_resize_veto_restores_the_node_after_previewing() -> Result<(), String> {
        let mut app = start_resize(Root::of::<GuardedResizeHost>())?;
        app.wait_for("a 150x56")?;

        app.drag_and_hold(
            "id:resize-a-handle-bottom-right",
            point(px(40.0), px(20.0)),
            DragOptions::default(),
        )?;

        // The guard is only consulted at the end, so the preview grows
        // the box (and reports it per frame) while the gesture is held.
        app.wait_until(
            "the preview to grow the box",
            Duration::from_secs(2),
            |screen| {
                screen
                    .texts()
                    .iter()
                    .any(|text| text.starts_with("a ") && *text != "a 150x56")
            },
        )?;

        app.drop_held()?;

        // The gesture announced its start and end, so the pair stays
        // balanced, but the veto committed no resize: the preview went
        // back to the start box, so the node ends unchanged and the end
        // event carries that restored box.
        app.wait_until(
            "resize lifecycle counts",
            Duration::from_secs(2),
            |screen| {
                screen.texts().iter().any(|text| {
                    resize_lifecycle_counts(text).is_some_and(|(s, _r, e)| s == 1 && e == 1)
                })
            },
        )?;
        app.wait_for("a 150x56")?;

        Ok(())
    }

    #[test]
    fn a_resize_previews_the_box_each_frame_by_default() -> Result<(), String> {
        let mut app = start_resize(Root::of::<ResizeHost>())?;
        app.wait_for("a 150x56")?;
        let control_before = corner(&app, "id:resize-a-handle-bottom-right")?;

        app.drag_and_hold(
            "id:resize-a-handle-bottom-right",
            point(px(120.0), px(80.0)),
            DragOptions::default(),
        )?;

        // The box grew before the gesture ended, once per pan frame.
        app.wait_until("per-frame updates", Duration::from_secs(2), |screen| {
            screen.texts().iter().any(|text| {
                text.starts_with("updates ")
                    && text
                        .split(' ')
                        .nth(1)
                        .and_then(|count| count.parse::<u32>().ok())
                        .is_some_and(|count| count >= 3)
            })
        })?;

        // The spec handler heard the preview per frame, before any drop:
        // at least two resize reports while the gesture is still held.
        app.wait_until(
            "per-frame resize reports",
            Duration::from_secs(2),
            |screen| {
                screen.texts().iter().any(|text| {
                    resize_lifecycle_counts(text)
                        .is_some_and(|(s, r, e)| s == 1 && r >= 2 && e == 0)
                })
            },
        )?;

        if !app.screen().texts().contains(&"a 270x136") {
            return Err(format!(
                "the preview must reach the drag's box, got {:?}",
                app.screen().texts()
            ));
        }

        // The control itself follows the previewed box: the bottom-right
        // handle reaches the corner the node grew to, not the box it was
        // built from.
        let control_during = corner(&app, "id:resize-a-handle-bottom-right")?;
        assert_offset(
            control_before,
            control_during,
            (120.0, 80.0),
            "the live resize control",
        )?;

        app.drop_held()?;
        app.wait_for("a 270x136")?;
        // Exactly one start and one end; the resize reports are the
        // preview frames plus the commit, so at least two by now.
        app.wait_until(
            "resize lifecycle counts",
            Duration::from_secs(2),
            |screen| {
                screen.texts().iter().any(|text| {
                    resize_lifecycle_counts(text)
                        .is_some_and(|(s, r, e)| s == 1 && r >= 2 && e == 1)
                })
            },
        )?;
        app.wait_for("resize 270x136")?;

        Ok(())
    }

    /// A group with a child, and an expanding parent with a wide child, each
    /// node carrying its own resizer.
    #[component]
    fn LiveSubflowResizeHost() -> impl IntoElement {
        let mut group = subflow_node("g", 100.0, 60.0, None);
        group.width = Some(300.0);
        group.height = Some(200.0);
        let child = subflow_node("c1", 20.0, 20.0, Some("g"));

        let mut growing = subflow_node("x", 40.0, 400.0, None);
        growing.width = Some(100.0);
        growing.height = Some(50.0);
        growing.expand_parent = true;
        let wide = subflow_node("y", 150.0, 10.0, Some("x"));

        view().flex_1().child(
            nsh_flow_view()
                .nodes(vec![group, child, growing, wide])
                .render_node(|node: &NodeRender| {
                    view()
                        .child(
                            nsh_flow_node_resizer()
                                .node_id(Some(node.id.clone()))
                                .min_width(Some(10.0))
                                .min_height(Some(10.0)),
                        )
                        .child(text(node.label.clone()))
                        .into_element()
                }),
        )
    }

    #[test]
    fn a_live_group_resize_keeps_its_children_while_it_grows() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<LiveSubflowResizeHost>())?;
        app.wait_for("G")?;

        let group_before = layout_size(&app, "label:node g")?;
        let child_before = corner(&app, "label:node c1")?;

        app.drag_and_hold(
            "id:resize-g-handle-top-left",
            point(px(-40.0), px(-20.0)),
            DragOptions::default(),
        )?;

        app.wait_until("the live group box", Duration::from_secs(2), |screen| {
            screen
                .layout("label:node g")
                .ok()
                .flatten()
                .is_some_and(|layout| f64::from(layout.bounds.size.width.0) > group_before.0 + 39.0)
        })?;

        let group_during = layout_size(&app, "label:node g")?;
        assert_offset(
            group_before,
            group_during,
            (40.0, 20.0),
            "the live group box",
        )?;

        // The child's relative position absorbs the group's origin move, so
        // it draws where it did.
        let child_during = corner(&app, "label:node c1")?;
        assert_offset(
            child_before,
            child_during,
            (0.0, 0.0),
            "the child while resizing",
        )?;

        app.drop_held()?;
        app.wait_until(
            "the committed group box",
            Duration::from_secs(2),
            |screen| {
                screen
                    .layout("label:node g")
                    .ok()
                    .flatten()
                    .is_some_and(|layout| {
                        f64::from(layout.bounds.size.width.0) > group_before.0 + 39.0
                    })
            },
        )?;

        let child_after = corner(&app, "label:node c1")?;
        assert_offset(
            child_before,
            child_after,
            (0.0, 0.0),
            "the child after the resize",
        )?;

        Ok(())
    }

    #[test]
    fn a_live_child_resize_grows_its_expanding_parent() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<LiveSubflowResizeHost>())?;
        app.wait_for("Y")?;

        let parent_before = layout_size(&app, "label:node x")?;

        app.drag_and_hold(
            "id:resize-y-handle-bottom-right",
            point(px(40.0), px(0.0)),
            DragOptions::default(),
        )?;

        app.wait_until("the live parent growth", Duration::from_secs(2), |screen| {
            screen
                .layout("label:node x")
                .ok()
                .flatten()
                .is_some_and(|layout| {
                    f64::from(layout.bounds.size.width.0) > parent_before.0 + 39.0
                })
        })?;

        let parent_during = layout_size(&app, "label:node x")?;
        assert_offset(
            parent_before,
            parent_during,
            (40.0, 0.0),
            "the live parent box",
        )?;

        app.drop_held()?;

        Ok(())
    }

    // ---- sub-flows -------------------------------------------------------

    /// A node with an explicit box, placed inside `parent` when it names one.
    fn subflow_node(id: &str, x: f64, y: f64, parent: Option<&str>) -> NodeRender {
        let mut node = NodeRender::new(id, x, y, id.to_uppercase());
        node.width = Some(150.0);
        node.height = Some(56.0);
        node.parent_id = parent.map(str::to_owned);
        node
    }

    /// A group with a child and a grandchild, and a group that grows to hold
    /// its child.
    #[component]
    fn SubflowHost() -> impl IntoElement {
        let mut group = subflow_node("g", 100.0, 60.0, None);
        group.width = Some(300.0);
        group.height = Some(200.0);
        let child = subflow_node("c1", 20.0, 20.0, Some("g"));
        let grandchild = subflow_node("c2", 10.0, 10.0, Some("c1"));

        let mut growing = subflow_node("x", 40.0, 400.0, None);
        growing.width = Some(100.0);
        growing.height = Some(50.0);
        growing.expand_parent = true;
        let mut wide = subflow_node("y", 150.0, 10.0, Some("x"));
        wide.width = Some(150.0);

        view().flex_1().child(
            nsh_flow_view()
                .nodes(vec![group, child, grandchild, growing, wide])
                .render_node(|node: &NodeRender| text(node.label.clone())),
        )
    }

    /// A node centered on its own position, a node whose corner sits where
    /// that center lands, and a node that overrides the global origin.
    #[component]
    fn NodeOriginHost() -> impl IntoElement {
        let mut centered = NodeRender::new("a", 200.0, 140.0, "A");
        centered.width = Some(150.0);
        centered.height = Some(56.0);
        centered.origin = Some(Point { x: 0.5, y: 0.5 });

        // The box the centered node should land on, written as a corner.
        let mut corner = NodeRender::new("b", 125.0, 112.0, "B");
        corner.width = Some(150.0);
        corner.height = Some(56.0);
        corner.origin = Some(Point::default());

        let mut own = NodeRender::new("c", 200.0, 140.0, "C");
        own.width = Some(150.0);
        own.height = Some(56.0);
        own.origin = Some(Point { x: 0.0, y: 0.0 });

        view().flex_1().child(
            nsh_flow_view()
                .node_origin(Some(Point { x: 0.5, y: 0.5 }))
                .nodes(vec![centered, corner, own])
                .render_node(|node: &NodeRender| text(node.label.clone())),
        )
    }

    /// The top-left corner of a laid-out view, in points.
    fn corner(app: &Headless, selector: &str) -> Result<(f64, f64), String> {
        let layout = app
            .screen()
            .layout(selector)?
            .ok_or_else(|| format!("`{selector}` is not laid out"))?;

        Ok((
            f64::from(layout.bounds.origin.x.0),
            f64::from(layout.bounds.origin.y.0),
        ))
    }

    /// The size of a laid-out view, in points.
    fn layout_size(app: &Headless, selector: &str) -> Result<(f64, f64), String> {
        let layout = app
            .screen()
            .layout(selector)?
            .ok_or_else(|| format!("`{selector}` is not laid out"))?;

        Ok((
            f64::from(layout.bounds.size.width.0),
            f64::from(layout.bounds.size.height.0),
        ))
    }

    /// Whether `to` sits `offset` points from `from`, within the layout
    /// tolerance.
    fn offset_matches(from: (f64, f64), to: (f64, f64), offset: (f64, f64)) -> bool {
        let actual = (to.0 - from.0, to.1 - from.1);

        (actual.0 - offset.0).abs() <= 0.6 && (actual.1 - offset.1).abs() <= 0.6
    }

    /// Asserts that `to` sits `offset` points from `from`.
    fn assert_offset(
        from: (f64, f64),
        to: (f64, f64),
        offset: (f64, f64),
        what: &str,
    ) -> Result<(), String> {
        if offset_matches(from, to, offset) {
            return Ok(());
        }

        let actual = (to.0 - from.0, to.1 - from.1);

        Err(format!(
            "{what} must sit {offset:?} inside its parent; it is at {actual:?}"
        ))
    }

    #[test]
    fn a_child_is_placed_inside_its_parent_two_levels_deep() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SubflowHost>())?;
        app.wait_for("G")?;

        let group = corner(&app, "label:node g")?;
        let child = corner(&app, "label:node c1")?;
        let grandchild = corner(&app, "label:node c2")?;

        assert_offset(group, child, (20.0, 20.0), "the child")?;
        assert_offset(child, grandchild, (10.0, 10.0), "the grandchild")?;

        Ok(())
    }

    /// A controls bar with every callback wired, a custom child button, and a
    /// viewport readout.
    #[component]
    fn ControlsHost() -> impl IntoElement {
        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: vec![ControllerNode {
                id: "a".to_owned(),
                x: 40.0,
                y: 60.0,
                width: Some(150.0),
                height: Some(56.0),
                label: Some("A".to_owned()),
                ..Default::default()
            }],
            initial_edges: Vec::new(),
            viewport: Some(Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            }),
            min_zoom: None,
            max_zoom: Some(1.2),
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));

        let log = signal("controls -".to_owned());
        let zoom = signal("zoom 1.00".to_owned());
        let push = move |line: &str| {
            log.update(|text| {
                text.push_str(" · ");
                text.push_str(line);
            });
        };

        view()
            .flex_1()
            .child(text(move || log.get()).test_id("controls-log"))
            .child(text(move || zoom.get()).test_id("controls-zoom"))
            .child(
                nsh_flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .render_node(|node: &NodeRender| text(node.label.clone()))
                    .on_viewport_change(move |next: &Viewport| {
                        zoom.set(format!("zoom {:.2}", next.zoom));
                    })
                    .child(
                        nsh_flow_controls()
                            .on_zoom_in(Some(ControlHandler::native(move || push("zoomin"))))
                            .on_zoom_out(Some(ControlHandler::native(move || push("zoomout"))))
                            .on_fit_view(Some(ControlHandler::native(move || push("fit"))))
                            .on_interactive_change(Some(ToggleHandler::native(move |state| {
                                push(if state {
                                    "interactive true"
                                } else {
                                    "interactive false"
                                });
                            })))
                            .child(
                                nsh_flow_control_button()
                                    .label(Some("Custom".to_owned()))
                                    .on_press(Some(ControlHandler::native(move || push("custom")))),
                            ),
                    ),
            )
    }

    /// One node of each built-in kind, plus a plain node and an unknown kind.
    #[component]
    fn BuiltInKindHost() -> impl IntoElement {
        let mut input = NodeRender::new("in", 40.0, 60.0, "Input");
        input.kind = Some("input".to_owned());
        let mut output = NodeRender::new("out", 240.0, 60.0, "Output");
        output.kind = Some("output".to_owned());
        let mut group = NodeRender::new("grp", 440.0, 60.0, "Group");
        group.kind = Some("group".to_owned());
        group.width = Some(220.0);
        group.height = Some(140.0);
        let plain = NodeRender::new("plain", 40.0, 260.0, "Plain");
        let mut unknown = NodeRender::new("mystery", 240.0, 260.0, "Mystery");
        unknown.kind = Some("mystery".to_owned());

        view().flex_1().child(
            nsh_flow_view()
                .nodes(vec![input, output, group, plain, unknown])
                .z_index_mode(ZIndexMode::Auto),
        )
    }

    /// A fit that frames the visible nodes with exact padding and zoom
    /// bounds, and one that includes the hidden node.
    fn build_fit_options_host(include_hidden: bool) -> impl IntoElement {
        let init = signal("init -".to_owned());
        let mut hidden = NodeRender::new("hidden", 0.0, 500.0, "Hidden");
        hidden.width = Some(100.0);
        hidden.height = Some(100.0);
        hidden.hidden = true;
        let mut first = NodeRender::new("a", 0.0, 0.0, "A");
        first.width = Some(100.0);
        first.height = Some(100.0);
        let mut second = NodeRender::new("b", 200.0, 0.0, "B");
        second.width = Some(100.0);
        second.height = Some(100.0);

        view().flex_1().child(
            nsh_flow_view()
                .nodes(vec![first, second, hidden])
                .fit_view(true)
                .fit_view_options(Some(FitViewOptions {
                    padding: Some(0.0),
                    include_hidden_nodes: Some(include_hidden),
                    min_zoom: Some(0.5),
                    max_zoom: Some(1.0),
                    animate: None,
                }))
                .on_init(move |event: &InitEvent| {
                    init.set(format!(
                        "init {:.2} @ {:.0},{:.0}",
                        event.viewport.zoom, event.viewport.x, event.viewport.y
                    ));
                })
                .child(text(move || init.get())),
        )
    }

    #[component]
    fn FitOptionsHost() -> impl IntoElement {
        build_fit_options_host(false)
    }

    #[component]
    fn FitOptionsWithHiddenHost() -> impl IntoElement {
        build_fit_options_host(true)
    }

    /// The attribution mark in the top-left corner instead of its default.
    #[component]
    fn AttributionPositionHost() -> impl IntoElement {
        view().flex_1().child(
            nsh_flow_view()
                .nodes(vec![NodeRender::new("a", 40.0, 60.0, "A")])
                .attribution_position(Some(PanelPosition::TopLeft))
                .render_node(|node: &NodeRender| text(node.label.clone())),
        )
    }

    #[component]
    fn DefaultAttributionHost() -> impl IntoElement {
        view().flex_1().child(
            nsh_flow_view()
                .nodes(vec![NodeRender::new("a", 40.0, 60.0, "A")])
                .render_node(|node: &NodeRender| text(node.label.clone())),
        )
    }

    /// A canvas that reports every development diagnostic it can raise.
    #[component]
    fn ErrorChannelHost() -> impl IntoElement {
        let log = signal("errors -".to_owned());
        let push = move |line: String| {
            log.update(|text| {
                text.push_str(" · ");
                text.push_str(&line);
            });
        };

        let mut unknown = NodeRender::new("m", 240.0, 60.0, "M");
        unknown.kind = Some("mystery".to_owned());
        let mut orphan_extent = NodeRender::new("x", 440.0, 60.0, "X");
        orphan_extent.extent = Some(NodeExtent::Parent);
        let edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "m".to_owned(),
            edge_type: Some("fancy".to_owned()),
            ..EdgeRender::default()
        };

        view()
            .flex_1()
            .child(text(move || log.get()).test_id("error-log"))
            .child(
                nsh_flow_view()
                    .nodes(vec![
                        NodeRender::new("a", 40.0, 60.0, "A"),
                        unknown,
                        orphan_extent,
                    ])
                    .edges(vec![edge])
                    .render_node(|node: &NodeRender| text(node.label.clone()))
                    .on_error(Some(ErrorHandler::native(move |error: &FlowError| {
                        let name = match error.code {
                            FlowErrorCode::UnknownNodeType => "unknownNodeType",
                            FlowErrorCode::UnknownEdgeType => "unknownEdgeType",
                            FlowErrorCode::ParentExtentWithoutParent => "parentExtentWithoutParent",
                        };

                        push(format!("{} {name}", error.id));
                    }))),
            )
    }

    #[test]
    fn the_error_channel_reports_unknown_types_and_orphan_extents() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<ErrorChannelHost>())?;
        app.wait_until("the diagnostics", Duration::from_secs(1), |screen| {
            screen
                .texts()
                .iter()
                .any(|text| text.starts_with("errors - \u{b7} 003"))
        })?;

        let log = app
            .screen()
            .texts()
            .into_iter()
            .find(|text| text.starts_with("errors -"))
            .unwrap_or_default()
            .to_owned();

        for (id, code) in [
            ("003", "unknownNodeType"),
            ("011", "unknownEdgeType"),
            ("005", "parentExtentWithoutParent"),
        ] {
            if !log.contains(id) || !log.contains(code) {
                return Err(format!("the error log is missing {id} {code}: {log}"));
            }
        }

        Ok(())
    }

    #[test]
    fn the_controls_fire_their_callbacks_and_toggle_one_lock() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<ControlsHost>())?;
        app.wait_for("zoom 1.00")?;

        // Zoom in zooms and calls back; the max zoom then disables the button.
        app.press("label:Zoom in")?;
        app.wait_for("zoom 1.20")?;
        if !app.screen().texts().contains(&"controls - · zoomin") {
            return Err("the zoom-in callback did not fire".to_owned());
        }
        if app.screen().enabled("label:Zoom in")? {
            return Err("zoom in must disable at the max zoom".to_owned());
        }

        // Zoom out reports too, and the fit button runs its callback.
        app.press("label:Zoom out")?;
        app.wait_for("zoom 1.00")?;
        app.press("label:Fit view")?;

        // One lock button: its name and icon follow the state.
        app.press("label:Lock canvas")?;
        if !app.screen().matches("label:Unlock canvas")?
            || app.screen().matches("label:Lock canvas")?
        {
            return Err("the lock must become the unlock toggle".to_owned());
        }

        // A custom child button runs its handler.
        app.press("label:Custom")?;

        let log = app
            .screen()
            .texts()
            .into_iter()
            .find(|text| text.starts_with("controls -"))
            .unwrap_or_default()
            .to_owned();
        for line in ["zoomin", "zoomout", "fit", "interactive false", "custom"] {
            if !log.contains(line) {
                return Err(format!("the controls log is missing {line}: {log}"));
            }
        }

        // Zoom out to the min zoom; the button then disables itself.
        let mut presses = 0;
        while !app.screen().texts().contains(&"zoom 0.50") && presses < 12 {
            app.press("label:Zoom out")?;
            presses += 1;
        }
        app.wait_for("zoom 0.50")?;
        if app.screen().enabled("label:Zoom out")? {
            return Err("zoom out must disable at the min zoom".to_owned());
        }

        Ok(())
    }

    #[test]
    fn fit_view_options_frame_the_graph_and_honour_hidden_nodes() -> Result<(), String> {
        // Padding 0 and zoom capped at 1: the 300 × 100 box centres at (300,
        // 250) in the 900 × 600 canvas.
        let mut app = start_desktop(Root::of::<FitOptionsHost>())?;
        app.wait_for("init 1.00 @ 300,250")?;

        // Counting the hidden node grows the box to 300 × 600, which pins it
        // to the top edge.
        let mut with_hidden = start_desktop(Root::of::<FitOptionsWithHiddenHost>())?;
        with_hidden.wait_for("init 1.00 @ 300,0")?;

        Ok(())
    }

    /// An empty controller whose nodes load after the first layout, the way
    /// an app loading its document from `Init` does, with a user viewport
    /// write and a `fitView` prop toggle available as well.
    #[component]
    fn LateContentFitHost() -> impl IntoElement {
        let flow = Instance::new(Controller::new(ControllerConfig::default()));
        let fit_enabled = signal(true);
        let viewport_text = signal(format!(
            "vp {}",
            precise_viewport(flow.with(Controller::get_viewport))
        ));
        let stops = stored(Vec::<Stop>::new());
        let viewport_stop = flow.with(|controller| {
            let target = viewport_text;
            controller.on_viewport_change_native(move |next| {
                target.set(format!("vp {}", precise_viewport((*next).into())));
            })
        });
        stops.with(|stops| stops.push(viewport_stop));

        let load_flow = flow.clone();
        let user_flow = flow.clone();

        view().flex_1().child(
            nsh_flow_view()
                .controller(Some(ControllerHandle::new(flow)))
                .fit_view(move || fit_enabled.get())
                .fit_view_options(Some(FitViewOptions {
                    padding: Some(0.0),
                    include_hidden_nodes: None,
                    min_zoom: Some(0.5),
                    max_zoom: Some(1.0),
                    animate: None,
                }))
                .render_node(|node: &NodeRender| text(node.label.clone()))
                .child(
                    view()
                        .absolute()
                        .left(px(8.0))
                        .top(px(8.0))
                        .child(text(move || viewport_text.get()).test_id("vp")),
                )
                .child(
                    view()
                        .absolute()
                        .left(px(8.0))
                        .bottom(px(8.0))
                        .flex_row()
                        .gap_2()
                        .child(
                            button()
                                .test_id("load-late")
                                .on_press(move || {
                                    load_flow.with_mut(|controller| {
                                        controller.set_nodes(vec![
                                            ControllerNode {
                                                id: "a".to_owned(),
                                                x: 0.0,
                                                y: 0.0,
                                                width: Some(100.0),
                                                height: Some(100.0),
                                                label: Some("A".to_owned()),
                                                ..ControllerNode::default()
                                            },
                                            ControllerNode {
                                                id: "b".to_owned(),
                                                x: 200.0,
                                                y: 0.0,
                                                width: Some(100.0),
                                                height: Some(100.0),
                                                label: Some("B".to_owned()),
                                                ..ControllerNode::default()
                                            },
                                        ]);
                                    });
                                })
                                .child(text("Load late")),
                        )
                        .child(
                            button()
                                .test_id("user-view")
                                .on_press(move || {
                                    user_flow.with_mut(|controller| {
                                        controller.set_viewport(Viewport {
                                            x: 25.0,
                                            y: 15.0,
                                            zoom: 1.5,
                                        });
                                    });
                                })
                                .child(text("User view")),
                        )
                        .child(
                            button()
                                .test_id("cancel-fit")
                                .on_press(move || fit_enabled.set(false))
                                .child(text("Cancel fit")),
                        ),
                ),
        )
    }

    /// A controller-backed canvas whose nodes are present at mount, with
    /// `fitView` on, plus a viewport write and prop toggle to drive it.
    #[component]
    fn MountedFitOrderHost() -> impl IntoElement {
        let flow = Instance::new(Controller::new(ControllerConfig {
            initial_nodes: vec![
                selection_node("a", 0.0, 0.0, false),
                selection_node("b", 200.0, 0.0, false),
            ],
            ..ControllerConfig::default()
        }));
        let fit_enabled = signal(true);
        let init_text = signal("init -".to_owned());
        let changes_text = signal("changes:".to_owned());
        let stops = stored(Vec::<Stop>::new());
        let viewport_stop = flow.with(|controller| {
            let target = changes_text;
            controller.on_viewport_change_native(move |next| {
                target.update(|text| {
                    let _ = write!(text, " {}", precise_viewport((*next).into()));
                });
            })
        });
        stops.with(|stops| stops.push(viewport_stop));

        let user_flow = flow.clone();

        view().flex_1().child(
            nsh_flow_view()
                .controller(Some(ControllerHandle::new(flow)))
                .fit_view(move || fit_enabled.get())
                .fit_view_options(Some(FitViewOptions {
                    padding: Some(0.0),
                    include_hidden_nodes: None,
                    min_zoom: Some(0.5),
                    max_zoom: Some(1.0),
                    animate: None,
                }))
                .on_init(move |event: &InitEvent| {
                    init_text.set(format!(
                        "init {:.2} @ {:.0},{:.0}",
                        event.viewport.zoom, event.viewport.x, event.viewport.y
                    ));
                })
                .render_node(|node: &NodeRender| text(node.label.clone()))
                .child(
                    view()
                        .absolute()
                        .left(px(8.0))
                        .top(px(8.0))
                        .flex_col()
                        .child(text(move || init_text.get()).test_id("init"))
                        .child(text(move || changes_text.get()).test_id("changes")),
                )
                .child(
                    view()
                        .absolute()
                        .left(px(8.0))
                        .bottom(px(8.0))
                        .flex_row()
                        .gap_2()
                        .child(
                            button()
                                .test_id("user-view")
                                .on_press(move || {
                                    user_flow.with_mut(|controller| {
                                        controller.set_viewport(Viewport {
                                            x: 25.0,
                                            y: 15.0,
                                            zoom: 1.5,
                                        });
                                    });
                                })
                                .child(text("User view")),
                        )
                        .child(
                            button()
                                .test_id("fit-off")
                                .on_press(move || fit_enabled.set(false))
                                .child(text("Fit off")),
                        )
                        .child(
                            button()
                                .test_id("fit-on")
                                .on_press(move || fit_enabled.set(true))
                                .child(text("Fit on")),
                        ),
                ),
        )
    }

    #[test]
    fn late_content_fits_once_and_a_resize_keeps_the_viewport() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<LateContentFitHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        // The nodes arrive after the first layout: the pending fit frames
        // them as soon as they are placed, with no resize involved.
        app.press("id:load-late")?;
        app.wait_for("vp 300.00,250.00,1.0000")?;

        // A later resize does not run the mount fit again.
        app.set_viewport(nsh_core::Size::new(Points(800.0), Points(500.0)))?;
        app.wait(Duration::from_millis(300))?;
        app.wait_for("vp 300.00,250.00,1.0000")?;

        // A viewport the user set survives a resize too: the initial fit
        // already landed, so no resize can jump over the user's view.
        app.press("id:user-view")?;
        app.wait_for("vp 25.00,15.00,1.5000")?;
        app.set_viewport(nsh_core::Size::new(Points(900.0), Points(600.0)))?;
        app.wait(Duration::from_millis(300))?;
        app.wait_for("vp 25.00,15.00,1.5000")?;

        Ok(())
    }

    #[test]
    fn late_content_fit_overrides_a_viewport_written_before_it() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<LateContentFitHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        // A viewport written while the canvas is empty does not cancel the
        // queued mount fit (the reference's fitViewQueued behavior).
        app.press("id:user-view")?;
        app.wait_for("vp 25.00,15.00,1.5000")?;
        app.press("id:load-late")?;
        app.wait_for("vp 300.00,250.00,1.0000")?;

        Ok(())
    }

    #[test]
    fn a_fit_view_prop_change_cancels_the_queued_fit() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<LateContentFitHost>())?;
        app.wait_for("vp 0.00,0.00,1.0000")?;

        app.press("id:cancel-fit")?;
        app.press("id:load-late")?;
        app.wait(Duration::from_millis(300))?;

        app.wait_for("vp 0.00,0.00,1.0000")?;

        Ok(())
    }

    #[test]
    fn a_controller_mount_fit_lands_once_before_init() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<MountedFitOrderHost>())?;
        app.wait_for("init 1.00 @ 275,272")?;

        // Only the fitted viewport is reported: the effect does not preempt
        // the synchronous mount fit with an identity echo.
        app.wait_for("text:changes: 275.00,272.00,1.0000")?;

        // Once one-shot, a viewport write holds until the prop toggles off
        // and on, which queues one more fit (the reference's behavior).
        app.press("id:user-view")?;
        app.wait_for("text:changes: 275.00,272.00,1.0000 25.00,15.00,1.5000")?;
        app.press("id:fit-off")?;
        app.press("id:fit-on")?;
        app.wait_for("text:changes: 275.00,272.00,1.0000 25.00,15.00,1.5000 275.00,272.00,1.0000")?;

        Ok(())
    }

    #[test]
    fn attribution_position_moves_the_default_mark() -> Result<(), String> {
        let mut top_left = start_desktop(Root::of::<AttributionPositionHost>())?;
        top_left.wait_for("A")?;
        let moved = corner(&top_left, "text:nsh-flow")?;
        if moved.0 > 120.0 || moved.1 > 120.0 {
            return Err(format!("the mark must sit top-left; it is at {moved:?}"));
        }

        let mut bottom_right = start_desktop(Root::of::<DefaultAttributionHost>())?;
        bottom_right.wait_for("A")?;
        let default = corner(&bottom_right, "text:nsh-flow")?;
        if default.0 < 600.0 || default.1 < 400.0 {
            return Err(format!(
                "the default mark must sit bottom-right; it is at {default:?}"
            ));
        }

        Ok(())
    }

    /// An uncontrolled canvas: no controller, no node/edge props, defaults
    /// seeding the lists and the viewport.
    #[component]
    fn UncontrolledDefaultsHost() -> impl IntoElement {
        let init = signal("init -".to_owned());

        view().flex_1().child(
            nsh_flow_view()
                .default_nodes(vec![
                    NodeRender::new("a", 40.0, 60.0, "A"),
                    NodeRender::new("b", 300.0, 60.0, "B"),
                ])
                .default_edges(vec![EdgeRender {
                    id: "e1".to_owned(),
                    source: "a".to_owned(),
                    target: "b".to_owned(),
                    ..EdgeRender::default()
                }])
                .default_viewport(Some(Viewport {
                    x: 25.0,
                    y: 15.0,
                    zoom: 1.0,
                }))
                .render_node(|node: &NodeRender| text(node.label.clone()))
                .on_init(move |event: &InitEvent| {
                    init.set(format!(
                        "init {:.2} @ {:.0},{:.0}",
                        event.viewport.zoom, event.viewport.x, event.viewport.y
                    ));
                })
                .child(text(move || init.get())),
        )
    }

    /// A canvas with both a real node list and defaults: the prop wins.
    #[component]
    fn ControlledPropWinsHost() -> impl IntoElement {
        view().flex_1().child(
            nsh_flow_view()
                .nodes(vec![NodeRender::new("real", 40.0, 60.0, "Real")])
                .default_nodes(vec![
                    NodeRender::new("ignored", 40.0, 200.0, "Ignored"),
                    NodeRender::new("also-ignored", 40.0, 320.0, "Also ignored"),
                ])
                .render_node(|node: &NodeRender| text(node.label.clone())),
        )
    }

    /// A controller plus defaults: the controller wins.
    #[component]
    fn ControllerBeatsDefaultsHost() -> impl IntoElement {
        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: vec![ControllerNode {
                id: "ctl".to_owned(),
                x: 40.0,
                y: 60.0,
                width: Some(150.0),
                height: Some(56.0),
                label: Some("Controlled".to_owned()),
                ..Default::default()
            }],
            initial_edges: Vec::new(),
            viewport: None,
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));

        view().flex_1().child(
            nsh_flow_view()
                .controller(Some(ControllerHandle::new(flow)))
                .default_nodes(vec![NodeRender::new("seed", 40.0, 200.0, "Seeded")])
                .render_node(|node: &NodeRender| text(node.label.clone())),
        )
    }

    /// A seeded canvas whose `nodes` prop the app then writes, first with a
    /// real list, then empty.
    #[component]
    fn SeededTakeoverHost() -> impl IntoElement {
        let nodes = signal(Vec::<NodeRender>::new());

        view()
            .flex_1()
            .child(
                button()
                    .test_id("takeover-set")
                    .child(text("Set"))
                    .on_press(move || {
                        nodes.set(vec![NodeRender::new("real", 40.0, 60.0, "Real")]);
                    }),
            )
            .child(
                button()
                    .test_id("takeover-clear")
                    .child(text("Clear"))
                    .on_press(move || nodes.set(Vec::new())),
            )
            .child(
                nsh_flow_view()
                    .nodes(move || nodes.get())
                    .default_nodes(vec![NodeRender::new("seed", 40.0, 60.0, "Seeded")])
                    .render_node(|node: &NodeRender| text(node.label.clone())),
            )
    }

    #[test]
    fn a_controller_wins_over_the_defaults() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<ControllerBeatsDefaultsHost>())?;
        app.wait_for("Controlled")?;

        let texts = app.screen().texts();
        if texts.contains(&"Seeded") {
            return Err(format!(
                "defaults must not seed a controller-backed canvas; got {texts:?}"
            ));
        }

        Ok(())
    }

    #[test]
    fn an_app_write_takes_a_seeded_canvas_over() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SeededTakeoverHost>())?;
        app.wait_for("Seeded")?;

        app.press("id:takeover-set")?;
        app.wait_for("Real")?;

        // From the takeover on, an empty prop clears the canvas.
        app.press("id:takeover-clear")?;
        app.wait_until("the clear to land", Duration::from_secs(1), |screen| {
            !screen.texts().contains(&"Real")
        })?;

        Ok(())
    }

    #[test]
    fn defaults_seed_an_uncontrolled_canvas() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<UncontrolledDefaultsHost>())?;

        // The default viewport is the initial one.
        app.wait_for("init 1.00 @ 25,15")?;
        app.wait_for("A")?;

        // A drag commits into the canvas's own list: the node moves by the
        // gesture's flow delta, even though no node prop changed.
        let before = corner(&app, "label:node a")?;
        app.drag(
            "label:node a",
            point(px(40.0), px(20.0)),
            DragOptions::default(),
        )?;
        let after = corner(&app, "label:node a")?;

        assert_offset(before, after, (40.0, 20.0), "the dragged node")?;

        Ok(())
    }

    #[test]
    fn a_nodes_prop_wins_over_the_defaults() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<ControlledPropWinsHost>())?;
        app.wait_for("Real")?;

        let texts = app.screen().texts();
        if texts.contains(&"Ignored") || texts.contains(&"Also ignored") {
            return Err(format!(
                "defaults must not seed a controlled canvas; got {texts:?}"
            ));
        }

        Ok(())
    }

    #[test]
    fn a_built_in_node_kind_draws_its_own_handles() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<BuiltInKindHost>())?;
        app.wait_for("Input")?;

        let screen = app.screen();

        // An input node serves as a source only.
        if !screen.matches("label:handle in source default")? {
            return Err("an input node must draw a source handle".to_owned());
        }
        if screen.matches("label:handle in target default")? {
            return Err("an input node must not draw a target handle".to_owned());
        }

        // An output node is the mirror image.
        if !screen.matches("label:handle out target default")? {
            return Err("an output node must draw a target handle".to_owned());
        }
        if screen.matches("label:handle out source default")? {
            return Err("an output node must not draw a source handle".to_owned());
        }

        // A group is a bare container.
        if screen.matches("label:handle grp source default")?
            || screen.matches("label:handle grp target default")?
        {
            return Err("a group node must draw no handle".to_owned());
        }

        // The default kind, and an unknown one falling back to it, draw both.
        for id in ["plain", "mystery"] {
            if !screen.matches(&format!("label:handle {id} source default"))?
                || !screen.matches(&format!("label:handle {id} target default"))?
            {
                return Err(format!("node {id} must draw both handles"));
            }
        }

        Ok(())
    }

    /// A hidden group with a visible child, and a visible group with a hidden
    /// child.
    #[component]
    fn HiddenSubflowHost() -> impl IntoElement {
        let mut hidden_group = subflow_node("h", 100.0, 60.0, None);
        hidden_group.hidden = true;
        let visible_child = subflow_node("hc", 20.0, 20.0, Some("h"));

        let shown_group = subflow_node("s", 400.0, 60.0, None);
        let mut hidden_child = subflow_node("sc", 20.0, 20.0, Some("s"));
        hidden_child.hidden = true;

        view().flex_1().child(
            nsh_flow_view()
                .nodes(vec![hidden_group, visible_child, shown_group, hidden_child])
                .render_node(|node: &NodeRender| text(node.label.clone())),
        )
    }

    #[test]
    fn a_visible_child_does_not_draw_its_hidden_parent() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<HiddenSubflowHost>())?;
        app.wait_for("HC")?;

        let texts = app.screen().texts();

        if texts.contains(&"H") {
            return Err(format!(
                "a hidden parent draws nothing even with a visible child; got {texts:?}"
            ));
        }

        if !texts.contains(&"S") {
            return Err(format!("the visible group mounts; got {texts:?}"));
        }

        if texts.contains(&"SC") {
            return Err(format!(
                "a hidden child under a visible group stays out; got {texts:?}"
            ));
        }

        Ok(())
    }

    #[test]
    fn an_expanding_parent_grows_to_hold_its_child() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SubflowHost>())?;
        app.wait_for("X")?;

        // The child sits 150 points into the group and is 150 wide, so the
        // group's box reaches 300 points even though it declares 100.
        let (width, _) = layout_size(&app, "label:node x")?;

        if (width - 300.0).abs() > 0.6 {
            return Err(format!(
                "the expanding group must be 300 wide; it is {width}"
            ));
        }

        Ok(())
    }

    #[test]
    fn a_node_origin_offsets_its_box() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<NodeOriginHost>())?;
        app.wait_for("A")?;

        let centered = corner(&app, "label:node a")?;
        let corner_node = corner(&app, "label:node b")?;
        let overriding = corner(&app, "label:node c")?;

        // The global half origin centers `a` on (200, 140), which is exactly
        // where `b` puts its corner.
        if (centered.0 - corner_node.0).abs() > 0.6 || (centered.1 - corner_node.1).abs() > 0.6 {
            return Err(format!(
                "a centered node must box at its center minus half its size; {centered:?} vs {corner_node:?}"
            ));
        }

        // `c` overrides the global origin and keeps its corner.
        let offset = (overriding.0 - centered.0, overriding.1 - centered.1);
        if (offset.0 - 75.0).abs() > 0.6 || (offset.1 - 28.0).abs() > 0.6 {
            return Err(format!(
                "a node's own origin must override the global one; got {offset:?}"
            ));
        }

        Ok(())
    }

    /// What the sub-flow controller host demonstrates.
    #[derive(Clone, Copy, PartialEq)]
    enum SubflowMode {
        /// A child clamped by its parent's box.
        Drag,

        /// A subtree with a node that forbids deletion.
        Delete,

        /// A group whose left and top edges can be resized.
        Resize,

        /// A group dragged whole, with a child that must follow it.
        Move,
    }

    /// A parent id and a box, with every other node field at its default.
    fn group_node(
        id: &str,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        parent: Option<&str>,
    ) -> ControllerNode {
        ControllerNode {
            id: id.to_owned(),
            x,
            y,
            width: Some(width),
            height: Some(height),
            label: Some(id.to_uppercase()),
            parent_id: parent.map(str::to_owned),
            ..Default::default()
        }
    }

    fn build_subflow_controller_host(mode: SubflowMode) -> impl IntoElement {
        let nodes = match mode {
            SubflowMode::Drag => vec![
                group_node("p", 100.0, 60.0, 200.0, 100.0, None),
                ControllerNode {
                    extent: Some(crate::core::elements::NodeExtent::Parent),
                    ..group_node("c", 10.0, 10.0, 150.0, 56.0, Some("p"))
                },
            ],
            SubflowMode::Delete => vec![
                group_node("p", 100.0, 60.0, 200.0, 100.0, None),
                group_node("c1", 10.0, 10.0, 150.0, 56.0, Some("p")),
                group_node("c2", 5.0, 5.0, 150.0, 56.0, Some("c1")),
                ControllerNode {
                    deletable: Some(false),
                    ..group_node("x", 400.0, 60.0, 150.0, 56.0, Some("p"))
                },
                group_node("y", 5.0, 5.0, 150.0, 56.0, Some("x")),
            ],
            SubflowMode::Resize => vec![
                group_node("p", 100.0, 60.0, 200.0, 200.0, None),
                group_node("c", 40.0, 40.0, 60.0, 40.0, Some("p")),
            ],
            SubflowMode::Move => vec![
                group_node("p", 100.0, 60.0, 400.0, 300.0, None),
                group_node("c", 350.0, 240.0, 150.0, 56.0, Some("p")),
            ],
        };

        let flow = Instance::new(Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: nodes,
            initial_edges: Vec::new(),
            viewport: Some(Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            }),
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        }));

        let positions = signal(position_readout(&flow.with(Controller::get_nodes)));
        let deleted = signal("deleted -".to_owned());
        let stops = stored(Vec::<Stop>::new());

        let update_stop = flow.with(move |controller| {
            controller.on_nodes_change_native(move |nodes| positions.set(position_readout(nodes)))
        });
        stops.with(|stops| stops.push(update_stop));

        view()
            .flex_1()
            .child(text(move || positions.get()).test_id("subflow-positions"))
            .child(text(move || deleted.get()).test_id("subflow-deleted"))
            .child(
                nsh_flow_view()
                    .controller(Some(ControllerHandle::new(flow)))
                    .delete_key_code(Some(KeySpec::single("Backspace")))
                    .render_node(move |node: &NodeRender| {
                        let mut content = view();

                        if mode == SubflowMode::Resize && node.id == "p" {
                            content = content
                                .child(nsh_flow_node_resizer().node_id(Some(node.id.clone())));
                        }

                        content.child(text(node.label.clone())).into_element()
                    })
                    .on_nodes_delete(move |event: &NodesDeleteEvent| {
                        let ids: Vec<&str> =
                            event.nodes.iter().map(|node| node.id.as_str()).collect();
                        deleted.set(format!("deleted {}", ids.join(",")));
                    }),
            )
    }

    #[component]
    fn SubflowDragHost() -> impl IntoElement {
        build_subflow_controller_host(SubflowMode::Drag)
    }

    #[component]
    fn SubflowDeleteHost() -> impl IntoElement {
        build_subflow_controller_host(SubflowMode::Delete)
    }

    #[component]
    fn SubflowResizeHost() -> impl IntoElement {
        build_subflow_controller_host(SubflowMode::Resize)
    }

    #[component]
    fn SubflowMoveHost() -> impl IntoElement {
        build_subflow_controller_host(SubflowMode::Move)
    }

    #[test]
    fn dragging_a_child_past_its_parent_commits_at_the_parent_edge() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SubflowDragHost>())?;
        app.wait_for("p 100,60; c 10,10")?;

        app.drag(
            "label:node c",
            point(px(300.0), px(300.0)),
            DragOptions::default(),
        )?;
        app.wait_until(
            "the clamped child position to reach the controller",
            Duration::from_secs(1),
            |screen| screen.texts().contains(&"p 100,60; c 50,44"),
        )?;

        Ok(())
    }

    #[test]
    fn deleting_a_group_removes_its_subtree_but_not_an_undeletable_node() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SubflowDeleteHost>())?;
        app.wait_for("p 100,60; c1 10,10; c2 5,5; x 400,60; y 5,5")?;

        // p is 200x100; c1 sits at (10,10) size 150x56 and c2 nests inside it,
        // covering (15,15)-(165,71) in p-local coords. The default center press
        // lands on c2, which the 0.9 harness rejects as covered, so press p's
        // bottom-right corner instead: inside p, clear of both children.
        app.press_at("label:node p", point(px(180.0), px(85.0)))?;
        app.press_key("backspace")?;

        app.wait_until(
            "the cascade delete to reach the controller",
            Duration::from_secs(1),
            |screen| screen.texts().contains(&"x 400,60; y 5,5"),
        )?;
        app.wait_for("deleted p,c1,c2")?;

        Ok(())
    }

    #[test]
    fn resizing_a_group_from_its_corner_keeps_its_children_in_place() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SubflowResizeHost>())?;
        app.wait_for("p 100,60; c 40,40")?;

        app.drag(
            "id:resize-p-handle-top-left",
            point(px(-40.0), px(-20.0)),
            DragOptions::default(),
        )?;

        // The group's corner moves to (60, 40); its child keeps its flow
        // position, so its relative position becomes (80, 60).
        app.wait_until(
            "the child's compensating position to reach the controller",
            Duration::from_secs(1),
            |screen| screen.texts().contains(&"p 60,40; c 80,60"),
        )?;

        Ok(())
    }

    #[test]
    fn moving_a_parent_moves_its_child_without_writing_it() -> Result<(), String> {
        let mut app = start_desktop(Root::of::<SubflowMoveHost>())?;
        app.wait_for("p 100,60; c 350,240")?;

        let before = corner(&app, "label:node c")?;

        app.drag(
            "label:node p",
            point(px(40.0), px(20.0)),
            DragOptions::default(),
        )?;
        app.wait_until(
            "the parent move to reach the controller",
            Duration::from_secs(1),
            |screen| screen.texts().contains(&"p 140,80; c 350,240"),
        )?;

        let after = corner(&app, "label:node c")?;
        assert_offset(before, after, (40.0, 20.0), "the child")?;

        Ok(())
    }

    #[test]
    fn controller_queries_resolve_a_child_against_its_parent() {
        let flow = Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: vec![
                group_node("p", 100.0, 60.0, 200.0, 100.0, None),
                group_node("c", 20.0, 30.0, 150.0, 56.0, Some("p")),
            ],
            initial_edges: Vec::new(),
            viewport: None,
            min_zoom: None,
            max_zoom: None,
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        });

        assert_eq!(
            flow.measure(vec!["c".to_owned()]),
            vec![Rect {
                x: 120.0,
                y: 90.0,
                width: 150.0,
                height: 56.0,
            }],
            "measure must report the child's flow-space box"
        );

        let inside = Rect {
            x: 125.0,
            y: 95.0,
            width: 1.0,
            height: 1.0,
        };
        let hits = flow.get_intersecting_nodes_in(inside, Some(true));
        assert!(
            hits.iter().any(|node| node.id == "c"),
            "a query must find the child where it is drawn"
        );
        assert!(
            flow.is_node_intersecting("c".to_owned(), inside, Some(true)),
            "the single-node query must resolve the parent too"
        );
    }
}

#[cfg(test)]
mod theme_tests {
    use nsh_base::Theme;

    #[test]
    fn the_baseline_theme_parses_and_leaves_nothing_out() {
        let (theme, ignored) = Theme::from_json_lenient(include_str!("../themes/default.json"))
            .expect("the baseline theme is valid JSON");

        assert!(
            ignored.is_empty(),
            "the baseline theme sets values NSH cannot read: {ignored:?}",
        );
        assert_eq!(
            theme.radius,
            nsh_core::geometry::px(8.0),
            "the baseline theme's radius must apply",
        );

        // Every role in the file differs from nsh's default, so a deleted
        // line shows up here; `ignored.is_empty()` alone would not catch it.
        let baseline = Theme::default();
        for (role, themed, default) in [
            ("background", theme.background, baseline.background),
            ("foreground", theme.foreground, baseline.foreground),
            ("border", theme.border, baseline.border),
            ("muted", theme.muted, baseline.muted),
            (
                "muted-foreground",
                theme.muted_foreground,
                baseline.muted_foreground,
            ),
        ] {
            assert_ne!(themed, default, "the baseline theme must override `{role}`");
        }
    }
}
