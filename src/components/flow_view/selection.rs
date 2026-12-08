//! Selection helpers for the flow canvas.
//!
//! Selected ids, box-selection targets, committed selection writes, set
//! toggles and the subtree expansion a delete seeds from.

use super::payload::{node_deletable, node_selectable};
use super::{BTreeSet, ControllerHandle, EdgeRender, Node, NodeRender, Signal, batch, node_bounds};
use crate::core::viewport::Point;

/// The ids of the selected render edges.
pub(super) fn selected_edge_ids(edges: &[EdgeRender]) -> BTreeSet<String> {
    edges
        .iter()
        .filter(|edge| edge.selected)
        .map(|edge| edge.id.clone())
        .collect()
}

/// The core node boxes a selection box tests.
///
/// Render nodes carry their own boxes; the core's box tests take
/// [`Node`] values, so the boxes are rebuilt around the same positions and
/// sizes the layers draw.
pub(super) fn render_core_nodes(nodes: &[NodeRender], global_selectable: bool) -> Vec<Node<()>> {
    nodes
        .iter()
        .filter(|node| node_selectable(node, global_selectable))
        .map(|node| {
            let bounds = node_bounds(node);

            Node {
                id: node.id.clone(),
                position: Point {
                    x: bounds.x,
                    y: bounds.y,
                },
                width: Some(bounds.width),
                height: Some(bounds.height),
                ..Node::default()
            }
        })
        .collect()
}

/// Writes `next_nodes` and `next_edges` as the selection, through the
/// controller when there is one and through the local signals always.
///
/// The local write makes the border, the elevation order and the payloads
/// current at once; the controller's own notification confirms the same
/// flags a turn later. It is only called outside a native gesture.
pub(super) fn apply_selection(
    controller: Option<&ControllerHandle>,
    nodes: Signal<Vec<NodeRender>>,
    edges: Signal<Vec<EdgeRender>>,
    selection: Signal<BTreeSet<String>>,
    next_nodes: BTreeSet<String>,
    next_edges: &BTreeSet<String>,
) {
    if let Some(handle) = controller {
        handle.with_mut(|flow| {
            for node in flow.get_nodes() {
                if node.selected != next_nodes.contains(&node.id) {
                    flow.update_node(
                        node.id.clone(),
                        crate::bridge::ControllerNodePatch {
                            selected: Some(next_nodes.contains(&node.id)),
                            ..crate::bridge::ControllerNodePatch::default()
                        },
                    );
                }
            }

            for edge in flow.get_edges() {
                if edge.selected != next_edges.contains(&edge.id) {
                    flow.update_edge(
                        edge.id.clone(),
                        crate::bridge::ControllerEdgePatch {
                            selected: Some(next_edges.contains(&edge.id)),
                            ..crate::bridge::ControllerEdgePatch::default()
                        },
                    );
                }
            }
        });
    }

    batch(|| {
        nodes.update(|list| {
            for node in list {
                node.selected = next_nodes.contains(&node.id);
            }
        });
        edges.update(|list| {
            for edge in list {
                edge.selected = next_edges.contains(&edge.id);
            }
        });
        selection.set(next_nodes);
    });
}

/// Toggles `id` in `set`.
pub(super) fn toggle_id(mut set: BTreeSet<String>, id: String) -> BTreeSet<String> {
    if !set.remove(&id) {
        set.insert(id);
    }

    set
}

/// The elements a delete would remove: every selected node, and every selected
/// edge plus the edges touching a selected node.
/// The ids a delete removes from its seed: the seed itself plus every child
/// that may be removed.
///
/// A subtree goes with its parent; a node that forbids deletion keeps itself
/// and hides its own children from the walk, as the reference's
/// `getElementsToRemove` does.
pub(super) fn with_descendants<'a>(
    nodes: &[NodeRender],
    seed: impl Iterator<Item = &'a str>,
) -> BTreeSet<String> {
    let known: BTreeSet<&str> = nodes.iter().map(|node| node.id.as_str()).collect();
    let mut included: BTreeSet<String> = seed
        .filter(|id| known.contains(id))
        .map(str::to_owned)
        .collect();
    let mut frontier: Vec<String> = included.iter().cloned().collect();

    while let Some(parent) = frontier.pop() {
        for node in nodes {
            if node.parent_id.as_deref() == Some(parent.as_str())
                && node_deletable(node)
                && included.insert(node.id.clone())
            {
                frontier.push(node.id.clone());
            }
        }
    }

    included
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_targets_skip_hidden_and_unselectable_nodes() {
        let mut selected = NodeRender::new("a", 0.0, 0.0, "A");
        let mut hidden = NodeRender::new("b", 10.0, 10.0, "B");
        hidden.hidden = true;
        let mut unselectable = NodeRender::new("c", 20.0, 20.0, "C");
        unselectable.selectable = Some(false);
        selected.selectable = Some(true);

        let ids: Vec<String> = render_core_nodes(&[selected, hidden, unselectable], true)
            .into_iter()
            .map(|node| node.id)
            .collect();
        assert_eq!(ids, ["a"]);
    }
}
