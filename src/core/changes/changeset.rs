//! Generic change queue backing the node and edge changesets.

use rustc_hash::{FxHashMap, FxHashSet};

use super::ElementChange;

pub(super) enum Structural<E> {
    Remove,
    Replace(E),
    Merge,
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
pub(super) struct Changeset<C> {
    /// Element ids in the order their first non-add change arrived.
    order: Vec<String>,

    /// Non-add changes per element id, in insertion order.
    by_id: FxHashMap<String, Vec<C>>,

    /// The pending add per element id; a later add replaces an earlier one.
    adds: FxHashMap<String, C>,

    /// Element ids in the order their first add arrived.
    add_order: Vec<String>,

    /// The id the next queued change receives.
    next_change_id: u64,

    /// Every queued change id, with the element it belongs to and its
    /// position in that element's queue.
    change_ids: FxHashMap<u64, (String, usize)>,
}

impl<C: ElementChange> Changeset<C> {
    pub(super) fn new() -> Self {
        Self {
            order: Vec::new(),
            by_id: FxHashMap::default(),
            adds: FxHashMap::default(),
            add_order: Vec::new(),
            next_change_id: 0,
            change_ids: FxHashMap::default(),
        }
    }

    /// Queues `change` and returns the id that names it.
    pub(super) fn add(&mut self, change: C) -> u64 {
        let change_id = self.next_change_id;
        self.next_change_id += 1;

        let element_id = change.element_id().to_owned();

        if change.added_item().is_some() {
            // One add per element: replacing it drops the earlier add's id.
            // A first add has no `change_ids` entry to drop and instead
            // records the element's add-insertion position, so the scan runs
            // only on replacement; scanning per fresh add made a bulk of
            // fresh adds quadratic instead of linear.
            let replaced = self.adds.insert(element_id.clone(), change).is_some();

            if replaced {
                self.change_ids.retain(|_, (queued_element, index)| {
                    *index != ADD_CHANGE_INDEX || *queued_element != element_id
                });
            } else {
                self.add_order.push(element_id.clone());
            }

            self.change_ids
                .insert(change_id, (element_id, ADD_CHANGE_INDEX));
        } else {
            let queue = self.by_id.entry(element_id.clone()).or_default();
            // An id is in `order` exactly while it has a non-empty queue, so
            // this check is O(1) where the old `order.contains` was a scan per
            // change (quadratic over a burst of changes).
            let first = queue.is_empty();
            let index = queue.len();
            queue.push(change);

            if first {
                self.order.push(element_id.clone());
            }

            self.change_ids.insert(change_id, (element_id, index));
        }

        change_id
    }

    pub(super) fn add_all(&mut self, changes: impl IntoIterator<Item = C>) {
        for change in changes {
            self.add(change);
        }
    }

    /// Removes the change queued under `change_id`.
    ///
    /// Returns whether a change was removed. A stale id (one already removed,
    /// or an add later replaced by another add) removes nothing.
    pub(super) fn remove(&mut self, change_id: u64) -> bool {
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

    pub(super) fn remove_for(&mut self, element_id: &str) {
        self.by_id.remove(element_id);
        self.adds.remove(element_id);
        self.change_ids
            .retain(|_, (queued_element, _)| queued_element != element_id);
        self.order.retain(|queued| queued != element_id);
        self.add_order.retain(|queued| queued != element_id);
    }

    pub(super) fn get_for(&self, element_id: &str) -> &[C] {
        self.by_id.get(element_id).map_or(&[], Vec::as_slice)
    }

    pub(super) fn new_elements(&self) -> Vec<&C::Element> {
        self.add_order
            .iter()
            .filter_map(|element_id| self.adds.get(element_id))
            .filter_map(ElementChange::added_item)
            .collect()
    }

    pub(super) fn clear(&mut self) {
        self.order.clear();
        self.by_id.clear();
        self.adds.clear();
        self.add_order.clear();
        self.change_ids.clear();
    }

    pub(super) fn is_empty(&self) -> bool {
        self.by_id.is_empty() && self.adds.is_empty()
    }

    /// The id the next queued change receives.
    pub(super) fn change_id(&self) -> u64 {
        self.next_change_id
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = &C> {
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

    pub(super) fn to_changes(&self) -> Vec<C> {
        self.iter().cloned().collect()
    }

    /// Applies the batch to `elements`, returning a new list.
    ///
    /// Add changes insert at their requested index, clamped to the list's
    /// length; an add whose id already exists is skipped. A remove wins over
    /// every other change for its element.
    pub(super) fn apply_to(&self, elements: &[C::Element]) -> Vec<C::Element> {
        // Borrowed ids: collecting owned strings here allocated once per
        // element on every apply.
        let existing: FxHashSet<&str> = elements
            .iter()
            .map(|element| C::element_of_id(element))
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
            if existing.contains(element_id.as_str()) {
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

    /// Applies the batch to owned `elements`, returning a new list.
    ///
    /// The same result as [`Self::apply_to`], but an unchanged element is
    /// moved into the result instead of cloned: only added items, which come
    /// from the changeset itself, are cloned.
    ///
    /// # Panics
    ///
    /// A change that panics (a custom payload merge, say) unwinds with the
    /// consumed elements dropped: the caller gave up ownership of the list.
    pub(super) fn apply_to_owned(&self, elements: Vec<C::Element>) -> Vec<C::Element> {
        // Existing ids are only needed to skip adds; most applies queue none,
        // so the id allocation is skipped then.
        let existing: FxHashSet<String> = if self.add_order.is_empty() {
            FxHashSet::default()
        } else {
            elements
                .iter()
                .map(|element| C::element_of_id(element).to_owned())
                .collect()
        };

        let mut result = Vec::with_capacity(elements.len() + self.adds.len());

        for mut element in elements {
            let changes = self.by_id.get(C::element_of_id(&element));

            if let Some(changes) = changes
                && !apply_change_list(&mut element, changes)
            {
                continue;
            }

            result.push(element);
        }

        for element_id in &self.add_order {
            if existing.contains(element_id.as_str()) {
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

#[cfg(test)]
mod tests {
    use super::super::DimensionAttribute;
    use super::super::PatchField;
    use super::super::node::tests::{Payload, apply_nodes_both, node};
    use super::super::node::{NodeChange, NodeChangeset, NodePatch};
    use super::ElementChange;
    use crate::core::elements::{Node, Size};
    use crate::core::viewport::Point;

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
        clippy::as_conversions,
        clippy::cast_precision_loss,
        reason = "test node indexes are small exact integers"
    )]
    fn bulk_fresh_adds_keep_insertion_order_and_apply() {
        const COUNT: usize = 256;

        let expected: Vec<Node<Payload>> = (0..COUNT)
            .map(|index| node(&format!("n{index}"), index as f64, index as f64))
            .collect();
        let changes: Vec<NodeChange<Payload>> = expected
            .iter()
            .map(|item| NodeChange::Add {
                id: item.id.clone(),
                item: item.clone(),
                index: None,
            })
            .collect();

        let mut changeset = NodeChangeset::<Payload>::new();
        let mut add_ids = Vec::with_capacity(changes.len());

        for change in changes {
            add_ids.push(changeset.add(change));
        }

        let new_ids: Vec<&str> = changeset
            .new_nodes()
            .into_iter()
            .map(|item| item.id.as_str())
            .collect();
        let expected_ids: Vec<&str> = expected.iter().map(|item| item.id.as_str()).collect();

        assert_eq!(
            new_ids, expected_ids,
            "bulk fresh adds keep their insertion order",
        );
        assert_eq!(
            changeset.apply_to(&[]),
            expected,
            "bulk fresh adds apply in insertion order",
        );
        assert_eq!(
            changeset.apply_to_owned(vec![]),
            expected,
            "the owned apply of bulk fresh adds matches",
        );

        // A later add for an existing id still replaces the earlier add only,
        // keeping the element's original add-order position.
        let stale_id = add_ids[7];
        let replacement_id = changeset.add(NodeChange::Add {
            id: "n7".into(),
            item: node("n7", 700.0, 700.0),
            index: None,
        });

        let mut replaced = expected.clone();
        replaced[7] = node("n7", 700.0, 700.0);

        assert_eq!(
            changeset.new_nodes().len(),
            COUNT,
            "replacing an add queues no second add",
        );
        assert_eq!(
            changeset.apply_to(&[]),
            replaced,
            "the later add wins at the earlier add's position",
        );
        assert!(
            !changeset.remove(stale_id),
            "the replaced add's id is stale and removes nothing",
        );
        assert!(
            changeset.remove(replacement_id),
            "the replacement add is removed by its own id",
        );

        let remaining: Vec<Node<Payload>> = expected
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != 7)
            .map(|(_, item)| item.clone())
            .collect();

        assert_eq!(
            changeset.new_nodes().len(),
            COUNT - 1,
            "removing the replacement add queues no further add",
        );
        assert_eq!(
            changeset.apply_to(&[]),
            remaining,
            "removing the replacement leaves the other adds in order",
        );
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
    fn a_drained_element_rejoins_the_order_at_the_end() {
        let mut changeset = NodeChangeset::<Payload>::new();
        let first = changeset.position_change("a", Point { x: 1.0, y: 1.0 });
        changeset.position_change("b", Point { x: 2.0, y: 2.0 });
        assert!(changeset.remove(first), "the queued change is removable");

        // `a` left the order with its queue; the next change appends it once.
        changeset.selection_change("a", true);

        let order = changeset
            .iter()
            .map(|change| change.element_id().to_owned())
            .collect::<Vec<_>>();

        assert_eq!(
            order,
            ["b", "a"],
            "a drained element rejoins the order at the end, without a duplicate",
        );
    }

    #[test]
    fn a_partially_removed_element_keeps_its_order_position() {
        let mut changeset = NodeChangeset::<Payload>::new();
        changeset.selection_change("a", true);
        let stale = changeset.selection_change("a", false);
        changeset.selection_change("b", true);
        assert!(changeset.remove(stale), "the queued change is removable");

        let order = changeset
            .iter()
            .map(|change| change.element_id().to_owned())
            .collect::<Vec<_>>();

        assert_eq!(
            order,
            ["a", "b"],
            "an element with changes left keeps its order position",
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
    fn cleared_patch_fields_write_the_empty_value() {
        let nodes = vec![Node {
            parent_id: Some("p".into()),
            hidden: true,
            width: Some(10.0),
            ..node("a", 0.0, 0.0)
        }];
        let changes = vec![NodeChange::Update {
            id: "a".into(),
            patch: NodePatch {
                parent_id: PatchField::Clear,
                hidden: PatchField::Clear,
                width: PatchField::Clear,
                selected: PatchField::Keep,
                ..NodePatch::default()
            },
        }];

        let (via_changeset, via_legacy) = apply_nodes_both(&nodes, &changes);

        assert_eq!(via_changeset[0].parent_id, None, "an optional field clears");
        assert!(!via_changeset[0].hidden, "a flag clears to false");
        assert_eq!(via_changeset[0].width, None, "a size clears to None");
        assert!(!via_changeset[0].selected, "a kept field is untouched");
        assert_eq!(via_legacy, via_changeset);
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

        let applied = changeset.apply_to(&nodes);
        assert_eq!(
            applied
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            ["a", "c", "b", "d"],
            "an add inserts at its index, clamped to the list's length",
        );
        assert_eq!(
            changeset.apply_to_owned(nodes.clone()),
            applied,
            "the owned apply inserts at the same indices",
        );

        let mut first = NodeChangeset::<Payload>::new();
        first.add(NodeChange::Add {
            id: "c".into(),
            item: node("c", 0.0, 0.0),
            index: Some(0),
        });
        let applied = first.apply_to(&nodes);
        assert_eq!(
            applied
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            ["c", "a", "b"],
            "index zero inserts at the front",
        );
        assert_eq!(
            first.apply_to_owned(nodes),
            applied,
            "the owned apply inserts index zero at the front too",
        );
    }
}
