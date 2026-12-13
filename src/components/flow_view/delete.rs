//! Deletion for the flow canvas.
//!
//! The deletable set, its veto guard and announcement, and the request path
//! that removes the set through the controller or the local signals.

use super::payload::{edge_deletable, node_deletable};
use super::placement::{PlacedNodes, place_nodes};
use super::selection::{Selection, with_descendants};
use super::{
    AriaStrings, BTreeSet, BeforeDelete, BeforeDeleteInner, ControllerHandle, DefaultEdgeOptions,
    DeleteEvent, DeleteSet, EdgeRender, NodeRender, NshFlowViewEvent, Rc, Signal, Stored,
    announce_for_accessibility, batch, deferred_seq, spawn,
};

pub(super) fn delete_set(
    placed: &PlacedNodes,
    edges: &[EdgeRender],
    selection: &Selection,
    defaults: Option<&DefaultEdgeOptions>,
) -> DeleteSet {
    let nodes = placed.payloads();
    let included = with_descendants(
        placed,
        nodes
            .iter()
            .filter(|node| selection.contains_node(&node.id) && node_deletable(node))
            .map(|node| node.id.as_str()),
    );

    let selected_nodes: Vec<NodeRender> = nodes
        .iter()
        .filter(|node| included.contains(node.id.as_str()))
        .cloned()
        .map(|node| NodeRender {
            selected: true,
            ..node
        })
        .collect();
    let node_ids: BTreeSet<&str> = selected_nodes.iter().map(|node| node.id.as_str()).collect();

    let removed_edges: Vec<EdgeRender> = edges
        .iter()
        .filter(|edge| {
            edge_deletable(edge, defaults)
                && (selection.contains_edge(&edge.id)
                    || node_ids.contains(edge.source.as_str())
                    || node_ids.contains(edge.target.as_str()))
        })
        .cloned()
        .collect();

    DeleteSet {
        nodes: selected_nodes,
        edges: removed_edges,
    }
}

/// Removes the set through the controller or the local signals, then reports
/// the delete.
#[expect(
    clippy::rc_buffer,
    reason = "shared list needs Rc::make_mut for copy-on-write commits"
)]
pub(super) fn perform_delete(
    controller: Option<ControllerHandle>,
    nodes: Signal<Rc<Vec<NodeRender>>>,
    edges: Signal<Rc<Vec<EdgeRender>>>,
    selection: Signal<Selection>,
    announce: &DeleteAnnouncement,
    emit: &Rc<dyn Fn(NshFlowViewEvent)>,
    set: DeleteSet,
) {
    if set.nodes.is_empty() && set.edges.is_empty() {
        return;
    }

    let node_ids: Vec<String> = set.nodes.iter().map(|node| node.id.clone()).collect();
    let edge_ids: Vec<String> = set.edges.iter().map(|edge| edge.id.clone()).collect();
    let removed_nodes: BTreeSet<String> = node_ids.iter().cloned().collect();
    let removed_edges: BTreeSet<String> = edge_ids.iter().cloned().collect();

    if let Some(handle) = controller {
        handle.with_mut(|flow| {
            flow.delete_elements(node_ids, edge_ids);
        });
    }

    if announce.text.is_some() {
        announce.announced.replace(true);
    }

    batch(|| {
        nodes.update(|list| Rc::make_mut(list).retain(|node| !removed_nodes.contains(&node.id)));
        edges.update(|list| Rc::make_mut(list).retain(|edge| !removed_edges.contains(&edge.id)));
        selection.set(Selection::default());
    });

    if let Some(aria) = &announce.text {
        announce_for_accessibility(aria.deletion_text(set.nodes.len(), set.edges.len()));
    }

    let mut delete_events = Vec::new();
    if !set.edges.is_empty() {
        delete_events.push(NshFlowViewEvent::EdgesDelete(
            crate::bridge::EdgesDeleteEvent {
                edges: set.edges.clone(),
            },
        ));
    }
    if !set.nodes.is_empty() {
        delete_events.push(NshFlowViewEvent::NodesDelete(
            crate::bridge::NodesDeleteEvent {
                nodes: set.nodes.clone(),
            },
        ));
    }
    delete_events.push(NshFlowViewEvent::Delete(DeleteEvent {
        nodes: set.nodes,
        edges: set.edges,
    }));
    deferred_seq(emit, delete_events);
}

/// What the delete flow asks before and says after a deletion.
pub(super) struct DeleteGuard {
    /// The app's veto, when it has one.
    pub(super) veto: Option<BeforeDelete>,

    /// Set when the delete announced itself, so the selection effect does not
    /// announce the clear as well.
    pub(super) announced: Stored<bool>,

    /// The strings to announce a completed delete with, when accessibility
    /// is on.
    pub(super) announce: Option<AriaStrings>,

    /// The default edge options, whose `deletable` also filters a
    /// substitute set.
    pub(super) defaults: Option<DefaultEdgeOptions>,
}

/// The announcement a deletion makes, and the flag that keeps the selection
/// clear from announcing too.
#[derive(Clone)]
pub(super) struct DeleteAnnouncement {
    /// Set once the deletion announced itself.
    pub(super) announced: Stored<bool>,

    /// The strings, when accessibility is on.
    pub(super) text: Option<AriaStrings>,
}

/// Runs the veto guard and then the deletion.
///
/// A native guard runs synchronously; a JS guard is called asynchronously (a
/// key event runs outside a JS call), and a guard that throws blocks the
/// delete too: only an explicit allow or a substitute set proceeds. A veto
/// leaves everything in place and reports nothing.
///
/// The set is snapshotted at the keypress: a JS guard that resolves after
/// the selection moved still deletes the elements the press selected.
/// The deletion set for explicitly named ids, filtered by `deletable`.
pub(super) fn substitute_delete_set(
    placed: &PlacedNodes,
    edges: &[EdgeRender],
    node_ids: &[String],
    edge_ids: &[String],
    defaults: Option<&DefaultEdgeOptions>,
) -> DeleteSet {
    let nodes = placed.payloads();
    let wanted_nodes: BTreeSet<&str> = node_ids.iter().map(String::as_str).collect();
    let wanted_edges: BTreeSet<&str> = edge_ids.iter().map(String::as_str).collect();

    // The guard names the ids, so the nodes keep their own flags: the
    // selection remap belongs to the selection-based set only. The subtree
    // rule still applies, so naming a group never orphans its children.
    let included = with_descendants(
        placed,
        nodes
            .iter()
            .filter(|node| wanted_nodes.contains(node.id.as_str()) && node_deletable(node))
            .map(|node| node.id.as_str()),
    );
    let selected_nodes: Vec<NodeRender> = nodes
        .iter()
        .filter(|node| included.contains(node.id.as_str()))
        .cloned()
        .collect();
    let removed_node_ids: BTreeSet<&str> =
        selected_nodes.iter().map(|node| node.id.as_str()).collect();

    let removed_edges: Vec<EdgeRender> = edges
        .iter()
        .filter(|edge| {
            edge_deletable(edge, defaults)
                && (wanted_edges.contains(edge.id.as_str())
                    || removed_node_ids.contains(edge.source.as_str())
                    || removed_node_ids.contains(edge.target.as_str()))
        })
        .cloned()
        .collect();

    DeleteSet {
        nodes: selected_nodes,
        edges: removed_edges,
    }
}

#[expect(
    clippy::rc_buffer,
    reason = "shared list needs Rc::make_mut for copy-on-write commits"
)]
#[expect(
    clippy::too_many_arguments,
    reason = "a delete request carries its signals, guard and set together"
)]
pub(super) fn request_delete(
    controller: Option<ControllerHandle>,
    nodes: Signal<Rc<Vec<NodeRender>>>,
    edges: Signal<Rc<Vec<EdgeRender>>>,
    selection: Signal<Selection>,
    node_origin: crate::core::viewport::Point,
    guard: DeleteGuard,
    emit: &Rc<dyn Fn(NshFlowViewEvent)>,
    set: DeleteSet,
) {
    let DeleteGuard {
        veto,
        announced,
        announce,
        defaults,
    } = guard;
    let announce = DeleteAnnouncement {
        announced,
        text: announce,
    };

    if let Some(veto) = veto {
        match veto.inner() {
            BeforeDeleteInner::Native(decide) => {
                let set = match decide(&set) {
                    crate::bridge::DeleteDecision::Allow => set,
                    crate::bridge::DeleteDecision::Deny => return,
                    crate::bridge::DeleteDecision::Substitute {
                        nodes: node_ids,
                        edges: edge_ids,
                    } => substitute_delete_set(
                        &place_nodes(nodes.get_untracked(), node_origin),
                        &edges.get_untracked(),
                        &node_ids,
                        &edge_ids,
                        defaults.as_ref(),
                    ),
                };

                perform_delete(controller, nodes, edges, selection, &announce, emit, set);
                return;
            }
            BeforeDeleteInner::Js(callback) => {
                // The task outlives the guard borrow.
                let callback = callback.clone();
                let task_set = set;
                let task_nodes = nodes.get_untracked();
                let task_edges = edges.get_untracked();
                let task_controller = controller;
                #[expect(
                    clippy::redundant_clone,
                    reason = "the spawned task must own the announcement"
                )]
                let task_announce = announce.clone();
                let task_emit = Rc::clone(emit);

                spawn(async move {
                    let Ok(decision) = callback.call_async(task_set.clone()).await else {
                        return;
                    };
                    let set = match decision {
                        crate::bridge::DeleteDecision::Allow => task_set,
                        crate::bridge::DeleteDecision::Deny => return,
                        crate::bridge::DeleteDecision::Substitute { nodes, edges } => {
                            substitute_delete_set(
                                &place_nodes(Rc::clone(&task_nodes), node_origin),
                                &task_edges,
                                &nodes,
                                &edges,
                                defaults.as_ref(),
                            )
                        }
                    };

                    perform_delete(
                        task_controller,
                        nodes,
                        edges,
                        selection,
                        &task_announce,
                        &task_emit,
                        set,
                    );
                });

                return;
            }
        }
    }

    perform_delete(controller, nodes, edges, selection, &announce, emit, set);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn substitute_delete_set_filters_deletable_items() {
        let mut node = NodeRender::new("a", 0.0, 0.0, "A");
        let blocked = NodeRender::new("b", 10.0, 0.0, "B");
        node.deletable = Some(false);

        let edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };

        let placed = place_nodes(
            Rc::new(vec![node, blocked]),
            crate::core::viewport::Point::default(),
        );
        let set = substitute_delete_set(
            &placed,
            &[edge],
            &["a".to_owned()],
            &["missing".to_owned()],
            None,
        );

        let removed: Vec<&str> = set.nodes.iter().map(|node| node.id.as_str()).collect();
        assert!(removed.is_empty(), "the non-deletable node is filtered out");
        assert!(
            set.edges.is_empty(),
            "the edge touching only the blocked node is not removed",
        );
    }

    #[test]
    fn delete_set_skips_elements_that_forbid_deletion() {
        let mut first = NodeRender::new("a", 0.0, 0.0, "A");
        first.deletable = Some(false);
        let second = NodeRender::new("b", 100.0, 0.0, "B");

        let mut blocked = EdgeRender {
            id: "e1".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            selected: true,
            ..EdgeRender::default()
        };
        blocked.deletable = Some(false);
        let removable = EdgeRender {
            id: "e2".to_owned(),
            source: "b".to_owned(),
            target: "c".to_owned(),
            selected: true,
            ..EdgeRender::default()
        };

        let selection = Selection {
            nodes: BTreeSet::from(["a".to_owned(), "b".to_owned()]),
            edges: BTreeSet::from(["e1".to_owned(), "e2".to_owned()]),
        };
        let placed = place_nodes(
            Rc::new(vec![first, second]),
            crate::core::viewport::Point::default(),
        );
        let set = delete_set(&placed, &[blocked, removable], &selection, None);

        assert_eq!(
            set.nodes
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            ["b"],
            "a node with deletable: false stays",
        );
        assert_eq!(
            set.edges
                .iter()
                .map(|edge| edge.id.as_str())
                .collect::<Vec<_>>(),
            ["e2"],
            "the selected deletable edge is removed, the blocked one is not",
        );
    }

    #[test]
    fn a_substituted_delete_still_removes_a_groups_children() {
        let parent = NodeRender::new("p", 0.0, 0.0, "P");
        let mut child = NodeRender::new("c", 10.0, 10.0, "C");
        child.parent_id = Some("p".to_owned());
        let mut blocked = NodeRender::new("x", 20.0, 0.0, "X");
        blocked.parent_id = Some("p".to_owned());
        blocked.deletable = Some(false);
        let mut beneath = NodeRender::new("y", 5.0, 5.0, "Y");
        beneath.parent_id = Some("x".to_owned());
        let nodes = vec![parent, child, blocked, beneath];

        let placed = place_nodes(Rc::new(nodes), crate::core::viewport::Point::default());
        let set = substitute_delete_set(&placed, &[], &["p".to_owned()], &[], None);
        let removed: Vec<&str> = set.nodes.iter().map(|node| node.id.as_str()).collect();

        assert_eq!(
            removed,
            vec!["p", "c"],
            "naming a group removes its children but not a non-deletable branch"
        );
    }
}
