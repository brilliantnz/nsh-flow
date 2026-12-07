//! Node placement, paint order and edge routing for the flow canvas.
//!
//! Placement resolves parent-relative positions into absolute flow boxes,
//! paint order stacks nodes and edges under the active z-index mode, and
//! routing resolves each edge's endpoints through the handle registry over
//! the view defaults.

use super::{
    BTreeSet, DefaultEdgeOptions, EdgeEndpoint, EdgeMarker, EdgeRender, ErrorHandler,
    ErrorHandlerInner, FALLBACK_NODE_SIZE, FlowError, FlowPosition, HandleKind, HandleRegistry,
    HashMap, Ink, IntersectionMode, Node, NodeRender, PathKind, PathOptions, Placement, Point,
    Rect, RoutedPath, Size, Stored, ZIndexMode, absolute_boxes, flow_side, get_bounds_of_rects,
    get_overlapping_area, handle_anchor, is_node_intersecting, node_bounds, routed_path,
};

/// The nodes placed in flow coordinates: every parent-relative position
/// resolved, origins applied, and expanding parents grown to hold their
/// children.
///
/// The result carries the same fields as the payload with absolute boxes, so
/// painting, routing, hit testing and culling all read one geometry. A commit
/// converts back to the payload's relative position.
pub(super) fn place_nodes(nodes: &[NodeRender], node_origin: Point) -> Vec<NodeRender> {
    let placements: Vec<Placement<'_>> = nodes.iter().map(placeable).collect();
    let boxes = absolute_boxes(&placements, node_origin);

    nodes
        .iter()
        .map(|node| match boxes.get(&node.id) {
            Some(rect) => NodeRender {
                x: rect.x,
                y: rect.y,
                width: Some(rect.width),
                height: Some(rect.height),
                ..node.clone()
            },
            None => node.clone(),
        })
        .collect()
}

/// One render node as the sub-flow resolver reads it.
fn placeable(node: &NodeRender) -> Placement<'_> {
    Placement {
        id: &node.id,
        position: Point {
            x: node.x,
            y: node.y,
        },
        size: placed_size(node),
        origin: node.origin,
        parent_id: node.parent_id.as_deref(),
        extent: node.extent,
        expand_parent: node.expand_parent,
    }
}

/// A render node's box size: its declared size, else its initial size, else
/// the fallback box.
pub(super) fn placed_size(node: &NodeRender) -> Size {
    Size {
        width: node
            .width
            .or(node.initial_width)
            .unwrap_or(FALLBACK_NODE_SIZE.width),
        height: node
            .height
            .or(node.initial_height)
            .unwrap_or(FALLBACK_NODE_SIZE.height),
    }
}

/// The box a fit frames: every node, or only the ones that are not hidden.
pub(super) fn fit_bounds(nodes: &[NodeRender], include_hidden: bool) -> Option<Rect> {
    nodes
        .iter()
        .filter(|node| include_hidden || !node.hidden)
        .map(node_bounds)
        .reduce(get_bounds_of_rects)
}

/// Whether a visible rectangle has an area worth testing. A zero-area
/// rectangle matches every node under the partial-intersection quirk, so an
/// unsized canvas hides everything instead.
pub(super) fn rect_has_area(rect: Rect) -> bool {
    rect.width > 0.0 && rect.height > 0.0
}

/// Whether a render node's drawn box intersects `visible` in partial mode.
pub(super) fn node_visible(node: &NodeRender, visible: Rect) -> bool {
    let bounds = node_bounds(node);
    let core = Node::<()> {
        id: node.id.clone(),
        position: Point {
            x: bounds.x,
            y: bounds.y,
        },
        width: Some(bounds.width),
        height: Some(bounds.height),
        ..Node::default()
    };

    is_node_intersecting(&core, visible, Point::default(), IntersectionMode::Partial)
}

/// Whether the union of two endpoint boxes overlaps `visible`.
pub(super) fn edge_overlaps(source: &NodeRender, target: &NodeRender, visible: Rect) -> bool {
    let union = get_bounds_of_rects(node_bounds(source), node_bounds(target));

    get_overlapping_area(union, visible) > 0.0
}

/// The endpoint an edge uses at one node: its registered handle when the view
/// has one for the edge's handle id, else the node's side midpoint.
///
/// The registered handle carries its side and offset, so a node-declared
/// handle with an offset paints and hit-tests at the same point.
fn edge_endpoint(
    edge_node: &str,
    kind: HandleKind,
    handle_id: Option<&str>,
    nodes: &[NodeRender],
    registry: &HandleRegistry,
) -> Option<EdgeEndpoint> {
    if let Some(handle) = registry.handle(edge_node, kind, handle_id) {
        return Some(EdgeEndpoint {
            point: handle_anchor(&handle),
            side: handle.position,
        });
    }

    let node = nodes.iter().find(|node| node.id == edge_node)?;
    let bounds = node_bounds(node);

    // A node's declared fallback side wins over the reference default:
    // source-right / target-left.
    let side = match kind {
        HandleKind::Source => node.source_position.map_or(FlowPosition::Right, flow_side),
        HandleKind::Target => node.target_position.map_or(FlowPosition::Left, flow_side),
    };

    Some(EdgeEndpoint {
        point: side_midpoint(bounds, side),
        side,
    })
}

/// Orders nodes for painting: their z-index under `mode`, ties in graph
/// order.
///
/// A selected node gains 1000 when `elevate` is on and the mode is not
/// `manual`. Every other mode also stacks a sub-flow's child above its parent,
/// so a parent is never buried under its own content.
pub(super) fn sort_nodes_for_paint(
    nodes: &mut [&NodeRender],
    mode: ZIndexMode,
    elevate: bool,
    selected: &BTreeSet<String>,
    all: &[NodeRender],
) {
    let paint = PaintZ::new(all, mode, elevate, selected);

    nodes.sort_by_key(|node| paint.node_z(node));
}

/// The paint z-index of nodes and edges under one mode and selection.
///
/// `manual` uses the item's own `zIndex`. Every other mode lifts a selected
/// item by 1000 (when elevation is on), stacks a node above its parent, and
/// adds a parented or elevated-selected endpoint's z to its edges — the
/// reference's `calculateZ` and `getElevatedEdgeZIndex`.
pub(super) struct PaintZ<'a> {
    by_id: HashMap<&'a str, &'a NodeRender>,
    mode: ZIndexMode,
    elevate: bool,
    selected: &'a BTreeSet<String>,
}

impl<'a> PaintZ<'a> {
    pub(super) fn new(
        nodes: &'a [NodeRender],
        mode: ZIndexMode,
        elevate: bool,
        selected: &'a BTreeSet<String>,
    ) -> Self {
        Self {
            by_id: nodes.iter().map(|node| (node.id.as_str(), node)).collect(),
            mode,
            elevate,
            selected,
        }
    }

    /// Whether the node takes the selected-item lift.
    fn lifts(&self, node: &NodeRender) -> bool {
        self.mode != ZIndexMode::Manual && self.elevate && self.selected.contains(&node.id)
    }

    /// A node's own z-index, plus the selection lift.
    fn base(&self, node: &NodeRender) -> i32 {
        node.z_index
            .unwrap_or(0)
            .saturating_add(if self.lifts(node) { 1000 } else { 0 })
    }

    /// A node's painted z-index: its own, at least one step above its parent.
    pub(super) fn node_z(&self, node: &NodeRender) -> i32 {
        if self.mode == ZIndexMode::Manual {
            return self.base(node);
        }

        let mut z = self.base(node);
        let mut current = node;
        let mut seen = BTreeSet::from([node.id.as_str()]);
        let mut depth: i32 = 1;

        while seen.len() <= self.by_id.len() {
            let Some(parent) = current
                .parent_id
                .as_deref()
                .and_then(|id| self.by_id.get(id))
            else {
                break;
            };

            if !seen.insert(parent.id.as_str()) {
                break;
            }

            z = z.max(self.base(parent).saturating_add(depth));
            current = parent;
            depth = depth.saturating_add(1);
        }

        z
    }

    /// A node's contribution to an edge: its z when it is parented or lifted,
    /// nothing otherwise.
    fn endpoint_z(&self, id: &str) -> i32 {
        if self.mode == ZIndexMode::Manual {
            return 0;
        }

        let Some(node) = self.by_id.get(id) else {
            return 0;
        };

        if node.parent_id.is_some() || self.lifts(node) {
            self.node_z(node)
        } else {
            0
        }
    }

    /// An edge's painted z-index: its own, the selection lift, and the larger
    /// endpoint contribution.
    pub(super) fn edge_z(&self, edge: &EdgeRender) -> i32 {
        let own = edge.z_index.unwrap_or(0);

        if self.mode == ZIndexMode::Manual {
            return own;
        }

        let lifted = own.saturating_add(if self.elevate && edge.selected {
            1000
        } else {
            0
        });

        lifted.saturating_add(
            self.endpoint_z(&edge.source)
                .max(self.endpoint_z(&edge.target)),
        )
    }
}

/// The ids below `id`: every node whose parent chain reaches it.
pub(super) fn descendant_ids(id: &str, nodes: &[NodeRender]) -> BTreeSet<String> {
    let mut descendants = BTreeSet::new();
    let mut frontier = vec![id.to_owned()];

    while let Some(current) = frontier.pop() {
        for node in nodes {
            if node.parent_id.as_deref() == Some(current.as_str())
                && descendants.insert(node.id.clone())
            {
                frontier.push(node.id.clone());
            }
        }
    }

    descendants
}

/// The midpoint of one node side, in flow coordinates.
fn side_midpoint(bounds: Rect, side: FlowPosition) -> Point {
    match side {
        FlowPosition::Left => Point {
            x: bounds.x,
            y: bounds.y + bounds.height * 0.5,
        },
        FlowPosition::Right => Point {
            x: bounds.x + bounds.width,
            y: bounds.y + bounds.height * 0.5,
        },
        FlowPosition::Top => Point {
            x: bounds.x + bounds.width * 0.5,
            y: bounds.y,
        },
        FlowPosition::Bottom => Point {
            x: bounds.x + bounds.width * 0.5,
            y: bounds.y + bounds.height,
        },
    }
}

/// Both endpoints of an edge, resolved through the handle registry.
pub(super) fn edge_endpoints(
    edge: &EdgeRender,
    nodes: &[NodeRender],
    registry: &HandleRegistry,
) -> Option<(EdgeEndpoint, EdgeEndpoint)> {
    let source = edge_endpoint(
        &edge.source,
        HandleKind::Source,
        edge.source_handle.as_deref(),
        nodes,
        registry,
    )?;
    let target = edge_endpoint(
        &edge.target,
        HandleKind::Target,
        edge.target_handle.as_deref(),
        nodes,
        registry,
    )?;

    Some((source, target))
}

/// One edge's route and markers after the view defaults are applied.
pub(super) struct ResolvedEdgeOptions {
    pub(super) kind: PathKind,
    pub(super) path_options: PathOptions,
    pub(super) marker_start: Option<EdgeMarker>,
    pub(super) marker_end: Option<EdgeMarker>,
    pub(super) animated: bool,
    pub(super) selectable: Option<bool>,
    pub(super) deletable: Option<bool>,
}

/// Resolves an edge's per-edge values over the view defaults over the
/// built-in route.
pub(super) fn resolved_edge_options(
    edge: &EdgeRender,
    defaults: Option<&DefaultEdgeOptions>,
) -> ResolvedEdgeOptions {
    let kind = edge
        .kind
        .or_else(|| defaults.and_then(|defaults| defaults.kind))
        .map_or(PathKind::Bezier, PathKind::from);

    let path_options = edge
        .path_options
        .clone()
        .or_else(|| defaults.and_then(|defaults| defaults.path_options.clone()))
        .map_or_default(PathOptions::from);

    ResolvedEdgeOptions {
        kind,
        path_options,
        marker_start: edge
            .marker_start
            .clone()
            .or_else(|| defaults.and_then(|defaults| defaults.marker_start.clone())),
        marker_end: edge
            .marker_end
            .clone()
            .or_else(|| defaults.and_then(|defaults| defaults.marker_end.clone())),
        animated: edge.animated
            || defaults
                .and_then(|defaults| defaults.animated)
                .unwrap_or(false),
        selectable: edge
            .selectable
            .or_else(|| defaults.and_then(|defaults| defaults.selectable)),
        deletable: edge
            .deletable
            .or_else(|| defaults.and_then(|defaults| defaults.deletable)),
    }
}

/// The routed path of an edge, or `None` when an endpoint node is missing.
pub(super) fn route_edge(
    edge: &EdgeRender,
    nodes: &[NodeRender],
    registry: &HandleRegistry,
    defaults: Option<&DefaultEdgeOptions>,
) -> Option<RoutedPath> {
    let (source, target) = edge_endpoints(edge, nodes, registry)?;
    let resolved = resolved_edge_options(edge, defaults);

    Some(routed_path(
        resolved.kind,
        source,
        target,
        resolved.path_options,
    ))
}

/// Whether `kind` names a built-in node kind (the fallback box is the
/// renderer, so it is never an unknown type).
pub(super) fn built_in_kind_name(kind: &str) -> bool {
    matches!(kind, "default" | "input" | "output" | "group")
}

/// Whether `name` is a built-in edge content name, which the reference never
/// reports as missing. Both the reference's keys and this crate's edge kinds
/// are accepted.
pub(super) fn built_in_edge_type_name(name: &str) -> bool {
    matches!(
        name,
        "default"
            | "straight"
            | "step"
            | "smoothstep"
            | "smoothStep"
            | "simplebezier"
            | "simpleBezier"
    )
}

/// Marks `key` as reported; true the first time, false afterwards.
pub(super) fn mark_once(seen: &mut BTreeSet<String>, key: &str) -> bool {
    seen.insert(key.to_owned())
}

/// Reports one diagnostic unless the same case and kind was already reported.
pub(super) fn report_once(
    reported: Stored<BTreeSet<String>>,
    handler: &ErrorHandler,
    key: &str,
    error: FlowError,
) {
    if !reported.with(|seen| mark_once(seen, key)) {
        return;
    }

    match handler.inner() {
        ErrorHandlerInner::Js(callback) => callback.post(error),
        ErrorHandlerInner::Native(call) => call(&error),
    }
}

/// The node kinds the built-in fallback box draws.
///
/// A kind with a registered renderer never reaches this: the registration
/// draws the node instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BuiltInKind {
    /// A labelled box with a source and a target handle.
    Default,

    /// A labelled box with only a source handle.
    Input,

    /// A labelled box with only a target handle.
    Output,

    /// A transparent container with no handles.
    Group,
}

impl BuiltInKind {
    /// The built-in kind a payload kind names; an unknown kind is `Default`.
    pub(super) fn of(kind: Option<&str>) -> Self {
        match kind {
            Some("input") => Self::Input,
            Some("output") => Self::Output,
            Some("group") => Self::Group,
            _ => Self::Default,
        }
    }

    /// Whether the box draws a source handle on its right edge.
    pub(super) fn has_source(self) -> bool {
        matches!(self, Self::Default | Self::Input)
    }

    /// Whether the box draws a target handle on its left edge.
    pub(super) fn has_target(self) -> bool {
        matches!(self, Self::Default | Self::Output)
    }
}

/// Which edges one canvas layer paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EdgeLayer {
    /// Every edge, painted under the nodes.
    BelowNodes,

    /// Only edges with a parented endpoint, painted above the nodes.
    AboveNodes,
}

/// What one edge layer needs from the canvas: its hub, the stroke, and the
/// focus and dash state of this commit.
#[derive(Clone, Copy)]
pub(super) struct EdgePaint<'a> {
    /// The handle registry edges route through.
    pub(super) hub: &'a HandleRegistry,

    /// The view's default edge options.
    pub(super) defaults: Option<&'a DefaultEdgeOptions>,

    /// The edge stroke.
    pub(super) stroke: nsh_core::color::Hsla,

    /// The marker ink when neither the marker nor the view names one.
    pub(super) marker_fallback: Ink,

    /// The view's default marker color.
    pub(super) default_marker_color: Option<&'a str>,

    /// The focused edge, if any.
    pub(super) focused: Option<&'a str>,

    /// The animated dash phase for this commit.
    pub(super) dash_offset: f64,

    /// Whether selected edges paint above the others.
    pub(super) elevate: bool,

    /// How the edge's `z_index` and selection combine.
    pub(super) mode: ZIndexMode,

    /// The selected node ids, for an edge's endpoint lift.
    pub(super) selected: &'a BTreeSet<String>,

    /// Which edges this layer paints.
    pub(super) layer: EdgeLayer,
}

/// Whether `edge` belongs to `layer`: each edge paints once, so the layer
/// above the nodes takes the edges that touch a group's child and the layer
/// below takes the rest.
pub(super) fn edge_in_layer(
    layer: EdgeLayer,
    edge: &EdgeRender,
    nodes: &[NodeRender],
    mode: ZIndexMode,
) -> bool {
    // `manual` has no above layer: every edge paints below, ordered by its
    // own z-index.
    if mode == ZIndexMode::Manual {
        return layer == EdgeLayer::BelowNodes;
    }

    let in_subflow = edge_in_subflow(edge, nodes);

    match layer {
        EdgeLayer::AboveNodes => in_subflow,
        EdgeLayer::BelowNodes => !in_subflow,
    }
}

/// Whether one endpoint of `edge` lives inside a group.
pub(super) fn edge_in_subflow(edge: &EdgeRender, nodes: &[NodeRender]) -> bool {
    [edge.source.as_str(), edge.target.as_str()]
        .iter()
        .any(|id| {
            nodes
                .iter()
                .any(|node| node.id == *id && node.parent_id.is_some())
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::EdgeKind;
    use crate::bridge::MarkerType;
    use crate::core::hit::RegisteredHandle;

    #[test]
    fn fit_bounds_unions_the_visible_nodes() {
        let mut hidden = NodeRender::new("c", 600.0, 400.0, "C");
        hidden.hidden = true;
        let nodes = [
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 300.0, 200.0, "B"),
            hidden,
        ];

        assert_eq!(
            fit_bounds(&nodes, false),
            Some(Rect {
                x: 0.0,
                y: 0.0,
                width: 450.0,
                height: 256.0,
            }),
            "the union must cover the visible fallback boxes only",
        );
        assert_eq!(
            fit_bounds(&nodes[..2], true),
            fit_bounds(&nodes, false),
            "with no hidden node the two calls agree",
        );
        assert_eq!(
            fit_bounds(&nodes, true).map(|bounds| (bounds.width, bounds.height)),
            Some((750.0, 456.0)),
            "a hidden node joins the box when included",
        );
        assert_eq!(fit_bounds(&[], true), None, "an empty list has no bounds");
    }

    #[test]
    fn handles_sit_on_the_side_midpoints() {
        let bounds = Rect {
            x: 10.0,
            y: 20.0,
            width: 150.0,
            height: 56.0,
        };

        assert_eq!(
            side_midpoint(bounds, FlowPosition::Right),
            Point { x: 160.0, y: 48.0 },
            "the source handle must be the right edge midpoint",
        );
        assert_eq!(
            side_midpoint(bounds, FlowPosition::Left),
            Point { x: 10.0, y: 48.0 },
            "the target handle must be the left edge midpoint",
        );
    }

    #[test]
    fn edge_endpoints_use_registered_handles_with_offsets() {
        use crate::components::connect::{RegisteredEntry, handle_rect};

        let registry = HandleRegistry::default();
        let bounds = Rect {
            x: 0.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };

        registry.insert(
            "a\u{1f}source\u{1f}out".to_owned(),
            RegisteredEntry {
                handle: RegisteredHandle {
                    node_id: "a".to_owned(),
                    id: Some("out".to_owned()),
                    kind: HandleKind::Source,
                    position: FlowPosition::Right,
                    rect: handle_rect(bounds, FlowPosition::Right, 20.0),
                },
                rule: None,
                connectable: true,
                connectable_start: true,
                connectable_end: true,
            },
        );

        let nodes = vec![
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 200.0, 0.0, "B"),
        ];
        let edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            source_handle: Some("out".to_owned()),
            target: "b".to_owned(),
            target_handle: None,
            ..EdgeRender::default()
        };

        let (source, target) = edge_endpoints(&edge, &nodes, &registry).expect("both nodes exist");

        assert_eq!(
            source,
            EdgeEndpoint {
                point: Point { x: 150.0, y: 48.0 },
                side: FlowPosition::Right,
            },
            "the source endpoint uses the registered handle's offset anchor",
        );
        assert_eq!(
            target,
            EdgeEndpoint {
                point: Point { x: 200.0, y: 28.0 },
                side: FlowPosition::Left,
            },
            "a missing target handle falls back to the left midpoint",
        );
    }

    #[test]
    fn an_unregistered_handle_falls_back_to_the_source_midpoint() {
        let registry = HandleRegistry::default();
        let nodes = vec![
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 200.0, 0.0, "B"),
        ];
        let edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            source_handle: Some("missing".to_owned()),
            target: "b".to_owned(),
            target_handle: None,
            ..EdgeRender::default()
        };

        let (source, _) = edge_endpoints(&edge, &nodes, &registry).expect("both nodes exist");

        assert_eq!(
            source.point,
            Point { x: 150.0, y: 28.0 },
            "an unregistered handle id falls back to the source midpoint",
        );
    }

    #[test]
    fn declared_node_sides_choose_the_fallback_endpoints() {
        use crate::bridge::HandleSide;

        let registry = HandleRegistry::default();
        let mut source_node = NodeRender::new("a", 0.0, 0.0, "A");
        source_node.source_position = Some(HandleSide::Top);
        let mut target_node = NodeRender::new("b", 200.0, 0.0, "B");
        target_node.target_position = Some(HandleSide::Bottom);

        let nodes = vec![source_node, target_node];
        let edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };

        let (source, target) = edge_endpoints(&edge, &nodes, &registry).expect("both nodes exist");

        assert_eq!(
            source.side,
            FlowPosition::Top,
            "the node's source_position is the fallback side",
        );
        assert_eq!(
            source.point,
            Point { x: 75.0, y: 0.0 },
            "the top fallback uses the top midpoint",
        );
        assert_eq!(target.side, FlowPosition::Bottom);
        assert_eq!(
            target.point,
            Point { x: 275.0, y: 56.0 },
            "the bottom fallback uses the bottom midpoint",
        );
    }

    #[test]
    fn culling_keeps_intersecting_nodes_and_edges() {
        let visible = Rect {
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 600.0,
        };
        let inside = NodeRender::new("a", 100.0, 100.0, "A");
        let far = NodeRender::new("b", 2000.0, 2000.0, "B");

        assert!(
            node_visible(&inside, visible),
            "a node inside the rectangle must render",
        );
        assert!(
            !node_visible(&far, visible),
            "a node outside the rectangle must be culled",
        );
        assert!(
            edge_overlaps(&inside, &inside, visible),
            "an edge inside the rectangle must render",
        );
        assert!(
            !edge_overlaps(&far, &far, visible),
            "an edge whose endpoints are outside the rectangle must be culled",
        );
    }

    #[test]
    fn edge_defaults_fill_and_per_edge_values_win() {
        let defaults = DefaultEdgeOptions {
            kind: Some(EdgeKind::Step),
            path_options: Some(crate::bridge::EdgePathOptions {
                offset: Some(30.0),
                ..crate::bridge::EdgePathOptions::default()
            }),
            marker_start: Some(EdgeMarker {
                kind: MarkerType::Arrow,
                ..EdgeMarker::default()
            }),
            marker_end: Some(EdgeMarker {
                kind: MarkerType::ArrowClosed,
                ..EdgeMarker::default()
            }),
            animated: Some(true),
            selectable: Some(false),
            deletable: Some(true),
        };

        let bare = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        let filled = resolved_edge_options(&bare, Some(&defaults));
        assert_eq!(filled.kind, PathKind::Step);
        assert_eq!(filled.path_options.offset, Some(30.0));
        assert_eq!(
            filled.marker_start.as_ref().map(|marker| marker.kind),
            Some(MarkerType::Arrow),
        );
        assert!(filled.animated, "the default animation fills an unset edge");
        assert_eq!(filled.selectable, Some(false));
        assert_eq!(filled.deletable, Some(true));

        let explicit = EdgeRender {
            kind: Some(EdgeKind::Straight),
            path_options: Some(crate::bridge::EdgePathOptions {
                offset: Some(5.0),
                ..crate::bridge::EdgePathOptions::default()
            }),
            marker_start: Some(EdgeMarker {
                kind: MarkerType::ArrowClosed,
                ..EdgeMarker::default()
            }),
            selectable: Some(true),
            deletable: Some(false),
            ..bare.clone()
        };
        let overridden = resolved_edge_options(&explicit, Some(&defaults));
        assert_eq!(overridden.kind, PathKind::Straight);
        assert_eq!(overridden.path_options.offset, Some(5.0));
        assert_eq!(
            overridden.marker_start.as_ref().map(|marker| marker.kind),
            Some(MarkerType::ArrowClosed),
            "a per-edge marker wins over the default",
        );
        assert_eq!(
            overridden.marker_end.as_ref().map(|marker| marker.kind),
            Some(MarkerType::ArrowClosed),
            "an unset per-edge marker takes the default",
        );
        assert_eq!(
            overridden.selectable,
            Some(true),
            "a per-edge selectable gate wins over the default",
        );
        assert_eq!(
            overridden.deletable,
            Some(false),
            "a per-edge deletable gate wins over the default",
        );

        let no_defaults = resolved_edge_options(&bare, None);
        assert_eq!(no_defaults.kind, PathKind::Bezier);
        assert_eq!(no_defaults.path_options, PathOptions::default());
        assert!(no_defaults.marker_start.is_none());
    }

    #[test]
    fn a_diagnostic_key_is_marked_once() {
        let mut seen = BTreeSet::<String>::new();

        assert!(mark_once(&mut seen, "node:card"), "the first report lands");
        assert!(!mark_once(&mut seen, "node:card"), "the second does not");
        assert!(!mark_once(&mut seen, "node:card"), "nor the third");
        assert!(mark_once(&mut seen, "node:note"), "a new key reports");
    }

    /// A node with an id, a z-index and a parent link, for paint-order tests.
    fn ordered_node(id: &str, z: Option<i32>, parent: Option<&str>) -> NodeRender {
        let mut node = NodeRender::new(id, 0.0, 0.0, id);
        node.z_index = z;
        node.parent_id = parent.map(str::to_owned);
        node
    }

    fn paint_order(
        nodes: &[NodeRender],
        mode: ZIndexMode,
        elevate: bool,
        selected: &[&str],
    ) -> Vec<String> {
        let selected: BTreeSet<String> = selected.iter().map(|id| (*id).to_owned()).collect();
        let mut ordered: Vec<&NodeRender> = nodes.iter().collect();
        sort_nodes_for_paint(&mut ordered, mode, elevate, &selected, nodes);

        ordered.iter().map(|node| node.id.clone()).collect()
    }

    #[test]
    fn basic_paints_by_z_index_and_lifts_the_selection() {
        let nodes = vec![
            ordered_node("a", Some(10), None),
            ordered_node("b", None, None),
            ordered_node("c", Some(5), None),
        ];

        assert_eq!(
            paint_order(&nodes, ZIndexMode::Basic, true, &["b"]),
            vec!["c", "a", "b"],
            "a selected node gains 1000; the rest sort by z-index"
        );
        assert_eq!(
            paint_order(&nodes, ZIndexMode::Basic, false, &["b"]),
            vec!["b", "c", "a"],
            "elevation off leaves the selection in z order"
        );
    }

    #[test]
    fn manual_keeps_z_index_and_ignores_selection() {
        let nodes = vec![
            ordered_node("a", Some(10), None),
            ordered_node("b", None, None),
            ordered_node("c", Some(5), None),
        ];

        assert_eq!(
            paint_order(&nodes, ZIndexMode::Manual, true, &["b"]),
            vec!["b", "c", "a"],
            "manual mode never lifts a selection"
        );
    }

    #[test]
    fn a_child_paints_above_its_parent_in_every_automatic_mode() {
        // The child comes first and has no z-index of its own; the parent has
        // a higher one, which must not bury the child.
        let mut parent = ordered_node("p", Some(100), None);
        parent.expand_parent = false;
        let child = ordered_node("c", None, Some("p"));
        let nodes = vec![child, parent, ordered_node("s", Some(100), None)];

        for mode in [ZIndexMode::Basic, ZIndexMode::Auto] {
            assert_eq!(
                paint_order(&nodes, mode, true, &[]),
                vec!["p", "s", "c"],
                "a child paints one step above its parent with {mode:?}"
            );
        }

        assert_eq!(
            paint_order(&nodes, ZIndexMode::Manual, true, &[]),
            vec!["c", "p", "s"],
            "manual mode keeps graph order"
        );
    }

    #[test]
    fn a_deep_chain_stacks_each_level() {
        // Input order is the reverse of the chain.
        let nodes = vec![
            ordered_node("leaf", None, Some("mid")),
            ordered_node("mid", None, Some("root")),
            ordered_node("root", None, None),
        ];

        assert_eq!(
            paint_order(&nodes, ZIndexMode::Auto, true, &[]),
            vec!["root", "mid", "leaf"],
            "each level sits above the one before it"
        );
    }

    #[test]
    fn a_parent_cycle_still_orders_every_node() {
        let nodes = vec![
            ordered_node("a", None, Some("b")),
            ordered_node("b", None, Some("a")),
        ];

        let ordered = paint_order(&nodes, ZIndexMode::Auto, true, &[]);
        assert_eq!(ordered.len(), 2, "a cycle paints both nodes: {ordered:?}");
    }

    #[test]
    fn an_edge_belongs_to_exactly_one_layer() {
        let mut parent = NodeRender::new("p", 0.0, 0.0, "P");
        parent.width = Some(300.0);
        parent.height = Some(200.0);
        let mut child = NodeRender::new("c", 20.0, 20.0, "C");
        child.parent_id = Some("p".to_owned());
        let nodes = vec![parent, child, NodeRender::new("d", 400.0, 0.0, "D")];

        let child_edge = EdgeRender {
            id: "e1".to_owned(),
            source: "c".to_owned(),
            target: "d".to_owned(),
            ..EdgeRender::default()
        };
        let root_edge = EdgeRender {
            id: "e2".to_owned(),
            source: "d".to_owned(),
            target: "p".to_owned(),
            ..EdgeRender::default()
        };

        assert!(edge_in_layer(
            EdgeLayer::AboveNodes,
            &child_edge,
            &nodes,
            ZIndexMode::Basic
        ));
        assert!(!edge_in_layer(
            EdgeLayer::BelowNodes,
            &child_edge,
            &nodes,
            ZIndexMode::Basic
        ));
        assert!(edge_in_layer(
            EdgeLayer::BelowNodes,
            &root_edge,
            &nodes,
            ZIndexMode::Basic
        ));
        assert!(!edge_in_layer(
            EdgeLayer::AboveNodes,
            &root_edge,
            &nodes,
            ZIndexMode::Basic
        ));

        // Manual mode paints every edge below, whatever it touches.
        for edge in [&child_edge, &root_edge] {
            assert!(edge_in_layer(
                EdgeLayer::BelowNodes,
                edge,
                &nodes,
                ZIndexMode::Manual
            ));
            assert!(!edge_in_layer(
                EdgeLayer::AboveNodes,
                edge,
                &nodes,
                ZIndexMode::Manual
            ));
        }
    }

    #[test]
    fn an_edge_paints_by_z_index_and_selection() {
        let mut selected = EdgeRender {
            id: "e1".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            selected: true,
            ..EdgeRender::default()
        };
        selected.z_index = Some(2);
        let mut plain = EdgeRender {
            id: "e2".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        plain.z_index = Some(9);

        let nodes = vec![
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 200.0, 0.0, "B"),
        ];
        let selected_nodes = BTreeSet::new();

        let z = |mode: ZIndexMode, edge: &EdgeRender| {
            PaintZ::new(&nodes, mode, true, &selected_nodes).edge_z(edge)
        };

        assert!(
            z(ZIndexMode::Basic, &selected) > z(ZIndexMode::Basic, &plain),
            "a selected edge is lifted above a higher z-index when elevated"
        );
        assert_eq!(
            z(ZIndexMode::Manual, &selected),
            2,
            "manual mode keeps the edge's own z-index"
        );
    }

    #[test]
    fn an_edge_rides_a_parented_endpoints_z() {
        let mut parent = NodeRender::new("p", 0.0, 0.0, "P");
        parent.z_index = Some(5);
        let mut child = NodeRender::new("c", 20.0, 20.0, "C");
        child.parent_id = Some("p".to_owned());
        let nodes = vec![parent, child, NodeRender::new("d", 400.0, 0.0, "D")];

        let edge = EdgeRender {
            id: "e1".to_owned(),
            source: "c".to_owned(),
            target: "d".to_owned(),
            ..EdgeRender::default()
        };
        let plain = EdgeRender {
            id: "e2".to_owned(),
            source: "d".to_owned(),
            target: "d".to_owned(),
            ..EdgeRender::default()
        };
        let selected = BTreeSet::new();
        let paint = PaintZ::new(&nodes, ZIndexMode::Basic, true, &selected);

        assert!(
            paint.edge_z(&edge) > paint.edge_z(&plain),
            "an edge touching a child rides that child's stacked z"
        );
    }

    #[test]
    fn an_edge_with_a_parented_endpoint_paints_above_the_nodes() {
        let mut parent = NodeRender::new("p", 0.0, 0.0, "P");
        parent.width = Some(300.0);
        parent.height = Some(200.0);
        let mut child = NodeRender::new("c", 20.0, 20.0, "C");
        child.parent_id = Some("p".to_owned());
        let nodes = vec![parent, child, NodeRender::new("d", 400.0, 0.0, "D")];

        let child_edge = EdgeRender {
            id: "e1".to_owned(),
            source: "c".to_owned(),
            target: "d".to_owned(),
            ..EdgeRender::default()
        };
        let root_edge = EdgeRender {
            id: "e2".to_owned(),
            source: "d".to_owned(),
            target: "p".to_owned(),
            ..EdgeRender::default()
        };

        assert!(edge_in_subflow(&child_edge, &nodes), "a child's edge");
        assert!(
            !edge_in_subflow(&root_edge, &nodes),
            "an edge between roots stays under the nodes"
        );
    }
}
