//! TSX-facing mirrors of the pure core types, plus the render payloads
//! `FlowView` exchanges with apps. Conversions are lossless.

use nsh_core::prelude::*;

use crate::core::elements::FlowSize;
use crate::core::viewport::{FlowRect, FlowViewport};

/// The viewport as apps see it from TSX: translation in points plus zoom.
#[derive(Debug, Clone, Copy, PartialEq, JsObject)]
pub struct Viewport {
    /// Horizontal translation in screen points.
    pub x: f64,

    /// Vertical translation in screen points.
    pub y: f64,

    /// Scale applied to flow coordinates before translation.
    pub zoom: f64,
}

impl Default for Viewport {
    /// The identity viewport: no translation and unit zoom.
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
        }
    }
}

impl From<FlowViewport> for Viewport {
    fn from(viewport: FlowViewport) -> Self {
        Self {
            x: viewport.x,
            y: viewport.y,
            zoom: viewport.zoom,
        }
    }
}

impl From<Viewport> for FlowViewport {
    fn from(viewport: Viewport) -> Self {
        Self {
            x: viewport.x,
            y: viewport.y,
            zoom: viewport.zoom,
        }
    }
}

/// The node payload passed to `render_node` and drawn by the fallback box.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct FlowNodeRender {
    /// Stable node identifier, used by edges to refer to this node.
    pub id: String,

    /// Horizontal position of the node's top-left corner in flow coordinates.
    pub x: f64,

    /// Vertical position of the node's top-left corner in flow coordinates.
    pub y: f64,

    /// Explicit width in flow points; the fallback width applies when unset.
    pub width: Option<f64>,

    /// Explicit height in flow points; the fallback height applies when unset.
    pub height: Option<f64>,

    /// Text the fallback box shows, and the node's accessible name source.
    pub label: String,

    /// Whether the node is selected, which the box shows with its border.
    pub selected: bool,
}

impl FlowNodeRender {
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
        }
    }
}

/// An edge rendered between two node ids.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct FlowEdgeRender {
    /// Stable edge identifier.
    pub id: String,

    /// Identifier of the node the edge leaves.
    pub source: String,

    /// Identifier of the node the edge reaches.
    pub target: String,
}

/// Fallback node box size in flow points when a node has no explicit size.
///
/// The default box is 150 by 56 flow points, matching the built-in node size
/// of the reference implementation.
pub const FALLBACK_NODE_SIZE: FlowSize = FlowSize {
    width: 150.0,
    height: 56.0,
};

/// The flow-space bounds of a render node: its position plus its
/// explicit-or-fallback size.
///
/// Painting, fitting, and handle placement all use this box so an edge
/// endpoint and its handle dot land at the same point.
#[must_use]
pub fn node_bounds(node: &FlowNodeRender) -> FlowRect {
    FlowRect {
        x: node.x,
        y: node.y,
        width: node.width.unwrap_or(FALLBACK_NODE_SIZE.width),
        height: node.height.unwrap_or(FALLBACK_NODE_SIZE.height),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_conversions_round_trip() {
        let viewport = Viewport {
            x: -12.5,
            y: 30.25,
            zoom: 1.75,
        };
        let core = FlowViewport::from(viewport);

        assert_eq!(
            Viewport::from(core),
            viewport,
            "the viewport must survive both conversions unchanged",
        );
    }

    #[test]
    fn default_viewport_is_identity() {
        assert_eq!(
            Viewport::default(),
            Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            },
            "the default viewport must be the identity transform",
        );
    }

    #[test]
    fn node_bounds_uses_explicit_size_per_axis() {
        let mut node = FlowNodeRender::new("a", 10.0, 20.0, "A");
        assert_eq!(
            node_bounds(&node),
            FlowRect {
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
            FlowRect {
                x: 10.0,
                y: 20.0,
                width: 200.0,
                height: FALLBACK_NODE_SIZE.height,
            },
            "an explicit width must win while the height keeps the fallback",
        );
    }
}
