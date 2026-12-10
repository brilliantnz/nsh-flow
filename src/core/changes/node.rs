//! Node changes: queued variants, partial updates, and the batch queue.

use super::changeset::{Changeset, Structural};
use super::{DimensionAttribute, ElementChange, PatchField};
use crate::core::edges::FlowPosition;
use crate::core::elements::{ElementData, Node, NodeExtent, Size};
use crate::core::viewport::Point;

mod changeset;

pub use changeset::*;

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
///
/// Fields are tri-state: `Keep` leaves the value, `Set` writes it, and
/// `Clear` writes the field's empty value (`None` for an optional field,
/// `false` for a flag, the default for a spec).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NodePatch<T> {
    /// Position to write in flow coordinates; `Clear` writes the origin.
    pub position: PatchField<Point>,

    /// Dragging flag to write, when set.
    pub dragging: PatchField<bool>,

    /// Selection flag to write, when set.
    pub selected: PatchField<bool>,

    /// Explicit width to write, when set.
    pub width: PatchField<f64>,

    /// Explicit height to write, when set.
    pub height: PatchField<f64>,

    /// Measured size to write, when set.
    pub measured: PatchField<Size>,

    /// Payload to write, when set.
    pub data: Option<T>,

    /// Hidden flag to write, when set.
    pub hidden: PatchField<bool>,

    /// Connection gate to write, when set.
    pub connectable: PatchField<bool>,

    /// Selection gate to write, when set.
    pub selectable: PatchField<bool>,

    /// Delete gate to write, when set.
    pub deletable: PatchField<bool>,

    /// Focus gate to write, when set.
    pub focusable: PatchField<bool>,

    /// Resizing flag to write, when set.
    pub resizing: PatchField<bool>,

    /// Paint order to write, when set.
    pub z_index: PatchField<i32>,

    /// Fallback source handle side to write, when set.
    pub source_position: PatchField<FlowPosition>,

    /// Fallback target handle side to write, when set.
    pub target_position: PatchField<FlowPosition>,

    /// Accessible name to write, when set.
    pub aria_label: PatchField<String>,

    /// Accessible role override to write, when set.
    pub aria_role: PatchField<String>,

    /// Parent node id to write, when set.
    pub parent_id: PatchField<String>,

    /// Position extent to write, when set.
    pub extent: PatchField<NodeExtent>,

    /// Whether the node grows its parent, when set.
    pub expand_parent: PatchField<bool>,

    /// Position origin to write, when set.
    pub origin: PatchField<Point>,

    /// Pre-measurement width to write, when set.
    pub initial_width: PatchField<f64>,

    /// Pre-measurement height to write, when set.
    pub initial_height: PatchField<f64>,
}

impl<T: PartialEq + Default> NodePatch<T> {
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

/// Applies a flat slice of node changes, the way a changeset does.
#[cfg(test)]
#[must_use = "the new node list is returned; the input is unchanged"]
pub(crate) fn apply_node_changes<T: ElementData>(
    nodes: &[Node<T>],
    changes: &[NodeChange<T>],
) -> Vec<Node<T>> {
    let mut queue = Changeset::new();
    queue.add_all(changes.iter().cloned());

    queue.apply_to(nodes)
}

/// Applies a flat slice of node changes to an owned node list.
#[must_use = "the new node list is returned"]
pub(crate) fn apply_node_changes_owned<T: ElementData>(
    nodes: Vec<Node<T>>,
    changes: &[NodeChange<T>],
) -> Vec<Node<T>> {
    let mut queue = Changeset::new();
    queue.add_all(changes.iter().cloned());

    queue.apply_to_owned(nodes)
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
                patch
                    .position
                    .write_required(&mut element.position, Point::default());
                patch.dragging.write_required(&mut element.dragging, false);
                patch.selected.write_required(&mut element.selected, false);
                patch.width.write_optional(&mut element.width);
                patch.height.write_optional(&mut element.height);
                patch.measured.write_optional(&mut element.measured);

                if let Some(data) = &patch.data {
                    element.data = data.clone();
                }

                patch.hidden.write_required(&mut element.hidden, false);
                patch.connectable.write_optional(&mut element.connectable);
                patch.selectable.write_optional(&mut element.selectable);
                patch.deletable.write_optional(&mut element.deletable);
                patch.focusable.write_optional(&mut element.focusable);
                patch.resizing.write_required(&mut element.resizing, false);
                patch.z_index.write_optional(&mut element.z_index);
                patch
                    .source_position
                    .write_optional(&mut element.source_position);
                patch
                    .target_position
                    .write_optional(&mut element.target_position);
                patch.aria_role.write_optional(&mut element.aria_role);
                patch.aria_label.write_optional(&mut element.aria_label);
                patch.parent_id.write_optional(&mut element.parent_id);
                patch.extent.write_optional(&mut element.extent);
                patch
                    .expand_parent
                    .write_required(&mut element.expand_parent, false);
                patch.origin.write_optional(&mut element.origin);
                patch
                    .initial_width
                    .write_optional(&mut element.initial_width);
                patch
                    .initial_height
                    .write_optional(&mut element.initial_height);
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
    use crate::core::changes::edge::{EdgeChange, EdgeChangeset, apply_edge_changes};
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

        let via_changeset = changeset.apply_to(nodes);
        let via_owned = changeset.apply_to_owned(nodes.to_vec());
        assert_eq!(
            via_owned, via_changeset,
            "the owned apply must match the borrowed apply",
        );

        (via_changeset, apply_node_changes(nodes, changes))
    }

    pub(crate) fn apply_edges_both(
        edges: &[Edge<Payload>],
        changes: &[EdgeChange<Payload>],
    ) -> (Vec<Edge<Payload>>, Vec<Edge<Payload>>) {
        let mut changeset = EdgeChangeset::<Payload>::new();
        changeset.add_all(changes.iter().cloned());

        let via_changeset = changeset.apply_to(edges);
        let via_owned = changeset.apply_to_owned(edges.to_vec());
        assert_eq!(
            via_owned, via_changeset,
            "the owned apply must match the borrowed apply",
        );

        (via_changeset, apply_edge_changes(edges, changes))
    }

    #[test]
    fn node_patch_is_empty_only_when_default() {
        assert!(
            NodePatch::<Payload>::default().is_empty(),
            "default patch was not empty"
        );

        let patch = NodePatch::<Payload> {
            initial_height: 42.0.into(),
            ..Default::default()
        };

        assert!(
            !patch.is_empty(),
            "patch with initial_height set was empty: {patch:?}"
        );

        let patch = NodePatch::<Payload> {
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
