//! Canvas painting for the flow canvas.
//!
//! Edge sets, markers, the in-progress connection line and the selection
//! marquee paint in flow coordinates under the shared pan and zoom.

use super::placement::{EdgeVisibility, EdgeVisibilitySet, PaintZ, RoutedEdge};
use super::{
    ANIMATED_DASH, ANIMATED_DASH_GAP, AccessibilityRole, Accessible, ActiveConnection,
    AnimatedNode, AnimatedValue, AnyElement, BoxGesture, CONNECTION_CURVATURE_FRACTION,
    CONNECTION_DASH, CONNECTION_GAP, CanvasArg, ConnectionContext, ConnectionLineKind,
    ConnectionLineStyle, Cursor, EdgeInsets, EdgeMarker, EdgePaint, EdgeRender, FlowPosition, Ink,
    Interactive, IntoElement, MarkerType, Memo, Painter, PanEvent, RegisteredHandle,
    SELECTION_DASH, SELECTION_FILL_OPACITY, SELECTION_GAP, Signal, Styled, color, handle_anchor,
    marker_triangle, theme, tokens, view,
};
use crate::bridge::HandleType;
use crate::components::connect::pan_activation;
use crate::components::geom::px;

use crate::core::edges::PathKind;
use crate::core::viewport::Point;

/// How much wider the focused edge's ring re-stroke is than the edge: the
/// bright selected/hovered stroke keeps the base width, so the extra width
/// is what reads as focus rather than selection.
const EDGE_FOCUS_RING_WIDTH: f32 = 2.0;

/// Whether an edge paints with the bright ink: it is selected, hovered,
/// or keyboard-focused. All three states share the selected ink, so the
/// edge brightens as the pointer reaches it and as focus lands on it.
fn edge_is_bright(selected: bool, hovered: Option<&str>, focused: Option<&str>, id: &str) -> bool {
    selected || hovered == Some(id) || focused == Some(id)
}

/// Whether the sub-pixel width LOD hides `edge` from this paint pass.
///
/// The predicate is shared by the edge canvases, built-in labels, custom edge
/// content and the dash gate so every edge surface makes the same decision:
/// selected, hovered and keyboard-focused edges stay, as do edges carried by
/// a running drag (their incident bypass) and edges with markers (a marker is
/// visible at low zoom even when the stroke width is sub-pixel). All other
/// edges stay hit-testable and Tab-reachable through the independent hit and
/// focus tables even while their stroke is elided.
pub(super) fn edge_lod_hides(
    edge: &EdgeRender,
    marked: bool,
    subpixel_elide: bool,
    selected_edges: &std::collections::BTreeSet<String>,
    hovered: Option<&str>,
    focused: Option<&str>,
    drag_ids: Option<&std::collections::BTreeSet<String>>,
) -> bool {
    if !subpixel_elide {
        return false;
    }

    let bright = edge_is_bright(
        selected_edges.contains(&edge.id),
        hovered,
        focused,
        &edge.id,
    );
    let drag_incident = drag_ids.is_some_and(|ids| {
        ids.contains(edge.source.as_str()) || ids.contains(edge.target.as_str())
    });

    !bright && !drag_incident && !marked
}

/// How a canvas spells the live viewport transform: scale first, or
/// translate first.
///
/// Both spellings draw the identical picture (`zoom*p + pan` either way);
/// they differ in what the platform keeps for the drawing: scale-first
/// keeps viewport-sized compositor layers, while translate-first grows a
/// pan-margin layer the platform composites pans over. Which one a canvas
/// paints is the caller's call (the edge canvases switch at
/// `MARGIN_FREE_EDGE_LIMIT`; the preview line and the background grid
/// always paint scale-first).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TransformOrder {
    /// Scale by the zoom, then translate by the pan over the zoom.
    ScaleFirst,

    /// Translate by the pan, then scale by the zoom.
    TranslateFirst,
}

/// Applies the live viewport transform to `painter` in `order`.
///
/// `live_x` and `live_y` are the pan expressions the canvas follows — the
/// committed pan plus the auto-pan and gesture terms where the canvas
/// carries them, or the committed pan alone where a wrapper layer carries
/// the rest — and `zoom` is the display zoom expression. This spells only
/// the painter operations; the layer transforms bound on views
/// (`bind_translate` / `bind_scale`) are a different platform path and
/// stay separate.
pub(crate) fn live_transform(
    painter: Painter,
    live_x: &AnimatedNode,
    live_y: &AnimatedNode,
    zoom: &AnimatedNode,
    order: TransformOrder,
) -> Painter {
    match order {
        TransformOrder::ScaleFirst => painter
            .scale(zoom, zoom)
            .translate(&live_x.div(zoom), &live_y.div(zoom)),
        TransformOrder::TranslateFirst => painter.translate(live_x, live_y).scale(zoom, zoom),
    }
}

/// The screen stroke width below which the sub-pixel LOD elides an
/// unhighlighted edge, in screen points.
pub(super) const SUBPIXEL_EDGE_SCREEN_WIDTH: f64 = 0.5;

/// The indices of the edges one layer paints, in paint order: its edges
/// stable-sorted by z.
///
/// Partitioning before sorting paints the same sequence as sorting every
/// edge and then keeping the layer's: `PaintZ::edge_z` reads only the edge
/// and the precomputed z tables (never another edge, never this edge's
/// position), the stable sort keeps equal-z edges in payload order, and
/// filtering preserves payload order — so sort-then-filter and
/// filter-then-sort both yield the layer's subsequence of the one stable
/// order. Only the layer's subset pays the sort.
fn layer_edges_in_paint_order(
    edges: &[EdgeRender],
    routed: &[Option<RoutedEdge>],
    visibility: &[EdgeVisibility],
    paint: &EdgePaint<'_>,
    z: &PaintZ,
) -> Vec<usize> {
    let mut ordered: Vec<usize> = (0..edges.len())
        .filter(|&index| {
            if !visibility
                .get(index)
                .is_some_and(|entry| entry.in_layer(paint.layer, paint.mode))
            {
                return false;
            }

            // Sub-pixel LOD runs before ordering: an edge the shared
            // predicate hides never paints, so it must not pay for the sort
            // or the per-edge visibility/routed checks in the loop.
            let marked = routed
                .get(index)
                .and_then(Option::as_ref)
                .is_some_and(|edge| {
                    edge.resolved.marker_start.is_some() || edge.resolved.marker_end.is_some()
                });

            let hidden = edge_lod_hides(
                &edges[index],
                marked,
                paint.subpixel_elide,
                paint.selected_edges,
                paint.hovered,
                paint.focused,
                paint.drag_ids,
            );

            if hidden {
                #[cfg(feature = "stats")]
                crate::stats::record_edge_lod_elided();
            }

            !hidden
        })
        .collect();

    ordered.sort_by_key(|&index| z.edge_z(&edges[index]));
    ordered
}

/// Paints the edges `paint.layer` selects onto `painter`.
///
/// Routing, visibility classification and paint z all arrive precomputed
/// from the view's shared memos (`routed`, `visibility`, `z`): this pass
/// only orders, culls by the stored classification (with the incident
/// drag bypass combined here, as the labels do), and strokes. The routed
/// entries align with `edges` by index.
pub(super) fn paint_edge_set(
    mut painter: Painter,
    edges: &[EdgeRender],
    paint: &EdgePaint<'_>,
    routed: &[Option<RoutedEdge>],
    visibility: &EdgeVisibilitySet,
    z: &PaintZ,
) -> Painter {
    // Edges paint by z-index, ties in graph order. A selected edge gains
    // 1000 when elevation is on and the mode is not manual, and an edge
    // touching a parented or elevated-selected endpoint rides that node's z,
    // so a selection is never buried under another edge at a crossing.
    // The default marker ink parses once for the whole pass, not per marker.
    let default_marker_ink = paint.default_marker_color.and_then(Ink::parse);
    let ordered = layer_edges_in_paint_order(edges, routed, &visibility.edges, paint, z);

    for index in ordered {
        let edge = &edges[index];
        let Some(entry) = visibility.edges.get(index) else {
            #[cfg(feature = "stats")]
            crate::stats::record_edge_culled();

            continue;
        };

        // An edge incident to the dragged set paints even when its
        // committed endpoint boxes sit outside the visible rect: the
        // endpoints follow the drag, so culling it would break the edge
        // at the cursor mid-gesture. The stored classification carries
        // the drag candidacy; the bypass combines with it here. A hidden
        // edge or endpoint never paints, drag or not.
        if !entry.shown(edge, paint.drag_ids) {
            #[cfg(feature = "stats")]
            crate::stats::record_edge_culled();

            continue;
        }

        let Some(routed_edge) = routed.get(index).and_then(Option::as_ref) else {
            #[cfg(feature = "stats")]
            crate::stats::record_edge_culled();

            continue;
        };
        let routed = &routed_edge.path;
        let resolved = &routed_edge.resolved;

        let bright = edge_is_bright(
            paint.selected_edges.contains(&edge.id),
            paint.hovered,
            paint.focused,
            &edge.id,
        );

        let stroke = if bright {
            paint.selected_stroke
        } else {
            paint.stroke
        };

        painter = painter.stroke_color(stroke).line_width(paint.width);

        if resolved.animated {
            painter = painter
                .line_dash(&[ANIMATED_DASH, ANIMATED_DASH_GAP])
                .line_dash_offset(paint.dash_offset.clone());
        } else {
            painter = painter.line_dash(&[]);
        }

        // One painted edge per pass: the focus ring below re-strokes the
        // same path, but the counters count edges and path characters,
        // not stroke operations, so the ring adds neither.
        #[cfg(feature = "stats")]
        crate::stats::record_edge_painted(routed.path.path.len());

        painter = painter.stroke_svg(&routed.path.path);

        // The focus ring re-strokes the same path in the ring ink, wider
        // than the bright stroke a selected or hovered edge takes: focus is
        // its own state, not a brighter selection.
        if paint.focused == Some(edge.id.as_str()) {
            painter = painter
                .stroke_color(paint.focus_ring)
                .line_width(paint.width + EDGE_FOCUS_RING_WIDTH)
                .line_dash(&[])
                .stroke_svg(&routed.path.path)
                .stroke_color(stroke)
                .line_width(paint.width);
        }

        painter = paint_edge_markers(
            painter,
            routed_edge,
            paint.marker_fallback,
            default_marker_ink,
            paint.width,
        );
    }

    painter
}

/// The ink a marker paints with: its own parsed color, else the view's
/// default marker color, else `fallback` (the `nshf-marker` token, else
/// the `muted-foreground` role at full opacity).
///
/// The marker's color parses once during option resolution
/// (`ResolvedEdgeOptions::marker_start_ink` / `marker_end_ink`), so paint
/// only walks the precedence chain, never re-parses per replay.
fn marker_ink(parsed: Option<Ink>, default_ink: Option<Ink>, fallback: Ink) -> Ink {
    parsed.or(default_ink).unwrap_or(fallback)
}

/// Paints one edge's marker at `tip`, pointing along `direction`.
///
/// The symbol is drawn in a 20-unit viewBox scaled into a
/// `width` × `height` viewport measured in stroke widths (20 each by
/// default) with a meet fit, its tip at the path end and its wings
/// 5 units back and 4 units out — so by default the arrow renders
/// 5pt long and 8pt wide per point of edge stroke.
/// `edge_width` is the edge's stroke width in flow points. Markers
/// always paint after (above) their edge's path stroke.
///
/// An open arrow strokes its two arms (round cap and join); a closed
/// arrow fills its triangle and strokes its outline in the same ink.
fn paint_marker(
    painter: Painter,
    marker: &EdgeMarker,
    tip: Point,
    direction: Point,
    ink: Ink,
    edge_width: f32,
) -> Painter {
    let scale = marker
        .width
        .filter(|width| width.is_finite())
        .unwrap_or(20.0)
        .min(
            marker
                .height
                .filter(|height| height.is_finite())
                .unwrap_or(20.0),
        )
        / 20.0
        * f64::from(edge_width);

    let Some([tip, left, right]) = marker_triangle(tip, direction, 5.0 * scale, 8.0 * scale) else {
        return painter;
    };

    let stroke = marker
        .stroke_width
        .filter(|width| width.is_finite() && *width > 0.0)
        .unwrap_or(1.0)
        * scale;

    // Markers always paint solid: an animated edge's dash pattern and
    // marching offset belong to the path stroke only and must not clip
    // the marker arms as the dashes move along the edge.
    let painter = painter.line_dash(&[]);

    match marker.kind {
        MarkerType::Arrow => painter
            .begin_path()
            .move_to(px(left.x), px(left.y))
            .line_to(px(tip.x), px(tip.y))
            .line_to(px(right.x), px(right.y))
            .stroke_style(ink)
            .line_width(px(stroke))
            .line_cap(nsh_core::canvas::LineCap::Round)
            .line_join(nsh_core::canvas::LineJoin::Round)
            .stroke(),
        MarkerType::ArrowClosed => {
            let trace = |painter: Painter| {
                painter
                    .begin_path()
                    .move_to(px(tip.x), px(tip.y))
                    .line_to(px(left.x), px(left.y))
                    .line_to(px(right.x), px(right.y))
                    .close_path()
            };

            let painter = trace(painter).fill_style(ink).fill();

            trace(painter)
                .stroke_style(ink)
                .line_width(px(stroke))
                .line_cap(nsh_core::canvas::LineCap::Round)
                .line_join(nsh_core::canvas::LineJoin::Round)
                .stroke()
        }
    }
}

/// Paints both markers of an edge after its path.
///
/// The tips sit on the routed endpoints: the sampled polyline's first and
/// last points are exactly the source and target endpoints for every kind
/// (the path-only route builds no polyline to read them from).
fn paint_edge_markers(
    painter: Painter,
    routed_edge: &RoutedEdge,
    fallback: Ink,
    default_ink: Option<Ink>,
    edge_width: f32,
) -> Painter {
    let mut painter = painter;

    if let Some(marker) = routed_edge.resolved.marker_start.as_ref() {
        painter = paint_marker(
            painter,
            marker,
            routed_edge.source.point,
            routed_edge.path.source_tangent,
            marker_ink(routed_edge.resolved.marker_start_ink, default_ink, fallback),
            edge_width,
        );
    }

    if let Some(marker) = routed_edge.resolved.marker_end.as_ref() {
        painter = paint_marker(
            painter,
            marker,
            routed_edge.target.point,
            routed_edge.path.target_tangent,
            marker_ink(routed_edge.resolved.marker_end_ink, default_ink, fallback),
            edge_width,
        );
    }

    painter
}

/// One invisible reconnect hit view at a moved endpoint.
///
/// The view's pan claims the gesture so the node cannot drag; its drop
/// resolves from the fixed endpoint, which is never a candidate itself.
pub(super) fn reconnect_endpoint_view(
    hub: &ConnectionContext,
    edge: &EdgeRender,
    fixed: &RegisteredHandle,
    moved: &RegisteredHandle,
    radius: f64,
    conn_x: AnimatedValue,
    conn_y: AnimatedValue,
) -> AnyElement {
    // Offset the hit view outward along the handle's side, past the dot it
    // shares the point with, so a press on the handle still starts a
    // connection and the ring just outside it grabs the edge end. The views
    // render below the nodes, so the dot wins where they meet, as the
    // reference's edge updaters do under its node layer.
    let anchor = handle_anchor(moved);
    let offset = radius + moved.rect.width * 0.5;
    let center = match moved.position {
        crate::core::edges::FlowPosition::Left => Point {
            x: anchor.x - offset,
            y: anchor.y,
        },
        crate::core::edges::FlowPosition::Right => Point {
            x: anchor.x + offset,
            y: anchor.y,
        },
        crate::core::edges::FlowPosition::Top => Point {
            x: anchor.x,
            y: anchor.y - offset,
        },
        crate::core::edges::FlowPosition::Bottom => Point {
            x: anchor.x,
            y: anchor.y + offset,
        },
    };
    let diameter = radius * 2.0;

    let start_hub = hub.clone();
    let start_fixed = fixed.clone();
    let start_edge = edge.clone();
    let start_side = HandleType::from(moved.kind);
    let end_hub = hub.clone();
    let pan_hub = hub.clone();
    let label = format!(
        "reconnect {} {} {}",
        edge.id,
        crate::components::connect::kind_tag(moved.kind),
        moved.id.as_deref().unwrap_or("default"),
    );

    view()
        .absolute()
        .left(nsh_core::element::px(px(center.x - radius)))
        .top(nsh_core::element::px(px(center.y - radius)))
        .size(nsh_core::element::px(px(diameter)))
        .hit_slop(EdgeInsets::all(nsh_core::element::px(px(radius))))
        .cursor(Cursor::Move)
        .pan_values(Some(&conn_x), Some(&conn_y))
        // A locked canvas must not have the dot swallow the gesture.
        .pan_enabled(move || pan_hub.input_allowed())
        .pan_activation(pan_activation(hub.drag_threshold()))
        .role(AccessibilityRole::Button)
        .label(label)
        .on_pan_start(move |event: &PanEvent| {
            if !start_hub.input_allowed() {
                return;
            }

            start_hub.emit_reconnect_start(&start_edge, start_side);
            let origin = Point {
                x: f64::from(event.origin.x.0),
                y: f64::from(event.origin.y.0),
            };
            start_hub.begin_pan(start_fixed.clone(), anchor, origin, Some(&start_edge));
        })
        .on_pan_end(move |event: &PanEvent| {
            if event.cancelled || !end_hub.input_allowed() {
                end_hub.cancel_pan();
            } else {
                end_hub.finish_pan(event.value_x.unwrap_or(0.0), event.value_y.unwrap_or(0.0));
            }
        })
        .into_element()
}

/// The in-progress line's resolved ink, width, and dash.
///
/// A style prop wins per field; an absent or unusable prop falls back to the
/// caller's resolved fallback (the connection tokens over the
/// `muted-foreground` role and the 1-point default, read in
/// [`paint_connection`]).
pub(super) fn resolved_connection_line(
    style: Option<&ConnectionLineStyle>,
    fallback_ink: Ink,
    fallback_width: f64,
) -> (Ink, f64, bool) {
    let ink = style
        .and_then(|style| style.color.as_deref())
        .and_then(Ink::parse)
        .unwrap_or(fallback_ink);
    let width = style
        .and_then(|style| style.width)
        .filter(|width| width.is_finite() && *width >= 0.0)
        .unwrap_or(fallback_width);
    let dashed = style.is_some_and(|style| style.dashed);

    (ink, width, dashed)
}

/// `value` cancelled to zero, then `target` added: an animated node that
/// evaluates exactly to `target` on every replay.
///
/// A pinned end must not move with the pointer. The animated base keeps
/// advancing between the tracking tick that resolved the snap and the
/// canvas replay, and `base + (target - base)` would still trail by that
/// delta (and is not exact in floating point). `base - base` is the exact
/// zero the graph can express for a finite `value`, so adding the target
/// gives exactly the target.
fn pinned(value: AnimatedNode, target: f64) -> AnimatedNode {
    value.sub(&value).add(px(target))
}

/// Draws the in-progress connection from its fixed anchor to the animated
/// pointer offset, in the chosen line kind.
///
/// The endpoint's base is the press flow point, so the end sits at the
/// cursor; the animated offset carries it from there. The endpoint is a
/// derived animated value, so the canvas redraws it natively while the
/// pointer moves. The bezier control points are a fraction of the current
/// offset rather than the reference's sqrt-distance curvature: animated
/// arithmetic has no square root, and the line must follow without a
/// per-frame callback. `snap` is a locked target handle's anchor: when
/// given, the endpoint is pinned exactly there instead of following the
/// animated base.
#[expect(
    clippy::too_many_arguments,
    reason = "anchor, animated endpoint, transform, kind, style and snap target ride together"
)]
pub(super) fn paint_connection(
    mut painter: Painter,
    active: &ActiveConnection,
    conn_x: AnimatedNode,
    conn_y: AnimatedNode,
    zoom: AnimatedNode,
    kind: ConnectionLineKind,
    style: Option<&ConnectionLineStyle>,
    snap: Option<Point>,
) -> Painter {
    // The fallback ink and width read the connection tokens first, so a
    // theme can restyle the preview line without touching committed edges.
    let fallback_ink = color(tokens::connection_stroke()).into();
    let fallback_width = tokens::number(tokens::CONNECTION_WIDTH, 1.0);
    let (ink, width, dashed) = resolved_connection_line(style, fallback_ink, fallback_width);
    let anchor = handle_anchor(&active.from);
    let ax = px(anchor.x);
    let ay = px(anchor.y);

    let base_x = conn_x.div(&zoom).add(px(active.press.x));
    let base_y = conn_y.div(&zoom).add(px(active.press.y));
    let (to_x, to_y) = match snap {
        Some(snap) => (pinned(base_x, snap.x), pinned(base_y, snap.y)),
        None => (base_x, base_y),
    };

    painter = painter.stroke_style(ink).line_width(px(width)).begin_path();

    if dashed {
        painter = painter.line_dash(&[CONNECTION_DASH, CONNECTION_GAP]);
    }

    match PathKind::from(kind) {
        PathKind::Straight => {
            painter = painter.move_to(ax, ay).line_to(&to_x, &to_y);
        }
        PathKind::Step | PathKind::SmoothStep => {
            // Radius 0 renders a plain step, as the reference's smoothstep
            // with no corner rounding. The bend sits at the midpoint of the
            // offset, in animated arithmetic, so the corner tracks the
            // pointer without a per-frame callback.
            match active.from.position {
                FlowPosition::Right | FlowPosition::Left => {
                    let mid = to_x.sub(ax).mul(0.5).add(ax);

                    painter = painter
                        .move_to(ax, ay)
                        .line_to(&mid, ay)
                        .line_to(&mid, &to_y)
                        .line_to(&to_x, &to_y);
                }
                FlowPosition::Bottom | FlowPosition::Top => {
                    let mid = to_y.sub(ay).mul(0.5).add(ay);

                    painter = painter
                        .move_to(ax, ay)
                        .line_to(ax, &mid)
                        .line_to(&to_x, &mid)
                        .line_to(&to_x, &to_y);
                }
            }
        }
        PathKind::Bezier | PathKind::SimpleBezier => {
            let dx = to_x.sub(ax).mul(CONNECTION_CURVATURE_FRACTION);
            let dy = to_y.sub(ay).mul(CONNECTION_CURVATURE_FRACTION);
            let to = |x: CanvasArg, y: CanvasArg| nsh_core::Point { x, y };

            painter = match active.from.position {
                FlowPosition::Right => {
                    let c1 = to(CanvasArg::from(&dx.add(ax)), CanvasArg::from(ay));
                    let c2 = to(CanvasArg::from(&to_x.sub(&dx)), CanvasArg::from(&to_y));
                    let end = to(CanvasArg::from(&to_x), CanvasArg::from(&to_y));

                    painter.move_to(ax, ay).bezier_curve_to(c1, c2, end)
                }
                FlowPosition::Left => {
                    let c1 = to(CanvasArg::from(&dx.mul(-1.0).add(ax)), CanvasArg::from(ay));
                    let c2 = to(CanvasArg::from(&to_x.add(&dx)), CanvasArg::from(&to_y));
                    let end = to(CanvasArg::from(&to_x), CanvasArg::from(&to_y));

                    painter.move_to(ax, ay).bezier_curve_to(c1, c2, end)
                }
                FlowPosition::Bottom => {
                    let c1 = to(CanvasArg::from(ax), CanvasArg::from(&dy.add(ay)));
                    let c2 = to(CanvasArg::from(&to_x), CanvasArg::from(&to_y.sub(&dy)));
                    let end = to(CanvasArg::from(&to_x), CanvasArg::from(&to_y));

                    painter.move_to(ax, ay).bezier_curve_to(c1, c2, end)
                }
                FlowPosition::Top => {
                    let c1 = to(CanvasArg::from(ax), CanvasArg::from(&dy.mul(-1.0).add(ay)));
                    let c2 = to(CanvasArg::from(&to_x), CanvasArg::from(&to_y.add(&dy)));
                    let end = to(CanvasArg::from(&to_x), CanvasArg::from(&to_y));

                    painter.move_to(ax, ay).bezier_curve_to(c1, c2, end)
                }
            };
        }
    }

    painter.stroke()
}

/// Paints the selection marquee in canvas-local screen points.
///
/// The anchored corner follows the content through pan, auto-pan and zoom; the
/// free corner is the pointer the preview used, so the box follows the cursor
/// even while an auto-pan moves the picture.
#[expect(
    clippy::too_many_arguments,
    reason = "the marquee carries its anchor, pointer, transform and painter"
)]
pub(super) fn paint_marquee(
    painter: Painter,
    box_gesture: Memo<Option<BoxGesture>>,
    start_x: AnimatedValue,
    start_y: AnimatedValue,
    cursor: Memo<Option<Point>>,
    pan_x: AnimatedValue,
    pan_y: AnimatedValue,
    auto: Signal<Point>,
    gesture_x: AnimatedValue,
    gesture_y: AnimatedValue,
    zoom: AnimatedNode,
) -> Painter {
    if box_gesture.get().is_none() {
        return painter;
    }

    let auto = auto.get();
    let left = start_x.mul(&zoom).add(&pan_x).add(px(auto.x));
    let top = start_y.mul(&zoom).add(&pan_y).add(px(auto.y));

    // A mouse move reports the pointer in screen points. A box driven by a
    // pan (a touch screen has no mouse moves) has no such sample, so the
    // gesture's live translation is the free corner instead.
    let free_x = start_x.mul(&zoom).add(&pan_x).add(&gesture_x);
    let free_y = start_y.mul(&zoom).add(&pan_y).add(&gesture_y);
    let (right, bottom) = match cursor.get() {
        Some(end) => (CanvasArg::from(px(end.x)), CanvasArg::from(px(end.y))),
        None => (CanvasArg::from(&free_x), CanvasArg::from(&free_y)),
    };

    // Canvas paints take packed colors, not the adaptive pair.
    let base = color(tokens::color(tokens::SELECTION_FILL, || theme().primary));
    let ring = color(tokens::color(tokens::SELECTION_STROKE, || theme().ring));
    // The fill's opacity is a token number clamped to a fraction; the
    // constant stays the fallback the token reads over.
    let fill_opacity = px(tokens::number(
        tokens::SELECTION_FILL_OPACITY,
        f64::from(SELECTION_FILL_OPACITY),
    )
    .min(1.0));

    painter
        .begin_path()
        .move_to(&left, &top)
        .line_to(right.clone(), &top)
        .line_to(right, bottom.clone())
        .line_to(&left, bottom)
        .close_path()
        .fill_style(base.opacity(fill_opacity))
        .fill()
        .stroke_color(ring)
        .line_width(1.0)
        .line_dash(&[SELECTION_DASH, SELECTION_GAP])
        .stroke()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::edges::EdgeEndpoint;
    use crate::core::viewport::Rect;

    #[test]
    fn animated_line_fraction_differs_from_the_exact_static_controls() {
        use crate::core::edges::{DEFAULT_CURVATURE, bezier_control_points};

        // A backward horizontal edge: the exact reference offset points
        // forward (curvature * 25 * sqrt(-d)), while the animated line uses a
        // linear fraction of the pointer offset.
        let source = EdgeEndpoint {
            point: Point { x: 300.0, y: 0.0 },
            side: FlowPosition::Right,
        };
        let target = EdgeEndpoint {
            point: Point { x: 100.0, y: 0.0 },
            side: FlowPosition::Left,
        };

        let (control, _) = bezier_control_points(source, target, DEFAULT_CURVATURE);
        let fraction = source.point.x
            + (target.point.x - source.point.x) * f64::from(CONNECTION_CURVATURE_FRACTION);

        assert!(
            control.x > source.point.x,
            "the exact control moves forward regardless of the target's side",
        );
        assert!(
            (fraction - control.x).abs() > 1.0,
            "the animated fraction must not silently equal the exact offset",
        );
    }

    #[test]
    fn marker_ink_prefers_the_marker_then_the_view_then_the_fallback() {
        let fallback = Ink::parse("green").expect("a named color parses");
        let default = Ink::parse("red").expect("a named color parses");
        let own = Ink::parse("blue").expect("a named color parses");

        // `parsed` is the marker color as resolution parsed it: `None` for
        // an uncolored marker, `Some(own)` for one carrying its own color.
        assert_eq!(
            marker_ink(None, None, fallback),
            fallback,
            "an uncolored marker with no view default uses the fallback ink",
        );
        assert_eq!(
            marker_ink(None, Some(default), fallback),
            default,
            "the view default sits between the marker and the fallback",
        );
        assert_eq!(
            marker_ink(Some(own), Some(default), fallback),
            own,
            "the marker's own color wins",
        );
    }

    #[test]
    fn a_bright_edge_is_the_selected_hovered_or_focused_one() {
        assert!(
            edge_is_bright(true, None, None, "e1"),
            "a selected edge paints bright",
        );
        assert!(
            edge_is_bright(false, Some("e1"), None, "e1"),
            "the hovered edge paints bright",
        );
        assert!(
            edge_is_bright(false, None, Some("e1"), "e1"),
            "the keyboard-focused edge paints bright",
        );
        assert!(
            !edge_is_bright(false, Some("e2"), Some("e3"), "e1"),
            "another edge's hover or focus does not brighten this one",
        );
        assert!(
            !edge_is_bright(false, None, None, "e1"),
            "a plain edge keeps the dim default ink",
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one harness pins the bright-ink truth table and the focus ring on top of it"
    )]
    fn a_hovered_edge_paints_with_the_selected_ink_and_focus_adds_a_wider_ring() {
        use nsh_core::canvas::{CanvasOp, Num, Paint};

        use nsh_core::element::Hsla;

        use super::super::placement::EdgeLayer;
        use crate::bridge::NodeRender;
        use crate::components::flow_view::placement::place_nodes;

        // Explicit inks, so the test never reads the ambient theme.
        let dim = Hsla::from(Ink::parse("red").expect("a named color parses"));
        let bright = Hsla::from(Ink::parse("blue").expect("a named color parses"));
        let ring = Hsla::from(Ink::parse("green").expect("a named color parses"));

        let nodes = vec![
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 200.0, 0.0, "B"),
        ];
        let placed = place_nodes(std::rc::Rc::new(nodes), Point::default());
        let registry = crate::components::connect::HandleRegistry::default();
        let selected_nodes = std::collections::BTreeSet::new();
        let mut plain_edge = EdgeRender {
            id: "e1".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };

        // Every stroke a paint pass emits, in order, as (ink, width): the
        // edge's own stroke, then the focused ring re-stroke when present.
        let strokes_of = |edge: &EdgeRender, hovered: Option<&str>, focused: Option<&str>| {
            use super::super::placement::{derive_edge_visibility, route_edge};

            let routed = vec![route_edge(
                edge,
                &placed,
                &registry,
                None,
                crate::core::hit::ConnectionMode::Strict,
            )];
            let visibility = derive_edge_visibility(&placed, std::slice::from_ref(edge), None);
            let z = PaintZ::new(
                &placed,
                crate::bridge::ZIndexMode::default(),
                false,
                &selected_nodes,
                &std::collections::BTreeSet::new(),
            );
            // Production reads the selection set; this harness derives
            // it from the payload flag it toggles per case.
            let selected_edges = if edge.selected {
                std::collections::BTreeSet::from(["e1".to_owned()])
            } else {
                std::collections::BTreeSet::new()
            };
            let drawing = paint_edge_set(
                Painter::new(),
                std::slice::from_ref(edge),
                &EdgePaint {
                    stroke: dim,
                    width: 1.0,
                    selected_stroke: bright,
                    focus_ring: ring,
                    marker_fallback: Ink::TRANSPARENT,
                    default_marker_color: None,
                    focused,
                    hovered,
                    dash_offset: CanvasArg::from(px(0.0)),
                    mode: crate::bridge::ZIndexMode::default(),
                    selected_edges: &selected_edges,
                    subpixel_elide: false,
                    layer: EdgeLayer::BelowNodes,
                    drag_ids: None,
                },
                &routed,
                &visibility,
                &z,
            )
            .finish();

            let mut ink: Option<Paint> = None;
            let mut width = 1.0_f32;
            let mut strokes: Vec<(Paint, f32)> = Vec::new();
            for op in &drawing.ops {
                match op {
                    CanvasOp::StrokeStyle(next) => ink = Some(next.clone()),
                    CanvasOp::LineWidth(Num::Const(next)) => width = *next,
                    CanvasOp::Stroke(_) => strokes.push((
                        ink.clone().expect("a stroke follows its stroke style"),
                        width,
                    )),
                    _ => {}
                }
            }

            strokes
        };

        let plain = strokes_of(&plain_edge, None, None);
        let hovered = strokes_of(&plain_edge, Some("e1"), None);

        plain_edge.selected = true;
        let selected = strokes_of(&plain_edge, None, None);

        plain_edge.selected = false;
        let focused = strokes_of(&plain_edge, None, Some("e1"));

        assert_eq!(
            hovered, selected,
            "a hovered edge takes the selected ink, not the dim default",
        );
        assert_ne!(
            plain, selected,
            "a plain edge keeps the dim default ink, distinct from the bright one",
        );

        assert_eq!(
            focused.len(),
            2,
            "a focused edge re-strokes its path with the focus ring",
        );
        assert_eq!(
            focused[0], selected[0],
            "focus keeps the bright base stroke of a selected edge",
        );
        assert_eq!(
            focused[1].1,
            selected[0].1 + EDGE_FOCUS_RING_WIDTH,
            "the ring is wider than the bright stroke",
        );
        assert_ne!(
            focused[1].0, focused[0].0,
            "the ring uses its own ink, not the bright stroke's",
        );
        assert_ne!(
            focused, selected,
            "a focused edge is not just a brighter selected one",
        );
        assert_ne!(
            focused, hovered,
            "a focused edge is not just a brighter hovered one",
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one scenario pins partition-then-sort equivalence and the concrete Basic sequences"
    )]
    fn partitioning_by_layer_before_sorting_keeps_the_paint_order() {
        use std::rc::Rc;

        use nsh_core::element::Hsla;

        use super::super::placement::{EdgeLayer, place_nodes};
        use crate::bridge::{NodeRender, ZIndexMode};

        // A parent, its child, and three roots: edges touching the child
        // belong above the nodes, the rest below.
        let mut child = NodeRender::new("c", 20.0, 20.0, "C");
        child.parent_id = Some("p".to_owned());
        let nodes = vec![
            NodeRender::new("p", 0.0, 0.0, "P"),
            child,
            NodeRender::new("a", 300.0, 0.0, "A"),
            NodeRender::new("b", 300.0, 100.0, "B"),
            NodeRender::new("d", 500.0, 0.0, "D"),
        ];
        let placed = place_nodes(Rc::new(nodes), Point::default());
        let selected_nodes = std::collections::BTreeSet::new();

        let edge = |id: &str, source: &str, target: &str, z_index: Option<i32>| EdgeRender {
            id: id.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            z_index,
            ..EdgeRender::default()
        };

        // Interleaved layers. Under Basic the child's edge_z rides the
        // child's stacked z (1: one step above its parent), so the ties
        // below are exact within each layer.
        let edges = vec![
            edge("below-tie-1", "a", "b", None),
            edge("above-high", "c", "d", Some(9)),
            edge("below-high", "a", "d", Some(5)),
            edge("above-tie-1", "c", "a", None),
            edge("below-tie-2", "b", "d", None),
            edge("above-tie-2", "d", "c", None),
            edge("above-low", "c", "b", Some(-3)),
        ];
        let routed: Vec<Option<super::super::placement::RoutedEdge>> = vec![None; edges.len()];

        let paint_for = |layer: EdgeLayer, mode: ZIndexMode| EdgePaint {
            stroke: Hsla::from(Ink::TRANSPARENT),
            width: 1.0,
            selected_stroke: Hsla::from(Ink::TRANSPARENT),
            focus_ring: Hsla::from(Ink::TRANSPARENT),
            marker_fallback: Ink::TRANSPARENT,
            default_marker_color: None,
            focused: None,
            hovered: None,
            dash_offset: CanvasArg::from(px(0.0)),
            mode,
            selected_edges: &selected_nodes,
            subpixel_elide: false,
            layer,
            drag_ids: None,
        };

        // The layer split rides the shared classification in both the
        // helper under test and the oracle. The oracle is the former
        // flow: stable-sort every edge by z, then keep the layer's.
        // Partition-then-sort must yield its subsequence.
        let classified = super::super::placement::derive_edge_visibility(&placed, &edges, None);
        let oracle_ids = |layer: EdgeLayer, mode: ZIndexMode| {
            let z = PaintZ::new(
                &placed,
                mode,
                true,
                &selected_nodes,
                &std::collections::BTreeSet::new(),
            );
            let mut all: Vec<usize> = (0..edges.len()).collect();

            all.sort_by_key(|&index| z.edge_z(&edges[index]));

            all.into_iter()
                .filter(|&index| classified.edges[index].in_layer(layer, mode))
                .map(|index| edges[index].id.clone())
                .collect::<Vec<String>>()
        };

        for mode in [ZIndexMode::Basic, ZIndexMode::Manual] {
            for layer in [EdgeLayer::BelowNodes, EdgeLayer::AboveNodes] {
                let z = PaintZ::new(
                    &placed,
                    mode,
                    true,
                    &selected_nodes,
                    &std::collections::BTreeSet::new(),
                );
                let paint = paint_for(layer, mode);
                let actual: Vec<String> =
                    layer_edges_in_paint_order(&edges, &routed, &classified.edges, &paint, &z)
                        .into_iter()
                        .map(|index| edges[index].id.clone())
                        .collect();

                assert_eq!(
                    actual,
                    oracle_ids(layer, mode),
                    "partition-then-sort keeps the sort-then-filter sequence for {layer:?} under {mode:?}",
                );
            }
        }

        // The concrete Basic sequences pin the z values and the payload
        // tie order the oracle itself could drift from.
        let basic_ids = |layer: EdgeLayer| {
            let z = PaintZ::new(
                &placed,
                ZIndexMode::Basic,
                true,
                &selected_nodes,
                &std::collections::BTreeSet::new(),
            );
            let paint = paint_for(layer, ZIndexMode::Basic);

            layer_edges_in_paint_order(&edges, &routed, &classified.edges, &paint, &z)
                .into_iter()
                .map(|index| edges[index].id.as_str())
                .collect::<Vec<&str>>()
        };

        assert_eq!(
            basic_ids(EdgeLayer::BelowNodes),
            vec!["below-tie-1", "below-tie-2", "below-high"],
            "below: z ties keep payload order, then the higher z",
        );
        assert_eq!(
            basic_ids(EdgeLayer::AboveNodes),
            vec!["above-low", "above-tie-1", "above-tie-2", "above-high"],
            "above: endpoint lift applies to every edge, ties keep payload order",
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one scenario table pins every visibility cell of the paint cull"
    )]
    fn an_offscreen_edge_incident_to_a_drag_paints_but_a_stranger_is_culled() {
        use nsh_core::canvas::CanvasOp;

        use super::super::placement::EdgeLayer;
        use crate::bridge::NodeRender;
        use crate::components::flow_view::placement::place_nodes;

        let ink = nsh_core::element::Hsla::from(Ink::parse("red").expect("a named color parses"));
        let sized = |id: &str, x: f64, label: &str| NodeRender {
            width: Some(150.0),
            height: Some(56.0),
            ..NodeRender::new(id, x, 0.0, label)
        };
        let nodes = vec![
            sized("a", 0.0, "A"),
            sized("b", 200.0, "B"),
            sized("c", 400.0, "C"),
            sized("d", 600.0, "D"),
        ];
        let placed = place_nodes(std::rc::Rc::new(nodes), Point::default());
        let registry = crate::components::connect::HandleRegistry::default();
        let selected_nodes = std::collections::BTreeSet::new();
        // A rect far from every node, and one covering only a and b.
        let far_visible = Rect {
            x: 5000.0,
            y: 5000.0,
            width: 100.0,
            height: 100.0,
        };
        let ab_visible = Rect {
            x: 0.0,
            y: 0.0,
            width: 360.0,
            height: 100.0,
        };
        let edge = |id: &str, source: &str, target: &str| EdgeRender {
            id: id.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            ..EdgeRender::default()
        };
        // e1: both endpoints visible under `ab_visible`. e2: one visible
        // (a), one culled (c). e3: both culled under either rect.
        let edges = vec![
            edge("e1", "a", "b"),
            edge("e2", "a", "c"),
            edge("e3", "c", "d"),
        ];

        let painted_strokes =
            |set: &[EdgeRender],
             visible: Rect,
             drag_ids: Option<&std::collections::BTreeSet<String>>| {
                use super::super::placement::{derive_edge_visibility, route_edge};

                let routed: Vec<Option<RoutedEdge>> = set
                    .iter()
                    .map(|edge| {
                        route_edge(
                            edge,
                            &placed,
                            &registry,
                            None,
                            crate::core::hit::ConnectionMode::Strict,
                        )
                    })
                    .collect();
                let visibility = derive_edge_visibility(&placed, set, Some(visible));
                let z = PaintZ::new(
                    &placed,
                    crate::bridge::ZIndexMode::default(),
                    false,
                    &selected_nodes,
                    &std::collections::BTreeSet::new(),
                );
                let drawing = paint_edge_set(
                    Painter::new(),
                    set,
                    &EdgePaint {
                        stroke: ink,
                        width: 1.0,
                        selected_stroke: ink,
                        focus_ring: ink,
                        marker_fallback: Ink::TRANSPARENT,
                        default_marker_color: None,
                        focused: None,
                        hovered: None,
                        dash_offset: CanvasArg::from(px(0.0)),
                        mode: crate::bridge::ZIndexMode::default(),
                        selected_edges: &selected_nodes,
                        subpixel_elide: false,
                        layer: EdgeLayer::BelowNodes,
                        drag_ids,
                    },
                    &routed,
                    &visibility,
                    &z,
                )
                .finish();

                drawing
                    .ops
                    .iter()
                    .filter(|op| matches!(op, CanvasOp::StrokeStyle(_)))
                    .count()
            };

        let carried = std::collections::BTreeSet::from(["a".to_owned()]);

        assert_eq!(
            painted_strokes(&edges, far_visible, None),
            0,
            "an offscreen edge is culled when no drag carries an endpoint",
        );
        assert_eq!(
            painted_strokes(&edges, far_visible, Some(&carried)),
            2,
            "only edges incident to the dragged node paint; the stranger stays culled",
        );
        assert_eq!(
            painted_strokes(&edges[..1], ab_visible, None),
            1,
            "an edge with both endpoints visible paints",
        );
        assert_eq!(
            painted_strokes(&edges[1..2], ab_visible, None),
            1,
            "an edge to a culled endpoint still paints its in-rect segment (union-box rule)",
        );
        assert_eq!(
            painted_strokes(&edges[1..2], ab_visible, Some(&carried)),
            1,
            "the same edge paints while a drag carries its visible endpoint",
        );
        assert_eq!(
            painted_strokes(&edges, ab_visible, None),
            2,
            "the two union-overlapping edges paint; the both-outside stranger does not",
        );
    }

    #[cfg(feature = "stats")]
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one scenario table ties the counters to the painted-stroke counts per cull case"
    )]
    fn paint_counters_agree_with_the_paint_pass() {
        use nsh_core::canvas::CanvasOp;

        use super::super::placement::{EdgeLayer, route_edge};
        use crate::bridge::NodeRender;
        use crate::components::flow_view::placement::place_nodes;

        // Holding the stats test guard keeps the counter unit test (the
        // only other test that resets) out of this snapshot window.
        // Other painting tests run in parallel and only add counts, so
        // painted/culled/path assertions are lower bounds on the delta,
        // tied to the stroke counts this same paint pass recorded.
        let _guard = crate::stats::test_guard();

        let ink = nsh_core::element::Hsla::from(Ink::parse("red").expect("a named color parses"));
        let sized = |id: &str, x: f64, label: &str| NodeRender {
            width: Some(150.0),
            height: Some(56.0),
            ..NodeRender::new(id, x, 0.0, label)
        };
        let nodes = vec![
            sized("a", 0.0, "A"),
            sized("b", 200.0, "B"),
            sized("c", 400.0, "C"),
            sized("d", 600.0, "D"),
        ];
        let placed = place_nodes(std::rc::Rc::new(nodes), Point::default());
        let registry = crate::components::connect::HandleRegistry::default();
        let selected_nodes = std::collections::BTreeSet::new();
        let far_visible = Rect {
            x: 5000.0,
            y: 5000.0,
            width: 100.0,
            height: 100.0,
        };
        let ab_visible = Rect {
            x: 0.0,
            y: 0.0,
            width: 360.0,
            height: 100.0,
        };
        let edge = |id: &str, source: &str, target: &str| EdgeRender {
            id: id.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            ..EdgeRender::default()
        };
        // e1 and e2 overlap the `ab_visible` rect; e3 sits outside it.
        let edges = vec![
            edge("e1", "a", "b"),
            edge("e2", "a", "c"),
            edge("e3", "c", "d"),
        ];

        // The painted-stroke count of one pass, as the cull scenario
        // test above counts it.
        let painted_strokes = |set: &[EdgeRender], visible: Rect| {
            use super::super::placement::{derive_edge_visibility, route_edge};

            let routed: Vec<Option<RoutedEdge>> = set
                .iter()
                .map(|edge| {
                    route_edge(
                        edge,
                        &placed,
                        &registry,
                        None,
                        crate::core::hit::ConnectionMode::Strict,
                    )
                })
                .collect();
            let visibility = derive_edge_visibility(&placed, set, Some(visible));
            let z = PaintZ::new(
                &placed,
                crate::bridge::ZIndexMode::default(),
                false,
                &selected_nodes,
                &std::collections::BTreeSet::new(),
            );
            let drawing = paint_edge_set(
                Painter::new(),
                set,
                &EdgePaint {
                    stroke: ink,
                    width: 1.0,
                    selected_stroke: ink,
                    focus_ring: ink,
                    marker_fallback: Ink::TRANSPARENT,
                    default_marker_color: None,
                    focused: None,
                    hovered: None,
                    dash_offset: CanvasArg::from(px(0.0)),
                    mode: crate::bridge::ZIndexMode::default(),
                    selected_edges: &selected_nodes,
                    subpixel_elide: false,
                    layer: EdgeLayer::BelowNodes,
                    drag_ids: None,
                },
                &routed,
                &visibility,
                &z,
            )
            .finish();

            drawing
                .ops
                .iter()
                .filter(|op| matches!(op, CanvasOp::StrokeStyle(_)))
                .count()
        };

        // Every edge is offscreen: nothing paints, all three entered
        // the pass and were culled inside it.
        let before = crate::stats::snapshot();
        let strokes = painted_strokes(&edges, far_visible);
        let after = crate::stats::snapshot();

        assert_eq!(strokes, 0, "the offscreen pass strokes nothing");
        assert!(
            after.edges_culled >= before.edges_culled + 3,
            "all three offscreen edges are culled in the pass: before {before:?} after {after:?}",
        );

        // The two overlapping edges paint and the stranger is culled:
        // the painted delta covers the recorded stroke count.
        let before = crate::stats::snapshot();
        let strokes = painted_strokes(&edges, ab_visible);
        let after = crate::stats::snapshot();
        let strokes_u64 = u64::try_from(strokes).expect("a stroke count fits in a u64");

        assert_eq!(strokes, 2, "the overlapping pass strokes two edges");
        assert!(
            after.edges_painted >= before.edges_painted + strokes_u64,
            "painted edges cover the recorded strokes: before {before:?} after {after:?} strokes {strokes}",
        );
        assert!(
            after.edges_culled > before.edges_culled,
            "the both-outside stranger is culled: before {before:?} after {after:?}",
        );
        assert!(
            after.edge_path_chars > before.edge_path_chars,
            "painted edges add path characters: before {before:?} after {after:?}",
        );

        // Repeating one visible edge fifty times makes this test's own
        // signal dominate any concurrent paint, and pins the character
        // sum to fifty times that edge's routed path length: the delta
        // covers 50 * e1_chars and stays well under twice it, so the
        // helper adds the path once per painted edge, never twice. The
        // focused ring cannot run here (it reads the ambient theme,
        // which needs the engine thread); the single record site above
        // the ring branch is what keeps it from double-counting.
        let routed_e1 = route_edge(
            &edges[0],
            &placed,
            &registry,
            None,
            crate::core::hit::ConnectionMode::Strict,
        )
        .expect("e1 routes between placed nodes");
        let e1_chars =
            u64::try_from(routed_e1.path.path.path.len()).expect("a path length fits in a u64");

        let before = crate::stats::snapshot();

        for _ in 0..50 {
            painted_strokes(&edges[..1], ab_visible);
        }

        let after = crate::stats::snapshot();
        let painted_delta = after.edges_painted.saturating_sub(before.edges_painted);
        let chars_delta = after.edge_path_chars.saturating_sub(before.edge_path_chars);

        assert!(
            painted_delta >= 50,
            "fifty passes paint e1 fifty times: before {before:?} after {after:?}",
        );
        assert!(
            painted_delta < 100,
            "each pass counts e1 once, not twice: delta {painted_delta} before {before:?} after {after:?}",
        );
        assert!(
            chars_delta >= e1_chars * 50,
            "fifty passes add fifty e1 path lengths: delta {chars_delta} e1 chars {e1_chars} before {before:?} after {after:?}",
        );
        assert!(
            chars_delta < e1_chars * 100,
            "each pass adds the path characters once: delta {chars_delta} e1 chars {e1_chars} before {before:?} after {after:?}",
        );
    }

    #[test]
    fn a_default_marker_renders_at_the_default_size() {
        use nsh_core::canvas::{CanvasOp, Num, PathOp};

        // The symbol is drawn in a 20-unit viewBox scaled into a
        // 20x20 stroke-width viewport: at an edge width of 1 the
        // open arrow's wings sit 5pt behind the tip and 4pt out,
        // not the full 20pt the viewport size naively suggests.
        let ink = Ink::parse("red").expect("a named color parses");
        let marker = EdgeMarker {
            kind: MarkerType::Arrow,
            ..EdgeMarker::default()
        };
        let drawing = paint_marker(
            Painter::new(),
            &marker,
            Point { x: 100.0, y: 50.0 },
            Point { x: 1.0, y: 0.0 },
            ink,
            1.0,
        )
        .finish();
        let points: Vec<(f32, f32)> = drawing
            .ops
            .iter()
            .filter_map(|op| match op {
                CanvasOp::Path(
                    PathOp::MoveTo(Num::Const(x), Num::Const(y))
                    | PathOp::LineTo(Num::Const(x), Num::Const(y)),
                ) => Some((*x, *y)),
                _ => None,
            })
            .collect();

        assert_eq!(points.len(), 3, "the open arrow strokes wing, tip, wing");
        let expected = [(95.0, 54.0), (100.0, 50.0), (95.0, 46.0)];

        for (point, expected) in points.iter().zip(expected) {
            assert!(
                (point.0 - expected.0).abs() < 1e-4 && (point.1 - expected.1).abs() < 1e-4,
                "point {point:?} is the scaled ({expected:?})",
            );
        }
    }

    #[test]
    fn a_closed_marker_fills_and_strokes_the_default_triangle() {
        use nsh_core::canvas::{CanvasOp, Num, PathOp};

        let ink = Ink::parse("red").expect("a named color parses");
        let marker = EdgeMarker {
            kind: MarkerType::ArrowClosed,
            stroke_width: Some(2.0),
            ..EdgeMarker::default()
        };
        let drawing = paint_marker(
            Painter::new(),
            &marker,
            Point { x: 100.0, y: 50.0 },
            Point { x: 1.0, y: 0.0 },
            ink,
            2.0,
        )
        .finish();

        // Scale is 20/20 × edge width 2 = 2: length 10, span 16,
        // outline stroke 2 × 2 = 4. The fill traces the triangle,
        // then the stroke re-traces the same three points.
        let points: Vec<(f32, f32)> = drawing
            .ops
            .iter()
            .filter_map(|op| match op {
                CanvasOp::Path(
                    PathOp::MoveTo(Num::Const(x), Num::Const(y))
                    | PathOp::LineTo(Num::Const(x), Num::Const(y)),
                ) => Some((*x, *y)),
                _ => None,
            })
            .collect();

        assert_eq!(
            points,
            vec![
                (100.0, 50.0),
                (90.0, 58.0),
                (90.0, 42.0),
                (100.0, 50.0),
                (90.0, 58.0),
                (90.0, 42.0),
            ],
            "fill traces the triangle, then the stroke re-traces it",
        );
        assert!(
            drawing
                .ops
                .iter()
                .any(|op| matches!(op, CanvasOp::FillStyle(_)))
                && drawing
                    .ops
                    .iter()
                    .any(|op| matches!(op, CanvasOp::StrokeStyle(_))),
            "the closed arrow both fills and strokes",
        );
        assert!(
            drawing
                .ops
                .iter()
                .any(|op| matches!(op, CanvasOp::LineWidth(Num::Const(width)) if (*width - 4.0).abs() < 1e-4)),
            "the outline stroke is the strokeWidth param times the meet scale",
        );
    }

    #[test]
    fn a_marker_paints_solid_despite_an_animated_dash_pattern() {
        use nsh_core::canvas::CanvasOp;

        use super::super::{ANIMATED_DASH, ANIMATED_DASH_GAP};

        let ink = Ink::parse("red").expect("a named color parses");
        let marker = EdgeMarker {
            kind: MarkerType::ArrowClosed,
            ..EdgeMarker::default()
        };

        // The painter arrives carrying the animated edge's dash pattern,
        // as it does after stroking an animated path.
        let drawing = paint_marker(
            Painter::new().line_dash(&[ANIMATED_DASH, ANIMATED_DASH_GAP]),
            &marker,
            Point { x: 100.0, y: 50.0 },
            Point { x: 1.0, y: 0.0 },
            ink,
            1.0,
        )
        .finish();

        let last_dash = drawing
            .ops
            .iter()
            .rposition(|op| matches!(op, CanvasOp::LineDash(_)))
            .expect("the marker sets a dash pattern");

        assert!(
            matches!(&drawing.ops[last_dash], CanvasOp::LineDash(segments) if segments.is_empty()),
            "the marker clears the inherited dash pattern so it paints solid",
        );
    }

    #[test]
    fn a_marker_tip_stops_at_the_perimeter_anchor() {
        use crate::core::edges::{PathOptions, routed_path};
        use crate::core::hit::{HandleKind, handle_anchor};

        // A left target handle whose box straddles the node border: its
        // perimeter anchor is the box's left edge, 4 points left of the
        // box center the edge used to end on.
        let target = RegisteredHandle {
            node_id: "b".to_owned(),
            id: Some("in".to_owned()),
            kind: HandleKind::Target,
            position: FlowPosition::Left,
            rect: Rect {
                x: 196.0,
                y: 14.0,
                width: crate::components::connect::HANDLE_DOT,
                height: crate::components::connect::HANDLE_DOT,
            },
        };
        let anchor = handle_anchor(&target);

        assert_eq!(
            anchor,
            Point { x: 196.0, y: 18.0 },
            "the anchor is the handle box's outer edge",
        );

        let routed = routed_path(
            PathKind::Straight,
            EdgeEndpoint {
                point: Point { x: 153.0, y: 48.0 },
                side: FlowPosition::Right,
            },
            EdgeEndpoint {
                point: anchor,
                side: FlowPosition::Left,
            },
            PathOptions::default(),
        );
        // Explicit probe size, not the marker viewport default (20).
        let [tip, ..] = marker_triangle(
            routed
                .points
                .last()
                .copied()
                .expect("a straight route has points"),
            routed.target_tangent,
            12.5,
            12.5,
        )
        .expect("a positive marker size draws");

        assert_eq!(
            tip, anchor,
            "the closed-arrow tip sits exactly at the routed endpoint, on the handle's outer edge",
        );
    }

    #[test]
    fn connection_line_style_keeps_the_defaults_and_applies_overrides() {
        let fallback = Ink::parse("green").expect("a named color parses");
        assert_eq!(
            resolved_connection_line(None, fallback, 2.0),
            (fallback, 2.0, false),
            "absent style keeps the caller-supplied fallback ink and width, solid",
        );

        let style = ConnectionLineStyle {
            color: Some("red".to_owned()),
            width: Some(4.0),
            dashed: true,
        };
        assert_eq!(
            resolved_connection_line(Some(&style), fallback, 2.0),
            (Ink::parse("red").expect("a named color parses"), 4.0, true),
        );
    }

    #[test]
    fn connection_line_props_win_over_the_token_fallbacks() {
        let token_ink = Ink::parse("blue").expect("a named color parses");

        // No props: the caller's token-resolved fallback stands.
        assert_eq!(
            resolved_connection_line(None, token_ink, 3.0),
            (token_ink, 3.0, false),
            "an absent style keeps the token ink and width",
        );

        // Props win per field; an unusable prop width keeps the fallback.
        let style = ConnectionLineStyle {
            color: Some("red".to_owned()),
            width: Some(f64::NAN),
            dashed: false,
        };
        assert_eq!(
            resolved_connection_line(Some(&style), token_ink, 3.0),
            (Ink::parse("red").expect("a named color parses"), 3.0, false),
            "the color prop wins while an unusable width keeps the token width",
        );

        let uncolored = ConnectionLineStyle {
            color: None,
            width: Some(0.0),
            dashed: true,
        };
        assert_eq!(
            resolved_connection_line(Some(&uncolored), token_ink, 3.0),
            (token_ink, 0.0, true),
            "an absent color keeps the token ink while a zero width prop stands",
        );
    }

    #[test]
    fn edge_lod_hides_exempts_highlighted_dragged_and_marked_edges() {
        let edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        let empty = std::collections::BTreeSet::new();
        let selected = std::collections::BTreeSet::from(["e".to_owned()]);
        let drag = std::collections::BTreeSet::from(["a".to_owned()]);

        assert!(
            !edge_lod_hides(
                &edge,
                false,
                false,
                &selected,
                Some("e"),
                Some("e"),
                Some(&drag)
            ),
            "LOD off never hides an edge, even highlighted or marked",
        );
        assert!(
            edge_lod_hides(&edge, false, true, &empty, None, None, None),
            "a plain unmarked edge hides when the LOD is active",
        );
        assert!(
            !edge_lod_hides(&edge, false, true, &selected, None, None, None),
            "a selected edge stays",
        );
        assert!(
            !edge_lod_hides(&edge, false, true, &empty, Some("e"), None, None),
            "a hovered edge stays",
        );
        assert!(
            !edge_lod_hides(&edge, false, true, &empty, None, Some("e"), None),
            "a keyboard-focused edge stays",
        );
        assert!(
            !edge_lod_hides(&edge, false, true, &empty, None, None, Some(&drag)),
            "a drag-incident edge stays",
        );
        assert!(
            !edge_lod_hides(&edge, true, true, &empty, None, None, None),
            "a marked edge stays",
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one LOD test builds the fixture and checks strokes, highlights and the stats counter"
    )]
    fn subpixel_lod_elides_only_unhighlighted_edges() {
        use nsh_core::canvas::CanvasOp;
        use nsh_core::color::Hsla;

        use crate::bridge::{EdgeRender, NodeRender, ZIndexMode};
        use crate::components::flow_view::placement::{
            EdgeLayer, derive_edge_visibility, place_nodes, route_edge,
        };
        use crate::core::hit::ConnectionMode;

        let nodes = vec![
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 200.0, 0.0, "B"),
        ];
        let placed = place_nodes(std::rc::Rc::new(nodes), Point::default());
        let registry = crate::components::connect::HandleRegistry::default();
        let edges = vec![
            EdgeRender {
                id: "e1".to_owned(),
                source: "a".to_owned(),
                target: "b".to_owned(),
                ..EdgeRender::default()
            },
            EdgeRender {
                id: "e2".to_owned(),
                source: "a".to_owned(),
                target: "b".to_owned(),
                ..EdgeRender::default()
            },
        ];
        let routed: Vec<_> = edges
            .iter()
            .map(|edge| route_edge(edge, &placed, &registry, None, ConnectionMode::Strict))
            .collect();
        let visibility = derive_edge_visibility(&placed, &edges, None);
        let empty = std::collections::BTreeSet::new();
        let z = PaintZ::new(&placed, ZIndexMode::Basic, false, &empty, &empty);
        let ink = Hsla::from(Ink::parse("red").expect("a named color parses"));

        let stroke_count = |subpixel_elide: bool,
                            selected_edges: &std::collections::BTreeSet<String>,
                            hovered: Option<&str>,
                            focused: Option<&str>| {
            paint_edge_set(
                Painter::new(),
                &edges,
                &EdgePaint {
                    stroke: ink,
                    width: 1.0,
                    selected_stroke: ink,
                    focus_ring: ink,
                    marker_fallback: Ink::TRANSPARENT,
                    default_marker_color: None,
                    focused,
                    hovered,
                    dash_offset: CanvasArg::from(px(0.0)),
                    mode: ZIndexMode::Basic,
                    selected_edges,
                    subpixel_elide,
                    layer: EdgeLayer::BelowNodes,
                    drag_ids: None,
                },
                &routed,
                &visibility,
                &z,
            )
            .finish()
            .ops
            .iter()
            .filter(|op| matches!(op, CanvasOp::Stroke(_)))
            .count()
        };

        assert_eq!(
            stroke_count(false, &empty, None, None),
            2,
            "without the LOD both edges stroke"
        );

        #[cfg(feature = "stats")]
        let _guard = crate::stats::test_guard();

        #[cfg(feature = "stats")]
        let before = crate::stats::snapshot();

        assert_eq!(
            stroke_count(true, &empty, None, None),
            0,
            "the sub-pixel LOD elides both unhighlighted edges"
        );

        #[cfg(feature = "stats")]
        {
            let after = crate::stats::snapshot();
            assert!(
                after.edges_lod_elided >= before.edges_lod_elided + 2,
                "the elided edges advance the LOD counter: before {before:?} after {after:?}",
            );
        }

        let selected = std::collections::BTreeSet::from(["e1".to_owned()]);
        assert_eq!(
            stroke_count(true, &selected, None, None),
            1,
            "a selected edge keeps its stroke under the LOD"
        );
        assert_eq!(
            stroke_count(true, &empty, Some("e1"), Some("e2")),
            3,
            "hovered and focused edges keep their strokes (focus adds its ring re-stroke)"
        );
    }

    /// The edge-paint scene for the LOD timing harness: a grid of `count`
    /// nodes with default bezier edges between horizontal neighbours.
    #[expect(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        reason = "the timing harness converts its grid indices to flow coordinates"
    )]
    fn perf05_tables(
        count: usize,
    ) -> (
        Vec<EdgeRender>,
        Vec<Option<RoutedEdge>>,
        EdgeVisibilitySet,
        PaintZ,
    ) {
        use crate::bridge::{EdgeRender, NodeRender, ZIndexMode};
        use crate::components::flow_view::placement::{
            derive_edge_visibility, place_nodes, route_edge,
        };
        use crate::core::hit::ConnectionMode;

        let cols = count.isqrt().max(2);
        let mut nodes: Vec<NodeRender> = Vec::with_capacity(count);

        for index in 0..count {
            let col = index % cols;
            let row = index / cols;
            let id = format!("n{index}");
            nodes.push(NodeRender {
                width: Some(80.0),
                height: Some(20.0),
                ..NodeRender::new(id.clone(), col as f64 * 200.0, row as f64 * 100.0, id)
            });
        }

        let mut edges: Vec<EdgeRender> = Vec::with_capacity(count);

        for index in 0..count.saturating_sub(1) {
            if (index + 1) % cols == 0 {
                continue;
            }

            edges.push(EdgeRender {
                id: format!("e{index}"),
                source: format!("n{index}"),
                target: format!("n{}", index + 1),
                ..EdgeRender::default()
            });
        }

        let placed = place_nodes(std::rc::Rc::new(nodes), Point::default());
        let registry = crate::components::connect::HandleRegistry::default();
        let routed: Vec<Option<RoutedEdge>> = edges
            .iter()
            .map(|edge| route_edge(edge, &placed, &registry, None, ConnectionMode::Strict))
            .collect();
        let visibility = derive_edge_visibility(&placed, &edges, None);
        let empty_nodes = std::collections::BTreeSet::new();
        let empty_edges = std::collections::BTreeSet::new();
        let z = PaintZ::new(&placed, ZIndexMode::Basic, true, &empty_nodes, &empty_edges);

        (edges, routed, visibility, z)
    }

    #[test]
    #[ignore = "manual edge-paint LOD timing harness"]
    #[expect(
        clippy::print_stderr,
        reason = "the ignored timing harness prints its measurements when run manually"
    )]
    fn perf05_edge_paint_timing() {
        use std::hint::black_box;
        use std::time::Instant;

        use nsh_core::color::Hsla;

        use crate::bridge::ZIndexMode;
        use crate::components::flow_view::placement::EdgeLayer;

        #[cfg(feature = "stats")]
        let _guard = crate::stats::test_guard();

        let dim = Hsla::from(Ink::parse("red").expect("a named color parses"));
        let bright = Hsla::from(Ink::parse("blue").expect("a named color parses"));
        let ring = Hsla::from(Ink::parse("green").expect("a named color parses"));
        let selected_edges = std::collections::BTreeSet::new();

        for count in [1_000usize, 10_000, 50_000] {
            let (edges, routed, visibility, z) = perf05_tables(count);
            let iterations = match count {
                1_000 => 10usize,
                10_000 => 3,
                _ => 1,
            };
            let paint_for = |zoom: f64| EdgePaint {
                stroke: dim,
                width: 1.0,
                selected_stroke: bright,
                focus_ring: ring,
                marker_fallback: Ink::TRANSPARENT,
                default_marker_color: None,
                focused: None,
                hovered: None,
                dash_offset: CanvasArg::from(px(0.0)),
                mode: ZIndexMode::Basic,
                selected_edges: &selected_edges,
                subpixel_elide: zoom * 1.0 < SUBPIXEL_EDGE_SCREEN_WIDTH,
                layer: EdgeLayer::BelowNodes,
                drag_ids: None,
            };

            for zoom in [1.0_f64, 0.3, 0.1] {
                let paint = paint_for(zoom);
                let _ = black_box(
                    paint_edge_set(Painter::new(), &edges, &paint, &routed, &visibility, &z)
                        .finish()
                        .ops
                        .len(),
                );

                let order_started = Instant::now();
                for _ in 0..iterations {
                    black_box(
                        layer_edges_in_paint_order(&edges, &routed, &visibility.edges, &paint, &z)
                            .len(),
                    );
                }
                let order_per = order_started.elapsed() / u32::try_from(iterations).unwrap_or(1);

                let started = Instant::now();
                for _ in 0..iterations {
                    black_box(
                        paint_edge_set(
                            Painter::new(),
                            black_box(&edges),
                            &paint,
                            black_box(&routed),
                            black_box(&visibility),
                            &z,
                        )
                        .finish()
                        .ops
                        .len(),
                    );
                }
                let per = started.elapsed() / u32::try_from(iterations).unwrap_or(1);

                #[cfg(feature = "stats")]
                let (painted, chars) = {
                    crate::stats::reset();
                    let before = crate::stats::snapshot();
                    black_box(
                        paint_edge_set(Painter::new(), &edges, &paint, &routed, &visibility, &z)
                            .finish()
                            .ops
                            .len(),
                    );
                    let after = crate::stats::snapshot();
                    (
                        after.edges_painted - before.edges_painted,
                        after.edge_path_chars - before.edge_path_chars,
                    )
                };

                #[cfg(not(feature = "stats"))]
                let (painted, chars) = (0_u64, 0_u64);

                eprintln!(
                    "perf05_paint scale={count} edges={} zoom={zoom} per={per:?} order={order_per:?} painted={painted} chars={chars}",
                    edges.len()
                );
            }
        }
    }
}
