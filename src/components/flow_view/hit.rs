//! Hit testing for the flow canvas.
//!
//! The topmost visible node containing a flow point, and the nearest painted
//! edge within its interaction width.

use super::payload::edge_hit_width;
use super::placement::{edge_endpoints, resolved_edge_options};
use super::{
    DefaultEdgeOptions, EdgeHit, EdgeRender, HandleRegistry, NodeRender, distance_to_edge,
    node_bounds,
};
use crate::core::viewport::Point;

/// The topmost visible node containing `flow`, if any.
pub(super) fn node_at_flow_point(nodes: &[NodeRender], flow: Point) -> Option<&NodeRender> {
    nodes.iter().rev().find(|node| {
        if node.hidden {
            return false;
        }

        let rect = node_bounds(node);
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
pub(super) fn edge_at_flow_point(
    nodes: &[NodeRender],
    edges: &[EdgeRender],
    registry: &HandleRegistry,
    defaults: Option<&DefaultEdgeOptions>,
    point: Point,
    width: f64,
    gate: EdgeHitGate,
) -> Option<String> {
    let mut nearest: Option<(&str, f64)> = None;

    // One id index for the existence/hidden pre-check instead of two linear
    // node scans per edge. The endpoint fallback in `edge_endpoints` still
    // scans the node list when no handle is registered.
    let mut by_id: std::collections::HashMap<&str, &NodeRender> =
        std::collections::HashMap::with_capacity(nodes.len());

    for node in nodes {
        // First wins, matching the linear scan this replaces.
        by_id.entry(node.id.as_str()).or_insert(node);
    }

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

        let (Some(source_node), Some(target_node)) = (
            by_id.get(edge.source.as_str()).copied(),
            by_id.get(edge.target.as_str()).copied(),
        ) else {
            continue;
        };

        if source_node.hidden || target_node.hidden {
            continue;
        }

        let Some((source, target)) = edge_endpoints(edge, nodes, registry, None) else {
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
