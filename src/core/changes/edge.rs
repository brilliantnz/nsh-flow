//! Edge changes: queued variants, partial updates, and the batch queue.

use super::ElementChange;
use super::changeset::{Changeset, Structural};
use crate::core::edges::{MarkerSpec, PathKind, PathOptions};
use crate::core::elements::{Edge, ElementData};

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

impl<T: PartialEq + Default> EdgePatch<T> {
    /// Whether this patch sets no field.
    ///
    /// Comparing against the default keeps the check complete when a field is
    /// added: a new field makes the derived equality differ, so it cannot be
    /// forgotten here.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

/// Applies a flat slice of edge changes, the way a changeset does.
#[cfg(test)]
#[must_use = "the new edge list is returned; the input is unchanged"]
pub(crate) fn apply_edge_changes<T: ElementData>(
    edges: &[Edge<T>],
    changes: &[EdgeChange<T>],
) -> Vec<Edge<T>> {
    let mut queue = Changeset::new();
    queue.add_all(changes.iter().cloned());

    queue.apply_to(edges)
}

/// Applies a flat slice of edge changes to an owned edge list.
#[must_use = "the new edge list is returned"]
pub(crate) fn apply_edge_changes_owned<T: ElementData>(
    edges: Vec<Edge<T>>,
    changes: &[EdgeChange<T>],
) -> Vec<Edge<T>> {
    let mut queue = Changeset::new();
    queue.add_all(changes.iter().cloned());

    queue.apply_to_owned(edges)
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

    /// Applies the batch to owned `edges`, returning a new list.
    ///
    /// The same result as [`Self::apply_to`], but unchanged edges are moved
    /// instead of cloned.
    ///
    /// # Panics
    ///
    /// A change that panics (a custom payload merge, say) unwinds with the
    /// consumed edges dropped.
    #[must_use = "the new edge list is returned; the input is consumed"]
    pub fn apply_to_owned(&self, edges: Vec<Edge<T>>) -> Vec<Edge<T>> {
        self.queue.apply_to_owned(edges)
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
    use super::super::node::tests::{Payload, apply_edges_both, edge};
    use super::*;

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
        assert_eq!(
            changeset.apply_to_owned(edges),
            updated,
            "the owned apply writes the same update",
        );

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

    #[test]
    fn edge_patch_is_empty_only_when_default() {
        assert!(
            EdgePatch::<Payload>::default().is_empty(),
            "default patch was not empty"
        );

        let patch = EdgePatch::<Payload> {
            label_bg_radius: Some(4.0),
            ..Default::default()
        };

        assert!(
            !patch.is_empty(),
            "patch with label_bg_radius set was empty: {patch:?}"
        );

        let patch = EdgePatch::<Payload> {
            data: Some(Payload {
                label: "x".to_owned(),
                value: Some(1),
            }),
            ..Default::default()
        };

        assert!(
            !patch.is_empty(),
            "patch with data set was empty: {patch:?}"
        );
    }
}
