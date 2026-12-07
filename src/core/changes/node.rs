//! Node changes: queued variants, partial updates, and the batch queue.

use super::changeset::{Changeset, Structural};
use super::{DimensionAttribute, ElementChange};
use crate::core::edges::FlowPosition;
use crate::core::elements::{ElementData, Node, NodeExtent, Size};
use crate::core::viewport::Point;

/// One queued node change (reference `NodeChange` union).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum NodeChange<T> {
    /// Sets a node's selection flag.
    Select {
        /// Identifier of the node to change.
        id: String,

        /// New selection flag.
        selected: bool,
    },

    /// Sets a node's position and dragging flag.
    Position {
        /// Identifier of the node to change.
        id: String,

        /// New position in flow coordinates, when set.
        position: Option<Point>,

        /// New dragging flag, when set.
        dragging: Option<bool>,
    },

    /// Sets a node's measured size and optional explicit size fields.
    Dimensions {
        /// Identifier of the node to change.
        id: String,

        /// Measured size in flow coordinates, when set.
        dimensions: Option<Size>,

        /// Resizing flag from the source event; accepted but not stored.
        resizing: Option<bool>,

        /// Which explicit size fields to write from `dimensions`.
        set_attributes: Option<DimensionAttribute>,
    },

    /// Drops the node from the result.
    Remove {
        /// Identifier of the node to drop.
        id: String,
    },

    /// Appends a new node, unless its id already exists.
    Add {
        /// Identifier of the new node.
        id: String,

        /// Node to append.
        item: Node<T>,

        /// Requested insertion index; the apply core always appends.
        index: Option<usize>,
    },

    /// Replaces the accumulated node with the carried item.
    Replace {
        /// Identifier of the node to replace.
        id: String,

        /// Node that becomes the whole new value.
        item: Node<T>,
    },

    /// Applies the set fields of a partial node update.
    Update {
        /// Identifier of the node to change.
        id: String,

        /// Fields to write onto the node.
        patch: NodePatch<T>,
    },

    /// Replaces or merges the node's data payload.
    Data {
        /// Identifier of the node to change.
        id: String,

        /// Payload to write or merge in.
        data: T,

        /// Whether to replace the payload instead of merging it.
        replace: bool,
    },
}

/// Partial node update (reference `UpdateChange.item` partial).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NodePatch<T> {
    /// Position to write in flow coordinates, when set.
    pub position: Option<Point>,

    /// Dragging flag to write, when set.
    pub dragging: Option<bool>,

    /// Selection flag to write, when set.
    pub selected: Option<bool>,

    /// Explicit width to write, when set.
    pub width: Option<f64>,

    /// Explicit height to write, when set.
    pub height: Option<f64>,

    /// Measured size to write, when set.
    pub measured: Option<Size>,

    /// Payload to write, when set.
    pub data: Option<T>,

    /// Hidden flag to write, when set.
    pub hidden: Option<bool>,

    /// Connection gate to write, when set.
    pub connectable: Option<bool>,

    /// Selection gate to write, when set.
    pub selectable: Option<bool>,

    /// Delete gate to write, when set.
    pub deletable: Option<bool>,

    /// Focus gate to write, when set.
    pub focusable: Option<bool>,

    /// Resizing flag to write, when set.
    pub resizing: Option<bool>,

    /// Paint order to write, when set.
    pub z_index: Option<i32>,

    /// Fallback source handle side to write, when set.
    pub source_position: Option<FlowPosition>,

    /// Fallback target handle side to write, when set.
    pub target_position: Option<FlowPosition>,

    /// Accessible name to write, when set.
    pub aria_label: Option<String>,

    /// Accessible role override to write, when set.
    pub aria_role: Option<String>,

    /// Parent node id to write, when set.
    pub parent_id: Option<String>,

    /// Position extent to write, when set.
    pub extent: Option<NodeExtent>,

    /// Whether the node grows its parent, when set.
    pub expand_parent: Option<bool>,

    /// Position origin to write, when set.
    pub origin: Option<Point>,

    /// Pre-measurement width to write, when set.
    pub initial_width: Option<f64>,

    /// Pre-measurement height to write, when set.
    pub initial_height: Option<f64>,
}

/// Applies a flat slice of node changes, the way a changeset does.
#[must_use = "the new node list is returned; the input is unchanged"]
pub(crate) fn apply_node_changes<T: ElementData>(
    nodes: &[Node<T>],
    changes: &[NodeChange<T>],
) -> Vec<Node<T>> {
    let mut queue = Changeset::new();
    queue.add_all(changes.iter().cloned());

    queue.apply_to(nodes)
}

/// A queue of node changes applied as one batch (reference `NodeChangeset`).
#[derive(Debug, Clone, PartialEq)]
pub struct NodeChangeset<T> {
    queue: Changeset<NodeChange<T>>,
}

impl<T: ElementData> NodeChangeset<T> {
    /// Creates an empty node changeset.
    #[must_use]
    pub fn new() -> Self {
        Self {
            queue: Changeset::new(),
        }
    }

    /// Queues one node change and returns the id that names it.
    pub fn add(&mut self, change: NodeChange<T>) -> u64 {
        self.queue.add(change)
    }

    /// Queues every change in an iterator.
    pub fn add_all(&mut self, changes: impl IntoIterator<Item = NodeChange<T>>) {
        self.queue.add_all(changes);
    }

    /// Removes the node change queued under `change_id`.
    ///
    /// Returns whether a change was removed; a stale id removes nothing.
    pub fn remove(&mut self, change_id: u64) -> bool {
        self.queue.remove(change_id)
    }

    /// The id the next queued node change receives.
    #[must_use]
    pub fn change_id(&self) -> u64 {
        self.queue.change_id()
    }

    /// Returns the queued non-add changes for `id`.
    #[must_use]
    pub fn get_for_node(&self, id: &str) -> &[NodeChange<T>] {
        self.queue.get_for(id)
    }

    /// Removes all queued changes for `id`, including a pending add.
    pub fn remove_for_node(&mut self, id: &str) {
        self.queue.remove_for(id);
    }

    /// Returns the items of pending adds in the order they were queued.
    #[must_use]
    pub fn new_nodes(&self) -> Vec<&Node<T>> {
        self.queue.new_elements()
    }

    /// Removes every queued change.
    pub fn clear(&mut self) {
        self.queue.clear();
    }

    /// Reports whether no changes are queued.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Iterates over pending adds first, then queued per-id changes.
    pub fn iter(&self) -> impl Iterator<Item = &NodeChange<T>> {
        self.queue.iter()
    }

    /// Clones all queued changes into a vector.
    #[must_use]
    pub fn to_changes(&self) -> Vec<NodeChange<T>> {
        self.queue.to_changes()
    }

    /// Applies the batch to `nodes`, returning a new list.
    #[must_use = "the new node list is returned; the input is unchanged"]
    pub fn apply_to(&self, nodes: &[Node<T>]) -> Vec<Node<T>> {
        self.queue.apply_to(nodes)
    }

    /// Queues a position change for `id` and returns its change id.
    pub fn position_change(&mut self, id: impl Into<String>, position: Point) -> u64 {
        self.add(NodeChange::Position {
            id: id.into(),
            position: Some(position),
            dragging: None,
        })
    }

    /// Queues a measured-size change for `id` and returns its change id.
    pub fn dimension_change(&mut self, id: impl Into<String>, dimensions: Size) -> u64 {
        self.add(NodeChange::Dimensions {
            id: id.into(),
            dimensions: Some(dimensions),
            resizing: None,
            set_attributes: None,
        })
    }

    /// Queues a selection change for `id` and returns its change id.
    pub fn selection_change(&mut self, id: impl Into<String>, selected: bool) -> u64 {
        self.add(NodeChange::Select {
            id: id.into(),
            selected,
        })
    }

    /// Queues a remove change for `id` and returns its change id.
    pub fn remove_change(&mut self, id: impl Into<String>) -> u64 {
        self.add(NodeChange::Remove { id: id.into() })
    }

    /// Queues an add for `item` and returns its change id.
    pub fn add_change(&mut self, item: Node<T>) -> u64 {
        let id = item.id.clone();
        self.add(NodeChange::Add {
            id,
            item,
            index: None,
        })
    }

    /// Queues a replace for `item` and returns its change id.
    ///
    /// The item carries no measured size: applying a replace resets
    /// `measured` to `None`, the way `add_change` does for a new item.
    pub fn replace_change(&mut self, item: Node<T>) -> u64 {
        let id = item.id.clone();
        self.add(NodeChange::Replace { id, item })
    }

    /// Queues a partial update for `id` and returns its change id.
    pub fn update_change(&mut self, id: impl Into<String>, patch: NodePatch<T>) -> u64 {
        self.add(NodeChange::Update {
            id: id.into(),
            patch,
        })
    }

    /// Queues a data merge for `id` and returns its change id.
    pub fn data_change(&mut self, id: impl Into<String>, data: T) -> u64 {
        self.add(NodeChange::Data {
            id: id.into(),
            data,
            replace: false,
        })
    }

    /// Queues a data replacement for `id` and returns its change id.
    pub fn data_change_replace(&mut self, id: impl Into<String>, data: T) -> u64 {
        self.add(NodeChange::Data {
            id: id.into(),
            data,
            replace: true,
        })
    }
}

impl<T: ElementData> Default for NodeChangeset<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: ElementData> ElementChange for NodeChange<T> {
    type Element = Node<T>;

    fn element_id(&self) -> &str {
        match self {
            Self::Select { id, .. }
            | Self::Position { id, .. }
            | Self::Dimensions { id, .. }
            | Self::Remove { id }
            | Self::Add { id, .. }
            | Self::Replace { id, .. }
            | Self::Update { id, .. }
            | Self::Data { id, .. } => id,
        }
    }

    fn element_of_id(element: &Self::Element) -> &str {
        &element.id
    }

    fn added_item(&self) -> Option<&Self::Element> {
        match self {
            Self::Add { item, .. } => Some(item),
            _ => None,
        }
    }

    fn structural(&self) -> Structural<Self::Element> {
        match self {
            Self::Remove { .. } => Structural::Remove,
            Self::Replace { item, .. } => Structural::Replace(item.clone()),
            _ => Structural::Merge,
        }
    }

    fn add_index(&self) -> Option<usize> {
        match self {
            Self::Add { index, .. } => *index,
            _ => None,
        }
    }

    #[expect(clippy::too_many_lines, reason = "one write per patch field")]
    fn merge_into(&self, element: &mut Self::Element) {
        match self {
            Self::Select { selected, .. } => element.selected = *selected,

            Self::Position {
                position, dragging, ..
            } => {
                if let Some(position) = position {
                    element.position = *position;
                }

                if let Some(dragging) = dragging {
                    element.dragging = *dragging;
                }
            }

            Self::Dimensions {
                id: _,
                dimensions,
                resizing,
                set_attributes,
            } => {
                if let Some(resizing) = resizing {
                    element.resizing = *resizing;
                }

                if let Some(dimensions) = dimensions {
                    element.measured = Some(*dimensions);

                    match set_attributes {
                        Some(DimensionAttribute::Width) => {
                            element.width = Some(dimensions.width);
                        }
                        Some(DimensionAttribute::Height) => {
                            element.height = Some(dimensions.height);
                        }
                        Some(DimensionAttribute::Both) => {
                            element.width = Some(dimensions.width);
                            element.height = Some(dimensions.height);
                        }
                        None => {}
                    }
                }
            }

            Self::Update { patch, .. } => {
                if let Some(position) = patch.position {
                    element.position = position;
                }

                if let Some(dragging) = patch.dragging {
                    element.dragging = dragging;
                }

                if let Some(selected) = patch.selected {
                    element.selected = selected;
                }

                if let Some(width) = patch.width {
                    element.width = Some(width);
                }

                if let Some(height) = patch.height {
                    element.height = Some(height);
                }

                if let Some(measured) = patch.measured {
                    element.measured = Some(measured);
                }

                if let Some(data) = &patch.data {
                    element.data = data.clone();
                }

                if let Some(hidden) = patch.hidden {
                    element.hidden = hidden;
                }

                if let Some(connectable) = patch.connectable {
                    element.connectable = Some(connectable);
                }

                if let Some(selectable) = patch.selectable {
                    element.selectable = Some(selectable);
                }

                if let Some(deletable) = patch.deletable {
                    element.deletable = Some(deletable);
                }

                if let Some(focusable) = patch.focusable {
                    element.focusable = Some(focusable);
                }

                if let Some(resizing) = patch.resizing {
                    element.resizing = resizing;
                }

                if let Some(z_index) = patch.z_index {
                    element.z_index = Some(z_index);
                }

                if let Some(source_position) = patch.source_position {
                    element.source_position = Some(source_position);
                }

                if let Some(target_position) = patch.target_position {
                    element.target_position = Some(target_position);
                }

                if let Some(aria_role) = &patch.aria_role {
                    element.aria_role = Some(aria_role.clone());
                }

                if let Some(aria_label) = &patch.aria_label {
                    element.aria_label = Some(aria_label.clone());
                }

                if let Some(parent_id) = &patch.parent_id {
                    element.parent_id = Some(parent_id.clone());
                }

                if let Some(extent) = patch.extent {
                    element.extent = Some(extent);
                }

                if let Some(expand_parent) = patch.expand_parent {
                    element.expand_parent = expand_parent;
                }

                if let Some(origin) = patch.origin {
                    element.origin = Some(origin);
                }

                if let Some(initial_width) = patch.initial_width {
                    element.initial_width = Some(initial_width);
                }

                if let Some(initial_height) = patch.initial_height {
                    element.initial_height = Some(initial_height);
                }
            }

            Self::Data { data, replace, .. } => {
                if *replace {
                    element.data = data.clone();
                } else {
                    element.data = element.data.merge(data);
                }
            }

            Self::Remove { .. } | Self::Add { .. } | Self::Replace { .. } => {}
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::core::changes::edge::{EdgeChange, EdgeChangeset, EdgePatch, apply_edge_changes};
    use crate::core::elements::Edge;

    #[derive(Clone, Debug, PartialEq, Default)]
    pub(crate) struct Payload {
        pub(crate) label: String,
        pub(crate) value: Option<u32>,
    }

    impl ElementData for Payload {
        fn merge(&self, patch: &Self) -> Self {
            Self {
                label: if patch.label.is_empty() {
                    self.label.clone()
                } else {
                    patch.label.clone()
                },
                value: patch.value.or(self.value),
            }
        }
    }

    pub(crate) fn node(id: &str, x: f64, y: f64) -> Node<Payload> {
        Node {
            id: id.into(),
            position: Point { x, y },
            data: Payload {
                label: id.into(),
                value: None,
            },
            ..Default::default()
        }
    }

    pub(crate) fn edge(id: &str, source: &str, target: &str) -> Edge<Payload> {
        Edge {
            id: id.into(),
            source: source.into(),
            target: target.into(),
            data: Payload {
                label: id.into(),
                value: None,
            },
            ..Default::default()
        }
    }

    pub(crate) fn apply_nodes_both(
        nodes: &[Node<Payload>],
        changes: &[NodeChange<Payload>],
    ) -> (Vec<Node<Payload>>, Vec<Node<Payload>>) {
        let mut changeset = NodeChangeset::<Payload>::new();
        changeset.add_all(changes.iter().cloned());

        (
            changeset.apply_to(nodes),
            apply_node_changes(nodes, changes),
        )
    }

    pub(crate) fn apply_edges_both(
        edges: &[Edge<Payload>],
        changes: &[EdgeChange<Payload>],
    ) -> (Vec<Edge<Payload>>, Vec<Edge<Payload>>) {
        let mut changeset = EdgeChangeset::<Payload>::new();
        changeset.add_all(changes.iter().cloned());

        (
            changeset.apply_to(edges),
            apply_edge_changes(edges, changes),
        )
    }

    #[test]
    fn apply_applies_each_change_kind() {
        let nodes = vec![
            node("a", 0.0, 0.0),
            node("b", 1.0, 1.0),
            node("c", 2.0, 2.0),
            node("d", 3.0, 3.0),
        ];
        let changes = vec![
            NodeChange::Select {
                id: "a".into(),
                selected: true,
            },
            NodeChange::Position {
                id: "b".into(),
                position: Some(Point { x: 9.0, y: 8.0 }),
                dragging: Some(true),
            },
            NodeChange::Remove { id: "c".into() },
        ];
        let expected = vec![
            Node {
                selected: true,
                ..node("a", 0.0, 0.0)
            },
            Node {
                position: Point { x: 9.0, y: 8.0 },
                dragging: true,
                ..node("b", 1.0, 1.0)
            },
            node("d", 3.0, 3.0),
        ];

        let (via_changeset, via_legacy) = apply_nodes_both(&nodes, &changes);

        assert_eq!(
            via_changeset, expected,
            "changeset result: {via_changeset:?}"
        );
        assert_eq!(via_legacy, expected, "legacy result: {via_legacy:?}");
    }

    #[test]
    fn add_appends_and_existing_ids_are_suppressed() {
        let nodes = vec![node("a", 0.0, 0.0)];
        let changes = vec![
            NodeChange::Add {
                id: "new".into(),
                item: node("new", 50.0, 50.0),
                index: None,
            },
            NodeChange::Add {
                id: "a".into(),
                item: node("a", 99.0, 99.0),
                index: None,
            },
            NodeChange::Add {
                id: "new2".into(),
                item: node("new2", 60.0, 60.0),
                index: None,
            },
            NodeChange::Select {
                id: "new2".into(),
                selected: true,
            },
        ];
        let expected = vec![
            node("a", 0.0, 0.0),
            node("new", 50.0, 50.0),
            Node {
                selected: true,
                ..node("new2", 60.0, 60.0)
            },
        ];

        let (via_changeset, via_legacy) = apply_nodes_both(&nodes, &changes);

        assert_eq!(
            via_changeset, expected,
            "changeset result: {via_changeset:?}"
        );
        assert_eq!(via_legacy, expected, "legacy result: {via_legacy:?}");
    }

    #[test]
    fn remove_wins_over_add() {
        let changes = vec![
            NodeChange::Add {
                id: "ghost".into(),
                item: node("ghost", 5.0, 5.0),
                index: None,
            },
            NodeChange::Remove { id: "ghost".into() },
        ];
        let expected: Vec<Node<Payload>> = Vec::new();

        let (via_changeset, via_legacy) = apply_nodes_both(&[], &changes);

        assert_eq!(
            via_changeset, expected,
            "changeset result: {via_changeset:?}"
        );
        assert_eq!(via_legacy, expected, "legacy result: {via_legacy:?}");
    }

    #[test]
    fn replace_update_and_data_changes() {
        let nodes = vec![
            node("a", 0.0, 0.0),
            node("b", 0.0, 0.0),
            node("d", 0.0, 0.0),
            node("e", 0.0, 0.0),
        ];
        let changes = vec![
            NodeChange::Select {
                id: "a".into(),
                selected: false,
            },
            NodeChange::Replace {
                id: "a".into(),
                item: Node {
                    selected: true,
                    data: Payload {
                        label: "r1".into(),
                        value: None,
                    },
                    ..node("a", 10.0, 10.0)
                },
            },
            NodeChange::Update {
                id: "b".into(),
                patch: NodePatch {
                    position: Some(Point { x: 42.0, y: 0.0 }),
                    dragging: Some(true),
                    ..Default::default()
                },
            },
            NodeChange::Data {
                id: "d".into(),
                data: Payload {
                    label: String::new(),
                    value: Some(2),
                },
                replace: false,
            },
            NodeChange::Data {
                id: "e".into(),
                data: Payload {
                    label: "only".into(),
                    value: None,
                },
                replace: true,
            },
        ];
        let expected = vec![
            Node {
                position: Point { x: 10.0, y: 10.0 },
                data: Payload {
                    label: "r1".into(),
                    value: None,
                },
                selected: true,
                ..node("a", 10.0, 10.0)
            },
            Node {
                position: Point { x: 42.0, y: 0.0 },
                dragging: true,
                ..node("b", 0.0, 0.0)
            },
            Node {
                data: Payload {
                    label: "d".into(),
                    value: Some(2),
                },
                ..node("d", 0.0, 0.0)
            },
            Node {
                data: Payload {
                    label: "only".into(),
                    value: None,
                },
                ..node("e", 0.0, 0.0)
            },
        ];

        let (via_changeset, via_legacy) = apply_nodes_both(&nodes, &changes);

        assert_eq!(
            via_changeset, expected,
            "changeset result: {via_changeset:?}"
        );
        assert_eq!(via_legacy, expected, "legacy result: {via_legacy:?}");
    }

    #[test]
    fn dimensions_set_attributes_variants() {
        let nodes = vec![node("a", 0.0, 0.0), node("b", 0.0, 0.0)];
        let changes = vec![
            NodeChange::Dimensions {
                id: "a".into(),
                dimensions: Some(Size {
                    width: 3.0,
                    height: 4.0,
                }),
                resizing: None,
                set_attributes: Some(DimensionAttribute::Both),
            },
            NodeChange::Dimensions {
                id: "b".into(),
                dimensions: None,
                resizing: None,
                set_attributes: Some(DimensionAttribute::Height),
            },
        ];
        let expected = vec![
            Node {
                measured: Some(Size {
                    width: 3.0,
                    height: 4.0,
                }),
                width: Some(3.0),
                height: Some(4.0),
                ..node("a", 0.0, 0.0)
            },
            node("b", 0.0, 0.0),
        ];

        let (via_changeset, via_legacy) = apply_nodes_both(&nodes, &changes);

        assert_eq!(
            via_changeset, expected,
            "changeset result: {via_changeset:?}"
        );
        assert_eq!(via_legacy, expected, "legacy result: {via_legacy:?}");
    }

    #[test]
    fn dimensions_change_stores_the_resizing_flag() {
        let nodes = vec![node("a", 0.0, 0.0)];
        let mut starting = NodeChangeset::<Payload>::new();
        starting.add(NodeChange::Dimensions {
            id: "a".into(),
            dimensions: Some(Size {
                width: 30.0,
                height: 40.0,
            }),
            resizing: Some(true),
            set_attributes: None,
        });
        assert!(
            starting.apply_to(&nodes)[0].resizing,
            "a dimensions change stores `resizing: true`",
        );

        let mut ending = NodeChangeset::<Payload>::new();
        ending.add(NodeChange::Dimensions {
            id: "a".into(),
            dimensions: None,
            resizing: Some(false),
            set_attributes: None,
        });
        assert!(
            !ending.apply_to(&starting.apply_to(&nodes))[0].resizing,
            "a later dimensions change clears the flag",
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one test pins every factory's variant for both change kinds"
    )]
    fn change_factories_build_the_same_variants() {
        let mut nodes = NodeChangeset::<Payload>::new();
        let at = Point { x: 3.0, y: 4.0 };
        let size = Size {
            width: 10.0,
            height: 20.0,
        };

        let ids = [
            nodes.position_change("a", at),
            nodes.dimension_change("a", size),
            nodes.selection_change("a", true),
            nodes.remove_change("b"),
            nodes.add_change(node("c", 0.0, 0.0)),
            nodes.replace_change(node("d", 0.0, 0.0)),
            nodes.update_change("e", NodePatch::default()),
            nodes.data_change("f", Payload::default()),
            nodes.data_change_replace("g", Payload::default()),
        ];

        assert_eq!(ids, [0, 1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(
            nodes.to_changes(),
            vec![
                NodeChange::Add {
                    id: "c".into(),
                    item: node("c", 0.0, 0.0),
                    index: None,
                },
                NodeChange::Position {
                    id: "a".into(),
                    position: Some(at),
                    dragging: None,
                },
                NodeChange::Dimensions {
                    id: "a".into(),
                    dimensions: Some(size),
                    resizing: None,
                    set_attributes: None,
                },
                NodeChange::Select {
                    id: "a".into(),
                    selected: true,
                },
                NodeChange::Remove { id: "b".into() },
                NodeChange::Replace {
                    id: "d".into(),
                    item: node("d", 0.0, 0.0),
                },
                NodeChange::Update {
                    id: "e".into(),
                    patch: NodePatch::default(),
                },
                NodeChange::Data {
                    id: "f".into(),
                    data: Payload::default(),
                    replace: false,
                },
                NodeChange::Data {
                    id: "g".into(),
                    data: Payload::default(),
                    replace: true,
                },
            ],
            "the factories must queue the variant each one names",
        );

        let mut edges = EdgeChangeset::<Payload>::new();
        edges.selection_change("a", true);
        edges.remove_change("b");
        edges.add_change(edge("c", "s", "t"));
        edges.replace_change(edge("d", "s", "t"));
        edges.update_change("e", EdgePatch::default());
        edges.data_change("f", Payload::default());
        edges.data_change_replace("g", Payload::default());

        assert_eq!(
            edges.to_changes(),
            vec![
                EdgeChange::Add {
                    id: "c".into(),
                    item: edge("c", "s", "t"),
                    index: None,
                },
                EdgeChange::Select {
                    id: "a".into(),
                    selected: true,
                },
                EdgeChange::Remove { id: "b".into() },
                EdgeChange::Replace {
                    id: "d".into(),
                    item: edge("d", "s", "t"),
                },
                EdgeChange::Update {
                    id: "e".into(),
                    patch: EdgePatch::default(),
                },
                EdgeChange::Data {
                    id: "f".into(),
                    data: Payload::default(),
                    replace: false,
                },
                EdgeChange::Data {
                    id: "g".into(),
                    data: Payload::default(),
                    replace: true,
                },
            ],
            "the edge factories must queue the variant each one names",
        );
    }
}
