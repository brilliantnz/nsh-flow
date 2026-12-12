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
    #[cfg(test)]
    count_resolution();

    let mut resolver = Resolver::new(nodes, node_origin);
    resolver.resolve_all();

    let mut boxes = HashMap::with_capacity(nodes.len());

    for (position, node) in nodes.iter().enumerate() {
        boxes.insert(node.id.to_owned(), resolver.shared_box(position));
    }

    boxes
}

/// Places every node in flow coordinates, one box per input position.
///
/// The parallel form of [`absolute_boxes`] for callers that already iterate
/// the nodes in order: entry `i` is the box of `nodes[i]`, with duplicate ids
/// sharing the one box their id resolves to, exactly as the map form pairs
/// every copy with that box. Resolving by position keeps the shared-box
/// lookup off a string-keyed map on the per-commit placement path.
#[must_use]
pub(crate) fn absolute_boxes_by_index(nodes: &[Placement<'_>], node_origin: Point) -> Vec<Rect> {
    #[cfg(test)]
    count_resolution();

    let mut resolver = Resolver::new(nodes, node_origin);
    resolver.resolve_all();

    (0..nodes.len())
        .map(|position| resolver.shared_box(position))
        .collect()
}

// Counts resolver runs on the current thread, so a test can assert that a
// query resolves the graph once. Test builds only.
#[cfg(test)]
thread_local! {
    static RESOLUTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Resets the current thread's resolver-run count.
#[cfg(test)]
pub(crate) fn reset_resolution_count() {
    RESOLUTIONS.with(|count| count.set(0));
}

/// How many times the resolver ran on the current thread since the reset.
#[cfg(test)]
pub(crate) fn resolution_count() -> usize {
    RESOLUTIONS.with(std::cell::Cell::get)
}

/// Records one resolver run on the current thread.
#[cfg(test)]
fn count_resolution() {
    RESOLUTIONS.with(|count| count.set(count.get() + 1));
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
    /// The final box per id, held at the slot of the id's last entry.
    ///
    /// Every copy of a duplicate id writes the one shared slot in resolution
    /// order, so the slot ends with the same box the string-keyed map this
    /// replaces held for the id; readers resolve a position through
    /// [`Self::canonical`] first.
    boxes: Vec<Option<Rect>>,
    /// The last entry naming each position's id, parallel to `nodes`.
    canonical: Vec<usize>,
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

        let canonical: Vec<usize> = nodes.iter().map(|node| index[node.id]).collect();

        Self {
            nodes,
            node_origin,
            index,
            children,
            state: vec![State::Pending; nodes.len()],
            declared: vec![Rect::default(); nodes.len()],
            boxes: vec![None; nodes.len()],
            canonical,
        }
    }

    fn resolve_all(&mut self) {
        self.resolve_placements();
        self.expand_parents();
    }

    /// Resolves every node's declared box, parents before children.
    fn resolve_placements(&mut self) {
        // One walk stack reused across roots: the inner loop always drains
        // it, so `clear` only preserves capacity, which grows to the deepest
        // chain once instead of allocating per unfinished root.
        let mut stack: Vec<usize> = Vec::new();

        for start in 0..self.nodes.len() {
            if self.state[start] == State::Done {
                continue;
            }

            stack.clear();
            stack.push(start);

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
    }

    /// Grows every expanding parent to hold its direct children, deepest first
    /// so an expanding child has already grown before its parent reads it.
    fn expand_parents(&mut self) {
        // Most graphs have no expanding node: skip the ordering pass entirely.
        if !self.nodes.iter().any(|node| node.expand_parent) {
            return;
        }

        let order = self.expansion_order();

        // Split the fields so the loop reads the child index and the declared
        // boxes while writing the resolved ones, without cloning either.
        let nodes = self.nodes;
        let children = &self.children;
        let declared = &self.declared;
        let canonical = &self.canonical;
        let boxes = &mut self.boxes;

        for position in order {
            if !nodes[position].expand_parent {
                continue;
            }

            let mut expanded = declared[position];

            if let Some(child_positions) = children.get(nodes[position].id) {
                for &child in child_positions {
                    if let Some(child_box) = boxes[canonical[child]] {
                        expanded = expanded.union(child_box);
                    }
                }
            }

            boxes[canonical[position]] = Some(expanded);
        }
    }

    /// Node indices in the legacy expansion order: deepest first, ties by
    /// input position.
    fn expansion_order(&self) -> Vec<usize> {
        let count = self.nodes.len();

        let depths = self.depths();

        debug_assert!(
            depths.iter().all(|&depth| depth <= count),
            "depths saturate at the node count, got {depths:?}",
        );

        // Counting sort by depth, deepest first. `depths` saturates at the
        // node count, so `count + 1` slots cover every possible depth
        // without a comparison sort or a vector per depth.
        let mut offsets = vec![0; count + 1];

        for &depth in &depths {
            offsets[depth] += 1;
        }

        // Turn the per-depth frequencies into each depth's starting slot in
        // the output, walking deepest first so deeper nodes land first.
        let mut next_slot = 0;

        for depth in (0..=count).rev() {
            let frequency = offsets[depth];

            offsets[depth] = next_slot;
            next_slot += frequency;
        }

        let mut order = vec![0; count];

        // Placing nodes in input order fills each depth's slots from low to
        // high, so ties stay in input-position order as the sort required.
        for (position, &depth) in depths.iter().enumerate() {
            order[offsets[depth]] = position;
            offsets[depth] += 1;
        }

        order
    }

    /// How many links separate each node from a root, saturated at the node
    /// count when the chain reaches a cycle.
    ///
    /// Every chain walked here is memoized, so each node is visited once: the
    /// legacy per-node walk re-walked the same chain for every node, which is
    /// quadratic on a deep chain. The saturation matches the legacy walk,
    /// which stopped after node-count steps on a cycle.
    fn depths(&self) -> Vec<usize> {
        let count = self.nodes.len();
        let mut depths: Vec<Option<usize>> = vec![None; count];
        let mut on_path = vec![false; count];
        let mut path: Vec<usize> = Vec::new();

        for start in 0..count {
            if depths[start].is_some() {
                continue;
            }

            path.clear();

            let mut current = start;
            let mut from_root = false;

            let base = loop {
                if let Some(known) = depths[current] {
                    break Some(known);
                }

                if on_path[current] {
                    // The walk re-entered this path: a cycle.
                    break None;
                }

                on_path[current] = true;
                path.push(current);

                if let Some(parent) = self.parent_of(current) {
                    current = parent;
                } else {
                    from_root = true;
                    break Some(0);
                }
            };

            for (steps, node) in path.iter().rev().enumerate() {
                depths[*node] = Some(match base {
                    None => count,
                    // A known saturated depth means the tail enters a cycle:
                    // the legacy walk kept walking until it hit the count, so
                    // every node before the cycle saturates too.
                    Some(base) if base == count => count,
                    Some(base) if from_root => base + steps,
                    Some(base) => base + 1 + steps,
                });
                on_path[*node] = false;
            }
        }

        depths.into_iter().map(|depth| depth.unwrap_or(0)).collect()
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
        let slot = self.canonical[position];
        self.boxes[slot] = Some(declared);
        self.state[position] = State::Done;
    }

    /// The final box of the id `position` names: the shared slot every copy
    /// of that id wrote, so duplicate copies read the one box.
    fn shared_box(&self, position: usize) -> Rect {
        self.boxes[self.canonical[position]]
            .expect("every placed node resolves a box before it is read")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use proptest::prelude::{Strategy, any, prop, prop_assert_eq};
    use proptest::test_runner::{Config, RngAlgorithm, TestCaseError, TestRng, TestRunner};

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

    /// A small deterministic runner: fixed seed, limited cases.
    fn runner() -> TestRunner {
        TestRunner::new_with_rng(
            Config {
                cases: 128,
                failure_persistence: None,
                ..Config::default()
            },
            TestRng::deterministic_rng(RngAlgorithm::XorShift),
        )
    }

    /// The pre-optimization expansion pass, kept verbatim as the differential
    /// reference: a per-node depth walk, a sort, and a cloned child list.
    fn legacy_boxes(nodes: &[Placement<'_>], node_origin: Point) -> HashMap<String, Rect> {
        let mut resolver = Resolver::new(nodes, node_origin);
        resolver.resolve_placements();

        let mut order: Vec<usize> = (0..resolver.nodes.len()).collect();
        order.sort_by_key(|position| std::cmp::Reverse(legacy_depth(&resolver, *position)));

        for position in order {
            if !resolver.nodes[position].expand_parent {
                continue;
            }

            let mut expanded = resolver.declared[position];
            let children = resolver
                .children
                .get(resolver.nodes[position].id)
                .cloned()
                .unwrap_or_default();

            for child in children {
                if let Some(child_box) = resolver.boxes[resolver.canonical[child]] {
                    expanded = expanded.union(child_box);
                }
            }

            let slot = resolver.canonical[position];
            resolver.boxes[slot] = Some(expanded);
        }

        let mut boxes = HashMap::with_capacity(resolver.nodes.len());

        for (position, node) in resolver.nodes.iter().enumerate() {
            boxes.insert(node.id.to_owned(), resolver.shared_box(position));
        }

        boxes
    }

    /// The legacy depth walk, kept verbatim: it saturates at the node count
    /// when the chain reaches a cycle.
    fn legacy_depth(resolver: &Resolver<'_>, position: usize) -> usize {
        let mut depth = 0;
        let mut current = position;

        while depth < resolver.nodes.len() {
            match resolver.parent_of(current) {
                Some(parent) => {
                    depth += 1;
                    current = parent;
                }
                None => break,
            }
        }

        depth
    }

    /// A generated node: ids repeat, parents may be missing, links may cycle.
    #[derive(Debug, Clone)]
    struct RawNode {
        id: String,
        position: Point,
        size: Size,
        origin: Option<Point>,
        parent_id: Option<String>,
        extent: Option<NodeExtent>,
        expand_parent: bool,
    }

    impl RawNode {
        fn placement(&self) -> Placement<'_> {
            Placement {
                id: &self.id,
                position: self.position,
                size: self.size,
                origin: self.origin,
                parent_id: self.parent_id.as_deref(),
                extent: self.extent,
                expand_parent: self.expand_parent,
            }
        }
    }

    /// How many distinct node ids the generator draws from.
    const NODE_POOL: u8 = 12;

    /// How many parent ids it draws from: the tail names no node.
    const PARENT_POOL: u8 = 15;

    /// Builds one node, with `expand_parent` allowed or forced off.
    fn raw_node(allow_expand: bool) -> impl Strategy<Value = RawNode> {
        (
            0..NODE_POOL,
            -50.0..50.0f64,
            -50.0..50.0f64,
            0.0..200.0f64,
            0.0..200.0f64,
            prop::option::of(0..PARENT_POOL),
            prop::option::of((-1.0..1.0f64, -1.0..1.0f64)),
            prop::option::of(0..3u8),
            any::<bool>(),
        )
            .prop_map(
                move |(id, x, y, width, height, parent, origin, extent, expand)| RawNode {
                    id: format!("n{id}"),
                    position: Point { x, y },
                    size: Size { width, height },
                    origin: origin.map(|(x, y)| Point { x, y }),
                    parent_id: parent.map(|index| format!("n{index}")),
                    extent: match extent {
                        Some(0) => Some(NodeExtent::Parent),
                        Some(_) => Some(NodeExtent::Rect(Rect {
                            x: -10.0,
                            y: -10.0,
                            width: 120.0,
                            height: 80.0,
                        })),
                        None => None,
                    },
                    expand_parent: allow_expand && expand,
                },
            )
    }

    /// Asserts the optimized resolver returns exactly the legacy boxes.
    ///
    /// A mismatch returns a test-case error instead of panicking, so proptest
    /// can shrink it to a minimal input.
    fn assert_matches_legacy(raw: &[RawNode], node_origin: Point) -> Result<(), TestCaseError> {
        let placements: Vec<Placement<'_>> = raw.iter().map(RawNode::placement).collect();
        let fast = absolute_boxes(&placements, node_origin);
        let legacy = legacy_boxes(&placements, node_origin);

        prop_assert_eq!(
            fast,
            legacy,
            "placements: {:?}, origin: {:?}",
            raw,
            node_origin
        );

        Ok(())
    }

    #[test]
    fn the_fast_resolver_matches_the_legacy_output_for_expanding_forests() {
        let mut runner = runner();
        let result = runner.run(
            &(
                prop::collection::vec(raw_node(true), 0..40),
                (-1.0..1.0f64, -1.0..1.0f64),
            ),
            |(raw, (origin_x, origin_y))| {
                assert_matches_legacy(
                    &raw,
                    Point {
                        x: origin_x,
                        y: origin_y,
                    },
                )?;

                Ok(())
            },
        );

        assert!(result.is_ok(), "expanding forests must match: {result:?}");
    }

    #[test]
    fn the_fast_resolver_matches_the_legacy_output_without_expansion() {
        let mut runner = runner();
        let result = runner.run(&prop::collection::vec(raw_node(false), 0..40), |raw| {
            assert_matches_legacy(&raw, Point::default())?;

            Ok(())
        });

        assert!(result.is_ok(), "plain forests must match: {result:?}");
    }

    #[test]
    fn an_expanding_cycle_matches_the_legacy_output() {
        let chain = |id: &str, parent: Option<&str>, expand_parent: bool| RawNode {
            id: id.to_owned(),
            position: Point { x: 10.0, y: 5.0 },
            size: size(150.0, 56.0),
            origin: None,
            parent_id: parent.map(str::to_owned),
            extent: None,
            expand_parent,
        };
        let raw = [
            chain("a", Some("b"), true),
            chain("b", Some("a"), true),
            chain("c", Some("a"), true),
            chain("d", Some("c"), true),
        ];

        assert_matches_legacy(&raw, Point::default()).expect("an expanding cycle must match");
    }

    #[test]
    fn a_thousand_node_chain_matches_the_legacy_output() {
        let raw: Vec<RawNode> = (0..=1000usize)
            .map(|level| RawNode {
                id: format!("c{level}"),
                position: Point { x: 10.0, y: 5.0 },
                size: size(150.0, 56.0),
                origin: None,
                parent_id: level.checked_sub(1).map(|parent| format!("c{parent}")),
                extent: None,
                expand_parent: true,
            })
            .collect();

        assert_matches_legacy(&raw, Point::default()).expect("a deep chain must match");

        let placements: Vec<Placement<'_>> = raw.iter().map(RawNode::placement).collect();
        let boxes = absolute_boxes(&placements, Point::default());

        assert_eq!(boxes.len(), 1001, "every chain node resolves");
    }

    /// Asserts the counting sort in `expansion_order` reproduces the sorted
    /// reference exactly: deepest first, ties by input position.
    ///
    /// Returns the depths it compared, so a case can pin them directly.
    fn assert_expansion_order_matches_sorted_reference(
        nodes: &[Placement<'_>],
        case: &str,
    ) -> Vec<usize> {
        let resolver = Resolver::new(nodes, Point::default());
        let depths = resolver.depths();

        assert!(
            depths.iter().all(|&depth| depth <= nodes.len()),
            "{case}: depths saturate at count, got {depths:?}",
        );

        let mut expected: Vec<usize> = (0..nodes.len()).collect();
        expected.sort_by_key(|position| (std::cmp::Reverse(depths[*position]), *position));

        assert_eq!(
            resolver.expansion_order(),
            expected,
            "{case}: depths {depths:?}"
        );

        depths
    }

    #[test]
    fn expansion_order_matches_the_sorted_reference() {
        let flat_roots = [
            placement("a", 0.0, 0.0, None),
            placement("b", 0.0, 0.0, None),
            placement("c", 0.0, 0.0, None),
        ];

        let chain = [
            placement("root", 0.0, 0.0, None),
            placement("child", 0.0, 0.0, Some("root")),
            placement("grandchild", 0.0, 0.0, Some("child")),
            placement("great_grandchild", 0.0, 0.0, Some("grandchild")),
        ];

        let mixed_depths = [
            placement("root", 0.0, 0.0, None),
            placement("first_child", 0.0, 0.0, Some("root")),
            placement("second_child", 0.0, 0.0, Some("root")),
            placement("first_grandchild", 0.0, 0.0, Some("first_child")),
            placement("second_grandchild", 0.0, 0.0, Some("second_child")),
            placement("other_root", 0.0, 0.0, None),
        ];

        let cycle = [
            placement("root", 0.0, 0.0, None),
            placement("d", 0.0, 0.0, Some("c")),
            placement("c", 0.0, 0.0, Some("a")),
            placement("b", 0.0, 0.0, Some("a")),
            placement("a", 0.0, 0.0, Some("b")),
        ];

        let empty: [Placement<'_>; 0] = [];
        let single = [placement("only", 0.0, 0.0, None)];

        assert_expansion_order_matches_sorted_reference(&empty, "empty graph");
        assert_expansion_order_matches_sorted_reference(&single, "single node");
        assert_expansion_order_matches_sorted_reference(&flat_roots, "flat roots");
        assert_expansion_order_matches_sorted_reference(&chain, "chain");
        assert_expansion_order_matches_sorted_reference(
            &mixed_depths,
            "mixed depths with sibling ties",
        );

        let cycle_depths =
            assert_expansion_order_matches_sorted_reference(&cycle, "cycle with a saturated tail");

        assert_eq!(
            cycle_depths,
            vec![0, 5, 5, 5, 5],
            "the cycle tail saturates at the node count",
        );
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
