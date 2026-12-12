//! Hit testing for the flow canvas.
//!
//! The topmost visible node containing a flow point, and the nearest painted
//! edge within its interaction width.

use super::payload::edge_hit_width;
use super::placement::{
    NodeIndex, PlacedNodes, edge_endpoints, edge_overlaps, rect_has_area, resolved_edge_options,
};
use super::{
    ConnectionMode, DefaultEdgeOptions, EdgeHit, EdgeRender, HandleRegistry, Rect, distance_to_edge,
};
use crate::core::viewport::Point;

/// The topmost visible node, if any, at `flow`: its payload with its box.
pub(super) fn node_at_flow_point(
    placed: &PlacedNodes,
    flow: Point,
) -> Option<super::placement::PlacedNode<'_>> {
    placed.iter().rev().find(|entry| {
        if entry.payload.hidden {
            return false;
        }

        let rect = entry.rect;
        flow.x >= rect.x
            && flow.x <= rect.x + rect.width
            && flow.y >= rect.y
            && flow.y <= rect.y + rect.height
    })
}

/// Which gates an edge hit applies.
#[derive(Debug, Clone, Copy)]
pub(super) enum EdgeHitGate {
    /// A press or context menu: the per-edge selectable flag over the
    /// global switch.
    Press { global_selectable: bool },
    /// A hover: no selectable gate; hidden edges, hidden endpoint nodes
    /// and missing endpoints are skipped.
    Hover,
}

/// The id of the painted edge nearest `point`, within `width`.
///
/// Hit testing reads the committed boxes, not a live drag's offsets: a node
/// drag owns the pointer, so an edge hit cannot arrive while it runs.
/// Hits follow the painted line: an edge whose endpoint union box lies
/// outside `visible` never hits, so the test takes the same visible rect
/// the paint pass culls by, with no dragged-set bypass (a drag owns the
/// pointer, so no hit can arrive while one runs).
#[expect(
    clippy::too_many_arguments,
    reason = "the hit test reads the placed graph, the registry, the view options, the visible rect and the gate together"
)]
pub(super) fn edge_at_flow_point(
    placed: &PlacedNodes,
    edges: &[EdgeRender],
    registry: &HandleRegistry,
    defaults: Option<&DefaultEdgeOptions>,
    connection_mode: ConnectionMode,
    point: Point,
    width: f64,
    visible: Option<Rect>,
    gate: EdgeHitGate,
) -> Option<String> {
    let mut nearest: Option<(&str, f64)> = None;

    // One node index for the whole pass: the endpoint pre-check was a linear
    // node scan per edge, on every pointer move.
    let index = NodeIndex::new(placed);

    for edge in edges {
        let resolved = resolved_edge_options(edge, defaults);
        let selectable = match gate {
            EdgeHitGate::Press { global_selectable } => {
                resolved.selectable.unwrap_or(global_selectable)
            }
            EdgeHitGate::Hover => true,
        };

        if edge.hidden || !selectable {
            continue;
        }

        let Some((source_node, target_node)) = index.pair(edge) else {
            continue;
        };

        if source_node.payload.hidden || target_node.payload.hidden {
            continue;
        }

        // An unpainted edge cannot be hovered or pressed: its endpoint
        // union box must overlap the visible rect, exactly as in paint.
        if let Some(rect) = visible
            && (!rect_has_area(rect) || !edge_overlaps(source_node.rect, target_node.rect, rect))
        {
            continue;
        }

        let Some((source, target)) = edge_endpoints(edge, &index, registry, connection_mode, None)
        else {
            continue;
        };
        let distance = distance_to_edge(
            point,
            EdgeHit {
                id: edge.id.as_str(),
                source,
                target,
                kind: resolved.kind,
                options: resolved.path_options,
            },
        );
        let allowed = edge_hit_width(edge, width);

        if distance > allowed {
            continue;
        }

        if nearest.is_none_or(|(_, best)| distance < best) {
            nearest = Some((edge.id.as_str(), distance));
        }
    }

    nearest.map(|(id, _)| id.to_owned())
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::bridge::NodeRender;
    use crate::components::flow_view::placement::place_nodes;

    #[test]
    fn an_edge_hit_follows_the_painted_visibility_rule() {
        let sized = |id: &str, x: f64, label: &str| NodeRender {
            width: Some(150.0),
            height: Some(56.0),
            ..NodeRender::new(id, x, 0.0, label)
        };
        let nodes = vec![
            sized("a", 0.0, "A"),
            sized("b", 200.0, "B"),
            sized("c", 2000.0, "C"),
        ];
        let placed = place_nodes(Rc::new(nodes), Point::default());
        let registry = HandleRegistry::default();
        let edge = |id: &str, source: &str, target: &str| EdgeRender {
            id: id.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            ..EdgeRender::default()
        };
        // e1 runs a -> b; e2 runs a -> c, sharing the horizontal route
        // from a's right handle along y = 28.
        let edges = vec![edge("e1", "a", "b"), edge("e2", "a", "c")];
        // Covers a and b, not c.
        let ab_visible = Rect {
            x: 0.0,
            y: 0.0,
            width: 360.0,
            height: 100.0,
        };

        let hit = |point: Point, visible: Option<Rect>| {
            edge_at_flow_point(
                &placed,
                &edges,
                &registry,
                None,
                ConnectionMode::Strict,
                point,
                10.0,
                visible,
                EdgeHitGate::Hover,
            )
        };

        assert_eq!(
            hit(Point { x: 175.0, y: 28.0 }, Some(ab_visible)).as_deref(),
            Some("e1"),
            "an edge between two visible endpoints hits on its route",
        );
        assert_eq!(
            hit(Point { x: 300.0, y: 28.0 }, Some(ab_visible)).as_deref(),
            Some("e2"),
            "an edge to a culled endpoint still hits on its in-rect segment, like the paint",
        );
        assert_eq!(
            hit(
                Point { x: 175.0, y: 28.0 },
                Some(Rect {
                    x: 5000.0,
                    y: 5000.0,
                    width: 100.0,
                    height: 100.0,
                }),
            ),
            None,
            "an edge whose union box lies outside the visible rect does not hit",
        );
        assert_eq!(
            hit(Point { x: 1000.0, y: 28.0 }, None).as_deref(),
            Some("e2"),
            "with culling off the same edge hits anywhere along its route",
        );
        assert_eq!(
            hit(
                Point { x: 175.0, y: 28.0 },
                Some(Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 0.0,
                    height: 0.0,
                }),
            ),
            None,
            "a zero-area visible rect hits nothing",
        );
    }
}
