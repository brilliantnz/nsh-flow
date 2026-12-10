//! Canvas painting for the flow canvas.
//!
//! Edge sets, markers, the in-progress connection line and the selection
//! marquee paint in flow coordinates under the shared pan and zoom.

use super::payload::edge_hidden;
use super::placement::{
    NodeIndex, PaintZ, PlacedNodes, edge_in_layer, edge_overlaps, parented_ids, rect_has_area,
    resolved_edge_options, route_edge,
};
use super::{
    ANIMATED_DASH, ANIMATED_DASH_GAP, AccessibilityRole, Accessible, ActiveConnection,
    AnimatedNode, AnimatedValue, AnyElement, BoxGesture, CONNECTION_CURVATURE_FRACTION,
    CONNECTION_DASH, CONNECTION_GAP, CanvasArg, ConnectionContext, ConnectionLineKind,
    ConnectionLineStyle, EdgeInsets, EdgeMarker, EdgePaint, EdgeRender, FlowPosition, Ink,
    Interactive, IntoElement, MARKER_ARM_WIDTH, MarkerType, Memo, Painter, PanEvent, Rect,
    RegisteredHandle, RoutedPath, SELECTION_DASH, SELECTION_FILL_OPACITY, SELECTION_GAP, Signal,
    Styled, color, handle_anchor, marker_triangle, theme, tokens, view,
};
use crate::bridge::HandleType;
use crate::components::connect::pan_activation;
use crate::components::geom::px;

use crate::core::edges::PathKind;
use crate::core::viewport::Point;

/// The canvas dash offset for a forward dash phase.
///
/// The phase increases as the ticker advances, wrapped at the pattern
/// period. Negating it makes the effective canvas offset decrease, which
/// moves the dashes toward the path end — the edge's target — as the
/// reference's dashoffset animation from the period down to zero does.
fn canvas_dash_offset(phase: f64) -> f64 {
    -phase
}

/// Paints the edges `paint.layer` selects onto `painter`.
pub(super) fn paint_edge_set(
    mut painter: Painter,
    edges: &[EdgeRender],
    placed: &PlacedNodes,
    visible: Option<Rect>,
    paint: EdgePaint<'_>,
) -> Painter {
    // Edges paint by z-index, ties in graph order. A selected edge gains
    // 1000 when elevation is on and the mode is not manual, and an edge
    // touching a parented or elevated-selected endpoint rides that node's z,
    // so a selection is never buried under another edge at a crossing.
    let z = PaintZ::new(placed.payloads(), paint.mode, paint.elevate, paint.selected);
    // One node index for the whole pass: endpoint lookups were a linear node
    // scan per edge.
    let index = NodeIndex::new(placed);

    // The parented ids, once for the pass: the layer check is then one set
    // lookup per endpoint instead of a node scan.
    let parented = parented_ids(placed.payloads());
    // The stroke width and the selected ink are the same for every edge in
    // this pass; read them once, not per edge.
    let width = px(tokens::number(tokens::EDGE_WIDTH, 1.0));
    let selected_stroke = color(tokens::color(tokens::EDGE_STROKE_SELECTED, || {
        theme().primary
    }));
    let mut ordered: Vec<&EdgeRender> = edges.iter().collect();

    ordered.sort_by_key(|edge| z.edge_z(edge));

    for edge in ordered {
        if !edge_in_layer(paint.layer, edge, &parented, paint.mode) {
            continue;
        }

        let Some((source_node, target_node)) = index.pair(edge) else {
            continue;
        };

        if edge_hidden(edge, source_node.payload, target_node.payload) {
            continue;
        }

        if let Some(visible) = visible
            && (!rect_has_area(visible)
                || !edge_overlaps(source_node.rect, target_node.rect, visible))
        {
            continue;
        }

        let Some(routed) = route_edge(
            edge,
            &index,
            paint.hub,
            paint.defaults,
            paint.connection_mode,
            paint.offsets,
        ) else {
            continue;
        };
        let resolved = resolved_edge_options(edge, paint.defaults);

        let stroke = if edge.selected {
            selected_stroke
        } else {
            paint.stroke
        };

        painter = painter.stroke_color(stroke).line_width(width);

        if resolved.animated {
            painter = painter
                .line_dash(&[ANIMATED_DASH, ANIMATED_DASH_GAP])
                .line_dash_offset(px(canvas_dash_offset(paint.dash_offset)));
        } else {
            painter = painter.line_dash(&[]);
        }

        painter = painter.stroke_svg(&routed.path.path);

        if paint.focused == Some(edge.id.as_str()) {
            let ring = color(theme().ring);

            painter = painter
                .stroke_color(ring)
                .line_width(width + 0.5)
                .stroke_svg(&routed.path.path)
                .stroke_color(stroke)
                .line_width(width);
        }

        painter = paint_edge_markers(
            painter,
            resolved.marker_start.as_ref(),
            resolved.marker_end.as_ref(),
            &routed,
            paint.marker_fallback,
            paint.default_marker_color,
        );
    }

    painter
}

/// The ink a marker paints with: its own color, else the view's default
/// marker color, else `fallback` (the `border` role).
fn marker_ink(marker: &EdgeMarker, default_marker_color: Option<&str>, fallback: Ink) -> Ink {
    marker
        .color
        .as_deref()
        .and_then(Ink::parse)
        .or_else(|| default_marker_color.and_then(Ink::parse))
        .unwrap_or(fallback)
}

/// Paints one edge's marker at `tip`, pointing along `direction`.
///
/// An open arrow strokes its two arms; a closed arrow fills the triangle.
fn paint_marker(
    painter: Painter,
    marker: &EdgeMarker,
    tip: Point,
    direction: Point,
    ink: Ink,
) -> Painter {
    let width = marker.width.unwrap_or(12.5);
    let height = marker.height.unwrap_or(12.5);

    let Some([tip, left, right]) = marker_triangle(tip, direction, width, height) else {
        return painter;
    };

    match marker.kind {
        MarkerType::Arrow => painter
            .begin_path()
            .move_to(px(left.x), px(left.y))
            .line_to(px(tip.x), px(tip.y))
            .line_to(px(right.x), px(right.y))
            .stroke_style(ink)
            .line_width(MARKER_ARM_WIDTH)
            .stroke(),
        MarkerType::ArrowClosed => painter
            .begin_path()
            .move_to(px(tip.x), px(tip.y))
            .line_to(px(left.x), px(left.y))
            .line_to(px(right.x), px(right.y))
            .close_path()
            .fill_style(ink)
            .fill(),
    }
}

/// Paints both markers of an edge after its path.
fn paint_edge_markers(
    painter: Painter,
    marker_start: Option<&EdgeMarker>,
    marker_end: Option<&EdgeMarker>,
    routed: &RoutedPath,
    fallback: Ink,
    default_marker_color: Option<&str>,
) -> Painter {
    let mut painter = painter;

    if let Some(marker) = marker_start {
        painter = paint_marker(
            painter,
            marker,
            routed.points.first().copied().unwrap_or_default(),
            routed.source_tangent,
            marker_ink(marker, default_marker_color, fallback),
        );
    }

    if let Some(marker) = marker_end {
        painter = paint_marker(
            painter,
            marker,
            routed.points.last().copied().unwrap_or_default(),
            routed.target_tangent,
            marker_ink(marker, default_marker_color, fallback),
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
pub(super) fn resolved_connection_line(
    style: Option<&ConnectionLineStyle>,
    primary: Ink,
) -> (Ink, f64, bool) {
    let ink = style
        .and_then(|style| style.color.as_deref())
        .and_then(Ink::parse)
        .unwrap_or(primary);
    let width = style
        .and_then(|style| style.width)
        .filter(|width| width.is_finite() && *width >= 0.0)
        .unwrap_or(2.0);
    let dashed = style.is_some_and(|style| style.dashed);

    (ink, width, dashed)
}

/// Draws the in-progress connection from its fixed anchor to the animated
/// pointer offset, in the chosen line kind.
///
/// The endpoint is a derived animated value, so the canvas redraws it
/// natively while the pointer moves. The bezier control points are a fraction
/// of the current offset rather than the reference's sqrt-distance curvature:
/// animated arithmetic has no square root, and the line must follow without a
/// per-frame callback.
pub(super) fn paint_connection(
    mut painter: Painter,
    active: &ActiveConnection,
    conn_x: AnimatedNode,
    conn_y: AnimatedNode,
    zoom: AnimatedNode,
    kind: ConnectionLineKind,
    style: Option<&ConnectionLineStyle>,
) -> Painter {
    let (ink, width, dashed) = resolved_connection_line(style, color(theme().primary).into());
    let anchor = handle_anchor(&active.from);
    let ax = px(anchor.x);
    let ay = px(anchor.y);

    let to_x = conn_x.div(&zoom).add(ax);
    let to_y = conn_y.div(&zoom).add(ay);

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

    painter
        .begin_path()
        .move_to(&left, &top)
        .line_to(right.clone(), &top)
        .line_to(right, bottom.clone())
        .line_to(&left, bottom)
        .close_path()
        .fill_style(base.opacity(SELECTION_FILL_OPACITY))
        .fill()
        .stroke_color(ring)
        .line_width(1.0)
        .line_dash(&[SELECTION_DASH, SELECTION_GAP])
        .stroke()
}

#[cfg(test)]
mod tests {
    use super::super::ANIMATED_DASH_PERIOD;
    use super::*;
    use crate::core::edges::EdgeEndpoint;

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
    fn the_canvas_dash_offset_negates_the_forward_phase() {
        assert_eq!(canvas_dash_offset(0.0), 0.0);
        assert_eq!(canvas_dash_offset(3.0), -3.0);
        assert_eq!(canvas_dash_offset(-2.5), 2.5);
    }

    #[test]
    fn effective_dash_offsets_decrease_frame_to_frame_and_wrap() {
        // The ticker advances the phase by a fixed step each frame, wrapped
        // at the pattern period; the canvas offsets therefore step down by
        // the same amount, wrapping back up only at the period boundary.
        let step = ANIMATED_DASH_PERIOD / 4.0;
        let mut phase = 0.0;
        let mut offsets = Vec::new();

        for _ in 0..5 {
            phase = (phase + step).rem_euclid(ANIMATED_DASH_PERIOD);
            offsets.push(canvas_dash_offset(phase).rem_euclid(ANIMATED_DASH_PERIOD));
        }

        let mut previous = 0.0;

        for offset in &offsets {
            assert_eq!(
                (previous - offset).rem_euclid(ANIMATED_DASH_PERIOD),
                step,
                "each frame moves the effective offset one step down (wrapping at the period)",
            );
            previous = *offset;
        }

        assert_eq!(
            offsets,
            [7.5, 5.0, 2.5, 0.0, 7.5],
            "the dash pattern cycles through the period as the phase advances",
        );
    }

    #[test]
    fn marker_ink_prefers_the_marker_then_the_view_then_the_border() {
        let border = Ink::parse("green").expect("a named color parses");
        let default = Ink::parse("red").expect("a named color parses");
        let own = Ink::parse("blue").expect("a named color parses");

        let plain = EdgeMarker {
            kind: MarkerType::Arrow,
            ..EdgeMarker::default()
        };
        assert_eq!(
            marker_ink(&plain, None, border),
            border,
            "an uncolored marker uses the border role",
        );
        assert_eq!(
            marker_ink(&plain, Some("red"), border),
            default,
            "the view default sits between the marker and the border",
        );

        let colored = EdgeMarker {
            color: Some("blue".to_owned()),
            ..plain
        };
        assert_eq!(
            marker_ink(&colored, Some("red"), border),
            own,
            "the marker's own color wins",
        );
    }

    #[test]
    fn connection_line_style_keeps_the_defaults_and_applies_overrides() {
        let primary = Ink::parse("green").expect("a named color parses");
        assert_eq!(
            resolved_connection_line(None, primary),
            (primary, 2.0, false),
            "absent style keeps the primary ink, 2 points, solid",
        );

        let style = ConnectionLineStyle {
            color: Some("red".to_owned()),
            width: Some(4.0),
            dashed: true,
        };
        assert_eq!(
            resolved_connection_line(Some(&style), primary),
            (Ink::parse("red").expect("a named color parses"), 4.0, true),
        );
    }
}
