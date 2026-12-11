//! Paint order and edge layers for the flow canvas.
//!
//! Z-index stacking for nodes and edges, and which canvas layer paints
//! each edge.

use rustc_hash::{FxHashMap, FxHashSet};

use super::super::{
    BTreeSet, ConnectionMode, DefaultEdgeOptions, EdgeRender, HandleRegistry, Ink, NodeRender,
    ZIndexMode,
};
use super::{NodeOffsets, PlacedNode, PlacedNodes};

/// Orders nodes for painting: their z-index under `mode`, ties in graph
/// order.
///
/// A selected node gains 1000 when `elevate` is on and the mode is not
/// `manual`. Every other mode also stacks a sub-flow's child above its parent,
/// so a parent is never buried under its own content.
pub(crate) fn sort_nodes_for_paint(
    nodes: &mut [PlacedNode<'_>],
    mode: ZIndexMode,
    elevate: bool,
    selected: &BTreeSet<String>,
    all: &PlacedNodes,
) {
    let paint = PaintZ::new(all.payloads(), mode, elevate, selected);

    nodes.sort_by_key(|entry| paint.node_z(entry.payload));
}

/// The paint z-index of nodes and edges under one mode and selection.
///
/// `manual` uses the item's own `zIndex`. Every other mode lifts a selected
/// item by 1000 (when elevation is on), stacks a node above its parent, and
/// adds a parented or elevated-selected endpoint's z to its edges — the
/// reference's `calculateZ` and `getElevatedEdgeZIndex`.
pub(crate) struct PaintZ<'a> {
    by_id: FxHashMap<&'a str, &'a NodeRender>,
    mode: ZIndexMode,
    elevate: bool,
    selected: &'a BTreeSet<String>,
}

impl<'a> PaintZ<'a> {
    pub(crate) fn new(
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
    pub(crate) fn edge_z(&self, edge: &EdgeRender) -> i32 {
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

/// Which edges one canvas layer paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EdgeLayer {
    /// Every edge, painted under the nodes.
    BelowNodes,

    /// Only edges with a parented endpoint, painted above the nodes.
    AboveNodes,
}

/// What one edge layer needs from the canvas: its hub, the stroke, and the
/// focus and dash state of this commit.
#[derive(Clone, Copy)]
pub(crate) struct EdgePaint<'a> {
    /// The handle registry edges route through.
    pub(crate) hub: &'a HandleRegistry,

    /// The view's default edge options.
    pub(crate) defaults: Option<&'a DefaultEdgeOptions>,

    /// The edge stroke.
    pub(crate) stroke: nsh_core::color::Hsla,

    /// The edge stroke width in screen points, from `nshf-edge-width`.
    pub(crate) width: f32,

    /// The bright ink a selected, hovered or focused edge paints with:
    /// `nshf-edge-stroke-selected`, else `primary`.
    pub(crate) selected_stroke: nsh_core::color::Hsla,

    /// The marker ink when neither the marker nor the view names one.
    pub(crate) marker_fallback: Ink,

    /// The view's default marker color.
    pub(crate) default_marker_color: Option<&'a str>,

    /// The focused edge, if any.
    pub(crate) focused: Option<&'a str>,

    /// The edge under the pointer, if any.
    pub(crate) hovered: Option<&'a str>,

    /// The animated dash phase for this commit: a forward phase that
    /// increases each frame. The canvas offset is its negation, so the
    /// dashes move toward the edge's target.
    pub(crate) dash_offset: f64,

    /// How handles may pair, which decides where an edge may anchor.
    pub(crate) connection_mode: ConnectionMode,

    /// Whether selected edges paint above the others.
    pub(crate) elevate: bool,

    /// How the edge's `z_index` and selection combine.
    pub(crate) mode: ZIndexMode,

    /// The selected node ids, for an edge's endpoint lift.
    pub(crate) selected: &'a BTreeSet<String>,

    /// Which edges this layer paints.
    pub(crate) layer: EdgeLayer,

    /// The live offsets of a running node drag, so an endpoint follows it
    /// before the commit.
    pub(crate) offsets: Option<NodeOffsets<'a>>,
}

/// Whether `edge` belongs to `layer`: each edge paints once, so the layer
/// above the nodes takes the edges that touch a group's child and the layer
/// below takes the rest.
pub(crate) fn edge_in_layer(
    layer: EdgeLayer,
    edge: &EdgeRender,
    parented: &FxHashSet<&str>,
    mode: ZIndexMode,
) -> bool {
    // `manual` has no above layer: every edge paints below, ordered by its
    // own z-index.
    if mode == ZIndexMode::Manual {
        return layer == EdgeLayer::BelowNodes;
    }

    let in_subflow = edge_in_subflow(edge, parented);

    match layer {
        EdgeLayer::AboveNodes => in_subflow,
        EdgeLayer::BelowNodes => !in_subflow,
    }
}

/// The ids of the nodes that hold at least one child: the sub-flow containers.
///
/// A container stays in the container band even when it is itself a child of
/// another container; only its own children paint above it.
pub(crate) fn container_ids(nodes: &[NodeRender]) -> BTreeSet<&str> {
    nodes
        .iter()
        .filter_map(|node| node.parent_id.as_deref())
        .collect()
}

/// The ids of the nodes that have a parent: the sub-flow children.
///
/// Unlike [`container_ids`], which holds the parent ids themselves, this set
/// holds the child ids, so a hash lookup answers whether an edge endpoint
/// lives inside a group.
pub(crate) fn parented_ids(nodes: &[NodeRender]) -> FxHashSet<&str> {
    nodes
        .iter()
        .filter(|node| node.parent_id.is_some())
        .map(|node| node.id.as_str())
        .collect()
}

/// Whether one endpoint of `edge` lives inside a group, per the set of
/// parented node ids from [`parented_ids`].
pub(super) fn edge_in_subflow(edge: &EdgeRender, parented: &FxHashSet<&str>) -> bool {
    parented.contains(edge.source.as_str()) || parented.contains(edge.target.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A node with an id, a z-index and a parent link, for paint-order tests.
    fn ordered_node(id: &str, z: Option<i32>, parent: Option<&str>) -> NodeRender {
        let mut node = NodeRender::new(id, 0.0, 0.0, id);
        node.z_index = z;
        node.parent_id = parent.map(str::to_owned);
        node
    }

    /// Orders paint tests by the payloads they already hold.
    fn paint_order(
        nodes: &[NodeRender],
        mode: ZIndexMode,
        elevate: bool,
        selected: &[&str],
    ) -> Vec<String> {
        use std::rc::Rc;

        use crate::core::viewport::Point;

        let placed = super::super::place_nodes(Rc::new(nodes.to_vec()), Point::default());
        let selected: BTreeSet<String> = selected.iter().map(|id| (*id).to_owned()).collect();
        let mut ordered: Vec<PlacedNode<'_>> = placed.iter().collect();
        sort_nodes_for_paint(&mut ordered, mode, elevate, &selected, &placed);

        ordered
            .iter()
            .map(|entry| entry.payload.id.clone())
            .collect()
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
    fn a_node_that_holds_a_child_is_a_container() {
        let mut parent = NodeRender::new("p", 0.0, 0.0, "P");
        parent.width = Some(300.0);
        parent.height = Some(200.0);
        let mut child = NodeRender::new("c", 20.0, 20.0, "C");
        child.parent_id = Some("p".to_owned());
        let mut nested = NodeRender::new("n", 10.0, 10.0, "N");
        nested.parent_id = Some("c".to_owned());
        let nodes = vec![parent, child, nested, NodeRender::new("d", 400.0, 0.0, "D")];

        let containers = container_ids(&nodes);

        assert_eq!(
            containers,
            BTreeSet::from(["p", "c"]),
            "a node with a child is a container, even when it is a child itself"
        );
        assert!(
            !containers.contains("d"),
            "a childless node stays in the regular band"
        );
    }

    #[test]
    fn an_edge_belongs_to_exactly_one_layer() {
        let mut parent = NodeRender::new("p", 0.0, 0.0, "P");
        parent.width = Some(300.0);
        parent.height = Some(200.0);
        let mut child = NodeRender::new("c", 20.0, 20.0, "C");
        child.parent_id = Some("p".to_owned());
        let nodes = vec![parent, child, NodeRender::new("d", 400.0, 0.0, "D")];
        let parented = parented_ids(&nodes);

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
            &parented,
            ZIndexMode::Basic
        ));
        assert!(!edge_in_layer(
            EdgeLayer::BelowNodes,
            &child_edge,
            &parented,
            ZIndexMode::Basic
        ));
        assert!(edge_in_layer(
            EdgeLayer::BelowNodes,
            &root_edge,
            &parented,
            ZIndexMode::Basic
        ));
        assert!(!edge_in_layer(
            EdgeLayer::AboveNodes,
            &root_edge,
            &parented,
            ZIndexMode::Basic
        ));

        // Manual mode paints every edge below, whatever it touches.
        for edge in [&child_edge, &root_edge] {
            assert!(edge_in_layer(
                EdgeLayer::BelowNodes,
                edge,
                &parented,
                ZIndexMode::Manual
            ));
            assert!(!edge_in_layer(
                EdgeLayer::AboveNodes,
                edge,
                &parented,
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
        let parented = parented_ids(&nodes);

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

        assert!(edge_in_subflow(&child_edge, &parented), "a child's edge");
        assert!(
            !edge_in_subflow(&root_edge, &parented),
            "an edge between roots stays under the nodes"
        );
    }

    #[test]
    fn parented_ids_matches_the_scan_semantics_for_duplicate_ids() {
        // `x` appears twice: once as a root, once parented. The old scan
        // answered true for `x` because any parented match counts, and the
        // set keeps that: `x` is in it because one of its copies is parented.
        let nodes = vec![
            ordered_node("p", None, None),
            ordered_node("c", None, Some("p")),
            ordered_node("d", None, None),
            ordered_node("x", None, None),
            ordered_node("x", None, Some("p")),
            ordered_node("y", None, None),
            ordered_node("y", None, None),
        ];
        let parented = parented_ids(&nodes);

        assert_eq!(
            parented,
            ["c", "x"].into_iter().collect::<FxHashSet<_>>(),
            "only ids with a parented copy are parented"
        );

        let scanned = |edge: &EdgeRender| {
            [edge.source.as_str(), edge.target.as_str()]
                .iter()
                .any(|id| {
                    nodes
                        .iter()
                        .any(|node| node.id == *id && node.parent_id.is_some())
                })
        };

        let edges = [
            // A child endpoint.
            EdgeRender {
                id: "e1".to_owned(),
                source: "c".to_owned(),
                target: "d".to_owned(),
                ..EdgeRender::default()
            },
            // A root endpoint only.
            EdgeRender {
                id: "e2".to_owned(),
                source: "d".to_owned(),
                target: "p".to_owned(),
                ..EdgeRender::default()
            },
            // A duplicate id with one parented copy.
            EdgeRender {
                id: "e3".to_owned(),
                source: "x".to_owned(),
                target: "d".to_owned(),
                ..EdgeRender::default()
            },
            // A duplicate id with no parented copy on the source side (the
            // target `x` is parented, so both implementations agree `true`).
            EdgeRender {
                id: "e4".to_owned(),
                source: "y".to_owned(),
                target: "x".to_owned(),
                ..EdgeRender::default()
            },
            // An unknown endpoint.
            EdgeRender {
                id: "e5".to_owned(),
                source: "missing".to_owned(),
                target: "d".to_owned(),
                ..EdgeRender::default()
            },
        ];

        for edge in &edges {
            assert_eq!(
                edge_in_subflow(edge, &parented),
                scanned(edge),
                "the set check agrees with the scan for edge {} ({} -> {})",
                edge.id,
                edge.source,
                edge.target
            );
        }

        // An empty graph parents nothing.
        assert!(!edge_in_subflow(&edges[0], &parented_ids(&[])));

        // Both endpoints parented still paints above, through the `||`.
        let both = EdgeRender {
            id: "e6".to_owned(),
            source: "c".to_owned(),
            target: "x".to_owned(),
            ..EdgeRender::default()
        };
        assert!(edge_in_subflow(&both, &parented));
    }
}
