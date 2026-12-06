//! `MiniMap`: a small picture of the graph with the viewport rectangle.

use nsh_base::theme;
use nsh_core::element::{Painter, Points};
use nsh_core::prelude::*;

use crate::bridge::{PanelPosition, node_bounds};
use crate::components::flow_view::{FlowViewScope, visible_flow_rect};
use crate::core::viewport::{FlowPoint, FlowRect, FlowViewport, ZoomRange};

/// The props of [`MiniMap`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct MiniMapProps {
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
}

/// The default picture width.
const DEFAULT_WIDTH: f64 = 180.0;

/// The default picture height.
const DEFAULT_HEIGHT: f64 = 120.0;

/// The default flow-space margin around the graph.
const DEFAULT_PADDING: f64 = 24.0;

/// How opaque the mask outside the viewport rectangle is.
const MASK_OPACITY: f32 = 0.6;

/// The picture's scale from flow points to picture points.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Projection {
    /// Picture points per flow point.
    scale: f64,

    /// The picture point the flow origin maps to.
    offset: FlowPoint,
}

impl Projection {
    /// The projection that fits `bounds` into a `width` × `height` picture.
    fn fit(bounds: FlowRect, width: f64, height: f64) -> Option<Self> {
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

        Some(Self {
            scale,
            offset: FlowPoint {
                x: (width - bounds.width * scale) / 2.0 - bounds.x * scale,
                y: (height - bounds.height * scale) / 2.0 - bounds.y * scale,
            },
        })
    }

    /// The picture point for `flow`.
    fn to_picture(self, flow: FlowPoint) -> FlowPoint {
        FlowPoint {
            x: flow.x * self.scale + self.offset.x,
            y: flow.y * self.scale + self.offset.y,
        }
    }

    /// The flow point under a picture point.
    fn to_flow(self, picture: FlowPoint) -> FlowPoint {
        if self.scale <= 0.0 {
            return FlowPoint::default();
        }

        FlowPoint {
            x: (picture.x - self.offset.x) / self.scale,
            y: (picture.y - self.offset.y) / self.scale,
        }
    }
}

/// The union of every node's box, with `padding` flow points of margin.
fn graph_bounds(scope: &FlowViewScope, padding: f64) -> Option<FlowRect> {
    let nodes = scope.nodes.get_untracked();
    let mut bounds: Option<FlowRect> = None;

    for node in &nodes {
        let node_box = node_bounds(node);
        bounds = Some(match bounds {
            None => node_box,
            Some(bounds) => {
                let left = bounds.x.min(node_box.x);
                let top = bounds.y.min(node_box.y);
                let right = (bounds.x + bounds.width).max(node_box.x + node_box.width);
                let bottom = (bounds.y + bounds.height).max(node_box.y + node_box.height);

                FlowRect {
                    x: left,
                    y: top,
                    width: right - left,
                    height: bottom - top,
                }
            }
        });
    }

    bounds.map(|bounds| FlowRect {
        x: bounds.x - padding,
        y: bounds.y - padding,
        width: bounds.width + padding * 2.0,
        height: bounds.height + padding * 2.0,
    })
}

/// A small picture of the graph with a viewport rectangle.
///
/// A child of [`FlowView`](crate::FlowView): a press centers the canvas on
/// the pressed flow point, a drag commits the same at release, and the wheel
/// zooms the canvas when `zoomable`.
#[component]
pub fn MiniMap(props: MiniMapProps) -> impl IntoElement {
    let Some(scope) = use_context::<FlowViewScope>() else {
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

    let paint_scope = scope.clone();
    let picture = canvas(move || {
        let Some(bounds) = graph_bounds(&paint_scope, padding) else {
            return Painter::new();
        };
        let Some(projection) = Projection::fit(bounds, width, height) else {
            return Painter::new();
        };

        let (background, node_color, viewport_color, mask) = if dark() {
            (
                theme().popover.dark,
                theme().muted_foreground.dark,
                theme().primary.dark,
                theme().background.dark,
            )
        } else {
            (
                theme().popover.light,
                theme().muted_foreground.light,
                theme().primary.light,
                theme().background.light,
            )
        };

        let mut painter = Painter::new()
            .fill_color(background)
            .begin_path()
            .rect(bounds_of(0.0, 0.0, width, height))
            .fill();

        for node in paint_scope.nodes.get_untracked() {
            let node_box = node_bounds(&node);
            let top_left = projection.to_picture(FlowPoint {
                x: node_box.x,
                y: node_box.y,
            });

            painter = painter
                .fill_color(node_color.opacity(0.55))
                .begin_path()
                .rect(bounds_of(
                    top_left.x,
                    top_left.y,
                    node_box.width * projection.scale,
                    node_box.height * projection.scale,
                ))
                .fill();
        }

        let viewport = paint_scope.viewport.get_untracked();
        let (canvas_width, canvas_height) = paint_scope.size.get_untracked();
        let visible = visible_flow_rect(viewport, (canvas_width, canvas_height));
        let top_left = projection.to_picture(FlowPoint {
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
            .line_width(1.5)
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
    .inset_0();

    let press_scope = scope.clone();
    let drag_scope = scope.clone();
    let drag_start = stored(FlowPoint::default());
    let press_area = view()
        .absolute()
        .inset_0()
        .test_id("minimap-press")
        .on_press_down(move |event: &PressEvent| {
            // A press's position is in this view, so the drag's end is the
            // press plus the gesture's translation, with no measurement.
            drag_start.replace(FlowPoint {
                x: f64::from(event.position.x.0),
                y: f64::from(event.position.y.0),
            });
        })
        .on_press(move |event: &PressEvent| {
            if !pannable.get_untracked() {
                return;
            }

            let picture_point = FlowPoint {
                x: f64::from(event.position.x.0),
                y: f64::from(event.position.y.0),
            };
            let Some(fit) = fit_picture(&press_scope, width, height, padding) else {
                return;
            };

            center_on(&press_scope, fit.to_flow(picture_point));
        })
        .on_pan_end(move |event: &PanEvent| {
            if !pannable.get_untracked() {
                return;
            }

            let start = drag_start.with(|start| *start);
            let picture_point = FlowPoint {
                x: start.x + f64::from(event.value_x.unwrap_or(0.0)),
                y: start.y + f64::from(event.value_y.unwrap_or(0.0)),
            };

            let Some(fit) = fit_picture(&drag_scope, width, height, padding) else {
                return;
            };

            center_on(&drag_scope, fit.to_flow(picture_point));
        });

    let wheel_scope = scope;
    let zoom_area = view()
        .absolute()
        .inset_0()
        .on_wheel(move |event: &WheelEvent| {
            if !zoomable.get_untracked() {
                return;
            }

            let current = wheel_scope.viewport.get_untracked();
            let (canvas_width, canvas_height) = wheel_scope.size.get_untracked();
            if canvas_width <= 0.0 || canvas_height <= 0.0 {
                return;
            }

            let limits =
                ZoomRange::try_new(wheel_scope.min_zoom, wheel_scope.max_zoom).unwrap_or_default();
            let (_, delta_y) = event.delta.xy();
            let factor = 2.0_f64.powf(-f64::from(delta_y) * 0.002);
            let next = current.zoomed_around(
                FlowPoint {
                    x: canvas_width / 2.0,
                    y: canvas_height / 2.0,
                },
                current.zoom * factor,
                &limits,
            );

            (wheel_scope.set_viewport)(next);
        });

    let (vertical, horizontal) = match position {
        PanelPosition::TopLeft => (Align::Start, Align::Start),
        PanelPosition::TopCenter => (Align::Start, Align::Center),
        PanelPosition::TopRight => (Align::Start, Align::End),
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
            .label(move || labels.get().minimap)
            .child(picture)
            .child(zoom_area)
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

/// The picture's current fit, when the graph has bounds.
fn fit_picture(scope: &FlowViewScope, width: f64, height: f64, padding: f64) -> Option<Projection> {
    Projection::fit(graph_bounds(scope, padding)?, width, height)
}

/// Centers the canvas on `flow`, keeping its zoom.
fn center_on(scope: &FlowViewScope, flow: FlowPoint) {
    let current = scope.viewport.get_untracked();
    let (canvas_width, canvas_height) = scope.size.get_untracked();
    if canvas_width <= 0.0 || canvas_height <= 0.0 {
        return;
    }

    let limits = ZoomRange::try_new(scope.min_zoom, scope.max_zoom).unwrap_or_default();
    let next = FlowViewport::centered_on(flow, current.zoom, canvas_width, canvas_height, &limits);

    (scope.set_viewport)(next);
}

/// A rectangle in picture points.
fn bounds_of(x: f64, y: f64, width: f64, height: f64) -> Bounds<Points> {
    Bounds {
        origin: Point::new(points(x), points(y)),
        size: Size::new(points(width.max(0.0)), points(height.max(0.0))),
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
