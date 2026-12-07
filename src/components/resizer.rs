//! `NshFlowNodeResizer` and `NshFlowNodeResizeControl`: handles and lines that resize a
//! node.
//!
//! Both are children of [`NshFlowView`](crate::NshFlowView). They register their
//! controls with the canvas instead of drawing them, so the canvas can place
//! them in the same pan-and-zoom layer as the nodes. Each control claims its
//! own native pan and follows the pointer; the node's box is committed once,
//! when the gesture ends, because the platform reports a pan's start and end
//! and no frames in between.

use std::collections::BTreeSet;
use std::rc::Rc;

use nsh_base::theme;
use nsh_core::element::{Color, EdgeInsets};
use nsh_core::prelude::*;

use crate::bridge::{
    NodeRender, ResizeControlVariant, ResizeDirection, ResizeHandler, ResizeParams, ResizePosition,
    ShouldResize, node_bounds,
};
use crate::components::flow_view::{NshFlowViewEvent, NshFlowViewScope, extent_box, input_allowed};
use crate::controller::ControllerHandle;
use crate::core::resize::{ResizeLimits, resized_box};
use crate::core::viewport::{Point, Rect, Viewport};

mod commit;
mod geometry;

pub(crate) use commit::*;
pub(crate) use geometry::*;

/// How far a press may land from a control and still grab it, in points.
const CONTROL_HIT_SLOP: f64 = 5.0;

/// The corner radius of a handle, in points.
const HANDLE_RADIUS: f32 = 2.0;

/// The controls a [`NshFlowNodeResizer`] draws: the four lines, then the four
/// handles, so a handle wins a press where the two meet.
const RESIZER_CONTROLS: [ResizeControlSpec; 8] = [
    ResizeControlSpec {
        position: ResizePosition::Top,
        variant: ResizeControlVariant::Line,
        direction: None,
    },
    ResizeControlSpec {
        position: ResizePosition::Right,
        variant: ResizeControlVariant::Line,
        direction: None,
    },
    ResizeControlSpec {
        position: ResizePosition::Bottom,
        variant: ResizeControlVariant::Line,
        direction: None,
    },
    ResizeControlSpec {
        position: ResizePosition::Left,
        variant: ResizeControlVariant::Line,
        direction: None,
    },
    ResizeControlSpec {
        position: ResizePosition::TopLeft,
        variant: ResizeControlVariant::Handle,
        direction: None,
    },
    ResizeControlSpec {
        position: ResizePosition::TopRight,
        variant: ResizeControlVariant::Handle,
        direction: None,
    },
    ResizeControlSpec {
        position: ResizePosition::BottomLeft,
        variant: ResizeControlVariant::Handle,
        direction: None,
    },
    ResizeControlSpec {
        position: ResizePosition::BottomRight,
        variant: ResizeControlVariant::Handle,
        direction: None,
    },
];

/// The props of [`NshFlowNodeResizer`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct NshFlowNodeResizerProps {
    /// The node to resize; absent, the single selected node (`nodeId` in
    /// TSX, as the reference names it).
    pub node_id: Prop<Option<String>>,

    /// The handle edge and line stroke, overriding the theme's role for it.
    pub color: Prop<Option<Color>>,

    /// Whether the controls are drawn (default: true).
    #[prop(default = true)]
    pub is_visible: Prop<bool>,

    /// The smallest width, in flow points (default: 10).
    pub min_width: Prop<Option<f64>>,

    /// The smallest height, in flow points (default: 10).
    pub min_height: Prop<Option<f64>>,

    /// The largest width, in flow points (default: unlimited).
    pub max_width: Prop<Option<f64>>,

    /// The largest height, in flow points (default: unlimited).
    pub max_height: Prop<Option<f64>>,

    /// Whether a resize keeps the box's width-to-height ratio (default:
    /// false).
    #[prop(default)]
    pub keep_aspect_ratio: Prop<bool>,

    /// Whether a handle scales with the zoom to keep its screen size
    /// (default: true).
    #[prop(default = true)]
    pub auto_scale: Prop<bool>,

    /// A guard asked before a resize commits; absent, every resize commits.
    pub should_resize: Prop<Option<ShouldResize>>,

    /// Called when a resize gesture starts.
    pub on_resize_start: Prop<Option<ResizeHandler>>,

    /// Called once, when a resize gesture commits.
    pub on_resize: Prop<Option<ResizeHandler>>,

    /// Called when a resize gesture ends, after its commit.
    pub on_resize_end: Prop<Option<ResizeHandler>>,
}

/// The props of [`NshFlowNodeResizeControl`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct NshFlowNodeResizeControlProps {
    /// The node to resize; absent, the single selected node (`nodeId` in
    /// TSX).
    pub node_id: Prop<Option<String>>,

    /// The handle edge and line stroke, overriding the theme's role for it.
    pub color: Prop<Option<Color>>,

    /// Whether the control shows (default: true).
    #[prop(default = true)]
    pub is_visible: Prop<bool>,

    /// The control's position; absent, the bottom-right corner of a handle
    /// and the right line of a line control.
    pub position: Prop<Option<ResizePosition>>,

    /// Whether the control is a handle or a line (default: handle).
    #[prop(default)]
    pub variant: Prop<ResizeControlVariant>,

    /// The one axis the control may resize on; absent, both.
    pub resize_direction: Prop<Option<ResizeDirection>>,

    /// The smallest width, in flow points (default: 10).
    pub min_width: Prop<Option<f64>>,

    /// The smallest height, in flow points (default: 10).
    pub min_height: Prop<Option<f64>>,

    /// The largest width, in flow points (default: unlimited).
    pub max_width: Prop<Option<f64>>,

    /// The largest height, in flow points (default: unlimited).
    pub max_height: Prop<Option<f64>>,

    /// Whether a resize keeps the box's width-to-height ratio (default:
    /// false).
    #[prop(default)]
    pub keep_aspect_ratio: Prop<bool>,

    /// Whether a handle scales with the zoom to keep its screen size
    /// (default: true).
    #[prop(default = true)]
    pub auto_scale: Prop<bool>,

    /// A guard asked before a resize commits; absent, every resize commits.
    pub should_resize: Prop<Option<ShouldResize>>,

    /// Called when a resize gesture starts.
    pub on_resize_start: Prop<Option<ResizeHandler>>,

    /// Called once, when a resize gesture commits.
    pub on_resize: Prop<Option<ResizeHandler>>,

    /// Called when a resize gesture ends, after its commit.
    pub on_resize_end: Prop<Option<ResizeHandler>>,

    /// The control's content. The canvas draws the standard control, so this
    /// is accepted for API parity and not rendered.
    pub children: Prop<Children>,
}

/// One control a registration draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ResizeControlSpec {
    /// Where the control sits.
    position: ResizePosition,

    /// Whether it is a handle or a line.
    variant: ResizeControlVariant,

    /// The one axis it may resize on, if restricted.
    direction: Option<ResizeDirection>,
}

/// The controls one mounted [`NshFlowNodeResizer`] or [`NshFlowNodeResizeControl`]
/// registers with the canvas.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResizeSpec {
    /// The node to resize; absent, the single selected node.
    node: Option<String>,

    /// The controls to draw around it.
    controls: Vec<ResizeControlSpec>,

    /// The size limits.
    limits: ResizeLimits,

    /// Whether a resize keeps the width-to-height ratio.
    keep_aspect: bool,

    /// Whether a handle scales with the zoom.
    auto_scale: bool,

    /// The handle edge and line stroke, overriding the theme's role.
    color: Option<Color>,

    /// Called when a gesture starts.
    on_start: Option<ResizeHandler>,

    /// Called when a gesture commits.
    on_resize: Option<ResizeHandler>,

    /// Called when a gesture ends.
    on_end: Option<ResizeHandler>,

    /// Asked before a gesture commits.
    should_resize: Option<ShouldResize>,
}

/// The canvas state the resize layer draws from.
#[derive(Clone)]
pub(crate) struct ResizeLayerParts {
    /// Registrations, oldest first.
    pub(crate) registrations: Signal<Vec<Rc<ResizeSpec>>>,

    /// The nodes the canvas draws, as the app writes them.
    pub(crate) nodes: Signal<Vec<NodeRender>>,

    /// The same nodes placed in flow coordinates.
    pub(crate) placed: Memo<Vec<NodeRender>>,

    /// The fraction of a node's own size its position refers to.
    pub(crate) node_origin: Point,

    /// Whether a committed resize snaps its moved edges to `grid`.
    pub(crate) snap: Prop<bool>,

    /// The grid a committed resize snaps to.
    pub(crate) grid: Prop<Option<Point>>,

    /// The flow-space extent a resized box stays inside.
    pub(crate) extent: Prop<Option<crate::bridge::Extent>>,

    /// The selected node ids.
    pub(crate) selection: Signal<BTreeSet<String>>,

    /// The committed viewport.
    pub(crate) viewport: Signal<Viewport>,

    /// The live zoom, for a control's native follow.
    pub(crate) zoom: AnimatedValue,

    /// The controller, when the canvas has one.
    pub(crate) controller: Option<ControllerHandle>,

    /// Reports a resize event to the app.
    pub(crate) emit: Rc<dyn Fn(NshFlowViewEvent)>,

    /// Whether the canvas accepts input.
    pub(crate) interactive: Signal<bool>,

    /// The app's own input switch.
    pub(crate) interactive_prop: Prop<bool>,
}

/// A resize gesture's start: the node, its committed box, and the render the
/// node had, so an end after the node left the graph still carries it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResizeGesture {
    /// The node the gesture resizes.
    node: String,

    /// The box the gesture started from.
    start: Rect,

    /// The node render the gesture started from.
    render: NodeRender,
}

/// Draws the controls every mounted resizer registered, above the nodes.
///
/// The layer reads committed state only: the controls settle when a gesture
/// commits, and each pressed control follows the pointer through its own
/// animated pan values.
pub(crate) fn resize_layer(parts: ResizeLayerParts) -> AnyElement {
    dynamic(move || {
        let registrations = parts.registrations.get();
        let node_list = parts.placed.get();
        let selected = parts.selection.get();
        let mut items: Vec<AnyElement> = Vec::new();

        for spec in &registrations {
            let Some(node) = resolve_target(spec, &node_list, &selected) else {
                continue;
            };

            let bounds = node_bounds(node);
            if !usable_box(bounds) {
                continue;
            }

            for control in &spec.controls {
                items.push(control_view(&parts, spec, *control, node, bounds));
            }
        }

        view()
            .absolute()
            .inset_0()
            .pointer_events(PointerEvents::BoxNone)
            .children(items)
            .into_element()
    })
    .into_element()
}

/// The node a registration resizes: its named node, or the single selected
/// one when it names none.
fn resolve_target<'a>(
    spec: &ResizeSpec,
    nodes: &'a [NodeRender],
    selected: &BTreeSet<String>,
) -> Option<&'a NodeRender> {
    if let Some(id) = &spec.node {
        return nodes.iter().find(|node| &node.id == id);
    }

    if selected.len() != 1 {
        return None;
    }

    let id = selected.iter().next()?;

    nodes.iter().find(|node| &node.id == id)
}

/// Draws one control of one registration, with its own pan claim.
fn control_view(
    parts: &ResizeLayerParts,
    spec: &Rc<ResizeSpec>,
    control: ResizeControlSpec,
    node: &NodeRender,
    bounds: Rect,
) -> AnyElement {
    let rect = control_rect(bounds, control);
    let pan_x = animated_value(0.0);
    let pan_y = animated_value(0.0);
    let follow_x = pan_x.div(&parts.zoom);
    let follow_y = pan_y.div(&parts.zoom);
    let gesture = stored(None::<ResizeGesture>);
    let test_id = control_test_id(&node.id, control);
    let pan_parts = parts.clone();

    let mut control_view = view()
        .absolute()
        .left(px(points(rect.x)))
        .top(px(points(rect.y)))
        .w(px(points(rect.width)))
        .h(px(points(rect.height)))
        .hit_slop(EdgeInsets::all(px(points(CONTROL_HIT_SLOP))))
        .test_id(&test_id)
        .accessibility_elements_hidden(true)
        .pan_values(Some(&pan_x), Some(&pan_y))
        .pan_enabled(move || input_allowed(pan_parts.interactive, pan_parts.interactive_prop))
        .bind_translate_x(&follow_x)
        .bind_translate_y(&follow_y);

    control_view = match control.variant {
        ResizeControlVariant::Handle => {
            let edge = spec.color;
            let viewport = parts.viewport;
            let auto_scale = spec.auto_scale;

            let scale = move || {
                if !auto_scale {
                    return 1.0_f32;
                }

                let zoom = viewport.get().zoom;
                if zoom.is_finite() && zoom > 0.0 {
                    points((1.0 / zoom).max(1.0))
                } else {
                    1.0
                }
            };

            let handle = view()
                .absolute()
                .inset_0()
                .rounded(px(HANDLE_RADIUS))
                .border_1()
                .bg(move || theme().card)
                .border_color(move || edge.map_or_else(|| theme().primary, AdaptiveColor::from))
                .scale(scale);

            control_view.child(handle)
        }
        ResizeControlVariant::Line => {
            let stroke = spec.color;

            control_view.bg(move || stroke.map_or_else(|| theme().border, AdaptiveColor::from))
        }
    };

    control_view
        .on_pan_start(resize_start_handler(parts, spec, gesture, pan_x, pan_y))
        .on_pan_end(resize_end_handler(
            parts, spec, control, gesture, pan_x, pan_y,
        ))
        .into_element()
}

/// The pan-start handler of one control: records the box the gesture started
/// from and reports the resize start.
fn resize_start_handler(
    parts: &ResizeLayerParts,
    spec: &Rc<ResizeSpec>,
    gesture: Stored<Option<ResizeGesture>>,
    pan_x: AnimatedValue,
    pan_y: AnimatedValue,
) -> impl Fn(&PanEvent) + 'static {
    let parts = parts.clone();
    let spec = Rc::clone(spec);

    move |_event: &PanEvent| {
        if !input_allowed(parts.interactive, parts.interactive_prop) {
            pan_x.set(0.0);
            pan_y.set(0.0);
            return;
        }

        // A second start without an end keeps the gesture already announced:
        // one start, one box, one end.
        if gesture.with(|state| state.is_some()) {
            return;
        }

        let node_list = parts.nodes.get_untracked();
        let placed = parts.placed.get_untracked();
        let selected = parts.selection.get_untracked();
        let Some(target) = resolve_target(&spec, &placed, &selected) else {
            return;
        };

        let start = node_bounds(target);
        if !usable_box(start) {
            return;
        }

        // The gesture's render is the payload node: an event carries the
        // position the app writes, not the placed one.
        let Some(node) = node_list.iter().find(|node| node.id == target.id).cloned() else {
            return;
        };

        // The control's own values start each gesture at zero and follow the
        // pointer from there.
        pan_x.set(0.0);
        pan_y.set(0.0);
        let node_id = node.id.clone();
        gesture.replace(Some(ResizeGesture {
            node: node_id.clone(),
            start,
            render: node,
        }));

        let params = ResizeParams::from_rect(start);
        if let Some(event) = resize_event(&node_list, &node_id, params) {
            fire_handler(spec.on_start.as_ref(), &event);
            (parts.emit)(NshFlowViewEvent::NodeResizeStart(event));
        }
    }
}

/// The pan-end handler of one control: computes the final box and commits it.
fn resize_end_handler(
    parts: &ResizeLayerParts,
    spec: &Rc<ResizeSpec>,
    control: ResizeControlSpec,
    gesture: Stored<Option<ResizeGesture>>,
    pan_x: AnimatedValue,
    pan_y: AnimatedValue,
) -> impl Fn(&PanEvent) + 'static {
    let parts = parts.clone();
    let spec = Rc::clone(spec);

    move |event: &PanEvent| {
        let Some(state) = gesture.replace(None) else {
            pan_x.set(0.0);
            pan_y.set(0.0);
            return;
        };

        // The control goes back to its box; the commit moves the box itself.
        pan_x.set(0.0);
        pan_y.set(0.0);

        let end_parts = parts.clone();
        let end_spec = Rc::clone(&spec);
        let cancelled = event.cancelled;
        let value_x = event.value_x.unwrap_or(0.0);
        let value_y = event.value_y.unwrap_or(0.0);

        // The delta divides by the zoom the canvas shows now, which is a
        // UI-thread value: read it in a task, the way the guard runs.
        spawn(async move {
            // A cancelled pan and a lock both end the gesture where it
            // stands; they still report the end, so the start stays paired.
            if cancelled || !input_allowed(end_parts.interactive, end_parts.interactive_prop) {
                finish_without_commit(&end_parts, &end_spec, &state);
                return;
            }

            let zoom = f64::from(end_parts.zoom.value().await);

            // A new gesture that started while the zoom was read owns the
            // node now; this end must not commit over it.
            if gesture.get().is_some() {
                // The new gesture owns the node, but this one still answers
                // its start.
                finish_without_commit(&end_parts, &end_spec, &state);
                return;
            }

            let scale = if zoom.is_finite() && zoom > 0.0 {
                zoom
            } else {
                1.0
            };
            let delta = Point {
                x: f64::from(value_x) / scale,
                y: f64::from(value_y) / scale,
            };
            let delta = snapped_resize_delta(
                state.start,
                control.position,
                delta,
                end_parts
                    .snap
                    .get_untracked()
                    .then(|| end_parts.grid.get_untracked().unwrap_or(DEFAULT_SNAP_GRID)),
            );

            let (next, direction) = resized_box(
                state.start,
                control.position,
                delta,
                end_spec.limits,
                end_spec.keep_aspect,
                control.direction,
            );
            let next = clamp_resized(
                next,
                state.start,
                control.position,
                resize_extent(&end_parts, &state.node),
            );

            if next == state.start {
                finish_without_commit(&end_parts, &end_spec, &state);
                return;
            }

            // A node that left the graph mid-gesture cannot take a commit;
            // the gesture still ends, from where it started.
            if !end_parts
                .nodes
                .get_untracked()
                .iter()
                .any(|node| node.id == state.node)
            {
                finish_without_commit(&end_parts, &end_spec, &state);
                return;
            }

            commit_guarded(&end_parts, &end_spec, &state, next, direction);
        });
    }
}

/// The grid a resize snaps to when the view names none.
const DEFAULT_SNAP_GRID: Point = Point { x: 15.0, y: 15.0 };

/// Snaps the control's travelled delta to the grid, the reference's way: both
/// the gesture's start edge and its current edge land on the grid, so a box
/// that started off the grid moves in whole steps instead of jumping onto it.
///
/// Only the axes the control resizes are touched: a side line moves one
/// coordinate, a corner moves both.
fn snapped_resize_delta(
    start: Rect,
    position: ResizePosition,
    delta: Point,
    grid: Option<Point>,
) -> Point {
    let Some(grid) = grid else {
        return delta;
    };

    let mut snapped = delta;

    if moves_left(position) || moves_right(position) {
        let step = if grid.x > 0.0 {
            grid.x
        } else {
            DEFAULT_SNAP_GRID.x
        };
        let edge = if moves_left(position) {
            start.x
        } else {
            start.x + start.width
        };
        snapped.x = snap_to(edge + delta.x, step) - snap_to(edge, step);
    }

    if moves_top(position) || moves_bottom(position) {
        let step = if grid.y > 0.0 {
            grid.y
        } else {
            DEFAULT_SNAP_GRID.y
        };
        let edge = if moves_top(position) {
            start.y
        } else {
            start.y + start.height
        };
        snapped.y = snap_to(edge + delta.y, step) - snap_to(edge, step);
    }

    snapped
}

/// The box a resize keeps the node inside: its own extent, else the view's.
fn resize_extent(parts: &ResizeLayerParts, id: &str) -> Option<Rect> {
    let placed = parts.placed.get_untracked();
    let payload = parts.nodes.get_untracked();
    let Some(node) = placed.iter().find(|node| node.id == id) else {
        return parts
            .extent
            .get_untracked()
            .and_then(crate::bridge::Extent::rect);
    };

    // A node that names its own extent is clamped by that extent alone; only
    // a node without one follows the view's rectangle.
    match node.extent {
        None => parts
            .extent
            .get_untracked()
            .and_then(crate::bridge::Extent::rect),
        Some(_) => extent_box(node, &placed, &payload),
    }
}

/// Clamps a resized box into `extent` while the opposite edge stays fixed.
///
/// Only the axes the control moves are clamped: a side line must not resize
/// the box along the other axis.
fn clamp_resized(next: Rect, start: Rect, position: ResizePosition, extent: Option<Rect>) -> Rect {
    let Some(extent) = extent else {
        return next;
    };

    let mut x = next.x;
    let mut width = next.width;
    let mut y = next.y;
    let mut height = next.height;

    let extent_right = extent.x + extent.width;
    let extent_bottom = extent.y + extent.height;

    if moves_left(position) {
        // The right edge stays; a fixed edge that already lies outside the
        // extent is pulled inside first, so the whole box ends up contained.
        let right = (start.x + start.width).min(extent_right);
        x = x.max(extent.x).min(right);
        width = (right - x).max(0.0);
    } else if moves_right(position) {
        let left = start.x.max(extent.x).min(extent_right);
        let right = (x + width).min(extent_right);
        x = left;
        width = (right - left).max(0.0);
    }

    if moves_top(position) {
        let bottom = (start.y + start.height).min(extent_bottom);
        y = y.max(extent.y).min(bottom);
        height = (bottom - y).max(0.0);
    } else if moves_bottom(position) {
        let top = start.y.max(extent.y).min(extent_bottom);
        let bottom = (y + height).min(extent_bottom);
        y = top;
        height = (bottom - top).max(0.0);
    }

    Rect {
        x,
        y,
        width,
        height,
    }
}

/// Resize handles and lines around one node.
///
/// It is a child of [`NshFlowView`](crate::NshFlowView): it registers four corner
/// handles and four side lines with the canvas and draws nothing itself. The
/// controls claim their own pan; the node's box is committed when the gesture
/// ends.
#[component]
pub fn NshFlowNodeResizer(props: NshFlowNodeResizerProps) -> impl IntoElement {
    let Some(scope) = use_context::<NshFlowViewScope>() else {
        return view().into_element();
    };

    let target = scope.resize;
    let node = props.node_id;
    let color = props.color;
    let is_visible = props.is_visible;
    let min_width = props.min_width;
    let min_height = props.min_height;
    let max_width = props.max_width;
    let max_height = props.max_height;
    let keep_aspect = props.keep_aspect_ratio;
    let auto_scale = props.auto_scale;
    let should_resize = props.should_resize;
    let on_start = props.on_resize_start;
    let on_resize = props.on_resize;
    let on_end = props.on_resize_end;

    effect(move || {
        if !is_visible.get() {
            return;
        }

        let spec = Rc::new(ResizeSpec {
            node: node.get(),
            controls: RESIZER_CONTROLS.to_vec(),
            limits: ResizeLimits::resolve(
                min_width.get(),
                min_height.get(),
                max_width.get(),
                max_height.get(),
            ),
            keep_aspect: keep_aspect.get(),
            auto_scale: auto_scale.get(),
            color: color.get(),
            on_start: on_start.get(),
            on_resize: on_resize.get(),
            on_end: on_end.get(),
            should_resize: should_resize.get(),
        });

        register(target, spec);
    });

    view()
        .size(px(0.0))
        .pointer_events(PointerEvents::None)
        .accessibility_elements_hidden(true)
        .into_element()
}

/// One handle or line around one node.
///
/// It is a child of [`NshFlowView`](crate::NshFlowView): it registers a single
/// control with the canvas and draws nothing itself, so an app can build its
/// own subset of the [`NshFlowNodeResizer`]'s eight controls.
#[component]
pub fn NshFlowNodeResizeControl(props: NshFlowNodeResizeControlProps) -> impl IntoElement {
    let Some(scope) = use_context::<NshFlowViewScope>() else {
        return view().into_element();
    };

    let target = scope.resize;
    let node = props.node_id;
    let color = props.color;
    let is_visible = props.is_visible;
    let position = props.position;
    let variant = props.variant;
    let resize_direction = props.resize_direction;
    let min_width = props.min_width;
    let min_height = props.min_height;
    let max_width = props.max_width;
    let max_height = props.max_height;
    let keep_aspect = props.keep_aspect_ratio;
    let auto_scale = props.auto_scale;
    let should_resize = props.should_resize;
    let on_start = props.on_resize_start;
    let on_resize = props.on_resize;
    let on_end = props.on_resize_end;

    effect(move || {
        // The previous run's cleanup already took its registration back.
        if !is_visible.get() {
            return;
        }

        let variant = variant.get();
        let position = position.get().unwrap_or(match variant {
            ResizeControlVariant::Handle => ResizePosition::BottomRight,
            ResizeControlVariant::Line => ResizePosition::Right,
        });

        let spec = Rc::new(ResizeSpec {
            node: node.get(),
            controls: vec![ResizeControlSpec {
                position,
                variant,
                direction: resize_direction.get(),
            }],
            limits: ResizeLimits::resolve(
                min_width.get(),
                min_height.get(),
                max_width.get(),
                max_height.get(),
            ),
            keep_aspect: keep_aspect.get(),
            auto_scale: auto_scale.get(),
            color: color.get(),
            on_start: on_start.get(),
            on_resize: on_resize.get(),
            on_end: on_end.get(),
            should_resize: should_resize.get(),
        });

        register(target, spec);
    });

    view()
        .size(px(0.0))
        .pointer_events(PointerEvents::None)
        .accessibility_elements_hidden(true)
        .into_element()
}
