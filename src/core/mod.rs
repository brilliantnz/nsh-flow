//! Pure flow-canvas math and data model: viewport transforms, edge paths, elements, and changes.

/// Keyboard focus navigation between node boxes.
pub mod a11y;

/// Batched changes for nodes and edges, plus flat-slice apply helpers.
pub mod changes;

/// Base element data model: nodes, edges, sizes, and payload merging.
pub mod elements;

/// Edge path construction for bezier, straight, and orthogonal routes.
pub mod edges;

/// Graph utilities: bounds, overlap, intersecting nodes, and connectivity.
pub mod graph;

/// NshFlowHandle hit-testing and declarative connection rules.
pub mod hit;

/// Node resize math: control positions, size limits, and aspect ratio.
pub mod resize;

/// Selection math: rectangles, containment, edge hit-testing, and covered nodes.
pub mod select;

/// Sub-flow placement: parent-relative positions resolved into flow space.
pub mod subflows;

/// Viewport transforms, zoom limits, coordinate conversion, and fitting.
pub mod viewport;
