//! Event payloads the canvas reports.

use nsh_core::prelude::*;

use super::js::{Point, Viewport};

use super::connection::Connection;
use super::enums::{AuxClickButton, HandleType};
use super::payload::{EdgeRender, NodeRender};

/// A press or a context menu on the pane, away from nodes and handles.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct PaneEvent {
    /// The flow point under the pointer, or the event's anchor for a keyboard
    /// context menu.
    pub position: Point,
}

/// The committed selection after a change: every selected node and edge.
///
/// The payloads are in graph order, with `selected` set, at the moment the
/// selection changed.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct SelectionEvent {
    /// The selected nodes, in graph order.
    #[prop(ts = "NodeRender[]")]
    pub nodes: Vec<NodeRender>,

    /// The selected edges, in graph order.
    #[prop(ts = "EdgeRender[]")]
    pub edges: Vec<EdgeRender>,
}

/// The elements a delete removed.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct DeleteEvent {
    /// The removed nodes, in graph order.
    #[prop(ts = "NodeRender[]")]
    pub nodes: Vec<NodeRender>,

    /// The removed edges, in graph order, including edges that only touched a
    /// removed node.
    #[prop(ts = "EdgeRender[]")]
    pub edges: Vec<EdgeRender>,
}

/// A pointer event that names one node.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct NodePointerEvent {
    /// The node under the pointer.
    pub node: NodeRender,
}

/// A context-menu event that names one node and its flow point.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct NodeContextMenuEvent {
    /// The node under the pointer.
    pub node: NodeRender,

    /// The flow point under the pointer.
    pub position: Point,
}

/// A pointer event that names one edge.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct EdgePointerEvent {
    /// The edge under the pointer.
    pub edge: EdgeRender,
}

/// A context-menu event that names one edge and its flow point.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct EdgeContextMenuEvent {
    /// The edge under the pointer.
    pub edge: EdgeRender,

    /// The flow point under the pointer.
    pub position: Point,
}

/// A non-primary button click over the canvas: the pane, a node or an edge.
///
/// The target follows the context menu's precedence: a click over a node
/// names it in `node` and leaves `edge` `null`, a click over an edge names it
/// in `edge` and leaves `node` `null`, and a click over the pane leaves both
/// `null`. `position` is the flow point under the pointer, in the committed
/// viewport at the click.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct AuxClickEvent {
    /// Which non-primary button clicked.
    pub button: AuxClickButton,

    /// The platform's button number when `button` is `other`; `null` for the
    /// named buttons.
    #[prop(nullable)]
    pub native_button: Option<u32>,

    /// The flow point under the pointer.
    pub position: Point,

    /// The node under the pointer, or `null` when the click landed elsewhere.
    #[prop(nullable)]
    pub node: Option<NodeRender>,

    /// The edge under the pointer, or `null` when the click landed elsewhere.
    #[prop(nullable)]
    pub edge: Option<EdgeRender>,
}

/// A wheel event over the pane.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct PaneScrollEvent {
    /// The flow point under the pointer.
    pub position: Point,

    /// The wheel delta in screen points.
    pub delta: Point,
}

/// A multi-node drag event, carrying the drag set in graph order.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct SelectionDragEvent {
    /// The selected nodes the drag moves, in graph order.
    #[prop(ts = "NodeRender[]")]
    pub nodes: Vec<NodeRender>,
}

/// A context menu asked for over the selection.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct SelectionContextMenuEvent {
    /// The selected nodes, in graph order.
    #[prop(ts = "NodeRender[]")]
    pub nodes: Vec<NodeRender>,

    /// The flow point under the pointer.
    pub position: Point,
}

/// A per-kind delete event for nodes.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct NodesDeleteEvent {
    /// The removed nodes, in graph order.
    #[prop(ts = "NodeRender[]")]
    pub nodes: Vec<NodeRender>,
}

/// A per-kind delete event for edges.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct EdgesDeleteEvent {
    /// The removed edges, in graph order.
    #[prop(ts = "EdgeRender[]")]
    pub edges: Vec<EdgeRender>,
}

/// A click-connect gesture ended.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct ClickConnectEndEvent {
    /// The accepted connection, or `null` when the click did not connect.
    #[prop(nullable)]
    pub connection: Option<Connection>,
}

/// The view finished its first layout with a viewport.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct InitEvent {
    /// The viewport at initialization.
    pub viewport: Viewport,
}

/// A viewport change moved the view, as one of the move events carries it.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct MoveEvent {
    /// The viewport the view reports at this step.
    pub viewport: Viewport,
}

/// A connection attempt started at a handle.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct ConnectStartEvent {
    /// The node the gesture started at.
    pub node: String,

    /// The handle id the gesture started at, or `null` when it has none.
    #[prop(nullable)]
    pub handle: Option<String>,

    /// Which end of an edge the starting handle serves.
    pub kind: HandleType,
}

/// A connection attempt ended, whether it connected or not.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct ConnectEndEvent {
    /// The accepted connection, or `null` when the attempt did not connect.
    #[prop(nullable)]
    pub connection: Option<Connection>,

    /// The flow point under the pointer at release.
    pub position: Point,
}

/// A reconnect gesture started at one end of an edge.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct ReconnectStartEvent {
    /// The edge being reconnected.
    pub edge: EdgeRender,

    /// The end being dragged: the source or the target.
    pub side: HandleType,
}

/// A reconnect attempt dropped on a handle.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct ReconnectEvent {
    /// The edge before the reconnect.
    pub old_edge: EdgeRender,

    /// The new connection the drop asks for.
    pub connection: Connection,
}

/// A reconnect attempt ended, whether it changed the edge or not.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct ReconnectEndEvent {
    /// The edge being reconnected.
    pub edge: EdgeRender,

    /// The accepted connection, or `null` when the attempt did not connect.
    #[prop(nullable)]
    pub connection: Option<Connection>,
}
