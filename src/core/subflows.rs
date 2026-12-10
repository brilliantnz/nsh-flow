//! Sub-flow geometry: parent-relative node positions resolved into flow
//! coordinates.
//!
//! A node with a `parent_id` carries a position relative to its parent's box.
//! The canvas needs one flow-space box per node for painting, hit testing,
//! routing and bounds, so the chain is resolved once per commit through
//! [`absolute_boxes`] instead of at every use.

use std::collections::HashMap;

use crate::core::elements::{Node, NodeExtent, Size};
use crate::core::viewport::{Point, Rect, clamp_axis};

/// One node's geometry, as the sub-flow resolver reads it.
///
/// The canvas builds these from its payload nodes and the core builds them
/// from [`Node`]s, so one resolver serves both without copying payloads.
#[derive(Debug, Clone, Copy)]
pub struct Placement<'a> {
    /// Stable identifier.
    pub id: &'a str,

    /// Position in the parent's box, or in flow coordinates for a root.
    pub position: Point,

    /// The node's box size.
    pub size: Size,

    /// The fraction of the box the position refers to, when the node sets one.
    pub origin: Option<Point>,

    /// The node this one is placed inside.
    pub parent_id: Option<&'a str>,

    /// Where the position is clamped.
    pub extent: Option<NodeExtent>,

    /// Whether this node grows its parent's box.
    pub expand_parent: bool,
}

/// Places every node in flow coordinates.
///
/// A node's box is its parent's box corner plus its own position, offset back
/// by its origin fraction of its own size. A node with `expand_parent` also
/// grows to hold its direct children. A missing parent, or a cycle in the
/// links, leaves the node at its own position as a root, so a malformed graph
/// still paints.
///
/// Ids are expected to be unique: a duplicate is placed once from its last
/// entry, and every copy of the id shares that box.
#[must_use]
pub fn absolute_boxes(nodes: &[Placement<'_>], node_origin: Point) -> HashMap<String, Rect> {
    let mut resolver = Resolver::new(nodes, node_origin);
    resolver.resolve_all();

    resolver.boxes
}

/// The box of one node, resolving the parent chain through `nodes`.
#[must_use]
pub fn absolute_box_of<N: PlacementNode>(
    id: &str,
    nodes: &[N],
    node_origin: Point,
) -> Option<Rect> {
    let placements: Vec<Placement<'_>> = nodes.iter().map(PlacementNode::placement).collect();

    absolute_boxes(&placements, node_origin).get(id).copied()
}

/// What [`absolute_box_of`] needs from a node type.
pub trait PlacementNode {
    /// The node's geometry.
    fn placement(&self) -> Placement<'_>;
}

impl<T> PlacementNode for Node<T> {
    fn placement(&self) -> Placement<'_> {
        Placement {
            id: &self.id,
            position: self.position,
            size: node_size(self),
            origin: self.origin,
            parent_id: self.parent_id.as_deref(),
            extent: self.extent,
            expand_parent: self.expand_parent,
        }
    }
}

/// The resolver's node size: the measured size, else the declared or initial
/// size, else zero.
///
/// This is not the painted box. The view layer has its own policy with a
/// fallback size, so a node with no measured, declared, or initial size
/// resolves to zero here and paints at the fallback box there.
#[must_use]
pub fn node_size<T>(node: &Node<T>) -> Size {
    node.measured.unwrap_or_else(|| Size {
        width: node.width.or(node.initial_width).unwrap_or(0.0),
        height: node.height.or(node.initial_height).unwrap_or(0.0),
    })
}

/// Builds a parent-to-children index over `items` in one pass.
///
/// Items without a parent are skipped. An item whose parent id names no
/// item in the list is still indexed under that id, so a walk from that id
/// reaches it just as a scan for children would. Children keep their
/// input order under each parent.
#[must_use]
pub(crate) fn children_index<'a, T>(
    items: &'a [T],
    parent: impl Fn(&'a T) -> Option<&'a str>,
) -> HashMap<&'a str, Vec<&'a T>> {
    let mut index: HashMap<&'a str, Vec<&'a T>> = HashMap::with_capacity(items.len());

    for item in items {
        if let Some(parent) = parent(item) {
            index.entry(parent).or_default().push(item);
        }
    }

    index
}

/// One node while the resolver walks it.
struct Resolver<'a> {
    nodes: &'a [Placement<'a>],
    node_origin: Point,
    index: HashMap<&'a str, usize>,
    children: HashMap<&'a str, Vec<usize>>,
    state: Vec<State>,
    declared: Vec<Rect>,
    boxes: HashMap<String, Rect>,
}

/// Where the resolver is on one node.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// Not resolved yet.
    Pending,

    /// On the walk stack: a link back here closes a cycle.
    Visiting,

    /// Resolved.
    Done,
}

impl<'a> Resolver<'a> {
    fn new(nodes: &'a [Placement<'a>], node_origin: Point) -> Self {
        let mut index = HashMap::with_capacity(nodes.len());
        let mut children: HashMap<&str, Vec<usize>> = HashMap::new();

        for (position, node) in nodes.iter().enumerate() {
            index.insert(node.id, position);

            if let Some(parent) = node.parent_id {
                children.entry(parent).or_default().push(position);
            }
        }

        Self {
            nodes,
            node_origin,
            index,
            children,
            state: vec![State::Pending; nodes.len()],
            declared: vec![Rect::default(); nodes.len()],
            boxes: HashMap::with_capacity(nodes.len()),
        }
    }

    fn resolve_all(&mut self) {
        for start in 0..self.nodes.len() {
            if self.state[start] == State::Done {
                continue;
            }

            let mut stack = vec![start];

            while let Some(&top) = stack.last() {
                if self.state[top] == State::Done {
                    stack.pop();
                    continue;
                }

                if self.state[top] == State::Pending {
                    self.state[top] = State::Visiting;

                    if let Some(parent) = self.parent_of(top)
                        && self.state[parent] == State::Pending
                    {
                        stack.push(parent);
                        continue;
                    }
                }

                // The parent is resolved, absent, or still on the stack: a
                // link back to a visiting node closes a cycle, so the node is
                // placed as a root instead of waiting forever.
                let clamping_parent = self
                    .parent_of(top)
                    .filter(|parent| self.state[*parent] == State::Done);
                self.place(top, clamping_parent);

                stack.pop();
            }
        }

        self.expand_parents();
    }

    /// Grows every expanding parent to hold its direct children, deepest first
    /// so an expanding child has already grown before its parent reads it.
    fn expand_parents(&mut self) {
        let mut order: Vec<usize> = (0..self.nodes.len()).collect();
        order.sort_by_key(|position| std::cmp::Reverse(self.depth(*position)));

        for position in order {
            if !self.nodes[position].expand_parent {
                continue;
            }

            let mut expanded = self.declared[position];
            let children = self
                .children
                .get(self.nodes[position].id)
                .cloned()
                .unwrap_or_default();

            for child in children {
                if let Some(child_box) = self.boxes.get(self.nodes[child].id) {
                    expanded = expanded.union(*child_box);
                }
            }

            self.boxes
                .insert(self.nodes[position].id.to_owned(), expanded);
        }
    }

    /// How many links separate `position` from a root.
    fn depth(&self, position: usize) -> usize {
        let mut depth = 0;
        let mut current = position;

        while depth < self.nodes.len() {
            match self.parent_of(current) {
                Some(parent) => {
                    depth += 1;
                    current = parent;
                }
                None => break,
            }
        }

        depth
    }

    /// The resolved index of a node's parent, when it exists in the graph.
    fn parent_of(&self, position: usize) -> Option<usize> {
        self.nodes[position]
            .parent_id
            .and_then(|id| self.index.get(id).copied())
    }

    /// Resolves one node whose parent is either absent or already resolved.
    fn place(&mut self, position: usize, parent: Option<usize>) {
        let node = &self.nodes[position];
        let origin = node.origin.unwrap_or(self.node_origin);
        let base = parent.map_or(Point::default(), |parent| {
            let parent_box = &self.declared[parent];
            Point {
                x: parent_box.x,
                y: parent_box.y,
            }
        });
        let size = node.size;

        let mut left = base.x + node.position.x - size.width * origin.x;
        let mut top = base.y + node.position.y - size.height * origin.y;

        // A parent that expands to hold this node must not clamp it: the whole
        // point of the expansion is letting the child overflow.
        let clamp = match node.extent {
            Some(NodeExtent::Rect(rect)) => Some(rect),
            Some(NodeExtent::Parent) if !node.expand_parent => {
                parent.map(|parent| self.declared[parent])
            }
            _ => None,
        };

        if let Some(clamp) = clamp {
            left = clamp_axis(left, clamp.x, clamp.x + clamp.width - size.width);
            top = clamp_axis(top, clamp.y, clamp.y + clamp.height - size.height);
        }

        let declared = Rect {
            x: left,
            y: top,
            width: size.width,
            height: size.height,
        };

        self.declared[position] = declared;
        self.boxes.insert(node.id.to_owned(), declared);
        self.state[position] = State::Done;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(width: f64, height: f64) -> Size {
        Size { width, height }
    }

    fn placement<'a>(id: &'a str, x: f64, y: f64, parent: Option<&'a str>) -> Placement<'a> {
        Placement {
            id,
            position: Point { x, y },
            size: size(100.0, 50.0),
            origin: None,
            parent_id: parent,
            extent: None,
            expand_parent: false,
        }
    }

    #[test]
    fn a_child_sits_inside_its_parent_two_levels_deep() {
        let nodes = [
            placement("root", 40.0, 20.0, None),
            placement("child", 10.0, 5.0, Some("root")),
            placement("grandchild", 3.0, 2.0, Some("child")),
        ];

        let boxes = absolute_boxes(&nodes, Point::default());

        assert_eq!(
            boxes["root"],
            Rect {
                x: 40.0,
                y: 20.0,
                width: 100.0,
                height: 50.0
            },
            "a root keeps its own position"
        );
        assert_eq!(
            (boxes["child"].x, boxes["child"].y),
            (50.0, 25.0),
            "a child adds the parent's corner to its own position"
        );
        assert_eq!(
            (boxes["grandchild"].x, boxes["grandchild"].y),
            (53.0, 27.0),
            "a grandchild adds the resolved parent box, not the root"
        );
    }

    #[test]
    fn a_node_origin_offsets_its_own_box() {
        let mut node = placement("a", 100.0, 100.0, None);
        node.origin = Some(Point { x: 0.5, y: 0.5 });

        let boxes = absolute_boxes(&[node], Point::default());

        assert_eq!(
            (boxes["a"].x, boxes["a"].y),
            (50.0, 75.0),
            "a center origin makes the position the box's center"
        );
    }

    #[test]
    fn a_global_origin_applies_when_the_node_sets_none() {
        let nodes = [placement("a", 100.0, 100.0, None)];

        let boxes = absolute_boxes(&nodes, Point { x: 0.5, y: 0.5 });

        assert_eq!(
            (boxes["a"].x, boxes["a"].y),
            (50.0, 75.0),
            "the global origin fills in for every node without its own"
        );
    }

    #[test]
    fn a_parent_extent_clamps_the_child_inside_the_parent() {
        let mut child = placement("child", 900.0, 900.0, Some("root"));
        child.extent = Some(NodeExtent::Parent);
        let mut root = placement("root", 10.0, 10.0, None);
        root.size = size(200.0, 100.0);

        let boxes = absolute_boxes(&[root, child], Point::default());

        assert_eq!(
            (boxes["child"].x, boxes["child"].y),
            (110.0, 60.0),
            "the child's box stops at the parent's right and bottom edges"
        );
    }

    #[test]
    fn a_rect_extent_clamps_in_flow_coordinates() {
        let mut node = placement("a", 500.0, 500.0, None);
        node.extent = Some(NodeExtent::Rect(Rect {
            x: 0.0,
            y: 0.0,
            width: 200.0,
            height: 100.0,
        }));

        let boxes = absolute_boxes(&[node], Point::default());

        assert_eq!(
            (boxes["a"].x, boxes["a"].y),
            (100.0, 50.0),
            "a rect extent is not relative to a parent"
        );
    }

    #[test]
    fn expand_parent_grows_the_parent_box_to_hold_the_child() {
        let mut root = placement("root", 100.0, 100.0, None);
        root.size = size(200.0, 100.0);
        root.expand_parent = true;
        let child = placement("child", 300.0, 20.0, Some("root"));

        let boxes = absolute_boxes(&[root, child], Point::default());

        assert_eq!(
            boxes["root"],
            Rect {
                x: 100.0,
                y: 100.0,
                width: 400.0,
                height: 100.0
            },
            "the parent grows to the child's right edge and keeps its corner"
        );
    }

    #[test]
    fn an_expanding_parent_does_not_clamp_its_child() {
        let mut child = placement("child", 400.0, 20.0, Some("root"));
        child.extent = Some(NodeExtent::Parent);
        child.expand_parent = true;
        let mut root = placement("root", 0.0, 0.0, None);
        root.size = size(100.0, 100.0);
        root.expand_parent = true;

        let boxes = absolute_boxes(&[root, child], Point::default());

        assert_eq!(
            (boxes["child"].x, boxes["child"].y),
            (400.0, 20.0),
            "a node that expands its parent is not clamped, and the parent grows"
        );
        assert_eq!(
            boxes["root"].width, 500.0,
            "the parent's box reaches the child's right edge"
        );
    }

    #[test]
    fn a_missing_parent_leaves_the_node_at_its_own_position() {
        let nodes = [placement("orphan", 30.0, 40.0, Some("gone"))];

        let boxes = absolute_boxes(&nodes, Point::default());

        assert_eq!(
            (boxes["orphan"].x, boxes["orphan"].y),
            (30.0, 40.0),
            "an orphan paints where its payload puts it"
        );
    }

    #[test]
    fn a_cycle_resolves_every_node_without_looping() {
        let nodes = [
            placement("a", 10.0, 0.0, Some("b")),
            placement("b", 20.0, 0.0, Some("a")),
        ];

        let boxes = absolute_boxes(&nodes, Point::default());

        assert_eq!(
            (boxes["a"].x, boxes["b"].x),
            (30.0, 20.0),
            "one link in the cycle breaks and the other resolves from it"
        );
    }

    #[test]
    fn initial_sizes_fill_in_before_a_zero_box() {
        let node = Node::<()> {
            width: None,
            initial_width: Some(120.0),
            initial_height: Some(40.0),
            ..Node::default()
        };
        let measured = Node::<()> {
            measured: Some(size(200.0, 90.0)),
            initial_width: Some(120.0),
            ..Node::default()
        };
        let declared = Node::<()> {
            width: Some(70.0),
            initial_width: Some(120.0),
            ..Node::default()
        };

        assert_eq!(node_size(&node), size(120.0, 40.0));
        assert_eq!(
            node_size(&measured),
            size(200.0, 90.0),
            "a measurement wins over every declared size"
        );
        assert_eq!(
            node_size(&declared),
            size(70.0, 0.0),
            "a declared width wins over the initial one"
        );
    }

    #[test]
    fn absolute_box_of_follows_the_parent_chain() {
        let nodes = [
            Node::<()> {
                id: "root".to_owned(),
                position: Point { x: 10.0, y: 10.0 },
                width: Some(100.0),
                height: Some(100.0),
                ..Node::default()
            },
            Node::<()> {
                id: "child".to_owned(),
                position: Point { x: 5.0, y: 5.0 },
                parent_id: Some("root".to_owned()),
                width: Some(20.0),
                height: Some(20.0),
                ..Node::default()
            },
        ];

        let found = absolute_box_of("child", &nodes, Point::default());

        assert_eq!(
            found.map(|rect| (rect.x, rect.y)),
            Some((15.0, 15.0)),
            "the single-node lookup resolves the parent"
        );
    }

    #[test]
    fn children_index_groups_by_parent_and_skips_parentless_items() {
        let nodes = [
            placement("root", 0.0, 0.0, None),
            placement("child", 0.0, 0.0, Some("root")),
            placement("sibling", 0.0, 0.0, Some("root")),
            placement("grandchild", 0.0, 0.0, Some("child")),
            placement("orphan", 0.0, 0.0, Some("gone")),
        ];

        let index = children_index(&nodes, |node| node.parent_id);
        let child_ids = |parent: &str| -> Vec<&str> {
            index
                .get(parent)
                .map_or_default(|children| children.iter().map(|node| node.id).collect())
        };

        assert_eq!(
            child_ids("root"),
            ["child", "sibling"],
            "two children sharing one parent group together in input order"
        );
        assert_eq!(
            child_ids("child"),
            ["grandchild"],
            "a grandchild groups under its own parent"
        );
        assert_eq!(
            child_ids("gone"),
            ["orphan"],
            "a child naming a missing parent is indexed under that id"
        );
        assert!(
            !index.values().flatten().any(|node| node.id == "root"),
            "a parentless root is skipped"
        );
        assert_eq!(
            index.get("root").map(Vec::len),
            Some(2),
            "the shared parent entry holds both children"
        );
    }
}
