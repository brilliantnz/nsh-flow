//! The edge layer of the flow view.
//!
//! This module paints the edges below and above the nodes, ticks the dash
//! phase of animated edges, lays the paint canvas out (reporting the size
//! and running the initial fit), routes the pinch zoom the painted layers
//! follow, and draws the keyboard focus stops and the registered edge kinds
//! at their label points.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use nsh_base::theme;
use nsh_core::prelude::*;

use crate::bridge::{EdgeRender, InitEvent, ZIndexMode};
use crate::components::geom::px;
use crate::components::tokens;
use crate::core::viewport::{Point, fit_padding, fit_zoom_range, get_viewport_for_bounds};

use super::super::emit::deferred;
use super::super::focus::pointer_focused;
use super::super::input::multi_modifier;
use super::super::paint::{paint_connection, paint_edge_set};
use super::super::payload::{accessible_label, accessible_role, edge_focusable, edge_hidden};
use super::super::placement::{
    EdgeLayer, EdgePaint, NodeIndex, edge_in_layer, edge_overlaps, fit_bounds, parented_ids,
    rect_has_area, resolved_edge_options, route_edge,
};
use super::super::selection::{Selection, apply_selection, toggle_id};
use super::super::viewport_ops::{PINCH_STEP_EPSILON, pinch_settled_viewport, pinch_step_zoom};
use super::super::{
    ANIMATED_DASH_MAX_STEP, ANIMATED_DASH_PERIOD, ANIMATED_DASH_SPEED, NshFlowViewEvent,
    input_allowed,
};
use super::State;
use super::listeners::current_connection_mode;
use super::viewport::pinch_cancel_viewport;

/// Ticks the dash phase while an animated edge exists.
///
/// Animated edges march their dashes: a phase signal advances once per
/// display frame, only while an animated edge exists and the user accepts
/// motion.
pub(super) fn register_dash(state: &State) {
    let ticking_edges = state.core.edges;
    let dash_phase = state.core.dash_phase;
    let generation = Rc::new(Cell::new(0_u64));

    effect(move || {
        let current = generation.get().wrapping_add(1);
        generation.set(current);

        if !dashes_should_run(&ticking_edges.get(), reduce_motion()) {
            return;
        }

        let loop_generation = Rc::clone(&generation);

        // Spawned inside the effect: the effect's owner cancels the task on a
        // rerun or an unmount, and the generation ends a task that already
        // awaited its frame.
        spawn(async move {
            let mut previous = nsh_core::time::Instant::now();

            loop {
                let now = next_frame().await;

                // A newer effect run or a lock owns the phase now.
                if loop_generation.get() != current || reduce_motion() {
                    break;
                }

                let step = dash_step(now.saturating_duration_since(previous));
                previous = now;

                if let Some(step) = step {
                    dash_phase.update(|phase| {
                        *phase = advance_dash(*phase, step);
                    });
                }
            }
        });

        // A task the owner does not cancel may have awaited a frame; the bump
        // ends it before it writes a stale phase. Only the run that is still
        // current may bump, so a late cleanup cannot stop a newer run.
        let stop = Rc::clone(&generation);
        cleanup(move || {
            if stop.get() == current {
                stop.set(current.wrapping_add(1));
            }
        });
    });
}

/// Whether the dash loop should run: an animated edge exists and the user
/// accepts motion.
fn dashes_should_run(edges: &[EdgeRender], reduce_motion: bool) -> bool {
    !reduce_motion && edges.iter().any(|edge| edge.animated)
}

/// The phase step for a frame `elapsed` long, or `None` when the clock did
/// not move.
fn dash_step(elapsed: std::time::Duration) -> Option<f64> {
    let seconds = elapsed.as_secs_f64();

    if seconds <= 0.0 {
        return None;
    }

    Some((seconds * ANIMATED_DASH_SPEED).min(ANIMATED_DASH_MAX_STEP))
}

/// The phase advanced by `step`, wrapped at the pattern's period.
fn advance_dash(phase: f64, step: f64) -> f64 {
    let next = phase + step;

    if next.is_finite() {
        next.rem_euclid(ANIMATED_DASH_PERIOD)
    } else {
        0.0
    }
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
        // deep clone of every node and edge per paint was the tick's largest
        // allocation.
        placed.with(|nodes| {
            edges.with(|edge_list| {
                paint_selection.with(|edge_selection| {
                    live_drag.with(|live| {
                        // This canvas sits at the root; the painter carries
                        // the whole live transform so a native pan repaints it
                        // at its live position instead of freezing.
                        let live_x = pan_x.add(&auto_x).add(&gesture_x);
                        let live_y = pan_y.add(&auto_y).add(&gesture_y);
                        let mut painter = Painter::new()
                            .line_width(width)
                            .stroke_color(stroke)
                            .translate(&live_x, &live_y)
                            .scale(&zoom_display, &zoom_display);

                        painter = paint_edge_set(
                            painter,
                            edge_list,
                            nodes,
                            visible,
                            EdgePaint {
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
                                    0.0
                                } else {
                                    dash_phase.get()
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
        let painter = Painter::new()
            .translate(&live_x, &live_y)
            .scale(&zoom_display, &zoom_display);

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
                        // gesture exactly as a node does.
                        let live_x = pan_x.add(&auto_x).add(&gesture_x);
                        let live_y = pan_y.add(&auto_y).add(&gesture_y);
                        let painter = Painter::new()
                            .line_width(width)
                            .stroke_color(stroke)
                            .translate(&live_x, &live_y)
                            .scale(&zoom_display, &zoom_display);

                        paint_edge_set(
                            painter,
                            edge_list,
                            nodes,
                            owned.visible_rect(),
                            EdgePaint {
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
                                    0.0
                                } else {
                                    dash_phase.get()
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

                let focus_gates = edge.clone();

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
                                && edge_focusable(&focus_gates, edges_focusable.get_untracked())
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

                            if press_hidden_edge
                                || !press_selectable.unwrap_or(elements_selectable.get_untracked())
                            {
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

                if let Some(rect) = visible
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
    fn a_frame_advances_the_phase_by_the_normalized_speed() {
        let frame = std::time::Duration::from_secs_f64(1.0 / 60.0);
        let step = dash_step(frame).expect("a frame moves the clock");

        assert!((step - ANIMATED_DASH_SPEED / 60.0).abs() < 1e-6);
        assert_eq!(dash_step(std::time::Duration::ZERO), None);
        assert_eq!(
            dash_step(std::time::Duration::from_secs(1)),
            Some(ANIMATED_DASH_MAX_STEP),
            "a stalled frame does not jump the pattern",
        );
    }

    #[test]
    fn the_speed_does_not_depend_on_the_frame_rate() {
        let slow = dash_step(std::time::Duration::from_secs_f64(1.0 / 30.0)).expect("30 Hz");
        let fast = dash_step(std::time::Duration::from_secs_f64(1.0 / 60.0)).expect("60 Hz");

        assert!(
            (slow * 30.0 - fast * 60.0).abs() < 1e-6,
            "one second advances the same phase at either rate",
        );
    }

    #[test]
    fn the_phase_wraps_at_the_period() {
        assert!((advance_dash(9.5, 1.0) - 0.5).abs() < 1e-9);
        assert_eq!(advance_dash(0.0, 0.0), 0.0);
        assert_eq!(advance_dash(f64::NAN, 1.0), 0.0);
    }

    #[test]
    fn the_loop_needs_an_animated_edge_and_motion() {
        let plain = [EdgeRender::default()];
        let animated = [EdgeRender {
            animated: true,
            ..EdgeRender::default()
        }];

        assert!(!dashes_should_run(&[], false));
        assert!(!dashes_should_run(&plain, false));
        assert!(dashes_should_run(&animated, false));
        assert!(
            !dashes_should_run(&animated, true),
            "reduced motion stops the loop"
        );
    }
}
