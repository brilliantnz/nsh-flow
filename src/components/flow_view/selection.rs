//! Selection helpers for the flow canvas.
//!
//! Selected ids, box-selection targets, committed selection writes, set
//! toggles and the subtree expansion a delete seeds from.

use std::rc::Rc;

use nsh_core::keymap::Modifiers;

use super::input::multi_modifier;
use super::payload::{node_deletable, node_selectable};
use super::placement::PlacedNodes;
use super::{BTreeSet, ControllerHandle, EdgeRender, Node, NodeRender, Signal, batch};
use crate::bridge::KeySpec;
use crate::core::viewport::Point;

/// The view-side selection: the selected node ids and the selected edge
/// ids, kept apart because a node and an edge may share one id.
///
/// This is the view's single selection source. Payload `selected` flags are
/// derived from it when payloads are built or synced, and the controller's
/// flags are written only at commit, so a gesture preview never fights the
/// controller echo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Selection {
    /// The selected node ids.
    pub(crate) nodes: BTreeSet<String>,

    /// The selected edge ids.
    pub(crate) edges: BTreeSet<String>,
}

impl Selection {
    /// Whether nothing is selected.
    pub(crate) fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.edges.is_empty()
    }

    /// Whether the node `id` is selected.
    pub(crate) fn contains_node(&self, id: &str) -> bool {
        self.nodes.contains(id)
    }

    /// Whether the edge `id` is selected.
    pub(crate) fn contains_edge(&self, id: &str) -> bool {
        self.edges.contains(id)
    }
}

/// The ids of the selected render edges.
///
/// A seeding scan only: payload flags arrive already set from the controller
/// or the props, and the view derives them from [`Selection`] after that.
pub(super) fn selected_edge_ids(edges: &[EdgeRender]) -> BTreeSet<String> {
    edges
        .iter()
        .filter(|edge| edge.selected)
        .map(|edge| edge.id.clone())
        .collect()
}

/// Clones the nodes `keep` accepts, in list order (not `keep` order), with
/// `selected` decided by `selected`.
pub(super) fn selected_payloads(
    nodes: &[NodeRender],
    keep: impl Fn(&NodeRender) -> bool,
    selected: impl Fn(&NodeRender) -> bool,
) -> Vec<NodeRender> {
    nodes
        .iter()
        .filter(|node| keep(node))
        .cloned()
        .map(|node| NodeRender {
            selected: selected(&node),
            ..node
        })
        .collect()
}

/// The core node boxes a selection box tests.
///
/// Render payloads keep parent-relative positions; the core's box tests take
/// [`Node`] values, so the absolute boxes are rebuilt around the same sizes
/// the layers draw.
pub(super) fn render_core_nodes(placed: &PlacedNodes, global_selectable: bool) -> Vec<Node<()>> {
    placed
        .iter()
        .filter(|entry| node_selectable(entry.payload, global_selectable))
        .map(|entry| {
            let bounds = entry.rect;

            Node {
                id: entry.payload.id.clone(),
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

/// Writes `next` as the selection, through the controller when there is one
/// and through the local signals always.
///
/// The local write makes the value, the payload flags, the border and the
/// elevation order current at once; the controller commit confirms the same
/// flags a turn later. Prefer [`sync_selection`] for previews and
/// [`commit_selection`] for the controller write; this is the combined path
/// every commit, restore and discrete press takes.
#[expect(
    clippy::rc_buffer,
    reason = "shared list needs Rc::make_mut for copy-on-write commits"
)]
pub(super) fn apply_selection(
    controller: Option<&ControllerHandle>,
    nodes: Signal<Rc<Vec<NodeRender>>>,
    edges: Signal<Rc<Vec<EdgeRender>>>,
    selection: Signal<Selection>,
    next: &Selection,
) {
    sync_selection(nodes, edges, selection, next);
    commit_selection(controller, next);
}

/// Writes `next` into the view's own signals: the selection value and the
/// payload `selected` flags it derives.
///
/// Previews call this mid-gesture without touching the controller, so the
/// controller echo can no longer fight a live preview; the end, cancel and
/// lock paths then commit or restore the press-time set.
#[expect(
    clippy::rc_buffer,
    reason = "shared list needs Rc::make_mut for copy-on-write commits"
)]
pub(super) fn sync_selection(
    nodes: Signal<Rc<Vec<NodeRender>>>,
    edges: Signal<Rc<Vec<EdgeRender>>>,
    selection: Signal<Selection>,
    next: &Selection,
) {
    batch(|| {
        let nodes_differ = nodes.with_untracked(|list| {
            list.iter()
                .any(|node| node.selected != next.contains_node(&node.id))
        });
        if nodes_differ {
            nodes.update(|list| {
                for node in Rc::make_mut(list) {
                    node.selected = next.contains_node(&node.id);
                }
            });
        }

        let edges_differ = edges.with_untracked(|list| {
            list.iter()
                .any(|edge| edge.selected != next.contains_edge(&edge.id))
        });
        if edges_differ {
            edges.update(|list| {
                for edge in Rc::make_mut(list) {
                    edge.selected = next.contains_edge(&edge.id);
                }
            });
        }

        if selection.with_untracked(|current| current != next) {
            selection.update(|current| *current = next.clone());
        }
    });
}

/// Writes `next` into the controller's selection flags, leaving the view's
/// own signals alone.
///
/// Skipped flags stay as they are, so a commit writes only what changed; a
/// `None` controller commits nowhere. The mirror task confirms the same
/// value back into the view a turn later.
pub(super) fn commit_selection(controller: Option<&ControllerHandle>, next: &Selection) {
    let Some(handle) = controller else {
        return;
    };

    handle.with_mut(|flow| {
        // One batch per kind: every changed flag lands with one rebuild
        // and one notify, instead of one per column the selection touched.
        let node_patches: Vec<crate::bridge::ControllerNodeUpdate> = flow
            .get_nodes()
            .iter()
            .filter(|node| node.selected != next.contains_node(&node.id))
            .map(|node| crate::bridge::ControllerNodeUpdate {
                id: node.id.clone(),
                patch: crate::bridge::ControllerNodePatch {
                    selected: next.contains_node(&node.id).into(),
                    ..crate::bridge::ControllerNodePatch::default()
                },
            })
            .collect();
        flow.update_nodes(node_patches);

        let edge_patches: Vec<crate::bridge::ControllerEdgeUpdate> = flow
            .get_edges()
            .iter()
            .filter(|edge| edge.selected != next.contains_edge(&edge.id))
            .map(|edge| crate::bridge::ControllerEdgeUpdate {
                id: edge.id.clone(),
                patch: crate::bridge::ControllerEdgePatch {
                    selected: next.contains_edge(&edge.id).into(),
                    ..crate::bridge::ControllerEdgePatch::default()
                },
            })
            .collect();
        flow.update_edges(edge_patches);
    });
}

/// The selection a box writes: the covered nodes, or the press-time
/// selection plus them while the multi modifier is held.
///
/// A box selects nodes only: the caller pairs the result with an empty edge
/// set, so an edge selection always clears when the box commits.
pub(super) fn box_selection(
    base: &BTreeSet<String>,
    covered: BTreeSet<String>,
    multi: bool,
) -> BTreeSet<String> {
    if multi {
        base.union(&covered).cloned().collect()
    } else {
        covered
    }
}

/// The live multi mode of a running box.
///
/// A mouse move reports the modifiers held now; a platform that reports none
/// (a touch) keeps the value the press started with.
pub(super) fn resolve_box_multi(
    press: bool,
    live: Option<Modifiers>,
    spec: Option<&KeySpec>,
) -> bool {
    live.map_or(press, |modifiers| multi_modifier(modifiers, spec))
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
    placed: &PlacedNodes,
    seed: impl Iterator<Item = &'a str>,
) -> BTreeSet<String> {
    let payloads = placed.payloads();
    let mut included: BTreeSet<String> = seed
        .filter(|id| placed.get(id).is_some())
        .map(str::to_owned)
        .collect();
    let mut frontier: Vec<String> = included.iter().cloned().collect();

    // The walk fronts by id over the snapshot's children adjacency: a
    // node's children hang off its last entry, exactly as the former
    // parent-id map grouped them.
    while let Some(parent) = frontier.pop() {
        if let Some(index) = placed.last_index_of(&parent) {
            for &child in placed.children_of(index) {
                let node = &payloads[child];

                if node_deletable(node) && included.insert(node.id.clone()) {
                    frontier.push(node.id.clone());
                }
            }
        }
    }

    included
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_replaces_the_selection_without_the_modifier() {
        let base = BTreeSet::from(["a".to_owned()]);
        let covered = BTreeSet::from(["b".to_owned(), "c".to_owned()]);

        assert_eq!(
            box_selection(&base, covered, false),
            BTreeSet::from(["b".to_owned(), "c".to_owned()]),
        );
    }

    #[test]
    fn a_box_adds_to_the_press_selection_with_the_modifier() {
        let base = BTreeSet::from(["a".to_owned(), "b".to_owned()]);
        let covered = BTreeSet::from(["b".to_owned(), "c".to_owned()]);

        assert_eq!(
            box_selection(&base, covered, true),
            BTreeSet::from(["a".to_owned(), "b".to_owned(), "c".to_owned()]),
        );
    }

    #[test]
    fn a_live_modifier_overrides_the_press_state() {
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        let plain = Modifiers::default();
        let spec = KeySpec::single("Shift");

        assert!(
            !resolve_box_multi(true, Some(plain), Some(&spec)),
            "releasing the key mid-box turns the union off",
        );
        assert!(
            resolve_box_multi(false, Some(shift), Some(&spec)),
            "pressing the key mid-box turns the union on",
        );
        assert!(
            resolve_box_multi(true, None, Some(&spec)),
            "a platform without live modifiers keeps the press value",
        );
        assert!(!resolve_box_multi(false, None, Some(&spec)));
    }

    #[test]
    fn box_targets_skip_hidden_and_unselectable_nodes() {
        let mut selected = NodeRender::new("a", 0.0, 0.0, "A");
        let mut hidden = NodeRender::new("b", 10.0, 10.0, "B");
        hidden.hidden = true;
        let mut unselectable = NodeRender::new("c", 20.0, 20.0, "C");
        unselectable.selectable = Some(false);
        selected.selectable = Some(true);

        let placed = super::super::placement::place_nodes(
            std::rc::Rc::new(vec![selected, hidden, unselectable]),
            crate::core::viewport::Point::default(),
        );
        let ids: Vec<String> = render_core_nodes(&placed, true)
            .into_iter()
            .map(|node| node.id)
            .collect();
        assert_eq!(ids, ["a"]);
    }

    #[test]
    fn selected_payloads_filters_in_list_order_and_sets_the_flag() {
        let mut a = NodeRender::new("a", 0.0, 0.0, "A");
        a.selected = true;
        let b = NodeRender::new("b", 10.0, 10.0, "B");
        let c = NodeRender::new("c", 20.0, 20.0, "C");
        let nodes = [a, b, c];
        let kept = ["c", "a"];

        let payload = selected_payloads(
            &nodes,
            |node| kept.contains(&node.id.as_str()),
            |node| node.id == "c",
        );

        let ids: Vec<&str> = payload.iter().map(|node| node.id.as_str()).collect();
        assert_eq!(ids, ["a", "c"], "list order wins over the kept order");
        assert_eq!(
            payload.iter().map(|node| node.selected).collect::<Vec<_>>(),
            [false, true],
            "the flag comes from the predicate, not the input",
        );
    }
}
