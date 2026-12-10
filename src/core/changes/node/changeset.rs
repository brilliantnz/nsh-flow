//! The queued node-change batch applied as one commit.
//!
//! A [`NodeChangeset`] groups [`NodeChange`](super::NodeChange) values by
//! element id and applies them in queue order, returning a new list and
//! leaving the input untouched.

use super::super::changeset::Changeset;
use super::{NodeChange, NodePatch};
use crate::core::elements::{ElementData, Node, Size};
use crate::core::viewport::Point;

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

    /// Applies the batch to owned `nodes`, returning a new list.
    ///
    /// The same result as [`Self::apply_to`], but unchanged nodes are moved
    /// instead of cloned.
    ///
    /// # Panics
    ///
    /// A change that panics (a custom payload merge, say) unwinds with the
    /// consumed nodes dropped.
    #[must_use = "the new node list is returned; the input is consumed"]
    pub fn apply_to_owned(&self, nodes: Vec<Node<T>>) -> Vec<Node<T>> {
        self.queue.apply_to_owned(nodes)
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

#[cfg(test)]
mod tests {
    use super::super::NodePatch;
    use super::super::tests::{Payload, apply_nodes_both, edge, node};
    use super::*;
    use crate::core::changes::DimensionAttribute;
    use crate::core::changes::edge::{EdgeChange, EdgeChangeset, EdgePatch};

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
                    position: Point { x: 42.0, y: 0.0 }.into(),
                    dragging: true.into(),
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
        let started = starting.apply_to(&nodes);
        assert!(
            started[0].resizing,
            "a dimensions change stores `resizing: true`",
        );
        assert_eq!(
            starting.apply_to_owned(nodes),
            started,
            "the owned apply stores the same resizing flag",
        );

        let mut ending = NodeChangeset::<Payload>::new();
        ending.add(NodeChange::Dimensions {
            id: "a".into(),
            dimensions: None,
            resizing: Some(false),
            set_attributes: None,
        });
        let ended = ending.apply_to(&started);
        assert!(
            !ended[0].resizing,
            "a later dimensions change clears the flag",
        );
        assert_eq!(
            ending.apply_to_owned(started),
            ended,
            "the owned apply clears the flag too",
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
