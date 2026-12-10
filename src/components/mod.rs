//! The components the library exports to TSX and Rust.

/// The canvas grid drawn behind the graph.
pub mod background;

/// The dot grid as a fragment shader.
pub(crate) mod background_shader;

/// Zoom, fit, and lock buttons for the canvas.
pub mod controls;

/// A small picture of the graph with the viewport rectangle.
pub mod minimap;

/// Panels, toolbars, flow-space portals, and the attribution.
pub mod overlays;

/// Resize handles and lines around a node.
pub mod resizer;

/// The optional `nshf-*` token layer over the theme roles.
pub(crate) mod tokens;

/// Per-kind renderers registered with the canvas.
pub mod types;

/// Connection machinery shared by the flow canvas and its handles.
pub(crate) mod connect;

/// Shared point conversions for component painting.
pub(crate) mod geom;

/// The registration list shared by component registries.
pub(crate) mod registry;

/// The flow canvas: a pannable, zoomable node graph with overlay content.
pub mod flow_view;

/// A node's connection point.
pub mod handle;
