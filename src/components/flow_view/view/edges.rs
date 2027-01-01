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

use rustc_hash::FxHashMap;

use nsh_base::theme;
use nsh_core::prelude::*;

use crate::bridge::{DefaultEdgeOptions, EdgeRender, FitViewOptions, InitEvent, ZIndexMode};
use crate::components::geom::px;
use crate::components::tokens;
use crate::core::viewport::{
    Point, Rect, Viewport, ZoomRange, fit_padding, fit_zoom_range, get_viewport_for_bounds,
};

use super::super::emit::deferred;
use super::super::focus::{clear_pointer_focus, follow_focus, pointer_focused};
use super::super::input::multi_modifier;
use super::super::paint::{
    TransformOrder, edge_lod_hides, live_transform, paint_connection, paint_edge_set,
};
use super::super::payload::{accessible_label, accessible_role, edge_focusable, gate_open};
use super::super::placement::{
    EdgeLayer, EdgePaint, EdgeVisibilitySet, PlacedNodes, RoutedEdge, fit_bounds,
    resolved_edge_options,
};
use super::super::selection::{Selection, apply_selection, toggle_id};
use super::super::viewport_ops::{PINCH_STEP_EPSILON, pinch_settled_viewport, pinch_step_zoom};
use super::super::{
    ANIMATED_DASH_PERIOD, ANIMATED_DASH_SPEED, CanvasArg, DEFAULT_ANIMATED_DASH_FRAME_RATE,
    NshFlowViewEvent, input_allowed,
};
use super::State;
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
/// The gate follows painted visibility and the sub-pixel LOD (see
/// [`dashes_should_run`]): the effect therefore also subscribes to the
/// placed nodes, to the shared visibility derivation (which carries the
/// same visible rectangle the paint closures read), to the live drag behind
/// paint's incident bypass, and to the LOD memo. While the LOD is active it
/// additionally tracks the selection, hovered edge and keyboard focus so a
/// highlighted edge keeps ticking; a pan, zoom or cull change that carries
/// the last painted animated edge offscreen stops the tick, and carrying it
/// back on restarts it.
/// The effect writes only the dash animation's start and stop, never a
/// signal it reads, so it cannot loop.
pub(super) fn register_dash(state: &State) {
    let gated_edges = state.core.edges;
    let placed = state.core.placed;
    let live_drag = state.gestures.live_drag;
    let visibility = state.edge_visibility;
    let defaults = state.gestures.default_edge_options.clone();
    let frame_rate = state.core.props.animated_dash_frame_rate;
    let dash = state.core.dash_phase;
    let lod = state.edge_lod_elide;
    let selection = state.core.selection;
    let hovered_edge = state.core.hovered_edge;
    let focused_edge = state.gestures.focused_edge;
    let focus_visible = state.gestures.focus_visible;
    let running = Rc::new(Cell::new(DashState::Stopped));
    let effect_running = Rc::clone(&running);

    effect(move || {
        // Subscription parity with the derivation this gate used to run
        // itself: the placed snapshot is still read tracked, so a placed
        // write reruns the gate even when the shared derivation value is
        // unchanged; the derivation carries the rectangle, so a rectangle
        // write reruns the gate through the memo read below. The drag and
        // frame-rate reads keep their own subscriptions, as before.
        let _placed_snapshot = placed.get();
        let derived = visibility.get();
        let drag = live_drag.get();
        let subpixel_elide = lod.get();
        let (selected_edges, hovered, focused) = if subpixel_elide {
            let hovered = hovered_edge.get();
            let focused = focused_edge.get();
            let focus_shown = focus_visible.get();

            (
                selection.get().edges,
                hovered,
                if focus_shown { focused } else { None },
            )
        } else {
            (BTreeSet::new(), None, None)
        };
        let run = dashes_should_run(
            &gated_edges.get(),
            &derived,
            defaults.as_ref(),
            reduce_motion(),
            drag.as_ref().map(|drag| drag.ids.as_ref()),
            subpixel_elide,
            &selected_edges,
            hovered.as_deref(),
            focused.as_deref(),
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
/// "Would paint" is the paint cull of `paint_edge_set` minus its layer
/// split (the dash value is shared by both edge canvases, so an animated
/// edge counts whichever layer paints it): the shared visibility
/// derivation shows it (endpoints placed, not hidden, inside the visible
/// rectangle when culling is on), and the shared LOD predicate
/// [`edge_lod_hides`] does not hide it (selected, hovered, keyboard-focused,
/// drag-incident and marked edges always pass). With culling off and the
/// LOD off every unhidden animated edge paints, so the gate opens. A
/// visible rectangle without area paints nothing, matching the paint cull.
/// The drag-incident bypass is mirrored via `drag_ids` over the stored
/// classification. One deliberate exclusion remains: handle routing — an
/// edge whose handles have not registered yet paints nothing while the gate
/// still ticks, a harmless over-tick that keeps the hub registry version out
/// of the gate.
#[expect(
    clippy::too_many_arguments,
    reason = "mirrors the paint predicate's selection, focus, drag and LOD inputs"
)]
fn dashes_should_run(
    edges: &[EdgeRender],
    visibility: &EdgeVisibilitySet,
    defaults: Option<&DefaultEdgeOptions>,
    reduce_motion: bool,
    drag_ids: Option<&BTreeSet<String>>,
    subpixel_elide: bool,
    selected_edges: &BTreeSet<String>,
    hovered: Option<&str>,
    focused: Option<&str>,
) -> bool {
    if reduce_motion {
        return false;
    }

    // One pass over the shared classifications: an edge ticks when its
    // classification shows it, paint resolves it animated and the sub-pixel
    // LOD does not hide it (the edge's own flag over the view defaults, so
    // a default-animated edge that paints its dashes also ticks them).
    // Routing-free by design: markers resolve through the static options,
    // never a routed endpoint, so an animated edge whose handles have not
    // registered yet still over-ticks.
    edges
        .iter()
        .zip(visibility.edges.iter())
        .any(|(edge, entry)| {
            if !entry.shown(edge, drag_ids) {
                return false;
            }

            let resolved = resolved_edge_options(edge, defaults);

            if !resolved.animated {
                return false;
            }

            let marked = resolved.marker_start.is_some() || resolved.marker_end.is_some();

            !edge_lod_hides(
                edge,
                marked,
                subpixel_elide,
                selected_edges,
                hovered,
                focused,
                drag_ids,
            )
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

/// How the dash keyframes play: repeating until stopped, one period per
/// iteration at the dash speed.
///
/// Uncapped, the offset travels linearly. Capped, it travels in steps:
/// the value holds each step until the next cap boundary, then jumps, so
/// at the cap instants it reads exactly what the linear travel reads
/// there, and only the between-boundary samples differ (held instead of
/// interpolated). The platform is also asked for the stepped rate, so a
/// window whose only motion is this march sleeps its display link to the
/// cap instead of waking it every refresh for held frames. The platform
/// folds that request with what else wants frames: any uncapped
/// animation, JS frame request, frame callback or queued batch raises
/// the window to the rate it needs.
/// Caps above ~241 fps (more than [`MAX_DASH_STEPS`] steps per iteration)
/// step faster than common display rates draw frames, so they play
/// linearly at the display rate instead.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "period and speed are small positive constants; their quotient times 1000 is the exact period travel time in milliseconds"
)]
fn dash_timing(cap: Option<f32>) -> KeyframeTiming {
    let travel_ms = (ANIMATED_DASH_PERIOD / ANIMATED_DASH_SPEED * 1000.0) as f32;
    let steps = cap.and_then(dash_steps);

    let easing = steps.map_or(Easing::Linear, |steps| {
        Easing::Steps(steps, StepPosition::JumpEnd)
    });
    let timing = KeyframeTiming::new(travel_ms).easing(easing).infinite();

    match steps {
        Some(steps) => timing.frame_rate(dash_step_rate(steps)),
        None => timing,
    }
}

/// The display-link rate that renders `steps` distinct holds of one dash
/// iteration per second: the iteration lasts `period / speed` seconds.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "steps is clamped to 1..=MAX_DASH_STEPS, so steps times the exact rational iteration rate is exact in f32"
)]
fn dash_step_rate(steps: u32) -> f32 {
    (f64::from(steps) * ANIMATED_DASH_SPEED / ANIMATED_DASH_PERIOD) as f32
}

/// The most steps one dash iteration may hold: 120 steps per 500 ms
/// iteration is 240 steps a second, past common display rates, so a
/// higher cap steps on (nearly) every drawn frame exactly like the
/// linear travel does.
const MAX_DASH_STEPS: u32 = 120;

/// The step count for a `cap` in frames per second: one step per cap
/// tick, so the iteration (`period / speed` seconds long) holds
/// `round(cap * period / speed)` steps. The average speed never
/// depends on the count — every iteration still travels one period in
/// the same time — only the stepping granularity does, and a fractional
/// cap rounds to the nearest step count. `None` (play linearly) for a
/// non-finite or non-positive cap, which the prop helper already
/// normalizes away, and for a count above [`MAX_DASH_STEPS`]. Below one
/// step per iteration the count clamps to one, so the effective floor
/// is two changes a second.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "the count is clamped to 1..=MAX_DASH_STEPS before the cast, so it is exact in u32, and the ceiling itself is exact in f32"
)]
fn dash_steps(cap: f32) -> Option<u32> {
    if !cap.is_finite() || cap <= 0.0 {
        return None;
    }

    let steps = (cap * (ANIMATED_DASH_PERIOD / ANIMATED_DASH_SPEED) as f32).round();

    if steps > MAX_DASH_STEPS as f32 {
        return None;
    }

    Some(steps.max(1.0) as u32)
}

/// The most edges whose paint may run scale-first (see `edge_paint_canvas`):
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

/// One edge paint canvas: the edges below the nodes, or the edges reaching
/// into a group above them.
///
/// The canvas paints edges in flow coordinates under the live viewport
/// transform ([`live_transform`]), so an edge endpoint and its handle never
/// drift apart, and a native pan repaints it at its live position instead
/// of freezing. Token, stroke, marker and dash resolution are read live on
/// every replay — the same signals the two canvases this replaces read
/// (order normalized to marker-first); the dash offset is the one shared
/// `dash_phase` value for animated edges, constant zero under reduced motion.
///
/// `layer` is the parametric difference. The layer above the nodes paints
/// only edges touching a group's child, only once the graph has a sub-flow
/// at all, and never in `manual` mode (where every edge paints below,
/// ordered by its own z-index). Its `manual` guard runs before anything
/// else is read, and its sub-flow guard before the memo, edge and drag
/// reads, so a guarded replay subscribes to nothing past the guard it
/// stopped at. The layer below paints every other edge unguarded.
///
/// Routing, visibility and paint z come from the shared memos: this
/// closure tracks those memos (whose own keys are the placed generation,
/// edges, hub version, mode, elevate and selection) plus the drag for
/// the incident bypass and the focus/hover signals for styling. Handle
/// registration repaints through the routed memo's version key, exactly
/// as the direct version read did.
pub(super) fn edge_paint_canvas(state: &State, layer: EdgeLayer) -> impl Fn() -> Painter + 'static {
    // The folded live generation, read only for the sub-flow guard: the
    // routed memo already keys on it for the routes themselves.
    let placed = state.live_placed;
    let edges = state.core.edges;
    let routed_edges = state.routed_edges;
    let visibility = state.edge_visibility;
    let paint_z = state.paint_z;
    let edge_lod_elide = state.edge_lod_elide;
    let paint_selection = state.core.selection;
    let focused_edge = state.gestures.focused_edge;
    let focus_visible = state.gestures.focus_visible;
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
    let z_index_mode = state.core.z_index_mode;
    let live_drag = state.gestures.live_drag;

    move || {
        // A sub-flow edge only lifts itself above the nodes outside `manual`,
        // where the edge's own z-index decides and this layer stays put.
        let mode = z_index_mode.get();
        if layer == EdgeLayer::AboveNodes && mode == ZIndexMode::Manual {
            return Painter::new();
        }

        // Read the marker default live, like the labels read their edges,
        // so a prop change repaints markers without a remount.
        let marker_color = default_marker_color.get();

        let stroke = color(tokens::edge_stroke());
        let width = px(tokens::number(tokens::EDGE_WIDTH, 1.0));
        let selected_stroke = color(tokens::color(tokens::EDGE_STROKE_SELECTED, || {
            theme().primary
        }));

        // The above-nodes layer paints nothing until the graph has a
        // sub-flow; the guard runs before the memo and edge reads below,
        // and a guarded replay subscribes to no edge, memo or drag state.
        if layer == EdgeLayer::AboveNodes && !placed.get().has_subflow() {
            return Painter::new();
        }

        let routed = routed_edges.get();
        let classified = visibility.get();
        let z = paint_z.get();
        let edge_selection = paint_selection.get();
        let edge_list = edges.get();
        let live = live_drag.get();
        let subpixel_elide = edge_lod_elide.get();

        // This canvas sits at the root; the painter carries the whole
        // live transform so a native pan repaints it at its live position
        // instead of freezing. The order follows `margin_free_paint`
        // over every edge in the graph (both layers decide by the same
        // total): under the limit the picture paints scale-first, above
        // it translate-first — see `MARGIN_FREE_EDGE_LIMIT`.
        // `zoom_display` is clamped to the mount-time zoom limits
        // (`ZoomRange::try_new` rejects non-positive bounds and falls
        // back to 0.5–2.0), so the divisor in the scale-first spelling
        // is always positive.
        let live_x = pan_x.add(&auto_x).add(&gesture_x);
        let live_y = pan_y.add(&auto_y).add(&gesture_y);
        let painter = Painter::new().line_width(width).stroke_color(stroke);
        let painter = live_transform(
            painter,
            &live_x,
            &live_y,
            &zoom_display,
            if margin_free_paint(edge_list.len()) {
                TransformOrder::ScaleFirst
            } else {
                TransformOrder::TranslateFirst
            },
        );

        // A pointer press focuses the edge so keys and pointer agree, but
        // the focus ring is for keyboard/assistive focus (`:focus-visible`).
        let focused_id = focused_edge.get();
        let focus_shown = focus_visible.get();

        paint_edge_set(
            painter,
            &edge_list,
            &EdgePaint {
                stroke,
                width,
                selected_stroke,
                focus_ring: color(theme().ring),
                marker_fallback: color(tokens::color(tokens::MARKER, || theme().muted_foreground))
                    .into(),
                default_marker_color: marker_color.as_deref(),
                focused: focused_id.as_deref().filter(|_| focus_shown),
                hovered: hovered_edge.get().as_deref(),
                dash_offset: if reduce_motion() {
                    CanvasArg::from(px(0.0))
                } else {
                    CanvasArg::from(&dash_phase)
                },
                mode,
                selected_edges: &edge_selection.edges,
                subpixel_elide,
                layer,
                drag_ids: live.as_ref().map(|drag| drag.ids.as_ref()),
            },
            &routed,
            &classified,
            &z,
        )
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
    let line_style = state.gestures.connection_line_style;
    let line_component = state.gestures.connection_line_component;
    let hub = state.gestures.hub.clone();
    let live_pointer = state.gestures.live_pointer;
    let connection_rule = state.core.props.connection_rule;

    move || {
        // A rule change mid-gesture repaints the snap even with the
        // pointer held still: the tracking tick only writes the pointer
        // when it moves, so subscribe to the rule here as well.
        let _ = connection_rule.get();

        // The line props read live per replay: a prop change mid-gesture
        // repaints the line in the new kind/style (or hands it to the
        // custom renderer) instead of finishing the gesture frozen.
        if line_component.get().is_some() {
            return Painter::new();
        }
        let line_kind = line_kind.get();
        let line_style = line_style.get();

        let Some(active) = connection_state.get() else {
            return Painter::new();
        };

        // Snap the built-in line to a valid drop candidate, the same
        // signal the custom line renderer reads: the tracking tick's
        // live pointer resolves through the hub, and a locked target
        // pins the line's free end to its anchor. Reading
        // `live_pointer` here repaints on each tick; connection gestures
        // always tick (pointer-only when live tracking is off), so the
        // snap resolves in both configurations.
        let snap = live_pointer
            .get()
            .and_then(|point| hub.live_connection_at(point))
            .and_then(|live| live.snap);

        // `live_pointer` divides by the committed zoom, the painted
        // base uses the animated display zoom: mid-zoom the pin is exact
        // anyway, because it replaces the base instead of correcting it.
        let live_x = pan_x.add(&auto_x).add(&gesture_x);
        let live_y = pan_y.add(&auto_y).add(&gesture_y);
        // Scale-first, as in `edge_paint_canvas` for graphs under the edge
        // limit; a single preview line replays for next to nothing at
        // any graph size, so no threshold applies here.
        let painter = live_transform(
            Painter::new(),
            &live_x,
            &live_y,
            &zoom_display,
            TransformOrder::ScaleFirst,
        );

        paint_connection(
            painter,
            &active,
            conn_x.sub(&auto_x),
            conn_y.sub(&auto_y),
            zoom_display,
            line_kind,
            line_style.as_ref(),
            snap,
        )
    }
}

/// The viewport the initial fit frames, from the placed nodes and the view
/// size. `None` when there is no usable content or size.
fn initial_fit_viewport(
    options: Option<&FitViewOptions>,
    nodes: &PlacedNodes,
    width: f64,
    height: f64,
    limits: &ZoomRange,
) -> Option<Viewport> {
    if width <= 0.0 || height <= 0.0 {
        return None;
    }

    let include_hidden = options
        .and_then(|options| options.include_hidden_nodes)
        .unwrap_or(false);
    let bounds = fit_bounds(nodes, include_hidden)?;
    let padding = fit_padding(options.and_then(|options| options.padding));
    let range = fit_zoom_range(
        limits,
        options.and_then(|options| options.min_zoom),
        options.and_then(|options| options.max_zoom),
    );

    get_viewport_for_bounds(bounds, width, height, &range, padding)
}

/// Consumes the queued initial fit and applies it.
///
/// The same fold the button and gestures use: it writes through a
/// controller, reports `ViewportChange`, and settles the layers.
fn run_initial_fit(
    state: &State,
    options: Option<&FitViewOptions>,
    nodes: &PlacedNodes,
    width: f64,
    height: f64,
) {
    let Some(next) = initial_fit_viewport(options, nodes, width, height, &state.core.limits) else {
        return;
    };

    state.core.fit_queued.set(false);

    let animate = options.and_then(|options| options.animate).unwrap_or(false);

    if animate {
        (state.wiring.apply_animated)(next);
    } else {
        (state.wiring.apply)(next);
    }
}

/// The paint canvas's layout: size reports and the initial fit.
///
/// The first layout is the viewport's initialization: report it once, after
/// any initial fit.
pub(super) fn paint_layout(state: &State) -> impl Fn(&Bounds<Points>) + 'static {
    let size = state.core.size;
    let size_controller = state.core.controller.clone();
    let fit_queued = state.core.fit_queued;
    let init_done = state.core.init_done;
    let fit_view_options = state.core.props.fit_view_options;
    let placed = state.core.placed;
    let viewport = state.viewport.viewport;
    let init_emit = Rc::clone(&state.core.emit);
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
                        viewport: viewport.get_untracked().into(),
                    }),
                );
            }
        };

        if fit_queued.get_untracked() {
            let options = fit_view_options.get_untracked();
            let nodes_now = placed.get_untracked();

            run_initial_fit(&rest_state, options.as_ref(), &nodes_now, next.0, next.1);
        }

        announce_init();
    }
}

/// Keeps the one-shot initial fit queued until the first content has a known
/// size.
///
/// The layout callback fits the first layout that already has nodes. An app
/// can mount an empty canvas and load its graph afterwards (for example from
/// `Init`), so the queued fit also follows the placed nodes and frames the
/// first content the canvas gets. Once it applies, the queue is cleared and a
/// later resize leaves the viewport alone; a viewport write before content
/// does not cancel it (the reference's `fitViewQueued` behavior). A `fitView`
/// prop change queues or cancels the one-shot fit.
pub(super) fn register_initial_fit(state: &State) {
    let fit_queued = state.core.fit_queued;
    let fit_view = state.core.props.fit_view;
    let fit_view_options = state.core.props.fit_view_options;
    let placed = state.core.placed;
    let size = state.core.size;
    let fit_state = state.clone();

    // A prop change writes the queue like the reference's StoreUpdater
    // writes `fitViewQueued`: false cancels a pending fit, true queues one.
    // A constant `true` never re-queues a fit that already landed.
    effect(move || {
        let enabled = fit_view.get();

        untracked(|| fit_queued.set(enabled));
    });

    // Frames content that arrives after the layout callback already ran.
    // `size` is read untracked: `paint_layout` owns the size signal and fits
    // the first layout synchronously before `Init`, so subscribing here
    // would let this effect preempt a controller-backed mount fit.
    effect(move || {
        if !fit_queued.get() {
            return;
        }

        let options = fit_view_options.get();
        let nodes_now = placed.get();
        let (width, height) = size.get_untracked();

        // The writes are a deliberate step, like the lock clear: run them
        // untracked so the debug effect-write diagnostic does not report
        // them while the reads above stay tracked.
        untracked(|| {
            run_initial_fit(&fit_state, options.as_ref(), &nodes_now, width, height);
        });
    });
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
///
/// Every end that can run where the native binding owns the zoom source
/// leaves it inside the limits: a settle applies its clamped viewport, and
/// a cancel resyncs on native-visual platforms. A phase end finishes
/// without a write-back because in NSH 0.9.0 it only arrives on platforms
/// whose display is written from Rust (see
/// `a_phase_end_never_closes_a_native_visual_pinch`).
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
                // Presence is captured once when the pinch opens; a second
                // pinch entry keeps the first capture.
                super::gestures::pairing(&state).open_pinch(
                    current,
                    current,
                    super::gestures::Reports::of(state.core.cx),
                );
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
        super::gestures::pairing(&state).open_pinch(
            current,
            current,
            super::gestures::Reports::of(state.core.cx),
        );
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

        let super::gestures::Gesture::Pinch { start, stepped, .. } =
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

/// One edge's focus stop: an invisible view at its painted midpoint.
///
/// Edges are painted on the canvas, so their focus stops are invisible
/// views at each painted midpoint: Tab reaches them, Space toggles the
/// edge, and the canvas paints a ring around the focused one. A pointer
/// press focuses the stop silently (`:focus-visible` draws no ring); a
/// keyboard or assistive focus announces it and, with
/// `autoPanOnNodeFocus`, brings its midpoint into view like a node.
#[expect(
    clippy::too_many_lines,
    reason = "one edge focus stop with its focus, blur and press handlers"
)]
fn edge_focus_stop(state: &State, edge: &EdgeRender, routed: &RoutedEdge) -> AnyElement {
    let disable_keyboard_a11y = state.core.disable_keyboard_a11y;
    let edges_focusable = state.core.edges_focusable;
    let aria = state.core.aria;
    let focused_edge = state.gestures.focused_edge;
    let focused_node = state.gestures.focused_node;
    let focus_visible = state.gestures.focus_visible;
    let edge_refs = Rc::clone(&state.gestures.edge_refs);
    let pointer_focus = state.gestures.pointer_focus;
    let interactive = state.core.interactive;
    let interactive_prop = state.core.interactive_prop;
    let elements_selectable = state.core.elements_selectable;
    let multi_selection_key_code = state.core.multi_selection_key_code;
    let press_controller = state.core.controller.clone();
    let selection = state.core.selection;
    let auto_pan_on_node_focus = state.core.auto_pan_on_node_focus;
    let viewport = state.viewport.viewport;
    let size = state.core.size;
    let limits = state.core.limits;
    let focus_apply = Rc::clone(&state.wiring.apply_animated);

    let middle = routed.label_anchor();
    let focus_bounds = Rect {
        x: middle.x,
        y: middle.y,
        width: 0.0,
        height: 0.0,
    };
    let edge_id = edge.id.clone();
    let focus_id = edge.id.clone();
    let blur_edge_id = edge.id.clone();
    let press_id = edge.id.clone();
    let pointer_id = edge.id.clone();
    let label = accessible_label(edge.aria_label.as_deref(), aria.get().edge_label(&edge_id));
    let focus_label = label.clone();
    let edge_role = edge.aria_role.clone();
    let stop_ref = element_ref();
    let press_selection = selection;
    // Copy the gate flags, as in the node island: the focusable closure
    // outlives this call and cannot borrow `edge`.
    let stop_hidden = edge.hidden;
    let stop_focusable = edge.focusable;
    // The routed edge already resolved this edge's options once; the press
    // gate reads that same resolution.
    let press_selectable = routed.resolved.selectable;
    let press_hidden_edge = edge.hidden;
    edge_refs.borrow_mut().insert(edge_id.clone(), stop_ref);

    view()
        .absolute()
        .left(nsh_core::element::px(px(middle.x)))
        .top(nsh_core::element::px(px(middle.y)))
        .size(nsh_core::element::px(2.0))
        .key(edge_id)
        .element_ref(&stop_ref)
        .focusable(move || {
            !disable_keyboard_a11y.get_untracked()
                && gate_open(stop_hidden, stop_focusable, edges_focusable.get_untracked())
        })
        .role(accessible_role(
            edge_role.as_deref(),
            AccessibilityRole::Button,
        ))
        .label(label)
        // The stop is the edge's press target: Pointer while interactive and
        // selectable, else the default arrow.
        .cursor(move || {
            if interactive.get()
                && interactive_prop.get()
                && gate_open(stop_hidden, press_selectable, elements_selectable.get())
            {
                Cursor::Pointer
            } else {
                Cursor::Default
            }
        })
        // The stop is a 2-point invisible view, so it draws no outline of its
        // own: an outline would show as a small square at the edge midpoint
        // (over its label), while the canvas ring on the edge is the focus
        // cue.
        .on_focus(move |_focused: &()| {
            let from_pointer = pointer_focused(pointer_focus, &focus_id);
            if disable_keyboard_a11y.get_untracked() {
                return;
            }

            focus_visible.set(!from_pointer);
            focused_edge.set(Some(focus_id.clone()));
            focused_node.set(None);

            if from_pointer {
                return;
            }

            let spoken = focus_label.clone();
            announce_for_accessibility(spoken);

            if !auto_pan_on_node_focus.get_untracked() {
                return;
            }

            follow_focus(focus_bounds, viewport, size, limits, &focus_apply);
        })
        // Clearing on blur keeps the canvas ring from outliving the focus
        // when Tab or a press moves it out of the canvas.
        .on_blur(move |_blurred: &()| {
            // Drop a pointer-focus record a press on an already focused stop
            // left behind, without taking the record a press on the incoming
            // stop recorded for its focus.
            clear_pointer_focus(pointer_focus, &blur_edge_id);

            if focused_edge.get_untracked().as_deref() == Some(blur_edge_id.as_str()) {
                focus_visible.set(false);
                focused_edge.set(None);
            }
        })
        .on_press(move |event: &PressEvent| {
            if !input_allowed(interactive, interactive_prop) {
                return;
            }

            pointer_focus.replace(Some(pointer_id.clone()));
            stop_ref.focus();
            if event.clicks > 0 {
                // A pointer press focuses without a ring, like CSS
                // `:focus-visible`.
                focus_visible.set(false);
            }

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
                // Activation toggles the edge like a multi press, and clears
                // the node half like every other edge press.
                let current = press_selection.get_untracked();
                let next = Selection {
                    nodes: BTreeSet::new(),
                    edges: toggle_id(current.edges, press_id.clone()),
                };

                apply_selection(press_controller.as_ref(), press_selection, &next);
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
                press_selection,
                &Selection {
                    nodes: BTreeSet::new(),
                    edges: next,
                },
            );
        })
        .into_element()
}

/// The outgoing edge focus stops for the node `source_id`.
///
/// A node's island places this right after the node frame, so Tab walks
/// node, its handles, then its outgoing edges. It reads the source-grouped
/// edge memo, the routing and the edge visibility itself, so the node
/// island subscribes to none of them.
pub(super) fn node_edge_stops(state: &State, source_id: String) -> AnyElement {
    let edges = state.edges_focus;
    let routed_edges = state.routed_edges;
    let visibility = state.edge_visibility;
    let edges_by_source = state.edges_by_source;
    let disable_keyboard_a11y = state.core.disable_keyboard_a11y;
    let edges_focusable = state.core.edges_focusable;
    let edge_refs = Rc::clone(&state.gestures.edge_refs);
    let state = state.clone();

    dynamic(move || {
        let by_source = edges_by_source.get();
        let indices: &[usize] = by_source.get(&source_id).map_or(&[], Vec::as_slice);
        let mut stops: Vec<AnyElement> = Vec::new();

        if !disable_keyboard_a11y.get() && !indices.is_empty() {
            let edge_list = edges.get();
            let routed = routed_edges.get();
            let derived = visibility.get();

            {
                let mut refs = edge_refs.borrow_mut();
                for &index in indices {
                    if let Some(edge) = edge_list.get(index) {
                        refs.remove(&edge.id);
                    }
                }
            }

            for &index in indices {
                let Some(edge) = edge_list.get(index) else {
                    continue;
                };
                if edge.source != source_id || !edge_focusable(edge, edges_focusable.get()) {
                    continue;
                }
                let Some(entry) = derived.edges.get(index) else {
                    continue;
                };
                if !entry.rect_visible {
                    continue;
                }
                let Some(route) = routed.get(index).and_then(Option::as_ref) else {
                    continue;
                };
                if route.id != edge.id {
                    continue;
                }
                stops.push(edge_focus_stop(&state, edge, route));
            }
        }

        view()
            .absolute()
            .inset_0()
            .pointer_events(PointerEvents::BoxNone)
            .children(stops)
            .into_element()
    })
}

/// Fallback focus stops for edges whose source node is not mounted
/// (culled): an edge can still cross the viewport while its source node is
/// culled, so it keeps a stop at the painted midpoint outside the node
/// islands. Mounted sources carry their edges' stops in their own island.
pub(super) fn focus_stops(state: &State) -> AnyElement {
    let edges = state.edges_focus;
    let routed_edges = state.routed_edges;
    let visibility = state.edge_visibility;
    let node_visibility = state.node_visibility;
    let edges_by_id = state.edges_by_id;
    let disable_keyboard_a11y = state.core.disable_keyboard_a11y;
    let edges_focusable = state.core.edges_focusable;
    let edge_refs = Rc::clone(&state.gestures.edge_refs);
    let drag_visible = Rc::clone(&state.gestures.drag_visible);
    let state = state.clone();

    dynamic(move || {
        let edge_list = edges.get();

        // Deleted edges leave no stale refs behind.
        {
            let ids = edges_by_id.get();
            edge_refs.borrow_mut().retain(|id, _| ids.contains_key(id));
        }

        let mut stops: Vec<AnyElement> = Vec::new();

        if !disable_keyboard_a11y.get() {
            let routed = routed_edges.get();
            let derived = visibility.get();
            let node_vis = node_visibility.get();
            let carried = drag_visible.borrow();

            for (index, edge) in edge_list.iter().enumerate() {
                let source_present = node_vis.mounted_ids.contains(edge.source.as_str())
                    || carried.contains(edge.source.as_str());
                if source_present {
                    continue;
                }
                if !edge_focusable(edge, edges_focusable.get()) {
                    continue;
                }
                let Some(entry) = derived.edges.get(index) else {
                    continue;
                };
                if !entry.rect_visible {
                    continue;
                }
                let Some(route) = routed.get(index).and_then(Option::as_ref) else {
                    continue;
                };
                if route.id != edge.id {
                    continue;
                }
                edge_refs.borrow_mut().remove(&edge.id);
                stops.push(edge_focus_stop(&state, edge, route));
            }
        }

        view()
            .absolute()
            .inset_0()
            .pointer_events(PointerEvents::BoxNone)
            .children(stops)
            .into_element()
    })
}

/// The registered edge kinds at their label points.
///
/// A registered edge kind draws its content at the edge's label point; the
/// path, markers and hit stops stay the canvas's own.
#[expect(
    clippy::too_many_lines,
    reason = "one custom-type layer builds registered edge content with the shared LOD filter"
)]
pub(super) fn custom_types(state: &State, layer: EdgeLayer) -> AnyElement {
    let registered = state.core.edge_types;
    let edge_list = state.core.edges;
    let selection_source = state.core.selection;
    let hovered_edge = state.core.hovered_edge;
    let focused_edge = state.gestures.focused_edge;
    let focus_visible = state.gestures.focus_visible;
    let lod = state.edge_lod_elide;
    let routed_edges = state.routed_edges;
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
    let custom_visibility = state.edge_visibility;

    dynamic(move || {
        let registered = registered.get();

        let mut items: Vec<AnyElement> = Vec::new();

        if !registered.is_empty() {
            let edge_list = edge_list.get();
            let routed_edges = routed_edges.get();
            let live = live_drag.get();
            let mode = mode.get();
            let live_ids = live.as_ref().map(|drag| drag.ids.as_ref());
            let subpixel_elide = lod.get();
            let (selected_edges, hovered, focused) = if subpixel_elide {
                let hovered = hovered_edge.get();
                let focused = focused_edge.get();
                let focus_shown = focus_visible.get();

                (
                    selection_source.get().edges,
                    hovered,
                    if focus_shown { focused } else { None },
                )
            } else {
                (BTreeSet::new(), None, None)
            };

            // The shared derivations, read only inside this guard: with no
            // registered kind this dynamic subscribes to the registry
            // alone, exactly as it subscribed to nothing past the registry
            // before. Handle registration reruns this through the routed
            // memo's version key. The kind gate above and the layer split
            // below stay consumer work; the incident bypass combines with
            // the stored classification against the tracked drag read.
            let derived = custom_visibility.get();

            // Keyed by edge id, as in the labels and focus stops.
            let mut routed_by_id: FxHashMap<&str, &super::super::placement::RoutedEdge> =
                FxHashMap::default();

            for routed in routed_edges.iter().flatten() {
                routed_by_id.entry(routed.id.as_str()).or_insert(routed);
            }

            for (edge, classified) in edge_list.iter().zip(derived.edges.iter()) {
                if !classified.in_layer(layer, mode) {
                    continue;
                }

                let Some(name) = edge.edge_type.as_deref() else {
                    continue;
                };
                let Some(entry) = registered.iter().rev().find(|entry| entry.kind == name) else {
                    continue;
                };

                // Both endpoints must render, like the painted edge; an
                // edge incident to the dragged set keeps its registered
                // content while the drag carries it.
                if !classified.shown(edge, live_ids) {
                    continue;
                }

                let Some(routed) = routed_by_id.get(edge.id.as_str()).copied() else {
                    continue;
                };

                let marked =
                    routed.resolved.marker_start.is_some() || routed.resolved.marker_end.is_some();

                if edge_lod_hides(
                    edge,
                    marked,
                    subpixel_elide,
                    &selected_edges,
                    hovered.as_deref(),
                    focused.as_deref(),
                    live_ids,
                ) {
                    continue;
                }

                let renderer = entry.renderer.clone();
                let render_edge_id = edge.id.clone();
                let live_edge = edge.clone();
                let selected_edge_id = edge.id.clone();
                let selected = computed(move || {
                    selection_source
                        .get()
                        .edges
                        .contains(selected_edge_id.as_str())
                });
                let content = dynamic(move || {
                    let mut snapshot = live_edge.clone();
                    snapshot.selected = selected.get();

                    renderer
                        .render(render_edge_id.clone(), snapshot)
                        .into_element()
                });

                items.push(
                    view()
                        .absolute()
                        .left(nsh_core::element::px(px(routed.label_anchor().x)))
                        .top(nsh_core::element::px(px(routed.label_anchor().y)))
                        .key(edge.id.clone())
                        .pointer_events(PointerEvents::None)
                        .child(content)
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

    use nsh_core::platform::Os;

    use crate::components::flow_view::placement::PlacedNodes;
    use crate::core::viewport::Rect;

    use super::super::viewport::{PinchPlatform, pinch_platform};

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
    fn a_phase_end_never_closes_a_native_visual_pinch() {
        // The `PinchEvent` phase end is the only pinch end that finishes
        // without a source write-back. In NSH 0.9.0 `PinchEvent` phases are
        // delivered only for touchpad pinches: `onPinch` is documented for
        // macOS, Linux, the GPUI backend and Safari (Windows and the other
        // browsers report a touchpad pinch as Control + wheel), touchscreen
        // pinches are `onPinchStart`/`onPinchEnd` gesture events, and only
        // the macOS, Linux and web platform crates emit pinch phases. Every
        // phase-delivering platform is therefore a Rust-written display,
        // never one that binds the native zoom source, so the source cannot
        // overshoot where a phase end arrives. Re-audit on every NSH bump: a
        // platform that starts delivering phases while binding the native
        // zoom needs the write-back first.
        for os in [Os::MacOs, Os::Linux, Os::Web] {
            assert_ne!(
                pinch_platform(Some(os)),
                PinchPlatform::NativeVisual,
                "{os:?} delivers pinch phases, so it must not bind the native zoom source",
            );
        }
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
            Easing::Steps(15, StepPosition::JumpEnd),
            "a 30 fps cap steps 30 times a second: 15 holds per 500 ms iteration"
        );
        assert_eq!(
            timing.iterations, None,
            "the animation repeats until stopped",
        );
        assert_eq!(
            timing.frame_rate,
            Some(30.0),
            "the capped timing asks the platform for the 30 Hz step rate, so \
             held frames do not wake the display link",
        );
        assert_eq!(timing.direction, PlaybackDirection::Normal);
    }

    #[test]
    fn an_uncapped_dash_timing_travels_linearly() {
        assert_eq!(
            dash_timing(None).easing,
            Easing::Linear,
            "no cap leaves the offset travelling linearly at the display rate",
        );
        assert_eq!(dash_timing(None).frame_rate, None);
        assert_eq!(
            dash_timing(Some(10.0)).easing,
            Easing::Steps(5, StepPosition::JumpEnd),
            "a cap steps the offset even when the graph ticks faster",
        );
        assert_eq!(dash_timing(Some(10.0)).frame_rate, Some(10.0));
        assert_eq!(
            dash_timing(Some(25.0)).frame_rate,
            Some(26.0),
            "the platform is asked for the actual step rate (13 steps per 500 ms)",
        );
        assert_eq!(
            dash_timing(Some(0.4)).frame_rate,
            Some(2.0),
            "one step per iteration asks for its 2 Hz rate so the display link \
             sleeps between the boundary jumps instead of running uncapped",
        );
        assert_eq!(
            dash_timing(Some(241.0)).frame_rate,
            None,
            "past the step ceiling the linear travel stays at the display rate",
        );
    }

    #[test]
    fn the_step_count_follows_the_cap() {
        assert_eq!(dash_steps(30.0), Some(15), "15 holds per half second");
        assert_eq!(dash_steps(60.0), Some(30));
        assert_eq!(dash_steps(24.0), Some(12));
        assert_eq!(dash_steps(25.0), Some(13), "25 fps rounds 12.5 up to 13");
        assert_eq!(dash_steps(29.7), Some(15), "29.7 fps rounds to 15 steps");
        assert_eq!(
            dash_steps(0.4),
            Some(1),
            "a sub-step cap clamps to one step: two changes a second"
        );
        assert_eq!(dash_steps(240.0), Some(120), "the ceiling steps exactly");
        assert_eq!(dash_steps(241.0), None, "120.5 rounds up past the ceiling");
        assert_eq!(
            dash_timing(Some(241.0)).easing,
            Easing::Linear,
            "a cap past the ceiling plays linearly"
        );
        assert_eq!(
            dash_steps(242.0),
            None,
            "past the ceiling the linear travel is already per-frame"
        );
        assert_eq!(dash_steps(f32::NAN), None);
        assert_eq!(dash_steps(f32::INFINITY), None);
        assert_eq!(dash_steps(0.0), None);
        assert_eq!(dash_steps(-5.0), None);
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

    /// Runs the gate through the shared derivation, as production does:
    /// derive the classifications from the same inputs, then gate on them.
    /// The scenarios below keep their original inputs and verdicts; only
    /// the derivation step moved into this helper.
    fn dash_gate(
        edges: &[EdgeRender],
        placed: &PlacedNodes,
        visible: Option<Rect>,
        defaults: Option<&DefaultEdgeOptions>,
        reduce_motion: bool,
        drag_ids: Option<&BTreeSet<String>>,
    ) -> bool {
        use crate::components::flow_view::placement::derive_edge_visibility;

        dashes_should_run(
            edges,
            &derive_edge_visibility(placed, edges, visible),
            defaults,
            reduce_motion,
            drag_ids,
            false,
            &BTreeSet::new(),
            None,
            None,
        )
    }

    #[test]
    fn the_dash_gate_honors_the_sub_pixel_lod_and_its_exemptions() {
        use crate::bridge::EdgeMarker;
        use crate::components::flow_view::placement::derive_edge_visibility;

        let placed = dash_gate_nodes();
        let animated = [dash_gate_edge("a", "b")];
        let visibility = derive_edge_visibility(&placed, &animated, None);
        let empty = BTreeSet::new();
        let selected = BTreeSet::from(["a-b".to_owned()]);
        let drag = BTreeSet::from(["a".to_owned()]);
        let run = |edges: &[EdgeRender],
                   subpixel_elide: bool,
                   selected: &BTreeSet<String>,
                   hovered: Option<&str>,
                   focused: Option<&str>,
                   drag_ids: Option<&BTreeSet<String>>| {
            let visibility = if edges.len() == animated.len()
                && edges[0].id == animated[0].id
                && edges[0].marker_end.is_none()
            {
                visibility.clone()
            } else {
                derive_edge_visibility(&placed, edges, None)
            };

            dashes_should_run(
                edges,
                &visibility,
                None,
                false,
                drag_ids,
                subpixel_elide,
                selected,
                hovered,
                focused,
            )
        };

        assert!(
            run(&animated, false, &empty, None, None, None),
            "the animated edge ticks with the LOD off",
        );
        assert!(
            !run(&animated, true, &empty, None, None, None),
            "the animated edge stops ticking when the LOD hides it",
        );
        assert!(
            run(&animated, true, &selected, None, None, None),
            "a selected animated edge keeps ticking",
        );
        assert!(
            run(&animated, true, &empty, Some("a-b"), None, None),
            "a hovered animated edge keeps ticking",
        );
        assert!(
            run(&animated, true, &empty, None, Some("a-b"), None),
            "a keyboard-focused animated edge keeps ticking",
        );
        assert!(
            run(&animated, true, &empty, None, None, Some(&drag)),
            "a drag-incident animated edge keeps ticking",
        );

        let mut marked = dash_gate_edge("a", "b");
        marked.marker_end = Some(EdgeMarker {
            kind: crate::bridge::MarkerType::Arrow,
            ..EdgeMarker::default()
        });
        assert!(
            run(&[marked], true, &empty, None, None, None),
            "a marked animated edge keeps ticking",
        );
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
            dash_gate(&animated, &placed, Some(covering), None, false, None),
            "an animated edge inside the visible rect ticks",
        );
        assert!(
            dash_gate(&animated, &placed, None, None, false, None),
            "with culling off every unhidden animated edge paints and ticks",
        );
        assert!(
            !dash_gate(&animated, &placed, Some(faraway), None, false, None),
            "an animated edge carried offscreen by a pan stops ticking",
        );
        assert!(
            !dash_gate(&animated, &placed, Some(Rect::default()), None, false, None),
            "a visible rect without area paints nothing, so nothing ticks",
        );
        assert!(
            !dash_gate(&animated, &placed, Some(covering), None, true, None),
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
            !dash_gate(&plain, &placed, Some(covering), None, false, None),
            "a non-animated edge never ticks",
        );
        assert!(
            !dash_gate(&[], &placed, Some(covering), None, false, None),
            "no edges tick nothing",
        );

        let animated_defaults = DefaultEdgeOptions {
            animated: Some(true),
            ..DefaultEdgeOptions::default()
        };

        assert!(
            dash_gate(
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
            !dash_gate(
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
            !dash_gate(&animated, &hidden_placed, Some(covering), None, false, None),
            "an animated edge to a hidden endpoint does not paint, so it does not tick",
        );

        let hidden_edge = [EdgeRender {
            hidden: true,
            ..animated[0].clone()
        }];

        assert!(
            !dash_gate(&hidden_edge, &placed, Some(covering), None, false, None),
            "a hidden animated edge does not tick",
        );
        assert!(
            !dash_gate(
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
            dash_gate(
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
            dash_gate(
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
            !dash_gate(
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
