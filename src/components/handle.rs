//! `NshFlowHandle`: the connection point of a node.
//!
//! A handle reports its flow-space box to the enclosing [`NshFlowView`] and owns
//! the gesture that draws a connection line. It never starts a node drag: its
//! own pan values claim the gesture before the node frame's.
//!
//! [`NshFlowView`]: crate::NshFlowView

use nsh_base::theme;
use nsh_core::element::EdgeInsets;
use nsh_core::prelude::*;

use crate::bridge::{ConnectionRule, HandleSide, HandleType};
use crate::components::connect::{
    ConnectionContext, HANDLE_DOT, RegisteredEntry, core_kind, core_side, handle_key, handle_rect,
    kind_tag, pan_activation, same_handle,
};
use crate::components::tokens;
use crate::core::hit::{HandleKind, RegisteredHandle};
use crate::core::viewport::Point;

/// The props of [`NshFlowHandle`].
///
/// The label a handle registers is `handle <node> <kind> <id>`, where `kind`
/// is `source` or `target` and `id` is the handle id or `default`; tests and
/// assistive technologies use it to name the handle.
#[derive(Debug, Clone, PartialEq, Props)]
pub struct NshFlowHandleProps {
    /// The id of the node the handle belongs to; pass the render payload's
    /// `id` when the handle is part of the node's content. Required.
    pub node: Prop<String>,

    /// Which end of an edge the handle serves (default: source).
    #[prop(default)]
    pub kind: Prop<HandleType>,

    /// The node side the handle sits on (default: top).
    #[prop(default)]
    pub position: Prop<HandleSide>,

    /// How far the handle sits from the side's midpoint, in flow points,
    /// positive to the right or down (default: 0).
    #[prop(default)]
    pub offset: Prop<f64>,

    /// The handle's id within its node and kind, when it has one.
    pub id: Prop<Option<String>>,

    /// Whether the handle participates in connections (default: true).
    #[prop(default = true)]
    pub connectable: Prop<bool>,

    /// Whether a connection gesture may start here (default: true).
    #[prop(default = true)]
    pub connectable_start: Prop<bool>,

    /// Whether a connection gesture may drop here (default: true).
    #[prop(default = true)]
    pub connectable_end: Prop<bool>,

    /// A rule that narrows the view's connection rule for this handle.
    pub rule: Prop<Option<ConnectionRule>>,
}

/// A connection point on a node.
///
/// Place it inside the node's content with the node's id:
///
/// ```ignore
/// <NshFlowHandle node={node.id} kind="source" position="right" id="out" />
/// ```
///
/// `NshFlowView` draws fallback source and target handles, so connections work
/// without custom node content.
#[component]
pub fn NshFlowHandle(props: NshFlowHandleProps) -> impl IntoElement {
    let hub = use_context::<ConnectionContext>();

    let node = props.node.get();
    let kind = core_kind(props.kind.get());
    let side = core_side(props.position.get());
    let offset = props.offset.get();
    let id = props.id.get();
    let connectable = props.connectable.get();
    let connectable_start = props.connectable_start.get();
    let connectable_end = props.connectable_end.get();
    let rule = props.rule.get().map(|rule| rule.to_core());
    let label = format!(
        "handle {node} {} {}",
        kind_tag(kind),
        id.as_deref().unwrap_or("default")
    );

    let key = handle_key(&node, kind, id.as_deref());
    let handle = hub.as_ref().and_then(|hub| {
        hub.node_bounds(&node).map(|bounds| RegisteredHandle {
            node_id: node.clone(),
            id: id.clone(),
            kind,
            position: side,
            rect: handle_rect(bounds, side, offset),
        })
    });

    let connectable_node = hub.as_ref().is_none_or(|hub| hub.node_connectable(&node));

    if let (Some(hub), Some(handle)) = (&hub, &handle) {
        if connectable_node {
            hub.registry().insert(
                key.clone(),
                RegisteredEntry {
                    handle: handle.clone(),
                    rule: rule.clone(),
                    connectable,
                    connectable_start,
                    connectable_end,
                },
            );
        } else {
            hub.registry().remove(&key);
        }
    }

    if let Some(hub) = hub.clone() {
        let own_key = key.clone();
        cleanup(move || hub.registry().remove(&own_key));
    }

    let state = hub.as_ref().map(ConnectionContext::state);
    let this = handle.clone();
    let tint_node = node;
    let tint_kind = kind;
    let tint_id = id;
    let tint = move || {
        let Some(state) = state else {
            return tokens::color(tokens::HANDLE_FILL, || theme().primary);
        };
        let Some(active) = state.get() else {
            return tokens::color(tokens::HANDLE_FILL, || theme().primary);
        };

        let same = active.from.node_id == tint_node
            && active.from.kind == tint_kind
            && active.from.id == tint_id;

        if same {
            return tokens::color(tokens::HANDLE_FILL, || theme().primary);
        }

        match (active.from.kind, tint_kind) {
            (HandleKind::Source, HandleKind::Target) | (HandleKind::Target, HandleKind::Source) => {
                theme().ring
            }
            _ => theme().destructive,
        }
    };

    let border_state = hub.as_ref().map(ConnectionContext::state);
    let border = move || {
        let Some(state) = border_state else {
            return tokens::color(tokens::HANDLE_BORDER, || theme().background);
        };
        let Some(active) = state.get() else {
            return tokens::color(tokens::HANDLE_BORDER, || theme().background);
        };

        if this
            .as_ref()
            .is_some_and(|handle| same_handle(&active.from, handle))
        {
            tokens::color(tokens::HANDLE_FILL, || theme().ring)
        } else {
            tokens::color(tokens::HANDLE_BORDER, || theme().background)
        }
    };

    let mut dot = view()
        .size(px(points(HANDLE_DOT)))
        .rounded_full()
        .border_2()
        .bg(tint)
        .border_color(border)
        .hit_slop(EdgeInsets::all(px(19.0)))
        .role(AccessibilityRole::Button)
        .label(label.clone())
        .test_id(label.as_str());

    if let (Some(hub), Some(handle)) = (hub, handle) {
        let layout_hub = hub.clone();
        let layout_handle = handle.clone();
        let layout_key = key;
        let layout_rule = rule.clone();
        // A layout write is intentionally last-render-wins: a prop change
        // rebuilds the handle (and this closure) before the next layout.
        dot = dot.on_layout(move |_bounds: &Bounds<Points>| {
            let Some(bounds) = layout_hub.node_bounds_untracked(&layout_handle.node_id) else {
                return;
            };

            if !layout_hub.node_connectable(&layout_handle.node_id) {
                layout_hub.registry().remove(&layout_key);
                return;
            }

            layout_hub.registry().insert(
                layout_key.clone(),
                RegisteredEntry {
                    handle: RegisteredHandle {
                        rect: handle_rect(bounds, layout_handle.position, offset),
                        ..layout_handle.clone()
                    },
                    rule: layout_rule.clone(),
                    connectable,
                    connectable_start,
                    connectable_end,
                },
            );
        });

        if connectable {
            let conn_x = hub.conn_x();
            let conn_y = hub.conn_y();
            let pan_hub = hub.clone();

            dot = dot
                .pan_values(Some(&conn_x), Some(&conn_y))
                // A locked canvas must not have the handle swallow the
                // gesture: no pan values, no claimed press.
                .pan_enabled(move || pan_hub.input_allowed())
                .pan_activation(pan_activation(hub.drag_threshold()));

            if connectable_start {
                let start_hub = hub.clone();
                let start_handle = handle.clone();
                dot = dot.on_pan_start(move |event: &PanEvent| {
                    if !start_hub.input_allowed() {
                        return;
                    }

                    let start = crate::core::hit::handle_anchor(&start_handle);
                    let origin = Point {
                        x: f64::from(event.origin.x.0),
                        y: f64::from(event.origin.y.0),
                    };
                    start_hub.begin_pan(start_handle.clone(), start, origin, None);
                });
            }

            let end_hub = hub.clone();
            dot = dot.on_pan_end(move |event: &PanEvent| {
                if event.cancelled || !end_hub.input_allowed() {
                    end_hub.cancel_pan();
                } else {
                    end_hub.finish_pan(event.value_x.unwrap_or(0.0), event.value_y.unwrap_or(0.0));
                }
            });

            if hub.connect_on_click() {
                let press_hub = hub;
                let press_entry = RegisteredEntry {
                    handle,
                    rule,
                    connectable,
                    connectable_start,
                    connectable_end,
                };
                dot = dot.on_press(move || {
                    if press_hub.input_allowed() {
                        press_hub.press(&press_entry);
                    }
                });
            }
        }
    }

    dot
}

/// The renderer's transforms are `f32`; flow values in their range draw at
/// that precision.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the renderer transforms are f32; flow values in that range draw with f32 precision"
)]
fn points(value: f64) -> f32 {
    value as f32
}
