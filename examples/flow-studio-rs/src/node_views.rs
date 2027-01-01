//! The node renderers registered with the canvas. A node's content reads the
//! controller mirror by id, so live updates reach it without rebuilding it.
//! The library frame paints the box — background, border, radius, hover,
//! selection and halo all come from its `nshf-node-*` tokens — so this
//! content draws no surface of its own: only the icon tile, label, note and
//! status dot, inside the frame's padded content box. The visual surfaces
//! never take presses: the node frame owns selection and dragging, and only
//! the handles are interactive.

use nsh_base::theme;
use nsh_core::element::PointerEvents;
use nsh_core::prelude::*;
use nsh_flow::components::handle::nsh_flow_handle;
use nsh_flow::{ConnectionRule, ControllerNode, HandleSide, HandleType, HandleVariant, NodeRender};

use crate::catalog::{
    NodeKind, StudioNodeData, kind_spec, node_kind_of_render, source_side_of, target_side_of,
};
use crate::ui::controls::spinner;
use crate::ui::icon::icon;

/// The node's current mirror row, or the render payload the canvas handed
/// us (the TSX `current()` fallback), as a controller node.
fn current_node(fallback: &ControllerNode) -> ControllerNode {
    crate::state::store()
        .node_by_id(&fallback.id)
        .unwrap_or_else(|| fallback.clone())
}

/// The node's payload from the mirror (or the fallback payload).
fn current_data(fallback: &ControllerNode) -> StudioNodeData {
    StudioNodeData::decode(&current_node(fallback).data)
}

/// The node's per-handle hit slop override from its data, when set.
fn hit_slop_of(fallback: ControllerNode) -> impl Fn() -> Option<f64> + Clone {
    move || current_data(&fallback).hit_slop
}

// Every handle also takes the connectable / connectable_start /
// connectable_end signals from state.rs: those per-handle connection gates
// are what the Inspector toggles demonstrate, closing connections at a
// handle, at its start end, or at its drop end independently.
/// One target handle (a ring) at the node's target side, reading the side
/// from the mirror inside the binding so an inspector change moves it live.
fn target_handle(
    fallback: ControllerNode,
    id: &'static str,
    offset: f64,
    max_one_connection: bool,
) -> impl IntoElement {
    let side_node = fallback.clone();
    let slop_node = fallback.clone();

    let mut handle = nsh_flow_handle()
        .node(fallback.id.clone())
        .kind(HandleType::Target)
        .variant(HandleVariant::Ring)
        .position(move || target_side_of(&current_node(&side_node)))
        .hit_slop(hit_slop_of(slop_node))
        .id(id.to_owned())
        .connectable(move || crate::state::store().handle_connectable.get())
        .connectable_start(move || crate::state::store().handle_connectable_start.get())
        .connectable_end(move || crate::state::store().handle_connectable_end.get());

    if offset != 0.0 {
        handle = handle.offset(offset);
    }
    if max_one_connection {
        handle = handle.rule(ConnectionRule {
            max_connections: Some(1),
            ..ConnectionRule::default()
        });
    }

    handle
}

/// One source handle (a filled dot), mirroring [`target_handle`].
fn source_handle(
    fallback: ControllerNode,
    id: &'static str,
    offset: f64,
    max_one_connection: bool,
) -> impl IntoElement {
    let side_node = fallback.clone();
    let slop_node = fallback.clone();

    let mut handle = nsh_flow_handle()
        .node(fallback.id.clone())
        .kind(HandleType::Source)
        .variant(HandleVariant::Dot)
        .position(move || source_side_of(&current_node(&side_node)))
        .hit_slop(hit_slop_of(slop_node))
        .id(id.to_owned())
        .connectable(move || crate::state::store().handle_connectable.get())
        .connectable_start(move || crate::state::store().handle_connectable_start.get())
        .connectable_end(move || crate::state::store().handle_connectable_end.get());

    if offset != 0.0 {
        handle = handle.offset(offset);
    }
    if max_one_connection {
        handle = handle.rule(ConnectionRule {
            max_connections: Some(1),
            ..ConnectionRule::default()
        });
    }

    handle
}

/// A fixed-side handle (the hub's four anchors ignore the node's sides).
fn fixed_handle(
    fallback: &ControllerNode,
    kind: HandleType,
    variant: HandleVariant,
    position: HandleSide,
    id: &'static str,
) -> impl IntoElement {
    nsh_flow_handle()
        .node(fallback.id.clone())
        .kind(kind)
        .variant(variant)
        .position(position)
        .hit_slop(hit_slop_of(fallback.clone()))
        .id(id.to_owned())
        .connectable(move || crate::state::store().handle_connectable.get())
        .connectable_start(move || crate::state::store().handle_connectable_start.get())
        .connectable_end(move || crate::state::store().handle_connectable_end.get())
}

/// The running spinner, shown while a run marks the node.
fn running_spinner(fallback: ControllerNode) -> impl IntoElement {
    when(
        move || current_data(&fallback).running == Some(true),
        || spinner(12.0).text_color(move || theme().primary),
    )
}

fn group_card(fallback: ControllerNode) -> View {
    let label_node = fallback.clone();
    let note_node = fallback.clone();

    view()
        .relative()
        .w_full()
        .h_full()
        .pointer_events(PointerEvents::BoxNone)
        .child(
            view()
                .pointer_events(PointerEvents::None)
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .text_color(move || theme().muted_foreground)
                .child(icon(kind_spec(NodeKind::Group).icon, 12.0))
                .child(
                    text(move || {
                        SharedString::from(
                            current_node(&label_node)
                                .label
                                .unwrap_or_else(|| "Group".to_owned()),
                        )
                    })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(move || theme().foreground),
                )
                .child(view().flex_1())
                .child(
                    text(move || {
                        SharedString::from(
                            current_data(&note_node)
                                .note
                                .unwrap_or_else(|| "subflow container".to_owned()),
                        )
                    })
                    .text_xs()
                    .text_color(move || theme().muted_foreground),
                ),
        )
}

/// The content of every node kind, registered one renderer per kind.
pub(crate) fn node_card(node: &NodeRender) -> AnyElement {
    let store = crate::state::store();
    let fallback = ControllerNode::from(node.clone());
    let kind = node_kind_of_render(node);
    let spec = kind_spec(kind);

    if kind == NodeKind::Group {
        return group_card(fallback).into_element();
    }

    // The registry demo kind reads differently inside the same frame: a
    // centered label pill with no icon tile and no note line.
    if kind == NodeKind::Badge {
        let label_node = fallback.clone();
        let label_fallback = fallback
            .label
            .clone()
            .unwrap_or_else(|| spec.label.to_owned());

        return view()
            .relative()
            .w_full()
            .flex_1()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .pointer_events(PointerEvents::BoxNone)
            .child(
                view()
                    .pointer_events(PointerEvents::None)
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .rounded_full()
                    .bg(move || theme().muted)
                    .px_2()
                    .py(px(2.0))
                    .text_color(move || theme().muted_foreground)
                    .child(icon(spec.icon, 12.0))
                    .child(
                        text(move || {
                            SharedString::from(
                                current_node(&label_node)
                                    .label
                                    .clone()
                                    .unwrap_or_else(|| label_fallback.clone()),
                            )
                        })
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || theme().foreground),
                    ),
            )
            .child(running_spinner(fallback.clone()))
            .child(target_handle(fallback.clone(), "in", 0.0, false))
            .child(source_handle(fallback.clone(), "out", 0.0, false))
            .into_element();
    }

    let label_node = fallback.clone();
    let note_node = fallback.clone();
    let label_fallback = fallback
        .label
        .clone()
        .unwrap_or_else(|| spec.label.to_owned());

    let mut card = view()
        .relative()
        .w_full()
        .flex_1()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .pointer_events(PointerEvents::BoxNone)
        .child(
            view()
                .pointer_events(PointerEvents::None)
                .w(px(20.0))
                .h(px(20.0))
                .items_center()
                .justify_center()
                .rounded_sm()
                .bg(move || theme().muted)
                .text_color(move || theme().muted_foreground)
                .child(icon(spec.icon, 12.0)),
        )
        .child(
            view()
                .pointer_events(PointerEvents::None)
                .min_w(px(0.0))
                .flex_1()
                .flex_col()
                .child(
                    text(move || {
                        SharedString::from(
                            current_node(&label_node)
                                .label
                                .clone()
                                .unwrap_or_else(|| label_fallback.clone()),
                        )
                    })
                    .number_of_lines(1)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(move || theme().foreground),
                )
                .child(
                    text(move || {
                        SharedString::from(
                            current_data(&note_node)
                                .note
                                .clone()
                                .unwrap_or_else(|| spec.hint.to_owned()),
                        )
                    })
                    .number_of_lines(1)
                    .text_xs()
                    .text_color(move || theme().muted_foreground),
                ),
        )
        .child(running_spinner(fallback.clone()));

    // Handles position their own dot on the node border at their registered
    // anchor, so they render directly as children of the content root: no
    // wrapper view positions them, and the card's flex row lays out the
    // same with or without them.
    card = match kind {
        NodeKind::Trigger => card.child(source_handle(fallback.clone(), "out", 0.0, false)),
        NodeKind::Branch => card
            .child(target_handle(fallback.clone(), "in", 0.0, false))
            // Two sources on one side: offsets ∓10 put their anchors 10
            // points above and below the node's middle.
            .child(source_handle(fallback.clone(), "yes", -10.0, true))
            .child(source_handle(fallback.clone(), "no", 10.0, true)),
        NodeKind::Merge => card
            .child(target_handle(fallback.clone(), "a", -10.0, true))
            .child(target_handle(fallback.clone(), "b", 10.0, true))
            .child(source_handle(fallback.clone(), "out", 0.0, false)),
        NodeKind::Hub => card
            .child(fixed_handle(
                &fallback,
                HandleType::Target,
                HandleVariant::Ring,
                HandleSide::Top,
                "in-top",
            ))
            .child(fixed_handle(
                &fallback,
                HandleType::Target,
                HandleVariant::Ring,
                HandleSide::Left,
                "in",
            ))
            .child(fixed_handle(
                &fallback,
                HandleType::Source,
                HandleVariant::Dot,
                HandleSide::Right,
                "out",
            ))
            .child(fixed_handle(
                &fallback,
                HandleType::Source,
                HandleVariant::Dot,
                HandleSide::Bottom,
                "out-bottom",
            )),
        _ => card
            .child(target_handle(fallback.clone(), "in", 0.0, false))
            .child(source_handle(fallback.clone(), "out", 0.0, false)),
    };

    let _ = store;
    card.into_element()
}
