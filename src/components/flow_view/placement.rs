//! Node placement, paint order and edge routing for the flow canvas.
//!
//! Placement resolves parent-relative positions into absolute flow boxes,
//! paint order stacks nodes and edges under the active z-index mode, and
//! routing resolves each edge's endpoints through the handle registry over
//! the view defaults.

use super::payload::edge_hidden;
use super::{
    BTreeSet, ConnectionMode, EdgeEndpoint, EdgeRender, FlowPosition, HandleKind, HandleRegistry,
    NodeBoxCommit, NodeRender, Rect, ZIndexMode, get_bounds_of_rects, get_overlapping_area,
    handle_anchor,
};
use crate::core::elements::Size;
use crate::core::subflows::{Placement, absolute_boxes_by_index};
use crate::core::viewport::Point;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use std::rc::Rc;

mod labels;
mod layers;
mod routing;

pub(crate) use labels::*;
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

    /// The per-id flow delta from the committed boxes to this snapshot's
    /// boxes: empty except for a live-folded generation (see
    /// [`fold_live_boxes`]), where a registered handle measured at the
    /// committed box shifts by its node's delta to land on the live box.
    deltas: Rc<FxHashMap<String, Point>>,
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

    /// The child payload positions per parent position, in graph order:
    /// the inverse of `parent_of`, built in the same pass so descendant
    /// walks never rebuild a children map per consumer.
    children_of: Vec<Vec<usize>>,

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
            deltas: Rc::new(FxHashMap::default()),
        }
    }

    /// The placed node at `index`, with its absolute box.
    pub(crate) fn at(&self, index: usize) -> PlacedNode<'_> {
        PlacedNode {
            index,
            payload: &self.payloads[index],
            rect: self.boxes[index],
        }
    }

    /// Whether `other` shares this snapshot's exact allocations, so an
    /// index built over one generation stays valid for the other.
    pub(crate) fn same_generation(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.payloads, &other.payloads)
            && Rc::ptr_eq(&self.boxes, &other.boxes)
            && Rc::ptr_eq(&self.indexes, &other.indexes)
            && Rc::ptr_eq(&self.deltas, &other.deltas)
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

    /// The flow delta `id` follows in this generation, when the generation
    /// is folded live and carries it.
    ///
    /// A committed generation carries no deltas, so every lookup misses;
    /// a folded one carries each moved node's delta from its committed
    /// box, which is what a registered handle anchor (measured at the
    /// committed box) shifts by to land on the live box.
    pub(crate) fn delta_of(&self, id: &str) -> Option<Point> {
        self.deltas.get(id).copied()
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

    /// The child payload positions of the payload at `index`, in graph
    /// order: every payload whose resolved parent is this entry.
    pub(crate) fn children_of(&self, index: usize) -> &[usize] {
        &self.indexes.children_of[index]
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

        let parent_of: Vec<Option<usize>> = payloads
            .iter()
            .map(|node| {
                node.parent_id
                    .as_deref()
                    .and_then(|parent| by_id.get(parent).map(|(_, last)| *last))
            })
            .collect();

        let mut children_of: Vec<Vec<usize>> = vec![Vec::new(); payloads.len()];

        for (index, parent) in parent_of.iter().enumerate() {
            if let Some(parent) = parent {
                children_of[*parent].push(index);
            }
        }

        Self {
            by_id,
            parent_of,
            children_of,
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

/// The live generation of `committed`: the same payloads and indexes, with
/// the running drag's boxes folded in.
///
/// `commits` are the per-item boxes the drag commit will write (snapped
/// and clamped per item, exactly as the commit computes them), so every
/// consumer that reads this generation — paint, labels, the minimap,
/// hit-testing, focus stops — sees the same boxes the commit lands on,
/// with no per-consumer offset arithmetic. A carried descendant that has
/// no commit of its own follows its nearest committed ancestor's delta,
/// because its absolute move is derived from that ancestor's. The
/// generation also records each moved id's delta from its committed box
/// ([`PlacedNodes::delta_of`]) for the registered-handle anchors routing
/// shifts by. An empty commit set returns `committed` itself.
pub(crate) fn fold_live_boxes(
    committed: &PlacedNodes,
    carried: &BTreeSet<String>,
    commits: &[NodeBoxCommit],
) -> PlacedNodes {
    if commits.is_empty() {
        return committed.clone();
    }

    let deltas = live_deltas(committed, carried, commits);

    // A committed entry's folded box is its committed box plus its delta:
    // for a commit id the delta lands exactly on the commit's corner
    // (duplicate copies share one box from the resolver, so the shared
    // first-entry delta applies to every copy).
    let boxes: Vec<Rect> = committed
        .iter()
        .map(|entry| match deltas.get(entry.payload.id.as_str()) {
            Some(delta) => Rect {
                x: entry.rect.x + delta.x,
                y: entry.rect.y + delta.y,
                ..entry.rect
            },
            None => entry.rect,
        })
        .collect();

    PlacedNodes {
        payloads: Rc::clone(&committed.payloads),
        boxes: Rc::new(boxes),
        indexes: Rc::clone(&committed.indexes),
        deltas: Rc::new(deltas),
    }
}

/// The per-id flow deltas of a running drag: each moved node's delta from
/// its committed box to the box its commit writes.
///
/// A committed item's delta is its commit's corner minus its committed
/// box; a carried descendant without a commit of its own follows its
/// nearest committed ancestor's delta, because its absolute move is
/// derived from that ancestor's. The fold and the node frames' per-node
/// offsets both read this one computation, so the painted frames and the
/// folded layers can never disagree about where a carried node sits.
pub(crate) fn live_deltas(
    committed: &PlacedNodes,
    carried: &BTreeSet<String>,
    commits: &[NodeBoxCommit],
) -> FxHashMap<String, Point> {
    // First commit per id wins, matching the commit writers.
    let mut commit_by_id: FxHashMap<&str, &NodeBoxCommit> =
        FxHashMap::with_capacity_and_hasher(commits.len(), FxBuildHasher);

    for commit in commits {
        commit_by_id.entry(commit.id.as_str()).or_insert(commit);
    }

    // Each committed item's delta from its committed box, by id.
    let mut delta_by_id: FxHashMap<String, Point> =
        FxHashMap::with_capacity_and_hasher(commits.len(), FxBuildHasher);

    for (id, commit) in &commit_by_id {
        if let Some(entry) = committed.get(id) {
            delta_by_id.insert(
                (*id).to_owned(),
                Point {
                    x: commit.x - entry.rect.x,
                    y: commit.y - entry.rect.y,
                },
            );
        }
    }

    // The nearest committed ancestor's delta for the payload at `index`,
    // walking the parent links. The step bound is the distinct-id count,
    // so a parent cycle stops where the other walks stop.
    let ancestor_delta = |index: usize| -> Option<Point> {
        let mut current = committed.parent_of(index);
        let mut steps = committed.distinct_ids();

        while let Some(parent) = current {
            if let Some(delta) = delta_by_id.get(committed.payloads()[parent].id.as_str()) {
                return Some(*delta);
            }

            if steps == 0 {
                return None;
            }

            steps -= 1;
            current = committed.parent_of(parent);
        }

        None
    };

    let mut deltas: FxHashMap<String, Point> =
        FxHashMap::with_capacity_and_hasher(carried.len(), FxBuildHasher);

    for entry in committed.iter() {
        let id = entry.payload.id.as_str();

        // The delta this entry follows, when it moves: its own commit's,
        // else its nearest committed ancestor's. A zero delta records
        // harmlessly; routing and the frames shift by it either way.
        let delta = if commit_by_id.contains_key(id) {
            delta_by_id.get(id).copied()
        } else if carried.contains(id) {
            ancestor_delta(entry.index)
        } else {
            None
        };

        if let Some(delta) = delta {
            deltas.entry(entry.payload.id.clone()).or_insert(delta);
        }
    }

    deltas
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
        origin: node.origin.map(Into::into),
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

/// The node visibility derivation both islands share: which nodes the
/// culling rectangle mounts, and in which band.
///
/// Computed once per placed/visible-rectangle change by the view's node
/// memo, instead of once per island. The key deliberately excludes the
/// edge list and any drag state: the islands read drag state untracked
/// and (the container island) never read the edges at all, so neither
/// subscription may arrive through this derivation. The value carries the
/// rectangle it was derived against, so a pan that moves the rectangle
/// counts as a change even when the mounted set stays the same: the
/// islands still rerun per rectangle write, as they did when each read
/// the rectangle itself. Cloning clones four `Rc`s, never the lists.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NodeVisibility {
    /// The rectangle this derivation answered for; `None` when culling is off.
    pub(crate) visible_rect: Option<Rect>,

    /// Ids of non-hidden nodes whose box overlaps the rectangle (every
    /// non-hidden node when culling is off), before ancestors are added.
    ///
    /// The node islands union this set into their drag accumulation, so its
    /// monotonic-during-a-drag behavior stays with them, outside the memo.
    pub(crate) rect_visible_ids: Rc<BTreeSet<String>>,

    /// Ids mounted before the band split: the rectangle set closed over
    /// ancestors, without hidden nodes.
    pub(crate) mounted_ids: Rc<BTreeSet<String>>,

    /// Payload indices of mounted containers, in graph order, unsorted:
    /// each island sorts its band with its own paint inputs.
    #[expect(
        clippy::rc_buffer,
        reason = "one shared band list clones by refcount across memo reads, never the list"
    )]
    pub(crate) containers: Rc<Vec<usize>>,

    /// Payload indices of mounted non-containers, in graph order, unsorted.
    #[expect(
        clippy::rc_buffer,
        reason = "one shared band list clones by refcount across memo reads, never the list"
    )]
    pub(crate) others: Rc<Vec<usize>>,
}

/// The edge visibility derivation the label, custom-type, focus-stop and
/// dash consumers share: how each edge classifies against the rectangle.
///
/// Computed once per placed/edges/visible-rectangle change by the view's
/// edge memo, instead of once per consumer. Like [`NodeVisibility`] it
/// carries its rectangle for change parity. Cloning clones one `Rc`,
/// never the list.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EdgeVisibilitySet {
    /// The rectangle this derivation answered for; `None` when culling is off.
    pub(crate) visible_rect: Option<Rect>,

    /// One classification per edge, in edge order.
    #[expect(
        clippy::rc_buffer,
        reason = "one shared classification list clones by refcount across memo reads, never the list"
    )]
    pub(crate) edges: Rc<Vec<EdgeVisibility>>,

    /// Indices of the potential above-nodes edges, in edge order: those
    /// flagged `in_subflow`, exactly the above-band edges whenever the
    /// mode is not `Manual` ([`EdgeVisibility::in_layer`]). Mode-
    /// independent, so the sticky hover's challenger scan can walk only
    /// these indices instead of the whole payload.
    #[expect(
        clippy::rc_buffer,
        reason = "one shared index list clones by refcount across memo reads, never the list"
    )]
    pub(crate) above_node_indices: Rc<Vec<usize>>,
}

/// How one edge classifies against the visible rectangle and the layers.
///
/// The drag-incident bypass is deliberately not folded in: the entry says
/// the edge *would* show if a drag carried it, and the consumers that
/// follow a drag (labels, custom content, the dash gate) apply that check
/// against their own tracked drag read. Consumers that must not follow a
/// drag (focus stops, the node islands) therefore never subscribe to drag
/// state through this derivation, exactly as they do not today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EdgeVisibility {
    /// Both endpoints resolve, neither the edge nor an endpoint is hidden,
    /// and the endpoints' union box overlaps the rectangle — or culling
    /// is off. This is the no-drag painted verdict.
    pub(crate) rect_visible: bool,

    /// Both endpoints resolve and nothing is hidden, but the rectangle
    /// culls the edge: a running drag incident to it would still show it.
    pub(crate) drag_candidate: bool,

    /// One endpoint lives inside a group.
    pub(crate) in_subflow: bool,
}

impl EdgeVisibility {
    /// Whether the edge shows for a consumer that follows `drag_ids`
    /// (`None` for one that must not follow a drag): the rectangle verdict,
    /// or the drag-incident bypass over it. Same truth table as
    /// [`edge_visible`] with the same drag set, from the stored
    /// classification.
    pub(crate) fn shown(self, edge: &EdgeRender, drag_ids: Option<&BTreeSet<String>>) -> bool {
        self.rect_visible
            || (self.drag_candidate
                && drag_ids
                    .is_some_and(|ids| ids.contains(&edge.source) || ids.contains(&edge.target)))
    }

    /// Whether the edge paints in `layer` under `mode`: `manual` has no
    /// above-nodes layer; otherwise the above layer takes the edges that
    /// touch a group's child.
    pub(crate) fn in_layer(self, layer: EdgeLayer, mode: ZIndexMode) -> bool {
        match layer {
            EdgeLayer::AboveNodes => mode != ZIndexMode::Manual && self.in_subflow,
            EdgeLayer::BelowNodes => mode == ZIndexMode::Manual || !self.in_subflow,
        }
    }
}

/// Derives the shared [`NodeVisibility`] from one placed snapshot and
/// culling rectangle. Pure: the view's node memo calls it with the values
/// its computed read, so the memo's subscriptions are exactly the inputs
/// this function reads through those values — plus the rectangle reads
/// the caller made to produce `visible`.
pub(crate) fn derive_node_visibility(
    placed: &PlacedNodes,
    visible: Option<Rect>,
) -> NodeVisibility {
    // The rectangle's own node set: non-hidden boxes overlapping it, or
    // every non-hidden node when culling is off. A zero-area rectangle
    // admits none, as `rect_has_area` gates the overlap test.
    let rect_visible_ids: BTreeSet<String> = placed
        .iter()
        .filter(|entry| {
            !entry.payload.hidden
                && visible.is_none_or(|rect| rect_has_area(rect) && node_visible(entry.rect, rect))
        })
        .map(|entry| entry.payload.id.clone())
        .collect();

    // A visible child forces its ancestors into the mounted set for depth
    // ordering; a hidden ancestor still mounts nothing (filtered below).
    let frontier = ancestor_closure(placed, &rect_visible_ids);

    let mut mounted_ids = BTreeSet::new();
    let mut containers = Vec::new();
    let mut others = Vec::new();

    for entry in placed.iter() {
        if frontier.contains(entry.payload.id.as_str()) && !entry.payload.hidden {
            mounted_ids.insert(entry.payload.id.clone());

            if placed.is_container(entry.payload.id.as_str()) {
                containers.push(entry.index);
            } else {
                others.push(entry.index);
            }
        }
    }

    NodeVisibility {
        visible_rect: visible,
        rect_visible_ids: Rc::new(rect_visible_ids),
        mounted_ids: Rc::new(mounted_ids),
        containers: Rc::new(containers),
        others: Rc::new(others),
    }
}

/// Derives the shared [`EdgeVisibilitySet`] from one placed snapshot, edge
/// list and culling rectangle. Pure, with the same subscription contract
/// as [`derive_node_visibility`].
pub(crate) fn derive_edge_visibility(
    placed: &PlacedNodes,
    edges: &[EdgeRender],
    visible: Option<Rect>,
) -> EdgeVisibilitySet {
    // One classification per edge, in edge order: the no-drag painted
    // verdict, the drag-bypass candidacy over it, and the sub-flow flag the
    // layer split reads. Endpoint resolution goes through the placed
    // snapshot's index, so nothing builds per edge here either.
    let classified: Vec<EdgeVisibility> = edges
        .iter()
        .map(|edge| {
            let pair = placed.pair(edge);

            let rect_visible = pair
                .is_some_and(|(source, target)| edge_visible(edge, source, target, visible, None));

            let drag_candidate = !rect_visible
                && pair.is_some_and(|(source, target)| {
                    !edge_hidden(edge, source.payload, target.payload)
                });

            EdgeVisibility {
                rect_visible,
                drag_candidate,
                in_subflow: placed.is_parented(edge.source.as_str())
                    || placed.is_parented(edge.target.as_str()),
            }
        })
        .collect();

    // The potential-above indices read straight off the classifications:
    // the sticky hover scans only these for a higher-band challenger.
    let above_node_indices = classified
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.in_subflow)
        .map(|(index, _)| index)
        .collect();

    EdgeVisibilitySet {
        visible_rect: visible,
        edges: Rc::new(classified),
        above_node_indices: Rc::new(above_node_indices),
    }
}

/// The ancestor closure of `seed` ids over `placed`: the seed plus every
/// ancestor a parent walk reaches, so a visible child keeps its whole
/// chain mounted for depth ordering.
///
/// Parents resolve last-wins by id through the snapshot's index — the
/// last copy of a duplicated id supplies the parent link — matching the
/// parent map the node islands built per run before this derivation
/// moved here. An id the snapshot does not name (a carried node deleted
/// mid-drag, a missing parent) ends its walk.
pub(crate) fn ancestor_closure(placed: &PlacedNodes, seed: &BTreeSet<String>) -> BTreeSet<String> {
    let mut closed: BTreeSet<String> = seed.clone();
    let mut frontier: Vec<String> = seed.iter().cloned().collect();

    while let Some(id) = frontier.pop() {
        let parent = placed
            .last_index_of(&id)
            .and_then(|index| placed.payloads()[index].parent_id.as_deref());

        if let Some(parent) = parent
            && closed.insert(parent.to_owned())
        {
            frontier.push(parent.to_owned());
        }
    }

    closed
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
/// handle with an offset paints and hit-tests at the same point. The
/// registry holds handles measured at committed boxes, so a live-folded
/// generation's per-node delta shifts a registered anchor onto the live
/// box; the retired-handle and fallback sources already recompute on the
/// generation's boxes, so they need no shift.
fn edge_endpoint(
    edge_node: &str,
    kind: HandleKind,
    handle_id: Option<&str>,
    placed: &PlacedNodes,
    registry: &HandleRegistry,
    connection_mode: ConnectionMode,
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

    let endpoint = if let Some(handle) = handle {
        let mut point = handle_anchor(&handle);

        if let Some(delta) = placed.delta_of(edge_node) {
            point.x += delta.x;
            point.y += delta.y;
        }

        EdgeEndpoint {
            point,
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
            // The shared synthetic fallback: a node's declared side wins
            // over the reference default (source-right / target-left),
            // anchored at that side's midpoint — the same helper the
            // reconnect resolution uses, so paint and reconnect can
            // never disagree on an unhandled end.
            let declared = match kind {
                HandleKind::Source => entry.payload.source_position.map(FlowPosition::from),
                HandleKind::Target => entry.payload.target_position.map(FlowPosition::from),
            };
            let synthetic = crate::components::connect::synthetic_handle(
                edge_node, kind, handle_id, bounds, declared,
            );

            EdgeEndpoint {
                point: handle_anchor(&synthetic),
                side: synthetic.position,
            }
        }
    };

    Some(endpoint)
}

/// The ids below any of `ids`: every node whose parent chain reaches one.
///
/// Walks the snapshot's built-in children adjacency by parent id (a
/// node's children hang off its last entry, as `parent_of` resolves
/// them), so no per-call children map is rebuilt.
pub(super) fn descendant_ids_many<'a>(
    placed: &PlacedNodes,
    ids: impl Iterator<Item = &'a str>,
) -> BTreeSet<String> {
    let mut descendants = BTreeSet::new();
    let mut frontier: Vec<String> = ids.map(str::to_owned).collect();

    while let Some(current) = frontier.pop() {
        if let Some(index) = placed.last_index_of(&current) {
            for &child in placed.children_of(index) {
                let child_id = &placed.payloads()[child].id;

                if descendants.insert(child_id.clone()) {
                    frontier.push(child_id.clone());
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
    #[expect(
        clippy::too_many_lines,
        reason = "one scenario pins the fold shift on both endpoint sources and the uncarried case"
    )]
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
        let committed = place_nodes(Rc::new(vec![node, plain]), Point::default());
        let offset = Point { x: 10.0, y: -5.0 };

        let shifted = |node_id, kind, handle_id, generation: &PlacedNodes| {
            edge_endpoint(
                node_id,
                kind,
                handle_id,
                generation,
                &registry,
                ConnectionMode::Strict,
            )
            .expect("the node exists")
            .point
        };

        // A registered handle's anchor is measured at the committed box, so
        // the folded generation's delta shifts it onto the live box.
        let anchor = shifted("a", HandleKind::Source, Some("out"), &committed);
        let folded = fold_live_boxes(
            &committed,
            &BTreeSet::from(["a".to_owned(), "b".to_owned()]),
            &[
                NodeBoxCommit {
                    id: "a".to_owned(),
                    x: bounds.x + offset.x,
                    y: bounds.y + offset.y,
                    width: None,
                    height: None,
                },
                NodeBoxCommit {
                    id: "b".to_owned(),
                    x: bounds.x + offset.x,
                    y: bounds.y + offset.y,
                    width: None,
                    height: None,
                },
            ],
        );
        assert_eq!(
            shifted("a", HandleKind::Source, Some("out"), &folded),
            Point {
                x: anchor.x + offset.x,
                y: anchor.y + offset.y,
            },
            "the registered handle follows the drag",
        );

        // The side midpoint recomputes on the folded box; the same delta
        // moves it, with no extra shift.
        let midpoint = shifted("b", HandleKind::Target, None, &committed);
        assert_eq!(
            shifted("b", HandleKind::Target, None, &folded),
            Point {
                x: midpoint.x + offset.x,
                y: midpoint.y + offset.y,
            },
            "the fallback midpoint follows too",
        );

        // A node the gesture does not carry keeps its committed endpoint.
        let uncarried = fold_live_boxes(
            &committed,
            &BTreeSet::from(["a".to_owned()]),
            &[NodeBoxCommit {
                id: "a".to_owned(),
                x: bounds.x + offset.x,
                y: bounds.y + offset.y,
                width: None,
                height: None,
            }],
        );
        assert_eq!(
            shifted("b", HandleKind::Target, None, &uncarried),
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

    /// A sub-flow fixture for the visibility derivation: a small parent at
    /// the origin holding a child placed far outside its own box, a solo
    /// root beside the child, two far roots and one hidden root.
    fn visibility_fixture() -> (PlacedNodes, Vec<EdgeRender>) {
        let mut parent = NodeRender::new("p", 0.0, 0.0, "P");
        parent.width = Some(100.0);
        parent.height = Some(100.0);
        parent.expand_parent = false;

        let mut child = NodeRender::new("c", 500.0, 500.0, "C");
        child.parent_id = Some("p".to_owned());

        let mut hidden = NodeRender::new("hid", 520.0, 520.0, "H");
        hidden.hidden = true;

        let placed = place_nodes(
            Rc::new(vec![
                parent,
                child,
                NodeRender::new("solo", 500.0, 560.0, "S"),
                NodeRender::new("far", 5000.0, 5000.0, "F"),
                NodeRender::new("far2", 6000.0, 6000.0, "F2"),
                hidden,
            ]),
            Point::default(),
        );

        let edge = |id: &str, source: &str, target: &str| EdgeRender {
            id: id.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            ..EdgeRender::default()
        };
        let mut hidden_edge = edge("e4", "solo", "c");
        hidden_edge.hidden = true;

        (
            placed,
            vec![
                edge("e1", "p", "solo"),
                edge("e2", "c", "solo"),
                edge("e3", "far", "far2"),
                hidden_edge,
                edge("e5", "solo", "gone"),
            ],
        )
    }

    /// The rectangle over `c` and `solo` only: `p`'s box at the origin and
    /// the far roots lie outside it, `hid` sits inside it hidden.
    fn visibility_rect() -> Rect {
        Rect {
            x: 450.0,
            y: 450.0,
            width: 200.0,
            height: 200.0,
        }
    }

    #[test]
    fn derive_node_visibility_mounts_the_frontier_and_splits_the_bands() {
        let (placed, _edges) = visibility_fixture();
        let rect = visibility_rect();
        let derived = derive_node_visibility(&placed, Some(rect));

        assert_eq!(
            derived.visible_rect,
            Some(rect),
            "the derivation echoes the rectangle it answered for"
        );
        assert_eq!(
            *derived.rect_visible_ids,
            BTreeSet::from(["c".to_owned(), "solo".to_owned()]),
            "only the non-hidden boxes overlapping the rectangle are rect-visible: \
             the parent at the origin is outside it and the hidden root never counts",
        );
        assert_eq!(
            *derived.mounted_ids,
            BTreeSet::from(["c".to_owned(), "p".to_owned(), "solo".to_owned()]),
            "the visible child forces its offscreen parent into the mounted set",
        );
        assert_eq!(
            *derived.containers,
            vec![0],
            "the parent is the one mounted container, by payload index",
        );
        assert_eq!(
            *derived.others,
            vec![1, 2],
            "the child and the solo root mount in the regular band, in graph order",
        );
    }

    #[test]
    fn node_and_edge_visibility_with_culling_off_mounts_every_unhidden_node() {
        let (placed, edges) = visibility_fixture();
        let nodes = derive_node_visibility(&placed, None);
        let derived = derive_edge_visibility(&placed, &edges, None);

        assert_eq!(
            nodes.visible_rect, None,
            "culling off derives against no rectangle"
        );
        assert_eq!(
            nodes.rect_visible_ids.len(),
            5,
            "every non-hidden node is rect-visible with culling off (the hidden one is not)"
        );
        assert_eq!(
            nodes.mounted_ids.len(),
            5,
            "the mounted set is every non-hidden node with culling off"
        );
        assert!(
            derived.edges[2].rect_visible,
            "the far-to-far edge paints with culling off",
        );
    }

    #[test]
    fn node_and_edge_visibility_with_a_zero_area_rect_mounts_nothing() {
        let (placed, edges) = visibility_fixture();
        let nodes = derive_node_visibility(&placed, Some(Rect::default()));
        let derived = derive_edge_visibility(&placed, &edges, Some(Rect::default()));

        assert!(
            nodes.rect_visible_ids.is_empty(),
            "a zero-area rectangle admits no node, as the island test always required"
        );
        assert!(
            nodes.mounted_ids.is_empty(),
            "an empty rectangle set closes over no ancestors"
        );
        assert!(
            nodes.containers.is_empty() && nodes.others.is_empty(),
            "no band mounts against a zero-area rectangle"
        );
        assert!(
            !derived.edges[1].rect_visible && derived.edges[1].drag_candidate,
            "the child edge is culled by the empty rectangle but a drag could still show it"
        );
    }

    #[test]
    fn edge_classification_pins_layer_drag_and_hidden() {
        let (placed, edges) = visibility_fixture();
        let derived = derive_edge_visibility(&placed, &edges, Some(visibility_rect()));
        let carrying_child = BTreeSet::from(["c".to_owned()]);
        let carrying_far = BTreeSet::from(["far".to_owned()]);

        // e1 p->solo: a root edge whose union box spans the rectangle.
        assert!(derived.edges[0].rect_visible, "e1 spans the rectangle");
        assert!(!derived.edges[0].in_subflow, "e1 touches no child");
        assert!(
            derived.edges[0].in_layer(EdgeLayer::BelowNodes, ZIndexMode::Basic),
            "a root edge paints below the nodes in basic mode"
        );
        assert!(
            !derived.edges[0].in_layer(EdgeLayer::AboveNodes, ZIndexMode::Basic),
            "a root edge never paints above the nodes in basic mode"
        );

        // e2 c->solo: a sub-flow edge inside the rectangle.
        assert!(
            derived.edges[1].rect_visible,
            "e2 sits inside the rectangle"
        );
        assert!(derived.edges[1].in_subflow, "e2 touches the child");
        assert!(
            derived.edges[1].in_layer(EdgeLayer::AboveNodes, ZIndexMode::Basic),
            "a child edge paints above the nodes in basic mode"
        );
        assert!(
            derived.edges[1].in_layer(EdgeLayer::BelowNodes, ZIndexMode::Manual),
            "manual mode paints every edge below, never above"
        );
        assert!(
            !derived.edges[1].in_layer(EdgeLayer::AboveNodes, ZIndexMode::Manual),
            "manual mode has no above-nodes layer"
        );
        assert_eq!(
            *derived.above_node_indices,
            vec![1, 3],
            "the potential-above list is exactly the in-subflow edges (e2 and the hidden e4), mode-independent",
        );

        // e3 far->far2: culled by the rectangle, shown only under a drag
        // incident to one of its endpoints.
        assert!(
            !derived.edges[2].rect_visible && derived.edges[2].drag_candidate,
            "e3 is culled but would show under an incident drag"
        );
        assert!(
            derived.edges[2].shown(&edges[2], Some(&carrying_far)),
            "a drag carrying an endpoint shows the offscreen edge"
        );
        assert!(
            !derived.edges[2].shown(&edges[2], Some(&carrying_child)),
            "a drag carrying neither endpoint is no bypass"
        );
        assert!(
            !derived.edges[2].shown(&edges[2], None),
            "a consumer that follows no drag never shows the culled edge"
        );

        // e4: hidden wins over everything, incident drag included.
        assert!(
            !derived.edges[3].rect_visible && !derived.edges[3].drag_candidate,
            "a hidden edge is no candidate for any consumer"
        );
        assert!(
            !derived.edges[3].shown(&edges[3], Some(&carrying_child)),
            "a hidden edge never shows, even incident to a drag"
        );

        // e5: an unresolved endpoint classifies as never showing.
        assert!(
            !derived.edges[4].rect_visible
                && !derived.edges[4].drag_candidate
                && !derived.edges[4].shown(&edges[4], Some(&carrying_child)),
            "an edge whose endpoint does not resolve shows for nobody"
        );
    }

    #[test]
    fn ancestor_closure_walks_chains_and_resolves_duplicates_last_wins() {
        let parented = |id: &str, parent: Option<&str>| {
            let mut node = NodeRender::new(id, 0.0, 0.0, id);
            node.parent_id = parent.map(str::to_owned);
            node
        };

        // A plain chain: the leaf's closure is the whole chain.
        let chain = place_nodes(
            Rc::new(vec![
                parented("root", None),
                parented("mid", Some("root")),
                parented("leaf", Some("mid")),
                parented("solo", None),
            ]),
            Point::default(),
        );

        assert_eq!(
            ancestor_closure(&chain, &BTreeSet::from(["leaf".to_owned()])),
            BTreeSet::from(["leaf".to_owned(), "mid".to_owned(), "root".to_owned()]),
            "a leaf keeps every ancestor mounted, and no unrelated root joins"
        );

        // Duplicated `x`: the last copy is parented to `p2`, so the walk
        // from a child of `x` reaches `p2`, never the first copy's `p1` —
        // the last-wins parent resolution the islands' map always had.
        let duplicated = place_nodes(
            Rc::new(vec![
                parented("p1", None),
                parented("p2", None),
                parented("x", Some("p1")),
                parented("x", Some("p2")),
                parented("leaf", Some("x")),
            ]),
            Point::default(),
        );

        assert_eq!(
            ancestor_closure(&duplicated, &BTreeSet::from(["leaf".to_owned()])),
            BTreeSet::from(["leaf".to_owned(), "p2".to_owned(), "x".to_owned()]),
            "the last copy of a duplicate id supplies its parent"
        );
        assert_eq!(
            ancestor_closure(&duplicated, &BTreeSet::from(["gone".to_owned()])),
            BTreeSet::from(["gone".to_owned()]),
            "an id the snapshot does not name ends its walk unchanged"
        );
    }
}
