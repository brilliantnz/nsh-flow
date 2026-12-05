//! nsh-flow: a flow/graph canvas library for NSH apps.
//!
//! One Rust implementation, two entries:
//! - TSX: `import { ... } from "nsh-flow"`
//! - Rust: `use nsh_flow::{...}`

/// Pure flow-canvas core: viewport math, edge paths, elements, and changes.
pub mod core;

pub use core::changes::{
    DimensionAttribute, EdgeChange, EdgeChangeset, EdgePatch, NodeChange, NodeChangeset, NodePatch,
    apply_edge_changes, apply_node_changes,
};
pub use core::edges::{
    DEFAULT_CURVATURE, EdgeEndpoint, EdgePath, FlowPosition, SmoothStepOptions, bezier_path,
    simple_bezier_path, smoothstep_path, straight_path,
};
pub use core::elements::{FlowData, FlowEdge, FlowNode, FlowSize};
pub use core::graph::{
    IntersectionMode, get_bounds_of_rects, get_connected_edges, get_incomers,
    get_intersecting_nodes, get_nodes_bounds, get_outgoers, is_node_intersecting, node_rect,
};
pub use core::viewport::{
    DEFAULT_FIT_PADDING, DEFAULT_MAX_ZOOM, DEFAULT_MIN_ZOOM, FlowPoint, FlowRect, FlowViewport,
    ZoomRange, get_viewport_for_bounds,
};

use nsh_core::prelude::*;

/// The library's UI set: what TSX imports from `nsh-flow`.
#[native_module("nsh-flow")]
fn native(_registry: &mut Registry) {}
