//! The canvas: one `NshFlowView` with every overlay the library ships, the
//! node/edge registries, and the full event wiretap.

use nsh_base::theme;
use nsh_core::JsonValue;
use nsh_core::element::Color;
use nsh_core::prelude::*;
use nsh_flow::components::overlays::{
    nsh_flow_attribution, nsh_flow_edge_label_renderer, nsh_flow_edge_toolbar,
    nsh_flow_node_toolbar, nsh_flow_panel,
};
use nsh_flow::{
    AriaLabelConfig, AuxClickButton, BackgroundVariant, BeforeDelete, ConnectionLineRender,
    ConnectionLineStyle, ConnectionRule, ControllerHandle, DefaultEdgeOptions, EdgeKind,
    EdgeMarker, EdgeRender, ErrorHandler, Extent, FitViewOptions, FlowError, HandleType, KeySpec,
    MarkerType, NodeRender, PanelPosition, Point, ResizeHandler, ShouldResize, nsh_flow_background,
    nsh_flow_control_button, nsh_flow_controls, nsh_flow_edge_type, nsh_flow_mini_map,
    nsh_flow_node_resize_control, nsh_flow_node_resizer, nsh_flow_node_type, nsh_flow_view,
};

use crate::catalog::{EdgeRoute, node_kind};
use crate::events::EventCategory;
use crate::node_views::node_card;
use crate::run::{RunStatus, start_run};
use crate::state::{
    EdgeToolbarAnchor, FIT_PADDING, NODE_EXTENT, NodeToolbarAnchor, format_viewport,
};
use crate::ui::chrome::{BadgeTone, badge};
use crate::ui::controls::{ButtonVariant, ControlSize, icon_button_plain};
use crate::ui::icon::{IconName, icon};

// The custom edge type's content, placed at the edge's label point.
fn edge_tag(edge: &EdgeRender) -> AnyElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().popover)
        .px(px(6.0))
        .py(px(2.0))
        .shadow_sm()
        .text_color(move || theme().muted_foreground)
        .child(icon(IconName::Route, 10.0))
        .child(
            text(SharedString::from(edge.label.clone().unwrap_or_else(
                || {
                    edge.kind.map_or_else(
                        || "wire".to_owned(),
                        |kind| EdgeRoute::from_edge_kind(kind).as_str().to_owned(),
                    )
                },
            )))
            .text_xs()
            .text_color(move || theme().popover_foreground),
        )
        .into_element()
}

// A flow-space badge beside the selected edge's source node, drawn through
// the edge label renderer. `dynamic` rebuilds it on the selection or the
// source node's move, at the same coordinates the TSX bindings compute.
fn edge_annotation() -> impl IntoElement {
    dynamic(|| {
        let _store = crate::state::store();
        let Some(edge) = crate::state::store().selected_edge() else {
            return view().into_element();
        };
        let Some(source) = crate::state::store().node_by_id(&edge.source) else {
            return view().into_element();
        };

        let left = source.x + source.width.unwrap_or(150.0) + 8.0;
        let top = source.y + source.height.unwrap_or(56.0) / 2.0 - 8.0;

        untracked(|| {
            view()
                .absolute()
                .left(px(left as f32))
                .top(px(top as f32))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .rounded(move || theme().radius)
                        .border_1()
                        .border_color(move || theme().primary.opacity(0.3))
                        .bg(move || theme().primary.opacity(0.1))
                        .px(px(6.0))
                        .py(px(2.0))
                        .child(
                            text(SharedString::from(edge.id.clone()))
                                .text_xs()
                                .text_color(move || theme().primary),
                        ),
                )
                .into_element()
        })
    })
}

fn canvas_status() -> impl IntoElement {
    let _store = crate::state::store();

    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            text(move || {
                let stats = crate::state::store().stats();
                SharedString::from(format!("{} n · {} e", stats.nodes, stats.edges))
            })
            .text_xs()
            .tabular_nums()
            .text_color(move || theme().foreground),
        )
        .child(view().h(px(12.0)).w(px(1.0)).bg(move || theme().border))
        .child(
            text(move || {
                SharedString::from(format_viewport(&crate::state::store().viewport.get()))
            })
            .text_xs()
            .tabular_nums()
            .text_color(move || theme().muted_foreground),
        )
        .child(when(
            move || crate::state::store().run_status.get() != RunStatus::Idle,
            move || {
                badge(
                    move || {
                        format!(
                            "run {}/{}",
                            crate::state::store().run_step.get(),
                            crate::state::store().run_order.with(|order| order.len())
                        )
                    },
                    BadgeTone::Primary,
                )
            },
        ))
}

fn node_quick_actions() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(icon_button_plain(
            IconName::Copy,
            "Duplicate node",
            ButtonVariant::Ghost,
            ControlSize::Sm,
            || crate::state::store().duplicate_selected(),
        ))
        .child(icon_button_plain(
            IconName::Play,
            "Run from node",
            ButtonVariant::Ghost,
            ControlSize::Sm,
            || {
                if let Some(id) = crate::state::store().selected_node().map(|node| node.id) {
                    start_run(Some(&id));
                }
            },
        ))
        .child(icon_button_plain(
            IconName::Trash2,
            "Delete node",
            ButtonVariant::Danger,
            ControlSize::Sm,
            || crate::state::store().delete_selected(),
        ))
}

fn edge_quick_actions() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(icon_button_plain(
            IconName::ArrowRightLeft,
            "Reverse edge",
            ButtonVariant::Ghost,
            ControlSize::Sm,
            || {
                if let Some(id) = crate::state::store().selected_edge().map(|edge| edge.id) {
                    crate::state::store().reverse_edge(&id);
                }
            },
        ))
        .child(icon_button_plain(
            IconName::Route,
            "Cycle route",
            ButtonVariant::Ghost,
            ControlSize::Sm,
            || {
                let _store = crate::state::store();
                let Some(edge) = crate::state::store().selected_edge() else {
                    return;
                };

                let order = [
                    EdgeKind::Bezier,
                    EdgeKind::Straight,
                    EdgeKind::Step,
                    EdgeKind::SmoothStep,
                    EdgeKind::SimpleBezier,
                ];
                let at = order
                    .iter()
                    .position(|kind| *kind == edge.kind.unwrap_or(EdgeKind::Bezier))
                    .unwrap_or(0);
                let next = order[(at + 1) % order.len()];

                let patch = nsh_flow::ControllerEdgePatch {
                    kind: next.into(),
                    ..Default::default()
                };
                crate::state::store().update_edge_field(&edge.id, patch);
            },
        ))
        .child(icon_button_plain(
            IconName::Trash2,
            "Delete edge",
            ButtonVariant::Danger,
            ControlSize::Sm,
            || crate::state::store().delete_selected(),
        ))
}

// A custom connection-preview renderer for the demo toggle: a dotted
// trail from the source anchor to the live pointer, straight regardless
// of the configured line kind, with a ring at the pointer end whose ink
// follows whether a drop there would connect.
fn custom_preview_line(render: &ConnectionLineRender) -> AnyElement {
    let mut line = view().absolute().left(px(0.0)).top(px(0.0));

    for index in 0..25 {
        let t = index as f64 / 24.0;
        let x = render.from.x + (render.to.x - render.from.x) * t;
        let y = render.from.y + (render.to.y - render.from.y) * t;

        line = line.child(
            view()
                .absolute()
                .left(px((x - 3.0) as f32))
                .top(px((y - 3.0) as f32))
                .w(px(6.0))
                .h(px(6.0))
                .rounded_full()
                .bg(if render.valid {
                    move || theme().primary
                } else {
                    move || theme().muted_foreground
                }),
        );
    }

    line.child(
        view()
            .absolute()
            .left(px((render.to.x - 6.0) as f32))
            .top(px((render.to.y - 6.0) as f32))
            .w(px(12.0))
            .h(px(12.0))
            .rounded_full()
            .border_2()
            .border_color(if render.valid {
                move || theme().primary
            } else {
                move || theme().muted_foreground
            })
            .bg(if render.valid {
                move || theme().primary.opacity(0.3)
            } else {
                || nsh_core::element::AdaptiveColor::TRANSPARENT
            }),
    )
    .into_element()
}

/// The studio canvas wrapper: the laid-out frame the canvas reports its
/// size from, around a `dynamic` that rebuilds the flow view when the
/// custom connection-line toggle flips (see `flow_view`).
pub(crate) fn canvas() -> impl IntoElement {
    view()
        .test_id("flow-canvas")
        .min_w(px(320.0))
        .min_h(px(0.0))
        .flex_1()
        .flex_col()
        .overflow_hidden()
        .bg(move || theme().background)
        .on_layout(
            move |bounds: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                crate::state::store().set_canvas_size(
                    f64::from(bounds.size.width.0),
                    f64::from(bounds.size.height.0),
                );
            },
        )
        .child(dynamic(|| {
            let custom_line = crate::state::store().custom_connection_line.get();
            untracked(|| flow_view(custom_line))
        }))
}

/// The one controlled flow view, with every overlay the library ships and
/// the full event wiretap. `custom_line` installs the dotted preview
/// renderer; without it the built-in dashed line draws. Label collision is
/// opt-in: `None` keeps built-in labels on their route midpoint, Hide moves
/// colliding labels along the route or drops them, and Dodge also offsets
/// them beside it; the Demos tab's crowded labels action seeds a colliding
/// set so the choices can be compared in the Canvas tab.
#[expect(
    clippy::field_reassign_with_default,
    reason = "FitViewOptions is non-exhaustive; its fields are set on the default"
)]
fn flow_view(custom_line: bool) -> impl IntoElement {
    let store = crate::state::store();

    // The status panel's position is a live option; every other prop below
    // is bound the same way, so the Canvas tab drives the view at once.
    let mut flow = nsh_flow_view()
                .controller(Some(ControllerHandle::new(crate::state::store().controller.clone())))
                .flex_1()
                .min_h(px(0.0))
                .fit_view(true)
                // Ease the mount fit into the graph like the Fit button;
                // reduced motion lands it at once. The library's
                // fitViewOptions.animate.
                .fit_view_options(Some({
                    let mut options = FitViewOptions::default();
                    options.padding = Some(FIT_PADDING);
                    options.min_zoom = Some(0.2);
                    options.max_zoom = Some(1.2);
                    options.animate = Some(true);
                    options
                }))
                // Zoom range, node origin and press thresholds are mount-time
                // constants here: they state the studio's current effective
                // defaults (the controller's 0.2–2.5 range, top-left origin, a
                // 1-point press slop) explicitly, so the readout matches the view.
                .min_zoom(Some(0.2))
                .max_zoom(Some(2.5))
                .node_origin(Some(Point { x: 0.0, y: 0.0 }))
                .node_drag_threshold(1.0)
                .pane_drag_threshold(1.0)
                .connection_drag_threshold(1.0)
                .render_node(|node: &NodeRender| node_card(node))
                .snap_to_grid(move || crate::state::store().snap_enabled.get())
                .snap_grid(Some(Point { x: 16.0, y: 16.0 }))
                .node_extent(move || {
                    store
                        .extent_enabled
                        .get()
                        .then_some(Extent::Rect(NODE_EXTENT))
                })
                .only_render_visible_elements(move || crate::state::store().culling.get())
                .interactive(move || crate::state::store().interactive.get())
                .nodes_draggable(move || crate::state::store().nodes_draggable.get())
                .nodes_connectable(move || crate::state::store().nodes_connectable.get())
                .elements_selectable(move || crate::state::store().elements_selectable.get())
                .pan_on_drag(move || crate::state::store().pan_on_drag.get())
                .selection_mode(move || crate::state::store().selection_mode.get())
                .selection_on_drag(move || crate::state::store().selection_on_drag.get())
                .pan_on_scroll(move || crate::state::store().pan_on_scroll.get())
                // Wheel-pan speed, pinch zoom, viewport animation and
                // select-on-drag are live interaction switches: the Canvas tab
                // flips them and the very next gesture follows, no remount.
                // Pinch off->on needs a remount on native-visual platforms
                // (the pinch binding is built once at mount).
                .pan_on_scroll_speed(move || crate::state::store().pan_on_scroll_speed.get())
                .zoom_on_scroll(move || crate::state::store().zoom_on_scroll.get())
                .zoom_on_pinch(move || crate::state::store().zoom_on_pinch.get())
                .zoom_on_double_click(move || crate::state::store().zoom_on_double_click.get())
                .animate_viewport(move || crate::state::store().animate_viewport.get())
                .select_nodes_on_drag(move || crate::state::store().select_nodes_on_drag.get())
                .z_index_mode(move || crate::state::store().z_index_mode.get())
                .elevate_nodes_on_select(move || crate::state::store().elevate_nodes.get())
                .elevate_edges_on_select(move || crate::state::store().elevate_edges.get())
                .animated_dash_frame_rate(move || crate::state::store().dash_frame_rate.get())
                .label_collision(move || crate::state::store().label_collision.get())
                .connection_rule(move || {
                    Some(ConnectionRule {
                        mode: Some(crate::state::store().connection_mode.get()),
                        max_connections: Some(
                            crate::state::store().max_connections.get().clamp(0.0, f64::MAX) as u32,
                        ),
                        allow_cycles: Some(crate::state::store().allow_cycles.get()),
                        source_kinds: None,
                        target_kinds: None,
                    })
                })
                .connection_radius(move || Some(crate::state::store().connection_radius.get()))
                .reconnect_radius(move || Some(crate::state::store().reconnect_radius.get()))
                .pan_on_scroll_mode(move || crate::state::store().pan_on_scroll_mode.get())
                .translate_extent(move || {
                    store
                        .translate_extent_on
                        .get()
                        .then_some(Extent::Rect(NODE_EXTENT))
                })
                .delete_key_code(move || Some(key_code(&crate::state::store().delete_key_code.get(), "Backspace")))
                .selection_key_code(move || Some(key_code(&crate::state::store().selection_key_code.get(), "Shift")))
                .multi_selection_key_code(move || {
                    Some(key_code(
                        &crate::state::store().multi_selection_key_code.get(),
                        default_multi_selection_key(),
                    ))
                })
                // Keyboard focus stops and the wheel-activation modifiers: an
                // empty activation key stays unset (wheel always zooms/pans),
                // while a typed key gates the matching wheel gesture to it.
                .nodes_focusable(move || crate::state::store().nodes_focusable.get())
                .edges_focusable(move || crate::state::store().edges_focusable.get())
                .disable_keyboard_a11y(move || crate::state::store().disable_keyboard_a11y.get())
                .auto_pan_on_node_focus(move || crate::state::store().auto_pan_on_node_focus.get())
                .zoom_activation_key_code(move || {
                    activation_key(&crate::state::store().zoom_activation_key_code.get())
                })
                .pan_activation_key_code(move || {
                    activation_key(&crate::state::store().pan_activation_key_code.get())
                })
                .connect_on_click(move || crate::state::store().connect_on_click.get())
                .edges_reconnectable(move || crate::state::store().edges_reconnectable.get())
                .live_tracking(move || crate::state::store().live_tracking.get())
                .auto_pan_on_node_drag(move || crate::state::store().auto_pan_on_node_drag.get())
                .auto_pan_on_connect(move || crate::state::store().auto_pan_on_connect.get())
                .auto_pan_on_selection(move || crate::state::store().auto_pan_on_selection.get())
                // One speed for every auto-pan gesture, and the edge hit width
                // that decides how near a press must land to grab an edge.
                .auto_pan_speed(move || Some(crate::state::store().auto_pan_speed.get()))
                .edge_interaction_width(move || {
                    Some(crate::state::store().edge_interaction_width.get())
                })
                .connection_line_kind(move || crate::state::store().connection_line_kind.get())
                .connection_line_style(Some(ConnectionLineStyle {
                    color: None,
                    width: None,
                    dashed: true,
                }))
                // Empty strings fall back to the marker token / no container
                // class, so the default ink and line look are unchanged.
                .default_marker_color(move || {
                    non_empty_string(&crate::state::store().default_marker_color.get())
                })
                .connection_line_container_class(move || {
                    non_empty_string(
                        &crate::state::store().connection_line_container_class.get(),
                    )
                })
                .default_edge_options(Some(DefaultEdgeOptions {
                    kind: None,
                    path_options: None,
                    marker_start: None,
                    marker_end: Some(EdgeMarker {
                        kind: MarkerType::ArrowClosed,
                        color: None,
                        width: None,
                        height: None,
                        stroke_width: None,
                    }),
                    animated: None,
                    selectable: None,
                    deletable: None,
                }))
                .aria_label_config(Some(AriaLabelConfig {
                    flow: Some("Flow Studio canvas".to_owned()),
                    node_toolbar: Some("Node actions".to_owned()),
                    edge_toolbar: Some("Edge actions".to_owned()),
                    ..AriaLabelConfig::default()
                }))
                // Built-in attribution only when the Chrome toggle asks for it;
                // otherwise the custom mark below stays the default visual.
                .attribution(move || crate::state::store().built_in_attribution.get())
                .attribution_position(move || {
                    Some(crate::state::store().attribution_position.get())
                })
                .before_delete(BeforeDelete::native({
                    let _store = store.clone();
                    move |set: &nsh_flow::DeleteSet| crate::state::store().decide_delete(set)
                }))
                .on_error(ErrorHandler::native(|error: &FlowError| {
                    crate::events::record_event(
                        EventCategory::System,
                        "error",
                        &format!("{} {}", error.id, error.message),
                    );
                }))
                .on_move_start(|event: &nsh_flow::MoveEvent| {
                    crate::state::store().note_viewport_gesture();
                    crate::state::store().record_verbose(
                        EventCategory::Viewport,
                        "move start",
                        &format_viewport(&event.viewport),
                    );
                })
                .on_move(|event: &nsh_flow::MoveEvent| {
                    // A drag reports its live position per frame; the
                    // inspector follows the move instead of waiting for the
                    // commit.
                    crate::state::store().viewport.set(event.viewport);
                    crate::state::store().record_verbose(
                        EventCategory::Viewport,
                        "move",
                        &format_viewport(&event.viewport),
                    );
                })
                .on_move_end(|event: &nsh_flow::MoveEvent| {
                    crate::events::record_event(
                        EventCategory::Viewport,
                        "move end",
                        &format_viewport(&event.viewport),
                    );
                })
                .on_pane_press(|event: &nsh_flow::PaneEvent| {
                    pos_event(EventCategory::Viewport, "pane press", event.position);
                })
                .on_pane_context_menu(|event: &nsh_flow::PaneEvent| {
                    pos_event(EventCategory::Viewport, "pane menu", event.position);
                })
                .on_pane_scroll(|event: &nsh_flow::PaneScrollEvent| {
                    crate::state::store().record_verbose(
                        EventCategory::Viewport,
                        "pane scroll",
                        &event.delta.y.round().to_string(),
                    );
                })
                .on_pane_mouse_enter(|event: &nsh_flow::PaneEvent| {
                    crate::state::store().record_verbose(
                        EventCategory::Viewport,
                        "pane enter",
                        &point_text(event.position),
                    );
                })
                .on_pane_mouse_leave(|event: &nsh_flow::PaneEvent| {
                    crate::state::store().record_verbose(
                        EventCategory::Viewport,
                        "pane leave",
                        &point_text(event.position),
                    );
                })
                .on_pane_mouse_move(|event: &nsh_flow::PaneEvent| {
                    crate::state::store().record_verbose(
                        EventCategory::Viewport,
                        "pane move",
                        &point_text(event.position),
                    );
                })
                // A non-primary button click: filed under its target (pane,
                // node or edge) with the button and flow position, like the
                // context-menu wiretap lines but for middle/back/forward clicks.
                .on_aux_click(|event: &nsh_flow::AuxClickEvent| {
                    let (category, target) = if let Some(node) = &event.node {
                        (EventCategory::Node, format!("node {}", node.id))
                    } else if let Some(edge) = &event.edge {
                        (EventCategory::Edge, format!("edge {}", edge.id))
                    } else {
                        (EventCategory::Viewport, "pane".to_owned())
                    };
                    let button = match event.button {
                        AuxClickButton::Right => "right",
                        AuxClickButton::Middle => "middle",
                        AuxClickButton::Back => "back",
                        AuxClickButton::Forward => "forward",
                        _ => "other",
                    };
                    let native = event.native_button.map_or_else(
                        || "-".to_owned(),
                        |value| value.to_string(),
                    );
                    crate::events::record_event(
                        category,
                        "aux click",
                        &format!(
                            "{button} native {native} {target} @ {}",
                            point_text(event.position)
                        ),
                    );
                })
                .on_node_click(|event: &nsh_flow::NodePointerEvent| {
                    crate::events::record_event(EventCategory::Node, "click", &event.node.id);
                })
                .on_node_double_click(|event: &nsh_flow::NodePointerEvent| {
                    crate::events::record_event(
                        EventCategory::Node,
                        "double click",
                        &event.node.id,
                    );
                })
                .on_node_context_menu(|event: &nsh_flow::NodeContextMenuEvent| {
                    crate::events::record_event(
                        EventCategory::Node,
                        "context menu",
                        &format!("{} @ {}", event.node.id, point_text(event.position)),
                    );
                })
                .on_node_mouse_enter(|event: &nsh_flow::NodePointerEvent| {
                    crate::state::store().record_verbose(EventCategory::Node, "mouse enter", &event.node.id);
                })
                .on_node_mouse_leave(|event: &nsh_flow::NodePointerEvent| {
                    crate::state::store().record_verbose(EventCategory::Node, "mouse leave", &event.node.id);
                })
                .on_node_mouse_move(|event: &nsh_flow::NodePointerEvent| {
                    crate::state::store().record_verbose(EventCategory::Node, "mouse move", &event.node.id);
                })
                .on_edge_click(|event: &nsh_flow::EdgePointerEvent| {
                    crate::events::record_event(EventCategory::Edge, "click", &event.edge.id);
                })
                .on_edge_double_click(|event: &nsh_flow::EdgePointerEvent| {
                    crate::events::record_event(
                        EventCategory::Edge,
                        "double click",
                        &event.edge.id,
                    );
                })
                .on_edge_context_menu(|event: &nsh_flow::EdgeContextMenuEvent| {
                    crate::events::record_event(
                        EventCategory::Edge,
                        "context menu",
                        &format!("{} @ {}", event.edge.id, point_text(event.position)),
                    );
                })
                .on_edge_mouse_enter(|event: &nsh_flow::EdgePointerEvent| {
                    crate::state::store().record_verbose(EventCategory::Edge, "mouse enter", &event.edge.id);
                })
                .on_edge_mouse_leave(|event: &nsh_flow::EdgePointerEvent| {
                    crate::state::store().record_verbose(EventCategory::Edge, "mouse leave", &event.edge.id);
                })
                .on_edge_mouse_move(|event: &nsh_flow::EdgePointerEvent| {
                    crate::state::store().record_verbose(EventCategory::Edge, "mouse move", &event.edge.id);
                })
                .on_selection_start(|_event: &nsh_flow::PaneEvent| {
                    crate::events::record_event(EventCategory::Selection, "box start", "");
                })
                .on_selection_end(|_event: &nsh_flow::PaneEvent| {
                    crate::events::record_event(EventCategory::Selection, "box end", "");
                })
                .on_selection_drag_start(|event: &nsh_flow::SelectionDragEvent| {
                    crate::events::record_event(
                        EventCategory::Selection,
                        "drag start",
                        &event.nodes.len().to_string(),
                    );
                })
                .on_selection_drag(|event: &nsh_flow::SelectionDragEvent| {
                    crate::state::store().record_verbose(
                        EventCategory::Selection,
                        "drag",
                        &event.nodes.len().to_string(),
                    );
                })
                .on_selection_drag_stop(|event: &nsh_flow::SelectionDragEvent| {
                    crate::events::record_event(
                        EventCategory::Selection,
                        "drag stop",
                        &event.nodes.len().to_string(),
                    );
                })
                .on_selection_context_menu(|event: &nsh_flow::SelectionContextMenuEvent| {
                    crate::events::record_event(
                        EventCategory::Selection,
                        "context menu",
                        &format!("{} nodes", event.nodes.len()),
                    );
                })
                .on_node_drag_start(|event: &nsh_flow::NodeDragEvent| {
                    crate::events::record_event(EventCategory::Node, "drag start", &event.node.id);
                })
                .on_node_drag(|event: &nsh_flow::NodeDragEvent| {
                    crate::state::store().note_node_drag(event);
                })
                .on_node_drag_stop(|event: &nsh_flow::NodeDragEvent| {
                    crate::state::store().live_drag.set(None);
                    crate::events::record_event(EventCategory::Node, "drag stop", &event.node.id);
                })
                .on_connect_start(|event: &nsh_flow::ConnectStartEvent| {
                    crate::state::store().note_connect_start(event);
                })
                .on_connect(|connection: &nsh_flow::Connection| {
                    crate::state::store().connect_edge(connection.clone());
                })
                .on_connect_end(|event: &nsh_flow::ConnectEndEvent| {
                    crate::state::store().finish_connect(event);
                })
                .on_reconnect(|event: &nsh_flow::ReconnectEvent| {
                    crate::state::store().reconnect_edge(event);
                })
                .on_reconnect_start(|event: &nsh_flow::ReconnectStartEvent| {
                    crate::events::record_event(
                        EventCategory::Connect,
                        "reconnect start",
                        &format!(
                            "{} {}",
                            event.edge.id,
                            match event.side {
                                HandleType::Source => "source",
                                _ => "target",
                            }
                        ),
                    );
                })
                .on_reconnect_end(|event: &nsh_flow::ReconnectEndEvent| {
                    crate::events::record_event(
                        EventCategory::Connect,
                        "reconnect end",
                        &event.edge.id,
                    );
                })
                .on_click_connect_start(|event: &nsh_flow::ConnectStartEvent| {
                    crate::events::record_event(
                        EventCategory::Connect,
                        "click start",
                        &format!("{}:{}", event.node, event.handle.as_deref().unwrap_or("-")),
                    );
                })
                .on_click_connect_end(|event: &nsh_flow::ClickConnectEndEvent| {
                    crate::events::record_event(
                        EventCategory::Connect,
                        "click end",
                        &match &event.connection {
                            Some(connection) => {
                                format!("{} → {}", connection.source, connection.target)
                            }
                            None => "none".to_owned(),
                        },
                    );
                })
                .on_init(|event: &nsh_flow::InitEvent| {
                    crate::events::record_event(
                        EventCategory::System,
                        "init",
                        &format_viewport(&event.viewport),
                    );
                    // The document loads once the canvas and its kind
                    // registries are mounted; the canvas's fitView frames the
                    // whole graph as the seed arrives. The window frame can
                    // still be restored after this layout, so the startup
                    // window refits when the canvas settles at its real size
                    // (the app's override, not a library behavior).
                    crate::state::store().load_seed();
                })
                .on_nodes_change(|changes: &nsh_flow::NodeChangeset<JsonValue>| {
                    crate::state::store().sync_mirrors();
                    crate::events::record_event(
                        EventCategory::Node,
                        "changes",
                        &changes.iter().count().to_string(),
                    );
                })
                .on_edges_change(|changes: &nsh_flow::EdgeChangeset<JsonValue>| {
                    crate::state::store().sync_mirrors();
                    crate::events::record_event(
                        EventCategory::Edge,
                        "changes",
                        &changes.iter().count().to_string(),
                    );
                })
                .on_viewport_change(|next: &nsh_flow::Viewport| {
                    crate::state::store().viewport.set(*next);
                })
                .on_selection_change(|event: &nsh_flow::SelectionEvent| {
                    crate::state::store().sync_mirrors();
                    crate::events::record_event(
                        EventCategory::Selection,
                        "selection change",
                        &format!(
                            "{} nodes · {} edges",
                            event.nodes.len(),
                            event.edges.len()
                        ),
                    );
                })
                .on_nodes_delete(|event: &nsh_flow::NodesDeleteEvent| {
                    crate::events::record_event(
                        EventCategory::Delete,
                        "nodes",
                        &event
                            .nodes
                            .iter()
                            .map(|node| node.id.as_str())
                            .collect::<Vec<_>>()
                            .join(","),
                    );
                })
                .on_edges_delete(|event: &nsh_flow::EdgesDeleteEvent| {
                    crate::events::record_event(
                        EventCategory::Delete,
                        "edges",
                        &event
                            .edges
                            .iter()
                            .map(|edge| edge.id.as_str())
                            .collect::<Vec<_>>()
                            .join(","),
                    );
                })
                .on_delete(|event: &nsh_flow::DeleteEvent| {
                    crate::events::record_event(
                        EventCategory::Delete,
                        "delete",
                        &format!("{} nodes · {} edges", event.nodes.len(), event.edges.len()),
                    );
                })
                .child(
                    nsh_flow_node_type()
                        .kind("badge".to_owned())
                        .render(|node: &NodeRender| node_card(node)),
                )
                .child(
                    nsh_flow_edge_type()
                        .kind("wire".to_owned())
                        .render(|edge: &EdgeRender| edge_tag(edge)),
                )
                // Pattern gap/size/color fall back to the grid theme tokens
                // while unset, so the studio look only changes when typed in.
                .child(
                    nsh_flow_background()
                        .variant(move || crate::state::store().grid_variant.get())
                        .gap(move || crate::state::store().background_gap.get())
                        .size(move || crate::state::store().background_size.get())
                        .offset(move || {
                            Some(Point {
                                x: crate::state::store().background_offset_x.get(),
                                y: crate::state::store().background_offset_y.get(),
                            })
                        })
                        .color(move || {
                            non_empty_string(&crate::state::store().background_color.get())
                        })
                        .bg_color(move || {
                            non_empty_string(&crate::state::store().background_bg_color.get())
                        }),
                )
                .child(
                    nsh_flow_controls()
                        .position(PanelPosition::TopRight)
                        .orientation(nsh_flow::ControlOrientation::Vertical)
                        .show_zoom(move || crate::state::store().show_zoom_buttons.get())
                        .show_fit_view(move || crate::state::store().show_fit_button.get())
                        .show_interactive(move || crate::state::store().show_interactive_button.get())
                        .on_zoom_in(nsh_flow::ControlHandler::native(|| {
                            crate::state::store().note_viewport_gesture();
                            crate::events::record_event(
                                EventCategory::Viewport,
                                "controls",
                                "zoom in",
                            );
                        }))
                        .on_zoom_out(nsh_flow::ControlHandler::native(|| {
                            crate::state::store().note_viewport_gesture();
                            crate::events::record_event(
                                EventCategory::Viewport,
                                "controls",
                                "zoom out",
                            );
                        }))
                        .on_fit_view(nsh_flow::ControlHandler::native(|| {
                            crate::state::store().note_viewport_gesture();
                            crate::events::record_event(
                                EventCategory::Viewport,
                                "controls",
                                "fit",
                            );
                        }))
                        .on_interactive_change(nsh_flow::ToggleHandler::native(
                            |value: bool| {
                                crate::events::record_event(
                                    EventCategory::Viewport,
                                    "controls",
                                    &format!("interactive {value}"),
                                );
                            },
                        ))
                        // The custom button's disabled/selected states are live
                        // toggles: disabled refuses presses, selected reads as on.
                        .child(
                            nsh_flow_control_button()
                                .label("Cycle grid".to_owned())
                                .disabled(move || crate::state::store().custom_button_disabled.get())
                                .selected(move || crate::state::store().custom_button_selected.get())
                                .on_press(nsh_flow::ControlHandler::native(|| {
                                    crate::state::store().grid_variant.update(|current| {
                                        *current = match *current {
                                            BackgroundVariant::Lines => BackgroundVariant::Cross,
                                            BackgroundVariant::Cross => BackgroundVariant::Dots,
                                            _ => BackgroundVariant::Lines,
                                        };
                                    });
                                }))
                                .child(
                                    icon(IconName::Grid3x3, 13.0)
                                        .text_color(move || theme().foreground),
                                ),
                        ),
                )
                // Node/mask inks and stroke widths stay unset (token-driven)
                // until the Canvas tab types a value; empty/null passes
                // undefined so the minimap theme roles still apply.
                .child(
                    nsh_flow_mini_map()
                        .position(PanelPosition::BottomRight)
                        .width(148.0)
                        .height(92.0)
                        .padding(20.0)
                        .pannable(true)
                        .zoomable(true)
                        .show_edges(move || crate::state::store().show_minimap_edges.get())
                        .zoom_step(move || Some(crate::state::store().minimap_zoom_step.get()))
                        .inverse_pan(move || crate::state::store().minimap_inverse_pan.get())
                        .offset_scale(6.0)
                        .node_color(move || {
                            non_empty_string(&crate::state::store().minimap_node_color.get())
                        })
                        .node_stroke_color(move || {
                            non_empty_string(
                                &crate::state::store().minimap_node_stroke_color.get(),
                            )
                        })
                        .node_stroke_width(move || {
                            crate::state::store().minimap_node_stroke_width.get()
                        })
                        .bg_color(move || {
                            non_empty_string(&crate::state::store().minimap_bg_color.get())
                        })
                        .mask_color(move || {
                            non_empty_string(&crate::state::store().minimap_mask_color.get())
                        })
                        .mask_stroke_color(move || {
                            non_empty_string(
                                &crate::state::store().minimap_mask_stroke_color.get(),
                            )
                        })
                        .mask_stroke_width(move || {
                            crate::state::store().minimap_mask_stroke_width.get()
                        })
                        .aria_label("Flow minimap".to_owned())
                        .on_node_press(nsh_flow::MiniMapNodePress::native(
                            |node: &NodeRender| {
                                crate::state::store().set_center(
                                    node.x + node.width.unwrap_or(150.0) / 2.0,
                                    node.y + node.height.unwrap_or(56.0) / 2.0,
                                );
                            },
                        )),
                )
                // The custom mark is the default attribution; it yields only
                // when the built-in one is switched on above.
                .child(when(
                    move || !crate::state::store().built_in_attribution.get(),
                    move || {
                        nsh_flow_attribution()
                            .position(move || crate::state::store().attribution_position.get())
                            .label("Flow Studio · nsh-flow".to_owned())
                    },
                ))
                .child(
                    nsh_flow_panel()
                        .position(move || crate::state::store().status_panel_position.get())
                        .label("Canvas status".to_owned())
                        .child(canvas_status()),
                )
                .child(
                    nsh_flow_panel().position(PanelPosition::BottomCenter).child(
                        text("Shift-drag select · Space pan · ⌫ delete · drop a connection on empty canvas to add a node")
                            .text_xs()
                            .text_color(move || theme().muted_foreground),
                    ),
                )
                // Toolbars normally follow the selection; the Chrome anchor
                // choices pin them to a fixed node(s) / the notify-merge edge,
                // with alignment and visibility controlled live.
                .child(
                    nsh_flow_node_toolbar()
                        .position(nsh_flow::ToolbarPosition::Top)
                        .offset(6.0)
                        .align(move || crate::state::store().node_toolbar_align.get())
                        .is_visible(move || crate::state::store().node_toolbar_visible.get())
                        .node(move || match crate::state::store().node_toolbar_anchor.get() {
                            NodeToolbarAnchor::Node => Some("start".to_owned()),
                            _ => None,
                        })
                        .nodes(move || match crate::state::store().node_toolbar_anchor.get() {
                            NodeToolbarAnchor::Nodes => {
                                Some(vec!["start".to_owned(), "filter".to_owned()])
                            }
                            _ => None,
                        })
                        .child(node_quick_actions()),
                )
                .child(
                    nsh_flow_edge_toolbar()
                        .position(nsh_flow::ToolbarPosition::Top)
                        .offset(6.0)
                        .align(move || crate::state::store().edge_toolbar_align.get())
                        .is_visible(move || crate::state::store().edge_toolbar_visible.get())
                        .edge(move || match crate::state::store().edge_toolbar_anchor.get() {
                            EdgeToolbarAnchor::Edge => Some("notify-merge".to_owned()),
                            EdgeToolbarAnchor::Selection => None,
                        })
                        .child(edge_quick_actions()),
                )
                .child(dynamic(|| {
                    let _store = crate::state::store();
                    let Some(id) = crate::state::store().selected_group_id() else {
                        return view().into_element();
                    };

                    // Shared resize settings: an empty color and null max sizes
                    // fall back to the resizer tokens / unbounded defaults, and
                    // shouldResize is the Canvas-tab allow toggle asked before a
                    // resize commits (it receives the proposed box with direction).
                    untracked(|| {
                        nsh_flow_node_resizer()
                            .node_id(id)
                            .min_width(160.0)
                            .min_height(96.0)
                            .color(move || {
                                parsed_resize_color(&crate::state::store().resize_color.get())
                            })
                            .max_width(move || crate::state::store().resize_max_width.get())
                            .max_height(move || crate::state::store().resize_max_height.get())
                            .keep_aspect_ratio(move || {
                                crate::state::store().resize_keep_aspect.get()
                            })
                            .auto_scale(move || crate::state::store().resize_auto_scale.get())
                            .should_resize(Some(ShouldResize::native(|_params| {
                                crate::state::store().resize_allowed.get_untracked()
                            })))
                            .is_visible(move || crate::state::store().resizer_visible.get())
                            .on_resize_start(ResizeHandler::native(
                                |event: &nsh_flow::NodeResizeEvent| {
                                    record_resize("start", event);
                                },
                            ))
                            .on_resize(ResizeHandler::native(
                                |event: &nsh_flow::NodeResizeEvent| {
                                    record_resize("resize", event);
                                },
                            ))
                            .on_resize_end(ResizeHandler::native(
                                |event: &nsh_flow::NodeResizeEvent| {
                                    record_resize("end", event);
                                },
                            ))
                            .into_element()
                    })
                }))
                .child(dynamic(|| {
                    let _store = crate::state::store();

                    if !crate::state::store().show_resize_controls.get() {
                        return view().into_element();
                    }

                    let Some(node) = crate::state::store().selected_node() else {
                        return view().into_element();
                    };

                    if node_kind(&node) == crate::catalog::NodeKind::Group {
                        return view().into_element();
                    }

                    let id = node.id;
                    untracked(|| {
                        nsh_flow_node_resize_control()
                            .node_id(id)
                            .min_width(160.0)
                            .min_height(96.0)
                            .color(move || {
                                parsed_resize_color(&crate::state::store().resize_color.get())
                            })
                            .max_width(move || crate::state::store().resize_max_width.get())
                            .max_height(move || crate::state::store().resize_max_height.get())
                            .keep_aspect_ratio(move || {
                                crate::state::store().resize_keep_aspect.get()
                            })
                            .auto_scale(move || crate::state::store().resize_auto_scale.get())
                            .should_resize(Some(ShouldResize::native(|_params| {
                                crate::state::store().resize_allowed.get_untracked()
                            })))
                            .is_visible(move || crate::state::store().resize_control_visible.get())
                            .position(move || {
                                Some(crate::state::store().resize_control_position.get())
                            })
                            .variant(move || crate::state::store().resize_control_variant.get())
                            .resize_direction(move || {
                                crate::state::store().resize_control_direction.get()
                            })
                            .on_resize_start(ResizeHandler::native(
                                |event: &nsh_flow::NodeResizeEvent| {
                                    record_resize("start", event);
                                },
                            ))
                            .on_resize(ResizeHandler::native(
                                |event: &nsh_flow::NodeResizeEvent| {
                                    record_resize("resize", event);
                                },
                            ))
                            .on_resize_end(ResizeHandler::native(
                                |event: &nsh_flow::NodeResizeEvent| {
                                    record_resize("end", event);
                                },
                            ))
                            .into_element()
                    })
                }))
                .child(
                    nsh_flow_edge_label_renderer()
                        .label("Edge annotations".to_owned())
                        .child(edge_annotation()),
                );

    // The custom preview line is a mount-time renderer prop in Rust (the
    // setter takes a closure, not a reactive option), so the toggle
    // remounts the canvas through the `dynamic` in `canvas` below: the
    // built-in dashed line keeps drawing while the toggle is off, and
    // flipping it refits the graph it remounts.
    if custom_line {
        flow = flow
            .connection_line_component(|render: &ConnectionLineRender| custom_preview_line(render));
    }

    flow
}

/// A `Point` as the wiretap shows it.
fn point_text(point: Point) -> String {
    format!("{},{}", point.x.round(), point.y.round())
}

/// Records a pane event at a flow point.
fn pos_event(category: EventCategory, name: &str, position: Point) {
    crate::events::record_event(category, name, &point_text(position));
}

/// A key-code option: an empty signal is the library default. The TSX
/// passes `undefined` for an empty field, which keeps the library's
/// default; a Rust closure returning `None` would instead disable the
/// key, so the defaults are passed explicitly here.
fn key_code(value: &str, default: &str) -> KeySpec {
    if value.is_empty() {
        KeySpec::single(default.to_owned())
    } else {
        KeySpec::single(value.to_owned())
    }
}

/// The library's multi-selection modifier where the field is empty: Meta
/// on Apple platforms, Control elsewhere.
fn default_multi_selection_key() -> &'static str {
    match os() {
        nsh_core::platform::Os::MacOs | nsh_core::platform::Os::Ios => "Meta",
        _ => "Control",
    }
}

/// An empty inspector string as an unset option, so token defaults apply.
fn non_empty_string(value: &str) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value.to_owned())
    }
}

/// An empty activation-key field as an unset key, so the wheel gesture
/// stays always available; a typed key gates that gesture to the modifier.
fn activation_key(value: &str) -> Option<KeySpec> {
    if value.is_empty() {
        None
    } else {
        Some(KeySpec::single(value.to_owned()))
    }
}

/// The resize color text as a parsed ink; empty or unparseable is unset.
fn parsed_resize_color(value: &str) -> Option<Color> {
    if value.is_empty() {
        None
    } else {
        Color::parse(value)
    }
}

// The resizer and the single resize control share one wiretap format, so a
// resize reads the same in the log whichever control drove it.
fn record_resize(phase: &str, event: &nsh_flow::NodeResizeEvent) {
    crate::events::record_event(
        EventCategory::Resize,
        &format!("resizer {phase}"),
        &resize_detail(event),
    );
}

/// A resizer event's wiretap detail.
fn resize_detail(event: &nsh_flow::NodeResizeEvent) -> String {
    format!(
        "{} {}×{}",
        event.node.id,
        event.params.width.round(),
        event.params.height.round()
    )
}
