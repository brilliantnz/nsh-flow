//! `NshFlowNodeResizer` and `NshFlowNodeResizeControl`: handles and lines that resize a
//! node.
//!
//! Both are children of [`NshFlowView`](crate::NshFlowView). They register their
//! controls with the canvas instead of drawing them, so the canvas can place
//! them in the same pan-and-zoom layer as the nodes. Each control claims its
//! own native pan and follows the pointer; the node's box is previewed every
//! frame from the control's live pan values, then committed from the same
//! math at the end.

use std::cell::Cell;
use std::rc::Rc;

use nsh_base::theme;
use nsh_core::element::{Color, EdgeInsets, LinkedSignal};
use nsh_core::prelude::*;

use crate::bridge::{
    EdgeRender, NodeRender, ResizeControlVariant, ResizeDirection, ResizeHandler, ResizeParams,
    ResizePosition, ShouldResize,
};
use crate::components::flow_view::placement::PlacedNodes;
use crate::components::flow_view::{NshFlowViewScope, Selection, extent_box, input_allowed};
use crate::components::geom::px;
use crate::components::tokens;
use crate::controller::ControllerHandle;
use crate::core::resize::{ResizeLimits, resized_box};
use crate::core::viewport::{
    DEFAULT_SNAP_GRID, Point, Rect, Viewport, ZoomRange, snap_to, usable_zoom,
};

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

    /// The nodes the canvas draws, shared by refcount with the view.
    #[expect(
        clippy::rc_buffer,
        reason = "shared list needs Rc::make_mut for copy-on-write commits"
    )]
    pub(crate) nodes: Signal<Rc<Vec<NodeRender>>>,

    /// The edges the canvas draws, shared by refcount like the node list.
    #[expect(
        clippy::rc_buffer,
        reason = "shared list needs Rc::make_mut for copy-on-write commits"
    )]
    pub(crate) edges: Signal<Rc<Vec<EdgeRender>>>,

    /// The same nodes placed in flow coordinates.
    pub(crate) placed: Memo<PlacedNodes>,

    /// The live placed generation (committed boxes with a running node
    /// drag folded in), so a control's rect follows its node while the
    /// node is dragged, with no offset arithmetic of its own.
    pub(crate) live_placed: Memo<PlacedNodes>,

    /// The fraction of a node's own size its position refers to.
    pub(crate) node_origin: Point,

    /// Whether a committed resize snaps its moved edges to `grid`.
    pub(crate) snap: Prop<bool>,

    /// The grid a committed resize snaps to.
    pub(crate) grid: Prop<Option<crate::bridge::Point>>,

    /// The flow-space extent a resized box stays inside.
    pub(crate) extent: Prop<Option<crate::bridge::Extent>>,

    /// The selected node ids.
    pub(crate) selection: Signal<Selection>,

    /// Whether this layer draws the controls of sub-flow containers. The
    /// containers paint below the edges that reach their children, so their
    /// box and handles belong in that band; the other nodes' controls paint
    /// above every node.
    pub(crate) containers: bool,

    /// The committed viewport.
    pub(crate) viewport: LinkedSignal<Viewport>,

    /// The zoom source, for clamped current-value reads. `AnimatedNode`
    /// exposes no value read (nsh-core `animated.rs` only implements
    /// arithmetic on nodes), so numeric sites read this and clamp with
    /// `limits`, mirroring the displayed zoom node exactly.
    pub(crate) zoom_source: AnimatedValue,

    /// The frozen mount-time zoom limits, for clamping live zoom reads.
    /// Value sites clamp the source read with these bounds, mirroring
    /// the displayed zoom node.
    pub(crate) limits: ZoomRange,

    /// The controller, when the canvas has one.
    pub(crate) controller: Option<ControllerHandle>,

    /// Whether the canvas accepts input.
    pub(crate) interactive: Signal<bool>,

    /// The app's own input switch.
    pub(crate) interactive_prop: Prop<bool>,

    /// How many resize gestures run: the node list may move under the
    /// controls while any does, and only the last end settles them.
    pub(crate) active: Signal<u32>,

    /// The owner the preview loop runs under.
    pub(crate) owner: Owner,
}

/// A resize gesture's start: the node, its committed box, and the render the
/// node had, so an end after the node left the graph still carries it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResizeGesture {
    /// Distinguishes this gesture from a later one on the same control.
    id: u64,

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
/// animated pan values. A live preview rewrites the node list every frame
/// while the control owns its pan, so the layer must not rebuild around it:
/// it reads the placed nodes untracked and settles on the derived `version`.
pub(crate) fn resize_layer(parts: ResizeLayerParts) -> AnyElement {
    // The node list may move under the controls without them tracking it:
    // while no gesture runs, every move settles them through `version`.
    //
    // `version` is derived, not written: it tracks the placed generation and
    // the registrations, and advances only while no gesture runs. A gesture
    // rewrites the placed list every preview frame (and a spec change rewrites
    // the registrations), so the value stays put while it runs and the layer
    // is not rebuilt around it; the gesture's end changes `active` and advances
    // it once, and an idle move advances it at once. The generation lives
    // beside the memo because a memo's value must change to notify, and only
    // the gate decides when it does.
    let version = computed({
        let placed = parts.placed;
        let registrations = parts.registrations;
        let active = parts.active;
        let settled = Cell::new(0_u64);
        move || {
            let _ = placed.get();
            let _ = registrations.get();

            if active.get() == 0 {
                settled.set(settled.get().wrapping_add(1));
            }

            settled.get()
        }
    });

    // Controls read bounds from the placed memo itself: a live drag re-runs
    // every control's computed each frame, and the snapshot's index answers
    // the lookup without scanning the node list per control.
    dynamic(move || {
        let _ = version.get();
        let selected = parts.selection.get();
        let registrations = parts.registrations.get_untracked();
        let node_list = parts.placed.get_untracked();
        let mut items: Vec<AnyElement> = Vec::new();

        for spec in &registrations {
            let Some(entry) = resolve_target(spec, &node_list, &selected) else {
                continue;
            };

            if node_list.is_container(entry.payload.id.as_str()) != parts.containers {
                continue;
            }

            let bounds = entry.rect;
            if !usable_box(bounds) {
                continue;
            }

            for control in &spec.controls {
                items.push(control_view(
                    &parts,
                    spec,
                    *control,
                    entry,
                    bounds,
                    parts.live_placed,
                ));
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
    placed: &'a PlacedNodes,
    selected: &Selection,
) -> Option<super::flow_view::placement::PlacedNode<'a>> {
    if let Some(id) = &spec.node {
        return placed.get(id);
    }

    if selected.nodes.len() != 1 {
        return None;
    }

    let id = selected.nodes.iter().next()?;

    placed.get(id)
}

/// Whether `flow` lies on a resize control the container island draws,
/// hit slop included: such a press belongs to the control's pan, so the
/// pane must not also claim an edge under it.
///
/// Mirrors the layer's draw conditions at rest: a registration resolves to
/// its named node or the single selected one, draws only for a container
/// (the container island) with a usable box, and each control's box is the
/// token-sized rect on the node's (live) box grown by [`CONTROL_HIT_SLOP`].
pub(crate) fn on_container_resize_control(
    registrations: &[Rc<ResizeSpec>],
    placed: &PlacedNodes,
    selection: &Selection,
    flow: Point,
) -> bool {
    let handle_size = tokens::number(tokens::RESIZE_HANDLE_SIZE, DEFAULT_HANDLE_SIZE);

    controls_at(registrations, placed, selection, flow, handle_size)
}

/// [`on_container_resize_control`] with the handle size resolved: the pure
/// geometry, testable without a theme runtime.
fn controls_at(
    registrations: &[Rc<ResizeSpec>],
    placed: &PlacedNodes,
    selection: &Selection,
    flow: Point,
    handle_size: f64,
) -> bool {
    if registrations.is_empty() {
        return false;
    }

    for spec in registrations {
        let Some(entry) = resolve_target(spec, placed, selection) else {
            continue;
        };
        let id = entry.payload.id.as_str();

        if !placed.is_container(id) {
            continue;
        }

        // The drawn rect follows the live box when it is usable, exactly as
        // `control_geometry` reads it.
        let bounds = placed
            .last_box_of(id)
            .filter(|bounds| usable_box(*bounds))
            .unwrap_or(entry.rect);

        if !usable_box(bounds) {
            continue;
        }

        for control in &spec.controls {
            let rect = control_rect(bounds, *control, handle_size);
            let hit = Rect {
                x: rect.x - CONTROL_HIT_SLOP,
                y: rect.y - CONTROL_HIT_SLOP,
                width: rect.width + 2.0 * CONTROL_HIT_SLOP,
                height: rect.height + 2.0 * CONTROL_HIT_SLOP,
            };

            if hit.contains_point(flow) {
                return true;
            }
        }
    }

    false
}

/// The ink a resize control paints with: the `color` prop when set, else the
/// resize-background token when set, else the surface's role fallback (the
/// `primary` edge of a handle, the `border` stroke of a line).
fn resolved_resize_ink(
    prop: Option<AdaptiveColor>,
    token: Option<AdaptiveColor>,
    fallback: AdaptiveColor,
) -> AdaptiveColor {
    prop.or(token).unwrap_or(fallback)
}

/// The cursor a control shows: its side or corner, narrowed to its axis when
/// the control may resize on one axis only.
fn resize_cursor(position: ResizePosition, direction: Option<ResizeDirection>) -> Cursor {
    match direction {
        Some(ResizeDirection::Horizontal) => Cursor::ColResize,
        Some(ResizeDirection::Vertical) => Cursor::RowResize,
        None => match position {
            ResizePosition::Top | ResizePosition::Bottom => Cursor::RowResize,
            ResizePosition::Left | ResizePosition::Right => Cursor::ColResize,
            ResizePosition::TopLeft | ResizePosition::BottomRight => Cursor::NwseResize,
            ResizePosition::TopRight | ResizePosition::BottomLeft => Cursor::NeswResize,
        },
    }
}

/// The geometry of one control: its rect on the folded live generation.
///
/// The resize preview rewrites the node's box each frame and a running
/// node drag folds its boxes into the same generation, so the rect
/// follows either one and the pressed control needs no pan translation:
/// the rect already reaches the pointer.
fn control_geometry(
    node: super::flow_view::placement::PlacedNode<'_>,
    control: ResizeControlSpec,
    rect: Rect,
    handle_size: f64,
    placed: Memo<PlacedNodes>,
) -> View {
    let live_rect = {
        let node_id = node.payload.id.clone();

        computed(move || {
            // The last entry's box: the string map this replaced collected
            // last-wins, so the lookup keeps that reading for duplicate ids.
            placed
                .get()
                .last_box_of(&node_id)
                .filter(|bounds| usable_box(*bounds))
                .map_or(rect, |bounds| control_rect(bounds, control, handle_size))
        })
    };

    view()
        .absolute()
        .left(move || nsh_core::element::px(px(live_rect.get().x)))
        .top(move || nsh_core::element::px(px(live_rect.get().y)))
        .w(move || nsh_core::element::px(px(live_rect.get().width)))
        .h(move || nsh_core::element::px(px(live_rect.get().height)))
}

/// Draws one control of one registration, with its own pan claim.
fn control_view(
    parts: &ResizeLayerParts,
    spec: &Rc<ResizeSpec>,
    control: ResizeControlSpec,
    node: super::flow_view::placement::PlacedNode<'_>,
    bounds: Rect,
    placed: Memo<PlacedNodes>,
) -> AnyElement {
    // The handle size reads the token when the layer builds this control;
    // the layer rebuilds on every settle, so a runtime token change lands
    // with the next settle.
    let handle_size = tokens::number(tokens::RESIZE_HANDLE_SIZE, DEFAULT_HANDLE_SIZE);
    let rect = control_rect(bounds, control, handle_size);
    let pan_x = animated_value(0.0);
    let pan_y = animated_value(0.0);
    let gesture = stored(None::<ResizeGesture>);
    let gesture_id = Rc::new(Cell::new(0_u64));
    // Whether a gesture still holds its count. A plain cell, so the cleanup
    // can read it while the owner is being disposed, unlike the gesture slot
    // itself.
    let running = Rc::new(Cell::new(false));
    // Ends this control's preview loop whenever the view goes, including a
    // rebuild of the layer it lives in.
    let live_generation = Rc::new(Cell::new(0_u64));
    let active_count = parts.active;
    {
        let stop = Rc::clone(&live_generation);
        let running_at_cleanup = Rc::clone(&running);
        cleanup(move || {
            stop.set(stop.get().wrapping_add(1));

            // The end task never runs for a gesture that dies with its view:
            // give the count back here, exactly once. The count is reactive,
            // so reaching zero here also settles the layer once more.
            if running_at_cleanup.replace(false) {
                active_count.update(|active| {
                    debug_assert!(*active > 0, "a live view must own one running gesture");
                    *active = active.saturating_sub(1);
                });
            }
        });
    }
    let test_id = control_test_id(&node.payload.id, control);
    let pan_parts = parts.clone();

    let control_view = control_geometry(node, control, rect, handle_size, placed);

    let mut control_view = control_view
        .hit_slop(EdgeInsets::all(nsh_core::element::px(px(CONTROL_HIT_SLOP))))
        .cursor(resize_cursor(control.position, control.direction))
        .test_id(&test_id)
        .accessibility_elements_hidden(true)
        .pan_values(Some(&pan_x), Some(&pan_y))
        // Tracked reads: a lock that clears the selection rebuilds this
        // control, and an untracked gate would freeze at the locked value.
        .pan_enabled(move || pan_parts.interactive.get() && pan_parts.interactive_prop.get());

    control_view = match control.variant {
        ResizeControlVariant::Handle => {
            let edge = spec.color;
            let viewport = parts.viewport;
            let auto_scale = spec.auto_scale;
            let limits = parts.limits;

            let scale = move || {
                if !auto_scale {
                    return 1.0_f32;
                }

                // The handle keeps its screen size against the displayed
                // zoom, so the committed read is clamped with the same
                // frozen bounds the display node was built from.
                let zoom = limits.clamp_zoom(viewport.get().zoom);
                if zoom.is_finite() && zoom > 0.0 {
                    px((1.0 / zoom).max(1.0))
                } else {
                    1.0
                }
            };

            let handle = view()
                .absolute()
                .inset_0()
                .rounded(move || {
                    nsh_core::element::px(px(tokens::number(
                        tokens::RESIZE_HANDLE_RADIUS,
                        f64::from(HANDLE_RADIUS),
                    )))
                })
                .border_1()
                .bg(move || tokens::color(tokens::RESIZE_HANDLE_BACKGROUND, || theme().card))
                .border_color(move || {
                    resolved_resize_ink(
                        edge.map(AdaptiveColor::from),
                        tokens::color_opt(tokens::RESIZE_BACKGROUND),
                        theme().primary,
                    )
                })
                .scale(scale);

            control_view.child(handle)
        }
        ResizeControlVariant::Line => {
            let stroke = spec.color;

            control_view.bg(move || {
                resolved_resize_ink(
                    stroke.map(AdaptiveColor::from),
                    tokens::color_opt(tokens::RESIZE_BACKGROUND),
                    theme().border,
                )
            })
        }
    };

    control_view
        .on_pan_start(resize_start_handler(
            parts,
            spec,
            control,
            gesture,
            Rc::clone(&gesture_id),
            Rc::clone(&running),
            live_generation,
            pan_x,
            pan_y,
        ))
        .on_pan_end(resize_end_handler(
            parts, spec, control, gesture, gesture_id, running, pan_x, pan_y,
        ))
        .into_element()
}

/// The pan-start handler of one control: records the box the gesture started
/// from and reports the resize start.
#[expect(
    clippy::too_many_arguments,
    reason = "one handler carries its control, its gesture slots and its pan values"
)]
fn resize_start_handler(
    parts: &ResizeLayerParts,
    spec: &Rc<ResizeSpec>,
    control: ResizeControlSpec,
    gesture: Stored<Option<ResizeGesture>>,
    gesture_id: Rc<Cell<u64>>,
    running: Rc<Cell<bool>>,
    live_generation: Rc<Cell<u64>>,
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

        let start = target.rect;
        if !usable_box(start) {
            return;
        }

        // The gesture's render is the payload node: an event carries the
        // position the app writes, which is relative to its parent.
        let Some(node) = node_list
            .iter()
            .find(|node| node.id == target.payload.id)
            .cloned()
        else {
            return;
        };

        // The control's own values start each gesture at zero and follow the
        // pointer from there.
        pan_x.set(0.0);
        pan_y.set(0.0);
        let node_id = node.id.clone();
        let id = gesture_id.get().wrapping_add(1);
        gesture_id.set(id);
        gesture.replace(Some(ResizeGesture {
            id,
            node: node_id.clone(),
            start,
            render: node,
        }));

        // The node list may move under the controls now; the layer settles
        // through the version when the last gesture ends.
        parts
            .active
            .update(|active| *active = active.saturating_add(1));
        running.set(true);

        if let Some(started) = gesture.with(|state| state.clone()) {
            start_live_resize(
                &parts,
                &spec,
                control,
                gesture,
                pan_x,
                pan_y,
                &started,
                Rc::clone(&live_generation),
            );
        }

        let params = ResizeParams::from_rect(start.into());
        if let Some(event) = resize_event(&placed, &node_list, &node_id, params) {
            fire_handler(spec.on_start.as_ref(), &event);
        }
    }
}

/// The pan-end handler of one control: computes the final box and commits it.
#[expect(
    clippy::too_many_arguments,
    reason = "one handler carries its control, its gesture slots and its pan values"
)]
fn resize_end_handler(
    parts: &ResizeLayerParts,
    spec: &Rc<ResizeSpec>,
    control: ResizeControlSpec,
    gesture: Stored<Option<ResizeGesture>>,
    gesture_id: Rc<Cell<u64>>,
    running: Rc<Cell<bool>>,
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

        // This end takes its gesture's hold now: a newer gesture on this
        // control takes a new one, so a superseded end can never spend it.
        let held = running.replace(false);
        debug_assert!(held, "a resize end must own one running gesture");
        let end_running = Rc::new(Cell::new(held));
        let end_parts = parts.clone();
        let end_spec = Rc::clone(&spec);
        let end_id = Rc::clone(&gesture_id);
        let cancelled = event.cancelled;
        let value_x = event.value_x.unwrap_or(0.0);
        let value_y = event.value_y.unwrap_or(0.0);

        // The delta divides by the zoom the canvas shows now, which is a
        // UI-thread value: read it in a task, the way the guard runs.
        spawn(async move {
            // A newer start on this control supersedes this end even when it
            // already finished and emptied the slot: the id keeps growing,
            // the slot does not.
            if end_id.get() != state.id {
                finish_superseded(&end_parts, &end_spec, &state, &end_running);
                return;
            }

            // A cancelled pan and a lock both end the gesture where it
            // stands; they still report the end, so the start stays paired.
            if cancelled || !input_allowed(end_parts.interactive, end_parts.interactive_prop) {
                finish_without_commit(&end_parts, &end_spec, &state, &end_running);
                return;
            }

            // Mirrors `zoom` (the displayed clamp): the node exposes no
            // value read, so the source is read and clamped with the same
            // frozen bounds the display node was built from.
            let zoom = end_parts
                .limits
                .clamp_zoom(f64::from(end_parts.zoom_source.value().await));

            // A new gesture that started while the zoom was read owns the
            // node now; this end must not commit or restore over it.
            if end_id.get() != state.id {
                finish_superseded(&end_parts, &end_spec, &state, &end_running);
                return;
            }

            let (next, direction) = resize_box(
                &end_parts,
                &end_spec,
                state.start,
                &state.node,
                control,
                f64::from(value_x),
                f64::from(value_y),
                zoom,
            );

            if next == state.start {
                finish_without_commit(&end_parts, &end_spec, &state, &end_running);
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
                finish_without_commit(&end_parts, &end_spec, &state, &end_running);
                return;
            }

            commit_guarded(
                &end_parts,
                &end_spec,
                end_id,
                end_running,
                &state,
                next,
                direction,
            );
        });
    }
}

/// The box a control produces from the pan values, in flow points.
///
/// Shared by the final commit and the live preview, so the preview never
/// shows a box the commit would not produce.
#[expect(
    clippy::too_many_arguments,
    reason = "a preview carries its gesture, control and live values"
)]
fn resize_box(
    parts: &ResizeLayerParts,
    spec: &ResizeSpec,
    start: Rect,
    node: &str,
    control: ResizeControlSpec,
    value_x: f64,
    value_y: f64,
    zoom: f64,
) -> (Rect, Point) {
    let scale = usable_zoom(zoom, 1.0);
    let delta = Point {
        x: value_x / scale,
        y: value_y / scale,
    };
    let delta = snapped_resize_delta(
        start,
        control.position,
        delta,
        parts.snap.get_untracked().then(|| {
            parts
                .grid
                .get_untracked()
                .map_or(DEFAULT_SNAP_GRID, Into::into)
        }),
    );

    let (next, direction) = resized_box(
        start,
        control.position,
        delta,
        spec.limits,
        spec.keep_aspect,
        control.direction,
    );
    let next = clamp_resized(next, start, control.position, resize_extent(parts, node));

    (next, direction)
}

/// Previews a resize while it runs: one commit per frame from the control's
/// live pan values.
///
/// The pressed control owns the pan, so the node layer may be rewritten
/// underneath it; the controls read the placed nodes untracked and settle on
/// the version at the gesture's end. The loop ends with the gesture: its
/// slot empties on the end, and a later gesture carries a new id. The
/// control's generation ends it on disposal, because an awaiting task
/// survives its owner.
#[expect(
    clippy::too_many_arguments,
    reason = "one loop carries its control, its gesture slots and its pan values"
)]
fn start_live_resize(
    parts: &ResizeLayerParts,
    spec: &Rc<ResizeSpec>,
    control: ResizeControlSpec,
    gesture: Stored<Option<ResizeGesture>>,
    pan_x: AnimatedValue,
    pan_y: AnimatedValue,
    started: &ResizeGesture,
    generation: Rc<Cell<u64>>,
) {
    let parts = parts.clone();
    let spec = Rc::clone(spec);
    let zoom_source = parts.zoom_source;
    let zoom_limits = parts.limits;
    let owner = parts.owner;
    let this_generation = generation.get().wrapping_add(1);
    generation.set(this_generation);
    // The box and node never change while the gesture runs; the slot's id
    // tells a later gesture from this one.
    let start = started.start;
    let node = started.node.clone();
    let id = started.id;

    owner.run(move || {
        let loop_node = node.clone();
        spawn(async move {
            loop {
                next_frame().await;

                if generation.get() != this_generation
                    || gesture.with(|state| state.as_ref().is_none_or(|state| state.id != id))
                    || !input_allowed(parts.interactive, parts.interactive_prop)
                {
                    break;
                }

                let x = f64::from(pan_x.value().await);
                let y = f64::from(pan_y.value().await);
                // Mirrors the displayed zoom: the node exposes no value
                // read, so the source is read and clamped with the same
                // frozen bounds the display node was built from.
                let zoom_now = zoom_limits.clamp_zoom(f64::from(zoom_source.value().await));

                // The gesture may have ended while the values were read.
                if generation.get() != this_generation
                    || gesture.with(|state| state.as_ref().is_none_or(|state| state.id != id))
                {
                    break;
                }

                let (next, _) =
                    resize_box(&parts, &spec, start, &loop_node, control, x, y, zoom_now);
                let drawn = parts.placed.get_untracked().box_of(&loop_node);

                if drawn == Some(next) {
                    continue;
                }

                commit_live_resize(&parts, &loop_node, next);

                // The spec handler hears the preview per frame, so an
                // app tracking content size mid-gesture sees the same
                // boxes the canvas shows. The guard is only consulted at
                // the end: a veto restores the start box and the end
                // event carries that restored box, so per-frame events
                // during preview are the previewed boxes, veto or not.
                // Gated on the handler being present, so a handlerless
                // resizer pays no event construction per frame.
                if spec.on_resize.is_some()
                    && let Some(event) = resize_event(
                        &parts.placed.get_untracked(),
                        &parts.nodes.get_untracked(),
                        &loop_node,
                        ResizeParams::from_rect(next.into()),
                    )
                {
                    fire_handler(spec.on_resize.as_ref(), &event);
                }
            }
        });
    });
}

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
    let Some(entry) = placed.get(id) else {
        return parts
            .extent
            .get_untracked()
            .and_then(crate::bridge::Extent::rect)
            .map(Into::into);
    };

    // A node that names its own extent is clamped by that extent alone; only
    // a node without one follows the view's rectangle.
    if entry.payload.extent.is_none() {
        return parts
            .extent
            .get_untracked()
            .and_then(crate::bridge::Extent::rect)
            .map(Into::into);
    }

    extent_box(entry.payload, &placed)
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
/// controls claim their own pan; the node's box previews every frame and
/// the end commits the same box.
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
        .size(nsh_core::element::px(0.0))
        .pointer_events(PointerEvents::None)
        .accessibility_elements_hidden(true)
        .into_element()
}

/// One handle or line around one node.
///
/// It is a child of [`NshFlowView`](crate::NshFlowView): it registers a single
/// control with the canvas and draws nothing itself, so an app can build its
/// own subset of the [`NshFlowNodeResizer`]'s eight controls. Like the
/// resizer, the control claims its own pan: the node's box previews
/// every frame and the end commits the same box.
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
        .size(nsh_core::element::px(0.0))
        .pointer_events(PointerEvents::None)
        .accessibility_elements_hidden(true)
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_control_shows_its_resize_cursor() {
        let cases = [
            (ResizePosition::Top, Cursor::RowResize),
            (ResizePosition::Bottom, Cursor::RowResize),
            (ResizePosition::Left, Cursor::ColResize),
            (ResizePosition::Right, Cursor::ColResize),
            (ResizePosition::TopLeft, Cursor::NwseResize),
            (ResizePosition::BottomRight, Cursor::NwseResize),
            (ResizePosition::TopRight, Cursor::NeswResize),
            (ResizePosition::BottomLeft, Cursor::NeswResize),
        ];

        for (position, cursor) in cases {
            assert_eq!(resize_cursor(position, None), cursor);
        }
    }

    #[test]
    fn a_resize_ink_prop_wins_then_the_token_then_the_role() {
        use nsh_core::element::Color as Ink;

        let prop = AdaptiveColor::TRANSPARENT;
        let token = AdaptiveColor::from(Ink::parse("red").expect("a named color parses"));
        let role = AdaptiveColor::from(Ink::parse("blue").expect("a named color parses"));

        assert_eq!(
            resolved_resize_ink(Some(prop), Some(token), role),
            prop,
            "the color prop wins over the token"
        );
        assert_eq!(
            resolved_resize_ink(None, Some(token), role),
            token,
            "the token wins over the role fallback"
        );
        assert_eq!(
            resolved_resize_ink(None, None, role),
            role,
            "neither set keeps the role fallback"
        );
    }

    #[test]
    fn a_one_axis_control_narrows_its_cursor() {
        assert_eq!(
            resize_cursor(
                ResizePosition::BottomRight,
                Some(ResizeDirection::Horizontal)
            ),
            Cursor::ColResize,
        );
        assert_eq!(
            resize_cursor(ResizePosition::TopLeft, Some(ResizeDirection::Vertical)),
            Cursor::RowResize,
        );
    }

    /// A registration of the top-left and bottom-right handles, by node name.
    fn corner_handles(node: Option<&str>) -> Rc<ResizeSpec> {
        Rc::new(ResizeSpec {
            node: node.map(str::to_owned),
            controls: [ResizePosition::TopLeft, ResizePosition::BottomRight]
                .into_iter()
                .map(|position| ResizeControlSpec {
                    position,
                    variant: ResizeControlVariant::Handle,
                    direction: None,
                })
                .collect(),
            limits: ResizeLimits::resolve(None, None, None, None),
            keep_aspect: false,
            auto_scale: true,
            color: None,
            on_start: None,
            on_resize: None,
            on_end: None,
            should_resize: None,
        })
    }

    /// A registration of the right side line only, by node name.
    fn side_line(node: Option<&str>) -> Rc<ResizeSpec> {
        Rc::new(ResizeSpec {
            node: node.map(str::to_owned),
            controls: vec![ResizeControlSpec {
                position: ResizePosition::Right,
                variant: ResizeControlVariant::Line,
                direction: None,
            }],
            limits: ResizeLimits::resolve(None, None, None, None),
            keep_aspect: false,
            auto_scale: true,
            color: None,
            on_start: None,
            on_resize: None,
            on_end: None,
            should_resize: None,
        })
    }

    /// The guard fixture: `g` is a container (`k` names it parent): 100 x 50
    /// at (10, 20), its bottom-right corner at (110, 70); `k` sits at the
    /// same origin with the fallback box.
    fn guard_placed() -> PlacedNodes {
        PlacedNodes::new(
            Rc::new(vec![
                NodeRender {
                    width: Some(100.0),
                    height: Some(50.0),
                    ..NodeRender::new("g", 10.0, 20.0, "G")
                },
                NodeRender {
                    parent_id: Some("g".to_owned()),
                    ..NodeRender::new("k", 0.0, 0.0, "K")
                },
            ]),
            vec![
                Rect {
                    x: 10.0,
                    y: 20.0,
                    width: 100.0,
                    height: 50.0,
                },
                Rect {
                    x: 10.0,
                    y: 20.0,
                    width: 150.0,
                    height: 56.0,
                },
            ],
        )
    }

    /// The guard fixture with a duplicated `g`: `last` is the last copy's box.
    fn duplicate_guard_placed(last: Rect) -> PlacedNodes {
        PlacedNodes::new(
            Rc::new(vec![
                NodeRender {
                    width: Some(100.0),
                    height: Some(50.0),
                    ..NodeRender::new("g", 10.0, 20.0, "G")
                },
                NodeRender {
                    parent_id: Some("g".to_owned()),
                    ..NodeRender::new("k", 0.0, 0.0, "K")
                },
                NodeRender {
                    width: Some(100.0),
                    height: Some(50.0),
                    ..NodeRender::new("g", 10.0, 20.0, "G")
                },
            ]),
            vec![
                Rect {
                    x: 10.0,
                    y: 20.0,
                    width: 100.0,
                    height: 50.0,
                },
                Rect {
                    x: 10.0,
                    y: 20.0,
                    width: 150.0,
                    height: 56.0,
                },
                last,
            ],
        )
    }

    /// Whether the guard hits a control at (`x`, `y`) for `registrations`.
    fn guard_hit(
        placed: &PlacedNodes,
        registrations: &[Rc<ResizeSpec>],
        selection: &Selection,
        x: f64,
        y: f64,
    ) -> bool {
        controls_at(
            registrations,
            placed,
            selection,
            Point { x, y },
            DEFAULT_HANDLE_SIZE,
        )
    }

    #[test]
    fn a_container_resize_control_owns_its_hit_slop() {
        let placed = guard_placed();
        let registrations = vec![corner_handles(Some("g"))];
        let at = |registrations: &[Rc<ResizeSpec>], selection: &Selection, x: f64, y: f64| {
            guard_hit(&placed, registrations, selection, x, y)
        };

        assert!(
            at(&registrations, &Selection::default(), 110.0, 70.0),
            "the corner handle itself is a control hit",
        );
        assert!(
            at(&registrations, &Selection::default(), 118.0, 78.0),
            "the hit slop reaches past the handle",
        );
        assert!(
            !at(&registrations, &Selection::default(), 120.0, 80.0),
            "past the slop no control is hit",
        );
        assert!(
            !at(&registrations, &Selection::default(), 60.0, 45.0),
            "the middle of the box is not a control",
        );

        // A registration with no node follows the single selected node.
        let unnamed = vec![corner_handles(None)];
        let selected = Selection {
            nodes: ["g".to_owned()].into(),
            ..Selection::default()
        };
        assert!(
            at(&unnamed, &selected, 110.0, 70.0),
            "the single selected container's handle is a control hit",
        );
        assert!(
            !at(&unnamed, &Selection::default(), 110.0, 70.0),
            "with no selection an unnamed registration draws nothing",
        );

        // A child's controls draw in the regular node island: the guard is
        // container-scoped.
        let child = vec![corner_handles(Some("k"))];
        let bounds = placed.box_of("k").expect("the child is placed");
        assert!(
            !at(
                &child,
                &Selection::default(),
                bounds.x + bounds.width,
                bounds.y + bounds.height,
            ),
            "a regular node's handle is not this guard's",
        );
    }

    #[test]
    fn a_container_resize_line_owns_its_side_slop() {
        let placed = guard_placed();
        let at = |registrations: &[Rc<ResizeSpec>], selection: &Selection, x: f64, y: f64| {
            guard_hit(&placed, registrations, selection, x, y)
        };

        // A side line spans the whole side: its hit area (slop included)
        // runs the box's full height, flush with the right edge at x 110.
        let lines = vec![side_line(Some("g"))];
        assert!(
            at(&lines, &Selection::default(), 110.0, 22.0),
            "near the top the right line is a control hit",
        );
        assert!(
            at(&lines, &Selection::default(), 110.0, 45.0),
            "the middle of the right line is a control hit",
        );
        assert!(
            at(&lines, &Selection::default(), 115.0, 45.0),
            "the hit slop reaches past the line",
        );
        assert!(
            at(&lines, &Selection::default(), 110.0, 74.0),
            "the hit slop reaches past the line's bottom end",
        );
        assert!(
            !at(&lines, &Selection::default(), 117.0, 45.0),
            "past the slop no line is hit",
        );
        assert!(
            !at(&lines, &Selection::default(), 110.0, 76.0),
            "past the line's end slop nothing is hit",
        );
        assert!(
            !at(&lines, &Selection::default(), 10.0, 45.0),
            "the left side has no line in this registration",
        );
    }

    #[test]
    fn a_container_resize_guard_uses_the_last_usable_box() {
        // Duplicate ids: the guard reads the last copy's live box. When
        // that box is unusable it falls back to the resolved (first)
        // entry's box; when usable, the last copy's box is the drawn one.
        let registrations = vec![corner_handles(Some("g"))];
        let hits = |placed: &PlacedNodes, x: f64, y: f64| {
            guard_hit(placed, &registrations, &Selection::default(), x, y)
        };

        let unusable_last = duplicate_guard_placed(Rect {
            x: 10.0,
            y: 20.0,
            width: -1.0,
            height: 50.0,
        });
        assert!(
            hits(&unusable_last, 110.0, 70.0),
            "an unusable last box falls back to the first entry's corner handle",
        );
        assert!(
            hits(&unusable_last, 118.0, 78.0),
            "the hit slop reaches past the fallback handle",
        );
        assert!(
            !hits(&unusable_last, 60.0, 45.0),
            "the middle of the fallback box is not a control",
        );

        let usable_last = duplicate_guard_placed(Rect {
            x: 0.0,
            y: 0.0,
            width: 200.0,
            height: 100.0,
        });
        assert!(
            hits(&usable_last, 200.0, 100.0),
            "a usable last box's corner handle is a control hit",
        );
        assert!(
            hits(&usable_last, 208.0, 108.0),
            "the hit slop reaches past the last box's handle",
        );
        assert!(
            !hits(&usable_last, 110.0, 70.0),
            "the first copy's corner is not drawn when the last copy moved",
        );
    }
}
