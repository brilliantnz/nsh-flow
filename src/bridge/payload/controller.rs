//! Controller payloads read and written through the bridge.
//!
//! Author/read node and edge shapes, partial patches, deletion results
//! and save snapshots, with the conversions and label helpers they use.

use nsh_core::JsonValue;
use nsh_core::prelude::*;

use crate::core::changes::{EdgePatch, NodePatch};
use crate::core::edges::{FlowPosition, MarkerSpec, PathOptions};
use crate::core::elements::{Edge, Node, NodeExtent};
use crate::core::viewport::{Point, Viewport};

use super::super::enums::{EdgeKind, HandleSide};
use super::super::options::{EdgeMarker, EdgePathOptions};
use super::render::{EdgeRender, NodeRender};

/// A node as apps author and read it: position, optional explicit size,
/// selection flag, optional label, and arbitrary JSON data.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[cfg_attr(test, derive(Default))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the reference node payload has independent flags"
)]
pub struct ControllerNode {
    /// Stable node identifier, used by edges to refer to this node.
    pub id: String,

    /// Horizontal position of the node's top-left corner in flow coordinates.
    pub x: f64,

    /// Vertical position of the node's top-left corner in flow coordinates.
    pub y: f64,

    /// Explicit width in flow points; the fallback node size applies when unset.
    pub width: Option<f64>,

    /// Explicit height in flow points; the fallback node size applies when unset.
    pub height: Option<f64>,

    /// Whether the node is selected.
    pub selected: bool,

    /// Display label the controller keeps beside the core node's data.
    pub label: Option<String>,

    /// Per-node drag override, kept beside the core node like the label:
    /// `Some(true)` always drags, `Some(false)` never drags, and `None`
    /// follows the view's `nodes_draggable` prop.
    pub draggable: Option<bool>,

    /// The node's kind, matching the reference's node `type`: a free-form
    /// string connection rules may restrict. `input`, `output` and `group`
    /// also pick the built-in box's shape when no renderer draws the node.
    pub kind: Option<String>,

    /// Arbitrary JSON carried with the node; absent is `null`.
    #[prop(default)]
    pub data: JsonValue,

    /// Whether the node is left out of paint, hit testing and focus stops.
    #[prop(default)]
    pub hidden: bool,

    /// Per-node connection gate; absent follows `nodes_connectable`.
    pub connectable: Option<bool>,

    /// Per-node selection gate; absent follows `elements_selectable`.
    pub selectable: Option<bool>,

    /// Whether the delete key removes this node (default: true).
    pub deletable: Option<bool>,

    /// Whether the node is a focus stop; absent follows `nodes_focusable`.
    pub focusable: Option<bool>,

    /// Whether the node is currently being dragged.
    #[prop(default)]
    pub dragging: bool,

    /// Whether a resize gesture is currently changing the node.
    #[prop(default)]
    pub resizing: bool,

    /// Explicit paint order. `manual` mode uses it as given; `basic` and
    /// `auto` add 1000 when the item is selected and elevation is on.
    pub z_index: Option<i32>,

    /// Fallback source handle side for edges that name no handle.
    pub source_position: Option<HandleSide>,

    /// Fallback target handle side for edges that name no handle.
    pub target_position: Option<HandleSide>,

    /// Accessible name override; absent uses the label.
    pub aria_label: Option<String>,

    /// Accessible role override (`group`, `list`, `listitem`, `region`,
    /// `button`); absent keeps the built-in role.
    pub aria_role: Option<String>,

    /// The node this one is placed inside; `x` and `y` are then relative to
    /// the parent's box.
    pub parent_id: Option<String>,

    /// Where the node's position is clamped.
    pub extent: Option<NodeExtent>,

    /// Whether the parent's box grows to hold this node.
    #[prop(default)]
    pub expand_parent: bool,

    /// The fraction of its own size the node's `x` and `y` refer to.
    pub origin: Option<Point>,

    /// Width used before measurement, in flow points.
    pub initial_width: Option<f64>,

    /// Height used before measurement, in flow points.
    pub initial_height: Option<f64>,
}

impl From<ControllerNode> for Node<JsonValue> {
    fn from(node: ControllerNode) -> Self {
        let data = match node.label {
            Some(label) if !label.is_empty() && data_label(&node.data).is_none() => {
                with_data_label(node.data, &label)
            }
            _ => node.data,
        };

        Self {
            id: node.id,
            position: Point {
                x: node.x,
                y: node.y,
            },
            data,
            selected: node.selected,
            dragging: node.dragging,
            resizing: node.resizing,
            measured: None,
            width: node.width,
            height: node.height,
            hidden: node.hidden,
            connectable: node.connectable,
            selectable: node.selectable,
            deletable: node.deletable,
            focusable: node.focusable,
            z_index: node.z_index,
            source_position: node.source_position.map(FlowPosition::from),
            target_position: node.target_position.map(FlowPosition::from),
            aria_label: node.aria_label,
            aria_role: node.aria_role,
            kind: node.kind,
            draggable: node.draggable,
            parent_id: node.parent_id,
            extent: node.extent,
            expand_parent: node.expand_parent,
            origin: node.origin,
            initial_width: node.initial_width,
            initial_height: node.initial_height,
        }
    }
}

impl From<NodeRender> for ControllerNode {
    fn from(node: NodeRender) -> Self {
        Self {
            id: node.id,
            x: node.x,
            y: node.y,
            width: node.width,
            height: node.height,
            selected: node.selected,
            label: Some(node.label),
            draggable: node.draggable,
            kind: node.kind,
            data: node.data,
            hidden: node.hidden,
            connectable: node.connectable,
            selectable: node.selectable,
            deletable: node.deletable,
            focusable: node.focusable,
            dragging: node.dragging,
            resizing: node.resizing,
            z_index: node.z_index,
            source_position: node.source_position,
            target_position: node.target_position,
            aria_label: node.aria_label,
            aria_role: node.aria_role,
            parent_id: node.parent_id,
            extent: node.extent,
            expand_parent: node.expand_parent,
            origin: node.origin,
            initial_width: node.initial_width,
            initial_height: node.initial_height,
        }
    }
}

impl From<&NodeRender> for Node<JsonValue> {
    fn from(node: &NodeRender) -> Self {
        let data = if !node.label.is_empty() && data_label(&node.data).is_none() {
            with_data_label(node.data.clone(), &node.label)
        } else {
            node.data.clone()
        };

        Self {
            id: node.id.clone(),
            position: Point {
                x: node.x,
                y: node.y,
            },
            data,
            selected: node.selected,
            dragging: node.dragging,
            resizing: node.resizing,
            measured: None,
            width: node.width,
            height: node.height,
            hidden: node.hidden,
            connectable: node.connectable,
            selectable: node.selectable,
            deletable: node.deletable,
            focusable: node.focusable,
            z_index: node.z_index,
            source_position: node.source_position.map(FlowPosition::from),
            target_position: node.target_position.map(FlowPosition::from),
            aria_label: node.aria_label.clone(),
            aria_role: node.aria_role.clone(),
            kind: node.kind.clone(),
            draggable: node.draggable,
            parent_id: node.parent_id.clone(),
            extent: node.extent,
            expand_parent: node.expand_parent,
            origin: node.origin,
            initial_width: node.initial_width,
            initial_height: node.initial_height,
        }
    }
}

impl From<Node<JsonValue>> for ControllerNode {
    fn from(node: Node<JsonValue>) -> Self {
        let label = data_label(&node.data);

        Self {
            id: node.id,
            x: node.position.x,
            y: node.position.y,
            width: node.width,
            height: node.height,
            selected: node.selected,
            label,
            draggable: node.draggable,
            kind: node.kind,
            data: node.data,
            hidden: node.hidden,
            connectable: node.connectable,
            selectable: node.selectable,
            deletable: node.deletable,
            focusable: node.focusable,
            dragging: node.dragging,
            resizing: node.resizing,
            z_index: node.z_index,
            source_position: node.source_position.map(HandleSide::from),
            target_position: node.target_position.map(HandleSide::from),
            aria_label: node.aria_label,
            aria_role: node.aria_role,
            parent_id: node.parent_id,
            extent: node.extent,
            expand_parent: node.expand_parent,
            origin: node.origin,
            initial_width: node.initial_width,
            initial_height: node.initial_height,
        }
    }
}

/// A node's `data.label` string, when it is non-empty.
pub(crate) fn data_label(data: &JsonValue) -> Option<String> {
    data.get("label")
        .and_then(JsonValue::as_str)
        .filter(|label| !label.is_empty())
        .map(str::to_owned)
}

/// `data` with its `label` key set to `label`.
///
/// A null payload becomes an object; a payload that is not an object keeps
/// its value, because a JSON scalar has no keys to add.
#[expect(
    clippy::default_trait_access,
    reason = "serde_json's map type is not nameable from this crate"
)]
pub(crate) fn with_data_label(data: JsonValue, label: &str) -> JsonValue {
    let mut value = match data {
        JsonValue::Object(object) => JsonValue::Object(object),
        JsonValue::Null => JsonValue::Object(Default::default()),
        other => return other,
    };

    if let Some(object) = value.as_object_mut() {
        object.insert("label".to_owned(), JsonValue::from(label));
    }

    value
}

/// The core side for a TSX handle side.
/// An edge as apps author and read it.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct ControllerEdge {
    /// Stable edge identifier.
    pub id: String,

    /// Identifier of the node the edge leaves.
    pub source: String,

    /// Identifier of the node the edge reaches.
    pub target: String,

    /// Identifier of the source handle, when one is specified.
    pub source_handle: Option<String>,

    /// Identifier of the target handle, when one is specified.
    pub target_handle: Option<String>,

    /// Whether the edge is selected.
    pub selected: bool,

    /// How the edge is routed; absent uses the view's defaults, then bezier.
    pub kind: Option<EdgeKind>,

    /// The route's options; absent uses the view's defaults, then the
    /// reference defaults.
    pub path_options: Option<EdgePathOptions>,

    /// The marker drawn at the source end; absent uses the view's default.
    pub marker_start: Option<EdgeMarker>,

    /// The marker drawn at the target end; absent uses the view's default.
    pub marker_end: Option<EdgeMarker>,

    /// Arbitrary JSON carried with the edge; absent is `null`.
    #[prop(default)]
    pub data: JsonValue,

    /// Text label; absent falls back to `data.label`.
    pub label: Option<String>,

    /// Whether the label paints a background box; absent uses the default.
    pub label_show_bg: Option<bool>,

    /// Label background padding in flow points.
    pub label_bg_padding: Option<f64>,

    /// Label background corner radius in flow points.
    pub label_bg_radius: Option<f64>,

    /// Whether the edge is left out of paint, hit testing and focus stops.
    #[prop(default)]
    pub hidden: bool,

    /// Per-edge selection gate; absent uses the edge defaults, then
    /// `elements_selectable`.
    pub selectable: Option<bool>,

    /// Whether the delete key removes this edge; absent uses the edge
    /// defaults, then true.
    pub deletable: Option<bool>,

    /// Whether the edge is a focus stop; absent uses `edges_focusable`.
    pub focusable: Option<bool>,

    /// Per-edge reconnect gate; absent uses `edges_reconnectable`.
    pub reconnectable: Option<bool>,

    /// Hit width override in flow points; absent uses the view prop.
    pub interaction_width: Option<f64>,

    /// Explicit paint order. `manual` mode uses it as given; `basic` and
    /// `auto` add 1000 when the item is selected and elevation is on.
    pub z_index: Option<i32>,

    /// Whether the stroke marches with dashes. Defaults OR in: a
    /// `default_edge_options.animated = true` animates this edge even when
    /// this is false.
    #[prop(default)]
    pub animated: bool,

    /// Accessible name override; absent uses the label or id.
    pub aria_label: Option<String>,

    /// Accessible role override (`group`, `list`, `listitem`, `region`,
    /// `button`); absent keeps the built-in role.
    pub aria_role: Option<String>,

    /// App-defined edge type name, selecting the renderer that draws the
    /// edge's content. The route kind is separate.
    pub edge_type: Option<String>,
}

impl From<ControllerEdge> for Edge<JsonValue> {
    fn from(edge: ControllerEdge) -> Self {
        Self {
            id: edge.id,
            source: edge.source,
            target: edge.target,
            source_handle: edge.source_handle,
            target_handle: edge.target_handle,
            data: edge.data,
            selected: edge.selected,
            kind: edge.kind.map(Into::into),
            path_options: edge.path_options.map_or_default(PathOptions::from),
            marker_start: edge.marker_start.map(MarkerSpec::from),
            marker_end: edge.marker_end.map(MarkerSpec::from),
            hidden: edge.hidden,
            selectable: edge.selectable,
            deletable: edge.deletable,
            focusable: edge.focusable,
            reconnectable: edge.reconnectable,
            interaction_width: edge.interaction_width,
            z_index: edge.z_index,
            animated: edge.animated,
            aria_label: edge.aria_label,
            aria_role: edge.aria_role,
            edge_type: edge.edge_type,
            label: edge.label,
            label_show_bg: edge.label_show_bg,
            label_bg_padding: edge.label_bg_padding,
            label_bg_radius: edge.label_bg_radius,
        }
    }
}

impl From<EdgeRender> for ControllerEdge {
    fn from(edge: EdgeRender) -> Self {
        Self {
            id: edge.id,
            source: edge.source,
            target: edge.target,
            source_handle: edge.source_handle,
            target_handle: edge.target_handle,
            selected: edge.selected,
            kind: edge.kind,
            path_options: edge.path_options,
            marker_start: edge.marker_start,
            marker_end: edge.marker_end,
            data: edge.data,
            label: edge.label,
            label_show_bg: edge.label_show_bg,
            label_bg_padding: edge.label_bg_padding,
            label_bg_radius: edge.label_bg_radius,
            hidden: edge.hidden,
            selectable: edge.selectable,
            deletable: edge.deletable,
            focusable: edge.focusable,
            reconnectable: edge.reconnectable,
            interaction_width: edge.interaction_width,
            z_index: edge.z_index,
            animated: edge.animated,
            aria_label: edge.aria_label,
            aria_role: edge.aria_role,
            edge_type: edge.edge_type,
        }
    }
}

impl From<&EdgeRender> for Edge<JsonValue> {
    fn from(edge: &EdgeRender) -> Self {
        let path_options = edge
            .path_options
            .as_ref()
            .map_or_default(|options| PathOptions {
                curvature: options.curvature,
                border_radius: options.border_radius,
                offset: options.offset,
                step_position: options.step_position,
                center: options.center,
            });

        let marker_start = edge.marker_start.as_ref().map(|marker| MarkerSpec {
            kind: marker.kind.into(),
            color: marker.color.clone(),
            width: marker.width,
            height: marker.height,
        });

        let marker_end = edge.marker_end.as_ref().map(|marker| MarkerSpec {
            kind: marker.kind.into(),
            color: marker.color.clone(),
            width: marker.width,
            height: marker.height,
        });

        Self {
            id: edge.id.clone(),
            source: edge.source.clone(),
            target: edge.target.clone(),
            source_handle: edge.source_handle.clone(),
            target_handle: edge.target_handle.clone(),
            data: edge.data.clone(),
            selected: edge.selected,
            kind: edge.kind.map(Into::into),
            path_options,
            marker_start,
            marker_end,
            hidden: edge.hidden,
            selectable: edge.selectable,
            deletable: edge.deletable,
            focusable: edge.focusable,
            reconnectable: edge.reconnectable,
            interaction_width: edge.interaction_width,
            z_index: edge.z_index,
            animated: edge.animated,
            aria_label: edge.aria_label.clone(),
            aria_role: edge.aria_role.clone(),
            edge_type: edge.edge_type.clone(),
            label: edge.label.clone(),
            label_show_bg: edge.label_show_bg,
            label_bg_padding: edge.label_bg_padding,
            label_bg_radius: edge.label_bg_radius,
        }
    }
}

impl From<Edge<JsonValue>> for ControllerEdge {
    fn from(edge: Edge<JsonValue>) -> Self {
        Self {
            id: edge.id,
            source: edge.source,
            target: edge.target,
            source_handle: edge.source_handle,
            target_handle: edge.target_handle,
            selected: edge.selected,
            kind: edge.kind.map(Into::into),
            path_options: if edge.path_options == PathOptions::default() {
                None
            } else {
                Some(EdgePathOptions::from(edge.path_options))
            },
            marker_start: edge.marker_start.map(EdgeMarker::from),
            marker_end: edge.marker_end.map(EdgeMarker::from),
            data: edge.data,
            label: edge.label,
            label_show_bg: edge.label_show_bg,
            label_bg_padding: edge.label_bg_padding,
            label_bg_radius: edge.label_bg_radius,
            hidden: edge.hidden,
            selectable: edge.selectable,
            deletable: edge.deletable,
            focusable: edge.focusable,
            reconnectable: edge.reconnectable,
            interaction_width: edge.interaction_width,
            z_index: edge.z_index,
            animated: edge.animated,
            aria_label: edge.aria_label,
            aria_role: edge.aria_role,
            edge_type: edge.edge_type,
        }
    }
}

/// Partial node update: each set field is written, unset fields stay.
///
/// A patch sets a field; it cannot clear one: `None` means "no write", and a
/// TSX `undefined` or `null` both decode to `None` (`JsValue for Option<T>`
/// treats nullish as absent). Clearing a node's `parent_id`, `extent`,
/// `origin` or initial size therefore takes a full write with
/// [`set_nodes`](crate::Controller::set_nodes), which replaces the list;
/// `update_node` only patches.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct ControllerNodePatch {
    /// Horizontal position to write, when set.
    pub x: Option<f64>,

    /// Vertical position to write, when set.
    pub y: Option<f64>,

    /// Explicit width to write, when set.
    pub width: Option<f64>,

    /// Explicit height to write, when set.
    pub height: Option<f64>,

    /// Selection flag to write, when set.
    pub selected: Option<bool>,

    /// Label to write into the node's `label` data key, when set; unset keeps
    /// the current label.
    pub label: Option<String>,

    /// Per-node drag override to write, when set; unset keeps the current
    /// override.
    pub draggable: Option<bool>,

    /// Node kind to write, when set; unset keeps the current kind.
    pub kind: Option<String>,

    /// Data payload to write, when set; it replaces the node's data.
    pub data: Option<JsonValue>,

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

    /// Dragging flag to write, when set.
    pub dragging: Option<bool>,

    /// Resizing flag to write, when set.
    pub resizing: Option<bool>,

    /// Paint order to write, when set.
    pub z_index: Option<i32>,

    /// Fallback source handle side to write, when set.
    pub source_position: Option<HandleSide>,

    /// Fallback target handle side to write, when set.
    pub target_position: Option<HandleSide>,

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

impl ControllerNodePatch {
    /// Builds the core patch, combining `x` and `y` over `origin` so a
    /// single-axis update keeps the other coordinate.
    pub(crate) fn into_node_patch(self, origin: Point) -> NodePatch<JsonValue> {
        let position = if self.x.is_none() && self.y.is_none() {
            None
        } else {
            Some(Point {
                x: self.x.unwrap_or(origin.x),
                y: self.y.unwrap_or(origin.y),
            })
        };

        NodePatch {
            position,
            dragging: self.dragging,
            selected: self.selected,
            width: self.width,
            height: self.height,
            measured: None,
            data: self.data,
            hidden: self.hidden,
            connectable: self.connectable,
            selectable: self.selectable,
            deletable: self.deletable,
            focusable: self.focusable,
            resizing: self.resizing,
            z_index: self.z_index,
            source_position: self.source_position.map(FlowPosition::from),
            target_position: self.target_position.map(FlowPosition::from),
            aria_label: self.aria_label,
            aria_role: self.aria_role,
            parent_id: self.parent_id,
            extent: self.extent,
            expand_parent: self.expand_parent,
            origin: self.origin,
            initial_width: self.initial_width,
            initial_height: self.initial_height,
        }
    }
}

/// Partial edge update: each set field is written, unset fields stay.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct ControllerEdgePatch {
    /// Source node id to write, when set.
    pub source: Option<String>,

    /// Target node id to write, when set.
    pub target: Option<String>,

    /// Source handle id to write, when set.
    pub source_handle: Option<String>,

    /// Target handle id to write, when set.
    pub target_handle: Option<String>,

    /// Selection flag to write, when set.
    pub selected: Option<bool>,

    /// Route to write, when set.
    pub kind: Option<EdgeKind>,

    /// Route options to write, when set; clearing them needs `Replace`.
    pub path_options: Option<EdgePathOptions>,

    /// Source marker to write, when set; clearing it needs `Replace`.
    pub marker_start: Option<EdgeMarker>,

    /// Target marker to write, when set; clearing it needs `Replace`.
    pub marker_end: Option<EdgeMarker>,

    /// Data payload to write, when set; it replaces the edge's data.
    pub data: Option<JsonValue>,

    /// Text label to write, when set.
    pub label: Option<String>,

    /// Label background flag to write, when set.
    pub label_show_bg: Option<bool>,

    /// Label background padding to write, when set.
    pub label_bg_padding: Option<f64>,

    /// Label background radius to write, when set.
    pub label_bg_radius: Option<f64>,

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

    /// App-defined edge type name, selecting the renderer that draws the
    /// edge's content. The route kind is separate.
    pub edge_type: Option<String>,
}

impl ControllerEdgePatch {
    /// Builds the core patch from the set fields.
    pub(crate) fn into_edge_patch(self) -> EdgePatch<JsonValue> {
        EdgePatch {
            source: self.source,
            target: self.target,
            source_handle: self.source_handle,
            target_handle: self.target_handle,
            selected: self.selected,
            kind: self.kind.map(Into::into),
            path_options: self.path_options.map(Into::into),
            marker_start: self.marker_start.map(Into::into),
            marker_end: self.marker_end.map(Into::into),
            data: self.data,
            hidden: self.hidden,
            selectable: self.selectable,
            deletable: self.deletable,
            focusable: self.focusable,
            reconnectable: self.reconnectable,
            interaction_width: self.interaction_width,
            z_index: self.z_index,
            animated: self.animated,
            aria_label: self.aria_label,
            aria_role: self.aria_role,
            edge_type: self.edge_type,
            label: self.label,
            label_show_bg: self.label_show_bg,
            label_bg_padding: self.label_bg_padding,
            label_bg_radius: self.label_bg_radius,
        }
    }
}

/// What a deletion removed.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct Deletion {
    /// Nodes that were removed, in graph order.
    pub deleted_nodes: Vec<ControllerNode>,

    /// Edges that were removed, in graph order.
    pub deleted_edges: Vec<ControllerEdge>,
}

/// Save/restore snapshot (reference `toObject` shape).
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct Snapshot {
    /// Every node, in graph order.
    pub nodes: Vec<ControllerNode>,

    /// Every edge, in graph order.
    pub edges: Vec<ControllerEdge>,

    /// The current viewport.
    pub viewport: Viewport,
}
