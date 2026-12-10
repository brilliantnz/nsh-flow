//! Node placement, paint order and edge routing for the flow canvas.
//!
//! Placement resolves parent-relative positions into absolute flow boxes,
//! paint order stacks nodes and edges under the active z-index mode, and
//! routing resolves each edge's endpoints through the handle registry over
//! the view defaults.

use super::{
    BTreeSet, EdgeEndpoint, FlowPosition, HandleKind, HandleRegistry, IntersectionMode, Node,
    NodeRender, Rect, absolute_boxes, get_bounds_of_rects, get_overlapping_area, handle_anchor,
    is_node_intersecting, node_bounds,
};
use crate::core::elements::Size;
use crate::core::subflows::{Placement, children_index};
use crate::core::viewport::Point;
use std::collections::HashMap;

mod layers;
mod routing;

pub(crate) use layers::*;
pub(crate) use routing::*;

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
    crate::bridge::paint_node_size(node)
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

/// A live gesture's flow offset for the nodes it carries.
///
/// Edges route against committed boxes; while a node drag runs, the carried
/// nodes move in flow space without a commit, so an endpoint on one of them
/// follows through this offset instead of waiting for the gesture to end.
#[derive(Debug, Clone, Copy)]
pub(crate) struct NodeOffsets<'a> {
    /// The ids the gesture carries.
    pub(crate) ids: &'a BTreeSet<String>,

    /// The flow offset every carried node follows.
    pub(crate) offset: Point,
}

impl NodeOffsets<'_> {
    /// The offset `id` follows, if the gesture carries it.
    pub(crate) fn of(&self, id: &str) -> Option<Point> {
        self.ids.contains(id).then_some(self.offset)
    }
}

/// An id index over the placed nodes.
///
/// A pass that visits every edge looks its endpoints up here instead of
/// scanning the node list per edge. The first node with an id wins, matching
/// the linear scan it replaces.
pub(crate) struct NodeIndex<'a> {
    by_id: HashMap<&'a str, &'a NodeRender>,
}

impl<'a> NodeIndex<'a> {
    /// Indexes `nodes` by id.
    pub(crate) fn new(nodes: &'a [NodeRender]) -> Self {
        let mut by_id = HashMap::with_capacity(nodes.len());

        for node in nodes {
            by_id.entry(node.id.as_str()).or_insert(node);
        }

        Self { by_id }
    }

    /// The node `id` names, first registration wins.
    pub(crate) fn get(&self, id: &str) -> Option<&'a NodeRender> {
        self.by_id.get(id).copied()
    }

    /// Both endpoint nodes of `edge`, when both exist.
    pub(crate) fn pair(
        &self,
        edge: &super::EdgeRender,
    ) -> Option<(&'a NodeRender, &'a NodeRender)> {
        Some((self.get(&edge.source)?, self.get(&edge.target)?))
    }
}

/// The endpoint an edge uses at one node: its registered handle when the view
/// has one for the edge's handle id, else the node's side midpoint.
///
/// The registered handle carries its side and offset, so a node-declared
/// handle with an offset paints and hit-tests at the same point. A carried
/// node's live offset applies to either source: the node list and the handle
/// registry both hold committed boxes.
fn edge_endpoint(
    edge_node: &str,
    kind: HandleKind,
    handle_id: Option<&str>,
    index: &NodeIndex<'_>,
    registry: &HandleRegistry,
    offsets: Option<NodeOffsets<'_>>,
) -> Option<EdgeEndpoint> {
    let mut endpoint = if let Some(handle) = registry.handle(edge_node, kind, handle_id) {
        EdgeEndpoint {
            point: handle_anchor(&handle),
            side: handle.position,
        }
    } else {
        let node = index.get(edge_node)?;
        let bounds = node_bounds(node);

        // A node's declared fallback side wins over the reference default:
        // source-right / target-left.
        let side = match kind {
            HandleKind::Source => node
                .source_position
                .map_or(FlowPosition::Right, FlowPosition::from),
            HandleKind::Target => node
                .target_position
                .map_or(FlowPosition::Left, FlowPosition::from),
        };

        EdgeEndpoint {
            point: bounds.side_midpoint(side),
            side,
        }
    };

    if let Some(offset) = offsets.and_then(|offsets| offsets.of(edge_node)) {
        endpoint.point = Point {
            x: endpoint.point.x + offset.x,
            y: endpoint.point.y + offset.y,
        };
    }

    Some(endpoint)
}

/// The ids below any of `ids`: every node whose parent chain reaches one.
pub(super) fn descendant_ids_many<'a>(
    ids: impl Iterator<Item = &'a str>,
    nodes: &[NodeRender],
) -> BTreeSet<String> {
    let index = children_index(nodes, |node| node.parent_id.as_deref());
    let mut descendants = BTreeSet::new();
    let mut frontier: Vec<String> = ids.map(str::to_owned).collect();

    while let Some(current) = frontier.pop() {
        if let Some(children) = index.get(current.as_str()) {
            for node in children {
                if descendants.insert(node.id.clone()) {
                    frontier.push(node.id.clone());
                }
            }
        }
    }

    descendants
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_initial_only_node_paints_the_same_box_from_both_paths() {
        let mut node = NodeRender::new("a", 10.0, 20.0, "A");
        node.initial_width = Some(200.0);
        node.initial_height = Some(80.0);

        let bounds = crate::bridge::node_bounds(&node);
        let placed = placed_size(&node);

        assert_eq!(
            (bounds.width, bounds.height),
            (200.0, 80.0),
            "an initial-only node paints and places at its initial size, not the fallback",
        );
        assert_eq!(
            (bounds.width, bounds.height),
            (placed.width, placed.height),
            "the paint box and the placement box must apply one size policy",
        );
    }

    #[test]
    fn a_declared_width_wins_per_axis_over_the_initial_size() {
        let mut node = NodeRender::new("a", 10.0, 20.0, "A");
        node.width = Some(120.0);
        node.initial_width = Some(200.0);
        node.initial_height = Some(80.0);

        let bounds = crate::bridge::node_bounds(&node);

        assert_eq!(
            (bounds.width, bounds.height),
            (120.0, 80.0),
            "each axis picks declared, then initial, then fallback independently",
        );
    }

    #[test]
    fn the_node_index_keeps_the_first_node_with_an_id() {
        let nodes = vec![
            crate::bridge::NodeRender::new("a", 0.0, 0.0, "A"),
            crate::bridge::NodeRender::new("b", 10.0, 0.0, "B"),
            crate::bridge::NodeRender::new("a", 20.0, 0.0, "A2"),
        ];
        let index = NodeIndex::new(&nodes);

        assert_eq!(
            index.get("a").map(|node| node.x),
            Some(0.0),
            "duplicate ids keep the first node, like the linear scan",
        );
        assert!(index.get("missing").is_none(), "an unknown id has no node");
    }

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
            bounds.side_midpoint(FlowPosition::Right),
            Point { x: 160.0, y: 48.0 },
            "the source handle must be the right edge midpoint",
        );
        assert_eq!(
            bounds.side_midpoint(FlowPosition::Left),
            Point { x: 10.0, y: 48.0 },
            "the target handle must be the left edge midpoint",
        );
    }

    #[test]
    fn a_live_offset_moves_a_registered_handle_and_a_fallback_midpoint() {
        use crate::components::connect::{RegisteredEntry, handle_rect};
        use crate::core::hit::RegisteredHandle;

        let registry = HandleRegistry::default();
        let bounds = Rect {
            x: 10.0,
            y: 20.0,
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

        let mut node = NodeRender::new("a", bounds.x, bounds.y, "A");
        node.width = Some(bounds.width);
        node.height = Some(bounds.height);
        let nodes = vec![node];
        let ids = BTreeSet::from(["a".to_owned()]);
        let offset = Point { x: 10.0, y: -5.0 };
        let offsets = NodeOffsets { ids: &ids, offset };

        let shifted = |kind, handle_id, offsets| {
            edge_endpoint(
                "a",
                kind,
                handle_id,
                &NodeIndex::new(&nodes),
                &registry,
                offsets,
            )
            .expect("the node exists")
            .point
        };

        // A registered handle's anchor is measured at the committed box, so
        // the live offset applies on top of it.
        let anchor = shifted(HandleKind::Source, Some("out"), None);
        assert_eq!(
            shifted(HandleKind::Source, Some("out"), Some(offsets)),
            Point {
                x: anchor.x + offset.x,
                y: anchor.y + offset.y,
            },
            "the registered handle follows the drag",
        );

        // The side midpoint reads the committed node box; the same offset
        // moves it.
        let midpoint = shifted(HandleKind::Target, None, None);
        assert_eq!(
            shifted(HandleKind::Target, None, Some(offsets)),
            Point {
                x: midpoint.x + offset.x,
                y: midpoint.y + offset.y,
            },
            "the fallback midpoint follows too",
        );

        // A node the gesture does not carry keeps its committed endpoint.
        let other = NodeOffsets {
            ids: &BTreeSet::new(),
            offset,
        };
        assert_eq!(
            shifted(HandleKind::Target, None, Some(other)),
            midpoint,
            "an uncarried node does not move",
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
}
