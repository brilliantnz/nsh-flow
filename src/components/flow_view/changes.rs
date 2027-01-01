//! Changesets between committed node and edge lists.
//!
//! A clearing transition carries the whole item (simplest convergence), while
//! ordinary changes go through tri-state patches.

use super::{
    BTreeSet, Edge, EdgeChangeset, EdgePatch, EdgeRender, HashMap, JsonValue, Node, NodeChangeset,
    NodePatch, NodeRender, node_bounds,
};
use crate::core::viewport::{FlowPosition, Point};

/// Whether a field that was set is now absent, which only a whole-item
/// change can express.
#[expect(
    clippy::ref_option,
    reason = "both sides are whole options, not a borrowed payload"
)]
fn cleared<T>(previous: &Option<T>, next: &Option<T>) -> bool {
    previous.is_some() && next.is_none()
}

/// The node changes between two committed lists.
#[expect(
    clippy::float_cmp,
    clippy::too_many_lines,
    reason = "committed values are compared exactly; one comparison per field"
)]
pub(super) fn node_changes_between(
    old: &[NodeRender],
    new: &[NodeRender],
) -> NodeChangeset<JsonValue> {
    let mut changes = NodeChangeset::new();

    let mut old_by_id: HashMap<&str, &NodeRender> = HashMap::with_capacity(old.len());

    for previous in old {
        old_by_id.entry(previous.id.as_str()).or_insert(previous);
    }

    let new_ids: BTreeSet<&str> = new.iter().map(|node| node.id.as_str()).collect();

    for node in old {
        if !new_ids.contains(node.id.as_str()) {
            changes.remove_change(node.id.clone());
        }
    }

    for node in new {
        if !old_by_id.contains_key(node.id.as_str()) {
            changes.add_change(Node::from(node));
        }
    }

    for node in new {
        let Some(previous) = old_by_id.get(node.id.as_str()).copied() else {
            continue;
        };

        // A clearing transition still carries the whole item so the controller
        // converges and a removed key disappears, even though `Update` with
        // `PatchField::Clear` could also express it. The core node carries the
        // kind and drag gate directly, so those commits take the whole item
        // regardless.
        let cleared = previous.kind != node.kind
            || previous.draggable != node.draggable
            || cleared(&previous.parent_id, &node.parent_id)
            || cleared(&previous.extent, &node.extent)
            || cleared(&previous.origin, &node.origin)
            || cleared(&previous.initial_width, &node.initial_width)
            || cleared(&previous.initial_height, &node.initial_height)
            || cleared(&previous.width, &node.width)
            || cleared(&previous.height, &node.height)
            || cleared(&previous.connectable, &node.connectable)
            || cleared(&previous.selectable, &node.selectable)
            || cleared(&previous.deletable, &node.deletable)
            || cleared(&previous.focusable, &node.focusable)
            || cleared(&previous.z_index, &node.z_index)
            || cleared(&previous.source_position, &node.source_position)
            || cleared(&previous.target_position, &node.target_position)
            || cleared(&previous.aria_label, &node.aria_label)
            || cleared(&previous.aria_role, &node.aria_role);

        if cleared {
            changes.replace_change(Node::from(node));
            continue;
        }

        if previous.selected != node.selected {
            changes.selection_change(node.id.clone(), node.selected);
        }

        if previous.x != node.x || previous.y != node.y {
            changes.position_change(
                node.id.clone(),
                Point {
                    x: node.x,
                    y: node.y,
                },
            );
        }

        let bounds = node_bounds(node);
        let previous_bounds = node_bounds(previous);

        if previous_bounds.width != bounds.width || previous_bounds.height != bounds.height {
            changes.dimension_change(
                node.id.clone(),
                crate::core::elements::Size {
                    width: bounds.width,
                    height: bounds.height,
                },
            );
        }

        if previous.data != node.data {
            // Replace, not merge: a removed key must disappear.
            changes.data_change_replace(node.id.clone(), node.data.clone());
        }

        let mut patch = NodePatch::default();

        if previous.dragging != node.dragging {
            patch.dragging = node.dragging.into();
        }
        if previous.resizing != node.resizing {
            patch.resizing = node.resizing.into();
        }
        if previous.hidden != node.hidden {
            patch.hidden = node.hidden.into();
        }
        if previous.connectable != node.connectable {
            patch.connectable = node.connectable.into();
        }
        if previous.selectable != node.selectable {
            patch.selectable = node.selectable.into();
        }
        if previous.deletable != node.deletable {
            patch.deletable = node.deletable.into();
        }
        if previous.focusable != node.focusable {
            patch.focusable = node.focusable.into();
        }
        if previous.z_index != node.z_index {
            patch.z_index = node.z_index.into();
        }
        if previous.source_position != node.source_position {
            patch.source_position = node.source_position.map(FlowPosition::from).into();
        }
        if previous.target_position != node.target_position {
            patch.target_position = node.target_position.map(FlowPosition::from).into();
        }
        if previous.aria_label != node.aria_label {
            patch.aria_label = node.aria_label.clone().into();
        }
        if previous.aria_role != node.aria_role {
            patch.aria_role = node.aria_role.clone().into();
        }
        if previous.expand_parent != node.expand_parent {
            patch.expand_parent = node.expand_parent.into();
        }
        if previous.parent_id != node.parent_id {
            patch.parent_id = node.parent_id.clone().into();
        }
        if previous.extent != node.extent {
            patch.extent = node.extent.into();
        }
        if previous.origin != node.origin {
            patch.origin = node.origin.map(Into::into).into();
        }
        if previous.initial_width != node.initial_width {
            patch.initial_width = node.initial_width.into();
        }
        if previous.initial_height != node.initial_height {
            patch.initial_height = node.initial_height.into();
        }
        if previous.width != node.width {
            patch.width = node.width.into();
        }
        if previous.height != node.height {
            patch.height = node.height.into();
        }

        if !patch.is_empty() {
            changes.update_change(node.id.clone(), patch);
        }
    }

    changes
}

/// The edge changes between two committed lists.
#[expect(
    clippy::too_many_lines,
    reason = "one comparison per committed field keeps the diff exhaustive"
)]
pub(super) fn edge_changes_between(
    old: &[EdgeRender],
    new: &[EdgeRender],
) -> EdgeChangeset<JsonValue> {
    let mut changes = EdgeChangeset::new();

    let mut old_by_id: HashMap<&str, &EdgeRender> = HashMap::with_capacity(old.len());

    for previous in old {
        old_by_id.entry(previous.id.as_str()).or_insert(previous);
    }

    let new_ids: BTreeSet<&str> = new.iter().map(|edge| edge.id.as_str()).collect();

    for edge in old {
        if !new_ids.contains(edge.id.as_str()) {
            changes.remove_change(edge.id.clone());
        }
    }

    for edge in new {
        if !old_by_id.contains_key(edge.id.as_str()) {
            changes.add_change(Edge::from(edge));
        }
    }

    for edge in new {
        let Some(previous) = old_by_id.get(edge.id.as_str()).copied() else {
            continue;
        };

        // A clearing transition still carries the whole edge so the controller
        // converges and a removed key disappears, even though `Update` with
        // `PatchField::Clear` could also express it.
        let cleared = cleared(&previous.source_handle, &edge.source_handle)
            || cleared(&previous.target_handle, &edge.target_handle)
            || cleared(&previous.kind, &edge.kind)
            || cleared(&previous.path_options, &edge.path_options)
            || cleared(&previous.marker_start, &edge.marker_start)
            || cleared(&previous.marker_end, &edge.marker_end)
            || cleared(&previous.selectable, &edge.selectable)
            || cleared(&previous.deletable, &edge.deletable)
            || cleared(&previous.focusable, &edge.focusable)
            || cleared(&previous.reconnectable, &edge.reconnectable)
            || cleared(&previous.interaction_width, &edge.interaction_width)
            || cleared(&previous.z_index, &edge.z_index)
            || cleared(&previous.aria_label, &edge.aria_label)
            || cleared(&previous.aria_role, &edge.aria_role)
            || cleared(&previous.edge_type, &edge.edge_type)
            || cleared(&previous.label, &edge.label)
            || cleared(&previous.label_show_bg, &edge.label_show_bg)
            || cleared(&previous.label_bg_padding, &edge.label_bg_padding)
            || cleared(&previous.label_bg_radius, &edge.label_bg_radius);

        if cleared {
            changes.replace_change(Edge::from(edge));
            continue;
        }

        if previous.selected != edge.selected {
            changes.selection_change(edge.id.clone(), edge.selected);
        }

        if previous.data != edge.data {
            // Replace, not merge: a removed key must disappear.
            changes.data_change_replace(edge.id.clone(), edge.data.clone());
        }

        let mut patch = EdgePatch::default();

        if previous.source != edge.source {
            patch.source = edge.source.clone().into();
        }
        if previous.target != edge.target {
            patch.target = edge.target.clone().into();
        }
        if previous.source_handle != edge.source_handle {
            patch.source_handle = edge.source_handle.clone().into();
        }
        if previous.target_handle != edge.target_handle {
            patch.target_handle = edge.target_handle.clone().into();
        }
        if previous.kind != edge.kind {
            patch.kind = edge.kind.map(Into::into).into();
        }
        if previous.path_options != edge.path_options {
            patch.path_options = edge.path_options.clone().map(Into::into).into();
        }
        if previous.marker_start != edge.marker_start {
            patch.marker_start = edge.marker_start.clone().map(Into::into).into();
        }
        if previous.marker_end != edge.marker_end {
            patch.marker_end = edge.marker_end.clone().map(Into::into).into();
        }
        if previous.hidden != edge.hidden {
            patch.hidden = edge.hidden.into();
        }
        if previous.selectable != edge.selectable {
            patch.selectable = edge.selectable.into();
        }
        if previous.deletable != edge.deletable {
            patch.deletable = edge.deletable.into();
        }
        if previous.focusable != edge.focusable {
            patch.focusable = edge.focusable.into();
        }
        if previous.reconnectable != edge.reconnectable {
            patch.reconnectable = edge.reconnectable.into();
        }
        if previous.interaction_width != edge.interaction_width {
            patch.interaction_width = edge.interaction_width.into();
        }
        if previous.z_index != edge.z_index {
            patch.z_index = edge.z_index.into();
        }
        if previous.animated != edge.animated {
            patch.animated = edge.animated.into();
        }
        if previous.aria_label != edge.aria_label {
            patch.aria_label = edge.aria_label.clone().into();
        }
        if previous.aria_role != edge.aria_role {
            patch.aria_role = edge.aria_role.clone().into();
        }
        if previous.edge_type != edge.edge_type {
            patch.edge_type = edge.edge_type.clone().into();
        }
        if previous.label != edge.label {
            patch.label = edge.label.clone().into();
        }
        if previous.label_show_bg != edge.label_show_bg {
            patch.label_show_bg = edge.label_show_bg.into();
        }
        if previous.label_bg_padding != edge.label_bg_padding {
            patch.label_bg_padding = edge.label_bg_padding.into();
        }
        if previous.label_bg_radius != edge.label_bg_radius {
            patch.label_bg_radius = edge.label_bg_radius.into();
        }

        if !patch.is_empty() {
            changes.update_change(edge.id.clone(), patch);
        }
    }

    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::{ControllerEdge, ControllerNode};
    use crate::core::changes::PatchField;
    use nsh_core::JsonValue;

    #[test]
    fn changeset_diffs_apply_idempotently() {
        let mut selected = NodeRender::new("a", 0.0, 0.0, "A");
        selected.selected = true;
        let removed = NodeRender::new("c", 30.0, 0.0, "C");
        let added = NodeRender::new("b", 20.0, 0.0, "B");

        let old = vec![NodeRender::new("a", 0.0, 0.0, "A"), removed];
        let new = vec![selected, added];

        let changes = node_changes_between(&old, &new);
        let core_old: Vec<Node<JsonValue>> = old
            .iter()
            .cloned()
            .map(|node| Node::from(ControllerNode::from(node)))
            .collect();
        let once = changes.apply_to(&core_old);
        let twice = changes.apply_to(&once);

        let ids = |nodes: &[Node<JsonValue>]| {
            nodes.iter().map(|node| node.id.clone()).collect::<Vec<_>>()
        };

        assert_eq!(ids(&once), ["a", "b"], "c is removed and b is added");
        assert_eq!(ids(&twice), ids(&once), "applying again is idempotent");
        assert_eq!(once[0].position, Point { x: 0.0, y: 0.0 });
        assert!(once[0].selected, "the selection change is carried");
    }

    /// A node payload with a `label` key.
    fn node_data(label: &str) -> JsonValue {
        crate::bridge::with_data_label(JsonValue::Null, label)
    }

    #[test]
    fn node_diffs_carry_data_and_flag_changes() {
        use crate::core::changes::NodeChange;

        let mut edited = NodeRender::new("a", 0.0, 0.0, "A");
        edited.data = node_data("A2");
        edited.hidden = true;
        edited.z_index = Some(3);

        let old = vec![NodeRender::new("a", 0.0, 0.0, "A")];
        let changes = node_changes_between(&old, &[edited]);

        let all = changes.to_changes();
        let data = all
            .iter()
            .find_map(|change| match change {
                NodeChange::Data { data, replace, .. } => Some((data, replace)),
                _ => None,
            })
            .expect("a data change must be emitted");

        assert_eq!(data.0, &node_data("A2"), "the new payload is carried");
        assert!(data.1, "the payload replaces, so a removed key disappears");

        let patch = all
            .iter()
            .find_map(|change| match change {
                NodeChange::Update { patch, .. } => Some(patch),
                _ => None,
            })
            .expect("a flag change must be emitted");

        assert_eq!(patch.hidden, PatchField::Set(true));
        assert_eq!(patch.z_index, PatchField::Set(3));
        assert_eq!(
            all.iter()
                .filter(|change| matches!(change, NodeChange::Data { .. }))
                .count(),
            1,
            "one payload change emits one data change",
        );
    }

    #[test]
    fn clearing_a_flag_carries_the_whole_node() {
        use crate::core::changes::NodeChange;

        let mut old_node = NodeRender::new("a", 0.0, 0.0, "A");
        old_node.selectable = Some(true);
        old_node.kind = Some("card".to_owned());

        let new_node = NodeRender::new("a", 0.0, 0.0, "A");

        let changes = node_changes_between(&[old_node.clone()], std::slice::from_ref(&new_node));
        let all = changes.to_changes();

        assert_eq!(all.len(), 1, "a clearing commit is one whole-item change");
        assert!(
            matches!(all[0], NodeChange::Replace { .. }),
            "a patch cannot clear a field, so the item replaces",
        );

        let core_old: Vec<Node<JsonValue>> = vec![Node::from(ControllerNode::from(old_node))];
        let applied = changes.apply_to(&core_old);

        assert_eq!(applied.len(), 1);
        assert_eq!(applied[0].selectable, None, "the flag is cleared");
        assert_eq!(applied[0].kind, None, "the kind is cleared");
    }

    #[test]
    fn clearing_an_edge_handle_carries_the_whole_edge() {
        use crate::core::changes::EdgeChange;

        let old_edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            source_handle: Some("out".to_owned()),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        let new_edge = EdgeRender {
            source_handle: None,
            ..old_edge.clone()
        };

        let changes = edge_changes_between(&[old_edge], &[new_edge]);

        assert!(
            matches!(
                changes.to_changes().as_slice(),
                [EdgeChange::Replace { .. }],
            ),
            "clearing a handle needs the whole edge",
        );
    }

    #[test]
    fn edge_diffs_carry_endpoint_and_label_changes() {
        use crate::core::changes::EdgeChange;

        let old_edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        let new_edge = EdgeRender {
            target: "c".to_owned(),
            label: Some("renamed".to_owned()),
            data: node_data("weight 2"),
            ..old_edge.clone()
        };

        let changes = edge_changes_between(&[old_edge], &[new_edge]);
        let all = changes.to_changes();

        let patch = all
            .iter()
            .find_map(|change| match change {
                EdgeChange::Update { patch, .. } => Some(patch),
                _ => None,
            })
            .expect("an endpoint change must be emitted");

        assert_eq!(patch.target.value().map(String::as_str), Some("c"));
        assert_eq!(patch.label.value().map(String::as_str), Some("renamed"));
        assert!(
            all.iter()
                .any(|change| matches!(change, EdgeChange::Data { replace: true, .. })),
            "the payload change replaces",
        );
    }

    #[test]
    fn a_parent_link_and_its_extent_round_trip_through_a_changeset() {
        let old = NodeRender::new("c", 10.0, 10.0, "C");
        let mut new = old.clone();
        new.parent_id = Some("p".to_owned());
        new.extent = Some(crate::core::elements::NodeExtent::Parent);
        new.expand_parent = true;
        new.origin = Some(crate::bridge::Point { x: 0.5, y: 0.5 });
        new.initial_width = Some(80.0);
        new.initial_height = Some(40.0);

        let changes = node_changes_between(std::slice::from_ref(&old), std::slice::from_ref(&new));
        let applied = changes.apply_to(&[Node::from(ControllerNode::from(old))]);

        assert_eq!(applied[0].parent_id.as_deref(), Some("p"));
        assert_eq!(
            applied[0].extent,
            Some(crate::core::elements::NodeExtent::Parent),
            "the applied patch carries the extent"
        );
        assert!(applied[0].expand_parent);
        assert_eq!(applied[0].origin, Some(Point { x: 0.5, y: 0.5 }));
        assert_eq!(applied[0].initial_width, Some(80.0));
        assert_eq!(applied[0].initial_height, Some(40.0));
    }

    #[test]
    fn explicit_width_and_height_changes_apply_to_the_core_node() {
        let mut old = NodeRender::new("a", 0.0, 0.0, "A");
        old.width = Some(100.0);
        old.height = Some(40.0);

        let mut new = old.clone();
        new.width = Some(200.0);
        new.height = Some(80.0);

        let changes = node_changes_between(std::slice::from_ref(&old), std::slice::from_ref(&new));
        let applied = changes.apply_to(&[Node::from(ControllerNode::from(old))]);

        assert_eq!(
            applied[0].width,
            Some(200.0),
            "the new explicit width applies"
        );
        assert_eq!(
            applied[0].height,
            Some(80.0),
            "the new explicit height applies"
        );
    }

    #[test]
    fn clearing_explicit_width_and_height_carries_the_whole_node() {
        use crate::core::changes::NodeChange;

        let mut old = NodeRender::new("a", 0.0, 0.0, "A");
        old.width = Some(200.0);
        old.height = Some(80.0);

        let new = NodeRender::new("a", 0.0, 0.0, "A");

        let changes = node_changes_between(std::slice::from_ref(&old), std::slice::from_ref(&new));
        let all = changes.to_changes();

        assert_eq!(all.len(), 1, "a clearing commit is one whole-item change");
        assert!(
            matches!(all[0], NodeChange::Replace { .. }),
            "clearing an explicit size needs the whole node",
        );

        let applied = changes.apply_to(&[Node::from(ControllerNode::from(old))]);

        assert_eq!(applied[0].width, None, "the explicit width is cleared");
        assert_eq!(applied[0].height, None, "the explicit height is cleared");
    }

    #[test]
    fn explicit_width_equal_to_initial_width_still_applies() {
        let mut old = NodeRender::new("a", 0.0, 0.0, "A");
        old.initial_width = Some(200.0);

        let mut new = old.clone();
        new.width = Some(200.0);

        let changes = node_changes_between(std::slice::from_ref(&old), std::slice::from_ref(&new));
        let applied = changes.apply_to(&[Node::from(ControllerNode::from(old))]);

        assert_eq!(
            applied[0].width,
            Some(200.0),
            "the explicit width applies even when the painted box is unchanged",
        );
        assert_eq!(applied[0].initial_width, Some(200.0));
    }

    #[test]
    fn an_edge_type_change_round_trips_through_a_changeset() {
        use crate::core::elements::Edge;

        let old = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        let mut new = old.clone();
        new.edge_type = Some("fancy".to_owned());

        let changes = edge_changes_between(std::slice::from_ref(&old), std::slice::from_ref(&new));
        let core_old: Vec<Edge<JsonValue>> = vec![Edge::from(ControllerEdge::from(old))];
        let applied = changes.apply_to(&core_old);

        assert_eq!(
            applied[0].edge_type.as_deref(),
            Some("fancy"),
            "the applied patch carries the edge type",
        );
    }

    #[test]
    fn duplicate_node_ids_resolve_to_the_first_old_node() {
        let first = NodeRender::new("a", 0.0, 0.0, "A");

        let mut second = NodeRender::new("a", 100.0, 0.0, "A");
        second.selected = true;
        second.hidden = true;

        let old = vec![first.clone(), second];
        let changes = node_changes_between(&old, &[first]);

        assert!(
            changes.to_changes().is_empty(),
            "the new node matches the first old node, so nothing changes",
        );
    }

    #[test]
    fn duplicate_edge_ids_resolve_to_the_first_old_edge() {
        let first = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        let second = EdgeRender {
            source: "x".to_owned(),
            target: "y".to_owned(),
            ..first.clone()
        };

        let old = vec![first.clone(), second];
        let changes = edge_changes_between(&old, &[first]);

        assert!(
            changes.to_changes().is_empty(),
            "the new edge matches the first old edge, so nothing changes",
        );
    }
}
