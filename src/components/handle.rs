//! `NshFlowHandle`: the connection point of a node.
//!
//! A handle reports its flow-space box to the enclosing [`NshFlowView`] and owns
//! the gesture that draws a connection line. It never starts a node drag: its
//! own pan values claim the gesture before the node frame's.
//!
//! [`NshFlowView`]: crate::NshFlowView

use std::rc::Rc;

use nsh_base::theme;
use nsh_core::element::EdgeInsets;
use nsh_core::prelude::*;

use crate::bridge::{ConnectionRule, HandleSide, HandleType, HandleVariant};
use crate::components::connect::{
    ConnectionContext, DEFAULT_HANDLE_HIT_SLOP, HANDLE_DOT, HANDLE_RING, RegisteredEntry,
    handle_key, handle_rect, kind_tag, pan_activation,
};
use crate::components::flow_view::{
    NODE_BORDER_WIDTH, NODE_CHROME_PADDING, NshFlowViewScope, focus_ring_width_at,
    handle_focus_ring_gap_at,
};
use crate::components::geom::px;
use crate::components::tokens;
use crate::core::hit::{HandleKind, RegisteredHandle, normalized_handle, same_handle};
use crate::core::viewport::{FlowPosition, Point, Rect, Viewport};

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

    /// How the handle is drawn (default: dot).
    #[prop(default)]
    pub variant: Prop<HandleVariant>,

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

/// The extent a handle paints and registers at for one variant: the dot
/// size for [`HandleVariant::Dot`], the ring size for
/// [`HandleVariant::Ring`]. Callers pass the two token values (each
/// already resolved against its built-in default), so the dot variant's
/// extent is exactly what it was before the ring variant existed.
fn variant_extent(variant: HandleVariant, dot_size: f64, ring_size: f64) -> f64 {
    match variant {
        HandleVariant::Dot => dot_size,
        HandleVariant::Ring => ring_size,
    }
}

/// The focus ring around a focused handle dot.
///
/// Drawn as a plain bordered view rather than a `.focus_visible` outline:
/// the dot sits in the transformed flow layer, where the core's focus-ring
/// clipping check (which compares untransformed layout frames) would push
/// an outline inside the dot. The ring sits a `HANDLE_FOCUS_RING_GAP`
/// outside the dot; it mounts while `show_ring` is set, which follows the
/// library's focus-visible rule (keyboard or assistive focus, never a
/// pointer press), and hides while keyboard accessibility is off. With the
/// flow view's viewport it keeps a screen-minimum width and gap when the
/// canvas zooms out.
fn handle_focus_ring(
    show_ring: Signal<bool>,
    viewport: Option<Signal<Viewport>>,
    disable_keyboard_a11y: Option<Prop<bool>>,
) -> AnyElement {
    dynamic(move || {
        if !show_ring.get() || disable_keyboard_a11y.is_some_and(|disabled| disabled.get()) {
            return view().into_element();
        }

        let zoom = viewport.map_or(1.0, |viewport| viewport.get().zoom);
        let width = focus_ring_width_at(zoom);
        let gap = handle_focus_ring_gap_at(zoom);

        view()
            .absolute()
            .inset(nsh_core::element::px(px(-(gap + width))))
            .rounded_full()
            .border(nsh_core::element::px(px(width)))
            .border_color(theme().ring)
            .pointer_events(PointerEvents::None)
            .test_id("handle-focus-ring")
            .into_element()
    })
}

/// How an in-progress connection relates to one handle, for choosing its
/// ink: the handle is idle, a valid target for the opposite kind, or an
/// invalid same-kind peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConnectionInkClass {
    /// No active connection, or this handle is its source: the variant's
    /// idle ink applies.
    Idle,

    /// The connection started at the opposite kind, so this handle is a
    /// valid drop target.
    ValidOpposite,

    /// The connection started at this handle's own kind (a different
    /// handle), so dropping here is invalid.
    InvalidSameKind,
}

/// Classifies `from` — the active connection's source handle, when one is
/// in progress — against the handle named by `node`/`kind`/`id`. Identity
/// is normalized exactly like the press path (`same_handle`), so an
/// explicit empty id is its own handle's peer, not a stranger.
fn connection_ink_class(
    from: Option<&RegisteredHandle>,
    node: &str,
    kind: HandleKind,
    id: Option<&str>,
) -> ConnectionInkClass {
    let Some(from) = from else {
        return ConnectionInkClass::Idle;
    };

    let same = from.node_id == node
        && from.kind == kind
        && normalized_handle(from.id.as_deref()) == normalized_handle(id);

    if same {
        return ConnectionInkClass::Idle;
    }

    match (from.kind, kind) {
        (HandleKind::Source, HandleKind::Target) | (HandleKind::Target, HandleKind::Source) => {
            ConnectionInkClass::ValidOpposite
        }
        _ => ConnectionInkClass::InvalidSameKind,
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
    let scope = use_context::<NshFlowViewScope>();
    let viewport = scope.as_ref().map(|scope| scope.viewport);
    let disable_keyboard_a11y = scope.as_ref().map(|scope| scope.disable_keyboard_a11y);

    let node = props.node.get();
    let kind = HandleKind::from(props.kind.get());
    let variant = props.variant.get();
    let side = FlowPosition::from(props.position.get());
    let offset = props.offset.get();
    let id = props.id.get();
    let connectable = props.connectable.get();
    let connectable_start = props.connectable_start.get();
    let connectable_end = props.connectable_end.get();
    let label = format!(
        "handle {node} {} {}",
        kind_tag(kind),
        id.as_deref().unwrap_or("default")
    );

    let key = handle_key(&node, kind, id.as_deref());
    // The registered rect is captured at layout, so a runtime handle-size
    // token change (the ring-size token for a ring handle) applies on the next
    // layout, the same cadence as every other registration-time value. The
    // handle's own size binding below reads the tokens and the variant live.
    let measured = hub.as_ref().and_then(|hub| {
        hub.node_bounds(&node).map(|bounds| {
            (
                bounds,
                RegisteredHandle {
                    node_id: node.clone(),
                    id: id.clone(),
                    kind,
                    position: side,
                    rect: handle_rect(
                        bounds,
                        side,
                        offset,
                        variant_extent(
                            variant,
                            tokens::number(tokens::HANDLE_SIZE, HANDLE_DOT),
                            tokens::number(tokens::HANDLE_RING_SIZE, HANDLE_RING),
                        ),
                    ),
                },
            )
        })
    });
    let handle = measured.as_ref().map(|(_, handle)| handle.clone());

    if let Some(hub) = hub.clone() {
        let own_key = key.clone();
        // Unmount retires the entry (tombstone for dead anchoring while
        // culled); the layout path's connectable-off removals stay plain
        // removes.
        cleanup(move || hub.registry().retire(&own_key));
    }

    let state = hub.as_ref().map(ConnectionContext::state);
    let this = handle.clone();
    let tint_node = node.clone();
    let tint_kind = kind;
    let tint_id = id;
    let ring_state = hub.as_ref().map(ConnectionContext::state);
    let ring_node = node.clone();
    let ring_kind = kind;
    let ring_id = tint_id.clone();
    let tint = move || {
        let active = state.as_ref().and_then(|state| state.get());

        match connection_ink_class(
            active.as_ref().map(|active| &active.from),
            &tint_node,
            tint_kind,
            tint_id.as_deref(),
        ) {
            ConnectionInkClass::Idle => tokens::color(tokens::HANDLE_FILL, || theme().primary),
            ConnectionInkClass::ValidOpposite => theme().ring,
            ConnectionInkClass::InvalidSameKind => theme().destructive,
        }
    };

    // The ring variant's stroke: dimmed while idle (the fill token when a
    // theme sets it, else the dimmed fallback in `handle_ring_stroke`),
    // brightening only to the connection-state inks while a connection
    // is in progress.
    let ring_ink = move || {
        let active = ring_state.as_ref().and_then(|state| state.get());

        match connection_ink_class(
            active.as_ref().map(|active| &active.from),
            &ring_node,
            ring_kind,
            ring_id.as_deref(),
        ) {
            ConnectionInkClass::Idle => tokens::handle_ring_stroke(),
            ConnectionInkClass::ValidOpposite => theme().ring,
            ConnectionInkClass::InvalidSameKind => theme().destructive,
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

    // Shared so both paint bindings below can read the ink logics; the
    // ring variant swaps which one paints the fill vs. the ring, and its
    // stroke reads `ring_ink` (dim while idle) instead of the dot's tint.
    let tint: Rc<dyn Fn() -> nsh_core::element::AdaptiveColor> = Rc::new(tint);
    let border: Rc<dyn Fn() -> nsh_core::element::AdaptiveColor> = Rc::new(border);
    let ring_ink: Rc<dyn Fn() -> nsh_core::element::AdaptiveColor> = Rc::new(ring_ink);

    let hit_slop_prop = props.hit_slop;

    let size_variant = props.variant;

    let base = view()
        .size(move || {
            nsh_core::element::px(px(variant_extent(
                size_variant.get(),
                tokens::number(tokens::HANDLE_SIZE, HANDLE_DOT),
                tokens::number(tokens::HANDLE_RING_SIZE, HANDLE_RING),
            )))
        })
        .rounded_full();

    // Both variants share the 1-point border; the ring variant swaps the
    // ink assignments (its center takes the border/knockout ink, its
    // stroke takes the connection-state ink with the dimmed idle stroke
    // from `ring_ink`). Reading the variant inside the paint closures and
    // the size/origin bindings lets a live prop change repaint and resize
    // without rebuilding the handle; only the registered rect follows at
    // the registration/layout cadence above.
    let variant_prop = props.variant;

    let bg_fill = Rc::clone(&tint);
    let bg_border = Rc::clone(&border);
    let fill = move || {
        if variant_prop.get() == HandleVariant::Ring {
            bg_border()
        } else {
            bg_fill()
        }
    };

    let ring_stroke = Rc::clone(&ring_ink);
    let ring_border = Rc::clone(&border);
    let ring = move || {
        if variant_prop.get() == HandleVariant::Ring {
            ring_stroke()
        } else {
            ring_border()
        }
    };

    let mut dot = base.border_1().bg(fill).border_color(ring);

    // The dot is a keyboard focus stop (Tab reaches it and activation
    // starts a connection). The local signals apply the same
    // focus-visible rule nodes and edges use: a focus not caused by a
    // pointer press (keyboard or assistive technology) shows the ring, a
    // pointer press clears it, and blur unmounts it. A platform may focus
    // the dot on the press before the press events arrive, so a press on
    // the already-focused dot clears the ring there too. The reverse timing
    // (focus only after the press ends) is not used by any current platform;
    // the pending mark clears when the press ends so it can never suppress a
    // later genuine keyboard or assistive focus.
    let show_ring = signal(false);
    let focused = signal(false);
    let pointer_pending = stored(false);
    let focus_show = show_ring;
    let blur_show = show_ring;
    let down_show = show_ring;
    let press_show = show_ring;
    let focus_focused = focused;
    let blur_focused = focused;
    let down_focused = focused;
    let up_focused = focused;
    let press_focused = focused;
    let focus_log_label = label.clone();
    let blur_log_label = label.clone();
    dot = dot
        .on_focus(move |_focused: &()| {
            if cfg!(debug_assertions) {
                log::info!(target: "nsh_flow::focus", "handle focus {focus_log_label}");
            }
            let from_pointer = pointer_pending.replace(false);
            focus_focused.set(true);
            focus_show.set(!from_pointer);
        })
        .on_blur(move |_blurred: &()| {
            if cfg!(debug_assertions) {
                log::info!(target: "nsh_flow::focus", "handle blur {blur_log_label}");
            }
            pointer_pending.replace(false);
            blur_focused.set(false);
            blur_show.set(false);
        })
        .on_press_down(move |event: &PressEvent| {
            if event.clicks == 0 {
                return;
            }
            if down_focused.get_untracked() {
                // Focus arrived before the press event (the platform focused
                // the dot on this pointer press): this press is the pointer's.
                pointer_pending.replace(false);
                down_show.set(false);
            } else {
                pointer_pending.replace(true);
            }
        })
        .on_press_up(move |event: &PressEvent| {
            if event.clicks > 0 && !up_focused.get_untracked() {
                pointer_pending.replace(false);
            }
        })
        .on_press(move |event: &PressEvent| {
            if event.clicks > 0 {
                if !press_focused.get_untracked() {
                    pointer_pending.replace(false);
                }
                press_show.set(false);
            }
        })
        .on_pan_start(move |_event: &PanEvent| {
            // A drag starts on the handle instead of a click: no focus
            // follows this press, so it must not leak into a later AT focus.
            pointer_pending.replace(false);
        })
        .child(handle_focus_ring(
            show_ring,
            viewport,
            disable_keyboard_a11y,
        ));

    let cursor_hub = hub.clone();
    let cursor_connectable = props.connectable;

    dot = dot
        .hit_slop(move || {
            EdgeInsets::all(nsh_core::element::px(px(resolve_hit_slop(
                hit_slop_prop.get(),
                tokens::number(tokens::HANDLE_HIT_SLOP, DEFAULT_HANDLE_HIT_SLOP),
            ))))
        })
        // A connectable handle is a connection target: crosshair while the
        // canvas accepts input, otherwise the default arrow. This explicit
        // cursor wins over the node frame's pointer.
        .cursor(move || {
            if cursor_connectable.get()
                && cursor_hub
                    .as_ref()
                    .is_some_and(ConnectionContext::input_allowed)
            {
                Cursor::Crosshair
            } else {
                Cursor::Default
            }
        })
        .role(AccessibilityRole::Button)
        .label(label.clone())
        .test_id(label.as_str())
        // In a flow canvas, `disableKeyboardA11y` removes the handle from
        // Tab with the canvas's own stops; outside one the handle keeps the
        // default focus-stop behavior.
        .focusable(move || disable_keyboard_a11y.is_none_or(|disabled| !disabled.get()));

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
        let left_variant = props.variant;
        let left_offset = props.offset;
        let top_hub = hub.clone();
        let top_node = node;
        let top_variant = props.variant;
        let top_offset = props.offset;

        dot = dot
            .absolute()
            .left(move || {
                nsh_core::element::px(px(left_hub.node_bounds(&left_node).map_or(0.0, |bounds| {
                    dot_origin(
                        bounds,
                        side,
                        left_offset.get(),
                        variant_extent(
                            left_variant.get(),
                            tokens::number(tokens::HANDLE_SIZE, HANDLE_DOT),
                            tokens::number(tokens::HANDLE_RING_SIZE, HANDLE_RING),
                        ),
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
                        top_offset.get(),
                        variant_extent(
                            top_variant.get(),
                            tokens::number(tokens::HANDLE_SIZE, HANDLE_DOT),
                            tokens::number(tokens::HANDLE_RING_SIZE, HANDLE_RING),
                        ),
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
        let layout_variant = props.variant;
        let layout_offset = props.offset;
        let layout_connectable = props.connectable;
        let layout_connectable_start = props.connectable_start;
        let layout_connectable_end = props.connectable_end;
        let layout_rule = props.rule;
        // A layout write is intentionally last-render-wins. The closure
        // reads props live because prop changes repaint through bindings
        // without rebuilding the component; registration follows at layout
        // cadence.
        dot = dot.on_layout(move |_bounds: &Bounds<Points>| {
            let Some(bounds) = layout_hub.node_bounds_untracked(&layout_handle.node_id) else {
                return;
            };

            if !layout_hub.node_connectable(&layout_handle.node_id) {
                layout_hub.registry().remove(&layout_key);
                return;
            }

            let live_variant = layout_variant.get_untracked();
            let live_offset = layout_offset.get_untracked();

            layout_hub.registry().insert(
                layout_key.clone(),
                RegisteredEntry {
                    handle: RegisteredHandle {
                        rect: handle_rect(
                            bounds,
                            layout_handle.position,
                            live_offset,
                            variant_extent(
                                live_variant,
                                tokens::number(tokens::HANDLE_SIZE, HANDLE_DOT),
                                tokens::number(tokens::HANDLE_RING_SIZE, HANDLE_RING),
                            ),
                        ),
                        ..layout_handle.clone()
                    },
                    node_bounds: bounds,
                    rule: layout_rule.get_untracked().map(|rule| rule.to_core()),
                    connectable: layout_connectable.get_untracked(),
                    connectable_start: layout_connectable_start.get_untracked(),
                    connectable_end: layout_connectable_end.get_untracked(),
                },
            );
        });

        let conn_x = hub.conn_x();
        let conn_y = hub.conn_y();
        let pan_hub = hub.clone();
        let pan_connectable = props.connectable;

        dot = dot
            .pan_values(Some(&conn_x), Some(&conn_y))
            // A locked canvas must not have the handle swallow the
            // gesture: no pan values, no claimed press.
            .pan_enabled(move || pan_hub.input_allowed() && pan_connectable.get())
            .pan_activation(pan_activation(hub.drag_threshold()));

        let start_hub = hub.clone();
        let start_handle = handle.clone();
        let start_connectable = props.connectable;
        let start_connectable_start = props.connectable_start;
        dot = dot.on_pan_start(move |event: &PanEvent| {
            if !start_hub.input_allowed()
                || !start_connectable.get_untracked()
                || !start_connectable_start.get_untracked()
            {
                return;
            }

            let freshest = start_hub.registry().handle(
                &start_handle.node_id,
                start_handle.kind,
                start_handle.id.as_deref(),
            );
            let handle = freshest.unwrap_or_else(|| start_handle.clone());

            let start = crate::core::hit::handle_anchor(&handle);
            let origin = Point {
                x: f64::from(event.origin.x.0),
                y: f64::from(event.origin.y.0),
            };

            start_hub.begin_pan(handle, start, origin, None);
        });

        let end_hub = hub.clone();
        let end_connectable = props.connectable;
        dot = dot.on_pan_end(move |event: &PanEvent| {
            if event.cancelled || !end_hub.input_allowed() || !end_connectable.get_untracked() {
                end_hub.cancel_pan();
            } else {
                end_hub.finish_pan(event.value_x.unwrap_or(0.0), event.value_y.unwrap_or(0.0));
            }
        });

        let press_hub = hub;
        let press_handle = handle;
        let press_connectable = props.connectable;
        let press_connectable_start = props.connectable_start;
        let press_connectable_end = props.connectable_end;
        let press_rule = props.rule;
        dot = dot.on_press(move || {
            if !press_hub.input_allowed() {
                return;
            }

            let freshest = press_hub.registry().handle(
                &press_handle.node_id,
                press_handle.kind,
                press_handle.id.as_deref(),
            );

            let entry = RegisteredEntry {
                handle: freshest.unwrap_or_else(|| press_handle.clone()),
                node_bounds: press_hub
                    .node_bounds_untracked(&press_handle.node_id)
                    .unwrap_or_default(),
                rule: press_rule.get_untracked().map(|rule| rule.to_core()),
                connectable: press_connectable.get_untracked(),
                connectable_start: press_connectable_start.get_untracked(),
                connectable_end: press_connectable_end.get_untracked(),
            };

            press_hub.press(&entry);
        });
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
                for extent in [8.0, 10.0] {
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
    fn variant_extent_selects_the_size_for_the_variant() {
        assert_eq!(
            variant_extent(HandleVariant::Dot, 8.0, 12.0),
            8.0,
            "the dot variant takes the dot size",
        );
        assert_eq!(
            variant_extent(HandleVariant::Ring, 8.0, 12.0),
            12.0,
            "the ring variant takes the ring size",
        );
    }

    #[test]
    fn connection_ink_classifies_idle_own_valid_and_invalid_sources() {
        let from = |node: &str, kind: HandleKind, id: Option<&str>| RegisteredHandle {
            node_id: node.to_owned(),
            id: id.map(str::to_owned),
            kind,
            position: FlowPosition::Right,
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: 8.0,
                height: 8.0,
            },
        };
        let own_id = Some("out".to_owned());

        assert_eq!(
            connection_ink_class(None, "a", HandleKind::Source, own_id.as_deref()),
            ConnectionInkClass::Idle,
            "no active connection is idle",
        );
        assert_eq!(
            connection_ink_class(
                Some(&from("a", HandleKind::Source, Some("out"))),
                "a",
                HandleKind::Source,
                own_id.as_deref(),
            ),
            ConnectionInkClass::Idle,
            "the connection's own source handle is idle",
        );
        assert_eq!(
            connection_ink_class(
                Some(&from("b", HandleKind::Target, None)),
                "a",
                HandleKind::Source,
                own_id.as_deref(),
            ),
            ConnectionInkClass::ValidOpposite,
            "an opposite-kind source is a valid target relationship",
        );
        assert_eq!(
            connection_ink_class(
                Some(&from("b", HandleKind::Source, None)),
                "a",
                HandleKind::Source,
                own_id.as_deref(),
            ),
            ConnectionInkClass::InvalidSameKind,
            "a same-kind source from another handle is invalid",
        );
    }

    #[test]
    fn connection_ink_treats_an_empty_id_and_no_id_as_the_same_handle() {
        let from = |id: Option<&str>| RegisteredHandle {
            node_id: "a".to_owned(),
            id: id.map(str::to_owned),
            kind: HandleKind::Source,
            position: FlowPosition::Right,
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: 8.0,
                height: 8.0,
            },
        };

        assert_eq!(
            connection_ink_class(Some(&from(Some(""))), "a", HandleKind::Source, None),
            ConnectionInkClass::Idle,
            "an explicit empty id is idle against an absent id on the same handle",
        );
        assert_eq!(
            connection_ink_class(Some(&from(None)), "a", HandleKind::Source, Some("")),
            ConnectionInkClass::Idle,
            "an absent id is idle against an explicit empty id on the same handle",
        );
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
