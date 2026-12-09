//! `NshFlowMiniMap`: a small picture of the graph with the viewport rectangle.

use std::rc::Rc;

use nsh_base::theme;
use nsh_core::element::{
    Arg, Callback, Color as Ink, JsHost, JsIn, JsOwned, JsValue, Painter, Points, PropError,
    TsTypes,
};
use nsh_core::platform::Os;
use nsh_core::prelude::*;

use crate::bridge::{EdgeRender, NodeRender, PanelPosition, node_bounds};
use crate::components::flow_view::{
    LiveDrag, NshFlowViewScope, viewport_changed, visible_flow_rect, wheel_zoom_target,
};
use crate::components::tokens;
use crate::core::viewport::{Point, Rect, Viewport, ZoomRange};

/// A node press reported by [`NshFlowMiniMap`].
///
/// A JSX app passes `(node) => void`; Rust hosts build
/// [`MiniMapNodePress::native`].
#[derive(Clone)]
pub struct MiniMapNodePress(Rc<MiniMapNodePressInner>);

/// What a [`MiniMapNodePress`] keeps.
pub(crate) enum MiniMapNodePressInner {
    /// The app's JS function, posted in order with the other posts.
    Js(Callback<NodeRender>),

    /// A Rust host's closure, called on the spot.
    Native(Rc<dyn Fn(&NodeRender)>),
}

impl MiniMapNodePress {
    /// A Rust handler, called with the pressed node.
    pub fn native(handler: impl Fn(&NodeRender) + 'static) -> Self {
        Self(Rc::new(MiniMapNodePressInner::Native(Rc::new(handler))))
    }

    /// The handler's callable form.
    pub(crate) fn inner(&self) -> &MiniMapNodePressInner {
        &self.0
    }
}

/// The same handler instance.
impl PartialEq for MiniMapNodePress {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for MiniMapNodePress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("MiniMapNodePress").finish()
    }
}

/// TS: a `(node: NodeRender) => void` handler.
impl JsValue for MiniMapNodePress {
    fn ts_type(types: &mut TsTypes) -> String {
        <Callback<NodeRender> as Arg>::ts_type(types)
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        <Callback<NodeRender> as Arg>::from_js(value)
            .map(|callback| Self(Rc::new(MiniMapNodePressInner::Js(callback))))
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        // A prop callback has no form back in JS: props cross in only.
        Ok(JsOwned::new(host, host.null()))
    }
}

/// The props of [`NshFlowMiniMap`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct NshFlowMiniMapProps {
    /// The picture's width in points (default: 180).
    pub width: Prop<Option<f64>>,

    /// The picture's height in points (default: 120).
    pub height: Prop<Option<f64>>,

    /// Where the picture sits over the canvas (default: bottom-right).
    #[prop(default = PanelPosition::BottomRight)]
    pub position: Prop<PanelPosition>,

    /// Whether a press or drag in the picture moves the viewport (default:
    /// true).
    #[prop(default = true)]
    pub pannable: Prop<bool>,

    /// Whether the wheel over the picture zooms the canvas (default: false).
    #[prop(default)]
    pub zoomable: Prop<bool>,

    /// Flow points of margin around the graph in the picture (default: 24).
    pub padding: Prop<Option<f64>>,

    /// The accessible name of the picture; the canvas's minimap label when
    /// unset.
    pub aria_label: Prop<Option<String>>,

    /// A node's fill, as a CSS color; the `muted-foreground` role when unset.
    pub node_color: Prop<Option<String>>,

    /// A node's stroke, as a CSS color; none when unset.
    pub node_stroke_color: Prop<Option<String>>,

    /// A node's stroke width in picture points; 1 when a stroke color is set.
    pub node_stroke_width: Prop<Option<f64>>,

    /// The picture's fill, as a CSS color; the `popover` role when unset.
    pub bg_color: Prop<Option<String>>,

    /// The mask outside the viewport rectangle, as a CSS color; the
    /// `background` role when unset.
    pub mask_color: Prop<Option<String>>,

    /// The viewport rectangle's stroke, as a CSS color; the `primary` role
    /// when unset.
    pub mask_stroke_color: Prop<Option<String>>,

    /// The viewport rectangle's stroke width in picture points (default: 1.5).
    pub mask_stroke_width: Prop<Option<f64>>,

    /// Scales the wheel's zoom step (default: 1; positive).
    pub zoom_step: Prop<Option<f64>>,

    /// Whether a drag moves the viewport the opposite way (default: false).
    #[prop(default)]
    pub inverse_pan: Prop<bool>,

    /// Picture points of extra margin around the graph (default: 5; read
    /// once at mount).
    pub offset_scale: Prop<Option<f64>>,

    /// Whether the picture draws a line per edge (default: false).
    #[prop(default)]
    pub show_edges: Prop<bool>,

    /// Called with the node a press in the picture lands on.
    pub on_node_press: Prop<Option<MiniMapNodePress>>,
}

/// The default picture width.
const DEFAULT_WIDTH: f64 = 180.0;

/// The default picture height.
const DEFAULT_HEIGHT: f64 = 120.0;

/// The default flow-space margin around the graph.
const DEFAULT_PADDING: f64 = 24.0;

/// The default picture-point margin around the graph, matching upstream's
/// `offsetScale`.
const DEFAULT_OFFSET_SCALE: f64 = 5.0;

/// How opaque the mask outside the viewport rectangle is.
const MASK_OPACITY: f32 = 0.6;

/// How opaque a node's box is against the picture's background.
const NODE_OPACITY: f32 = 0.55;

/// The picture's scale from flow points to picture points.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Projection {
    /// Picture points per flow point.
    scale: f64,

    /// The picture point the flow origin maps to.
    offset: Point,
}

impl Projection {
    /// The projection that fits `bounds` into a `width` × `height` picture.
    fn fit(bounds: Rect, width: f64, height: f64) -> Option<Self> {
        if !bounds.x.is_finite()
            || !bounds.y.is_finite()
            || !bounds.width.is_finite()
            || !bounds.height.is_finite()
            || bounds.width <= 0.0
            || bounds.height <= 0.0
            || width <= 0.0
            || height <= 0.0
        {
            return None;
        }

        let scale = (width / bounds.width).min(height / bounds.height);
        if !scale.is_finite() || scale <= 0.0 {
            return None;
        }

        let offset = Point {
            x: (width - bounds.width * scale) / 2.0 - bounds.x * scale,
            y: (height - bounds.height * scale) / 2.0 - bounds.y * scale,
        };
        if !offset.x.is_finite() || !offset.y.is_finite() {
            return None;
        }

        Some(Self { scale, offset })
    }

    /// The projection that fits `bounds` into a picture with `offset` points
    /// of margin on every side.
    fn fit_with_offset(bounds: Rect, width: f64, height: f64, offset: f64) -> Option<Self> {
        let offset = if offset.is_finite() && offset > 0.0 {
            offset
        } else {
            0.0
        };

        if offset == 0.0 || offset * 2.0 >= width.min(height) {
            return Self::fit(bounds, width, height);
        }

        let mut projection = Self::fit(bounds, width - offset * 2.0, height - offset * 2.0)?;
        projection.offset.x += offset;
        projection.offset.y += offset;
        Some(projection)
    }

    /// The picture point for `flow`.
    fn to_picture(self, flow: Point) -> Point {
        Point {
            x: flow.x * self.scale + self.offset.x,
            y: flow.y * self.scale + self.offset.y,
        }
    }

    /// The flow point under a picture point.
    fn to_flow(self, picture: Point) -> Point {
        if !self.scale.is_finite() || self.scale <= 0.0 {
            return Point::default();
        }

        Point {
            x: (picture.x - self.offset.x) / self.scale,
            y: (picture.y - self.offset.y) / self.scale,
        }
    }
}

/// A node box the picture can fit and paint: finite, with a positive size.
///
/// The bridge's node boxes come from the app, so a size can be negative or
/// non-finite; such a node is skipped rather than shifting the whole fit or
/// painting a meaningless rectangle.
fn usable_box(node: &crate::bridge::NodeRender) -> Option<Rect> {
    let node_box = node_bounds(node);
    if !node_box.x.is_finite()
        || !node_box.y.is_finite()
        || !node_box.width.is_finite()
        || !node_box.height.is_finite()
        || node_box.width <= 0.0
        || node_box.height <= 0.0
    {
        return None;
    }

    Some(node_box)
}

/// The box a node paints at: its usable box, moved by a live drag when the
/// gesture carries it.
fn live_box(node: &crate::bridge::NodeRender, live: Option<&LiveDrag>) -> Option<Rect> {
    let mut painted = usable_box(node)?;

    if let Some(live) = live
        && live.ids.contains(&node.id)
    {
        painted.x += live.offset.x;
        painted.y += live.offset.y;
    }

    Some(painted)
}

/// The union of every painted node box, with `padding` flow points of margin.
fn graph_bounds_of(
    nodes: &[crate::bridge::NodeRender],
    padding: f64,
    live: Option<&LiveDrag>,
) -> Option<Rect> {
    let mut bounds: Option<Rect> = None;

    for node in nodes {
        let Some(node_box) = live_box(node, live) else {
            continue;
        };
        bounds = Some(match bounds {
            None => node_box,
            Some(bounds) => {
                let left = bounds.x.min(node_box.x);
                let top = bounds.y.min(node_box.y);
                let right = (bounds.x + bounds.width).max(node_box.x + node_box.width);
                let bottom = (bounds.y + bounds.height).max(node_box.y + node_box.height);

                Rect {
                    x: left,
                    y: top,
                    width: right - left,
                    height: bottom - top,
                }
            }
        });
    }

    bounds.map(|bounds| Rect {
        x: bounds.x - padding,
        y: bounds.y - padding,
        width: bounds.width + padding * 2.0,
        height: bounds.height + padding * 2.0,
    })
}

/// A small picture of the graph with a viewport rectangle.
///
/// A child of [`NshFlowView`](crate::NshFlowView): a press centers the canvas on
/// the pressed flow point, a drag commits the same at release, and the wheel
/// zooms the canvas when `zoomable`.
#[component]
pub fn NshFlowMiniMap(props: NshFlowMiniMapProps) -> impl IntoElement {
    let Some(scope) = use_context::<NshFlowViewScope>() else {
        return view().into_element();
    };

    let width = props
        .width
        .get_untracked()
        .filter(|width| width.is_finite() && *width > 0.0)
        .unwrap_or(DEFAULT_WIDTH);
    let height = props
        .height
        .get_untracked()
        .filter(|height| height.is_finite() && *height > 0.0)
        .unwrap_or(DEFAULT_HEIGHT);
    let padding = props
        .padding
        .get_untracked()
        .filter(|padding| padding.is_finite() && *padding >= 0.0)
        .unwrap_or(DEFAULT_PADDING);
    let position = props.position.get_untracked();
    let pannable = props.pannable;
    let zoomable = props.zoomable;
    let labels = scope.labels;
    let node_color = props.node_color;
    let node_stroke_color = props.node_stroke_color;
    let node_stroke_width = props.node_stroke_width;
    let bg_color = props.bg_color;
    let mask_color = props.mask_color;
    let mask_stroke_color = props.mask_stroke_color;
    let mask_stroke_width = props.mask_stroke_width;
    let aria_label = props.aria_label;
    let zoom_step = props.zoom_step;
    let inverse_pan = props.inverse_pan;
    let offset_scale = props
        .offset_scale
        .get_untracked()
        .filter(|offset| offset.is_finite() && *offset >= 0.0)
        .unwrap_or(DEFAULT_OFFSET_SCALE);
    let show_edges = props.show_edges;
    let node_press = props.on_node_press;

    let paint_scope = scope.clone();
    let picture = canvas(move || {
        let node_color = node_color.get();
        let node_stroke_color = node_stroke_color.get();
        let node_stroke_width = node_stroke_width.get();
        let bg_color = bg_color.get();
        let mask_color = mask_color.get();
        let mask_stroke_color = mask_stroke_color.get();
        let mask_stroke_width = mask_stroke_width.get();

        let background = ink_or(bg_color.as_deref(), || color(theme().popover));
        let node_fill = ink_or(node_color.as_deref(), || {
            color(tokens::color(tokens::MINIMAP_NODE, || {
                theme().muted_foreground
            }))
        });
        let node_stroke = node_stroke_color
            .as_deref()
            .and_then(Ink::parse)
            .map(Hsla::from);
        let viewport_color = ink_or(mask_stroke_color.as_deref(), || color(theme().primary));
        let mask = ink_or(mask_color.as_deref(), || {
            color(tokens::color(tokens::MINIMAP_MASK, || theme().background))
        });
        let outline_width = mask_stroke_width
            .filter(|width| width.is_finite() && *width >= 0.0)
            .unwrap_or(1.5);

        let mut painter = Painter::new()
            .fill_color(background)
            .begin_path()
            .rect(bounds_of(0.0, 0.0, width, height))
            .fill();

        // Tracked reads: the picture follows node and viewport commits, and
        // a live drag moves the carried boxes before the commit.
        let nodes = paint_scope.placed.get();
        let live = paint_scope.live_drag.get();
        // A running pan reports its viewport before the commit, so the
        // rectangle follows the drag instead of jumping when it ends.
        let viewport = paint_scope
            .live_viewport
            .get()
            .unwrap_or_else(|| paint_scope.viewport.get());
        let (canvas_width, canvas_height) = paint_scope.size.get();

        let Some(bounds) = graph_bounds_of(&nodes, padding, live.as_ref()) else {
            return painter;
        };
        let Some(projection) = Projection::fit_with_offset(bounds, width, height, offset_scale)
        else {
            return painter;
        };

        if show_edges.get() {
            let edge_ink = node_stroke.unwrap_or(node_fill).opacity(0.35);
            painter = painter.stroke_color(edge_ink).line_width(points(1.0));

            for (from, to) in edge_lines(&nodes, &paint_scope.edges.get(), projection) {
                painter = painter
                    .begin_path()
                    .move_to(points(from.x), points(from.y))
                    .line_to(points(to.x), points(to.y))
                    .stroke();
            }
        }

        for node in &nodes {
            let Some(node_box) = live_box(node, live.as_ref()) else {
                continue;
            };
            let top_left = projection.to_picture(Point {
                x: node_box.x,
                y: node_box.y,
            });

            let width = node_box.width * projection.scale;
            let height = node_box.height * projection.scale;
            let rect = bounds_of(top_left.x, top_left.y, width, height);

            painter = painter
                .fill_color(node_fill.opacity(NODE_OPACITY))
                .begin_path()
                .rect(rect)
                .fill();

            if let Some(stroke) = node_stroke {
                let stroke_width = node_stroke_width
                    .filter(|value| value.is_finite() && *value >= 0.0)
                    .unwrap_or(1.0);

                painter = painter
                    .stroke_color(stroke.opacity(NODE_OPACITY))
                    .line_width(points(stroke_width))
                    .begin_path()
                    .rect(rect)
                    .stroke();
            }
        }

        let visible = visible_flow_rect(viewport, (canvas_width, canvas_height));
        if visible.width <= 0.0
            || visible.height <= 0.0
            || !visible.width.is_finite()
            || !visible.height.is_finite()
            || !visible.x.is_finite()
            || !visible.y.is_finite()
        {
            return painter;
        }

        let top_left = projection.to_picture(Point {
            x: visible.x,
            y: visible.y,
        });
        let viewport_width = visible.width * projection.scale;
        let viewport_height = visible.height * projection.scale;

        // The mask outside the viewport rectangle: four bands around it.
        painter = painter.fill_color(mask.opacity(MASK_OPACITY));
        painter = painter
            .begin_path()
            .rect(bounds_of(0.0, 0.0, width, top_left.y))
            .fill()
            .begin_path()
            .rect(bounds_of(
                0.0,
                top_left.y + viewport_height,
                width,
                height - top_left.y - viewport_height,
            ))
            .fill()
            .begin_path()
            .rect(bounds_of(0.0, top_left.y, top_left.x, viewport_height))
            .fill()
            .begin_path()
            .rect(bounds_of(
                top_left.x + viewport_width,
                top_left.y,
                width - top_left.x - viewport_width,
                viewport_height,
            ))
            .fill();

        painter
            .stroke_color(viewport_color)
            .line_width(points(outline_width))
            .begin_path()
            .rect(bounds_of(
                top_left.x,
                top_left.y,
                viewport_width,
                viewport_height,
            ))
            .stroke()
    })
    .absolute()
    .inset_0()
    .accessibility_elements_hidden(true);

    // The press area is the map's touch target, not a second accessible
    // surface: the labelled `Group` above names the picture, and the canvas
    // itself is the keyboard path to the viewport.
    let press_scope = scope.clone();
    let drag_scope = scope.clone();
    let pan_scope = scope.clone();
    let wheel_scope = scope;
    let drag_start = stored(Point::default());
    // A drag must be claimed here, or the canvas under the map takes it; the
    // values are only the gesture's total translation, never a transform.
    let drag_x = animated_value(0.0);
    let drag_y = animated_value(0.0);
    let press_area = view()
        .absolute()
        .inset_0()
        .pan_values(Some(&drag_x), Some(&drag_y))
        .pan_enabled(move || pannable.get() && pan_scope.input_enabled.get())
        // With neither gesture on, the map is a picture: it must not swallow
        // the presses and wheels the canvas would otherwise take.
        .pointer_events(move || {
            if pannable.get() || zoomable.get() || node_press.get().is_some() {
                PointerEvents::Auto
            } else {
                PointerEvents::None
            }
        })
        .test_id("minimap-press")
        .on_pan_start(move |_event: &PanEvent| {
            // Every drag reports its translation from here.
            drag_x.set(0.0);
            drag_y.set(0.0);
        })
        .on_press_down(move |event: &PressEvent| {
            // A press's position is in this view, so the drag's end is the
            // press plus the gesture's translation, with no measurement.
            drag_start.replace(Point {
                x: f64::from(event.position.x.0),
                y: f64::from(event.position.y.0),
            });
        })
        .on_press(move |event: &PressEvent| {
            if !press_scope.input_enabled.get_untracked() {
                return;
            }

            let picture_point = Point {
                x: f64::from(event.position.x.0),
                y: f64::from(event.position.y.0),
            };
            let Some(fit) = fit_picture(&press_scope, width, height, padding, offset_scale) else {
                return;
            };

            if let Some(handler) = node_press.get_untracked()
                && let Some(node) =
                    node_at_picture(&press_scope.placed.get_untracked(), fit, picture_point)
            {
                match handler.inner() {
                    MiniMapNodePressInner::Native(handler) => handler(&node),
                    MiniMapNodePressInner::Js(callback) => callback.post(node),
                }
            }

            if pannable.get_untracked() {
                center_on(&press_scope, fit.to_flow(picture_point));
            }
        })
        .on_pan_end(move |event: &PanEvent| {
            if event.cancelled {
                return;
            }

            if !pannable.get_untracked() || !drag_scope.input_enabled.get_untracked() {
                return;
            }

            let start = drag_start.with(|start| *start);
            let picture_point = Point {
                x: start.x + f64::from(event.value_x.unwrap_or(0.0)),
                y: start.y + f64::from(event.value_y.unwrap_or(0.0)),
            };

            let Some(fit) = fit_picture(&drag_scope, width, height, padding, offset_scale) else {
                return;
            };

            let start_flow = fit.to_flow(start);
            let end_flow = fit.to_flow(picture_point);
            center_on(
                &drag_scope,
                pan_target(start_flow, end_flow, inverse_pan.get_untracked()),
            );

            // The next drag reports its translation from zero.
            drag_x.set(0.0);
            drag_y.set(0.0);
        })
        .on_wheel(move |event: &WheelEvent| {
            if !zoomable.get_untracked() || !wheel_scope.input_enabled.get_untracked() {
                return;
            }

            let current = wheel_scope.viewport.get_untracked();
            let (canvas_width, canvas_height) = wheel_scope.size.get_untracked();
            if canvas_width <= 0.0
                || canvas_height <= 0.0
                || !current.zoom.is_finite()
                || current.zoom <= 0.0
            {
                return;
            }

            let limits =
                ZoomRange::try_new(wheel_scope.min_zoom, wheel_scope.max_zoom).unwrap_or_default();
            // A Control-wheel is a trackpad pinch on some platforms: the
            // canvas normalizes it the same way, so the map must too.
            let target = wheel_zoom_target(
                current.zoom,
                event.delta,
                event.modifiers.ctrl,
                os() == Os::MacOs,
            );
            let step = zoom_step
                .get_untracked()
                .filter(|step| step.is_finite() && *step > 0.0)
                .unwrap_or(1.0);
            let target = if (step - 1.0).abs() < f64::EPSILON {
                target
            } else {
                current.zoom * (target / current.zoom).powf(step)
            };
            let next = current.zoomed_around(
                Point {
                    x: canvas_width / 2.0,
                    y: canvas_height / 2.0,
                },
                target,
                &limits,
            );

            // A wheel against the limits asks for nothing; it must not
            // restart the animation or report a change.
            if !viewport_changed(current, next) {
                return;
            }

            (wheel_scope.set_viewport)(next);
        });

    let (vertical, horizontal) = match position {
        PanelPosition::TopLeft => (Align::Start, Align::Start),
        PanelPosition::TopCenter => (Align::Start, Align::Center),
        PanelPosition::TopRight => (Align::Start, Align::End),
        PanelPosition::CenterLeft => (Align::Center, Align::Start),
        PanelPosition::CenterRight => (Align::Center, Align::End),
        PanelPosition::BottomLeft => (Align::End, Align::Start),
        PanelPosition::BottomCenter => (Align::End, Align::Center),
        PanelPosition::BottomRight => (Align::End, Align::End),
    };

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

    slot = match horizontal {
        Align::Start => slot.items_start(),
        Align::Center => slot.items_center(),
        Align::End => slot.items_end(),
    };

    slot.child(
        view()
            .w(px(pixels(width)))
            .h(px(pixels(height)))
            .relative()
            .rounded(move || theme().radius)
            .border_1()
            .border_color(move || theme().border)
            .shadow_sm()
            .overflow_hidden()
            .role(AccessibilityRole::Group)
            .label(move || aria_label.get().unwrap_or_else(|| labels.get().minimap))
            .child(picture)
            .child(press_area),
    )
    .into_element()
}

/// The vertical alignment of the picture's slot.
#[derive(Clone, Copy)]
enum Align {
    /// Top/left.
    Start,

    /// Center.
    Center,

    /// Bottom/right.
    End,
}

/// The picture lines one per edge, between the two node centers.
fn edge_lines(
    nodes: &[NodeRender],
    edges: &[EdgeRender],
    projection: Projection,
) -> Vec<(Point, Point)> {
    edges
        .iter()
        .filter_map(|edge| {
            let source = nodes.iter().find(|node| node.id == edge.source)?;
            let target = nodes.iter().find(|node| node.id == edge.target)?;
            let source = usable_box(source)?;
            let target = usable_box(target)?;

            Some((
                projection.to_picture(Point {
                    x: source.x + source.width / 2.0,
                    y: source.y + source.height / 2.0,
                }),
                projection.to_picture(Point {
                    x: target.x + target.width / 2.0,
                    y: target.y + target.height / 2.0,
                }),
            ))
        })
        .collect()
}

/// The node whose painted box holds `picture`, topmost first.
fn node_at_picture(
    nodes: &[NodeRender],
    projection: Projection,
    picture: Point,
) -> Option<NodeRender> {
    nodes.iter().rev().find_map(|node| {
        let node_box = usable_box(node)?;
        let top_left = projection.to_picture(Point {
            x: node_box.x,
            y: node_box.y,
        });
        let width = node_box.width * projection.scale;
        let height = node_box.height * projection.scale;
        let inside = picture.x >= top_left.x
            && picture.x <= top_left.x + width
            && picture.y >= top_left.y
            && picture.y <= top_left.y + height;

        inside.then(|| node.clone())
    })
}

/// The picture's current fit, when the graph has bounds.
///
/// Called from event handlers, so the reads stay untracked; passing the
/// live offset keeps a mid-drag center consistent with the painted picture.
fn fit_picture(
    scope: &NshFlowViewScope,
    width: f64,
    height: f64,
    padding: f64,
    offset_scale: f64,
) -> Option<Projection> {
    let nodes = scope.placed.get_untracked();
    let live = scope.live_drag.get_untracked();

    Projection::fit_with_offset(
        graph_bounds_of(&nodes, padding, live.as_ref())?,
        width,
        height,
        offset_scale,
    )
}

/// The flow point a drag centers on: the release point, or its mirror
/// through the press when the drag is inverted.
fn pan_target(start: Point, end: Point, inverse: bool) -> Point {
    if inverse {
        Point {
            x: start.x * 2.0 - end.x,
            y: start.y * 2.0 - end.y,
        }
    } else {
        end
    }
}

/// Centers the canvas on `flow`, keeping its zoom.
fn center_on(scope: &NshFlowViewScope, flow: Point) {
    if !flow.x.is_finite() || !flow.y.is_finite() {
        return;
    }

    let current = scope.viewport.get_untracked();
    let (canvas_width, canvas_height) = scope.size.get_untracked();
    if !canvas_width.is_finite()
        || !canvas_height.is_finite()
        || canvas_width <= 0.0
        || canvas_height <= 0.0
        || !current.x.is_finite()
        || !current.y.is_finite()
        || !current.zoom.is_finite()
        || current.zoom <= 0.0
    {
        return;
    }

    let limits = ZoomRange::try_new(scope.min_zoom, scope.max_zoom).unwrap_or_default();
    let next = Viewport::centered_on(flow, current.zoom, canvas_width, canvas_height, &limits);
    if !viewport_changed(current, next) {
        return;
    }

    (scope.set_viewport)(next);
}

/// A named color, else the role it falls back to.
fn ink_or(name: Option<&str>, fallback: impl FnOnce() -> Hsla) -> Hsla {
    name.and_then(Ink::parse).map_or_else(fallback, Hsla::from)
}

/// A rectangle in picture points.
fn bounds_of(x: f64, y: f64, width: f64, height: f64) -> Bounds<Points> {
    Bounds {
        origin: nsh_core::Point::new(points(x), points(y)),
        size: nsh_core::Size::new(points(width.max(0.0)), points(height.max(0.0))),
    }
}

/// A length in points, for the style scale.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "view lengths are f32 points"
)]
fn pixels(value: f64) -> f32 {
    value as f32
}

/// The renderer's canvas coordinates are `f32` points.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "canvas coordinates are f32 points"
)]
fn points(value: f64) -> Points {
    Points(value as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::{EdgeRender, NodeRender};

    #[test]
    fn a_named_color_wins_and_an_unreadable_one_falls_back() {
        let fallback = Hsla::default;

        assert_ne!(
            ink_or(Some("red"), fallback),
            fallback(),
            "a named color replaces the role"
        );
        assert_eq!(
            ink_or(Some("not a color"), fallback),
            fallback(),
            "an unreadable name keeps the role"
        );
        assert_eq!(ink_or(None, fallback), fallback(), "no name keeps the role");
    }

    #[test]
    fn an_oversized_offset_falls_back_to_the_uninset_fit() {
        let bounds = Rect {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
        };

        let inset = Projection::fit_with_offset(bounds, 40.0, 30.0, 20.0).expect("a valid fit");
        assert_eq!(
            inset,
            Projection::fit(bounds, 40.0, 30.0).expect("a valid fit"),
        );
    }

    #[test]
    fn an_inverse_drag_mirrors_the_release_through_the_press() {
        let start = Point { x: 20.0, y: 30.0 };
        let end = Point { x: 50.0, y: 70.0 };

        assert_eq!(pan_target(start, end, false), end);
        assert_eq!(
            pan_target(start, end, true),
            Point { x: -10.0, y: -10.0 },
            "the viewport moves opposite the pointer",
        );
    }

    #[test]
    fn a_press_finds_the_node_under_the_picture_point() {
        let nodes = [NodeRender::new("a", 0.0, 0.0, "A")];
        let projection = Projection::fit(
            Rect {
                x: 0.0,
                y: 0.0,
                width: 150.0,
                height: 56.0,
            },
            180.0,
            120.0,
        )
        .expect("a fit");
        let center = projection.to_picture(Point { x: 75.0, y: 28.0 });

        assert_eq!(
            node_at_picture(&nodes, projection, center).map(|node| node.id),
            Some("a".to_owned()),
        );
        assert_eq!(
            node_at_picture(&nodes, projection, Point { x: 0.0, y: 0.0 }),
            None,
            "a point outside the box reports nothing",
        );
    }

    #[test]
    fn the_offset_scale_margins_the_picture() {
        let bounds = Rect {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
        };
        let projection =
            Projection::fit_with_offset(bounds, 180.0, 120.0, 10.0).expect("a valid fit");

        assert!((projection.scale - 100.0 / 100.0).abs() < 1e-9);
        let corner = projection.to_picture(Point { x: 0.0, y: 0.0 });
        assert!((corner.x - 40.0).abs() < 1e-9);
        assert!((corner.y - 10.0).abs() < 1e-9);
    }

    #[test]
    fn a_press_finds_the_topmost_node_under_it() {
        let nodes = [
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 200.0, 0.0, "B"),
        ];
        let projection = Projection::fit_with_offset(
            Rect {
                x: 0.0,
                y: 0.0,
                width: 350.0,
                height: 56.0,
            },
            350.0,
            56.0,
            0.0,
        )
        .expect("a valid fit");

        let on_a = projection.to_picture(Point { x: 75.0, y: 28.0 });
        let on_b = projection.to_picture(Point { x: 275.0, y: 28.0 });

        assert_eq!(
            node_at_picture(&nodes, projection, on_a).map(|node| node.id),
            Some("a".to_owned()),
        );
        assert_eq!(
            node_at_picture(&nodes, projection, on_b).map(|node| node.id),
            Some("b".to_owned()),
        );
        assert_eq!(
            node_at_picture(&nodes, projection, Point { x: -1.0, y: -1.0 }),
            None,
        );
    }

    #[test]
    fn edge_lines_join_node_centers_and_skip_missing_nodes() {
        let nodes = [
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 200.0, 0.0, "B"),
        ];
        let edges = [
            EdgeRender {
                id: "e1".to_owned(),
                source: "a".to_owned(),
                target: "b".to_owned(),
                ..EdgeRender::default()
            },
            EdgeRender {
                id: "e2".to_owned(),
                source: "a".to_owned(),
                target: "missing".to_owned(),
                ..EdgeRender::default()
            },
        ];
        let projection = Projection::fit(
            Rect {
                x: 0.0,
                y: 0.0,
                width: 350.0,
                height: 56.0,
            },
            350.0,
            56.0,
        )
        .expect("a valid fit");

        let lines = edge_lines(&nodes, &edges, projection);
        assert_eq!(lines.len(), 1, "a dangling edge draws nothing");
        assert_eq!(
            lines[0].0,
            projection.to_picture(Point { x: 75.0, y: 28.0 })
        );
        assert_eq!(
            lines[0].1,
            projection.to_picture(Point { x: 275.0, y: 28.0 })
        );
    }

    #[test]
    fn a_live_drag_moves_only_the_carried_boxes() {
        use std::collections::BTreeSet;
        use std::rc::Rc;

        let nodes = [
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 200.0, 0.0, "B"),
        ];
        let live = LiveDrag {
            ids: Rc::new(BTreeSet::from(["a".to_owned()])),
            offset: Point { x: 20.0, y: 10.0 },
        };

        let carried = live_box(&nodes[0], Some(&live)).expect("a has a box");
        assert_eq!((carried.x, carried.y), (20.0, 10.0));
        let untouched = live_box(&nodes[1], Some(&live)).expect("b has a box");
        assert_eq!((untouched.x, untouched.y), (200.0, 0.0));

        let bounds = graph_bounds_of(&nodes, 0.0, Some(&live)).expect("two nodes have bounds");
        assert_eq!(bounds.x, 20.0);
        assert_eq!(bounds.width, 330.0, "the carried box moves the union");

        let committed = graph_bounds_of(&nodes, 0.0, None).expect("two nodes have bounds");
        assert_eq!(committed.x, 0.0);
        assert_eq!(committed.width, 350.0);
    }

    #[test]
    fn the_projection_preserves_aspect_and_centers_each_axis() {
        let bounds = Rect {
            x: 60.0,
            y: 80.0,
            width: 650.0,
            height: 276.0,
        };
        let projection = Projection::fit(bounds, 180.0, 120.0).expect("a valid fit");

        // The width is the tighter axis, so the leftover height is centered.
        assert!((projection.scale - 180.0 / 650.0).abs() < 1e-9);
        let left = projection.to_picture(Point { x: 60.0, y: 80.0 });
        let right = projection.to_picture(Point { x: 710.0, y: 356.0 });
        assert!((left.x - 0.0).abs() < 1e-9);
        assert!((right.x - 180.0).abs() < 1e-9);
        assert!((left.y - (120.0 - 276.0 * projection.scale) / 2.0).abs() < 1e-9);
    }

    #[test]
    fn picture_and_flow_round_trip() {
        let projection = Projection::fit(
            Rect {
                x: -40.0,
                y: 25.0,
                width: 500.0,
                height: 300.0,
            },
            180.0,
            120.0,
        )
        .expect("a valid fit");
        let flow = Point { x: 120.0, y: 90.0 };
        let back = projection.to_flow(projection.to_picture(flow));

        assert!((back.x - flow.x).abs() < 1e-9);
        assert!((back.y - flow.y).abs() < 1e-9);
    }

    #[test]
    fn degenerate_bounds_have_no_projection() {
        for bounds in [
            Rect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 10.0,
            },
            Rect {
                x: f64::NAN,
                y: 0.0,
                width: 10.0,
                height: 10.0,
            },
            Rect {
                x: 0.0,
                y: 0.0,
                width: f64::INFINITY,
                height: 10.0,
            },
        ] {
            assert_eq!(Projection::fit(bounds, 180.0, 120.0), None);
        }

        assert_eq!(Projection::fit(Rect::default(), 0.0, 120.0), None);
    }

    #[test]
    fn the_graph_bounds_union_is_padded_symmetrically() {
        let nodes = [
            NodeRender::new("a", 60.0, 80.0, "A"),
            NodeRender::new("b", 300.0, 200.0, "B"),
        ];
        let bounds = graph_bounds_of(&nodes, 24.0, None).expect("two nodes have bounds");

        assert_eq!(bounds.x, 60.0 - 24.0);
        assert_eq!(bounds.y, 80.0 - 24.0);
        assert_eq!(bounds.width, 240.0 + 150.0 + 48.0);
        assert_eq!(bounds.height, 120.0 + 56.0 + 48.0);
    }

    #[test]
    fn an_empty_graph_has_no_bounds() {
        assert_eq!(graph_bounds_of(&[], 24.0, None), None);
    }

    #[test]
    fn a_node_box_with_no_usable_size_is_skipped() {
        let good = NodeRender::new("a", 60.0, 80.0, "A");
        let negative = NodeRender {
            width: Some(-50.0),
            ..NodeRender::new("b", 400.0, 80.0, "B")
        };
        let nan = NodeRender {
            x: f64::NAN,
            ..NodeRender::new("c", 0.0, 80.0, "C")
        };

        let zero = NodeRender {
            height: Some(0.0),
            ..NodeRender::new("d", 0.0, 0.0, "D")
        };
        let infinite = NodeRender {
            height: Some(f64::INFINITY),
            ..NodeRender::new("e", 0.0, 0.0, "E")
        };
        let far = NodeRender {
            y: f64::INFINITY,
            ..NodeRender::new("f", 0.0, 0.0, "F")
        };

        assert_eq!(usable_box(&good), Some(node_bounds(&good)));
        assert_eq!(usable_box(&negative), None);
        assert_eq!(usable_box(&nan), None);
        assert_eq!(usable_box(&zero), None);
        assert_eq!(usable_box(&infinite), None);
        assert_eq!(usable_box(&far), None);

        let bounds = graph_bounds_of(&[good, negative, nan], 24.0, None)
            .expect("one usable node has bounds");
        assert_eq!(bounds.x, 60.0 - 24.0);
        assert_eq!(bounds.width, 150.0 + 48.0);
    }

    #[test]
    fn a_fit_whose_scale_overflows_has_no_projection() {
        let bounds = Rect {
            x: 0.0,
            y: 0.0,
            width: 1.0e-320,
            height: 1.0e-320,
        };

        assert_eq!(
            Projection::fit(bounds, 180.0, 120.0),
            None,
            "a subnormal bound width overflows the scale and must not project",
        );
    }
}
