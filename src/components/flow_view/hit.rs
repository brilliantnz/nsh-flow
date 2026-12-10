//! Hit testing for the flow canvas.
//!
//! The topmost visible node containing a flow point, and the nearest painted
//! edge within its interaction width.

use super::payload::edge_hit_width;
use super::placement::{NodeIndex, PlacedNodes, edge_endpoints, resolved_edge_options};
use super::{
    ConnectionMode, DefaultEdgeOptions, EdgeHit, EdgeRender, HandleRegistry, distance_to_edge,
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
#[expect(
    clippy::too_many_arguments,
    reason = "the hit test reads the placed graph, the registry, the view options and the gate together"
)]
pub(super) fn edge_at_flow_point(
    placed: &PlacedNodes,
    edges: &[EdgeRender],
    registry: &HandleRegistry,
    defaults: Option<&DefaultEdgeOptions>,
    connection_mode: ConnectionMode,
    point: Point,
    width: f64,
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
