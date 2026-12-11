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
    ConnectionContext, DEFAULT_HANDLE_HIT_SLOP, HANDLE_DOT, RegisteredEntry, handle_key,
    handle_rect, kind_tag, pan_activation,
};
use crate::components::flow_view::{NODE_BORDER_WIDTH, NODE_CHROME_PADDING};
use crate::components::geom::px;
use crate::components::tokens;
use crate::core::hit::{HandleKind, RegisteredHandle, same_handle};
use crate::core::viewport::{FlowPosition, Point, Rect};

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

    /// How far the dot's hit area extends past the painted dot on every
    /// side, in flow points. Absent uses the `nshf-handle-hit-slop`
    /// token, then the built-in default (10).
    pub hit_slop: Prop<Option<f64>>,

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

/// The dot's hit slop in flow points: the `hit_slop` prop when finite
/// and non-negative (zero stands: the dot itself only), else the
/// caller's token value — pass
/// `tokens::number(HANDLE_HIT_SLOP, DEFAULT_HANDLE_HIT_SLOP)` so the
/// built-in default is already applied.
fn resolve_hit_slop(prop: Option<f64>, token: f64) -> f64 {
    match prop {
        Some(value) if value.is_finite() && value >= 0.0 => value,
        _ => token,
    }
}

/// The dot's absolute origin inside the node content root, in points.
///
/// The content root starts at the node bounds plus the border width plus
/// the chrome padding (the padded inner box sits inside the bordered
/// node box), so both are subtracted from the handle rect's node-relative
/// origin: the dot's center then lands exactly on the rect center, which
/// sits on the border line.
fn dot_origin(
    bounds: Rect,
    side: FlowPosition,
    offset: f64,
    extent: f64,
    padding: f64,
) -> (f64, f64) {
    let rect = handle_rect(bounds, side, offset, extent);

    (
        rect.x - bounds.x - padding - NODE_BORDER_WIDTH,
        rect.y - bounds.y - padding - NODE_BORDER_WIDTH,
    )
}

/// A connection point on a node.
///
/// Place it directly under the node's content root with the node's id —
/// the dot positions itself from the placed node bounds minus the node's
/// content padding and border width, so app handles must be direct
/// children of the content root (the built-in fallback instead wraps its
/// dot in a view parked at that same origin): a handle nested in an
/// offset container (or wrapped in its own absolutely positioned view)
/// measures from the wrong origin and sits off the border:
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
    let kind = HandleKind::from(props.kind.get());
    let side = FlowPosition::from(props.position.get());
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
    // The registered rect is captured here and again at layout, so a runtime
    // handle-size token change applies on the next registration or layout,
    // the same cadence as every other registration-time value. The dot's own
    // size binding below reads the token live.
    let handle = hub.as_ref().and_then(|hub| {
        hub.node_bounds(&node).map(|bounds| RegisteredHandle {
            node_id: node.clone(),
            id: id.clone(),
            kind,
            position: side,
            rect: handle_rect(
                bounds,
                side,
                offset,
                tokens::number(tokens::HANDLE_SIZE, HANDLE_DOT),
            ),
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
    let tint_node = node.clone();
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

    let hit_slop_prop = props.hit_slop;

    let mut dot = view()
        .size(move || nsh_core::element::px(px(tokens::number(tokens::HANDLE_SIZE, HANDLE_DOT))))
        .rounded_full()
        .border_2()
        .bg(tint)
        .border_color(border)
        .hit_slop(move || {
            EdgeInsets::all(nsh_core::element::px(px(resolve_hit_slop(
                hit_slop_prop.get(),
                tokens::number(tokens::HANDLE_HIT_SLOP, DEFAULT_HANDLE_HIT_SLOP),
            ))))
        })
        .role(AccessibilityRole::Button)
        .label(label.clone())
        .test_id(label.as_str());

    // The dot sits on the node border at the registered anchor, wherever
    // the app placed the handle in its content: absolute, out of flow, so
    // siblings never jump. Node content lives inside the node's padded
    // inner box, itself inside the bordered node box, so the dot offsets
    // read node-relative minus that padding and border width (see
    // `dot_origin`); a handle nested in an offset sub-container (or
    // wrapped in its own absolutely positioned view) instead sits
    // relative to that container — place handles directly under the node
    // content root. The bindings read the placed bounds live; with no
    // bounds yet the dot parks at its parent's origin until the node is
    // placed.
    if let Some(hub) = &hub {
        let left_hub = hub.clone();
        let left_node = node.clone();
        let top_hub = hub.clone();
        let top_node = node;

        dot = dot
            .absolute()
            .left(move || {
                nsh_core::element::px(px(left_hub.node_bounds(&left_node).map_or(0.0, |bounds| {
                    dot_origin(
                        bounds,
                        side,
                        offset,
                        tokens::number(tokens::HANDLE_SIZE, HANDLE_DOT),
                        tokens::number(tokens::CHROME_PADDING, NODE_CHROME_PADDING),
                    )
                    .0
                })))
            })
            .top(move || {
                nsh_core::element::px(px(top_hub.node_bounds(&top_node).map_or(0.0, |bounds| {
                    dot_origin(
                        bounds,
                        side,
                        offset,
                        tokens::number(tokens::HANDLE_SIZE, HANDLE_DOT),
                        tokens::number(tokens::CHROME_PADDING, NODE_CHROME_PADDING),
                    )
                    .1
                })))
            });
    }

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
                        rect: handle_rect(
                            bounds,
                            layout_handle.position,
                            offset,
                            tokens::number(tokens::HANDLE_SIZE, HANDLE_DOT),
                        ),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dot_center_sits_on_the_border_line_on_every_side() {
        let bounds = Rect {
            x: 215.0,
            y: 95.0,
            width: 170.0,
            height: 84.0,
        };
        let sides = [
            (FlowPosition::Left, "left"),
            (FlowPosition::Right, "right"),
            (FlowPosition::Top, "top"),
            (FlowPosition::Bottom, "bottom"),
        ];

        // The algebra must hold for any extent and padding the tokens can
        // supply, not only the built-in dot size and padding fallback.
        for (side, name) in sides {
            for offset in [0.0, -22.0, 22.0] {
                for extent in [HANDLE_DOT, 10.0] {
                    for padding in [10.0, 14.0] {
                        let rect = handle_rect(bounds, side, offset, extent);
                        let (left, top) = dot_origin(bounds, side, offset, extent, padding);

                        // The painted center: node origin + border +
                        // padding (the inner box inside the bordered box)
                        // + dot origin + half the dot. It must equal the
                        // rect center, on the border.
                        let center_x = bounds.x + NODE_BORDER_WIDTH + padding + left + extent * 0.5;
                        let center_y = bounds.y + NODE_BORDER_WIDTH + padding + top + extent * 0.5;

                        assert_eq!(
                            center_x,
                            rect.x + extent * 0.5,
                            "a {name} dot at offset {offset} centers on its rect in x",
                        );
                        assert_eq!(
                            center_y,
                            rect.y + extent * 0.5,
                            "a {name} dot at offset {offset} centers on its rect in y",
                        );

                        let epsilon = 1e-9;
                        let on_border = match side {
                            FlowPosition::Left | FlowPosition::Right => {
                                (center_x - bounds.x).abs() < epsilon
                                    || (center_x - (bounds.x + bounds.width)).abs() < epsilon
                            }
                            FlowPosition::Top | FlowPosition::Bottom => {
                                (center_y - bounds.y).abs() < epsilon
                                    || (center_y - (bounds.y + bounds.height)).abs() < epsilon
                            }
                        };

                        assert!(
                            on_border,
                            "a {name} dot at offset {offset} sits on the border"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn hit_slop_prefers_a_usable_prop_then_the_token() {
        assert_eq!(resolve_hit_slop(Some(4.0), 10.0), 4.0, "a set prop wins");
        assert_eq!(resolve_hit_slop(Some(0.0), 10.0), 0.0, "a zero prop stands");
        assert_eq!(resolve_hit_slop(None, 7.0), 7.0, "no prop reads the token");
        assert_eq!(
            resolve_hit_slop(Some(-1.0), 7.0),
            7.0,
            "a negative prop falls back to the token",
        );
        assert_eq!(
            resolve_hit_slop(Some(f64::NAN), 7.0),
            7.0,
            "a NaN prop falls back to the token",
        );
        assert_eq!(
            resolve_hit_slop(Some(f64::INFINITY), 7.0),
            7.0,
            "an infinite prop falls back to the token",
        );
    }
}
