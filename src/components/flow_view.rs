//! `FlowView`: one canvas component used from TSX and Rust.
//!
//! Two layers share the same animated pan and zoom values: a canvas paints
//! the edges, and a view layer holds the nodes and their handles. Because
//! both read the same values, an edge stays on its handles at any zoom or
//! translation with no JavaScript per frame.
//!
//! Input follows the reference implementation: dragging pans natively
//! (`pan_values`), a wheel zooms around the pointer, and a pinch zooms around
//! the pointer before it settles around the viewport center.

use nsh_base::theme;
use nsh_core::prelude::*;

use crate::bridge::{FlowEdgeRender, FlowNodeRender, Viewport, node_bounds};
use crate::core::edges::{DEFAULT_CURVATURE, EdgeEndpoint, FlowPosition, bezier_path};
use crate::core::graph::get_bounds_of_rects;
use crate::core::viewport::{
    DEFAULT_FIT_PADDING, DEFAULT_MAX_ZOOM, DEFAULT_MIN_ZOOM, FlowPoint, FlowRect, FlowViewport,
    ZoomRange, get_viewport_for_bounds,
};

/// Diameter of a handle dot in flow points, matching the edge endpoint it
/// carries.
const HANDLE_SIZE: f64 = 6.0;

/// The props of [`FlowView`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct FlowViewProps {
    /// The nodes to draw; empty when left out.
    #[prop(default)]
    pub nodes: Prop<Vec<FlowNodeRender>>,

    /// The edges to draw between node ids; empty when left out.
    #[prop(default)]
    pub edges: Prop<Vec<FlowEdgeRender>>,

    /// The viewport to show. Changing it moves both layers; gestures report
    /// their result through `onViewportChange`.
    pub viewport: Prop<Option<Viewport>>,

    /// Smallest zoom a gesture may reach. Read once at mount; an invalid
    /// range (min above max, non-finite) falls back to the default 0.5–2.
    pub min_zoom: Prop<Option<f64>>,

    /// Largest zoom a gesture may reach. Read once at mount; an invalid
    /// range falls back to the default 0.5–2.
    pub max_zoom: Prop<Option<f64>>,

    /// Fits the nodes into the view once, on the first layout with content.
    #[prop(default)]
    pub fit_view: Prop<bool>,

    /// Content the app draws for each node. Without it the fallback box
    /// shows the node's label.
    pub render_node: Prop<Option<Renderer<FlowNodeRender>>>,

    /// The app's overlay content (controls, a minimap, a panel) above the
    /// canvas.
    pub children: Prop<Children>,
}

/// The events of [`FlowView`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Event)]
pub enum FlowViewEvent {
    /// The viewport changed because of a pan, a wheel, a pinch, or the
    /// initial fit.
    #[args(viewport)]
    ViewportChange(Viewport),
}

/// A flow canvas of nodes and edges with a pannable, zoomable viewport.
///
/// The component owns no graph state of its own: it draws the `nodes` and
/// `edges` it is given and asks for viewport changes with
/// [`FlowViewEvent::ViewportChange`]. Two layers share the same animated
/// translation and zoom, so the painted edges stay attached to the node
/// handles.
#[component]
pub fn FlowView(props: FlowViewProps, cx: Scope<FlowViewEvent>) -> impl IntoElement {
    let limits = ZoomRange::try_new(
        props.min_zoom.get().unwrap_or(DEFAULT_MIN_ZOOM),
        props.max_zoom.get().unwrap_or(DEFAULT_MAX_ZOOM),
    )
    .unwrap_or_default();

    let initial = props
        .viewport
        .get()
        .map_or_else(FlowViewport::default, |viewport| {
            clamp_viewport(FlowViewport::from(viewport), &limits)
        });

    let pan_x = animated_value(points(initial.x));
    let pan_y = animated_value(points(initial.y));
    let zoom = animated_value(points(initial.zoom));
    let viewport = signal(initial);
    let pinch_start = signal(initial);
    let size = signal((0.0_f64, 0.0_f64));
    let fitted = stored(false);

    // Writes a viewport into both layers and the internal signal, then tells
    // the app. Pan, wheel, pinch, and the initial fit all go through here.
    let apply = move |next: FlowViewport| {
        let next = clamp_viewport(next, &limits);

        pan_x.set(points(next.x));
        pan_y.set(points(next.y));
        zoom.set(points(next.zoom));
        viewport.set(next);

        cx.emit(FlowViewEvent::ViewportChange(Viewport::from(next)));
    };

    // The `viewport` prop is the app's source of truth. Every change it
    // reports moves the layers without waiting for a gesture.
    effect(move || {
        if let Some(next) = props.viewport.get() {
            let next = clamp_viewport(FlowViewport::from(next), &limits);

            pan_x.set(points(next.x));
            pan_y.set(points(next.y));
            zoom.set(points(next.zoom));
            viewport.set(next);
        }
    });

    // The canvas paints edges in flow coordinates; its transform follows the
    // same animated values as the node layer, so an edge endpoint and its
    // handle never drift apart.
    let paint = move || {
        let nodes = props.nodes.get();
        let stroke = if dark() {
            theme().primary.dark
        } else {
            theme().primary.light
        };

        let mut painter = Painter::new()
            .line_width(2.0)
            .stroke_color(stroke)
            .translate(&pan_x, &pan_y)
            .scale(&zoom, &zoom);

        for edge in props.edges.get() {
            let Some(source) = nodes.iter().find(|node| node.id == edge.source) else {
                continue;
            };
            let Some(target) = nodes.iter().find(|node| node.id == edge.target) else {
                continue;
            };

            let path = bezier_path(
                EdgeEndpoint {
                    point: right_handle(node_bounds(source)),
                    side: FlowPosition::Right,
                },
                EdgeEndpoint {
                    point: left_handle(node_bounds(target)),
                    side: FlowPosition::Left,
                },
                DEFAULT_CURVATURE,
            );

            painter = painter.stroke_svg(&path.path);
        }

        painter
    };

    view()
        .flex_1()
        .relative()
        .bg(move || theme().background)
        .role(AccessibilityRole::Region)
        .label("Flow canvas")
        .test_id("flow")
        .pan_values(Some(&pan_x), Some(&pan_y))
        .pinch_value(&zoom)
        .on_pan_end(move |event: &PanEvent| {
            let current = viewport.get();

            apply(FlowViewport {
                x: event.value_x.map_or(current.x, f64::from),
                y: event.value_y.map_or(current.y, f64::from),
                zoom: current.zoom,
            });
        })
        .on_wheel(move |event: &WheelEvent| {
            let current = viewport.get();
            let delta = event.delta.points(px(16.0));
            let next_zoom = limits.clamp_zoom(wheel_step_zoom(current.zoom, f64::from(delta.y.0)));

            if (next_zoom - current.zoom).abs() < 0.0001 {
                return;
            }

            let anchor = FlowPoint {
                x: f64::from(event.position.x.0),
                y: f64::from(event.position.y.0),
            };
            apply(current.zoomed_around(anchor, next_zoom, &limits));
        })
        // The test harness cannot synthesize pinch or wheel events yet, so
        // the formulas below are pinned by unit tests (`wheel_step_zoom`,
        // `pinch_step_zoom`, `pinch_end_viewport`) against the platform's
        // documented contracts: a pinch delta is the scale change since the
        // last event, `pinch_value` multiplies the value the gesture started
        // from, and a pinch end reports the gesture's scale factor.
        .on_pinch(move |event: &PinchEvent| {
            let current = viewport.get();
            let next_zoom =
                limits.clamp_zoom(pinch_step_zoom(current.zoom, f64::from(event.delta.0)));

            if (next_zoom - current.zoom).abs() < 0.0001 {
                return;
            }

            let anchor = FlowPoint {
                x: f64::from(event.position.x.0),
                y: f64::from(event.position.y.0),
            };
            apply(current.zoomed_around(anchor, next_zoom, &limits));
        })
        .on_pinch_start(move |_event: &GestureEvent| {
            pinch_start.set(viewport.get());
        })
        .on_pinch_end(move |event: &GestureEvent| {
            apply(pinch_end_viewport(
                pinch_start.get(),
                f64::from(event.value),
                size.get(),
                &limits,
            ));
        })
        .child(
            canvas(paint)
                .absolute()
                .inset_0()
                .on_layout(move |bounds: &Bounds<Points>| {
                    let next = (
                        f64::from(bounds.size.width.0),
                        f64::from(bounds.size.height.0),
                    );

                    if size.get_untracked() != next {
                        size.set(next);
                    }

                    if fitted.with(|done| *done) || !props.fit_view.get_untracked() {
                        return;
                    }

                    let nodes = props.nodes.get_untracked();
                    let Some(bounds) = render_bounds(&nodes) else {
                        return;
                    };
                    let Some(fitted_viewport) = get_viewport_for_bounds(
                        bounds,
                        next.0,
                        next.1,
                        &limits,
                        DEFAULT_FIT_PADDING,
                    ) else {
                        return;
                    };

                    fitted.with(|done| *done = true);
                    apply(fitted_viewport);
                }),
        )
        .child(
            view()
                .absolute()
                .inset_0()
                .origin_top_left()
                .bind_translate_x(&pan_x)
                .bind_translate_y(&pan_y)
                .bind_scale(&zoom)
                .child(dynamic({
                    let nodes = props.nodes;
                    let render_node = props.render_node;

                    move || {
                        let renderer = render_node.get();
                        let mut items: Vec<AnyElement> = Vec::new();

                        for node in nodes.get() {
                            let bounds = node_bounds(&node);
                            let selected = node.selected;
                            let label = format!("node {}", node.id);

                            let content = match renderer.as_ref() {
                                Some(renderer) => {
                                    renderer.render(node.id.clone(), node).into_element()
                                }
                                None => text(node.label)
                                    .text_sm()
                                    .text_color(move || theme().card_foreground)
                                    .into_element(),
                            };

                            let mut inner = view().absolute().inset_0().p_2();
                            if renderer.is_none() {
                                inner = inner.items_center().justify_center();
                            }

                            items.push(
                                view()
                                    .absolute()
                                    .translate_x(px(points(bounds.x)))
                                    .translate_y(px(points(bounds.y)))
                                    .w(px(points(bounds.width)))
                                    .h(px(points(bounds.height)))
                                    .rounded(move || theme().radius)
                                    .border_1()
                                    .border_color(move || {
                                        if selected {
                                            theme().ring
                                        } else {
                                            theme().border
                                        }
                                    })
                                    .bg(move || theme().card)
                                    .role(AccessibilityRole::Group)
                                    .label(label)
                                    .accessibility_state(AccessibilityState {
                                        selected,
                                        ..AccessibilityState::default()
                                    })
                                    .child(inner.child(content))
                                    .child(handle_dot(
                                        bounds.width - HANDLE_SIZE * 0.5,
                                        bounds.height * 0.5 - HANDLE_SIZE * 0.5,
                                    ))
                                    .child(handle_dot(
                                        -HANDLE_SIZE * 0.5,
                                        bounds.height * 0.5 - HANDLE_SIZE * 0.5,
                                    ))
                                    .into_element(),
                            );
                        }

                        view().children(items)
                    }
                })),
        )
        .child(props.children)
}

/// Clamps a viewport's zoom to `limits`, leaving its translation alone.
fn clamp_viewport(viewport: FlowViewport, limits: &ZoomRange) -> FlowViewport {
    FlowViewport {
        zoom: limits.clamp_zoom(viewport.zoom),
        ..viewport
    }
}

/// Zoom after one wheel step: every point of wheel delta scales by a fixed
/// factor, so a standard notch is a small multiplicative zoom.
fn wheel_step_zoom(current: f64, delta_y: f64) -> f64 {
    current * (-delta_y * 0.002).exp()
}

/// Zoom after one pinch step: the reported delta is the scale change since
/// the last event, added onto the running factor.
fn pinch_step_zoom(current: f64, delta: f64) -> f64 {
    current * (1.0 + delta)
}

/// The viewport a settled pinch leaves: the starting zoom times the
/// gesture's scale factor, zoomed around the view's center.
fn pinch_end_viewport(
    start: FlowViewport,
    scale: f64,
    size: (f64, f64),
    limits: &ZoomRange,
) -> FlowViewport {
    let center = FlowPoint {
        x: size.0 * 0.5,
        y: size.1 * 0.5,
    };

    start.zoomed_around(center, start.zoom * scale, limits)
}

/// The flow-space bounds of every render node, unioned.
fn render_bounds(nodes: &[FlowNodeRender]) -> Option<FlowRect> {
    nodes.iter().map(node_bounds).reduce(get_bounds_of_rects)
}

/// The point an edge leaves a node: its right edge, centered vertically.
fn right_handle(bounds: FlowRect) -> FlowPoint {
    FlowPoint {
        x: bounds.x + bounds.width,
        y: bounds.y + bounds.height * 0.5,
    }
}

/// The point an edge reaches a node: its left edge, centered vertically.
fn left_handle(bounds: FlowRect) -> FlowPoint {
    FlowPoint {
        x: bounds.x,
        y: bounds.y + bounds.height * 0.5,
    }
}

/// One handle dot, positioned by its top-left corner in the node's box.
fn handle_dot(left: f64, top: f64) -> impl IntoElement {
    view()
        .absolute()
        .translate_x(px(points(left)))
        .translate_y(px(points(top)))
        .size(px(points(HANDLE_SIZE)))
        .rounded_full()
        .bg(move || theme().primary)
}

/// The renderer's transforms are `f32`; viewport values in their range draw
/// at the precision the canvas can represent.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the renderer transforms are f32; viewport values in that range draw with f32 precision"
)]
fn points(value: f64) -> f32 {
    value as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_bounds_unions_every_node() {
        let nodes = [
            FlowNodeRender::new("a", 0.0, 0.0, "A"),
            FlowNodeRender::new("b", 300.0, 200.0, "B"),
        ];

        assert_eq!(
            render_bounds(&nodes),
            Some(FlowRect {
                x: 0.0,
                y: 0.0,
                width: 450.0,
                height: 256.0,
            }),
            "the union must cover both fallback node boxes",
        );
        assert_eq!(
            render_bounds(&[]),
            None,
            "an empty node list has no bounds to fit",
        );
    }

    #[test]
    fn handles_sit_on_the_side_midpoints() {
        let bounds = FlowRect {
            x: 10.0,
            y: 20.0,
            width: 150.0,
            height: 56.0,
        };

        assert_eq!(
            right_handle(bounds),
            FlowPoint { x: 160.0, y: 48.0 },
            "the source handle must be the right edge midpoint",
        );
        assert_eq!(
            left_handle(bounds),
            FlowPoint { x: 10.0, y: 48.0 },
            "the target handle must be the left edge midpoint",
        );
    }

    #[test]
    fn wheel_steps_scale_multiplicatively() {
        let unchanged = wheel_step_zoom(1.5, 0.0);
        assert!(
            (unchanged - 1.5).abs() < 1e-9,
            "a zero wheel delta must not zoom; got {unchanged}"
        );

        let up = wheel_step_zoom(1.0, -16.0);
        assert!(
            (up - (16.0_f64 * 0.002).exp()).abs() < 1e-9,
            "an upward notch must scale by exp(0.032); got {up}"
        );

        let down = wheel_step_zoom(1.0, 16.0);
        assert!(
            (down - (-0.032_f64).exp()).abs() < 1e-9,
            "a downward notch must scale by exp(-0.032); got {down}"
        );
    }

    #[test]
    fn pinch_steps_add_the_delta_to_the_factor() {
        let step = pinch_step_zoom(1.5, 0.1);
        assert!(
            (step - 1.65).abs() < 1e-9,
            "a 0.1 pinch delta must scale 1.5 to 1.65; got {step}"
        );

        let none = pinch_step_zoom(2.0, 0.0);
        assert!(
            (none - 2.0).abs() < 1e-9,
            "a zero pinch delta must not zoom; got {none}"
        );
    }

    #[test]
    fn pinch_end_scales_the_start_around_the_center() {
        let limits = ZoomRange::default();
        let start = FlowViewport {
            x: -10.0,
            y: 8.0,
            zoom: 1.0,
        };
        let size = (800.0, 600.0);

        let settled = pinch_end_viewport(start, 2.0, size, &limits);
        assert_eq!(
            settled,
            FlowViewport {
                x: -420.0,
                y: -284.0,
                zoom: 2.0,
            },
            "a settled pinch must double the start zoom around the view center (400, 300); got {settled:?}",
        );

        let clamped = pinch_end_viewport(start, 10.0, size, &limits);
        assert_eq!(
            clamped.zoom, 2.0,
            "the pinch end must clamp to the zoom limits; got {clamped:?}"
        );
    }
}
