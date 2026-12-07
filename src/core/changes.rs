//! Batched changes for nodes and edges, plus legacy flat-slice helpers.
//!
//! A changeset keeps changes grouped by element id. Applying one produces a
//! new element list and leaves the input list untouched.

use std::collections::{HashMap, HashSet};

use crate::core::edges::{FlowPosition, MarkerSpec, PathKind, PathOptions};
use crate::core::elements::{Edge, ElementData, Node, NodeExtent, Size};
use crate::core::viewport::Point;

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
        item: Edge<T>,

        /// Requested insertion index; the apply core always appends.
        index: Option<usize>,
    },

    /// Replaces the accumulated edge with the carried item.
    Replace {
        /// Identifier of the edge to replace.
        id: String,

        /// Edge that becomes the whole new value.
        item: Edge<T>,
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

    /// Route to write, when set.
    pub kind: Option<PathKind>,

    /// Route options to write, when set.
    pub path_options: Option<PathOptions>,

    /// Source marker to write, when set.
    pub marker_start: Option<MarkerSpec>,

    /// Target marker to write, when set.
    pub marker_end: Option<MarkerSpec>,

    /// Hidden flag to write, when set.
    pub hidden: Option<bool>,

    /// Selection gate to write, when set.
    pub selectable: Option<bool>,

    /// Delete gate to write, when set.
    pub deletable: Option<bool>,

    /// Focus gate to write, when set.
    pub focusable: Option<bool>,

    /// Reconnect gate to write, when set.
    pub reconnectable: Option<bool>,

    /// Hit width to write, when set.
    pub interaction_width: Option<f64>,

    /// Paint order to write, when set.
    pub z_index: Option<i32>,

    /// Dash animation flag to write, when set.
    pub animated: Option<bool>,

    /// Accessible name to write, when set.
    pub aria_label: Option<String>,

    /// Accessible role override to write, when set.
    pub aria_role: Option<String>,

    /// Edge type name to write, when set.
    pub edge_type: Option<String>,

    /// Label to write, when set.
    pub label: Option<String>,

    /// Label background flag to write, when set.
    pub label_show_bg: Option<bool>,

    /// Label background padding to write, when set.
    pub label_bg_padding: Option<f64>,

    /// Label background radius to write, when set.
    pub label_bg_radius: Option<f64>,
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

/// Applies a flat slice of edge changes, the way a changeset does.
#[must_use = "the new edge list is returned; the input is unchanged"]
pub(crate) fn apply_edge_changes<T: ElementData>(
    edges: &[Edge<T>],
    changes: &[EdgeChange<T>],
) -> Vec<Edge<T>> {
    let mut queue = Changeset::new();
    queue.add_all(changes.iter().cloned());

    queue.apply_to(edges)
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

/// A queue of edge changes applied as one batch (reference `EdgeChangeset`).
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeChangeset<T> {
    queue: Changeset<EdgeChange<T>>,
}

impl<T: ElementData> EdgeChangeset<T> {
    /// Creates an empty edge changeset.
    #[must_use]
    pub fn new() -> Self {
        Self {
            queue: Changeset::new(),
        }
    }

    /// Queues one edge change and returns the id that names it.
    pub fn add(&mut self, change: EdgeChange<T>) -> u64 {
        self.queue.add(change)
    }

    /// Queues every change in an iterator.
    pub fn add_all(&mut self, changes: impl IntoIterator<Item = EdgeChange<T>>) {
        self.queue.add_all(changes);
    }

    /// Removes the edge change queued under `change_id`.
    ///
    /// Returns whether a change was removed; a stale id removes nothing.
    pub fn remove(&mut self, change_id: u64) -> bool {
        self.queue.remove(change_id)
    }

    /// The id the next queued edge change receives.
    #[must_use]
    pub fn change_id(&self) -> u64 {
        self.queue.change_id()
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

    /// Returns the items of pending adds in the order they were queued.
    #[must_use]
    pub fn new_edges(&self) -> Vec<&Edge<T>> {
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
    pub fn apply_to(&self, edges: &[Edge<T>]) -> Vec<Edge<T>> {
        self.queue.apply_to(edges)
    }

    /// Queues a selection change for `id` and returns its change id.
    pub fn selection_change(&mut self, id: impl Into<String>, selected: bool) -> u64 {
        self.add(EdgeChange::Select {
            id: id.into(),
            selected,
        })
    }

    /// Queues a remove change for `id` and returns its change id.
    pub fn remove_change(&mut self, id: impl Into<String>) -> u64 {
        self.add(EdgeChange::Remove { id: id.into() })
    }

    /// Queues an add for `item` and returns its change id.
    pub fn add_change(&mut self, item: Edge<T>) -> u64 {
        let id = item.id.clone();
        self.add(EdgeChange::Add {
            id,
            item,
            index: None,
        })
    }

    /// Queues a replace for `item` and returns its change id.
    pub fn replace_change(&mut self, item: Edge<T>) -> u64 {
        let id = item.id.clone();
        self.add(EdgeChange::Replace { id, item })
    }

    /// Queues a partial update for `id` and returns its change id.
    pub fn update_change(&mut self, id: impl Into<String>, patch: EdgePatch<T>) -> u64 {
        self.add(EdgeChange::Update {
            id: id.into(),
            patch,
        })
    }

    /// Queues a data merge for `id` and returns its change id.
    pub fn data_change(&mut self, id: impl Into<String>, data: T) -> u64 {
        self.add(EdgeChange::Data {
            id: id.into(),
            data,
            replace: false,
        })
    }

    /// Queues a data replacement for `id` and returns its change id.
    pub fn data_change_replace(&mut self, id: impl Into<String>, data: T) -> u64 {
        self.add(EdgeChange::Data {
            id: id.into(),
            data,
            replace: true,
        })
    }
}

impl<T: ElementData> Default for EdgeChangeset<T> {
    fn default() -> Self {
        Self::new()
    }
}

enum Structural<E> {
    Remove,
    Replace(E),
    Merge,
}

/// One queued change, looked up by the element it belongs to.
trait ElementChange: Clone {
    type Element: Clone;

    fn element_id(&self) -> &str;

    fn element_of_id(element: &Self::Element) -> &str;

    fn added_item(&self) -> Option<&Self::Element>;

    fn structural(&self) -> Structural<Self::Element>;

    /// The insertion index an add requests, when it has one.
    fn add_index(&self) -> Option<usize> {
        None
    }

    fn merge_into(&self, element: &mut Self::Element);
}

/// The queue slot of a pending add: adds are kept once per element id, so
/// their change id has no per-id position to shift.
const ADD_CHANGE_INDEX: usize = usize::MAX;

/// Tracks a batch of changes to apply to a list of elements.
///
/// Changes are grouped by element id and keep their insertion order. Every
/// queued change receives a unique id at `add` time, so a later `remove`
/// names exactly one queued change instead of matching by value.
#[derive(Debug, Clone, PartialEq)]
struct Changeset<C> {
    /// Element ids in the order their first non-add change arrived.
    order: Vec<String>,

    /// Non-add changes per element id, in insertion order.
    by_id: HashMap<String, Vec<C>>,

    /// The pending add per element id; a later add replaces an earlier one.
    adds: HashMap<String, C>,

    /// Element ids in the order their first add arrived.
    add_order: Vec<String>,

    /// The id the next queued change receives.
    next_change_id: u64,

    /// Every queued change id, with the element it belongs to and its
    /// position in that element's queue.
    change_ids: HashMap<u64, (String, usize)>,
}

impl<C: ElementChange> Changeset<C> {
    fn new() -> Self {
        Self {
            order: Vec::new(),
            by_id: HashMap::new(),
            adds: HashMap::new(),
            add_order: Vec::new(),
            next_change_id: 0,
            change_ids: HashMap::new(),
        }
    }

    /// Queues `change` and returns the id that names it.
    fn add(&mut self, change: C) -> u64 {
        let change_id = self.next_change_id;
        self.next_change_id += 1;

        let element_id = change.element_id().to_owned();

        if change.added_item().is_some() {
            // One add per element: replacing it drops the earlier add's id.
            // A first add also records the element's add-insertion position.
            self.change_ids.retain(|_, (queued_element, index)| {
                *index != ADD_CHANGE_INDEX || *queued_element != element_id
            });

            if self.adds.insert(element_id.clone(), change).is_none() {
                self.add_order.push(element_id.clone());
            }

            self.change_ids
                .insert(change_id, (element_id, ADD_CHANGE_INDEX));
        } else {
            if !self.order.contains(&element_id) {
                self.order.push(element_id.clone());
            }

            let queue = self.by_id.entry(element_id.clone()).or_default();
            let index = queue.len();
            queue.push(change);
            self.change_ids.insert(change_id, (element_id, index));
        }

        change_id
    }

    fn add_all(&mut self, changes: impl IntoIterator<Item = C>) {
        for change in changes {
            self.add(change);
        }
    }

    /// Removes the change queued under `change_id`.
    ///
    /// Returns whether a change was removed. A stale id (one already removed,
    /// or an add later replaced by another add) removes nothing.
    fn remove(&mut self, change_id: u64) -> bool {
        let Some((element_id, index)) = self.change_ids.remove(&change_id) else {
            return false;
        };

        if index == ADD_CHANGE_INDEX {
            self.adds.remove(&element_id);
            self.add_order.retain(|queued| queued != &element_id);
        } else {
            let Some(queue) = self.by_id.get_mut(&element_id) else {
                return false;
            };

            if index >= queue.len() {
                return false;
            }

            queue.remove(index);

            for (queued_element, queued_index) in self.change_ids.values_mut() {
                if *queued_index != ADD_CHANGE_INDEX
                    && *queued_element == element_id
                    && *queued_index > index
                {
                    *queued_index -= 1;
                }
            }

            if queue.is_empty() {
                self.by_id.remove(&element_id);
            }
        }

        self.prune_order(&element_id);
        true
    }

    fn remove_for(&mut self, element_id: &str) {
        self.by_id.remove(element_id);
        self.adds.remove(element_id);
        self.change_ids
            .retain(|_, (queued_element, _)| queued_element != element_id);
        self.order.retain(|queued| queued != element_id);
        self.add_order.retain(|queued| queued != element_id);
    }

    fn get_for(&self, element_id: &str) -> &[C] {
        self.by_id.get(element_id).map_or(&[], Vec::as_slice)
    }

    fn new_elements(&self) -> Vec<&C::Element> {
        self.add_order
            .iter()
            .filter_map(|element_id| self.adds.get(element_id))
            .filter_map(ElementChange::added_item)
            .collect()
    }

    fn clear(&mut self) {
        self.order.clear();
        self.by_id.clear();
        self.adds.clear();
        self.add_order.clear();
        self.change_ids.clear();
    }

    fn is_empty(&self) -> bool {
        self.by_id.is_empty() && self.adds.is_empty()
    }

    /// The id the next queued change receives.
    fn change_id(&self) -> u64 {
        self.next_change_id
    }

    fn iter(&self) -> impl Iterator<Item = &C> {
        let adds = self
            .add_order
            .iter()
            .filter_map(|element_id| self.adds.get(element_id));
        let changes = self
            .order
            .iter()
            .flat_map(|element_id| self.by_id.get(element_id).into_iter().flatten());

        adds.chain(changes)
    }

    fn to_changes(&self) -> Vec<C> {
        self.iter().cloned().collect()
    }

    /// Applies the batch to `elements`, returning a new list.
    ///
    /// Add changes insert at their requested index, clamped to the list's
    /// length; an add whose id already exists is skipped. A remove wins over
    /// every other change for its element.
    fn apply_to(&self, elements: &[C::Element]) -> Vec<C::Element> {
        let existing: HashSet<String> = elements
            .iter()
            .map(|element| C::element_of_id(element).to_owned())
            .collect();

        let mut result = Vec::with_capacity(elements.len() + self.adds.len());

        for element in elements {
            let element_id = C::element_of_id(element);
            let mut updated = element.clone();

            if let Some(changes) = self.by_id.get(element_id)
                && !apply_change_list(&mut updated, changes)
            {
                continue;
            }

            result.push(updated);
        }

        for element_id in &self.add_order {
            if existing.contains(element_id) {
                continue;
            }

            let Some(change) = self.adds.get(element_id) else {
                continue;
            };
            let Some(item) = change.added_item() else {
                continue;
            };

            let mut updated = item.clone();
            if let Some(changes) = self.by_id.get(element_id)
                && !apply_change_list(&mut updated, changes)
            {
                continue;
            }

            // `added_item` only returns for an add, whose requested index is
            // read from the change itself.
            let index = change.add_index().unwrap_or(result.len()).min(result.len());

            result.insert(index, updated);
        }

        result
    }

    fn prune_order(&mut self, element_id: &str) {
        // The two orders are independent, like the reference's `changeMap`
        // and `addChanges` maps. A re-added element moves to the end.
        if !self.by_id.contains_key(element_id) {
            self.order.retain(|queued| queued != element_id);
        }

        if !self.adds.contains_key(element_id) {
            self.add_order.retain(|queued| queued != element_id);
        }
    }
}

/// Applies `changes` onto `element` in queue order.
///
/// Returns `false` when a remove change dropped the element.
fn apply_change_list<C: ElementChange>(element: &mut C::Element, changes: &[C]) -> bool {
    for change in changes {
        match change.structural() {
            Structural::Remove => return false,
            Structural::Replace(item) => *element = item,
            Structural::Merge => change.merge_into(element),
        }
    }

    true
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

impl<T: ElementData> ElementChange for EdgeChange<T> {
    type Element = Edge<T>;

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

    fn add_index(&self) -> Option<usize> {
        match self {
            Self::Add { index, .. } => *index,
            _ => None,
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

                if let Some(kind) = patch.kind {
                    element.kind = Some(kind);
                }

                if let Some(path_options) = patch.path_options {
                    element.path_options = path_options;
                }

                if let Some(marker_start) = &patch.marker_start {
                    element.marker_start = Some(marker_start.clone());
                }

                if let Some(marker_end) = &patch.marker_end {
                    element.marker_end = Some(marker_end.clone());
                }

                if let Some(hidden) = patch.hidden {
                    element.hidden = hidden;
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

                if let Some(reconnectable) = patch.reconnectable {
                    element.reconnectable = Some(reconnectable);
                }

                if let Some(interaction_width) = patch.interaction_width {
                    element.interaction_width = Some(interaction_width);
                }

                if let Some(z_index) = patch.z_index {
                    element.z_index = Some(z_index);
                }

                if let Some(animated) = patch.animated {
                    element.animated = animated;
                }

                if let Some(aria_role) = &patch.aria_role {
                    element.aria_role = Some(aria_role.clone());
                }

                if let Some(edge_type) = &patch.edge_type {
                    element.edge_type = Some(edge_type.clone());
                }

                if let Some(aria_label) = &patch.aria_label {
                    element.aria_label = Some(aria_label.clone());
                }

                if let Some(label) = &patch.label {
                    element.label = Some(label.clone());
                }

                if let Some(label_show_bg) = patch.label_show_bg {
                    element.label_show_bg = Some(label_show_bg);
                }

                if let Some(label_bg_padding) = patch.label_bg_padding {
                    element.label_bg_padding = Some(label_bg_padding);
                }

                if let Some(label_bg_radius) = patch.label_bg_radius {
                    element.label_bg_radius = Some(label_bg_radius);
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

    fn node(id: &str, x: f64, y: f64) -> Node<Payload> {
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

    fn edge(id: &str, source: &str, target: &str) -> Edge<Payload> {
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

    fn apply_nodes_both(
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

    fn apply_edges_both(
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
    fn changes_apply_in_queue_order() {
        let nodes = vec![
            node("a", 0.0, 0.0),
            node("b", 0.0, 0.0),
            node("c", 0.0, 0.0),
        ];
        let changes = vec![
            NodeChange::Position {
                id: "a".into(),
                position: Some(Point { x: 1.0, y: 2.0 }),
                dragging: None,
            },
            NodeChange::Select {
                id: "a".into(),
                selected: true,
            },
            NodeChange::Dimensions {
                id: "b".into(),
                dimensions: Some(Size {
                    width: 30.0,
                    height: 40.0,
                }),
                resizing: None,
                set_attributes: Some(DimensionAttribute::Width),
            },
            NodeChange::Dimensions {
                id: "c".into(),
                dimensions: Some(Size {
                    width: 7.0,
                    height: 8.0,
                }),
                resizing: Some(true),
                set_attributes: None,
            },
        ];
        let expected = vec![
            Node {
                position: Point { x: 1.0, y: 2.0 },
                selected: true,
                ..node("a", 0.0, 0.0)
            },
            Node {
                measured: Some(Size {
                    width: 30.0,
                    height: 40.0,
                }),
                width: Some(30.0),
                ..node("b", 0.0, 0.0)
            },
            Node {
                measured: Some(Size {
                    width: 7.0,
                    height: 8.0,
                }),
                resizing: true,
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
    #[expect(
        clippy::too_many_lines,
        reason = "one test walks the whole queue API in order"
    )]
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
        let mut changeset = NodeChangeset::<Payload>::new();

        assert!(changeset.is_empty(), "new changeset was {changeset:?}");

        let add_id = changeset.add(add.clone());
        let select_id = changeset.add(select.clone());
        let remove_id = changeset.add(remove.clone());
        assert_eq!(
            (add_id, select_id, remove_id),
            (0, 1, 2),
            "each queued change gets the next id",
        );
        assert_eq!(changeset.change_id(), 3, "the next id is read-only state");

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

        assert!(
            !changeset.remove(99),
            "an id that was never queued removes nothing",
        );
        assert_eq!(
            changeset.new_nodes(),
            vec![&node("x", 1.0, 1.0)],
            "removing an unknown id changed the queue: {:?}",
            changeset.new_nodes()
        );

        assert!(changeset.remove(select_id), "the select is removed by id");
        assert!(
            changeset.get_for_node("x").is_empty(),
            "select was not removed: {:?}",
            changeset.get_for_node("x")
        );
        assert!(
            !changeset.remove(select_id),
            "a stale change id removes nothing",
        );
        assert!(changeset.remove(add_id), "the add is removed by id");
        assert!(
            changeset.new_nodes().is_empty(),
            "add was not removed: {:?}",
            changeset.new_nodes()
        );
        assert!(changeset.remove(remove_id), "the remove is removed by id");

        changeset.add(select);
        changeset.add(add);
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
        changeset.add(remove.clone());
        assert_eq!(
            changeset.get_for_node("y"),
            std::slice::from_ref(&remove),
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
            Edge {
                selected: true,
                ..edge("a", "s1", "t1")
            },
            Edge {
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
            Edge {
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
        let expected: Vec<Edge<Payload>> = Vec::new();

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
                item: Edge {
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
            Edge {
                selected: true,
                data: Payload {
                    label: "r1".into(),
                    value: None,
                },
                ..edge("a", "r", "r")
            },
            Edge {
                selected: true,
                ..edge("b", "s2", "t2")
            },
            Edge {
                data: Payload {
                    label: "d".into(),
                    value: Some(2),
                },
                ..edge("d", "s4", "t4")
            },
            Edge {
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

    #[test]
    fn changeset_iteration_follows_insertion_order() {
        let mut changeset = NodeChangeset::<Payload>::new();
        changeset.position_change("b", Point { x: 1.0, y: 1.0 });
        changeset.position_change("a", Point { x: 2.0, y: 2.0 });
        changeset.add_change(node("z", 0.0, 0.0));
        changeset.add_change(node("y", 0.0, 0.0));

        assert_eq!(
            changeset
                .new_nodes()
                .into_iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            ["z", "y"],
            "new nodes keep their add order",
        );

        let iterated = changeset
            .iter()
            .map(|change| match change {
                NodeChange::Add { id, .. } => format!("add {id}"),
                NodeChange::Position { id, .. } => format!("position {id}"),
                _ => "other".to_owned(),
            })
            .collect::<Vec<_>>();
        assert_eq!(
            iterated,
            ["add z", "add y", "position b", "position a"],
            "adds come first, then each element's changes, both in insertion order",
        );

        let nodes = changeset.apply_to(&[]);
        assert_eq!(
            nodes
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            ["z", "y"],
            "the applied list keeps the add order",
        );
    }

    #[test]
    fn add_order_is_separate_from_the_change_order() {
        let mut changeset = NodeChangeset::<Payload>::new();
        changeset.selection_change("b", true);
        changeset.add_change(node("a", 0.0, 0.0));
        changeset.add_change(node("b", 0.0, 0.0));

        assert_eq!(
            changeset
                .new_nodes()
                .into_iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            ["a", "b"],
            "adds keep their own insertion order, not the change order",
        );

        let iterated = changeset
            .iter()
            .map(|change| match change {
                NodeChange::Add { id, .. } => format!("add {id}"),
                NodeChange::Select { id, .. } => format!("select {id}"),
                _ => "other".to_owned(),
            })
            .collect::<Vec<_>>();
        assert_eq!(
            iterated,
            ["add a", "add b", "select b"],
            "adds come first in add order, then the per-id changes",
        );
    }

    #[test]
    fn remove_by_change_id_keeps_an_equal_change() {
        let mut changeset = NodeChangeset::<Payload>::new();
        let first = changeset.selection_change("a", true);
        let second = changeset.selection_change("a", true);

        assert_eq!(
            changeset.get_for_node("a").len(),
            2,
            "both equal changes are queued",
        );
        assert!(changeset.remove(second), "the second change id is removed");
        assert_eq!(
            changeset.get_for_node("a").len(),
            1,
            "removing one id keeps the structurally equal change",
        );
        assert!(changeset.remove(first), "the first change id is removed");
        assert!(changeset.is_empty(), "both ids removed every change");
    }

    #[test]
    fn add_change_index_inserts_at_min_index() {
        let nodes = vec![node("a", 0.0, 0.0), node("b", 0.0, 0.0)];
        let changes = vec![
            NodeChange::Add {
                id: "c".into(),
                item: node("c", 0.0, 0.0),
                index: Some(1),
            },
            NodeChange::Add {
                id: "d".into(),
                item: node("d", 0.0, 0.0),
                index: Some(99),
            },
        ];
        let mut changeset = NodeChangeset::<Payload>::new();
        changeset.add_all(changes);

        assert_eq!(
            changeset
                .apply_to(&nodes)
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            ["a", "c", "b", "d"],
            "an add inserts at its index, clamped to the list's length",
        );

        let mut first = NodeChangeset::<Payload>::new();
        first.add(NodeChange::Add {
            id: "c".into(),
            item: node("c", 0.0, 0.0),
            index: Some(0),
        });
        assert_eq!(
            first
                .apply_to(&nodes)
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            ["c", "a", "b"],
            "index zero inserts at the front",
        );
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
    fn edge_update_writes_route_options_and_markers() {
        use crate::core::edges::{MarkerKind, MarkerSpec, PathKind, PathOptions};

        let edges = vec![edge("a", "s", "t")];
        let marker = MarkerSpec {
            kind: MarkerKind::ArrowClosed,
            color: None,
            width: Some(10.0),
            height: None,
        };
        let changes = vec![EdgeChange::Update {
            id: "a".into(),
            patch: EdgePatch {
                kind: Some(PathKind::SmoothStep),
                path_options: Some(PathOptions {
                    border_radius: Some(8.0),
                    ..PathOptions::default()
                }),
                marker_start: Some(marker.clone()),
                marker_end: Some(marker),
                ..EdgePatch::default()
            },
        }];

        let mut changeset = EdgeChangeset::<Payload>::new();
        changeset.add_all(changes);
        let updated = changeset.apply_to(&edges);

        assert_eq!(updated[0].kind, Some(PathKind::SmoothStep));
        assert_eq!(
            updated[0].path_options.border_radius,
            Some(8.0),
            "the update writes the route options",
        );
        assert_eq!(
            updated[0].marker_start,
            Some(MarkerSpec {
                kind: MarkerKind::ArrowClosed,
                color: None,
                width: Some(10.0),
                height: None,
            }),
        );
        assert_eq!(
            updated[0].marker_end,
            Some(MarkerSpec {
                kind: MarkerKind::ArrowClosed,
                color: None,
                width: Some(10.0),
                height: None,
            }),
        );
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
        let mut changeset = EdgeChangeset::<Payload>::new();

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
