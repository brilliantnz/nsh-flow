//! Element data model for the flow graph.
//!
//! Nodes and edges are generic over a data payload implementing
//! [`ElementData`](crate::core::elements::ElementData), so changes can describe
//! partial data updates without tying the core to a single payload type.

use crate::core::edges::{FlowPosition, MarkerSpec, PathKind, PathOptions};
use crate::core::viewport::{Point, Rect};

/// Width and height in flow coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    /// Extent along the flow x-axis.
    pub width: f64,

    /// Extent along the flow y-axis.
    pub height: f64,
}

/// Where a node's position may be clamped.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NodeExtent {
    /// The node stays inside its parent's box; a parentless node keeps its
    /// position, and a node that expands its parent is never clamped.
    Parent,

    /// The node stays inside this flow-space rectangle.
    Rect(Rect),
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
#[expect(
    clippy::struct_excessive_bools,
    reason = "the reference node payload has independent flags"
)]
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

    /// Whether the node is left out of paint, hit testing and focus stops.
    pub hidden: bool,

    /// Per-node connection gate; absent follows the view's `nodes_connectable`.
    pub connectable: Option<bool>,

    /// Per-node selection gate; absent follows `elements_selectable`.
    pub selectable: Option<bool>,

    /// Whether the delete key removes this node (default: true).
    pub deletable: Option<bool>,

    /// Whether the node is a keyboard focus stop; absent follows
    /// `nodes_focusable`.
    pub focusable: Option<bool>,

    /// Explicit paint order. `manual` mode uses it as given; `basic` and
    /// `auto` add 1000 when the item is selected and elevation is on.
    pub z_index: Option<i32>,

    /// Fallback source handle side for edges that name no handle.
    pub source_position: Option<FlowPosition>,

    /// Fallback target handle side for edges that name no handle.
    pub target_position: Option<FlowPosition>,

    /// Accessible name override; absent uses the label.
    pub aria_label: Option<String>,

    /// Accessible role override, as the platform role's name.
    pub aria_role: Option<String>,

    /// App-defined node kind, selecting the component that renders it;
    /// `input`, `output` and `group` also pick the built-in box's shape.
    pub kind: Option<String>,

    /// Per-node drag gate; absent follows the view's `nodes_draggable`.
    pub draggable: Option<bool>,

    /// The node this one is placed inside; its position is then relative to
    /// the parent's box.
    pub parent_id: Option<String>,

    /// Where the node's position is clamped, when it is clamped.
    pub extent: Option<NodeExtent>,

    /// Whether the parent's box grows to hold this node's box.
    pub expand_parent: bool,

    /// The fraction of the node's own size its position refers to, overriding
    /// the view's node origin.
    pub origin: Option<Point>,

    /// Width used before measurement, in flow coordinates.
    pub initial_width: Option<f64>,

    /// Height used before measurement, in flow coordinates.
    pub initial_height: Option<f64>,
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
            hidden: false,
            connectable: None,
            selectable: None,
            deletable: None,
            focusable: None,
            z_index: None,
            source_position: None,
            target_position: None,
            aria_label: None,
            aria_role: None,
            kind: None,
            draggable: None,
            parent_id: None,
            extent: None,
            expand_parent: false,
            origin: None,
            initial_width: None,
            initial_height: None,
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

    /// Whether the edge is left out of paint, hit testing and focus stops.
    pub hidden: bool,

    /// Per-edge selection gate; absent follows `elements_selectable`.
    pub selectable: Option<bool>,

    /// Whether the delete key removes this edge (default: true).
    pub deletable: Option<bool>,

    /// Whether the edge is a keyboard focus stop; absent follows
    /// `edges_focusable`.
    pub focusable: Option<bool>,

    /// Per-edge reconnect gate; absent follows `edges_reconnectable`.
    pub reconnectable: Option<bool>,

    /// Hit width override in flow points; absent uses the view prop.
    pub interaction_width: Option<f64>,

    /// Explicit paint order. `manual` mode uses it as given; `basic` and
    /// `auto` add 1000 when the item is selected and elevation is on.
    pub z_index: Option<i32>,

    /// Whether the stroke marches with dashes.
    pub animated: bool,

    /// Accessible name override; absent uses the label or id.
    pub aria_label: Option<String>,

    /// Accessible role override, as the platform role's name.
    pub aria_role: Option<String>,

    /// App-defined edge type name, selecting the renderer that draws the
    /// edge's content. The route kind is separate.
    pub edge_type: Option<String>,

    /// Text label; absent falls back to `data.label`.
    pub label: Option<String>,

    /// Whether the label paints a background box; absent uses the reference
    /// default (true).
    pub label_show_bg: Option<bool>,

    /// Label background padding in flow points.
    pub label_bg_padding: Option<f64>,

    /// Label background corner radius in flow points.
    pub label_bg_radius: Option<f64>,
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
            hidden: false,
            selectable: None,
            deletable: None,
            focusable: None,
            reconnectable: None,
            interaction_width: None,
            z_index: None,
            animated: false,
            aria_label: None,
            aria_role: None,
            edge_type: None,
            label: None,
            label_show_bg: None,
            label_bg_padding: None,
            label_bg_radius: None,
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
