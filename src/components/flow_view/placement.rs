//! Node placement, paint order and edge routing for the flow canvas.
//!
//! Placement resolves parent-relative positions into absolute flow boxes,
//! paint order stacks nodes and edges under the active z-index mode, and
//! routing resolves each edge's endpoints through the handle registry over
//! the view defaults.

use super::payload::edge_hidden;
use super::{
    BTreeSet, ConnectionMode, EdgeEndpoint, EdgeRender, FlowPosition, HandleKind, HandleRegistry,
    NodeRender, Rect, get_bounds_of_rects, get_overlapping_area, handle_anchor,
};
use crate::core::elements::Size;
use crate::core::subflows::{Placement, absolute_boxes_by_index, children_index};
use crate::core::viewport::Point;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use std::rc::Rc;

mod layers;
mod routing;

pub(crate) use layers::*;
pub(crate) use routing::*;

/// The nodes placed in flow coordinates: the shared payload list plus the
/// absolute boxes resolved from it.
///
/// Payloads keep their parent-relative `x`/`y`; every reader that used the
/// placed node's absolute `x`/`y`/`width`/`height` reads [`PlacedNode::rect`]
/// instead. Cloning this value clones three `Rc`s,
/// never the payload list or its indexes, so every `placed.get()` stays cheap.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PlacedNodes {
    /// The render payloads in graph order, shared with the nodes signal.
    #[expect(
        clippy::rc_buffer,
        reason = "shared payload list clones by refcount across placed reads, never the list"
    )]
    payloads: Rc<Vec<NodeRender>>,
    /// The absolute box per payload, in the same order and length.
    #[expect(
        clippy::rc_buffer,
        reason = "shared box list clones by refcount across placed reads, never the list"
    )]
    boxes: Rc<Vec<Rect>>,
    /// The derived indexes over this snapshot, built once at construction.
    indexes: Rc<PlacedIndexes>,
}

/// The derived graph indexes of one placed snapshot.
///
/// A placed generation is immutable, so every index below is a fact of the
/// snapshot, built once in [`PlacedNodes::new`] and freed with it, instead of
/// rebuilt by each consumer on each pass. Ids are owned strings here: the
/// payload list is shared behind an `Rc`, so a borrowed-key map would make
/// the snapshot self-referential; the clone lands once per distinct id per
/// generation.
#[derive(Debug, Default, PartialEq)]
struct PlacedIndexes {
    /// Each id to its first and last payload positions.
    ///
    /// Lookups keep first-wins, matching the linear scan they replaced; the
    /// last position serves the last-wins readers the paint z-order and the
    /// placement resolver have always had.
    by_id: FxHashMap<String, (usize, usize)>,

    /// The resolved parent position per payload, in graph order: the last
    /// entry naming the payload's `parent_id`, or `None` when it has no
    /// parent or names a missing one.
    parent_of: Vec<Option<usize>>,

    /// The ids of the nodes that have a parent: the sub-flow children.
    ///
    /// An id with any parented copy is in the set, so a lookup answers
    /// whether an edge endpoint lives inside a group.
    parented_ids: FxHashSet<String>,

    /// The ids named as a parent by some node: the sub-flow containers.
    ///
    /// A named id is held even when no node carries it; consumers only ask
    /// after real node ids.
    container_ids: FxHashSet<String>,

    /// Whether any node has a parent.
    has_subflow: bool,
}

/// One placed node: its payload plus its absolute box.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PlacedNode<'a> {
    /// The payload's position in graph order.
    pub(crate) index: usize,
    /// The payload in graph order; `x`/`y` stay parent-relative.
    pub(crate) payload: &'a NodeRender,
    /// The absolute box the layers paint, route and hit-test against.
    pub(crate) rect: Rect,
}

impl PlacedNodes {
    /// Builds the value from its two parallel lists.
    #[expect(
        clippy::rc_buffer,
        reason = "shared payload list clones by refcount across placed reads, never the list"
    )]
    pub(crate) fn new(payloads: Rc<Vec<NodeRender>>, boxes: Vec<Rect>) -> Self {
        debug_assert_eq!(
            payloads.len(),
            boxes.len(),
            "every payload needs exactly one box"
        );

        let indexes = PlacedIndexes::build(&payloads);

        Self {
            payloads,
            boxes: Rc::new(boxes),
            indexes: Rc::new(indexes),
        }
    }

    /// The placed node at `index`, with its absolute box.
    fn at(&self, index: usize) -> PlacedNode<'_> {
        PlacedNode {
            index,
            payload: &self.payloads[index],
            rect: self.boxes[index],
        }
    }

    /// The payloads in graph order, with parent-relative positions.
    pub(crate) fn payloads(&self) -> &[NodeRender] {
        &self.payloads
    }

    /// Whether the graph holds no node.
    pub(crate) fn is_empty(&self) -> bool {
        self.payloads.is_empty()
    }

    /// Every `(payload, absolute box)` pair in graph order.
    pub(crate) fn iter(&self) -> impl DoubleEndedIterator<Item = PlacedNode<'_>> {
        self.payloads
            .iter()
            .enumerate()
            .zip(self.boxes.iter())
            .map(|((index, payload), rect)| PlacedNode {
                index,
                payload,
                rect: *rect,
            })
    }

    /// The first entry naming `id`, if any.
    ///
    /// First registration wins, matching the linear scan this replaces, so
    /// duplicate ids resolve to the first copy's payload (its box is already
    /// the shared one the resolver computed for the id).
    pub(crate) fn get(&self, id: &str) -> Option<PlacedNode<'_>> {
        let (index, _) = *self.indexes.by_id.get(id)?;

        Some(self.at(index))
    }

    /// Both endpoint nodes of `edge`, with their absolute boxes, when both
    /// exist.
    pub(crate) fn pair(&self, edge: &EdgeRender) -> Option<(PlacedNode<'_>, PlacedNode<'_>)> {
        Some((self.get(&edge.source)?, self.get(&edge.target)?))
    }

    /// The absolute box of `id`'s first entry, if any.
    pub(crate) fn box_of(&self, id: &str) -> Option<Rect> {
        self.get(id).map(|entry| entry.rect)
    }

    /// The last entry naming `id`, if any.
    ///
    /// The last-wins counterpart of [`Self::get`] for the readers that have
    /// always resolved duplicates to the last copy.
    pub(crate) fn last_index_of(&self, id: &str) -> Option<usize> {
        self.indexes.by_id.get(id).map(|(_, last)| *last)
    }

    /// The absolute box of `id`'s last entry, if any.
    pub(crate) fn last_box_of(&self, id: &str) -> Option<Rect> {
        let index = self.last_index_of(id)?;

        Some(self.boxes[index])
    }

    /// The resolved parent of the payload at `index`, if it names one that
    /// exists.
    pub(crate) fn parent_of(&self, index: usize) -> Option<usize> {
        self.indexes.parent_of[index]
    }

    /// Whether `id` names a node with a parent (any copy, for duplicates).
    pub(crate) fn is_parented(&self, id: &str) -> bool {
        self.indexes.parented_ids.contains(id)
    }

    /// Whether some node names `id` as its parent.
    pub(crate) fn is_container(&self, id: &str) -> bool {
        self.indexes.container_ids.contains(id)
    }

    /// Whether any placed node has a parent.
    pub(crate) fn has_subflow(&self) -> bool {
        self.indexes.has_subflow
    }

    /// How many distinct ids the snapshot names.
    pub(crate) fn distinct_ids(&self) -> usize {
        self.indexes.by_id.len()
    }
}

impl PlacedIndexes {
    /// Builds every index over `payloads` in graph order, one pass for the
    /// id spans and parent sets, then the parent positions through them.
    fn build(payloads: &[NodeRender]) -> Self {
        let mut by_id: FxHashMap<String, (usize, usize)> =
            FxHashMap::with_capacity_and_hasher(payloads.len(), FxBuildHasher);
        let mut parented_ids: FxHashSet<String> =
            FxHashSet::with_capacity_and_hasher(payloads.len(), FxBuildHasher);
        let mut container_ids: FxHashSet<String> =
            FxHashSet::with_capacity_and_hasher(payloads.len(), FxBuildHasher);
        let mut has_subflow = false;

        for (index, node) in payloads.iter().enumerate() {
            match by_id.get_mut(node.id.as_str()) {
                Some((_, last)) => *last = index,
                None => {
                    by_id.insert(node.id.clone(), (index, index));
                }
            }

            if let Some(parent) = &node.parent_id {
                has_subflow = true;

                if !container_ids.contains(parent.as_str()) {
                    container_ids.insert(parent.clone());
                }

                if !parented_ids.contains(node.id.as_str()) {
                    parented_ids.insert(node.id.clone());
                }
            }
        }

        let parent_of = payloads
            .iter()
            .map(|node| {
                node.parent_id
                    .as_deref()
                    .and_then(|parent| by_id.get(parent).map(|(_, last)| *last))
            })
            .collect();

        Self {
            by_id,
            parent_of,
            parented_ids,
            container_ids,
            has_subflow,
        }
    }
}

/// The nodes placed in flow coordinates: every parent-relative position
/// resolved, origins applied, and expanding parents grown to hold their
/// children.
///
/// The result shares the payload list by refcount and only computes the
/// absolute boxes, so a node whose box is unchanged costs no payload clone.
#[expect(
    clippy::rc_buffer,
    reason = "shared payload list clones by refcount across placed reads, never the list"
)]
pub(super) fn place_nodes(payloads: Rc<Vec<NodeRender>>, node_origin: Point) -> PlacedNodes {
    let placements: Vec<Placement<'_>> = payloads.iter().map(placeable).collect();

    // One box per payload position, duplicate ids sharing their id's box:
    // the resolver resolves by index, so no payload id is cloned or hashed
    // into a string-keyed map on this path.
    let rects = absolute_boxes_by_index(&placements, node_origin);

    PlacedNodes::new(payloads, rects)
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
pub(super) fn fit_bounds(placed: &PlacedNodes, include_hidden: bool) -> Option<Rect> {
    if placed.is_empty() {
        return None;
    }

    placed
        .iter()
        .filter(|entry| include_hidden || !entry.payload.hidden)
        .map(|entry| entry.rect)
        .reduce(get_bounds_of_rects)
}

/// Whether a visible rectangle has an area worth testing. A zero-area
/// rectangle matches every node under the partial-intersection quirk, so an
/// unsized canvas hides everything instead.
pub(super) fn rect_has_area(rect: Rect) -> bool {
    rect.width > 0.0 && rect.height > 0.0
}

/// Whether a render node's drawn box intersects `visible` in partial mode.
///
/// The rect form of the core partial test: only a positive-area overlap
/// counts, so an edge or corner touch (zero overlap) and a zero-area box on
/// either side never intersect. The caller guards `visible` with
/// [`rect_has_area`]; a zero-area `bounds` still reads not visible here.
pub(super) fn node_visible(bounds: Rect, visible: Rect) -> bool {
    get_overlapping_area(bounds, visible) > 0.0
}

/// Whether the union of two endpoint boxes overlaps `visible`.
pub(super) fn edge_overlaps(source: Rect, target: Rect, visible: Rect) -> bool {
    let union = get_bounds_of_rects(source, target);

    get_overlapping_area(union, visible) > 0.0
}

/// Whether an edge is visible to paint, hit testing, focus stops, labels
/// or custom edge content: not hidden, and either incident to a live drag,
/// culling off, or overlapping the visible rectangle.
///
/// Hidden wins over every other term, including the drag bypass: a hidden
/// edge or a hidden endpoint never shows, even while a drag carries it.
/// The drag bypass applies only when `drag_ids` is present — callers with
/// no live gesture, and callers that must not follow one (hit testing and
/// focus stops, where a drag owns the pointer or focus), pass `None`. A
/// `visible` rectangle without area culls every non-incident edge, and
/// `None` (culling off) culls none.
///
/// Callers pass the placed endpoint boxes, not routed endpoints, so the
/// routing-free dash gate can share this predicate without resolving any
/// handle.
pub(super) fn edge_visible(
    edge: &EdgeRender,
    source: PlacedNode<'_>,
    target: PlacedNode<'_>,
    visible: Option<Rect>,
    drag_ids: Option<&BTreeSet<String>>,
) -> bool {
    if edge_hidden(edge, source.payload, target.payload) {
        return false;
    }

    let incident_to_drag =
        drag_ids.is_some_and(|ids| ids.contains(&edge.source) || ids.contains(&edge.target));

    if incident_to_drag {
        return true;
    }

    match visible {
        None => true,
        Some(rect) => rect_has_area(rect) && edge_overlaps(source.rect, target.rect, rect),
    }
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

/// An id index over the payload list.
///
/// Extent clamps read the parent's declared size from the payloads while the
/// corner comes from the placed boxes, so the two indexes stay apart.
pub(crate) struct PayloadIndex<'a> {
    by_id: FxHashMap<&'a str, &'a NodeRender>,
}

impl<'a> PayloadIndex<'a> {
    /// Indexes `nodes` by id, first registration wins.
    pub(crate) fn new(nodes: &'a [NodeRender]) -> Self {
        let mut by_id = FxHashMap::with_capacity_and_hasher(nodes.len(), FxBuildHasher);

        for node in nodes {
            by_id.entry(node.id.as_str()).or_insert(node);
        }

        Self { by_id }
    }

    /// The payload `id` names, first registration wins.
    pub(crate) fn get(&self, id: &str) -> Option<&'a NodeRender> {
        self.by_id.get(id).copied()
    }
}

/// The endpoint an edge uses at one node: its registered handle when one is
/// eligible for the edge's handle id, else — when the node has no live
/// handles because it is culled — its retired handle recomputed on its
/// current bounds, else the node's side midpoint for a node that never
/// registered handles at all.
///
/// Eligibility follows the reference's handle lookup. The source end reads
/// source handles only. The target end reads target handles, and in loose
/// mode also source handles. A falsy handle id (absent or empty) never
/// exact-matches; it anchors on the first registered eligible handle. When
/// no eligible handle carries the requested id, the endpoint stays
/// unresolved and reports `None` so the edge is not rendered. A node with
/// no registered handles instead falls back to its declared side midpoint,
/// the local shape for nodes that draw no handles.
///
/// The registered handle carries its side and offset, so a node-declared
/// handle with an offset paints and hit-tests at the same point. A carried
/// node's live offset applies to either source: the node list and the handle
/// registry both hold committed boxes.
fn edge_endpoint(
    edge_node: &str,
    kind: HandleKind,
    handle_id: Option<&str>,
    placed: &PlacedNodes,
    registry: &HandleRegistry,
    connection_mode: ConnectionMode,
    offsets: Option<NodeOffsets<'_>>,
) -> Option<EdgeEndpoint> {
    // The shared resolution (see `connect::resolve_endpoint_handle`): a
    // falsy id never exact-matches, it anchors on the first registered
    // eligible handle, as the reference takes the first bound.
    let handle = crate::components::connect::resolve_endpoint_handle(
        registry,
        edge_node,
        kind,
        handle_id,
        connection_mode,
    );

    let mut endpoint = if let Some(handle) = handle {
        EdgeEndpoint {
            point: handle_anchor(&handle),
            side: handle.position,
        }
    } else {
        // Handles are registered on this node, but none is eligible for
        // this id, kind and mode: the requested id sits under the other
        // kind, or no handle carries it at all. The scan is over nothing,
        // and so free, when no handle has ever registered.
        if registry.has_any_handle(edge_node) {
            return None;
        }

        let entry = placed.get(edge_node)?;
        let bounds = entry.rect;

        // No live handle is registered on this node. A culled node's
        // handles retired on unmount: anchor at the retired handle
        // recomputed on the node's current bounds, so the endpoint is
        // identical whether the node is mounted or culled and follows
        // the node if it moves or resizes while culled. Only a node
        // that never registered (or whose tombstones were shed) reaches
        // the synthetic fallback below. A missing node already returned
        // `None` above, so a tombstone can never resurrect its edges.
        if let Some(dead) = crate::components::connect::resolve_dead_handle(
            registry,
            edge_node,
            kind,
            handle_id,
            connection_mode,
            bounds,
        ) {
            EdgeEndpoint {
                point: handle_anchor(&dead),
                side: dead.position,
            }
        } else {
            // A node's declared fallback side wins over the reference default:
            // source-right / target-left.
            let side = match kind {
                HandleKind::Source => entry
                    .payload
                    .source_position
                    .map_or(FlowPosition::Right, FlowPosition::from),
                HandleKind::Target => entry
                    .payload
                    .target_position
                    .map_or(FlowPosition::Left, FlowPosition::from),
            };

            EdgeEndpoint {
                point: bounds.side_midpoint(side),
                side,
            }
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
    fn placed_lookup_keeps_the_first_node_with_an_id() {
        let nodes = vec![
            crate::bridge::NodeRender::new("a", 0.0, 0.0, "A"),
            crate::bridge::NodeRender::new("b", 10.0, 0.0, "B"),
            crate::bridge::NodeRender::new("a", 20.0, 0.0, "A2"),
        ];
        let placed = place_nodes(Rc::new(nodes), Point::default());

        assert_eq!(
            placed.get("a").map(|entry| entry.payload.x),
            Some(0.0),
            "duplicate ids keep the first node, like the linear scan",
        );
        assert_eq!(
            placed.get("a").map(|entry| entry.rect.x),
            Some(20.0),
            "duplicate ids share the resolver's single box for the id, which the last entry wins",
        );
        assert_eq!(
            placed.get("a").map(|entry| entry.index),
            Some(0),
            "the first entry carries graph index zero",
        );
        assert_eq!(
            placed.last_index_of("a"),
            Some(2),
            "the last-wins readers still see the last duplicate",
        );
        assert_eq!(
            placed.last_box_of("a").map(|rect| rect.x),
            Some(20.0),
            "the last entry reads the same shared box",
        );
        assert!(placed.get("missing").is_none(), "an unknown id has no node");
        assert!(
            placed.last_index_of("missing").is_none(),
            "an unknown id has no last entry"
        );
    }

    #[test]
    fn placed_indexes_describe_the_subflow_sets() {
        let mut parent = NodeRender::new("p", 0.0, 0.0, "P");
        parent.width = Some(300.0);
        parent.height = Some(200.0);
        let mut child = NodeRender::new("c", 20.0, 20.0, "C");
        child.parent_id = Some("p".to_owned());
        let mut nested = NodeRender::new("n", 10.0, 10.0, "N");
        nested.parent_id = Some("c".to_owned());
        let orphan = {
            let mut node = NodeRender::new("o", 5.0, 5.0, "O");
            node.parent_id = Some("gone".to_owned());
            node
        };
        let placed = place_nodes(
            Rc::new(vec![
                parent,
                child,
                nested,
                orphan,
                NodeRender::new("d", 400.0, 0.0, "D"),
            ]),
            Point::default(),
        );

        assert!(
            placed.has_subflow(),
            "a parented node makes the graph a subflow"
        );
        assert!(placed.is_parented("c"), "a child is parented");
        assert!(placed.is_parented("n"), "a nested child is parented");
        assert!(
            placed.is_parented("o"),
            "an orphan naming a missing parent is parented"
        );
        assert!(
            !placed.is_parented("p"),
            "the container itself is not parented"
        );
        assert!(!placed.is_parented("d"), "a root is not parented");
        assert!(
            placed.is_container("p"),
            "a node some node names as parent is a container"
        );
        assert!(
            placed.is_container("c"),
            "a container that is itself a child still counts"
        );
        assert!(
            placed.is_container("gone"),
            "a named-but-missing parent is held, as the scan held it"
        );
        assert!(
            !placed.is_container("d"),
            "a childless node is no container"
        );
        assert_eq!(
            placed.parent_of(1),
            Some(0),
            "the child resolves to its parent's index"
        );
        assert_eq!(
            placed.parent_of(2),
            Some(1),
            "the nested child resolves through its parent"
        );
        assert_eq!(
            placed.parent_of(3),
            None,
            "a missing parent resolves to no index"
        );
        assert_eq!(placed.parent_of(0), None, "a root has no parent index");
        assert_eq!(placed.distinct_ids(), 5, "every id is distinct here");

        let flat = place_nodes(
            Rc::new(vec![NodeRender::new("a", 0.0, 0.0, "A")]),
            Point::default(),
        );

        assert!(!flat.has_subflow(), "a flat graph has no subflow");
        assert!(
            !flat.is_parented("a") && !flat.is_container("a"),
            "a lone root is in neither set"
        );
    }

    #[test]
    fn node_visible_pins_touch_and_zero_area_cells() {
        let visible = Rect {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
        };
        let bounds = |x: f64, y: f64, width: f64, height: f64| Rect {
            x,
            y,
            width,
            height,
        };

        assert!(
            node_visible(bounds(50.0, 50.0, 10.0, 10.0), visible),
            "a box overlapping the corner counts",
        );
        assert!(
            node_visible(bounds(99.5, 40.0, 10.0, 10.0), visible),
            "even a sliver of positive overlap counts",
        );
        assert!(
            node_visible(bounds(-50.0, -50.0, 200.0, 200.0), visible),
            "a box covering the whole visible rect counts",
        );
        assert!(
            !node_visible(bounds(100.0, 0.0, 10.0, 10.0), visible),
            "an edge touch on the right side has zero overlap and does not count",
        );
        assert!(
            !node_visible(bounds(0.0, 100.0, 10.0, 10.0), visible),
            "an edge touch on the bottom side has zero overlap and does not count",
        );
        assert!(
            !node_visible(bounds(100.0, 100.0, 10.0, 10.0), visible),
            "a corner touch has zero overlap and does not count",
        );
        assert!(
            !node_visible(bounds(40.0, 40.0, 0.0, 0.0), visible),
            "a zero-area node inside the rect does not count, as the core test pins",
        );
        assert!(
            !node_visible(bounds(40.0, 0.0, 10.0, 0.0), visible),
            "a zero-height node does not count",
        );
        assert!(
            !node_visible(bounds(40.0, 40.0, 10.0, 10.0), bounds(50.0, 50.0, 0.0, 0.0),),
            "a zero-area visible rect at the node's corner does not count",
        );
        assert!(
            !node_visible(
                bounds(40.0, 40.0, 10.0, 10.0),
                bounds(45.0, 45.0, 0.0, 10.0),
            ),
            "a zero-area visible rect inside the node does not count",
        );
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
        let placed = place_nodes(Rc::new(nodes.to_vec()), Point::default());
        let head = place_nodes(Rc::new(nodes[..2].to_vec()), Point::default());

        assert_eq!(
            fit_bounds(&placed, false),
            Some(Rect {
                x: 0.0,
                y: 0.0,
                width: 450.0,
                height: 256.0,
            }),
            "the union must cover the visible fallback boxes only",
        );
        assert_eq!(
            fit_bounds(&head, true),
            fit_bounds(&placed, false),
            "with no hidden node the two calls agree",
        );
        assert_eq!(
            fit_bounds(&placed, true).map(|bounds| (bounds.width, bounds.height)),
            Some((750.0, 456.0)),
            "a hidden node joins the box when included",
        );
        assert_eq!(
            fit_bounds(&PlacedNodes::default(), true),
            None,
            "an empty list has no bounds"
        );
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
                    rect: handle_rect(
                        bounds,
                        FlowPosition::Right,
                        20.0,
                        crate::components::connect::HANDLE_DOT,
                    ),
                },
                node_bounds: bounds,
                rule: None,
                connectable: true,
                connectable_start: true,
                connectable_end: true,
            },
        );

        let mut node = NodeRender::new("a", bounds.x, bounds.y, "A");
        node.width = Some(bounds.width);
        node.height = Some(bounds.height);
        // The midpoint checks run on a handle-less node: a node with
        // registered handles no longer falls back when the requested handle
        // is absent.
        let plain = NodeRender::new("b", bounds.x, bounds.y, "B");
        let placed = place_nodes(Rc::new(vec![node, plain]), Point::default());
        let ids = BTreeSet::from(["a".to_owned(), "b".to_owned()]);
        let offset = Point { x: 10.0, y: -5.0 };
        let offsets = NodeOffsets { ids: &ids, offset };

        let shifted = |node_id, kind, handle_id, offsets| {
            edge_endpoint(
                node_id,
                kind,
                handle_id,
                &placed,
                &registry,
                ConnectionMode::Strict,
                offsets,
            )
            .expect("the node exists")
            .point
        };

        // A registered handle's anchor is measured at the committed box, so
        // the live offset applies on top of it.
        let anchor = shifted("a", HandleKind::Source, Some("out"), None);
        assert_eq!(
            shifted("a", HandleKind::Source, Some("out"), Some(offsets)),
            Point {
                x: anchor.x + offset.x,
                y: anchor.y + offset.y,
            },
            "the registered handle follows the drag",
        );

        // The side midpoint reads the committed node box; the same offset
        // moves it.
        let midpoint = shifted("b", HandleKind::Target, None, None);
        assert_eq!(
            shifted("b", HandleKind::Target, None, Some(offsets)),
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
            shifted("b", HandleKind::Target, None, Some(other)),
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
        let placed = place_nodes(Rc::new(vec![inside, far]), Point::default());
        let inside_box = placed.box_of("a").expect("a is placed");
        let far_box = placed.box_of("b").expect("b is placed");

        assert!(
            node_visible(inside_box, visible),
            "a node inside the rectangle must render",
        );
        assert!(
            !node_visible(far_box, visible),
            "a node outside the rectangle must be culled",
        );
        assert!(
            edge_overlaps(inside_box, inside_box, visible),
            "an edge inside the rectangle must render",
        );
        assert!(
            !edge_overlaps(far_box, far_box, visible),
            "an edge whose endpoints are outside the rectangle must be culled",
        );
        assert!(
            edge_overlaps(inside_box, far_box, visible),
            "an edge with one endpoint outside still paints its in-rect segment",
        );

        // Both endpoints far on the same side: the union box stays outside
        // and the edge is culled. On opposite sides the union box covers
        // the rectangle, so the edge paints a crossing line even though
        // neither endpoint renders — the reference rule, kept so a viewer
        // can track a connection whose ends are both offscreen.
        let far_left = Rect {
            x: -2000.0,
            y: -2000.0,
            width: 150.0,
            height: 56.0,
        };
        let far_right = Rect {
            x: 2000.0,
            y: -2000.0,
            width: 150.0,
            height: 56.0,
        };

        assert!(
            !edge_overlaps(far_left, far_right, visible),
            "an edge between same-side offscreen endpoints must be culled",
        );
        assert!(
            edge_overlaps(far_left, far_box, visible),
            "an edge between opposite offscreen endpoints paints across, matching the reference union-box rule",
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one scenario table pins every visibility cell of the shared predicate"
    )]
    fn edge_visible_pins_the_shared_paint_truth_table() {
        let source_payload = NodeRender::new("a", 0.0, 0.0, "A");
        let target_payload = NodeRender::new("b", 200.0, 0.0, "B");
        let source = PlacedNode {
            index: 0,
            payload: &source_payload,
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: 150.0,
                height: 56.0,
            },
        };
        let target = PlacedNode {
            index: 1,
            payload: &target_payload,
            rect: Rect {
                x: 200.0,
                y: 0.0,
                width: 150.0,
                height: 56.0,
            },
        };
        let edge = EdgeRender {
            id: "e1".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        let visible = Rect {
            x: 0.0,
            y: 0.0,
            width: 360.0,
            height: 100.0,
        };
        let far = Rect {
            x: 5000.0,
            y: 5000.0,
            width: 100.0,
            height: 100.0,
        };
        let zero_area = Rect {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        };
        let carrying_source = BTreeSet::from(["a".to_owned()]);
        let carrying_target = BTreeSet::from(["b".to_owned()]);
        let carrying_stranger = BTreeSet::from(["c".to_owned()]);

        assert!(
            edge_visible(&edge, source, target, Some(visible), None),
            "an edge whose union box overlaps the visible rect is visible",
        );
        assert!(
            edge_visible(&edge, source, target, None, None),
            "with culling off every unhidden edge is visible",
        );
        assert!(
            !edge_visible(&edge, source, target, Some(far), None),
            "an edge whose union box lies outside the visible rect is culled",
        );
        assert!(
            !edge_visible(&edge, source, target, Some(zero_area), None),
            "a zero-area visible rect culls every non-incident edge, as at paint and hit test",
        );
        assert!(
            edge_visible(&edge, source, target, Some(far), Some(&carrying_source)),
            "an edge incident to the dragged source paints even offscreen",
        );
        assert!(
            edge_visible(&edge, source, target, Some(far), Some(&carrying_target)),
            "an edge incident to the dragged target paints even offscreen",
        );
        assert!(
            edge_visible(
                &edge,
                source,
                target,
                Some(zero_area),
                Some(&carrying_source)
            ),
            "the drag bypass covers a zero-area rect too",
        );
        assert!(
            !edge_visible(&edge, source, target, Some(far), Some(&carrying_stranger)),
            "a drag set carrying neither endpoint is no bypass",
        );

        let mut hidden_edge = edge.clone();
        hidden_edge.hidden = true;

        assert!(
            !edge_visible(
                &hidden_edge,
                source,
                target,
                Some(visible),
                Some(&carrying_source)
            ),
            "a hidden edge never shows, even incident to a drag and onscreen",
        );
        assert!(
            !edge_visible(&hidden_edge, source, target, None, None),
            "a hidden edge never shows, even with culling off",
        );

        let mut hidden_target_payload = target_payload.clone();
        hidden_target_payload.hidden = true;
        let hidden_target = PlacedNode {
            index: 1,
            payload: &hidden_target_payload,
            rect: target.rect,
        };

        assert!(
            !edge_visible(&edge, source, hidden_target, None, None),
            "a hidden endpoint hides the edge, even with culling off",
        );
        assert!(
            !edge_visible(
                &edge,
                source,
                hidden_target,
                Some(visible),
                Some(&carrying_source)
            ),
            "a hidden endpoint hides the edge, even incident to a drag",
        );
    }
}
