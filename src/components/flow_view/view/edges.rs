//! The edge layer of the flow view.
//!
//! This module paints the edges below and above the nodes, starts, stops
//! and restarts the platform dash animation of animated edges, lays out
//! the paint canvas (reporting its size and running the initial fit),
//! routes the pinch zoom the painted layers follow, and draws the
//! keyboard focus stops and the registered edge kinds at their label
//! points.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use nsh_base::theme;
use nsh_core::prelude::*;

use crate::bridge::{DefaultEdgeOptions, EdgeRender, InitEvent, ZIndexMode};
use crate::components::geom::px;
use crate::components::tokens;
use crate::core::viewport::{Point, Rect, fit_padding, fit_zoom_range, get_viewport_for_bounds};

use super::super::emit::deferred;
use super::super::focus::pointer_focused;
use super::super::input::multi_modifier;
use super::super::paint::{paint_connection, paint_edge_set};
use super::super::payload::{
    accessible_label, accessible_role, edge_focusable, edge_hidden, gate_open,
};
use super::super::placement::{
    EdgeLayer, EdgePaint, NodeIndex, PlacedNodes, edge_in_layer, edge_overlaps, fit_bounds,
    parented_ids, rect_has_area, resolved_edge_options, route_edge,
};
use super::super::selection::{Selection, apply_selection, toggle_id};
use super::super::viewport_ops::{PINCH_STEP_EPSILON, pinch_settled_viewport, pinch_step_zoom};
use super::super::{
    ANIMATED_DASH_PERIOD, ANIMATED_DASH_SPEED, CanvasArg, DEFAULT_ANIMATED_DASH_FRAME_RATE,
    NshFlowViewEvent, input_allowed,
};
use super::State;
use super::listeners::current_connection_mode;
use super::viewport::pinch_cancel_viewport;

/// Starts, stops and restarts the platform dash animation on transitions.
///
/// The platform advances the dash offset value itself (one dash period per
/// iteration at the dash speed), so an idle canvas needs no per-frame work
/// from the engine: painters bind the value and the platform replays the
/// dash from it. The effect reads the gate and the frame-rate cap on every
/// run, but it starts, stops or restarts the animation only when the gate
/// flips or the cap changes while running: the effect also reruns on
/// unrelated edges writes (selection syncs, drag commits), and restarting
/// on those would snap the dash phase back to zero. A restart stops the
/// running animation first, then starts the new timing, so the phase
/// resets at that moment. Under reduced motion the gate stays closed and
/// the cap has no effect.
///
/// The gate follows painted visibility (see [`dashes_should_run`]): the
/// effect therefore also subscribes to the placed nodes, to the same
/// visible rectangle the paint closures read, and to the live drag
/// behind paint's incident bypass, so a pan, zoom or cull change that
/// carries the last animated edge offscreen stops the tick, and
/// carrying it back on restarts it. The effect writes only the dash
/// animation's start and stop, never a signal it reads, so it cannot
/// loop.
pub(super) fn register_dash(state: &State) {
    let gated_edges = state.core.edges;
    let placed = state.core.placed;
    let live_drag = state.gestures.live_drag;
    let defaults = state.gestures.default_edge_options.clone();
    let owned = state.clone();
    let frame_rate = state.core.props.animated_dash_frame_rate;
    let dash = state.core.dash_phase;
    let running = Rc::new(Cell::new(DashState::Stopped));
    let effect_running = Rc::clone(&running);

    effect(move || {
        let visible = owned.visible_rect();
        let drag = live_drag.get();
        let run = dashes_should_run(
            &gated_edges.get(),
            &placed.get(),
            visible,
            defaults.as_ref(),
            reduce_motion(),
            drag.as_ref().map(|drag| drag.ids.as_ref()),
        );

        let cap = animated_dash_frame_rate_cap(frame_rate.get());

        let transition = dash_transition(effect_running.get(), run, cap);

        apply_dash_transition(dash, transition);

        match transition {
            DashTransition::Start(cap) | DashTransition::Restart(cap) => {
                effect_running.set(DashState::Running(cap));
            }
            DashTransition::Stop => {
                effect_running.set(DashState::Stopped);
            }
            DashTransition::Keep => {}
        }
    });

    // Unmount backstop, in the owner scope: stop the animation only if a
    // gate start left it running.
    let stop_running = Rc::clone(&running);
    cleanup(move || {
        if matches!(stop_running.get(), DashState::Running(_)) {
            stop_running.set(DashState::Stopped);

            dash.stop();
        }
    });
}

/// Whether the platform dash animation runs, and which frame-rate cap it
/// runs with (`None`: no cap, the platform replays at the display rate).
#[derive(Debug, Clone, Copy, PartialEq)]
enum DashState {
    /// The animation is not running.
    Stopped,

    /// The animation is running with this cap.
    Running(Option<f32>),
}

/// What a gate and cap reading does to the dash animation.
#[derive(Debug, Clone, Copy, PartialEq)]
enum DashTransition {
    /// The gate opened: start the animation with this cap.
    Start(Option<f32>),

    /// The gate held and the cap changed: stop, then start again with this
    /// cap. The dash phase resets.
    Restart(Option<f32>),

    /// The gate closed: stop the animation.
    Stop,

    /// Nothing changed: leave the animation and its phase alone.
    Keep,
}

/// The transition a gate and cap reading calls for, given the current
/// state: start only on a closed-to-open flip, stop only on an
/// open-to-closed flip, and restart only when the cap changes while
/// running.
fn dash_transition(current: DashState, run: bool, cap: Option<f32>) -> DashTransition {
    match current {
        DashState::Stopped if run => DashTransition::Start(cap),
        DashState::Stopped => DashTransition::Keep,
        DashState::Running(_) if !run => DashTransition::Stop,
        DashState::Running(running_cap)
            if running_cap.map(f32::to_bits) == cap.map(f32::to_bits) =>
        {
            DashTransition::Keep
        }
        DashState::Running(_) => DashTransition::Restart(cap),
    }
}

/// Applies a dash transition to the platform value: Start plays the
/// keyframes, Restart stops the running animation first and then plays
/// them again (the phase resets), Stop stops, and Keep does nothing. The
/// caller owns the matching [`DashState`] cell update.
fn apply_dash_transition(dash: AnimatedValue, transition: DashTransition) {
    match transition {
        DashTransition::Start(cap) => {
            dash.keyframes(dash_keyframes(), dash_timing(cap));
        }
        DashTransition::Restart(cap) => {
            dash.stop();

            dash.keyframes(dash_keyframes(), dash_timing(cap));
        }
        DashTransition::Stop => {
            dash.stop();
        }
        DashTransition::Keep => {}
    }
}

/// Whether the dash animation should run: an animated edge would paint
/// and the user accepts motion.
///
/// "Would paint" is the paint cull of `paint_edge_set`, minus its layer
/// split (the dash value is shared by both edge canvases, so an animated
/// edge counts whichever layer paints it): both endpoints resolve on the
/// placed nodes, neither the edge nor an endpoint is hidden, and — when
/// culling supplies a visible rectangle — the endpoints' union box
/// overlaps it; with culling off (`visible` is `None`) every unhidden
/// animated edge paints, so the gate opens. A visible rectangle without
/// area paints nothing, matching the paint cull. The rectangle is the
/// same `visible_rect()` the paint closures read, live viewport during
/// gestures included, and the drag-incident bypass is mirrored via
/// `drag_ids` (an edge a running drag carries paints and marches even
/// offscreen). One deliberate exclusion remains: handle routing — an
/// edge whose handles have not registered yet paints nothing while the
/// gate still ticks, a harmless over-tick that keeps the hub registry
/// version out of the gate.
fn dashes_should_run(
    edges: &[EdgeRender],
    placed: &PlacedNodes,
    visible: Option<Rect>,
    defaults: Option<&DefaultEdgeOptions>,
    reduce_motion: bool,
    drag_ids: Option<&BTreeSet<String>>,
) -> bool {
    if reduce_motion {
        return false;
    }

    // Animated exactly as paint decides it: the edge's own flag over
    // the view defaults, so a default-animated edge that paints its
    // dashes also ticks them. With nothing animated there is no index
    // to build on any effect run.
    if !edges
        .iter()
        .any(|edge| resolved_edge_options(edge, defaults).animated)
    {
        return false;
    }

    let index = NodeIndex::new(placed);

    edges.iter().any(|edge| {
        if !resolved_edge_options(edge, defaults).animated {
            return false;
        }

        let Some((source, target)) = index.pair(edge) else {
            return false;
        };

        if edge_hidden(edge, source.payload, target.payload) {
            return false;
        }

        let incident_to_drag =
            drag_ids.is_some_and(|ids| ids.contains(&edge.source) || ids.contains(&edge.target));

        match visible {
            None => true,
            Some(rect) => {
                incident_to_drag
                    || (rect_has_area(rect) && edge_overlaps(source.rect, target.rect, rect))
            }
        }
    })
}

/// The timing cap for an `animated_dash_frame_rate` value: a finite
/// positive rate caps at that rate, a zero or negative rate removes the
/// cap (`None`), and a non-finite rate falls back to the default.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the platform timing cap is an f32 frame rate; values the cast cannot represent are corrected by the checks after it"
)]
fn animated_dash_frame_rate_cap(frame_rate: f64) -> Option<f32> {
    if !frame_rate.is_finite() {
        return Some(DEFAULT_ANIMATED_DASH_FRAME_RATE as f32);
    }

    if frame_rate <= 0.0 {
        return None;
    }

    let cap = frame_rate as f32;

    if !cap.is_finite() || cap <= 0.0 {
        // `f64`-finite but not `f32`-representable: fall back (overflow)
        // or uncap (underflow to zero) instead of handing the platform
        // `inf` / `0 Hz`.
        return if cap.is_infinite() {
            Some(DEFAULT_ANIMATED_DASH_FRAME_RATE as f32)
        } else {
            None
        };
    }

    Some(cap)
}

/// The dash offset's keyframes: one period of backward travel, so the
/// dashes move toward the edge's target and the wrap at the period is
/// invisible (the pattern repeats every period). The travel must equal
/// exactly one pattern period for the loop restart to be invisible.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the period is a small positive constant that is exact in f32"
)]
fn dash_keyframes() -> [Keyframe; 2] {
    [
        Keyframe::at(0.0, 0.0),
        Keyframe::at(1.0, -(ANIMATED_DASH_PERIOD as f32)),
    ]
}

/// How the dash keyframes play: linear, repeating until stopped, one
/// period per iteration at the dash speed, capped at `cap` frames per
/// second when `cap` is present.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "period and speed are small positive constants; their quotient times 1000 is the exact period travel time in milliseconds"
)]
fn dash_timing(cap: Option<f32>) -> KeyframeTiming {
    let travel_ms = (ANIMATED_DASH_PERIOD / ANIMATED_DASH_SPEED * 1000.0) as f32;

    let timing = KeyframeTiming::new(travel_ms)
        .easing(Easing::Linear)
        .infinite();

    match cap {
        Some(cap) => timing.frame_rate(cap),
        None => timing,
    }
}

/// The most edges whose paint may run scale-first (see `paint_canvas`):
/// at roughly 4µs of paint replay per painted edge, 256 edges replay in
/// about a millisecond — the dash tick's 30 replays a second stay a few
/// percent of a core, while the compositor layers stay viewport-sized
/// instead of growing the platform's pan-margin layer (a ~140 MB pool
/// at a Retina window). Above the limit the translate-first order lets
/// the platform composite pans and replay the recorded drawing with
/// substituted slot values — measured cheaper per dash tick at that
/// size than replaying this closure (canvas paint stays off the main
/// thread), at the cost of the margin layer.
const MARGIN_FREE_EDGE_LIMIT: usize = 256;

/// Whether `edge_count` edges paint scale-first: see
/// [`MARGIN_FREE_EDGE_LIMIT`].
fn margin_free_paint(edge_count: usize) -> bool {
    edge_count <= MARGIN_FREE_EDGE_LIMIT
}

/// The canvas paint: edges in flow coordinates.
///
/// The canvas paints edges in flow coordinates; its transform follows the
/// same animated values as the node layer, so an edge endpoint and its
/// handle never drift apart.
pub(super) fn paint_canvas(state: &State) -> impl Fn() -> Painter + 'static {
    let paint_hub = state.gestures.hub.clone();
    let paint_defaults = state.gestures.default_edge_options.clone();
    let placed = state.core.placed;
    let edges = state.core.edges;
    let paint_selection = state.core.selection;
    let focused_edge = state.gestures.focused_edge;
    let hovered_edge = state.core.hovered_edge;
    let auto_x = state.viewport.auto_x;
    let auto_y = state.viewport.auto_y;
    let zoom_display = state.viewport.zoom_display;
    let pan_x = state.viewport.pan_x;
    let pan_y = state.viewport.pan_y;
    let gesture_x = state.viewport.gesture_offset_x;
    let gesture_y = state.viewport.gesture_offset_y;
    let default_marker_color = state.gestures.default_marker_color;
    let dash_phase = state.core.dash_phase;
    let elevate_edges_on_select = state.core.elevate_edges_on_select;
    let z_index_mode = state.core.z_index_mode;
    let connection_rule = state.core.props.connection_rule;
    let live_drag = state.gestures.live_drag;
    let owned = state.clone();

    move || {
        // Subscribe to handle measurement so an offset handle's edges repaint
        // when the handle registers, not on the next unrelated commit.
        if let Some(version) = paint_hub.registry().version() {
            let _ = version.get();
        }

        // Read the marker default live, like the labels read their edges,
        // so a prop change repaints markers without a remount.
        let marker_color = default_marker_color.get();

        let visible = owned.visible_rect();
        let stroke = color(tokens::edge_stroke());
        let width = px(tokens::number(tokens::EDGE_WIDTH, 1.0));
        let selected_stroke = color(tokens::color(tokens::EDGE_STROKE_SELECTED, || {
            theme().primary
        }));

        // Borrow the payloads and the selection instead of cloning them: a
        // deep clone of every node and edge per paint would be its largest
        // allocation.
        placed.with(|nodes| {
            edges.with(|edge_list| {
                paint_selection.with(|edge_selection| {
                    live_drag.with(|live| {
                        // This canvas sits at the root; the painter carries
                        // the whole live transform so a native pan repaints it
                        // at its live position instead of freezing. Small
                        // graphs paint scale-first, then the pan over the
                        // zoom: the picture is identical (`zoom*p + pan`
                        // either way), but the painted result keeps
                        // viewport-sized compositor layers instead of
                        // growing a pan-margin layer the platform keeps for
                        // translate-first drawings. `zoom_display` is
                        // clamped to the mount-time zoom limits
                        // (`ZoomRange::try_new` rejects non-positive bounds
                        // and falls back to 0.5–2.0), so the divisor is
                        // always positive. Above `MARGIN_FREE_EDGE_LIMIT`
                        // edges the order flips: the platform then
                        // composites pans and replays the recorded drawing
                        // with substituted slot values, measured cheaper
                        // per dash tick at that size than replaying this
                        // closure, at the cost of the margin layer.
                        let live_x = pan_x.add(&auto_x).add(&gesture_x);
                        let live_y = pan_y.add(&auto_y).add(&gesture_y);
                        let mut painter = Painter::new().line_width(width).stroke_color(stroke);
                        painter = if margin_free_paint(edge_list.len()) {
                            painter
                                .scale(&zoom_display, &zoom_display)
                                .translate(&live_x.div(&zoom_display), &live_y.div(&zoom_display))
                        } else {
                            painter
                                .translate(&live_x, &live_y)
                                .scale(&zoom_display, &zoom_display)
                        };

                        painter = paint_edge_set(
                            painter,
                            edge_list,
                            nodes,
                            visible,
                            &EdgePaint {
                                hub: paint_hub.registry(),
                                defaults: paint_defaults.as_ref(),
                                stroke,
                                width,
                                selected_stroke,
                                marker_fallback: color(tokens::color(tokens::MARKER, || {
                                    theme().muted_foreground
                                }))
                                .into(),
                                default_marker_color: marker_color.as_deref(),
                                focused: focused_edge.get().as_deref(),
                                hovered: hovered_edge.get().as_deref(),
                                dash_offset: if reduce_motion() {
                                    CanvasArg::from(px(0.0))
                                } else {
                                    CanvasArg::from(&dash_phase)
                                },
                                connection_mode: current_connection_mode(connection_rule),
                                elevate: elevate_edges_on_select.get(),
                                mode: z_index_mode.get(),
                                selected: &edge_selection.nodes,
                                layer: EdgeLayer::BelowNodes,
                                offsets: live.as_ref().map(super::gestures::LiveDrag::offsets),
                            },
                        );

                        painter
                    })
                })
            })
        })
    }
}

/// The in-progress connection line, above every layer.
///
/// The line is a preview, so it must never disappear under a container or a
/// node: it starts at a handle and has to reach the pointer, which also makes
/// the drop point read as the line's end. Its geometry is built from animated
/// values, so the platform moves it natively; a state or validity change
/// repaints it.
pub(super) fn paint_preview(state: &State) -> impl Fn() -> Painter + 'static {
    let connection_state = state.gestures.connection_state;
    let conn_x = state.gestures.conn_x;
    let conn_y = state.gestures.conn_y;
    let auto_x = state.viewport.auto_x;
    let auto_y = state.viewport.auto_y;
    let zoom_display = state.viewport.zoom_display;
    let pan_x = state.viewport.pan_x;
    let pan_y = state.viewport.pan_y;
    let gesture_x = state.viewport.gesture_offset_x;
    let gesture_y = state.viewport.gesture_offset_y;
    let line_kind = state.gestures.connection_line_kind;
    let line_style = state.gestures.connection_line_style.clone();
    let line_component = state.gestures.connection_line_component.clone();
    let hub = state.gestures.hub.clone();
    let live_pointer = state.gestures.live_pointer;
    let connection_rule = state.core.props.connection_rule;

    move || {
        // A rule change mid-gesture repaints the snap even with the
        // pointer held still: the tracking tick only writes the pointer
        // when it moves, so subscribe to the rule here as well.
        let _ = connection_rule.get();

        if line_component.is_some() {
            return Painter::new();
        }

        let Some(active) = connection_state.get() else {
            return Painter::new();
        };

        // Snap the built-in line to a valid drop candidate, the same
        // signal the custom line renderer reads: the tracking tick's
        // live pointer resolves through the hub, and a valid snap becomes
        // the correction the animated endpoint carries. Reading
        // `live_pointer` here repaints on each tick; connection gestures
        // always tick (pointer-only when live tracking is off), so the
        // snap resolves in both configurations.
        let correction = live_pointer
            .get()
            .and_then(|point| hub.live_connection_at(point))
            .as_ref()
            .and_then(crate::components::connect::snap_correction);

        // `live_pointer` divides by the committed zoom, the painted
        // endpoint by the animated display zoom: mid-animation the snap
        // trails by that delta and settles at rest.
        let live_x = pan_x.add(&auto_x).add(&gesture_x);
        let live_y = pan_y.add(&auto_y).add(&gesture_y);
        // Scale-first, as in `paint_canvas` for graphs under the edge
        // limit; a single preview line replays for next to nothing at
        // any graph size, so no threshold applies here.
        let painter = Painter::new()
            .scale(&zoom_display, &zoom_display)
            .translate(&live_x.div(&zoom_display), &live_y.div(&zoom_display));

        paint_connection(
            painter,
            &active,
            conn_x.sub(&auto_x),
            conn_y.sub(&auto_y),
            zoom_display,
            line_kind,
            line_style.as_ref(),
            correction,
        )
    }
}

/// The above-nodes paint: edges touching a group's child.
///
/// Edges whose endpoint lives inside a group paint above the nodes, so a
/// group's child never hides its own connections. The layer only mounts
/// when the graph has a sub-flow at all.
pub(super) fn paint_above(state: &State) -> impl Fn() -> Painter + 'static {
    let paint_above_selection = state.core.selection;
    let paint_above_hub = state.gestures.hub.clone();
    let paint_above_defaults = state.gestures.default_edge_options.clone();
    let placed = state.core.placed;
    let edges = state.core.edges;
    let auto_x = state.viewport.auto_x;
    let auto_y = state.viewport.auto_y;
    let pan_x = state.viewport.pan_x;
    let pan_y = state.viewport.pan_y;
    let zoom_display = state.viewport.zoom_display;
    let gesture_x = state.viewport.gesture_offset_x;
    let gesture_y = state.viewport.gesture_offset_y;
    let z_index_mode = state.core.z_index_mode;
    let focused_edge = state.gestures.focused_edge;
    let hovered_edge = state.core.hovered_edge;
    let dash_phase = state.core.dash_phase;
    let elevate_edges_on_select = state.core.elevate_edges_on_select;
    let connection_rule = state.core.props.connection_rule;
    let paint_above_marker_color = state.gestures.default_marker_color;
    let live_drag = state.gestures.live_drag;
    let owned = state.clone();

    move || {
        // A sub-flow edge only lifts itself above the nodes outside `manual`,
        // where the edge's own z-index decides and the layer stays put.
        if z_index_mode.get() == ZIndexMode::Manual {
            return Painter::new();
        }

        if let Some(version) = paint_above_hub.registry().version() {
            let _ = version.get();
        }

        let stroke = color(tokens::edge_stroke());
        let width = px(tokens::number(tokens::EDGE_WIDTH, 1.0));
        let selected_stroke = color(tokens::color(tokens::EDGE_STROKE_SELECTED, || {
            theme().primary
        }));

        // The marker default reads live here too; see `paint_canvas`.
        let marker_color = paint_above_marker_color.get();

        // Borrow the payloads and the selection; see `paint_canvas`.
        placed.with(|nodes| {
            if !nodes.payloads().iter().any(|node| node.parent_id.is_some()) {
                return Painter::new();
            }

            edges.with(|edge_list| {
                paint_above_selection.with(|above_selection| {
                    live_drag.with(|live| {
                        // This canvas sits at the root, above the node layer;
                        // the painter carries the whole live transform so an
                        // above edge follows a pan, an auto-pan and a live
                        // gesture exactly as a node does. Scale-first under
                        // the edge limit, as in `paint_canvas`.
                        let live_x = pan_x.add(&auto_x).add(&gesture_x);
                        let live_y = pan_y.add(&auto_y).add(&gesture_y);
                        let mut painter = Painter::new().line_width(width).stroke_color(stroke);
                        painter = if margin_free_paint(edge_list.len()) {
                            painter
                                .scale(&zoom_display, &zoom_display)
                                .translate(&live_x.div(&zoom_display), &live_y.div(&zoom_display))
                        } else {
                            painter
                                .translate(&live_x, &live_y)
                                .scale(&zoom_display, &zoom_display)
                        };

                        paint_edge_set(
                            painter,
                            edge_list,
                            nodes,
                            owned.visible_rect(),
                            &EdgePaint {
                                hub: paint_above_hub.registry(),
                                defaults: paint_above_defaults.as_ref(),
                                stroke,
                                width,
                                selected_stroke,
                                marker_fallback: color(tokens::color(tokens::MARKER, || {
                                    theme().muted_foreground
                                }))
                                .into(),
                                default_marker_color: marker_color.as_deref(),
                                focused: focused_edge.get().as_deref(),
                                hovered: hovered_edge.get().as_deref(),
                                dash_offset: if reduce_motion() {
                                    CanvasArg::from(px(0.0))
                                } else {
                                    CanvasArg::from(&dash_phase)
                                },
                                connection_mode: current_connection_mode(connection_rule),
                                elevate: elevate_edges_on_select.get(),
                                mode: z_index_mode.get(),
                                selected: &above_selection.nodes,
                                layer: EdgeLayer::AboveNodes,
                                offsets: live.as_ref().map(super::gestures::LiveDrag::offsets),
                            },
                        )
                    })
                })
            })
        })
    }
}

/// The paint canvas's layout: size reports and the initial fit.
///
/// The first layout is the viewport's initialization: report it once, after
/// any initial fit.
pub(super) fn paint_layout(state: &State) -> impl Fn(&Bounds<Points>) + 'static {
    let size = state.core.size;
    let size_controller = state.core.controller.clone();
    let fitted = state.core.fitted;
    let init_done = state.core.init_done;
    let fit_view = state.core.props.fit_view;
    let fit_view_options = state.core.props.fit_view_options;
    let placed = state.core.placed;
    let limits = state.core.limits;
    let viewport = state.viewport.viewport;
    let init_emit = Rc::clone(&state.core.emit);
    let apply = Rc::clone(&state.wiring.apply);
    let apply_animated = Rc::clone(&state.wiring.apply_animated);
    let rest_state = state.clone();

    move |bounds: &Bounds<Points>| {
        let next = (
            f64::from(bounds.size.width.0),
            f64::from(bounds.size.height.0),
        );

        if size.get_untracked() != next {
            size.set(next);

            // A resize repaints the grid from the layer mirror: reassert it
            // at rest while no gesture runs, so the resize commit stream
            // carries mirror=0 even if a pan-end zero is still queued.
            // Idle only: a running pan owns the mirror, and an active box
            // reads the raw scratch this also parks (the touch marquee's
            // free corner, the auto-pan loop's pointer) — zeroing those
            // mid-box would jump the marquee until the next platform move
            // rewrites them absolutely.
            if matches!(
                rest_state.gestures.gesture.get_untracked(),
                super::gestures::Gesture::Idle
            ) {
                super::gestures::rest_pan_values(&rest_state);
            }
        }

        if let Some(handle) = &size_controller {
            handle.with_mut(|flow| flow.set_view_size(next.0, next.1));
        }

        // The first layout is the viewport's initialization: report it once,
        // after any initial fit.
        let announce_init = || {
            if !init_done.replace(true) {
                deferred(
                    &init_emit,
                    NshFlowViewEvent::Init(InitEvent {
                        viewport: viewport.get_untracked(),
                    }),
                );
            }
        };

        if !fitted.with(|done| *done) && fit_view.get_untracked() {
            let options = fit_view_options.get_untracked();
            let nodes_now = placed.get_untracked();
            let include_hidden = options
                .as_ref()
                .and_then(|options| options.include_hidden_nodes)
                .unwrap_or(false);

            if let Some(bounds) = fit_bounds(&nodes_now, include_hidden) {
                let padding = fit_padding(options.as_ref().and_then(|options| options.padding));
                let range = fit_zoom_range(
                    &limits,
                    options.as_ref().and_then(|options| options.min_zoom),
                    options.as_ref().and_then(|options| options.max_zoom),
                );
                let animate = options
                    .as_ref()
                    .and_then(|options| options.animate)
                    .unwrap_or(false);

                if let Some(fitted_viewport) =
                    get_viewport_for_bounds(bounds, next.0, next.1, &range, padding)
                {
                    fitted.with(|done| *done = true);

                    // The same fold the button and gestures use: it writes
                    // through a controller, reports `ViewportChange`, and
                    // settles the layers.
                    if animate {
                        apply_animated(fitted_viewport);
                    } else {
                        apply(fitted_viewport);
                    }
                }
            }
        }

        announce_init();
    }
}

/// Which entry closes a pinch gesture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PinchEndSource {
    /// A `PinchEvent` end phase: carries no cumulative factor.
    Phase,

    /// A `GestureEvent` pinch end: carries the cumulative scale factor.
    Gesture,
}

/// What a pinch end does once the pair is known to be open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PinchEndAction {
    /// Close at the committed viewport: no recompute, no extra apply.
    Finish,

    /// Settle from the start through the cumulative factor, then close.
    Settle,

    /// Resync-if-needed, then close without a final move.
    Cancel,
}

/// Decides a pinch end from its entry, the stepped flag, and the gate.
///
/// `gated` is true when `zoom_on_pinch` is off or the input gate is closed.
/// Both entries cancel when gated. A phase end carries no factor, so it
/// finishes whenever it is allowed — an unstepped phase end means every
/// step was dropped at the epsilon gate or the limit, and the committed
/// viewport already is the correct final. A gesture end settles from the
/// start only when it is allowed and no step applied.
fn pinch_end_action(source: PinchEndSource, stepped: bool, gated: bool) -> PinchEndAction {
    if gated {
        return PinchEndAction::Cancel;
    }

    match source {
        PinchEndSource::Phase => PinchEndAction::Finish,
        PinchEndSource::Gesture => {
            if stepped {
                PinchEndAction::Finish
            } else {
                PinchEndAction::Settle
            }
        }
    }
}

/// The pinch steps: one anchored zoom per move, owned by the phase.
///
/// `PinchEvent` carries its phase: `Start` opens the pair, `Move` applies one
/// clamped zoom around the pointer, and `End` closes from the committed
/// viewport without recomputing. The end routes before the gate checks so a
/// lock landing mid-gesture still balances the pair.
pub(super) fn pinch(state: &State) -> impl Fn(&PinchEvent) + 'static {
    let state = state.clone();

    move |event: &PinchEvent| {
        match event.phase {
            PinchPhase::Start => {
                if !state.core.zoom_on_pinch.get_untracked()
                    || !input_allowed(state.core.interactive, state.core.interactive_prop)
                {
                    return;
                }

                if matches!(
                    state.gestures.gesture.get_untracked(),
                    super::gestures::Gesture::Pinch { .. }
                ) {
                    return;
                }

                // Settle first: a folded auto-pan changes the committed
                // viewport, so the pinch must start from the post-fold state.
                super::gestures::settle_running_gesture(&state, None);
                let current = state.viewport.viewport.get_untracked();
                super::gestures::pairing(&state).open_pinch(current, current);
            }
            PinchPhase::Move => {
                if !state.core.zoom_on_pinch.get_untracked()
                    || !input_allowed(state.core.interactive, state.core.interactive_prop)
                {
                    return;
                }

                // Only a running pinch reports moves: without a `MoveStart`
                // the burst has no pair, as when the start landed while
                // locked.
                if !matches!(
                    state.gestures.gesture.get_untracked(),
                    super::gestures::Gesture::Pinch { .. }
                ) {
                    return;
                }

                let current = state.viewport.viewport.get_untracked();
                let next_zoom = state
                    .core
                    .limits
                    .clamp_zoom(pinch_step_zoom(current.zoom, f64::from(event.delta.0)));

                if (next_zoom - current.zoom).abs() < PINCH_STEP_EPSILON {
                    return;
                }

                let anchor = Point {
                    x: f64::from(event.position.x.0),
                    y: f64::from(event.position.y.0),
                };
                let final_viewport = (state.wiring.apply)(current.zoomed_around(
                    anchor,
                    next_zoom,
                    &state.core.limits,
                ));
                super::gestures::pairing(&state).mark_pinch_stepped();
                super::gestures::pairing(&state).report(final_viewport);
            }
            PinchPhase::End => {
                let super::gestures::Gesture::Pinch { stepped, .. } =
                    state.gestures.gesture.get_untracked()
                else {
                    return;
                };

                let current = state.viewport.viewport.get_untracked();
                let gated = !state.core.zoom_on_pinch.get_untracked()
                    || !input_allowed(state.core.interactive, state.core.interactive_prop);

                match pinch_end_action(PinchEndSource::Phase, stepped, gated) {
                    // The steps already committed the anchored transform:
                    // the end only closes the pair at what is shown.
                    PinchEndAction::Finish => {
                        super::gestures::pairing(&state).finish_pinch(current);
                    }
                    PinchEndAction::Cancel => {
                        // A lock landed mid-gesture. Only native-visual
                        // platforms bind the real zoom source, so only they
                        // can overshoot: elsewhere the resync would emit a
                        // duplicate ViewportChange for an already-committed
                        // viewport.
                        let settled = pinch_cancel_viewport(current, |v| (state.wiring.apply)(v));
                        super::gestures::pairing(&state).cancel_pinch(settled);
                    }
                    PinchEndAction::Settle => {
                        // Unreachable by the decision table (a phase end
                        // carries no factor): close at what is shown rather
                        // than recompute.
                        super::gestures::pairing(&state).finish_pinch(current);
                    }
                }
            }
            _ => {}
        }
    }
}

/// The pinch start announces `MoveStart`, staying balanced with its end.
///
/// A gesture that already opened through a `PinchEvent::Start` phase keeps
/// its pair: the second entry returns before settling anything.
pub(super) fn pinch_start(state: &State) -> impl Fn(&GestureEvent) + 'static {
    let state = state.clone();

    move |_event: &GestureEvent| {
        if matches!(
            state.gestures.gesture.get_untracked(),
            super::gestures::Gesture::Pinch { .. }
        ) {
            return;
        }

        if !state.core.zoom_on_pinch.get_untracked()
            || !input_allowed(state.core.interactive, state.core.interactive_prop)
        {
            return;
        }

        // Settle first: a folded auto-pan changes the committed viewport,
        // so the pinch must start from the post-fold state.
        super::gestures::settle_running_gesture(&state, None);
        let current = state.viewport.viewport.get_untracked();
        super::gestures::pairing(&state).open_pinch(current, current);
    }
}

/// The pinch end closes the pair from what was shown.
///
/// A stepped gesture (per-step events applied) finishes from the committed
/// viewport with no recompute and no extra apply. An unstepped one (a
/// native-visual platform with no per-step events) settles from its start
/// and the gesture's cumulative factor, keeping the pan. A lock landing
/// mid-gesture resyncs the zoom node to the committed viewport, then
/// cancels the pair.
pub(super) fn pinch_end(state: &State) -> impl Fn(&GestureEvent) + 'static {
    let state = state.clone();

    move |event: &GestureEvent| {
        // The gated row of the decision table cancels for both sources; the
        // not-open early return below stays in the caller. `cancel_pinch`
        // stays a no-op when no pinch runs.
        if !state.core.zoom_on_pinch.get_untracked()
            || !input_allowed(state.core.interactive, state.core.interactive_prop)
        {
            // A pinch that started before the lock still reports its end,
            // so the pair stays balanced. Only native-visual platforms bind
            // the real zoom source, so only they can overshoot: elsewhere
            // the resync would emit a duplicate ViewportChange for an
            // already-committed viewport.
            let current = state.viewport.viewport.get_untracked();
            let settled = pinch_cancel_viewport(current, |v| (state.wiring.apply)(v));
            super::gestures::pairing(&state).cancel_pinch(settled);
            return;
        }

        let super::gestures::Gesture::Pinch { start, stepped } =
            state.gestures.gesture.get_untracked()
        else {
            // The pinch began while the canvas was locked, or a `PinchEvent`
            // end already closed it: it never announced a start here, so it
            // reports nothing.
            return;
        };

        match pinch_end_action(PinchEndSource::Gesture, stepped, false) {
            PinchEndAction::Finish => {
                let current = state.viewport.viewport.get_untracked();
                super::gestures::pairing(&state).finish_pinch(current);
            }
            PinchEndAction::Settle => {
                let final_viewport = (state.wiring.apply)(pinch_settled_viewport(
                    start,
                    f64::from(event.value),
                    &state.core.limits,
                ));

                super::gestures::pairing(&state).finish_pinch(final_viewport);
            }
            PinchEndAction::Cancel => {
                // Unreachable (the gate above returned): cancel without a
                // final move rather than recompute.
                let current = state.viewport.viewport.get_untracked();
                let settled = pinch_cancel_viewport(current, |v| (state.wiring.apply)(v));
                super::gestures::pairing(&state).cancel_pinch(settled);
            }
        }
    }
}

/// The edge focus stops: invisible views at each painted midpoint.
///
/// Edges are painted on the canvas, so their focus stops are invisible
/// views at each painted midpoint: Tab reaches them, Space toggles the
/// edge, and the canvas paints a ring around the focused one.
#[expect(clippy::too_many_lines, reason = "one focus stop per painted edge")]
pub(super) fn focus_stops(state: &State) -> AnyElement {
    let edges = state.core.edges;
    let placed = state.core.placed;
    let disable_keyboard_a11y = state.core.disable_keyboard_a11y;
    let edges_focusable = state.core.edges_focusable;
    let aria = state.core.aria;
    let focused_edge = state.gestures.focused_edge;
    let focused_node = state.gestures.focused_node;
    let pointer_focus = state.gestures.pointer_focus;
    let interactive = state.core.interactive;
    let interactive_prop = state.core.interactive_prop;
    let hub = state.gestures.hub.clone();
    let focus_defaults = state.gestures.default_edge_options.clone();
    let connection_rule = state.core.props.connection_rule;
    let elements_selectable = state.core.elements_selectable;
    let multi_selection_key_code = state.core.multi_selection_key_code;
    let edge_controller = state.core.controller.clone();
    let nodes = state.core.nodes;
    let selection = state.core.selection;
    let owned = state.clone();

    dynamic(move || {
        let edge_list = edges.get();
        let node_list = placed.get();
        let visible = owned.visible_rect();
        let mut stops: Vec<AnyElement> = Vec::new();

        if !disable_keyboard_a11y.get() {
            let index = NodeIndex::new(&node_list);
            let connection_mode = current_connection_mode(connection_rule);

            for edge in edge_list.iter() {
                let Some((source, target)) = index.pair(edge) else {
                    continue;
                };

                if !edge_focusable(edge, edges_focusable.get())
                    || source.payload.hidden
                    || target.payload.hidden
                {
                    continue;
                }

                // Copy the gate flags, as in the node island: the
                // focusable closure outlives this iteration and cannot
                // borrow `edge`.
                let stop_hidden = edge.hidden;
                let stop_focusable = edge.focusable;

                // A culled edge has no painted line to focus, so it keeps no
                // stop either.
                if let Some(rect) = visible
                    && (!rect_has_area(rect) || !edge_overlaps(source.rect, target.rect, rect))
                {
                    continue;
                }

                // The stops stay on the committed boxes: a drag owns the
                // pointer, so nothing can focus them mid-gesture, and the
                // commit rebuilds them with the painted edge.
                let Some(routed) = route_edge(
                    edge,
                    &index,
                    hub.registry(),
                    focus_defaults.as_ref(),
                    connection_mode,
                    None,
                ) else {
                    continue;
                };
                let middle = Point {
                    x: routed.path.label_x,
                    y: routed.path.label_y,
                };

                let edge_id = edge.id.clone();
                let focus_id = edge.id.clone();
                let press_id = edge.id.clone();
                let pointer_id = edge.id.clone();
                let label =
                    accessible_label(edge.aria_label.as_deref(), aria.get().edge_label(&edge_id));
                let focus_label = label.clone();
                let edge_role = edge.aria_role.clone();
                let stop_ref = element_ref();
                let press_controller = edge_controller.clone();
                let press_selection = selection;
                let press_selectable =
                    resolved_edge_options(edge, focus_defaults.as_ref()).selectable;
                let press_hidden_edge = edge.hidden;

                stops.push(
                    view()
                        .absolute()
                        .left(nsh_core::element::px(px(middle.x)))
                        .top(nsh_core::element::px(px(middle.y)))
                        .size(nsh_core::element::px(2.0))
                        .key(edge_id)
                        .element_ref(&stop_ref)
                        .focusable(move || {
                            !disable_keyboard_a11y.get_untracked()
                                && gate_open(
                                    stop_hidden,
                                    stop_focusable,
                                    edges_focusable.get_untracked(),
                                )
                        })
                        .role(accessible_role(
                            edge_role.as_deref(),
                            AccessibilityRole::Button,
                        ))
                        .label(label)
                        .focus_visible(|style| {
                            style
                                .outline(nsh_core::element::px(2.0))
                                .outline_color(move || theme().ring)
                                .outline_offset(nsh_core::element::px(1.0))
                        })
                        .on_focus(move |_focused: &()| {
                            let from_pointer = pointer_focused(pointer_focus, &focus_id);
                            if disable_keyboard_a11y.get_untracked() {
                                return;
                            }

                            focused_edge.set(Some(focus_id.clone()));
                            focused_node.set(None);

                            if from_pointer {
                                return;
                            }

                            let spoken = focus_label.clone();
                            announce_for_accessibility(spoken);
                        })
                        .on_press(move |event: &PressEvent| {
                            if !input_allowed(interactive, interactive_prop) {
                                return;
                            }

                            pointer_focus.replace(Some(pointer_id.clone()));
                            stop_ref.focus();

                            if !gate_open(
                                press_hidden_edge,
                                press_selectable,
                                elements_selectable.get_untracked(),
                            ) {
                                return;
                            }

                            if event.clicks == 0 {
                                if disable_keyboard_a11y.get_untracked() {
                                    return;
                                }
                                // Activation toggles the edge like a multi
                                // press, and clears the node half like every
                                // other edge press.
                                let current = press_selection.get_untracked();
                                let next = Selection {
                                    nodes: BTreeSet::new(),
                                    edges: toggle_id(current.edges, press_id.clone()),
                                };

                                apply_selection(
                                    press_controller.as_ref(),
                                    nodes,
                                    edges,
                                    press_selection,
                                    &next,
                                );
                                return;
                            }

                            let multi = multi_modifier(
                                event.modifiers,
                                multi_selection_key_code.get_untracked().as_ref(),
                            );
                            let current = press_selection.get_untracked();
                            let next = if multi {
                                toggle_id(current.edges, press_id.clone())
                            } else {
                                BTreeSet::from([press_id.clone()])
                            };

                            apply_selection(
                                press_controller.as_ref(),
                                nodes,
                                edges,
                                press_selection,
                                &Selection {
                                    nodes: BTreeSet::new(),
                                    edges: next,
                                },
                            );
                        })
                        .into_element(),
                );
            }
        }

        // The layer itself has no size, so it covers nothing: only the stops
        // take presses.
        view().children(stops).into_element()
    })
}

/// The registered edge kinds at their label points.
///
/// A registered edge kind draws its content at the edge's label point; the
/// path, markers and hit stops stay the canvas's own.
pub(super) fn custom_types(state: &State, layer: EdgeLayer) -> AnyElement {
    let registered = state.core.edge_types;
    let edge_list = state.core.edges;
    let node_list = state.core.placed;
    let hub = state.gestures.hub.clone();
    let type_defaults = state.gestures.default_edge_options.clone();
    let connection_rule = state.core.props.connection_rule;
    let live_drag = state.gestures.live_drag;
    let mode = state.core.z_index_mode;
    // The content draws at flow coordinates on a root layer, so it carries
    // the same live transform the node layer does.
    let custom_pan_x = state.viewport.pan_x;
    let custom_pan_y = state.viewport.pan_y;
    let custom_auto_x = state.viewport.auto_x;
    let custom_auto_y = state.viewport.auto_y;
    let custom_gesture_x = state.viewport.gesture_offset_x;
    let custom_gesture_y = state.viewport.gesture_offset_y;
    let custom_zoom = state.viewport.zoom_display;
    let owned = state.clone();

    dynamic(move || {
        let registered = registered.get();

        // A handle that registers at a new place moves the label point this
        // content routes to; rerun when its measurement lands.
        if let Some(version) = hub.registry().version() {
            let _ = version.get();
        }

        let mut items: Vec<AnyElement> = Vec::new();

        if !registered.is_empty() {
            let edge_list = edge_list.get();
            let node_list = node_list.get();
            let index = NodeIndex::new(&node_list);
            let live = live_drag.get();
            let visible = owned.visible_rect();
            let mode = mode.get();
            let connection_mode = current_connection_mode(connection_rule);
            let parented = parented_ids(node_list.payloads());

            for edge in edge_list.iter() {
                if !edge_in_layer(layer, edge, &parented, mode) {
                    continue;
                }

                let Some(name) = edge.edge_type.as_deref() else {
                    continue;
                };
                let Some(entry) = registered.iter().rev().find(|entry| entry.kind == name) else {
                    continue;
                };

                let Some((source, target)) = index.pair(edge) else {
                    continue;
                };

                if edge_hidden(edge, source.payload, target.payload) {
                    continue;
                }

                // Both endpoints must render, like the painted edge; an
                // edge incident to the dragged set keeps its registered
                // content while the drag carries it.
                let incident_to_drag = live.as_ref().is_some_and(|drag| {
                    drag.ids.contains(&edge.source) || drag.ids.contains(&edge.target)
                });

                if !incident_to_drag
                    && let Some(rect) = visible
                    && (!rect_has_area(rect) || !edge_overlaps(source.rect, target.rect, rect))
                {
                    continue;
                }

                let Some(routed) = route_edge(
                    edge,
                    &index,
                    hub.registry(),
                    type_defaults.as_ref(),
                    connection_mode,
                    live.as_ref().map(super::gestures::LiveDrag::offsets),
                ) else {
                    continue;
                };

                items.push(
                    view()
                        .absolute()
                        .left(nsh_core::element::px(px(routed.path.label_x)))
                        .top(nsh_core::element::px(px(routed.path.label_y)))
                        .key(edge.id.clone())
                        .pointer_events(PointerEvents::None)
                        .child(entry.renderer.render(edge.id.clone(), edge.clone()))
                        .into_element(),
                );
            }
        }

        let live_x = custom_pan_x.add(&custom_auto_x).add(&custom_gesture_x);
        let live_y = custom_pan_y.add(&custom_auto_y).add(&custom_gesture_y);

        view()
            .absolute()
            .left(nsh_core::element::px(0.0))
            .top(nsh_core::element::px(0.0))
            .origin_top_left()
            .bind_translate_x(&live_x)
            .bind_translate_y(&live_y)
            .bind_scale(&custom_zoom)
            .pointer_events(PointerEvents::None)
            .children(items)
            .into_element()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn margin_free_paint_caps_at_the_edge_limit() {
        assert!(margin_free_paint(0), "an empty graph paints scale-first");
        assert!(
            margin_free_paint(MARGIN_FREE_EDGE_LIMIT),
            "the limit itself still paints scale-first"
        );
        assert!(
            !margin_free_paint(MARGIN_FREE_EDGE_LIMIT + 1),
            "one past the limit keeps the platform-composited pan"
        );
    }

    #[test]
    fn pinch_end_action_covers_all_eight_cells() {
        use PinchEndAction::{Cancel, Finish, Settle};
        use PinchEndSource::{Gesture, Phase};

        // gated == true (!zoom_on_pinch || !input_allowed): Cancel for both
        // sources, stepped or not.
        for source in [Phase, Gesture] {
            for stepped in [false, true] {
                assert_eq!(
                    pinch_end_action(source, stepped, true),
                    Cancel,
                    "a gated {source:?} end must cancel, stepped={stepped}",
                );
            }
        }

        // A phase end carries no factor: Finish whenever allowed, even
        // unstepped (every step dropped or at the limit means the committed
        // viewport already is the final).
        for stepped in [false, true] {
            assert_eq!(
                pinch_end_action(Phase, stepped, false),
                Finish,
                "an allowed phase end must finish, stepped={stepped}",
            );
        }

        // A gesture end settles from the start only when allowed and unstepped.
        assert_eq!(
            pinch_end_action(Gesture, true, false),
            Finish,
            "an allowed stepped gesture end must finish at the committed viewport",
        );
        assert_eq!(
            pinch_end_action(Gesture, false, false),
            Settle,
            "an allowed unstepped gesture end must settle from the start",
        );
    }

    #[test]
    fn the_dash_timing_travels_one_period_at_the_dash_speed() {
        let timing = dash_timing(Some(30.0));

        assert!(
            (f64::from(timing.duration_ms) - ANIMATED_DASH_PERIOD / ANIMATED_DASH_SPEED * 1000.0)
                .abs()
                < 1e-9,
            "one iteration lasts one dash period of travel: {} ms",
            timing.duration_ms,
        );
        assert_eq!(
            timing.easing,
            Easing::Linear,
            "the march holds a constant speed"
        );
        assert_eq!(
            timing.iterations, None,
            "the animation repeats until stopped",
        );
        assert_eq!(
            timing.frame_rate,
            Some(30.0),
            "a capped timing asks the platform for that rate"
        );
        assert_eq!(timing.direction, PlaybackDirection::Normal);
    }

    #[test]
    fn an_uncapped_dash_timing_asks_for_no_frame_rate() {
        assert_eq!(
            dash_timing(None).frame_rate,
            None,
            "no cap leaves the platform at the display rate",
        );
        assert_eq!(dash_timing(Some(10.0)).frame_rate, Some(10.0));
    }

    #[test]
    fn the_dash_keyframes_travel_one_period_backwards() {
        let frames = dash_keyframes();

        assert_eq!(frames[0].offset, Some(0.0));
        assert_eq!(frames[0].value, 0.0);
        assert_eq!(frames[1].offset, Some(1.0));
        assert!(
            frames[1].value < frames[0].value,
            "the offset end is below its start, so the dashes move toward the target",
        );
        assert!(
            (f64::from(frames[0].value - frames[1].value) - ANIMATED_DASH_PERIOD).abs() < 1e-9,
            "the travel is exactly one dash period: {}",
            frames[1].value,
        );
    }

    #[test]
    fn the_frame_rate_cap_follows_the_prop_rules() {
        assert_eq!(animated_dash_frame_rate_cap(30.0), Some(30.0));
        assert_eq!(animated_dash_frame_rate_cap(10.0), Some(10.0));
        assert_eq!(
            animated_dash_frame_rate_cap(0.0),
            None,
            "zero removes the cap"
        );
        assert_eq!(
            animated_dash_frame_rate_cap(-5.0),
            None,
            "a negative rate removes the cap"
        );
        assert_eq!(
            animated_dash_frame_rate_cap(f64::NAN),
            Some(30.0),
            "NaN falls back to the default rate"
        );
        assert_eq!(
            animated_dash_frame_rate_cap(f64::INFINITY),
            Some(30.0),
            "an infinite rate falls back to the default"
        );
        assert_eq!(
            animated_dash_frame_rate_cap(f64::NEG_INFINITY),
            Some(30.0),
            "a negative infinite rate falls back to the default"
        );
        assert_eq!(
            animated_dash_frame_rate_cap(1e300),
            Some(30.0),
            "a finite rate too large for f32 falls back to the default instead of capping at infinity",
        );
        assert_eq!(
            animated_dash_frame_rate_cap(f64::MIN_POSITIVE),
            None,
            "the smallest positive normal f64 underflows f32 to zero and uncaps, like zero",
        );
        assert_eq!(
            animated_dash_frame_rate_cap(5e-324),
            None,
            "the smallest positive f64 subnormal underflows f32 to zero and uncaps, like zero",
        );
    }

    /// Three sized nodes in a row, for the dash-gate fixtures.
    fn dash_gate_nodes() -> PlacedNodes {
        use crate::bridge::NodeRender;
        use crate::components::flow_view::placement::place_nodes;

        let sized = |id: &str, x: f64, label: &str| NodeRender {
            width: Some(150.0),
            height: Some(56.0),
            ..NodeRender::new(id, x, 0.0, label)
        };

        place_nodes(
            Rc::new(vec![
                sized("a", 0.0, "A"),
                sized("b", 200.0, "B"),
                sized("c", 400.0, "C"),
            ]),
            Point::default(),
        )
    }

    /// An animated edge from `source` to `target`, for the dash-gate tests.
    fn dash_gate_edge(source: &str, target: &str) -> EdgeRender {
        EdgeRender {
            id: format!("{source}-{target}"),
            source: source.to_owned(),
            target: target.to_owned(),
            animated: true,
            ..EdgeRender::default()
        }
    }

    #[test]
    fn the_dash_gate_follows_the_visible_rect() {
        let placed = dash_gate_nodes();
        let animated = [dash_gate_edge("a", "b")];
        // A rect covering a and b, and one far from every node.
        let covering = Rect {
            x: 0.0,
            y: 0.0,
            width: 360.0,
            height: 100.0,
        };
        let faraway = Rect {
            x: 5000.0,
            y: 5000.0,
            width: 100.0,
            height: 100.0,
        };

        assert!(
            dashes_should_run(&animated, &placed, Some(covering), None, false, None),
            "an animated edge inside the visible rect ticks",
        );
        assert!(
            dashes_should_run(&animated, &placed, None, None, false, None),
            "with culling off every unhidden animated edge paints and ticks",
        );
        assert!(
            !dashes_should_run(&animated, &placed, Some(faraway), None, false, None),
            "an animated edge carried offscreen by a pan stops ticking",
        );
        assert!(
            !dashes_should_run(&animated, &placed, Some(Rect::default()), None, false, None),
            "a visible rect without area paints nothing, so nothing ticks",
        );
        assert!(
            !dashes_should_run(&animated, &placed, Some(covering), None, true, None),
            "reduced motion stops the animation",
        );
    }

    #[test]
    fn the_dash_gate_needs_an_edge_that_paints() {
        use crate::bridge::NodeRender;
        use crate::components::flow_view::placement::place_nodes;

        let placed = dash_gate_nodes();
        let animated = [dash_gate_edge("a", "b")];
        let covering = Rect {
            x: 0.0,
            y: 0.0,
            width: 360.0,
            height: 100.0,
        };
        let plain = [EdgeRender {
            animated: false,
            ..animated[0].clone()
        }];

        assert!(
            !dashes_should_run(&plain, &placed, Some(covering), None, false, None),
            "a non-animated edge never ticks",
        );
        assert!(
            !dashes_should_run(&[], &placed, Some(covering), None, false, None),
            "no edges tick nothing",
        );

        let animated_defaults = DefaultEdgeOptions {
            animated: Some(true),
            ..DefaultEdgeOptions::default()
        };

        assert!(
            dashes_should_run(
                &plain,
                &placed,
                Some(covering),
                Some(&animated_defaults),
                false,
                None
            ),
            "an edge animated by the view defaults paints dashes and ticks them",
        );

        let still_defaults = DefaultEdgeOptions {
            animated: Some(false),
            ..DefaultEdgeOptions::default()
        };

        assert!(
            !dashes_should_run(
                &plain,
                &placed,
                Some(covering),
                Some(&still_defaults),
                false,
                None
            ),
            "defaults that do not animate keep a plain edge still",
        );

        let hidden_placed = place_nodes(
            Rc::new(vec![
                NodeRender {
                    width: Some(150.0),
                    height: Some(56.0),
                    ..NodeRender::new("a", 0.0, 0.0, "A")
                },
                NodeRender {
                    width: Some(150.0),
                    height: Some(56.0),
                    hidden: true,
                    ..NodeRender::new("b", 200.0, 0.0, "B")
                },
            ]),
            Point::default(),
        );

        assert!(
            !dashes_should_run(&animated, &hidden_placed, Some(covering), None, false, None),
            "an animated edge to a hidden endpoint does not paint, so it does not tick",
        );

        let hidden_edge = [EdgeRender {
            hidden: true,
            ..animated[0].clone()
        }];

        assert!(
            !dashes_should_run(&hidden_edge, &placed, Some(covering), None, false, None),
            "a hidden animated edge does not tick",
        );
        assert!(
            !dashes_should_run(
                &[dash_gate_edge("a", "missing")],
                &placed,
                None,
                None,
                false,
                None
            ),
            "an animated edge whose endpoint does not resolve does not tick",
        );
    }

    #[test]
    fn the_dash_gate_uses_the_union_box_and_the_drag_bypass() {
        let placed = dash_gate_nodes();
        // Covers a (0..150) fully; c (400..550) sits outside it.
        let covering_a = Rect {
            x: 0.0,
            y: 0.0,
            width: 360.0,
            height: 100.0,
        };
        let faraway = Rect {
            x: 5000.0,
            y: 5000.0,
            width: 100.0,
            height: 100.0,
        };

        assert!(
            dashes_should_run(
                &[dash_gate_edge("a", "c")],
                &placed,
                Some(covering_a),
                None,
                false,
                None
            ),
            "an edge spanning the rect ticks on its union box, not both endpoints",
        );

        let dragged_a: BTreeSet<String> = ["a".to_owned()].into_iter().collect();

        assert!(
            dashes_should_run(
                &[dash_gate_edge("a", "b")],
                &placed,
                Some(faraway),
                None,
                false,
                Some(&dragged_a),
            ),
            "an animated edge a running drag incident to it carries keeps ticking offscreen",
        );
        assert!(
            !dashes_should_run(
                &[dash_gate_edge("a", "b")],
                &placed,
                Some(faraway),
                None,
                false,
                Some(&["c".to_owned()].into_iter().collect::<BTreeSet<String>>()),
            ),
            "a drag incident to neither endpoint does not hold the gate open",
        );
    }

    #[test]
    fn the_gate_starts_stops_and_restarts_only_on_transitions() {
        use DashState::{Running, Stopped};
        use DashTransition::{Keep, Restart, Start, Stop};

        assert_eq!(
            dash_transition(Stopped, false, Some(30.0)),
            Keep,
            "a closed gate staying closed starts nothing",
        );
        assert_eq!(
            dash_transition(Stopped, false, Some(10.0)),
            Keep,
            "a cap change while the gate is closed starts nothing",
        );
        assert_eq!(
            dash_transition(Stopped, true, Some(30.0)),
            Start(Some(30.0)),
            "a closed gate opening starts the animation",
        );
        assert_eq!(
            dash_transition(Stopped, true, None),
            Start(None),
            "an uncapped start carries no cap",
        );
        assert_eq!(
            dash_transition(Running(Some(30.0)), true, Some(30.0)),
            Keep,
            "an open gate with the same cap leaves the animation alone",
        );
        assert_eq!(
            dash_transition(Running(None), true, None),
            Keep,
            "an uncapped run with no cap leaves the animation alone",
        );
        assert_eq!(
            dash_transition(Running(Some(30.0)), true, Some(10.0)),
            Restart(Some(10.0)),
            "a cap change while running restarts with the new timing",
        );
        assert_eq!(
            dash_transition(Running(Some(30.0)), true, None),
            Restart(None),
            "removing the cap while running restarts uncapped",
        );
        assert_eq!(
            dash_transition(Running(None), true, Some(30.0)),
            Restart(Some(30.0)),
            "adding a cap while running restarts capped",
        );
        assert_eq!(
            dash_transition(Running(Some(30.0)), false, Some(30.0)),
            Stop,
            "a closing gate stops the animation",
        );
        assert_eq!(
            dash_transition(Running(None), false, None),
            Stop,
            "a closing gate stops an uncapped animation",
        );
    }

    #[test]
    fn unrelated_edges_writes_do_not_restart_a_running_animation() {
        // The effect reruns on every edges write; while the gate and the
        // cap stay the same those reruns must not restart the animation,
        // or each one would snap the dash phase back to zero.
        let mut state = DashState::Stopped;
        let mut starts = 0;
        let mut restarts = 0;

        for _ in 0..5 {
            match dash_transition(state, true, Some(30.0)) {
                DashTransition::Start(cap) => {
                    starts += 1;
                    state = DashState::Running(cap);
                }
                DashTransition::Restart(cap) => {
                    restarts += 1;
                    state = DashState::Running(cap);
                }
                DashTransition::Stop => state = DashState::Stopped,
                DashTransition::Keep => {}
            }
        }

        assert_eq!(
            starts, 1,
            "five open-gate readings start the animation once"
        );
        assert_eq!(
            restarts, 0,
            "unrelated writes at the same cap never restart it"
        );
        assert_eq!(state, DashState::Running(Some(30.0)));
    }

    /// A host that starts the production dash animation on a value and
    /// reads it back twice, a quarter second apart, into a readout.
    #[component]
    fn DashAdvanceHost() -> impl IntoElement {
        let value = animated_value(0.0);
        let readout = signal("pending".to_owned());

        value.keyframes(dash_keyframes(), dash_timing(Some(30.0)));

        let reader = value;
        let out = readout;
        spawn(async move {
            let first = reader.value().await;
            timer(std::time::Duration::from_millis(250)).await;
            let second = reader.value().await;

            out.set(format!("{first:.2}->{second:.2}"));
        });

        view().child(text(move || readout.get()))
    }

    #[test]
    fn the_dash_animation_advances_its_value_backwards() -> Result<(), String> {
        use nsh_engine::{EngineConfig, Root};
        use nsh_testing::Headless;

        let mut app = Headless::start(EngineConfig::new(Root::of::<DashAdvanceHost>()))
            .map_err(|error| error.to_string())?;

        app.wait_for("pending")?;
        app.wait(std::time::Duration::from_secs(2))?;
        app.wait_for_gone("pending", std::time::Duration::from_secs(10))?;

        let seen = app.screen().texts().join(" | ");

        if !seen.contains("->") {
            return Err(format!("the readout never landed: {seen}"));
        }

        let values: Vec<f64> = seen
            .split("->")
            .filter_map(|part| part.trim().trim_matches('"').parse().ok())
            .collect();

        if values.len() < 2 {
            return Err(format!("the readout did not carry two values: {seen}"));
        }

        if values[1] >= values[0] {
            return Err(format!(
                "the offset must travel backwards (0 toward -period): {seen}"
            ));
        }

        if values[0] - values[1] < 1.0 {
            return Err(format!(
                "a quarter second at the dash speed moves at least a point: {seen}"
            ));
        }

        Ok(())
    }

    /// A host that drives the production transition helper through Start,
    /// Stop and Restart on one value, reading it back at each stage.
    #[component]
    fn DashTransitionHost() -> impl IntoElement {
        let value = animated_value(0.0);
        let readout = signal("pending".to_owned());

        let worker = value;
        let out = readout;
        spawn(async move {
            apply_dash_transition(worker, DashTransition::Start(Some(30.0)));
            let first = worker.value().await;

            timer(std::time::Duration::from_millis(250)).await;
            let running = worker.value().await;

            apply_dash_transition(worker, DashTransition::Stop);
            let stopped = worker.value().await;

            timer(std::time::Duration::from_millis(250)).await;
            let frozen = worker.value().await;

            apply_dash_transition(worker, DashTransition::Restart(Some(10.0)));

            // The read queued right after Restart still answers the
            // stopped value (the new program applies on the next frame
            // tick), so poll until the reset to the first keyframe shows.
            let mut restarted = worker.value().await;
            let mut tries = 0;
            while restarted <= stopped + 1.0 && tries < 20 {
                timer(std::time::Duration::from_millis(30)).await;
                restarted = worker.value().await;
                tries += 1;
            }

            timer(std::time::Duration::from_millis(250)).await;
            let again = worker.value().await;

            out.set(format!(
                "a={first:.2} b={running:.2} c={stopped:.2} d={frozen:.2} e={restarted:.2} f={again:.2}"
            ));
        });

        view().child(text(move || readout.get()))
    }

    #[test]
    fn dash_transitions_start_freeze_and_restart_the_value() -> Result<(), String> {
        use nsh_engine::{EngineConfig, Root};
        use nsh_testing::Headless;

        let mut app = Headless::start(EngineConfig::new(Root::of::<DashTransitionHost>()))
            .map_err(|error| error.to_string())?;

        app.wait_for("pending")?;
        app.wait(std::time::Duration::from_secs(2))?;
        app.wait_for_gone("pending", std::time::Duration::from_secs(10))?;

        let seen = app.screen().texts().join(" | ");

        let values: Vec<f64> = seen
            .split_whitespace()
            .filter_map(|token| token.split('=').nth(1))
            .filter_map(|part| part.trim().trim_matches('"').parse().ok())
            .collect();

        if values.len() != 6 {
            return Err(format!(
                "the readout did not carry six stage values: {seen}"
            ));
        }

        let [first, running, stopped, frozen, restarted, again] = values[..] else {
            return Err(format!("the stage values did not split: {seen}"));
        };

        // Every sampled offset stays inside one period of backward travel
        // (two-decimal rounding can put the wrap instant a hair outside).
        for value in &values {
            if *value < -ANIMATED_DASH_PERIOD - 0.011 || *value > 0.011 {
                return Err(format!(
                    "sampled offset {value} escapes [-period, 0]: {seen}"
                ));
            }
        }

        if running >= first - 1.0 {
            return Err(format!(
                "Start must advance the offset backwards over a quarter second: {seen}"
            ));
        }

        if (frozen - stopped).abs() > 1e-9 {
            return Err(format!(
                "Stop must freeze the offset across a quarter second: {seen}"
            ));
        }

        // Restart begins again from the first keyframe: the first sampled
        // value after it (polled in the host until it moves) is back near
        // zero — above the stopped value by more than a point and within
        // a couple of points of zero — then advances again. A frozen
        // value would still equal `stopped`, and the old program
        // continuing would only move further negative.
        if restarted <= stopped + 1.0 || restarted < -4.01 {
            return Err(format!(
                "Restart must return the offset near zero before advancing again: {seen}"
            ));
        }

        if again >= restarted - 1.0 {
            return Err(format!(
                "the restarted animation must advance backwards again: {seen}"
            ));
        }

        Ok(())
    }
}
