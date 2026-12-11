//! The overlay layers of the flow view.
//!
//! This module draws what floats above the graph: the grid behind it, the
//! reconnect dots of selected edges, the in-progress connection line and its
//! end dot, the selection marquee, the edge labels, and the attribution.
//! The node layer pulls the reconnect dots in; the composition root places
//! the rest.

use std::rc::Rc;
use std::time::Duration;

use nsh_base::theme;
use nsh_core::prelude::*;
use nsh_core::shader::Shader;

use crate::bridge::{
    ConnectionLineRender, EdgeContextMenuEvent, NodeContextMenuEvent, PaneEvent, PanelPosition,
    SelectionContextMenuEvent,
};
use crate::components::background::{BackgroundSpec, paint_background};
use crate::components::geom::px;
use crate::components::handle::nsh_flow_handle;
use crate::components::overlays::{default_attribution, nsh_flow_edge_text};
use crate::components::resizer::{ResizeLayerParts, resize_layer};
use crate::components::tokens;
use crate::core::hit::HandleKind;
use crate::core::viewport::{Point, Viewport};

use super::super::NODE_CHROME_PADDING;
use super::super::emit::{deferred, deferred_seq};
use super::super::hit::{EdgeHitGate, edge_at_flow_point, node_at_flow_point};
use super::super::paint::{paint_marquee, reconnect_endpoint_view, resolved_connection_line};
use super::super::payload::{edge_hidden, edge_label, edge_reconnectable};
use super::super::placement::{
    BuiltInKind, EdgeLayer, NodeIndex, edge_in_layer, edge_overlaps, parented_ids, rect_has_area,
    route_edge,
};
use super::super::{
    BoxGesture, DEFAULT_EDGE_INTERACTION_WIDTH, NshFlowViewEvent, input_allowed, visible_flow_rect,
};
use super::State;
use super::gestures::{
    Gesture, RightPan, collapse_quiet_right_pan, settle_running_gesture, update_right_pan,
};
use super::listeners::{current_connection_mode, current_connection_mode_untracked};

/// The grid behind the graph.
///
/// The grid is the first painted layer: behind the edges and the nodes,
/// and moved by the same animated transform, so it follows a gesture
/// natively. It covers the visible rectangle plus overscan, and the
/// committed viewport recenters it when a gesture ends.
pub(super) fn background_grid(
    state: &State,
    auto_gesture_x: AnimatedNode,
    auto_gesture_y: AnimatedNode,
) -> impl IntoElement {
    let background = state.core.background;
    let viewport = state.viewport.viewport;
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

/// The compiled grid program, or `None` when this platform cannot draw one.
fn shader_program(program: Stored<Option<GridProgram>>) -> Option<Shader> {
    match program.with(|cached| cached.clone()) {
        Some(GridProgram::Ready(shader)) => return Some(shader),
        Some(GridProgram::Unavailable) => return None,
        None => {}
    }

    if !shaders_available() {
        return None;
    }

    match crate::components::background_shader::grid_shader() {
        Ok(shader) => {
            program.replace(Some(GridProgram::Ready(shader.clone())));

            Some(shader)
        }
        Err(error) if crate::components::background_shader::missing_compiler(&error) => None,
        Err(error) => {
            log::warn!(target: "nsh_flow::grid", "the grid shader: {error}");

            program.replace(Some(GridProgram::Unavailable));

            None
        }
    }
}

/// The transform and layers a grid frame reads.
#[derive(Clone, Copy)]
struct GridTransform {
    auto_gesture_x: AnimatedNode,
    auto_gesture_y: AnimatedNode,
    pan_x: AnimatedValue,
    pan_y: AnimatedValue,
    zoom: AnimatedNode,
    viewport: Signal<Viewport>,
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

    let pan_total_x = auto_gesture_x.add(&pan_x);
    let pan_total_y = auto_gesture_y.add(&pan_y);
    let ink = spec.color().map_or_else(
        || color(tokens::color(tokens::BACKGROUND_PATTERN, || theme().border)),
        Hsla::from,
    );
    let fill = spec.bg().map_or(NO_FILL, Hsla::from);
    let pattern = crate::components::background_shader::GridPattern {
        variant: spec.variant(),
        gap: spec.gap(),
        size: spec.size(),
        offset: (spec.offset().x, spec.offset().y),
        ink,
        fill,
    };
    let uniforms = crate::components::background_shader::grid_uniforms(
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
            crate::components::background_shader::mode_of(&pattern),
        )
        .uniform("ink", uniforms.ink)
        .uniform("fill", uniforms.fill)
        .absolute()
        .inset_0()
        .origin_top_left()
        .pointer_events(PointerEvents::None)
}

/// The grid as a painted mark field, the fallback without shaders.
fn canvas_layer(spec: BackgroundSpec, transform: GridTransform) -> impl IntoElement {
    let GridTransform {
        auto_gesture_x,
        auto_gesture_y,
        pan_x,
        pan_y,
        zoom,
        viewport,
        size,
    } = transform;

    // The painted pattern sits in the same gesture translation as the graph,
    // so a pan moves it with the nodes; the committed viewport recenters its
    // overscanned area when the gesture ends.
    view()
        .absolute()
        .inset_0()
        .origin_top_left()
        .bind_translate_x(&auto_gesture_x)
        .bind_translate_y(&auto_gesture_y)
        .pointer_events(PointerEvents::None)
        .child(
            canvas(move || {
                let current = viewport.get();
                let (width, height) = size.get();
                let visible = visible_flow_rect(current, (width, height));

                paint_background(
                    Painter::new(),
                    spec,
                    &pan_x,
                    &pan_y,
                    &zoom,
                    visible,
                    current.zoom,
                )
            })
            .absolute()
            .inset_0()
            .pointer_events(PointerEvents::None),
        )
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
/// reconnects that end while the other stays fixed. The dots read the
/// selection value, so they track the source even while a payload flag is
/// still converging; the read is untracked like the rest of this island, so
/// a value write at drag start cannot rebuild the views the native pan
/// claimed. Paint keeps reading the derived flag by design.
pub(super) fn reconnect_dots(state: &State) -> Vec<AnyElement> {
    let mut dots = Vec::new();

    if state.gestures.edges_reconnectable {
        let selected = state.core.selection.get_untracked();
        for edge in state.core.edges.get().iter().filter(|edge| {
            selected.contains_edge(&edge.id)
                && edge_reconnectable(edge, state.gestures.edges_reconnectable)
        }) {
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
                edge,
                &target,
                &source,
                state.gestures.reconnect_radius,
                state.gestures.conn_x,
                state.gestures.conn_y,
            ));
            dots.push(reconnect_endpoint_view(
                &state.gestures.hub,
                edge,
                &source,
                &target,
                state.gestures.reconnect_radius,
                state.gestures.conn_x,
                state.gestures.conn_y,
            ));
        }
    }

    dots
}

/// The connection line's end dot.
///
/// The line's end dot: its position is the fixed anchor, kept current by a
/// style binding of the gesture state, plus the animated offset. It floats
/// over the handle it left; a press there belongs to the handle, not this
/// decoration.
pub(super) fn end_dot(state: &State) -> impl IntoElement {
    // The line's end dot: its position is the fixed anchor, kept current by
    // a style binding of the gesture state, plus the animated offset. The
    // divisor is the displayed zoom, matching the layer's scale.
    let end_offset_x = state
        .gestures
        .conn_x
        .sub(&state.viewport.auto_x)
        .div(&state.viewport.zoom_display);
    let end_offset_y = state
        .gestures
        .conn_y
        .sub(&state.viewport.auto_y)
        .div(&state.viewport.zoom_display);
    let has_custom_line = state.gestures.connection_line_component.is_some();
    // The dot shares the line's resolved fallback: the connection token when
    // the theme sets it, else the `primary` role the line falls back to.
    let dot_fallback = color(tokens::color(tokens::CONNECTION_STROKE, || theme().primary)).into();
    let dot_ink = resolved_connection_line(
        state.gestures.connection_line_style.as_ref(),
        dot_fallback,
        tokens::number(tokens::CONNECTION_WIDTH, 2.0),
    )
    .0;
    let dot_hub = state.gestures.hub.clone();
    let opacity_hub = dot_hub.clone();
    let live_pointer = state.gestures.live_pointer;
    let opacity_pointer = live_pointer;
    let connection_state = state.gestures.connection_state;
    // The dot is its own decoration, not the line's width: a 2-point styled
    // line would otherwise leave a 2-point dot that reads as part of the
    // dash. The reference marks the pointer end with a 6-point dot.
    let dot_size = CONNECTION_END_DOT;

    view()
        .absolute()
        .size(nsh_core::element::px(px(dot_size)))
        .rounded_full()
        .bg(move || {
            let valid = live_pointer
                .get()
                .and_then(|point| dot_hub.live_connection_at(point));

            match valid {
                Some(live) if !live.valid => AdaptiveColor::from(color(theme().ring)),
                _ => AdaptiveColor::from(dot_ink),
            }
        })
        .left(move || {
            nsh_core::element::px(connection_state.get().map_or(0.0, |active| {
                px(crate::core::hit::handle_anchor(&active.from).x - dot_size * 0.5)
            }))
        })
        .top(move || {
            nsh_core::element::px(connection_state.get().map_or(0.0, |active| {
                px(crate::core::hit::handle_anchor(&active.from).y - dot_size * 0.5)
            }))
        })
        .bind_translate_x(&end_offset_x)
        .bind_translate_y(&end_offset_y)
        .opacity(move || {
            // A snapped line ends on the target handle's own dot, so the
            // pointer dot would only float beside it: hide it while the
            // snap holds, and show it at the pointer otherwise.
            let snapped = opacity_pointer
                .get()
                .and_then(|point| opacity_hub.live_connection_at(point))
                .is_some_and(|live| live.valid && live.snap.is_some());

            if connection_state.get().is_some() && !has_custom_line && !snapped {
                1.0_f32
            } else {
                0.0_f32
            }
        })
        // It floats over the handle it left; a press there belongs to the
        // handle, not this decoration.
        .pointer_events(PointerEvents::None)
        .into_element()
}

/// The diameter of the dot marking a connection's pointer end, in points.
const CONNECTION_END_DOT: f64 = 6.0;

/// The connection's end dot, above every layer.
///
/// The built-in line paints on the root preview canvas, so the dot rides the
/// same flow transform on its own root layer: it never sits under a container
/// or a node while the line is above them.
pub(super) fn end_dot_layer(state: &State) -> impl IntoElement {
    let pan_x = state.viewport.pan_x;
    let pan_y = state.viewport.pan_y;
    let auto_x = state.viewport.auto_x;
    let auto_y = state.viewport.auto_y;
    let gesture_x = state.viewport.gesture_offset_x;
    let gesture_y = state.viewport.gesture_offset_y;
    let zoom_display = state.viewport.zoom_display;

    view()
        .absolute()
        .left(nsh_core::element::px(0.0))
        .top(nsh_core::element::px(0.0))
        .origin_top_left()
        .bind_translate_x(&pan_x.add(&auto_x).add(&gesture_x))
        .bind_translate_y(&pan_y.add(&auto_y).add(&gesture_y))
        .bind_scale(&zoom_display)
        .pointer_events(PointerEvents::None)
        .child(end_dot(state))
}

/// The custom connection line layer.
///
/// When the app renders the in-progress line itself, the built-in line and
/// end dot stay hidden; the renderer draws in flow coordinates inside the
/// canvas transform.
pub(super) fn custom_line(state: &State) -> Option<impl IntoElement> {
    state
        .gestures
        .connection_line_component
        .as_ref()
        .map(|renderer| {
            let renderer = renderer.clone();
            let hub = state.gestures.hub.clone();
            let container = state.gestures.connection_line_container_class.clone();
            let kind = state.gestures.connection_line_kind;
            let pan_x = state.viewport.pan_x;
            let pan_y = state.viewport.pan_y;
            let auto_x = state.viewport.auto_x;
            let auto_y = state.viewport.auto_y;
            let gesture_x = state.viewport.gesture_offset_x;
            let gesture_y = state.viewport.gesture_offset_y;
            let zoom_display = state.viewport.zoom_display;
            let live_pointer = state.gestures.live_pointer;

            view()
                .absolute()
                .inset_0()
                .origin_top_left()
                .bind_translate_x(&pan_x.add(&auto_x).add(&gesture_x))
                .bind_translate_y(&pan_y.add(&auto_y).add(&gesture_y))
                .bind_scale(&zoom_display)
                .app_class(move || container.clone())
                .pointer_events(PointerEvents::None)
                .child(dynamic(move || {
                    let Some(active) = hub.state().get() else {
                        return view().into_element();
                    };

                    let from = crate::core::hit::handle_anchor(&active.from);
                    let live = live_pointer
                        .get()
                        .and_then(|point| hub.live_connection_at(point));
                    let to = match live {
                        Some(live) => live.snap.unwrap_or(live.pointer),
                        None => active.start,
                    };
                    let render = ConnectionLineRender {
                        from,
                        to,
                        kind,
                        valid: live.is_some_and(|live| live.valid),
                    };

                    renderer.render("connection-line", render).into_element()
                }))
                .into_element()
        })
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

/// The edge labels above the canvas.
///
/// Edge labels are flow-space views above the canvas, so they measure their
/// own text and follow the pan/zoom transform. A registered edge type draws
/// the edge's content, label included; the built-in label would sit under
/// it.
pub(super) fn edge_labels(state: &State, layer: EdgeLayer) -> AnyElement {
    let label_edges = state.core.edges;
    let label_nodes = state.core.placed;
    let label_types = state.core.edge_types;
    let label_hub = state.gestures.hub.clone();
    let label_defaults = state.gestures.default_edge_options.clone();
    let label_connection_rule = state.core.props.connection_rule;
    let label_live = state.gestures.live_drag;
    let label_mode = state.core.z_index_mode;
    let owned = state.clone();

    dynamic(move || {
        // A handle that registers at a new place moves the endpoints the
        // labels route against; rerun when its measurement lands, like the
        // painted edges do.
        if let Some(version) = label_hub.registry().version() {
            let _ = version.get();
        }

        // Borrow the payloads instead of deep-cloning every node and edge on
        // each label rebuild.
        label_nodes.with(|node_list| {
            label_edges.with(|edge_list| {
                label_types.with(|registered| {
                    label_live.with(|live| {
                        let visible = owned.visible_rect();
                        let mut labels: Vec<AnyElement> = Vec::new();
                        let index = NodeIndex::new(node_list);

                        let mode = label_mode.get();
                        let connection_mode = current_connection_mode(label_connection_rule);
                        let parented = parented_ids(node_list.payloads());

                        for edge in edge_list.iter() {
                            // Each edge has one label, in the band its layer
                            // paints: below the nodes for a regular edge, over
                            // the container for one that reaches a child.
                            if !edge_in_layer(layer, edge, &parented, mode) {
                                continue;
                            }

                            // A registered edge type draws the edge's content, label
                            // included; the built-in label would sit under it.
                            let custom = edge.edge_type.as_deref().is_some_and(|name| {
                                registered.iter().any(|entry| entry.kind == name)
                            });

                            if custom {
                                continue;
                            }

                            let Some(label) = edge_label(edge) else {
                                continue;
                            };

                            let Some((source, target)) = index.pair(edge) else {
                                continue;
                            };

                            if edge_hidden(edge, source.payload, target.payload) {
                                continue;
                            }

                            if let Some(rect) = visible
                                && (!rect_has_area(rect)
                                    || !edge_overlaps(source.rect, target.rect, rect))
                            {
                                continue;
                            }

                            let Some(routed) = route_edge(
                                edge,
                                &index,
                                label_hub.registry(),
                                label_defaults.as_ref(),
                                connection_mode,
                                live.as_ref().map(super::gestures::LiveDrag::offsets),
                            ) else {
                                continue;
                            };

                            labels.push(
                                nsh_flow_edge_text()
                                    .x(routed.path.label_x)
                                    .y(routed.path.label_y)
                                    .label(label)
                                    .show_bg(edge.label_show_bg.unwrap_or(true))
                                    .bg_padding(edge.label_bg_padding.unwrap_or(4.0))
                                    .bg_radius(edge.label_bg_radius.unwrap_or(2.0))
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
        edges: state.core.edges,
        placed: state.core.placed,
        live_drag: state.gestures.live_drag,
        node_origin: state.core.node_origin,
        snap: state.core.props.snap_to_grid,
        grid: state.core.props.snap_grid,
        extent: state.core.props.node_extent,
        selection: state.core.selection,
        viewport: state.viewport.viewport,
        zoom_display: state.viewport.zoom_display,
        zoom_source: state.viewport.zoom,
        limits: state.core.limits,
        controller: state.core.controller.clone(),
        emit: Rc::clone(&state.core.emit),
        interactive: state.core.interactive,
        interactive_prop: state.core.interactive_prop,
        // Snapshotted when the layer is built, so every path that reads it
        // agrees on one value for this mount.
        live_gestures: state.core.live_gestures.get_untracked(),
        version: signal(0_u64),
        active: stored(0_u32),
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
                    .cloned()
                    .collect(),
                position: flow,
            },
        ));
    }

    events.push(NshFlowViewEvent::PaneContextMenu(PaneEvent {
        position: flow,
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
        let placed_nodes = state.core.placed.get_untracked();
        let selected = state.core.selection.get_untracked();

        let selection_payload = || SelectionContextMenuEvent {
            nodes: current_nodes
                .iter()
                .filter(|node| selected.contains_node(&node.id))
                .cloned()
                .collect(),
            position: flow,
        };

        if let Some(hit) = node_at_flow_point(&placed_nodes, flow) {
            let Some(node) = current_nodes
                .iter()
                .find(|node| node.id == hit.payload.id)
                .cloned()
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
                position: flow,
            })];

            if selected.contains_node(&node.id) {
                events.push(NshFlowViewEvent::SelectionContextMenu(selection_payload()));
            }

            deferred_seq(&state.core.emit, events);
            return;
        }

        let width = state
            .core
            .edge_interaction_width
            .get_untracked()
            .filter(|width| width.is_finite() && *width >= 0.0)
            .unwrap_or(DEFAULT_EDGE_INTERACTION_WIDTH);
        let hit_edge = state.core.edges.with(|edges| {
            edge_at_flow_point(
                &placed_nodes,
                edges,
                state.gestures.hub.registry(),
                state.gestures.default_edge_options.as_ref(),
                current_connection_mode_untracked(state.core.props.connection_rule),
                flow,
                width,
                EdgeHitGate::Press {
                    global_selectable: state.core.elements_selectable.get_untracked(),
                },
            )
        });

        if let Some(edge) = hit_edge.and_then(|id| {
            state
                .core
                .edges
                .with_untracked(|edges| edges.iter().find(|edge| edge.id == id).cloned())
        }) {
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
                    position: flow,
                }),
            );
            return;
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
