//! The overlay layers of the flow view.
//!
//! This module draws what floats above the graph: the grid behind it, the
//! reconnect dots of selected edges, the in-progress connection line, the
//! selection marquee, the edge labels, and the attribution.
//! The node layer pulls the reconnect dots in; the composition root places
//! the rest.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

use rustc_hash::FxHashMap;

use nsh_base::theme;
use nsh_core::element::LinkedSignal;
use nsh_core::prelude::*;
use nsh_core::shader::Shader;

use crate::bridge::{
    ConnectionLineRender, EdgeContextMenuEvent, EdgeRender, LabelCollision, NodeContextMenuEvent,
    PaneEvent, PanelPosition, SelectionContextMenuEvent,
};
use crate::components::background::canvas::{CachedGrid, grid_frame_key, paint_background};
use crate::components::background::{BackgroundSpec, resolved_pattern_ink};
use crate::components::geom::px;
use crate::components::handle::nsh_flow_handle;
use crate::components::overlays::{
    DEFAULT_EDGE_TEXT_BG_PADDING, DEFAULT_EDGE_TEXT_BG_RADIUS, DEFAULT_EDGE_TEXT_SHOW_BG,
    default_attribution, nsh_flow_edge_text,
};
use crate::components::resizer::{ResizeLayerParts, resize_layer};
use crate::components::tokens;
use crate::components::types::EdgeTypeSpec;
use crate::core::hit::HandleKind;
use crate::core::viewport::{Point, Rect, Viewport};

use super::super::NODE_CHROME_PADDING;
use super::super::emit::{deferred, deferred_seq};
use super::super::hit::{CanvasTarget, EdgeHitGate};
use super::super::paint::{edge_lod_hides, paint_marquee, reconnect_endpoint_view};
use super::super::payload::{edge_label, edge_reconnectable, usable_width};
use super::super::placement::{
    BuiltInKind, EdgeLayer, EdgeVisibilitySet, LabelPlacement, LabelRequest, PlacedNodes,
    RoutedEdge, place_labels,
};
use super::super::selection::{edge_snapshot, node_snapshot};
use super::super::{
    BoxGesture, DEFAULT_EDGE_INTERACTION_WIDTH, DEFAULT_RECONNECT_RADIUS, NODE_BORDER_WIDTH,
    NshFlowViewEvent, effective_viewport, focus_ring_width_at, input_allowed, visible_flow_rect,
};
use super::State;
use super::gestures::{
    Gesture, Reports, RightPan, collapse_quiet_right_pan, settle_running_gesture, update_right_pan,
};

/// The grid behind the graph.
///
/// The grid is the first painted layer: behind the edges and the nodes,
/// and moved by the same animated transform, so it follows a gesture
/// natively. It covers the visible rectangle plus overscan; the canvas
/// fallback reads the live viewport, so a running gesture recenters its
/// field before the commit lands.
pub(super) fn background_grid(
    state: &State,
    auto_gesture_x: AnimatedNode,
    auto_gesture_y: AnimatedNode,
) -> impl IntoElement {
    let background = state.core.background;
    let viewport = state.viewport.viewport;
    let live_viewport = state.viewport.live_viewport;
    let size = state.core.size;
    let pan_x = state.viewport.pan_x;
    let pan_y = state.viewport.pan_y;
    let zoom_display = state.viewport.zoom_display;
    let program = stored(Option::<GridProgram>::None);

    // Set by the layer's `on_error` when the device refuses the grid
    // program's pipeline; a signal, so the dynamic below repaints the grid
    // on the canvas instead.
    let pipeline_refused = signal(false);

    let transform = GridTransform {
        auto_gesture_x,
        auto_gesture_y,
        pan_x,
        pan_y,
        zoom: zoom_display,
        viewport,
        live_viewport,
        size,
    };

    // The shader draws the dots per pixel from the live transform, so a
    // gesture needs no repaint; a platform or build without shaders keeps the
    // painted field, as does a program whose pipeline the device refuses
    // (reported through the layer's `on_error`).
    view()
        .absolute()
        .inset_0()
        .origin_top_left()
        .pointer_events(PointerEvents::None)
        .child(dynamic(move || {
            let Some(spec) = background.get().last().copied() else {
                return view().into_element();
            };

            let shader = shader_program(program);

            let Some(shader) = shader else {
                return canvas_layer(spec, transform).into_element();
            };

            if pipeline_refused.get() {
                return canvas_layer(spec, transform).into_element();
            }

            shader_layer(shader, spec, transform, pipeline_refused).into_element()
        }))
}

/// The grid program cached for one grid: compiled, or refused for good.
#[derive(Clone, Debug)]
enum GridProgram {
    /// The compiled program.
    Ready(Shader),

    /// A genuine refusal, already reported once; never retry per repaint.
    Unavailable,
}

/// Testing-only switch (experiment branch): when the
/// `NSHF_FORCE_CANVAS_GRID` environment variable is set to a non-empty
/// value other than `0`, the grid always takes the painted-canvas fallback, so the
/// canvas path can be exercised on platforms whose GPU would otherwise
/// select the shader. Unset (the default everywhere), behavior is
/// unchanged. Read once per process, so the first call wins; a test
/// that sets the variable after any grid has mounted sees no change.
fn force_canvas_grid() -> bool {
    static FORCED: OnceLock<bool> = OnceLock::new();

    *FORCED.get_or_init(|| {
        std::env::var("NSHF_FORCE_CANVAS_GRID").is_ok_and(|value| value != "0" && !value.is_empty())
    })
}

/// The compiled grid program, or `None` when this platform cannot draw one.
fn shader_program(program: Stored<Option<GridProgram>>) -> Option<Shader> {
    if force_canvas_grid() {
        return None;
    }

    match program.with(|cached| cached.clone()) {
        Some(GridProgram::Ready(shader)) => return Some(shader),
        Some(GridProgram::Unavailable) => return None,
        None => {}
    }

    // Platforms and builds without shaders keep the painted field.
    if !shaders_available() {
        return None;
    }

    match crate::components::background::shader::grid_shader() {
        Ok(shader) => {
            program.replace(Some(GridProgram::Ready(shader.clone())));

            Some(shader)
        }
        Err(error) if crate::components::background::shader::missing_compiler(&error) => None,
        Err(error) => {
            log::warn!(target: "nsh_flow::grid", "the grid shader: {error}");

            program.replace(Some(GridProgram::Unavailable));

            None
        }
    }
}

/// The total pan both grid layers follow: the committed pan plus the
/// auto-pan and gesture terms, composed once as animated nodes so the
/// platform moves either layer with a running gesture natively.
fn total_pan(
    auto_gesture_x: &AnimatedNode,
    auto_gesture_y: &AnimatedNode,
    pan_x: &AnimatedValue,
    pan_y: &AnimatedValue,
) -> (AnimatedNode, AnimatedNode) {
    (auto_gesture_x.add(pan_x), auto_gesture_y.add(pan_y))
}

/// The transform and layers a grid frame reads.
#[derive(Clone, Copy)]
struct GridTransform {
    auto_gesture_x: AnimatedNode,
    auto_gesture_y: AnimatedNode,
    pan_x: AnimatedValue,
    pan_y: AnimatedValue,
    zoom: AnimatedNode,
    viewport: LinkedSignal<Viewport>,
    live_viewport: Signal<Option<Viewport>>,
    size: Signal<(f64, f64)>,
}

/// The grid as a fragment shader, which follows the transform per frame.
///
/// A pipeline the device refuses reports once through `on_error`, and the
/// grid falls back to the painted field.
fn shader_layer(
    program: Shader,
    spec: BackgroundSpec,
    transform: GridTransform,
    pipeline_refused: Signal<bool>,
) -> impl IntoElement {
    let GridTransform {
        auto_gesture_x,
        auto_gesture_y,
        pan_x,
        pan_y,
        zoom,
        ..
    } = transform;

    let (pan_total_x, pan_total_y) = total_pan(&auto_gesture_x, &auto_gesture_y, &pan_x, &pan_y);
    let ink = resolved_pattern_ink(spec.color(), spec.variant());
    let fill = spec.bg().map_or(NO_FILL, Hsla::from);
    let pattern = crate::components::background::shader::GridPattern {
        variant: spec.variant(),
        gap: spec.gap(),
        size: spec.size(),
        offset: (spec.offset().x, spec.offset().y),
        ink,
        fill,
    };
    let uniforms = crate::components::background::shader::grid_uniforms(
        (&pan_total_x, &pan_total_y),
        &zoom,
        &pattern,
    );

    shader()
        .source(program)
        .on_error(move |event: &ShaderErrorEvent| {
            log::warn!(
                target: "nsh_flow::grid",
                "the grid shader: {message}",
                message = event.message,
            );

            pipeline_refused.set(true);
        })
        .uniform("phase_x", &uniforms.phase_x)
        .uniform("phase_y", &uniforms.phase_y)
        .uniform("spacing", &uniforms.spacing)
        .uniform("size", &uniforms.size)
        .uniform("arm", &uniforms.arm)
        .uniform(
            "mode",
            crate::components::background::shader::mode_of(&pattern),
        )
        .uniform("ink", uniforms.ink)
        .uniform("fill", uniforms.fill)
        .absolute()
        .inset_0()
        .origin_top_left()
        .pointer_events(PointerEvents::None)
}

/// The grid as a painted mark field, the fallback without shaders.
///
/// The painter carries the whole live pan — committed plus auto-pan and
/// gesture nodes, composed by the shared [`total_pan`] helper the shader
/// layer uses for its uniforms — so the platform moves the recording with the gesture
/// without replaying this closure, on every backend. The closure itself
/// reads the live viewport when a gesture runs (the committed viewport
/// otherwise), so the recorded field follows a running pan before the
/// commit, and spacing and mark floors refresh on every reported zoom
/// step (wheel ticks, per-step pinch) before the commit; a
/// platform-driven pinch zoom scales the recording by slot and settles
/// the fits at the pinch end. While the recorded field still covers the
/// live rectangle under the same baked key, the retained recording
/// replays instead of rebuilding its paths (see [`CachedGrid`]).
fn canvas_layer(spec: BackgroundSpec, transform: GridTransform) -> impl IntoElement {
    let GridTransform {
        auto_gesture_x,
        auto_gesture_y,
        pan_x,
        pan_y,
        zoom,
        viewport,
        live_viewport,
        size,
    } = transform;

    let retained = stored(Option::<CachedGrid>::None);
    let (pan_total_x, pan_total_y) = total_pan(&auto_gesture_x, &auto_gesture_y, &pan_x, &pan_y);

    canvas(move || {
        // A running pan has already moved the view: geometry reads its
        // live viewport so the field follows the drag instead of jumping
        // at the commit. At rest the live value is `None` and the
        // committed viewport is the geometry, as before (see
        // `effective_viewport` for the subscription contract).
        let current = effective_viewport(live_viewport, viewport);
        let (width, height) = size.get();
        let visible = visible_flow_rect(current, (width, height));

        if let Some(key) = grid_frame_key(spec, visible, current.zoom) {
            let hit = retained.with(|slot| {
                slot.as_ref()
                    .filter(|grid| grid.hits(spec, key, visible))
                    .map(CachedGrid::recorded)
            });

            if let Some(painter) = hit {
                return painter;
            }

            let painter = paint_background(
                Painter::new(),
                spec,
                &pan_total_x,
                &pan_total_y,
                &zoom,
                visible,
                current.zoom,
            );

            retained.replace(Some(CachedGrid::new(spec, key, visible, painter.clone())));

            return painter;
        }

        paint_background(
            Painter::new(),
            spec,
            &pan_total_x,
            &pan_total_y,
            &zoom,
            visible,
            current.zoom,
        )
    })
    .absolute()
    .inset_0()
    .pointer_events(PointerEvents::None)
}

/// No fill behind the pattern: the view's own background shows through.
const NO_FILL: Hsla = Hsla {
    h: 0.0,
    s: 0.0,
    l: 0.0,
    a: 0.0,
};

/// The reconnect dots of the selected edges.
///
/// Selected edges show one invisible hit view at each end; dragging one
/// reconnects that end while the other stays fixed. The dots island tracks
/// the selection and edge signals directly, so a selection change mounts and
/// unmounts the dots without rebuilding the node layer whose views the
/// native pan claimed. Paint reads the same selected-edge set.
pub(super) fn reconnect_dots(state: &State) -> AnyElement {
    let state = state.clone();

    dynamic(move || {
        view()
            .absolute()
            .inset_0()
            .pointer_events(PointerEvents::BoxNone)
            .children(reconnect_dot_items(&state))
            .into_element()
    })
}

/// The selected edges' reconnect endpoint views.
fn reconnect_dot_items(state: &State) -> Vec<AnyElement> {
    let mut dots = Vec::new();

    // Read live at build: the dots rebuild with selection/edits, so a
    // prop change lands at the next reconnect gesture.
    let reconnectable = state.gestures.edges_reconnectable.get_untracked();
    let radius = state
        .gestures
        .reconnect_radius
        .get_untracked()
        .unwrap_or(DEFAULT_RECONNECT_RADIUS);

    if reconnectable {
        // Tracked: the dots are their own dynamic island, so this read
        // subscribes it alone to selection changes.
        let selected = state.core.selection.get();
        for edge in state.core.edges.get().iter().filter(|edge| {
            selected.contains_edge(&edge.id) && edge_reconnectable(edge, reconnectable)
        }) {
            // The dots only exist for selected edges, so the gesture
            // snapshots carry the live flag rather than the stale geometry one.
            let edge = edge_snapshot(&selected, edge);
            let source = state.gestures.hub.reconnect_endpoint(
                &edge.source,
                HandleKind::Source,
                edge.source_handle.as_deref(),
            );
            let target = state.gestures.hub.reconnect_endpoint(
                &edge.target,
                HandleKind::Target,
                edge.target_handle.as_deref(),
            );

            let (Some(source), Some(target)) = (source, target) else {
                continue;
            };

            dots.push(reconnect_endpoint_view(
                &state.gestures.hub,
                &edge,
                &target,
                &source,
                radius,
                state.gestures.conn_x,
                state.gestures.conn_y,
            ));
            dots.push(reconnect_endpoint_view(
                &state.gestures.hub,
                &edge,
                &source,
                &target,
                radius,
                state.gestures.conn_x,
                state.gestures.conn_y,
            ));
        }
    }

    dots
}

/// The custom connection line layer.
///
/// When the app renders the in-progress line itself, the built-in line
/// stays hidden; the renderer draws in flow coordinates inside the canvas
/// transform.
pub(super) fn custom_line(state: &State) -> Option<impl IntoElement> {
    // The layer's presence is decided at build: a renderer configured
    // later appears at the next island rebuild. Once present, the
    // renderer, kind and container class all read live per replay.
    state.gestures.connection_line_component.get_untracked()?;

    let component_prop = state.gestures.connection_line_component;
    let hub = state.gestures.hub.clone();
    let container_prop = state.gestures.connection_line_container_class;
    let kind_prop = state.gestures.connection_line_kind;
    let pan_x = state.viewport.pan_x;
    let pan_y = state.viewport.pan_y;
    let auto_x = state.viewport.auto_x;
    let auto_y = state.viewport.auto_y;
    let gesture_x = state.viewport.gesture_offset_x;
    let gesture_y = state.viewport.gesture_offset_y;
    let zoom_display = state.viewport.zoom_display;
    let live_pointer = state.gestures.live_pointer;

    Some(
        view()
            .absolute()
            .inset_0()
            .origin_top_left()
            .bind_translate_x(&pan_x.add(&auto_x).add(&gesture_x))
            .bind_translate_y(&pan_y.add(&auto_y).add(&gesture_y))
            .bind_scale(&zoom_display)
            .app_class(move || container_prop.get().map(SharedString::from))
            .pointer_events(PointerEvents::None)
            .child(dynamic(move || {
                let Some(active) = hub.state().get() else {
                    return view().into_element();
                };
                let Some(renderer) = component_prop.get() else {
                    return view().into_element();
                };
                let kind = kind_prop.get();

                let from = crate::core::hit::handle_anchor(&active.from);
                let live = live_pointer
                    .get()
                    .and_then(|point| hub.live_connection_at(point));
                let to = match live {
                    Some(live) => live.end(),
                    None => active.press,
                };
                let render = ConnectionLineRender {
                    from: from.into(),
                    to: to.into(),
                    kind,
                    valid: live.is_some_and(|live| live.valid),
                };

                renderer.render("connection-line", render).into_element()
            }))
            .into_element(),
    )
}

/// The selection marquee canvas.
///
/// The selection marquee floats above the nodes: its own screen-space canvas on
/// the root, outside the pan and zoom layer, with the corners following the
/// gesture natively.
pub(super) fn marquee_canvas(state: &State) -> impl IntoElement {
    // The marquee's active flag and pointer derive from the gesture: the
    // anchor above stays bound natively per frame, as before.
    let gesture = state.gestures.gesture;
    let box_gesture = computed(move || match gesture.get() {
        Gesture::Box { start, .. } => Some(BoxGesture { start }),
        _ => None,
    });
    let pointer = computed(move || match gesture.get() {
        Gesture::Box { pointer, .. } => pointer,
        _ => None,
    });
    let start_x = state.gestures.box_start_x;
    let start_y = state.gestures.box_start_y;
    let pan_x = state.viewport.pan_x;
    let pan_y = state.viewport.pan_y;
    let auto = state.viewport.auto_shift;
    let gesture_x = state.viewport.gesture_x;
    let gesture_y = state.viewport.gesture_y;
    let zoom_display = state.viewport.zoom_display;

    canvas(move || {
        paint_marquee(
            Painter::new(),
            box_gesture,
            start_x,
            start_y,
            pointer,
            pan_x,
            pan_y,
            auto,
            gesture_x,
            gesture_y,
            zoom_display,
        )
    })
    .absolute()
    .inset_0()
    .pointer_events(PointerEvents::None)
}

/// The line height of the built-in label's `text_sm()` preset (14pt/20pt),
/// in flow points, for the collision pass's box estimate.
const EDGE_LABEL_LINE_HEIGHT: f64 = 20.0;

/// Safety margin added to estimated label boxes, in flow points, for small
/// platform font metric differences.
const EDGE_LABEL_SIZE_MARGIN: f64 = 2.0;

/// Estimates the built-in label's box in flow points for collision
/// placement.
///
/// The label view measures itself at layout; the collision pass runs before
/// it mounts, so it measures the same text through the platform's text engine
/// and adds the background padding when the background shows, plus a small
/// safety margin.
fn edge_label_size(edge: &EdgeRender, label: &str) -> (f64, f64) {
    let show_bg = edge.label_show_bg.unwrap_or(DEFAULT_EDGE_TEXT_SHOW_BG);
    let padding = if show_bg {
        edge.label_bg_padding
            .unwrap_or(DEFAULT_EDGE_TEXT_BG_PADDING)
            .max(0.0)
    } else {
        0.0
    };
    let font = format!(
        "14px {}",
        theme().font_sans.as_deref().unwrap_or("sans-serif")
    );
    let text_width = f64::from(measure_text(&font, label).0).max(0.0);

    (
        text_width + 2.0 * padding + EDGE_LABEL_SIZE_MARGIN,
        EDGE_LABEL_LINE_HEIGHT + 2.0 * padding + EDGE_LABEL_SIZE_MARGIN,
    )
}

/// Computes collision placements for every visible built-in label in one
/// pass, aligned with the edge payload list.
///
/// Runs once per route/placed/edge/theme/prop change through the shared
/// `label_placements` memo, so both label bands share one placement map.
/// Registered edge-type content and unshown edges are skipped, matching
/// [`edge_labels`]'s rendering filter; non-hidden placed node boxes are the
/// obstacles.
#[expect(
    clippy::too_many_arguments,
    reason = "the shared label placement pass carries the LOD/selection inputs it filters by"
)]
pub(super) fn compute_label_placements(
    edge_list: &[EdgeRender],
    derived: &EdgeVisibilitySet,
    registered: &[EdgeTypeSpec],
    routed_edges: &[Option<RoutedEdge>],
    placed: &PlacedNodes,
    live_ids: Option<&BTreeSet<String>>,
    subpixel_elide: bool,
    selected_edges: &BTreeSet<String>,
    hovered: Option<&str>,
    focused: Option<&str>,
    mode: LabelCollision,
) -> Vec<Option<LabelPlacement>> {
    let mut routed_by_id: FxHashMap<&str, &RoutedEdge> = FxHashMap::default();

    for routed in routed_edges.iter().flatten() {
        routed_by_id.entry(routed.id.as_str()).or_insert(routed);
    }

    let node_rects: Vec<Rect> = placed
        .iter()
        .filter(|node| !node.payload.hidden)
        .map(|node| node.rect)
        .filter(|rect| rect.is_finite() && rect.width > 0.0 && rect.height > 0.0)
        .collect();
    let mut requests = Vec::new();
    let mut request_indices = Vec::new();

    for (index, (edge, entry)) in edge_list.iter().zip(derived.edges.iter()).enumerate() {
        let custom = edge
            .edge_type
            .as_deref()
            .is_some_and(|name| registered.iter().any(|entry| entry.kind == name));

        if custom || !entry.shown(edge, live_ids) {
            continue;
        }

        let Some(label) = edge_label(edge) else {
            continue;
        };

        let Some(routed) = routed_by_id.get(edge.id.as_str()).copied() else {
            continue;
        };

        let marked = routed.resolved.marker_start.is_some() || routed.resolved.marker_end.is_some();

        if edge_lod_hides(
            edge,
            marked,
            subpixel_elide,
            selected_edges,
            hovered,
            focused,
            live_ids,
        ) {
            continue;
        }

        let (width, height) = edge_label_size(edge, &label);

        requests.push(LabelRequest {
            edge_index: index,
            routed,
            width,
            height,
        });
        request_indices.push(index);
    }

    let results = place_labels(&requests, &node_rects, mode);
    let mut by_edge: Vec<Option<LabelPlacement>> = vec![None; edge_list.len()];

    for (index, placement) in request_indices.into_iter().zip(results) {
        by_edge[index] = Some(placement);
    }

    by_edge
}

/// The edge labels above the canvas.
///
/// Edge labels are flow-space views above the canvas, so they measure their
/// own text and follow the pan/zoom transform. A registered edge type draws
/// the edge's content, label included; the built-in label would sit under
/// it. When `label_collision` is set, built-in labels are placed
/// collision-free across both label bands before either layer renders.
#[expect(
    clippy::too_many_lines,
    reason = "one label layer builds the shared collision placements, elision filter and labels"
)]
pub(super) fn edge_labels(state: &State, layer: EdgeLayer) -> AnyElement {
    let label_edges = state.core.edges;
    let label_types = state.core.edge_types;
    let label_live = state.gestures.live_drag;
    let label_mode = state.core.z_index_mode;
    let label_visibility = state.edge_visibility;
    let label_routed = state.routed_edges;
    let label_placements = state.label_placements;
    let label_lod = state.edge_lod_elide;
    let label_selection = state.core.selection;
    let label_hovered = state.core.hovered_edge;
    let label_focused = state.gestures.focused_edge;
    let label_focus_visible = state.gestures.focus_visible;

    dynamic(move || {
        // Borrow the payloads instead of deep-cloning every node and edge on
        // each label rebuild. Handle registration reruns this through the
        // routed memo's version key, like the painted edges.
        label_edges.with(|edge_list| {
            label_types.with(|registered| {
                label_live.with(|live| {
                    // The shared derivations: per-edge visibility and
                    // layer classifications, and the routed generation,
                    // each computed once for every paint consumer. This
                    // layer keeps its own tracked reads of the mode and
                    // drag (below, for the incident bypass); when the LOD
                    // is active it also tracks selection, hovered and
                    // keyboard-focused edges so the shared elision predicate
                    // stays in step with the painted strokes.
                    let derived = label_visibility.get();
                    let routed_edges = label_routed.get();

                    // Keyed by edge id, not by index: the edges list, the
                    // visibility classifications and the routed
                    // generation are separate memo reads in this rebuild,
                    // so an index could pair an edge with a neighbour's
                    // route across a transient skew. Visibility stays
                    // index-zipped with the edges (both read the same
                    // edges generation in this run).
                    let mut routed_by_id: FxHashMap<&str, &RoutedEdge> = FxHashMap::default();

                    for routed in routed_edges.iter().flatten() {
                        routed_by_id.entry(routed.id.as_str()).or_insert(routed);
                    }

                    debug_assert_eq!(
                        derived.edges.len(),
                        edge_list.len(),
                        "visibility classifications track the edge list one-to-one"
                    );

                    let live_ids = live.as_ref().map(|drag| drag.ids.as_ref());
                    let subpixel_elide = label_lod.get();
                    let (selected_edges, hovered, focused) = if subpixel_elide {
                        let hovered = label_hovered.get();
                        let focused = label_focused.get();
                        let focus_shown = label_focus_visible.get();

                        (
                            label_selection.get().edges,
                            hovered,
                            if focus_shown { focused } else { None },
                        )
                    } else {
                        (BTreeSet::new(), None, None)
                    };
                    let is_custom = |edge: &EdgeRender| {
                        edge.edge_type
                            .as_deref()
                            .is_some_and(|name| registered.iter().any(|entry| entry.kind == name))
                    };

                    // The shared collision map spans both label bands, so a
                    // regular-edge label and a container-edge label never
                    // overlap; each layer then renders only its own band.
                    let placements = label_placements.get();

                    let mut labels: Vec<AnyElement> = Vec::new();

                    let mode = label_mode.get();

                    for (index, (edge, entry)) in
                        edge_list.iter().zip(derived.edges.iter()).enumerate()
                    {
                        // Each edge has one label, in the band its layer
                        // paints: below the nodes for a regular edge, over
                        // the container for one that reaches a child.
                        if !entry.in_layer(layer, mode) {
                            continue;
                        }

                        // A registered edge type draws the edge's content, label
                        // included; the built-in label would sit under it.
                        if is_custom(edge) {
                            continue;
                        }

                        let Some(label) = edge_label(edge) else {
                            continue;
                        };

                        // Both endpoints must render, like the painted
                        // edge; an edge incident to the dragged set
                        // keeps its label while the drag carries it.
                        // The classification encodes the endpoint pair
                        // and the hidden verdicts, so no pair lookup or
                        // overlap test runs here.
                        if !entry.shown(edge, live_ids) {
                            continue;
                        }

                        let Some(routed) = routed_by_id.get(edge.id.as_str()).copied() else {
                            continue;
                        };

                        let marked = routed.resolved.marker_start.is_some()
                            || routed.resolved.marker_end.is_some();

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

                        let placement = placements
                            .as_ref()
                            .and_then(|by_edge| by_edge.get(index).copied().flatten());

                        let (x, y) = match placement {
                            Some(placement) if placement.hidden => continue,
                            Some(placement) => (placement.x, placement.y),
                            None => {
                                let anchor = routed.label_anchor();
                                (anchor.x, anchor.y)
                            }
                        };

                        labels.push(
                            nsh_flow_edge_text()
                                .x(x)
                                .y(y)
                                .label(label)
                                .show_bg(edge.label_show_bg.unwrap_or(DEFAULT_EDGE_TEXT_SHOW_BG))
                                .bg_padding(
                                    edge.label_bg_padding
                                        .unwrap_or(DEFAULT_EDGE_TEXT_BG_PADDING),
                                )
                                .bg_radius(
                                    edge.label_bg_radius.unwrap_or(DEFAULT_EDGE_TEXT_BG_RADIUS),
                                )
                                .into_element(),
                        );
                    }

                    view()
                        .pointer_events(PointerEvents::None)
                        .children(labels)
                        .into_element()
                })
            })
        })
    })
}

/// The attribution overlay.
pub(super) fn attribution(state: &State) -> AnyElement {
    let position = state.core.props.attribution_position;
    let show = state.core.props.attribution;

    dynamic(move || {
        default_attribution(position.get().unwrap_or(PanelPosition::BottomRight))
            .style_when(move || !show.get(), Styled::hidden)
            .into_element()
    })
}

/// A selected node's halo outside its border, the reference's 4-point spread.
pub(super) fn node_halo(state: &State, halo_group: bool, halo_selected: String) -> AnyElement {
    let selection = state.core.selection;

    view()
        .absolute()
        .inset(move || {
            nsh_core::element::px(px(-crate::components::tokens::number(
                crate::components::tokens::HALO_WIDTH,
                crate::components::tokens::DEFAULT_HALO_WIDTH,
            )))
        })
        .rounded(move || {
            nsh_core::element::px(px(crate::components::tokens::number(
                crate::components::tokens::CHROME_RADIUS,
                f64::from(theme().radius.0),
            ) + crate::components::tokens::number(
                crate::components::tokens::HALO_WIDTH,
                crate::components::tokens::DEFAULT_HALO_WIDTH,
            )))
        })
        .border(move || {
            nsh_core::element::px(px(crate::components::tokens::number(
                crate::components::tokens::HALO_WIDTH,
                crate::components::tokens::DEFAULT_HALO_WIDTH,
            )))
        })
        .border_color(move || {
            crate::components::tokens::color(crate::components::tokens::NODE_HALO, || theme().ring)
        })
        .pointer_events(PointerEvents::None)
        .style_when(
            move || halo_group || !selection.get().nodes.contains(&halo_selected),
            Styled::hidden,
        )
        .into_element()
}

/// How far past a node's border box its shared overlay ring reaches at
/// `zoom`, in flow points: the band it abuts (the selection halo's outer
/// extent, or the border when no halo is drawn) plus the ring width,
/// floored to its on-screen minimum.
///
/// The halo is a child of the node box, so its `inset(-width)` starts at
/// the padding box one border width inside the node's outer box: its outer
/// edge sits `width - NODE_BORDER_WIDTH` outside that box. With no halo the
/// ring abuts the border box itself.
pub(super) fn node_focus_ring_reach(halo_width: Option<f64>, zoom: f64) -> f64 {
    (halo_width.unwrap_or(NODE_BORDER_WIDTH) - NODE_BORDER_WIDTH) + focus_ring_width_at(zoom)
}

/// The corner radius of a focused node's ring at `zoom`: the node corner,
/// the halo band it abuts when one is drawn, and the ring width.
pub(super) fn node_focus_ring_radius(
    corner_radius: f64,
    halo_width: Option<f64>,
    zoom: f64,
) -> f64 {
    corner_radius + halo_width.unwrap_or(0.0) + focus_ring_width_at(zoom)
}

/// The focused node's ring, drawn once for the whole layer instead of as a
/// child of every node.
///
/// The ring sits immediately outside the selection halo (or the node border
/// when no halo is drawn), so focus thickens that band with no gap between
/// them. One overlay reads the focused id, the selection and the viewport
/// zoom only while a node shows a keyboard ring; the node views themselves
/// subscribe to none of those, so moving focus updates one element instead
/// of every node's ring bindings. It is a plain bordered view rather than a
/// `.focus_visible` outline: the core's focus-ring clipping check compares
/// layout frames and cannot see the viewport layer's transform.
///
/// The ring's `zIndex` is the lowest a node can carry, and its earlier
/// sibling order breaks the tie, so even a node with a negative `zIndex`
/// paints over the ring instead of under it.
pub(super) fn focused_node_ring(state: &State) -> AnyElement {
    let focused_node = state.gestures.focused_node;
    let focus_visible = state.gestures.focus_visible;
    let selection = state.core.selection;
    let viewport = state.viewport.viewport;
    let placed = state.core.placed;
    let drag_state = state.gestures.drag_state;

    dynamic(move || {
        let Some(focused_id) = focused_node.get() else {
            return view().into_element();
        };

        if !focus_visible.get() || drag_state.get().is_some() {
            return view().into_element();
        }

        let placed_now = placed.get();
        let Some(entry) = placed_now.get(&focused_id) else {
            return view().into_element();
        };

        let bounds = entry.rect;
        let group = BuiltInKind::of(entry.payload.kind.as_deref()) == BuiltInKind::Group;
        let halo_width = if group || !selection.get().nodes.contains(&focused_id) {
            None
        } else {
            Some(tokens::number(
                tokens::HALO_WIDTH,
                tokens::DEFAULT_HALO_WIDTH,
            ))
        };
        let zoom = viewport.get().zoom;
        let width = focus_ring_width_at(zoom);
        let reach = node_focus_ring_reach(halo_width, zoom);
        let corner = tokens::number(tokens::CHROME_RADIUS, f64::from(theme().radius.0));
        let radius = node_focus_ring_radius(corner, halo_width, zoom);

        view()
            .absolute()
            .left(nsh_core::element::px(px(bounds.x - reach)))
            .top(nsh_core::element::px(px(bounds.y - reach)))
            .w(nsh_core::element::px(px(bounds.width + reach * 2.0)))
            .h(nsh_core::element::px(px(bounds.height + reach * 2.0)))
            .rounded(nsh_core::element::px(px(radius)))
            .border(nsh_core::element::px(px(width)))
            .border_color(theme().ring)
            .z_index(i32::MIN)
            .pointer_events(PointerEvents::None)
            .test_id("node-focus-ring")
            .into_element()
    })
}

/// The fallback box's decorative dots: real handles.
///
/// A source on the box's right edge and a target on its left, at their
/// midpoints. The built-in kinds use one of them, or none.
pub(super) fn fallback_handles(handle_node: String, built_in: BuiltInKind) -> Vec<AnyElement> {
    use crate::bridge::{HandleSide, HandleType};

    let mut dots = Vec::new();

    // A fallback handle positions its own dot on the border (see
    // `NshFlowHandle`), relative to its parent's origin. This wrapper
    // parks at the node's padded content origin — the origin custom
    // content also starts from — so the dot's border offsets land on the
    // border here too. The wrapper itself draws nothing; its offsets
    // re-read the padding token live, like the dot's own.
    let pad = move || {
        nsh_core::element::px(px(tokens::number(
            tokens::CHROME_PADDING,
            NODE_CHROME_PADDING,
        )))
    };
    let handle_size = move || {
        nsh_core::element::px(px(tokens::number(
            tokens::HANDLE_SIZE,
            crate::components::connect::HANDLE_DOT,
        )))
    };

    if built_in.has_source() {
        dots.push(
            view()
                .absolute()
                .left(pad)
                .top(pad)
                .w(handle_size)
                .h(handle_size)
                .child(
                    nsh_flow_handle()
                        .node(handle_node.clone())
                        .kind(HandleType::Source)
                        .position(HandleSide::Right),
                )
                .into_element(),
        );
    }

    if built_in.has_target() {
        dots.push(
            view()
                .absolute()
                .left(pad)
                .top(pad)
                .w(handle_size)
                .h(handle_size)
                .child(
                    nsh_flow_handle()
                        .node(handle_node)
                        .kind(HandleType::Target)
                        .position(HandleSide::Left),
                )
                .into_element(),
        );
    }

    dots
}

/// The resize controls above the nodes.
///
/// Each control follows the pointer natively; a press on a corner handle
/// wins over the node box under it.
pub(super) fn resize_controls(state: &State, containers: bool) -> impl IntoElement {
    resize_layer(ResizeLayerParts {
        containers,
        registrations: state.core.resize,
        nodes: state.core.nodes,
        placed: state.core.placed,
        live_placed: state.live_placed,
        node_origin: state.core.node_origin,
        snap: state.core.props.snap_to_grid,
        grid: state.core.props.snap_grid,
        extent: state.core.props.node_extent,
        selection: state.core.selection,
        viewport: state.viewport.viewport,
        zoom_source: state.viewport.zoom,
        limits: state.core.limits,
        controller: state.core.controller.clone(),
        interactive: state.core.interactive,
        interactive_prop: state.core.interactive_prop,
        active: signal(0_u32),
        owner: Owner::current(),
    })
}

/// How long a pane context menu waits for a right drag to claim the press.
const RIGHT_CONTEXT_DELAY: Duration = Duration::from_millis(150);

/// Reports the pane's context menu, after the selection's when one exists.
pub(super) fn emit_pane_context_menu(state: &State, flow: Point) {
    let nodes = state.core.nodes.get_untracked();
    let selected = state.core.selection.get_untracked();
    let mut events = Vec::new();

    if !selected.is_empty() {
        events.push(NshFlowViewEvent::SelectionContextMenu(
            SelectionContextMenuEvent {
                nodes: nodes
                    .iter()
                    .filter(|node| selected.contains_node(&node.id))
                    .map(|node| node_snapshot(&selected, node))
                    .collect(),
                position: flow.into(),
            },
        ));
    }

    events.push(NshFlowViewEvent::PaneContextMenu(PaneEvent {
        position: flow.into(),
    }));
    deferred_seq(&state.core.emit, events);
}

/// Marks a secondary press as claimed by a node or edge menu, so its
/// releases do not start a pane pan.
///
/// Settles whatever runs first — a marquee commits where the press lands
/// instead of leaking its auto-pan loop, and an announced burst reports
/// its end before the menus.
fn claim_secondary_press(state: &State, screen: Point) {
    settle_running_gesture(state, Some(screen));

    let gesture = state.gestures.gesture;
    let clock = Rc::clone(&state.gestures.generation);
    let next = clock.get().wrapping_add(1);
    clock.set(next);

    if matches!(gesture.get_untracked(), Gesture::RightPan { .. }) {
        update_right_pan(gesture, |current| {
            if let Gesture::RightPan {
                pan,
                blocked,
                menu_generation,
                ..
            } = current
            {
                *pan = None;
                *blocked = true;
                *menu_generation = next;
            }
        });
    } else {
        gesture.set(Gesture::RightPan {
            pan: None,
            blocked: true,
            menu_generation: next,
        });
    }
}

/// A node under the pointer reports first, then an edge, then the pane. A
/// selected node also reports the selection menu.
#[expect(clippy::too_many_lines, reason = "one branch per menu target")]
pub(super) fn context_menu(state: &State) -> impl Fn(&ContextMenuEvent) + 'static {
    let state = state.clone();

    move |event: &ContextMenuEvent| {
        if !input_allowed(state.core.interactive, state.core.interactive_prop) {
            return;
        }

        // A pointer menu reported right after a right drag must not open;
        // a keyboard or assistive menu is never gated by pointer state.
        // The suppression lives apart from the gesture so a superseding
        // gesture cannot drop it; consuming it collapses a quiet
        // suppression back to idle.
        if event.pointer_type.is_some() && state.gestures.menu_suppressed.replace(None).is_some() {
            collapse_quiet_right_pan(state.gestures.gesture);
            return;
        }

        // Settle first: a folded auto-pan changes the committed viewport,
        // so the hit tests, the selection and the reported position below
        // must read post-fold state. Keyboard menus carry no pointer, so
        // they settle without an anchor.
        let screen = Point {
            x: f64::from(event.position.x.0),
            y: f64::from(event.position.y.0),
        };
        settle_running_gesture(
            &state,
            if event.pointer_type.is_some() {
                Some(screen)
            } else {
                None
            },
        );

        let flow = state
            .viewport
            .viewport
            .get_untracked()
            .screen_to_flow(screen);
        let current_nodes = state.core.nodes.get_untracked();
        let selected = state.core.selection.get_untracked();

        let selection_payload = || SelectionContextMenuEvent {
            nodes: current_nodes
                .iter()
                .filter(|node| selected.contains_node(&node.id))
                .map(|node| node_snapshot(&selected, node))
                .collect(),
            position: flow.into(),
        };

        // One joint resolution: the topmost node or edge by paint stacking,
        // so the menu names the target the pointer sees.
        let width = usable_width(
            state.core.edge_interaction_width.get_untracked(),
            DEFAULT_EDGE_INTERACTION_WIDTH,
        );
        let hits = state.hit_tables();
        let target = hits.target(
            flow,
            width,
            EdgeHitGate::Press {
                global_selectable: state.core.elements_selectable.get_untracked(),
            },
        );

        if let Some(CanvasTarget::Node(hit)) = target {
            let Some(node) = current_nodes
                .iter()
                .find(|node| node.id == hit.payload.id)
                .map(|node| node_snapshot(&selected, node))
            else {
                return;
            };

            claim_secondary_press(
                &state,
                Point {
                    x: f64::from(event.position.x.0),
                    y: f64::from(event.position.y.0),
                },
            );
            let mut events = vec![NshFlowViewEvent::NodeContextMenu(NodeContextMenuEvent {
                node: node.clone(),
                position: flow.into(),
            })];

            if selected.contains_node(&node.id) {
                events.push(NshFlowViewEvent::SelectionContextMenu(selection_payload()));
            }

            deferred_seq(&state.core.emit, events);
            return;
        }

        if let Some(CanvasTarget::Edge { id, .. }) = target {
            let edge = {
                let edges = state.core.edges.get_untracked();

                state
                    .edges_by_id
                    .get_untracked()
                    .get(id)
                    .and_then(|&index| edges.get(index))
                    .map(|edge| edge_snapshot(&selected, edge))
            };

            if let Some(edge) = edge {
                claim_secondary_press(
                    &state,
                    Point {
                        x: f64::from(event.position.x.0),
                        y: f64::from(event.position.y.0),
                    },
                );
                deferred(
                    &state.core.emit,
                    NshFlowViewEvent::EdgeContextMenu(EdgeContextMenuEvent {
                        edge,
                        position: flow.into(),
                    }),
                );
                return;
            }
        }

        // A keyboard or assistive menu opens now; a secondary press waits to
        // see whether a drag claims it, unless dragging pans are off.
        if event.pointer_type.is_none() || !state.core.pan_on_drag.get_untracked() {
            // Invalidate any deferred pane menu first: a press that armed
            // one must not emit a second `PaneContextMenu` when its timer
            // fires after this immediate menu.
            let clock = Rc::clone(&state.gestures.generation);
            let next = clock.get().wrapping_add(1);
            clock.set(next);
            update_right_pan(state.gestures.gesture, |current| {
                if let Gesture::RightPan {
                    menu_generation, ..
                } = current
                {
                    *menu_generation = next;
                }
            });
            emit_pane_context_menu(&state, flow);
            return;
        }

        let clock = Rc::clone(&state.gestures.generation);
        let gesture = state.gestures.gesture;

        // A press claims the pointer: settle whatever runs first — a
        // marquee commits where the press lands — then arm the deferred
        // menu from the post-fold viewport. Menu suppression lives apart
        // in `menu_suppressed`, so there is nothing to carry over.
        let screen = Point {
            x: f64::from(event.position.x.0),
            y: f64::from(event.position.y.0),
        };
        settle_running_gesture(&state, Some(screen));

        let generation = clock.get().wrapping_add(1);
        clock.set(generation);
        let viewport = state.viewport.viewport.get_untracked();
        let flow = viewport.screen_to_flow(screen);
        gesture.set(Gesture::RightPan {
            pan: Some(RightPan {
                start: screen,
                viewport,
                flow,
                tracking: false,
                moved: false,
                started: false,
                reports: Reports::of(state.core.cx),
            }),
            blocked: false,
            menu_generation: generation,
        });

        let delayed = state.clone();
        set_timeout(RIGHT_CONTEXT_DELAY, move || {
            let current = delayed.gestures.gesture.get_untracked();

            if !matches!(
                current,
                Gesture::RightPan {
                    menu_generation,
                    ..
                } if menu_generation == generation
            ) {
                return;
            }

            if !input_allowed(delayed.core.interactive, delayed.core.interactive_prop) {
                update_right_pan(delayed.gestures.gesture, |current| {
                    if let Gesture::RightPan { pan, .. } = current {
                        *pan = None;
                    }
                });
                collapse_quiet_right_pan(delayed.gestures.gesture);
                return;
            }

            let pan = delayed
                .gestures
                .gesture
                .with_untracked(|current| match current {
                    Gesture::RightPan { pan, .. } => pan.as_ref().copied(),
                    _ => None,
                });

            let Some(pan) = pan else {
                return;
            };

            if pan.tracking || pan.moved || pan.started {
                return;
            }

            update_right_pan(delayed.gestures.gesture, |current| {
                if let Gesture::RightPan { pan, .. } = current {
                    *pan = None;
                }
            });
            collapse_quiet_right_pan(delayed.gestures.gesture);
            emit_pane_context_menu(&delayed, pan.flow);
        });
    }
}
