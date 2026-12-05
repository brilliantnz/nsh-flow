//! Batched changes for nodes and edges, plus legacy flat-slice helpers.
//!
//! A changeset keeps changes grouped by element id. Applying one produces a
//! new element list and leaves the input list untouched.

use std::collections::{BTreeMap, BTreeSet};

use crate::core::elements::{FlowData, FlowEdge, FlowNode, FlowSize};
use crate::core::viewport::FlowPoint;

/// What a dimensions change writes back onto the node's own size fields.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimensionAttribute {
    /// Write only the explicit width.
    Width,

    /// Write only the explicit height.
    Height,

    /// Write both the explicit width and height.
    Both,
}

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
        position: Option<FlowPoint>,

        /// New dragging flag, when set.
        dragging: Option<bool>,
    },

    /// Sets a node's measured size and optional explicit size fields.
    Dimensions {
        /// Identifier of the node to change.
        id: String,

        /// Measured size in flow coordinates, when set.
        dimensions: Option<FlowSize>,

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
        item: FlowNode<T>,

        /// Requested insertion index; the apply core always appends.
        index: Option<usize>,
    },

    /// Replaces the accumulated node with the carried item.
    Replace {
        /// Identifier of the node to replace.
        id: String,

        /// Node that becomes the whole new value.
        item: FlowNode<T>,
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

/// One queued edge change (reference `EdgeChange` union).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum EdgeChange<T> {
    /// Sets an edge's selection flag.
    Select {
        /// Identifier of the edge to change.
        id: String,

        /// New selection flag.
        selected: bool,
    },

    /// Drops the edge from the result.
    Remove {
        /// Identifier of the edge to drop.
        id: String,
    },

    /// Appends a new edge, unless its id already exists.
    Add {
        /// Identifier of the new edge.
        id: String,

        /// Edge to append.
        item: FlowEdge<T>,

        /// Requested insertion index; the apply core always appends.
        index: Option<usize>,
    },

    /// Replaces the accumulated edge with the carried item.
    Replace {
        /// Identifier of the edge to replace.
        id: String,

        /// Edge that becomes the whole new value.
        item: FlowEdge<T>,
    },

    /// Applies the set fields of a partial edge update.
    Update {
        /// Identifier of the edge to change.
        id: String,

        /// Fields to write onto the edge.
        patch: EdgePatch<T>,
    },

    /// Replaces or merges the edge's data payload.
    Data {
        /// Identifier of the edge to change.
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
    pub position: Option<FlowPoint>,

    /// Dragging flag to write, when set.
    pub dragging: Option<bool>,

    /// Selection flag to write, when set.
    pub selected: Option<bool>,

    /// Explicit width to write, when set.
    pub width: Option<f64>,

    /// Explicit height to write, when set.
    pub height: Option<f64>,

    /// Measured size to write, when set.
    pub measured: Option<FlowSize>,

    /// Payload to write, when set.
    pub data: Option<T>,
}

/// Partial edge update (reference `UpdateChange.item` partial).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EdgePatch<T> {
    /// Source node id to write, when set.
    pub source: Option<String>,

    /// Target node id to write, when set.
    pub target: Option<String>,

    /// Source handle id to write, when set; clearing a handle needs `Replace`.
    pub source_handle: Option<String>,

    /// Target handle id to write, when set; clearing a handle needs `Replace`.
    pub target_handle: Option<String>,

    /// Selection flag to write, when set.
    pub selected: Option<bool>,

    /// Payload to write, when set.
    pub data: Option<T>,
}

/// Applies a flat slice of node changes (legacy form).
#[must_use = "the new node list is returned; the input is unchanged"]
pub fn apply_node_changes<T: FlowData>(
    nodes: &[FlowNode<T>],
    changes: &[NodeChange<T>],
) -> Vec<FlowNode<T>> {
    let mut queue = ChangeQueue::new();
    queue.add_all(changes.iter().cloned());

    queue.apply_to(nodes)
}

/// Applies a flat slice of edge changes (legacy form).
#[must_use = "the new edge list is returned; the input is unchanged"]
pub fn apply_edge_changes<T: FlowData>(
    edges: &[FlowEdge<T>],
    changes: &[EdgeChange<T>],
) -> Vec<FlowEdge<T>> {
    let mut queue = ChangeQueue::new();
    queue.add_all(changes.iter().cloned());

    queue.apply_to(edges)
}

/// A queue of node changes applied as one batch (reference `NodeChangeset`).
#[derive(Debug)]
pub struct NodeChangeset<T> {
    queue: ChangeQueue<NodeChange<T>>,
}

impl<T: FlowData> NodeChangeset<T> {
    /// Creates an empty node changeset.
    #[must_use]
    pub fn new() -> Self {
        Self {
            queue: ChangeQueue::new(),
        }
    }

    /// Queues one node change.
    pub fn add(&mut self, change: NodeChange<T>) {
        self.queue.add(change);
    }

    /// Queues every change in an iterator.
    pub fn add_all(&mut self, changes: impl IntoIterator<Item = NodeChange<T>>) {
        self.queue.add_all(changes);
    }

    /// Removes a queued change equal to `change`.
    ///
    /// `T` must implement `PartialEq` so queued changes can be compared.
    pub fn remove(&mut self, change: &NodeChange<T>)
    where
        T: PartialEq,
    {
        self.queue.remove(change);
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

    /// Returns the items of pending adds in id order.
    #[must_use]
    pub fn new_nodes(&self) -> Vec<&FlowNode<T>> {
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
    pub fn apply_to(&self, nodes: &[FlowNode<T>]) -> Vec<FlowNode<T>> {
        self.queue.apply_to(nodes)
    }
}

impl<T: FlowData> Default for NodeChangeset<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// A queue of edge changes applied as one batch (reference `EdgeChangeset`).
#[derive(Debug)]
pub struct EdgeChangeset<T> {
    queue: ChangeQueue<EdgeChange<T>>,
}

impl<T: FlowData> EdgeChangeset<T> {
    /// Creates an empty edge changeset.
    #[must_use]
    pub fn new() -> Self {
        Self {
            queue: ChangeQueue::new(),
        }
    }

    /// Queues one edge change.
    pub fn add(&mut self, change: EdgeChange<T>) {
        self.queue.add(change);
    }

    /// Queues every change in an iterator.
    pub fn add_all(&mut self, changes: impl IntoIterator<Item = EdgeChange<T>>) {
        self.queue.add_all(changes);
    }

    /// Removes a queued change equal to `change`.
    ///
    /// `T` must implement `PartialEq` so queued changes can be compared.
    pub fn remove(&mut self, change: &EdgeChange<T>)
    where
        T: PartialEq,
    {
        self.queue.remove(change);
    }

    /// Returns the queued non-add changes for `id`.
    #[must_use]
    pub fn get_for_edge(&self, id: &str) -> &[EdgeChange<T>] {
        self.queue.get_for(id)
    }

    /// Removes all queued changes for `id`, including a pending add.
    pub fn remove_for_edge(&mut self, id: &str) {
        self.queue.remove_for(id);
    }

    /// Returns the items of pending adds in id order.
    #[must_use]
    pub fn new_edges(&self) -> Vec<&FlowEdge<T>> {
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
    pub fn iter(&self) -> impl Iterator<Item = &EdgeChange<T>> {
        self.queue.iter()
    }

    /// Clones all queued changes into a vector.
    #[must_use]
    pub fn to_changes(&self) -> Vec<EdgeChange<T>> {
        self.queue.to_changes()
    }

    /// Applies the batch to `edges`, returning a new list.
    #[must_use = "the new edge list is returned; the input is unchanged"]
    pub fn apply_to(&self, edges: &[FlowEdge<T>]) -> Vec<FlowEdge<T>> {
        self.queue.apply_to(edges)
    }
}

impl<T: FlowData> Default for EdgeChangeset<T> {
    fn default() -> Self {
        Self::new()
    }
}

enum Structural<E> {
    Remove,
    Replace(E),
    Merge,
}

trait ElementChange: Clone {
    type Element: Clone;

    fn element_id(&self) -> &str;

    fn element_of_id(element: &Self::Element) -> &str;

    fn added_item(&self) -> Option<&Self::Element>;

    fn structural(&self) -> Structural<Self::Element>;

    fn merge_into(&self, element: &mut Self::Element);
}

#[derive(Debug)]
struct ChangeQueue<C> {
    change_map: BTreeMap<String, Vec<C>>,
    add_changes: BTreeMap<String, C>,
}

impl<C: ElementChange> ChangeQueue<C> {
    fn new() -> Self {
        Self {
            change_map: BTreeMap::new(),
            add_changes: BTreeMap::new(),
        }
    }

    fn add(&mut self, change: C) {
        if change.added_item().is_some() {
            self.add_changes
                .insert(change.element_id().to_owned(), change);
            return;
        }

        self.change_map
            .entry(change.element_id().to_owned())
            .or_default()
            .push(change);
    }

    fn add_all(&mut self, changes: impl IntoIterator<Item = C>) {
        for change in changes {
            self.add(change);
        }
    }

    fn get_for(&self, id: &str) -> &[C] {
        self.change_map.get(id).map_or(&[], Vec::as_slice)
    }

    fn new_elements(&self) -> Vec<&C::Element> {
        self.add_changes
            .values()
            .filter_map(|change| change.added_item())
            .collect()
    }

    fn clear(&mut self) {
        self.change_map.clear();
        self.add_changes.clear();
    }

    fn is_empty(&self) -> bool {
        self.change_map.is_empty() && self.add_changes.is_empty()
    }

    fn remove_for(&mut self, id: &str) {
        self.change_map.remove(id);
        self.add_changes.remove(id);
    }

    fn iter(&self) -> impl Iterator<Item = &C> {
        self.add_changes
            .values()
            .chain(self.change_map.values().flatten())
    }

    fn to_changes(&self) -> Vec<C> {
        self.iter().cloned().collect()
    }

    fn apply_to(&self, elements: &[C::Element]) -> Vec<C::Element> {
        let mut pending_adds: BTreeSet<&str> = self
            .add_changes
            .values()
            .filter_map(|change| change.added_item())
            .map(C::element_of_id)
            .collect();

        let mut result = Vec::with_capacity(elements.len() + pending_adds.len());

        for (is_previous, element) in elements.iter().map(|element| (true, element)).chain(
            self.add_changes
                .values()
                .filter_map(|change| change.added_item())
                .map(|element| (false, element)),
        ) {
            let id = C::element_of_id(element);

            if !is_previous && !pending_adds.contains(id) {
                continue;
            }

            let Some(changes) = self.change_map.get(id) else {
                result.push(element.clone());
                pending_adds.remove(id);
                continue;
            };

            let mut updated = element.clone();
            let mut removed = false;

            for change in changes {
                match change.structural() {
                    Structural::Remove => {
                        pending_adds.remove(id);
                        removed = true;
                        break;
                    }
                    Structural::Replace(item) => updated = item,
                    Structural::Merge => change.merge_into(&mut updated),
                }
            }

            if removed {
                continue;
            }

            result.push(updated);
            pending_adds.remove(id);
        }

        result
    }
}

impl<C: ElementChange + PartialEq> ChangeQueue<C> {
    fn remove(&mut self, change: &C) {
        let id = change.element_id();

        if let Some(changes) = self.change_map.get_mut(id) {
            if let Some(position) = changes.iter().position(|queued| queued == change) {
                changes.remove(position);
            }

            if changes.is_empty() {
                self.change_map.remove(id);
            }
        }

        if let Some(queued) = self.add_changes.get(id)
            && queued == change
        {
            self.add_changes.remove(id);
        }
    }
}

impl<T: FlowData> ElementChange for NodeChange<T> {
    type Element = FlowNode<T>;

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
                dimensions,
                set_attributes,
                ..
            } => {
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

impl<T: FlowData> ElementChange for EdgeChange<T> {
    type Element = FlowEdge<T>;

    fn element_id(&self) -> &str {
        match self {
            Self::Select { id, .. }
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

    fn merge_into(&self, element: &mut Self::Element) {
        match self {
            Self::Select { selected, .. } => element.selected = *selected,

            Self::Update { patch, .. } => {
                if let Some(source) = &patch.source {
                    element.source.clone_from(source);
                }

                if let Some(target) = &patch.target {
                    element.target.clone_from(target);
                }

                if let Some(source_handle) = &patch.source_handle {
                    element.source_handle = Some(source_handle.clone());
                }

                if let Some(target_handle) = &patch.target_handle {
                    element.target_handle = Some(target_handle.clone());
                }

                if let Some(selected) = patch.selected {
                    element.selected = selected;
                }

                if let Some(data) = &patch.data {
                    element.data = data.clone();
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
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Default)]
    struct Payload {
        label: String,
        value: Option<u32>,
    }

    impl FlowData for Payload {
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

    fn node(id: &str, x: f64, y: f64) -> FlowNode<Payload> {
        FlowNode {
            id: id.into(),
            position: FlowPoint { x, y },
            data: Payload {
                label: id.into(),
                value: None,
            },
            ..Default::default()
        }
    }

    fn edge(id: &str, source: &str, target: &str) -> FlowEdge<Payload> {
        FlowEdge {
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

    fn apply_nodes_both(
        nodes: &[FlowNode<Payload>],
        changes: &[NodeChange<Payload>],
    ) -> (Vec<FlowNode<Payload>>, Vec<FlowNode<Payload>>) {
        let mut changeset = NodeChangeset::new();
        changeset.add_all(changes.iter().cloned());

        (
            changeset.apply_to(nodes),
            apply_node_changes(nodes, changes),
        )
    }

    fn apply_edges_both(
        edges: &[FlowEdge<Payload>],
        changes: &[EdgeChange<Payload>],
    ) -> (Vec<FlowEdge<Payload>>, Vec<FlowEdge<Payload>>) {
        let mut changeset = EdgeChangeset::new();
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
                position: Some(FlowPoint { x: 9.0, y: 8.0 }),
                dragging: Some(true),
            },
            NodeChange::Remove { id: "c".into() },
        ];
        let expected = vec![
            FlowNode {
                selected: true,
                ..node("a", 0.0, 0.0)
            },
            FlowNode {
                position: FlowPoint { x: 9.0, y: 8.0 },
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
            FlowNode {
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
        let expected: Vec<FlowNode<Payload>> = Vec::new();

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
                item: FlowNode {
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
                    position: Some(FlowPoint { x: 42.0, y: 0.0 }),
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
            FlowNode {
                position: FlowPoint { x: 10.0, y: 10.0 },
                data: Payload {
                    label: "r1".into(),
                    value: None,
                },
                selected: true,
                ..node("a", 10.0, 10.0)
            },
            FlowNode {
                position: FlowPoint { x: 42.0, y: 0.0 },
                dragging: true,
                ..node("b", 0.0, 0.0)
            },
            FlowNode {
                data: Payload {
                    label: "d".into(),
                    value: Some(2),
                },
                ..node("d", 0.0, 0.0)
            },
            FlowNode {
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
    fn changes_apply_in_queue_order() {
        let nodes = vec![
            node("a", 0.0, 0.0),
            node("b", 0.0, 0.0),
            node("c", 0.0, 0.0),
        ];
        let changes = vec![
            NodeChange::Position {
                id: "a".into(),
                position: Some(FlowPoint { x: 1.0, y: 2.0 }),
                dragging: None,
            },
            NodeChange::Select {
                id: "a".into(),
                selected: true,
            },
            NodeChange::Dimensions {
                id: "b".into(),
                dimensions: Some(FlowSize {
                    width: 30.0,
                    height: 40.0,
                }),
                resizing: None,
                set_attributes: Some(DimensionAttribute::Width),
            },
            NodeChange::Dimensions {
                id: "c".into(),
                dimensions: Some(FlowSize {
                    width: 7.0,
                    height: 8.0,
                }),
                resizing: Some(true),
                set_attributes: None,
            },
        ];
        let expected = vec![
            FlowNode {
                position: FlowPoint { x: 1.0, y: 2.0 },
                selected: true,
                ..node("a", 0.0, 0.0)
            },
            FlowNode {
                measured: Some(FlowSize {
                    width: 30.0,
                    height: 40.0,
                }),
                width: Some(30.0),
                ..node("b", 0.0, 0.0)
            },
            FlowNode {
                measured: Some(FlowSize {
                    width: 7.0,
                    height: 8.0,
                }),
                ..node("c", 0.0, 0.0)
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
                dimensions: Some(FlowSize {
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
            FlowNode {
                measured: Some(FlowSize {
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
    fn later_add_replaces_earlier_add() {
        let changes = vec![
            NodeChange::Add {
                id: "x".into(),
                item: node("x", 1.0, 1.0),
                index: None,
            },
            NodeChange::Add {
                id: "x".into(),
                item: node("x", 2.0, 2.0),
                index: None,
            },
        ];
        let expected = vec![node("x", 2.0, 2.0)];

        let (via_changeset, via_legacy) = apply_nodes_both(&[], &changes);

        assert_eq!(
            via_changeset, expected,
            "changeset result: {via_changeset:?}"
        );
        assert_eq!(via_legacy, expected, "legacy result: {via_legacy:?}");
    }

    #[test]
    fn changeset_queue_operations() {
        let add = NodeChange::Add {
            id: "x".into(),
            item: node("x", 1.0, 1.0),
            index: None,
        };
        let select = NodeChange::Select {
            id: "x".into(),
            selected: true,
        };
        let remove = NodeChange::Remove { id: "y".into() };
        let mut changeset = NodeChangeset::new();

        assert!(changeset.is_empty(), "new changeset was {changeset:?}");

        changeset.add(add.clone());
        changeset.add(select.clone());
        changeset.add(remove.clone());

        assert!(!changeset.is_empty(), "populated changeset was empty");
        assert_eq!(
            changeset.get_for_node("x"),
            std::slice::from_ref(&select),
            "changes for x were {:?}",
            changeset.get_for_node("x")
        );
        assert!(
            changeset.get_for_node("y").len() == 1,
            "remove for y was {:?}",
            changeset.get_for_node("y")
        );
        assert_eq!(
            changeset.new_nodes(),
            vec![&node("x", 1.0, 1.0)],
            "new nodes were {:?}",
            changeset.new_nodes()
        );
        assert_eq!(
            changeset.iter().cloned().collect::<Vec<_>>(),
            vec![add.clone(), select.clone(), remove.clone()],
            "iter order was {:?}",
            changeset.iter().cloned().collect::<Vec<_>>()
        );
        assert_eq!(
            changeset.to_changes(),
            vec![add.clone(), select.clone(), remove.clone()],
            "to_changes was {:?}",
            changeset.to_changes()
        );

        let different_add = NodeChange::Add {
            id: "x".into(),
            item: node("x", 99.0, 99.0),
            index: None,
        };
        changeset.remove(&different_add);
        assert_eq!(
            changeset.new_nodes(),
            vec![&node("x", 1.0, 1.0)],
            "unequal add changed the queue: {:?}",
            changeset.new_nodes()
        );

        changeset.remove(&select);
        assert!(
            changeset.get_for_node("x").is_empty(),
            "select was not removed: {:?}",
            changeset.get_for_node("x")
        );
        changeset.remove(&add);
        assert!(
            changeset.new_nodes().is_empty(),
            "add was not removed: {:?}",
            changeset.new_nodes()
        );

        changeset.add(select.clone());
        changeset.add(add.clone());
        changeset.remove_for_node("x");
        assert!(
            changeset.get_for_node("x").is_empty(),
            "remove_for_node left changes: {:?}",
            changeset.get_for_node("x")
        );
        assert!(
            changeset.new_nodes().is_empty(),
            "remove_for_node left an add: {:?}",
            changeset.new_nodes()
        );
        assert_eq!(
            changeset.get_for_node("y"),
            &[remove],
            "remove for y was {:?}",
            changeset.get_for_node("y")
        );

        changeset.clear();
        assert!(changeset.is_empty(), "clear left {changeset:?}");

        let defaulted = NodeChangeset::<Payload>::default();
        assert!(defaulted.is_empty(), "default changeset was not empty");
    }

    #[test]
    fn apply_edge_changes_select_update_and_remove() {
        let edges = vec![
            edge("a", "s1", "t1"),
            edge("b", "s2", "t2"),
            edge("c", "s3", "t3"),
            edge("d", "s4", "t4"),
        ];
        let changes = vec![
            EdgeChange::Select {
                id: "a".into(),
                selected: true,
            },
            EdgeChange::Update {
                id: "b".into(),
                patch: EdgePatch {
                    source: Some("x".into()),
                    target: Some("y".into()),
                    source_handle: Some("hs".into()),
                    target_handle: Some("ht".into()),
                    selected: Some(true),
                    ..Default::default()
                },
            },
            EdgeChange::Remove { id: "c".into() },
        ];
        let expected = vec![
            FlowEdge {
                selected: true,
                ..edge("a", "s1", "t1")
            },
            FlowEdge {
                source: "x".into(),
                target: "y".into(),
                source_handle: Some("hs".into()),
                target_handle: Some("ht".into()),
                selected: true,
                ..edge("b", "s2", "t2")
            },
            edge("d", "s4", "t4"),
        ];

        let (via_changeset, via_legacy) = apply_edges_both(&edges, &changes);

        assert_eq!(
            via_changeset, expected,
            "changeset result: {via_changeset:?}"
        );
        assert_eq!(via_legacy, expected, "legacy result: {via_legacy:?}");
    }

    #[test]
    fn apply_edge_changes_add_appends_and_suppresses_existing_ids() {
        let edges = vec![edge("a", "s1", "t1")];
        let changes = vec![
            EdgeChange::Add {
                id: "new".into(),
                item: edge("new", "s9", "t9"),
                index: None,
            },
            EdgeChange::Add {
                id: "a".into(),
                item: edge("a", "s99", "t99"),
                index: None,
            },
            EdgeChange::Add {
                id: "new2".into(),
                item: edge("new2", "s8", "t8"),
                index: None,
            },
            EdgeChange::Select {
                id: "new2".into(),
                selected: true,
            },
        ];
        let expected = vec![
            edge("a", "s1", "t1"),
            edge("new", "s9", "t9"),
            FlowEdge {
                selected: true,
                ..edge("new2", "s8", "t8")
            },
        ];

        let (via_changeset, via_legacy) = apply_edges_both(&edges, &changes);

        assert_eq!(
            via_changeset, expected,
            "changeset result: {via_changeset:?}"
        );
        assert_eq!(via_legacy, expected, "legacy result: {via_legacy:?}");
    }

    #[test]
    fn apply_edge_changes_remove_wins_over_add() {
        let changes = vec![
            EdgeChange::Add {
                id: "ghost".into(),
                item: edge("ghost", "s", "t"),
                index: None,
            },
            EdgeChange::Remove { id: "ghost".into() },
        ];
        let expected: Vec<FlowEdge<Payload>> = Vec::new();

        let (via_changeset, via_legacy) = apply_edges_both(&[], &changes);

        assert_eq!(
            via_changeset, expected,
            "changeset result: {via_changeset:?}"
        );
        assert_eq!(via_legacy, expected, "legacy result: {via_legacy:?}");
    }

    #[test]
    fn apply_edge_changes_replace_and_data_changes() {
        let edges = vec![
            edge("a", "s1", "t1"),
            edge("b", "s2", "t2"),
            edge("d", "s4", "t4"),
            edge("e", "s5", "t5"),
        ];
        let changes = vec![
            EdgeChange::Replace {
                id: "a".into(),
                item: FlowEdge {
                    selected: true,
                    data: Payload {
                        label: "r1".into(),
                        value: None,
                    },
                    ..edge("a", "r", "r")
                },
            },
            EdgeChange::Update {
                id: "b".into(),
                patch: EdgePatch {
                    selected: Some(true),
                    ..Default::default()
                },
            },
            EdgeChange::Data {
                id: "d".into(),
                data: Payload {
                    label: String::new(),
                    value: Some(2),
                },
                replace: false,
            },
            EdgeChange::Data {
                id: "e".into(),
                data: Payload {
                    label: "only".into(),
                    value: None,
                },
                replace: true,
            },
        ];
        let expected = vec![
            FlowEdge {
                selected: true,
                data: Payload {
                    label: "r1".into(),
                    value: None,
                },
                ..edge("a", "r", "r")
            },
            FlowEdge {
                selected: true,
                ..edge("b", "s2", "t2")
            },
            FlowEdge {
                data: Payload {
                    label: "d".into(),
                    value: Some(2),
                },
                ..edge("d", "s4", "t4")
            },
            FlowEdge {
                data: Payload {
                    label: "only".into(),
                    value: None,
                },
                ..edge("e", "s5", "t5")
            },
        ];

        let (via_changeset, via_legacy) = apply_edges_both(&edges, &changes);

        assert_eq!(
            via_changeset, expected,
            "changeset result: {via_changeset:?}"
        );
        assert_eq!(via_legacy, expected, "legacy result: {via_legacy:?}");
    }

    #[test]
    fn edge_changeset_queue_operations() {
        let add = EdgeChange::Add {
            id: "x".into(),
            item: edge("x", "s", "t"),
            index: None,
        };
        let select = EdgeChange::Select {
            id: "x".into(),
            selected: true,
        };
        let mut changeset = EdgeChangeset::new();

        assert!(changeset.is_empty(), "new changeset was {changeset:?}");

        changeset.add(add.clone());
        changeset.add(select.clone());

        assert_eq!(
            changeset.get_for_edge("x"),
            std::slice::from_ref(&select),
            "changes for x were {:?}",
            changeset.get_for_edge("x")
        );
        assert_eq!(
            changeset.new_edges(),
            vec![&edge("x", "s", "t")],
            "new edges were {:?}",
            changeset.new_edges()
        );
        assert_eq!(
            changeset.iter().cloned().collect::<Vec<_>>(),
            vec![add.clone(), select.clone()],
            "iter order was {:?}",
            changeset.iter().cloned().collect::<Vec<_>>()
        );
        assert_eq!(
            changeset.to_changes(),
            vec![add.clone(), select.clone()],
            "to_changes was {:?}",
            changeset.to_changes()
        );

        changeset.remove_for_edge("x");
        assert!(changeset.is_empty(), "remove_for_edge left {changeset:?}");

        changeset.add_all([add, select]);
        assert!(!changeset.is_empty(), "add_all left the queue empty");
        changeset.clear();
        assert!(changeset.is_empty(), "clear left {changeset:?}");

        let defaulted = EdgeChangeset::<Payload>::default();
        assert!(defaulted.is_empty(), "default changeset was not empty");
    }
}
