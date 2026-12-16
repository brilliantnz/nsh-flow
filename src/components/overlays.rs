//! Screen-space overlays for the canvas: panels, toolbars, portals, and the
//! attribution.

use std::rc::Rc;

use nsh_base::theme;
use nsh_core::element::Color;
use nsh_core::prelude::*;

use crate::bridge::{NodeRender, PanelPosition};
use crate::components::flow_view::NshFlowViewScope;
use crate::components::flow_view::placement::PlacedNodes;
use crate::components::geom::px;
use crate::core::edges::{DEFAULT_CURVATURE, EdgeEndpoint, FlowPosition, bezier_control_points};
use crate::core::viewport::{Point, Rect};

/// The full-size slot a panel position asks for: a column that passes presses
/// through to its children, aligned like the position.
pub(crate) fn panel_slot(position: PanelPosition) -> View {
    let (vertical, horizontal) = position.aligns();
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

/// The live form of [`panel_slot`]: the same full-size slot, aligned by
/// the position prop's binding so a runtime position change re-aligns it
/// without rebuilding the component.
pub(crate) fn panel_slot_live(position: Prop<PanelPosition>) -> View {
    view()
        .absolute()
        .inset_0()
        .p_2()
        .pointer_events(PointerEvents::BoxNone)
        .justify_start()
        .items_start()
        .style_when(
            move || position.get().aligns().0 == Align::Center,
            Styled::justify_center,
        )
        .style_when(
            move || position.get().aligns().0 == Align::End,
            Styled::justify_end,
        )
        .style_when(
            move || position.get().aligns().1 == Align::Center,
            Styled::items_center,
        )
        .style_when(
            move || position.get().aligns().1 == Align::End,
            Styled::items_end,
        )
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
    panel_slot_live(props.position)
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
/// presses. The label paints a `card` background box by default; turn
/// `show_bg` off for bare text.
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
        // A label never wraps: in this shrink-to-fit box the text would
        // otherwise break at its narrowest width and stack one glyph per
        // line instead of sizing the box to the whole string.
        .whitespace_nowrap()
        .rounded(move || {
            nsh_core::element::px(px(if show_bg.get() {
                bg_radius.get().max(0.0)
            } else {
                0.0
            }))
        })
        .bg(move || {
            if show_bg.get() {
                crate::components::tokens::color(
                    crate::components::tokens::EDGE_LABEL_BACKGROUND,
                    || theme().card,
                )
            } else {
                AdaptiveColor::from(Color::TRANSPARENT)
            }
        })
        .p(move || {
            nsh_core::element::px(px(if show_bg.get() {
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
        .child(text(move || label.get()).text_sm().text_color(move || {
            // The `color` prop wins; unset, the label token reads over the
            // `card-foreground` role the label has always used.
            color.get().map_or_else(
                || {
                    crate::components::tokens::color(
                        crate::components::tokens::EDGE_LABEL_COLOR,
                        || theme().card_foreground,
                    )
                },
                AdaptiveColor::from,
            )
        }));

    let positioned = view()
        .absolute()
        .left(move || nsh_core::element::px(px(x.get() - size.get().0 * 0.5)))
        .top(move || nsh_core::element::px(px(y.get() - size.get().1 * 0.5)))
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
        .left(nsh_core::element::px(0.0))
        .top(nsh_core::element::px(0.0))
        .origin_top_left()
        .pointer_events(PointerEvents::None);

    if let Some(scope) = scope {
        layer = layer
            .bind_translate_x(&scope.pan_x.add(&scope.gesture_offset_x))
            .bind_translate_y(&scope.pan_y.add(&scope.gesture_offset_y))
            .bind_scale(&scope.zoom_display);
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
    // A zero-size origin: the transform places the children, and the layer
    // itself never covers the canvas or takes a press.
    view()
        .absolute()
        .left(nsh_core::element::px(0.0))
        .top(nsh_core::element::px(0.0))
        .origin_top_left()
        .bind_translate_x(&scope.pan_x.add(&scope.gesture_offset_x))
        .bind_translate_y(&scope.pan_y.add(&scope.gesture_offset_y))
        .bind_scale(&scope.zoom_display)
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

/// How a toolbar slides along its side: an alias of upstream `nsh_core::overlay::Align`.
///
/// The TSX name is `Align` (type aliases are erased from the generated
/// declarations); the values are unchanged (`start`, `center`, `end`,
/// defaulting to `center`).
pub type ToolbarAlign = Align;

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
    let node = props.node;
    let group = props.nodes;
    let is_visible = props.is_visible;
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
        anchor.set(toolbar_bounds(
            &list,
            &selection.nodes,
            wanted.as_deref(),
            group.as_deref(),
        ));
    });

    let labels = scope.labels;
    toolbar_layer(
        &scope,
        anchor,
        props.position,
        props.align,
        props.offset,
        move || labels.get().node_toolbar,
        props.children.get(),
    )
}

/// A toolbar anchored to a selected edge's painted label anchor.
#[component]
pub fn NshFlowEdgeToolbar(props: NshFlowEdgeToolbarProps) -> impl IntoElement {
    let Some(scope) = use_context::<NshFlowViewScope>() else {
        return view().into_element();
    };

    let nodes = scope.placed;
    let edges = scope.edges;
    let routed_edges = scope.routed_edges;
    let edges_by_id = scope.edges_by_id;
    let selection = scope.selection;
    let edge = props.edge;
    let is_visible = props.is_visible;
    let anchor = signal(None::<Rect>);

    effect(move || {
        if !is_visible.get() {
            anchor.set(None);
            return;
        }

        let list = nodes.get();
        let edge_list = edges.get();
        let routed = routed_edges.get();
        let by_id = edges_by_id.get();
        let selected = selection.get();
        let wanted = edge.get();
        // A named edge resolves through the id index; the selection
        // fallback keeps the first selected edge in graph order.
        let found = match wanted.as_deref() {
            Some(wanted) => by_id.get(wanted).and_then(|&index| edge_list.get(index)),
            None => edge_list
                .iter()
                .find(|edge| selected.contains_edge(&edge.id)),
        };

        let Some(edge) = found else {
            anchor.set(None);
            return;
        };

        // The shared routed generation's label anchor: the same point
        // the painted edge's label sits on, for every kind and handle
        // registration (and live, through the folded generation). Keyed
        // by edge id, not by index: the edges list and the routed
        // generation are separate memo reads in this effect, so an
        // index could pair this edge with a neighbour's route across a
        // transient skew between the two generations.
        let routed_edge = routed
            .iter()
            .flatten()
            .find(|candidate| candidate.id == edge.id);

        if let Some(routed_edge) = routed_edge {
            let middle = routed_edge.label_anchor();

            anchor.set(Some(Rect {
                x: middle.x,
                y: middle.y,
                width: 0.0,
                height: 0.0,
            }));
            return;
        }

        // Unroutable (no eligible handle anchors an end): keep the
        // former side-midpoint bezier anchor so the toolbar still
        // shows where the painted geometry has no line.
        let (Some(source), Some(target)) = (list.get(&edge.source), list.get(&edge.target)) else {
            anchor.set(None);
            return;
        };

        let (from, to, from_side, to_side) = edge_ends(
            source.rect.side_midpoint(FlowPosition::Right),
            target.rect.side_midpoint(FlowPosition::Left),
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
        props.position,
        props.align,
        props.offset,
        move || labels.get().edge_toolbar,
        props.children.get(),
    )
}

/// Places a toolbar's content next to the anchor its signal reports.
///
/// The bar is built inside a `dynamic`, so a runtime position or align
/// change rebuilds it on the new side; the offset is read by the bar's
/// own bindings, so an offset change alone never rebuilds the content.
/// `Children` is a copyable placement marker, so each rebuild places the
/// same children into the fresh surface.
fn toolbar_layer(
    scope: &NshFlowViewScope,
    anchor: Signal<Option<Rect>>,
    position: Prop<ToolbarPosition>,
    align: Prop<ToolbarAlign>,
    offset: Prop<f64>,
    label: impl Fn() -> String + 'static,
    children: Children,
) -> AnyElement {
    let label: Rc<dyn Fn() -> String> = Rc::new(label);
    let pan_x = scope.pan_x.add(&scope.gesture_offset_x);
    let pan_y = scope.pan_y.add(&scope.gesture_offset_y);
    let zoom = scope.zoom_display;

    let left = move || anchor.get().map_or(0.0, |anchor| anchor.x);
    let top = move || anchor.get().map_or(0.0, |anchor| anchor.y);
    let width = move || anchor.get().map_or(1.0, |anchor| anchor.width.max(1.0));
    let height = move || anchor.get().map_or(1.0, |anchor| anchor.height.max(1.0));

    // Zero-size, so the layer itself covers nothing; the holder below is the
    // only part with a hit area.
    view()
        .absolute()
        .left(nsh_core::element::px(0.0))
        .top(nsh_core::element::px(0.0))
        .origin_top_left()
        .bind_translate_x(&pan_x)
        .bind_translate_y(&pan_y)
        .bind_scale(&zoom)
        .pointer_events(PointerEvents::BoxNone)
        .child(
            view()
                .absolute()
                .left(move || nsh_core::element::px(px(left())))
                .top(move || nsh_core::element::px(px(top())))
                .w(move || nsh_core::element::px(px(width())))
                .h(move || nsh_core::element::px(px(height())))
                .pointer_events(PointerEvents::BoxNone)
                .style_when(move || anchor.get().is_none(), Styled::hidden)
                .child(dynamic(move || {
                    let label = Rc::clone(&label);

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
                        .label(move || label())
                        .child(children);

                    let bar_width =
                        move || anchor.get().map_or(1.0, |anchor| anchor.width.max(1.0));
                    let bar_height =
                        move || anchor.get().map_or(1.0, |anchor| anchor.height.max(1.0));

                    let bar = match position.get() {
                        ToolbarPosition::Top => view()
                            .absolute()
                            .left(nsh_core::element::px(0.0))
                            .bottom(move || {
                                nsh_core::element::px(px(
                                    bar_height() + sanitize_offset(offset.get())
                                ))
                            })
                            .w(move || nsh_core::element::px(px(bar_width())))
                            .flex_row(),
                        ToolbarPosition::Bottom => view()
                            .absolute()
                            .left(nsh_core::element::px(0.0))
                            .top(move || {
                                nsh_core::element::px(px(
                                    bar_height() + sanitize_offset(offset.get())
                                ))
                            })
                            .w(move || nsh_core::element::px(px(bar_width())))
                            .flex_row(),
                        ToolbarPosition::Left => view()
                            .absolute()
                            .top(nsh_core::element::px(0.0))
                            .right(move || {
                                nsh_core::element::px(px(
                                    bar_width() + sanitize_offset(offset.get())
                                ))
                            })
                            .h(move || nsh_core::element::px(px(bar_height())))
                            .flex_col(),
                        ToolbarPosition::Right => view()
                            .absolute()
                            .top(nsh_core::element::px(0.0))
                            .left(move || {
                                nsh_core::element::px(px(
                                    bar_width() + sanitize_offset(offset.get())
                                ))
                            })
                            .h(move || nsh_core::element::px(px(bar_height())))
                            .flex_col(),
                    };

                    // The bar spans the anchor for alignment but only the
                    // surface takes presses; the anchor box is the node
                    // itself, whose presses must go through.
                    let bar = bar.pointer_events(PointerEvents::BoxNone);

                    let bar = match align.get() {
                        Align::Start => bar.justify_start(),
                        Align::Center => bar.justify_center(),
                        Align::End => bar.justify_end(),
                    };

                    bar.child(surface).into_element()
                })),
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
/// named node, or the sole selected node.
///
/// The placed generation is the folded live one, so the toolbar follows
/// a carried node before the drag commits with no offset arithmetic.
fn toolbar_bounds(
    placed: &PlacedNodes,
    selection: &std::collections::BTreeSet<String>,
    node: Option<&str>,
    group: Option<&[String]>,
) -> Option<Rect> {
    if let Some(ids) = group {
        return union_bounds(placed, ids);
    }

    // Selection-follow mode needs one anchor: a marquee multi-selection has
    // no single node to hang the toolbar on. An explicit `node` still anchors
    // whatever else is selected.
    if node.is_none() && selection.len() != 1 {
        return None;
    }

    let node = anchored_node(placed.payloads(), selection, node)?;
    let bounds = placed.box_of(&node.id)?;

    Some(bounds)
}

/// The union of the placed boxes of `ids`, skipping hidden nodes.
fn union_bounds(placed: &PlacedNodes, ids: &[String]) -> Option<Rect> {
    let mut union: Option<Rect> = None;

    for id in ids {
        let Some(entry) = placed.get(id).filter(|entry| !entry.payload.hidden) else {
            continue;
        };
        let bounds = entry.rect;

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

/// The node an anchor resolves to: the named one, else the first selected.
///
/// Selection-follow mode never reaches the fallback with a non-singleton
/// selection: [`toolbar_bounds`] hides the toolbar unless exactly one node
/// is selected.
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

    panel_slot_live(props.position).child(attribution_mark(caption))
}

/// The default attribution [`NshFlowView`](crate::NshFlowView) shows unless turned
/// off. Its position applies per rebuild through the caller's `dynamic()`
/// wrapper.
pub(crate) fn default_attribution(position: PanelPosition) -> View {
    panel_slot(position).child(attribution_mark(|| "nsh-flow".to_owned()))
}

/// The attribution mark both entry points show: `muted-foreground` text whose
/// size reads the attribution token over the `text-xs` preset (12 points,
/// kept as the fallback so an unset token is pixel-identical), inside a
/// padded background box that exists only when the theme sets a painting
/// background token. Unset, the box is transparent with no padding: no box,
/// no layout change.
fn attribution_mark(caption: impl Fn() -> String + 'static) -> View {
    let background = move || {
        crate::components::tokens::color_opt(crate::components::tokens::ATTRIBUTION_BACKGROUND)
            .filter(|ink| crate::components::tokens::paints(*ink))
    };

    view()
        .bg(move || background().unwrap_or(AdaptiveColor::TRANSPARENT))
        .px(move || nsh_core::element::px(px(if background().is_some() { 3.0 } else { 0.0 })))
        .py(move || nsh_core::element::px(px(if background().is_some() { 2.0 } else { 0.0 })))
        .pointer_events(PointerEvents::None)
        .child(
            text(caption)
                .text_xs()
                .text_size(move || {
                    nsh_core::element::px(px(crate::components::tokens::number(
                        crate::components::tokens::ATTRIBUTION_TEXT_SIZE,
                        12.0,
                    )))
                })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::NodeRender;
    use std::collections::BTreeSet;

    /// The placed form of parentless payloads: their painted boxes are the
    /// absolute boxes, so the helper stamps them without the resolver.
    fn placed_of(nodes: Vec<NodeRender>) -> PlacedNodes {
        let boxes: Vec<Rect> = nodes.iter().map(crate::bridge::node_bounds).collect();

        PlacedNodes::new(std::rc::Rc::new(nodes), boxes)
    }

    #[test]
    fn edge_text_defaults_show_its_background() {
        const { assert!(DEFAULT_EDGE_TEXT_SHOW_BG, "the label box shows by default") };
        assert_eq!(DEFAULT_EDGE_TEXT_BG_PADDING, 4.0);
        assert_eq!(DEFAULT_EDGE_TEXT_BG_RADIUS, 2.0);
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
        let placed = placed_of(vec![
            NodeRender::new("a", 10.0, 20.0, "A"),
            NodeRender::new("b", 300.0, 100.0, "B"),
            NodeRender::new("c", 200.0, 80.0, "C"),
        ]);
        let ids = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];

        assert_eq!(
            toolbar_bounds(&placed, &BTreeSet::new(), Some("a"), Some(&ids)),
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
        let placed = placed_of(vec![NodeRender::new("a", 10.0, 20.0, "A"), hidden]);
        let ids = vec!["a".to_owned(), "b".to_owned()];

        let bounds = toolbar_bounds(&placed, &BTreeSet::new(), None, Some(&ids))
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
        let placed = placed_of(vec![NodeRender::new("a", 10.0, 20.0, "A")]);

        assert_eq!(
            toolbar_bounds(&placed, &BTreeSet::new(), Some("a"), Some(&[])),
            None,
            "an explicit empty list anchors to nothing, even over a named node",
        );
        assert_eq!(
            toolbar_bounds(
                &placed,
                &BTreeSet::new(),
                None,
                Some(&["missing".to_owned()]),
            ),
            None,
        );
    }

    #[test]
    fn the_single_node_form_still_follows_the_named_node_or_selection() {
        let placed = placed_of(vec![
            NodeRender::new("a", 10.0, 20.0, "A"),
            NodeRender::new("b", 300.0, 100.0, "B"),
        ]);
        let selection = BTreeSet::from(["b".to_owned()]);

        let named = toolbar_bounds(&placed, &selection, Some("a"), None).expect("a is placed");
        assert_eq!((named.x, named.y), (10.0, 20.0));

        let selected = toolbar_bounds(&placed, &selection, None, None).expect("b is selected");
        assert_eq!((selected.x, selected.y), (300.0, 100.0));
    }

    #[test]
    fn a_multi_selection_anchors_no_toolbar() {
        let placed = placed_of(vec![
            NodeRender::new("a", 10.0, 20.0, "A"),
            NodeRender::new("b", 300.0, 100.0, "B"),
        ]);
        let both = BTreeSet::from(["a".to_owned(), "b".to_owned()]);

        assert_eq!(
            toolbar_bounds(&placed, &both, None, None),
            None,
            "selection-follow mode needs exactly one selected node",
        );
        assert_eq!(
            toolbar_bounds(&placed, &BTreeSet::new(), None, None),
            None,
            "an empty selection anchors nothing",
        );

        let single = BTreeSet::from(["b".to_owned()]);
        let bounds = toolbar_bounds(&placed, &single, None, None).expect("b is placed");
        assert_eq!(
            (bounds.x, bounds.y),
            (300.0, 100.0),
            "a single selection still anchors its node's box",
        );

        let unplaced = BTreeSet::from(["missing".to_owned()]);
        assert_eq!(
            toolbar_bounds(&placed, &unplaced, None, None),
            None,
            "a sole selection with no placed box anchors nothing",
        );

        let named = toolbar_bounds(&placed, &both, Some("a"), None).expect("a is named");
        assert_eq!(
            (named.x, named.y),
            (10.0, 20.0),
            "an explicit node anchors through a multi-selection",
        );

        let ids = vec!["a".to_owned(), "b".to_owned()];
        let group = toolbar_bounds(&placed, &both, None, Some(&ids)).expect("the group has boxes");
        assert_eq!(
            (group.x, group.y, group.width, group.height),
            (10.0, 20.0, 440.0, 136.0),
            "the group union is unchanged",
        );
    }

    #[test]
    fn a_live_drag_shifts_the_toolbar_anchor() {
        use crate::components::flow_view::NodeBoxCommit;
        use crate::components::flow_view::placement::fold_live_boxes;

        let placed = placed_of(vec![
            NodeRender::new("a", 10.0, 20.0, "A"),
            NodeRender::new("b", 300.0, 100.0, "B"),
        ]);
        let selection = BTreeSet::from(["a".to_owned()]);
        let folded = fold_live_boxes(
            &placed,
            &BTreeSet::from(["a".to_owned()]),
            &[NodeBoxCommit {
                id: "a".to_owned(),
                x: 50.0,
                y: 35.0,
                width: None,
                height: None,
            }],
        );

        let bounds = toolbar_bounds(&folded, &selection, None, None).expect("a is placed");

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
