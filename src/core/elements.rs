//! Element data model for the flow graph.
//!
//! Nodes and edges are generic over a data payload implementing
//! [`ElementData`](crate::core::elements::ElementData), so changes can describe
//! partial data updates without tying the core to a single payload type.

use crate::core::edges::{MarkerSpec, PathKind, PathOptions};
use crate::core::viewport::Point;

/// Width and height in flow coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    /// Extent along the flow x-axis.
    pub width: f64,

    /// Extent along the flow y-axis.
    pub height: f64,
}

/// Data payload of a node or edge that supports partial updates.
pub trait ElementData: Clone {
    /// Returns a new value combining this one with `patch`; the
    /// implementation decides which parts of `patch` count as set.
    #[must_use = "merging returns a new payload and leaves both inputs unchanged"]
    fn merge(&self, patch: &Self) -> Self;
}

impl ElementData for () {
    fn merge(&self, _patch: &Self) -> Self {}
}

/// A node in the flow graph, generic over its data payload.
#[derive(Debug, Clone, PartialEq)]
pub struct Node<T> {
    /// Stable identifier used by changes to refer to this node.
    pub id: String,

    /// Position of the node's top-left corner in flow coordinates.
    pub position: Point,

    /// Caller-defined payload carried by this node.
    pub data: T,

    /// Whether the node is currently selected.
    pub selected: bool,

    /// Whether the node is currently being dragged.
    pub dragging: bool,

    /// Whether a resize gesture is currently changing the node.
    pub resizing: bool,

    /// Last measured size in flow coordinates, when known.
    pub measured: Option<Size>,

    /// Explicit width in flow coordinates, when set.
    pub width: Option<f64>,

    /// Explicit height in flow coordinates, when set.
    pub height: Option<f64>,
}

impl<T: Default> Default for Node<T> {
    fn default() -> Self {
        Self {
            id: String::new(),
            position: Point { x: 0.0, y: 0.0 },
            data: T::default(),
            selected: false,
            dragging: false,
            resizing: false,
            measured: None,
            width: None,
            height: None,
        }
    }
}

/// An edge in the flow graph, generic over its data payload.
#[derive(Debug, Clone, PartialEq)]
pub struct Edge<T> {
    /// Stable identifier used by changes to refer to this edge.
    pub id: String,

    /// Identifier of the node this edge starts at.
    pub source: String,

    /// Identifier of the node this edge ends at.
    pub target: String,

    /// Identifier of the source handle, when one is specified.
    pub source_handle: Option<String>,

    /// Identifier of the target handle, when one is specified.
    pub target_handle: Option<String>,

    /// Caller-defined payload carried by this edge.
    pub data: T,

    /// How the edge is routed; absent uses the view's default edge options,
    /// then bezier.
    pub kind: Option<PathKind>,

    /// The route's options; each applies only to the kinds that use it.
    pub path_options: PathOptions,

    /// The marker drawn at the source end, when set.
    pub marker_start: Option<MarkerSpec>,

    /// The marker drawn at the target end, when set.
    pub marker_end: Option<MarkerSpec>,

    /// Whether the edge is currently selected.
    pub selected: bool,
}

impl<T: Default> Default for Edge<T> {
    fn default() -> Self {
        Self {
            id: String::new(),
            source: String::new(),
            target: String::new(),
            source_handle: None,
            target_handle: None,
            data: T::default(),
            kind: None,
            path_options: PathOptions::default(),
            marker_start: None,
            marker_end: None,
            selected: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_empty() {
        let node = Node::<()>::default();

        assert_eq!(node.id, "", "default node id was {:?}", node.id);
        assert_eq!(
            node.position,
            Point { x: 0.0, y: 0.0 },
            "default node position was {:?}",
            node.position
        );
        assert!(
            !node.selected,
            "default node selected was {}",
            node.selected
        );
        assert!(
            !node.dragging,
            "default node dragging was {}",
            node.dragging
        );
        assert!(
            !node.resizing,
            "default node resizing was {}",
            node.resizing
        );
        assert_eq!(
            node.measured, None,
            "default node measured was {:?}",
            node.measured
        );
        assert_eq!(node.width, None, "default node width was {:?}", node.width);
        assert_eq!(
            node.height, None,
            "default node height was {:?}",
            node.height
        );

        let edge = Edge::<()>::default();

        assert_eq!(edge.id, "", "default edge id was {:?}", edge.id);
        assert_eq!(edge.source, "", "default edge source was {:?}", edge.source);
        assert_eq!(edge.target, "", "default edge target was {:?}", edge.target);
        assert_eq!(
            edge.source_handle, None,
            "default edge source handle was {:?}",
            edge.source_handle
        );
        assert_eq!(
            edge.target_handle, None,
            "default edge target handle was {:?}",
            edge.target_handle
        );
        assert!(
            !edge.selected,
            "default edge selected was {}",
            edge.selected
        );
    }

    #[test]
    fn unit_payload_merge_is_a_no_op() {
        assert_eq!(
            <() as ElementData>::merge(&(), &()),
            (),
            "unit merge changed the payload"
        );
    }
}
