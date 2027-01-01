//! Render payloads drawn by the canvas: nodes, edges and drag events.
//!
//! The fallback node size and the flow-space bounds helper live here
//! with the node and edge shapes they describe.

use nsh_core::JsonValue;
use nsh_core::prelude::*;

use super::super::js::{Point, Rect};
use crate::core::elements::{NodeExtent, Size};

use super::super::enums::{EdgeKind, HandleSide};
use super::super::options::{EdgeMarker, EdgePathOptions};

/// The node payload passed to `render_node` and drawn by the fallback box.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[cfg_attr(test, derive(Default))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the reference node payload has independent flags"
)]
pub struct NodeRender {
    /// Stable node identifier, used by edges to refer to this node.
    pub id: String,

    /// Horizontal position of the node's top-left corner in flow coordinates.
    pub x: f64,

    /// Vertical position of the node's top-left corner in flow coordinates.
    pub y: f64,

    /// Explicit width in flow points; the initial width applies first, then
    /// the fallback width, when unset.
    pub width: Option<f64>,

    /// Explicit height in flow points; the initial height applies first, then
    /// the fallback height, when unset.
    pub height: Option<f64>,

    /// Text the fallback box shows, and the node's accessible name source.
    pub label: String,

    /// Whether the node is selected, which the box shows with its border.
    pub selected: bool,

    /// Per-node drag override: `Some(true)` always drags, `Some(false)` never
    /// drags, and `None` follows the view's `nodes_draggable` prop.
    pub draggable: Option<bool>,

    /// The node's kind, matching the reference's node `type`: a free-form
    /// string connection rules may restrict. `input`, `output` and `group`
    /// also pick the built-in box's shape when no renderer draws the node.
    pub kind: Option<String>,

    /// Arbitrary JSON payload shown to custom renderers; absent is `null`.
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
    /// `button`, `splitter`); absent keeps the built-in role.
    pub aria_role: Option<String>,

    /// The node this one is placed inside. Its `x` and `y` are then relative
    /// to the parent's box rather than to the flow origin.
    pub parent_id: Option<String>,

    /// Where the node's position is clamped: `'parent'` or a flow-space
    /// rectangle. Absent leaves it unclamped.
    pub extent: Option<NodeExtent>,

    /// Whether the parent's box grows to hold this node. A growing parent
    /// never moves and never clamps this node.
    #[prop(default)]
    pub expand_parent: bool,

    /// The fraction of its own size the node's `x` and `y` refer to,
    /// overriding the view's node origin. `{ x: 0.5, y: 0.5 }` centers it.
    pub origin: Option<Point>,

    /// Width used before measurement, in flow points.
    pub initial_width: Option<f64>,

    /// Height used before measurement, in flow points.
    pub initial_height: Option<f64>,
}

impl NodeRender {
    /// Creates a node at flow position (`x`, `y`) with the fallback box size.
    pub fn new(id: impl Into<String>, x: f64, y: f64, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            x,
            y,
            width: None,
            height: None,
            label: label.into(),
            selected: false,
            draggable: None,
            kind: None,
            data: JsonValue::Null,
            hidden: false,
            connectable: None,
            selectable: None,
            deletable: None,
            focusable: None,
            dragging: false,
            resizing: false,
            z_index: None,
            source_position: None,
            target_position: None,
            aria_label: None,
            aria_role: None,
            parent_id: None,
            extent: None,
            expand_parent: false,
            origin: None,
            initial_width: None,
            initial_height: None,
        }
    }
}

/// An edge rendered between two node ids.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct EdgeRender {
    /// Stable edge identifier.
    pub id: String,

    /// Identifier of the node the edge leaves.
    pub source: String,

    /// Identifier of the source handle, when one is specified.
    pub source_handle: Option<String>,

    /// Identifier of the node the edge reaches.
    pub target: String,

    /// Identifier of the target handle, when one is specified.
    pub target_handle: Option<String>,

    /// Whether the edge is selected; a selected edge shows its reconnect
    /// endpoints.
    #[prop(default)]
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
    /// `button`, `splitter`); absent keeps the built-in role.
    pub aria_role: Option<String>,

    /// App-defined edge type name, selecting the renderer that draws the
    /// edge's content. The route kind is separate.
    pub edge_type: Option<String>,
}

/// The nodes a drag gesture moves, as a single event payload.
///
/// A drag reports coarse start and stop payloads, never per-frame updates:
/// the node box follows the pointer natively and the final positions are
/// committed through the controller when the gesture ends.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct NodeDragEvent {
    /// The node the pointer pressed, at the gesture's start or end position.
    pub node: NodeRender,

    /// Every node the gesture moved, in graph order, including `node`.
    #[prop(ts = "NodeRender[]")]
    pub nodes: Vec<NodeRender>,
}

/// Fallback node box size in flow points when a node has no explicit size.
///
/// The default box is 150 by 56 flow points, matching the built-in node size
/// of the reference implementation.
pub const FALLBACK_NODE_SIZE: Size = Size {
    width: 150.0,
    height: 56.0,
};

/// The flow-space bounds of a render node: its position plus its
/// explicit-or-fallback size.
///
/// Painting, fitting, and handle placement all use this box so an edge
/// endpoint and its handle dot land at the same point.
#[must_use]
pub fn node_bounds(node: &NodeRender) -> Rect {
    let size = paint_node_size(node);

    Rect {
        x: node.x,
        y: node.y,
        width: size.width,
        height: size.height,
    }
}

/// The box a node paints and places at: its declared size, then its initial
/// size, then [`FALLBACK_NODE_SIZE`], per axis.
///
/// This is the view layer's policy. The sub-flow resolver has its own
/// measured-or-zero size and is not this box.
#[must_use]
pub(crate) fn paint_node_size(node: &NodeRender) -> Size {
    // Non-finite app-supplied sizes fall back per axis so paint and
    // geometry never see an infinite size; finite values, including
    // non-positive ones, pass through.
    Size {
        width: node
            .width
            .filter(|v| v.is_finite())
            .or_else(|| node.initial_width.filter(|v| v.is_finite()))
            .unwrap_or(FALLBACK_NODE_SIZE.width),
        height: node
            .height
            .filter(|v| v.is_finite())
            .or_else(|| node.initial_height.filter(|v| v.is_finite()))
            .unwrap_or(FALLBACK_NODE_SIZE.height),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_bounds_uses_explicit_size_per_axis() {
        let mut node = NodeRender::new("a", 10.0, 20.0, "A");
        assert_eq!(
            node_bounds(&node),
            Rect {
                x: 10.0,
                y: 20.0,
                width: FALLBACK_NODE_SIZE.width,
                height: FALLBACK_NODE_SIZE.height,
            },
            "an unsized node must take the fallback box",
        );

        node.width = Some(200.0);
        assert_eq!(
            node_bounds(&node),
            Rect {
                x: 10.0,
                y: 20.0,
                width: 200.0,
                height: FALLBACK_NODE_SIZE.height,
            },
            "an explicit width must win while the height keeps the fallback",
        );
    }

    #[test]
    fn node_bounds_falls_back_for_non_finite_sizes() {
        let mut node = NodeRender::new("a", 10.0, 20.0, "A");

        node.width = Some(f64::INFINITY);
        node.height = Some(f64::NEG_INFINITY);
        assert_eq!(
            node_bounds(&node),
            Rect {
                x: 10.0,
                y: 20.0,
                width: FALLBACK_NODE_SIZE.width,
                height: FALLBACK_NODE_SIZE.height,
            },
            "infinite sizes must fall back per axis",
        );

        node.width = Some(f64::NAN);
        node.height = Some(f64::NAN);
        assert_eq!(
            node_bounds(&node),
            Rect {
                x: 10.0,
                y: 20.0,
                width: FALLBACK_NODE_SIZE.width,
                height: FALLBACK_NODE_SIZE.height,
            },
            "NaN sizes with no finite initial size must fall back per axis",
        );
    }

    #[test]
    fn node_bounds_falls_through_non_finite_to_initial_size() {
        let mut node = NodeRender::new("a", 10.0, 20.0, "A");

        node.width = Some(f64::NAN);
        node.initial_width = Some(120.0);
        node.height = Some(f64::NAN);
        node.initial_height = Some(40.0);
        assert_eq!(
            node_bounds(&node),
            Rect {
                x: 10.0,
                y: 20.0,
                width: 120.0,
                height: 40.0,
            },
            "NaN sizes must fall through to the finite initial size",
        );

        node.width = Some(f64::INFINITY);
        node.height = Some(f64::NEG_INFINITY);
        assert_eq!(
            node_bounds(&node),
            Rect {
                x: 10.0,
                y: 20.0,
                width: 120.0,
                height: 40.0,
            },
            "infinite sizes must fall through to the finite initial size",
        );
    }

    #[test]
    fn node_bounds_passes_finite_sizes_through_unchanged() {
        let mut node = NodeRender::new("a", 10.0, 20.0, "A");

        node.width = Some(200.0);
        node.height = Some(80.0);
        assert_eq!(
            node_bounds(&node),
            Rect {
                x: 10.0,
                y: 20.0,
                width: 200.0,
                height: 80.0,
            },
            "finite sizes must pass through unchanged",
        );
    }
}
