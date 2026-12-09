//! Screen-space overlays for the canvas: panels, toolbars, portals, and the
//! attribution.

use nsh_base::theme;
use nsh_core::element::Color;
use nsh_core::prelude::*;

use crate::bridge::{NodeRender, PanelPosition, node_bounds};
use crate::components::flow_view::LiveDrag;
use crate::components::flow_view::NshFlowViewScope;
use crate::core::edges::{DEFAULT_CURVATURE, EdgeEndpoint, FlowPosition, bezier_control_points};
use crate::core::viewport::{Point, Rect};

/// The vertical alignment of an overlay slot.
#[derive(Clone, Copy)]
pub(crate) enum Align {
    /// Top/left.
    Start,

    /// Center.
    Center,

    /// Bottom/right.
    End,
}

/// The axis alignments a panel position asks for: (vertical, horizontal).
pub(crate) fn panel_aligns(position: PanelPosition) -> (Align, Align) {
    match position {
        PanelPosition::TopLeft => (Align::Start, Align::Start),
        PanelPosition::TopCenter => (Align::Start, Align::Center),
        PanelPosition::TopRight => (Align::Start, Align::End),
        PanelPosition::CenterLeft => (Align::Center, Align::Start),
        PanelPosition::CenterRight => (Align::Center, Align::End),
        PanelPosition::BottomLeft => (Align::End, Align::Start),
        PanelPosition::BottomCenter => (Align::End, Align::Center),
        PanelPosition::BottomRight => (Align::End, Align::End),
    }
}

/// The full-size slot a panel position asks for: a column that passes presses
/// through to its children, aligned like the position.
pub(crate) fn panel_slot(position: PanelPosition) -> View {
    let (vertical, horizontal) = panel_aligns(position);
    let mut slot = view()
        .absolute()
        .inset_0()
        .p_2()
        .pointer_events(PointerEvents::BoxNone);

    slot = match vertical {
        Align::Start => slot.justify_start(),
        Align::Center => slot.justify_center(),
        Align::End => slot.justify_end(),
    };

    match horizontal {
        Align::Start => slot.items_start(),
        Align::Center => slot.items_center(),
        Align::End => slot.items_end(),
    }
}

/// The props of [`NshFlowPanel`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct NshFlowPanelProps {
    /// Where the panel sits over the canvas (default: top-left).
    #[prop(default = PanelPosition::TopLeft)]
    pub position: Prop<PanelPosition>,

    /// What screen readers call the panel; none leaves it unnamed.
    pub label: Prop<Option<String>>,

    /// The panel's content.
    pub children: Prop<Children>,
}

/// An overlay slot at one of eight positions over the canvas.
#[component]
pub fn NshFlowPanel(props: NshFlowPanelProps) -> impl IntoElement {
    panel_slot(props.position.get_untracked())
        .child(
            view()
                .rounded(move || theme().radius)
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().popover)
                .shadow_sm()
                .p_2()
                .role(AccessibilityRole::Group)
                .optional_label(move || props.label.get().map(Into::into))
                .child(props.children.get()),
        )
        .into_element()
}

/// The props of [`NshFlowViewportPortal`] and [`NshFlowEdgeLabelRenderer`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct PortalProps {
    /// The content, positioned in flow points.
    pub children: Prop<Children>,

    /// What screen readers call the layer (a portal of annotations, say).
    pub label: Prop<Option<String>>,
}

/// Children laid out in flow coordinates above the nodes.
#[component]
pub fn NshFlowViewportPortal(props: PortalProps) -> impl IntoElement {
    let Some(scope) = use_context::<NshFlowViewScope>() else {
        return view().into_element();
    };

    let label = props.label;
    let labels = scope.labels;
    transformed_layer(&scope, props.children.get(), move || {
        label.get().unwrap_or_else(|| labels.get().viewport_overlay)
    })
}

/// App content at flow coordinates above the edges, for edge labels.
#[component]
pub fn NshFlowEdgeLabelRenderer(props: PortalProps) -> impl IntoElement {
    let Some(scope) = use_context::<NshFlowViewScope>() else {
        return view().into_element();
    };

    let label = props.label;
    let labels = scope.labels;
    transformed_layer(&scope, props.children.get(), move || {
        label.get().unwrap_or_else(|| labels.get().edge_labels)
    })
}

/// The default for [`NshFlowEdgeTextProps::show_bg`], matching upstream.
pub(crate) const DEFAULT_EDGE_TEXT_SHOW_BG: bool = true;

/// The default background padding in flow points.
pub(crate) const DEFAULT_EDGE_TEXT_BG_PADDING: f64 = 4.0;

/// The default background corner radius in flow points.
pub(crate) const DEFAULT_EDGE_TEXT_BG_RADIUS: f64 = 2.0;

/// The props of [`NshFlowEdgeText`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct NshFlowEdgeTextProps {
    /// The flow-space x position the label centers on. Required.
    pub x: Prop<f64>,

    /// The flow-space y position the label centers on. Required.
    pub y: Prop<f64>,

    /// The text to show. Required.
    pub label: Prop<String>,

    /// Whether the label paints a background box (default: true).
    #[prop(default = DEFAULT_EDGE_TEXT_SHOW_BG)]
    pub show_bg: Prop<bool>,

    /// Background padding in flow points (default: 4).
    #[prop(default = DEFAULT_EDGE_TEXT_BG_PADDING)]
    pub bg_padding: Prop<f64>,

    /// Background corner radius in flow points (default: 2).
    #[prop(default = DEFAULT_EDGE_TEXT_BG_RADIUS)]
    pub bg_radius: Prop<f64>,

    /// Text color; absent uses `card-foreground`.
    pub color: Prop<Option<Color>>,
}

/// Text at a flow-space point, for an edge label or a custom edge's content.
///
/// The label centers itself on (`x`, `y`) and follows the canvas's pan and zoom
/// when it is a child of [`NshFlowView`](crate::NshFlowView). It takes no
/// presses. The label is a single line and never wraps, like upstream's SVG
/// `<text>`: long labels overflow their center point rather than wrapping.
/// The label paints a `card` background box by default; turn `show_bg` off
/// for bare text.
#[component]
pub fn NshFlowEdgeText(props: NshFlowEdgeTextProps) -> impl IntoElement {
    let x = props.x;
    let y = props.y;
    let label = props.label;
    let show_bg = props.show_bg;
    let bg_padding = props.bg_padding;
    let bg_radius = props.bg_radius;
    let color = props.color;
    let size = signal((0.0_f64, 0.0_f64));
    let scope = use_context::<NshFlowViewScope>();

    let content = view()
        .rounded(move || {
            px(points(if show_bg.get() {
                bg_radius.get().max(0.0)
            } else {
                0.0
            }))
        })
        .bg(move || {
            if show_bg.get() {
                theme().card
            } else {
                AdaptiveColor::from(Color::TRANSPARENT)
            }
        })
        .p(move || {
            px(points(if show_bg.get() {
                bg_padding.get().max(0.0)
            } else {
                0.0
            }))
        })
        .on_layout(move |bounds: &Bounds<Points>| {
            let measured = (
                f64::from(bounds.size.width.0),
                f64::from(bounds.size.height.0),
            );

            size.update(|current| {
                if *current != measured {
                    *current = measured;
                }
            });
        })
        .child(
            text(move || label.get())
                // The label never wraps: the layer below is zero-size, and
                // since the 0.9 layout update an abspos text measures against
                // that zero width instead of its own content, stacking one
                // character per character. No wrap measures the text at its
                // natural width, so the available space no longer matters.
                .whitespace_nowrap()
                .text_sm()
                .text_color(move || {
                    color
                        .get()
                        .map_or_else(|| theme().card_foreground, AdaptiveColor::from)
                }),
        );

    let positioned = view()
        .absolute()
        .left(move || px(points(x.get() - size.get().0 * 0.5)))
        .top(move || px(points(y.get() - size.get().1 * 0.5)))
        .opacity(move || {
            if label.get().is_empty() {
                0.0_f32
            } else {
                1.0_f32
            }
        })
        .pointer_events(PointerEvents::None)
        .child(content);

    let mut layer = view()
        .absolute()
        .left(px(0.0))
        .top(px(0.0))
        .origin_top_left()
        .pointer_events(PointerEvents::None);

    if let Some(scope) = scope {
        layer = layer
            .bind_translate_x(&scope.pan_x.add(&scope.gesture_offset_x))
            .bind_translate_y(&scope.pan_y.add(&scope.gesture_offset_y))
            .bind_scale(&scope.zoom);
    }

    layer.child(positioned).into_element()
}

/// A view over the canvas whose content is translated and scaled like the
/// graph.
fn transformed_layer(
    scope: &NshFlowViewScope,
    children: Children,
    label: impl Fn() -> String + 'static,
) -> AnyElement {
    // A full-size layer, so abspos content measures against the
    // canvas width: a zero-size layer would pass the platform engines
    // a zero available width, stacking bare text one character per
    // character since the 0.9 layout update. The layer itself takes no
    // presses, so its size adds no hit area.
    view()
        .absolute()
        .inset_0()
        .origin_top_left()
        .bind_translate_x(&scope.pan_x.add(&scope.gesture_offset_x))
        .bind_translate_y(&scope.pan_y.add(&scope.gesture_offset_y))
        .bind_scale(&scope.zoom)
        .pointer_events(PointerEvents::BoxNone)
        .label(label)
        .child(children)
        .into_element()
}

/// Where a toolbar sits relative to its anchor.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum ToolbarPosition {
    /// Above the anchor.
    #[default]
    Top,

    /// Right of the anchor.
    Right,

    /// Below the anchor.
    Bottom,

    /// Left of the anchor.
    Left,
}

/// How a toolbar slides along its side.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum ToolbarAlign {
    /// The start of the side.
    Start,

    /// The middle.
    #[default]
    Center,

    /// The end of the side.
    End,
}

/// The props of [`NshFlowNodeToolbar`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct NshFlowNodeToolbarProps {
    /// Which side of the anchor the toolbar sits on (default: top).
    #[prop(default)]
    pub position: Prop<ToolbarPosition>,

    /// Where it slides along that side (default: center).
    #[prop(default)]
    pub align: Prop<ToolbarAlign>,

    /// How far it sits outside the anchor, in points (default: 8).
    #[prop(default = DEFAULT_TOOLBAR_OFFSET)]
    pub offset: Prop<f64>,

    /// The node to anchor to; absent follows the selection.
    pub node: Prop<Option<String>>,

    /// The nodes to anchor to; takes precedence over `node` and the
    /// selection. Hidden and unplaced ids are skipped, so the toolbar shows
    /// while at least one listed node is placed and visible; an empty list,
    /// or one with nothing placed, anchors to nothing.
    pub nodes: Prop<Option<Vec<String>>>,

    /// Whether it shows (default: true).
    #[prop(default = true)]
    pub is_visible: Prop<bool>,

    /// The toolbar's content.
    pub children: Prop<Children>,
}

/// The props of [`NshFlowEdgeToolbar`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct NshFlowEdgeToolbarProps {
    /// Which side of the anchor the toolbar sits on (default: top).
    #[prop(default)]
    pub position: Prop<ToolbarPosition>,

    /// Where it slides along that side (default: center).
    #[prop(default)]
    pub align: Prop<ToolbarAlign>,

    /// How far it sits outside the anchor, in points (default: 8).
    #[prop(default = DEFAULT_TOOLBAR_OFFSET)]
    pub offset: Prop<f64>,

    /// The edge to anchor to; absent follows the selection.
    pub edge: Prop<Option<String>>,

    /// Whether it shows (default: true).
    #[prop(default = true)]
    pub is_visible: Prop<bool>,

    /// The toolbar's content.
    pub children: Prop<Children>,
}

/// A toolbar anchored to a selected node.
#[component]
pub fn NshFlowNodeToolbar(props: NshFlowNodeToolbarProps) -> impl IntoElement {
    let Some(scope) = use_context::<NshFlowViewScope>() else {
        return view().into_element();
    };

    let nodes = scope.placed;
    let selection = scope.selection;
    let live_drag = scope.live_drag;
    let node = props.node;
    let group = props.nodes;
    let is_visible = props.is_visible;
    let position = props.position.get_untracked();
    let align = props.align.get_untracked();
    let offset = props.offset.get_untracked();
    let anchor = signal(None::<Rect>);

    effect(move || {
        if !is_visible.get() {
            anchor.set(None);
            return;
        }

        let list = nodes.get();
        let selection = selection.get();
        let wanted = node.get();
        let group = group.get();
        let live = live_drag.get();
        anchor.set(toolbar_bounds(
            &list,
            &selection,
            wanted.as_deref(),
            group.as_deref(),
            live.as_ref(),
        ));
    });

    let labels = scope.labels;
    toolbar_layer(
        &scope,
        anchor,
        position,
        align,
        offset,
        move || labels.get().node_toolbar,
        props.children.get(),
    )
}

/// A toolbar anchored to a selected edge's painted midpoint.
#[component]
pub fn NshFlowEdgeToolbar(props: NshFlowEdgeToolbarProps) -> impl IntoElement {
    let Some(scope) = use_context::<NshFlowViewScope>() else {
        return view().into_element();
    };

    let nodes = scope.placed;
    let edges = scope.edges;
    let edge = props.edge;
    let is_visible = props.is_visible;
    let position = props.position.get_untracked();
    let align = props.align.get_untracked();
    let offset = props.offset.get_untracked();
    let anchor = signal(None::<Rect>);

    effect(move || {
        if !is_visible.get() {
            anchor.set(None);
            return;
        }

        let list = nodes.get();
        let edge_list = edges.get();
        let wanted = edge.get();
        let edge = edge_list.iter().find(|edge| {
            wanted
                .as_deref()
                .map_or(edge.selected, |wanted| edge.id == wanted)
        });

        let Some(edge) = edge else {
            anchor.set(None);
            return;
        };
        let (Some(source), Some(target)) = (
            list.iter().find(|node| node.id == edge.source),
            list.iter().find(|node| node.id == edge.target),
        ) else {
            anchor.set(None);
            return;
        };

        let (from, to, from_side, to_side) = edge_ends(
            right_handle(node_bounds(source)),
            left_handle(node_bounds(target)),
        );
        let (first, second) = bezier_control_points(
            EdgeEndpoint {
                point: from,
                side: from_side,
            },
            EdgeEndpoint {
                point: to,
                side: to_side,
            },
            DEFAULT_CURVATURE,
        );
        let middle = Point {
            x: (from.x + 3.0 * first.x + 3.0 * second.x + to.x) / 8.0,
            y: (from.y + 3.0 * first.y + 3.0 * second.y + to.y) / 8.0,
        };

        anchor.set(Some(Rect {
            x: middle.x,
            y: middle.y,
            width: 0.0,
            height: 0.0,
        }));
    });

    let labels = scope.labels;
    toolbar_layer(
        &scope,
        anchor,
        position,
        align,
        offset,
        move || labels.get().edge_toolbar,
        props.children.get(),
    )
}

/// Places a toolbar's content, which is built once, next to the anchor its
/// signal reports.
fn toolbar_layer(
    scope: &NshFlowViewScope,
    anchor: Signal<Option<Rect>>,
    position: ToolbarPosition,
    align: ToolbarAlign,
    offset: f64,
    label: impl Fn() -> String + 'static,
    children: Children,
) -> AnyElement {
    let offset = sanitize_offset(offset);

    let left = move || anchor.get().map_or(0.0, |anchor| anchor.x);
    let top = move || anchor.get().map_or(0.0, |anchor| anchor.y);
    let width = move || anchor.get().map_or(1.0, |anchor| anchor.width.max(1.0));
    let height = move || anchor.get().map_or(1.0, |anchor| anchor.height.max(1.0));

    let surface = view()
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().popover)
        .shadow_sm()
        .p_1()
        .flex_row()
        .gap_1()
        .role(AccessibilityRole::Toolbar)
        .label(label)
        .child(children);

    let bar = match position {
        ToolbarPosition::Top => view()
            .absolute()
            .left(px(0.0))
            .bottom(move || px(points(height() + offset)))
            .w(move || px(points(width())))
            .flex_row(),
        ToolbarPosition::Bottom => view()
            .absolute()
            .left(px(0.0))
            .top(move || px(points(height() + offset)))
            .w(move || px(points(width())))
            .flex_row(),
        ToolbarPosition::Left => view()
            .absolute()
            .top(px(0.0))
            .right(move || px(points(width() + offset)))
            .h(move || px(points(height())))
            .flex_col(),
        ToolbarPosition::Right => view()
            .absolute()
            .top(px(0.0))
            .left(move || px(points(width() + offset)))
            .h(move || px(points(height())))
            .flex_col(),
    };

    // The bar spans the anchor for alignment but only the surface takes
    // presses; the anchor box is the node itself, whose presses must go
    // through.
    let bar = bar.pointer_events(PointerEvents::BoxNone);

    let bar = match align {
        ToolbarAlign::Start => bar.justify_start(),
        ToolbarAlign::Center => bar.justify_center(),
        ToolbarAlign::End => bar.justify_end(),
    };

    // Zero-size, so the layer itself covers nothing; the holder below is the
    // only part with a hit area.
    view()
        .absolute()
        .left(px(0.0))
        .top(px(0.0))
        .origin_top_left()
        .bind_translate_x(&scope.pan_x.add(&scope.gesture_offset_x))
        .bind_translate_y(&scope.pan_y.add(&scope.gesture_offset_y))
        .bind_scale(&scope.zoom)
        .pointer_events(PointerEvents::BoxNone)
        .child(
            view()
                .absolute()
                .left(move || px(points(left())))
                .top(move || px(points(top())))
                .w(move || px(points(width())))
                .h(move || px(points(height())))
                .pointer_events(PointerEvents::BoxNone)
                .style_when(move || anchor.get().is_none(), Styled::hidden)
                .child(bar.child(surface)),
        )
        .into_element()
}

/// The gap a toolbar leaves outside its anchor.
///
/// A negative offset touches the anchor, and a non-finite one falls back to
/// this gap.
fn sanitize_offset(offset: f64) -> f64 {
    if offset.is_finite() {
        offset.max(0.0)
    } else {
        DEFAULT_TOOLBAR_OFFSET
    }
}

const DEFAULT_TOOLBAR_OFFSET: f64 = 8.0;

/// The box a node toolbar anchors to: the union of the named nodes, the
/// named node, or the first selected.
///
/// A node that a live drag carries is shifted by the gesture's flow offset,
/// so the toolbar follows the node before the drag commits.
fn toolbar_bounds(
    nodes: &[NodeRender],
    selection: &std::collections::BTreeSet<String>,
    node: Option<&str>,
    group: Option<&[String]>,
    live: Option<&LiveDrag>,
) -> Option<Rect> {
    if let Some(ids) = group {
        return union_bounds(nodes, ids, live);
    }

    let node = anchored_node(nodes, selection, node)?;
    let mut bounds = node_bounds(&node);

    if let Some(live) = live.filter(|live| live.ids.contains(&node.id)) {
        bounds.x += live.offset.x;
        bounds.y += live.offset.y;
    }

    Some(bounds)
}

/// The union of the placed boxes of `ids`, skipping hidden nodes.
fn union_bounds(nodes: &[NodeRender], ids: &[String], live: Option<&LiveDrag>) -> Option<Rect> {
    let mut union: Option<Rect> = None;

    for id in ids {
        let Some(node) = nodes.iter().find(|node| node.id == *id && !node.hidden) else {
            continue;
        };
        let mut bounds = node_bounds(node);

        if let Some(live) = live.filter(|live| live.ids.contains(id)) {
            bounds.x += live.offset.x;
            bounds.y += live.offset.y;
        }

        union = Some(match union {
            None => bounds,
            Some(current) => {
                let x = current.x.min(bounds.x);
                let y = current.y.min(bounds.y);
                let right = (current.x + current.width).max(bounds.x + bounds.width);
                let bottom = (current.y + current.height).max(bounds.y + bounds.height);

                Rect {
                    x,
                    y,
                    width: right - x,
                    height: bottom - y,
                }
            }
        });
    }

    union
}

/// The node a toolbar anchors to: the named one, else the first selected.
fn anchored_node(
    nodes: &[NodeRender],
    selection: &std::collections::BTreeSet<String>,
    wanted: Option<&str>,
) -> Option<crate::bridge::NodeRender> {
    nodes
        .iter()
        .find(|node| {
            wanted.map_or_else(|| selection.contains(&node.id), |wanted| node.id == wanted)
        })
        .cloned()
}

/// The props of [`NshFlowAttribution`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct NshFlowAttributionProps {
    /// Where the mark sits (default: bottomRight).
    #[prop(default = PanelPosition::BottomRight)]
    pub position: Prop<PanelPosition>,

    /// The text it shows (default: `"nsh-flow"`).
    pub label: Prop<Option<String>>,
}

/// The small "nsh-flow" mark a canvas can show.
#[component]
pub fn NshFlowAttribution(props: NshFlowAttributionProps) -> impl IntoElement {
    let label = props.label;
    let caption = move || label.get().unwrap_or_else(|| "nsh-flow".to_owned());

    panel_slot(props.position.get_untracked()).child(
        text(caption)
            .text_xs()
            .text_color(move || theme().muted_foreground)
            .pointer_events(PointerEvents::None),
    )
}

/// The default attribution [`NshFlowView`](crate::NshFlowView) shows unless turned
/// off.
pub(crate) fn default_attribution(position: PanelPosition) -> View {
    panel_slot(position).child(
        text("nsh-flow")
            .text_xs()
            .text_color(move || theme().muted_foreground)
            .pointer_events(PointerEvents::None),
    )
}

/// The two points and sides a painted edge uses: the dominant axis picks the
/// pair, so a vertically stacked edge anchors sensibly too.
fn edge_ends(from: Point, to: Point) -> (Point, Point, FlowPosition, FlowPosition) {
    if (to.x - from.x).abs() >= (to.y - from.y).abs() {
        (from, to, FlowPosition::Right, FlowPosition::Left)
    } else {
        (
            Point {
                x: f64::midpoint(from.x, to.x),
                y: from.y,
            },
            Point {
                x: f64::midpoint(from.x, to.x),
                y: to.y,
            },
            FlowPosition::Bottom,
            FlowPosition::Top,
        )
    }
}

/// The endpoint a node's right side midpoint draws to.
fn right_handle(bounds: Rect) -> Point {
    Point {
        x: bounds.x + bounds.width,
        y: bounds.y + bounds.height * 0.5,
    }
}

/// The endpoint a node's left side midpoint draws to.
fn left_handle(bounds: Rect) -> Point {
    Point {
        x: bounds.x,
        y: bounds.y + bounds.height * 0.5,
    }
}

/// The positions an overlay's flow-space content is drawn at.
///
/// The canvas transform is `f32`; flow coordinates in its range draw at that
/// precision.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the renderer transforms are f32; flow values in that range draw with f32 precision"
)]
fn points(value: f64) -> f32 {
    value as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::NodeRender;
    use std::collections::BTreeSet;

    #[test]
    fn edge_text_defaults_show_its_background() {
        const { assert!(DEFAULT_EDGE_TEXT_SHOW_BG, "the label box shows by default") };
        assert_eq!(DEFAULT_EDGE_TEXT_BG_PADDING, 4.0);
        assert_eq!(DEFAULT_EDGE_TEXT_BG_RADIUS, 2.0);
    }

    #[test]
    fn a_panel_position_maps_to_its_two_alignments() {
        assert!(matches!(
            panel_aligns(PanelPosition::TopLeft),
            (Align::Start, Align::Start)
        ));
        assert!(matches!(
            panel_aligns(PanelPosition::TopRight),
            (Align::Start, Align::End)
        ));
        assert!(matches!(
            panel_aligns(PanelPosition::TopCenter),
            (Align::Start, Align::Center)
        ));
        assert!(matches!(
            panel_aligns(PanelPosition::BottomCenter),
            (Align::End, Align::Center)
        ));
        assert!(matches!(
            panel_aligns(PanelPosition::CenterLeft),
            (Align::Center, Align::Start)
        ));
        assert!(matches!(
            panel_aligns(PanelPosition::CenterRight),
            (Align::Center, Align::End)
        ));
        assert!(matches!(
            panel_aligns(PanelPosition::BottomLeft),
            (Align::End, Align::Start)
        ));
        assert!(matches!(
            panel_aligns(PanelPosition::BottomRight),
            (Align::End, Align::End)
        ));
    }

    #[test]
    fn a_horizontal_edge_keeps_the_right_to_left_handles() {
        let from = Point { x: 0.0, y: 0.0 };
        let to = Point { x: 100.0, y: 10.0 };

        let (start, end, from_side, to_side) = edge_ends(from, to);

        assert_eq!((start, end), (from, to));
        assert_eq!(
            (from_side, to_side),
            (FlowPosition::Right, FlowPosition::Left)
        );
    }

    #[test]
    fn a_vertical_edge_uses_the_bottom_to_top_handles() {
        let (start, end, from_side, to_side) =
            edge_ends(Point { x: 0.0, y: 0.0 }, Point { x: 10.0, y: 100.0 });

        assert_eq!(from_side, FlowPosition::Bottom);
        assert_eq!(to_side, FlowPosition::Top);
        assert!((start.x - 5.0).abs() < f64::EPSILON, "the midpoint on x");
        assert!((end.x - 5.0).abs() < f64::EPSILON);
    }

    #[test]
    fn an_offset_below_zero_touches_the_anchor() {
        assert_eq!(sanitize_offset(-4.0), 0.0);
        assert_eq!(sanitize_offset(12.0), 12.0);
        assert_eq!(sanitize_offset(f64::NAN), DEFAULT_TOOLBAR_OFFSET);
        assert_eq!(sanitize_offset(f64::INFINITY), DEFAULT_TOOLBAR_OFFSET);
    }

    #[test]
    fn a_toolbar_unions_the_listed_nodes() {
        let nodes = [
            NodeRender::new("a", 10.0, 20.0, "A"),
            NodeRender::new("b", 300.0, 100.0, "B"),
            NodeRender::new("c", 200.0, 80.0, "C"),
        ];
        let ids = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];

        assert_eq!(
            toolbar_bounds(&nodes, &BTreeSet::new(), Some("a"), Some(&ids), None),
            Some(Rect {
                x: 10.0,
                y: 20.0,
                width: 440.0,
                height: 136.0,
            }),
            "the group list wins over the single node and spans overlapping boxes",
        );
    }

    #[test]
    fn a_hidden_listed_node_does_not_extend_the_union() {
        let mut hidden = NodeRender::new("b", 300.0, 100.0, "B");
        hidden.hidden = true;
        let nodes = [NodeRender::new("a", 10.0, 20.0, "A"), hidden];
        let ids = vec!["a".to_owned(), "b".to_owned()];

        let bounds = toolbar_bounds(&nodes, &BTreeSet::new(), None, Some(&ids), None)
            .expect("one visible node has a box");
        assert_eq!(
            bounds,
            Rect {
                x: 10.0,
                y: 20.0,
                width: 150.0,
                height: 56.0,
            },
        );
    }

    #[test]
    fn an_empty_or_unplaced_nodes_list_shows_nothing() {
        let nodes = [NodeRender::new("a", 10.0, 20.0, "A")];

        assert_eq!(
            toolbar_bounds(&nodes, &BTreeSet::new(), Some("a"), Some(&[]), None),
            None,
            "an explicit empty list anchors to nothing, even over a named node",
        );
        assert_eq!(
            toolbar_bounds(
                &nodes,
                &BTreeSet::new(),
                None,
                Some(&["missing".to_owned()]),
                None,
            ),
            None,
        );
    }

    #[test]
    fn the_single_node_form_still_follows_the_named_node_or_selection() {
        let nodes = [
            NodeRender::new("a", 10.0, 20.0, "A"),
            NodeRender::new("b", 300.0, 100.0, "B"),
        ];
        let selection = BTreeSet::from(["b".to_owned()]);

        let named = toolbar_bounds(&nodes, &selection, Some("a"), None, None).expect("a is placed");
        assert_eq!((named.x, named.y), (10.0, 20.0));

        let selected = toolbar_bounds(&nodes, &selection, None, None, None).expect("b is selected");
        assert_eq!((selected.x, selected.y), (300.0, 100.0));
    }

    #[test]
    fn a_live_drag_shifts_the_toolbar_anchor() {
        let nodes = [
            NodeRender::new("a", 10.0, 20.0, "A"),
            NodeRender::new("b", 300.0, 100.0, "B"),
        ];
        let selection = BTreeSet::from(["a".to_owned()]);
        let live = LiveDrag {
            ids: std::rc::Rc::new(BTreeSet::from(["a".to_owned()])),
            offset: crate::core::viewport::Point { x: 40.0, y: 15.0 },
        };

        let bounds =
            toolbar_bounds(&nodes, &selection, None, None, Some(&live)).expect("a is placed");

        assert_eq!(
            (bounds.x, bounds.y),
            (50.0, 35.0),
            "the toolbar follows the node the gesture carries",
        );
    }

    #[test]
    fn a_toolbar_anchors_to_the_named_node_or_the_first_selected() {
        let nodes = [
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 100.0, 0.0, "B"),
        ];
        let selection = BTreeSet::from(["b".to_owned()]);

        assert_eq!(
            anchored_node(&nodes, &selection, Some("a")).map(|node| node.id),
            Some("a".to_owned()),
            "a named node wins over the selection",
        );
        assert_eq!(
            anchored_node(&nodes, &selection, None).map(|node| node.id),
            Some("b".to_owned()),
        );
        assert_eq!(
            anchored_node(&nodes, &BTreeSet::new(), None).map(|node| node.id),
            None,
            "no selection means no anchor",
        );
        assert_eq!(
            anchored_node(&nodes, &selection, Some("missing")).map(|node| node.id),
            None,
        );
    }
}
