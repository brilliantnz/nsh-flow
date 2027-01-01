//! Hit testing for the flow canvas.
//!
//! The topmost visible node containing a flow point, the nearest painted
//! edge within its interaction width, and the joint target of the two.
//! Every candidate carries the stacking key of the canvas band it paints
//! in, so hit testing follows the same band order as paint across layers,
//! not only within one.

use std::cell::RefCell;
use std::rc::Rc;

use super::payload::{edge_hit_width, gate_open};
use super::placement::{EdgeLayer, EdgeVisibilitySet, PaintZ, PlacedNode, PlacedNodes, RoutedEdge};
use super::view::{Z_ABOVE_EDGES, Z_BELOW_EDGES, Z_CONTAINERS, Z_NODES};
use super::{EdgeHit, EdgeRender, ZIndexMode, distance_to_edge};
use crate::core::select::{edge_polyline, polyline_distance};
use crate::core::viewport::{Point, Rect};

/// The stacking key of one canvas item: a higher key paints on top.
///
/// `layer` is the band the item's canvas wrapper carries (the `Z_*`
/// constants in `view`), `item` its own z-index inside that band
/// ([`PaintZ`]), and `order` its position in the item's payload list,
/// where the later entry paints on top at a full tie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct PaintOrder {
    layer: i32,
    item: i32,
    order: usize,
}

impl PaintOrder {
    /// The key of the placed node at `index`.
    ///
    /// A container paints in the container island's band and every other
    /// node (regular nodes and container children) in the node island's,
    /// exactly as `nodes::node_island` splits them.
    fn node(placed: &PlacedNodes, index: usize, paint: &PaintZ) -> Self {
        let layer = if placed.is_container(placed.payloads()[index].id.as_str()) {
            Z_CONTAINERS
        } else {
            Z_NODES
        };

        Self {
            layer,
            item: paint.node_z_at(index),
            order: index,
        }
    }

    /// The key of the edge at `index`.
    ///
    /// An edge reaching into a sub-flow paints in the above-nodes canvas
    /// outside `manual` mode ([`EdgeVisibility::in_layer`]); every other
    /// edge paints in the regular one.
    fn edge(
        visibility: &EdgeVisibilitySet,
        mode: ZIndexMode,
        index: usize,
        edge: &EdgeRender,
        paint: &PaintZ,
    ) -> Self {
        Self {
            layer: Self::edge_layer(visibility, mode, index),
            item: paint.edge_z(edge),
            order: index,
        }
    }

    /// The band of the edge at `index`, without resolving the edge itself.
    ///
    /// The cheap pre-gate the sticky hover scans higher bands with: an edge
    /// at or below the sticky layer never reaches [`edge_candidate`].
    fn edge_layer(visibility: &EdgeVisibilitySet, mode: ZIndexMode, index: usize) -> i32 {
        let above = visibility
            .edges
            .get(index)
            .is_some_and(|entry| entry.in_layer(EdgeLayer::AboveNodes, mode));

        if above { Z_ABOVE_EDGES } else { Z_BELOW_EDGES }
    }
}

/// The topmost visible node under `flow` over the whole placed snapshot.
#[cfg(test)]
fn node_candidate<'placed>(
    placed: &'placed PlacedNodes,
    flow: Point,
    paint: &PaintZ,
) -> Option<(PlacedNode<'placed>, PaintOrder)> {
    node_candidate_from(placed, flow, paint, 0..placed.payloads().len())
}

/// The topmost visible node among `indices` under `flow`, with its key.
///
/// Among the visible entries containing the point, the highest key wins:
/// the band first (a container-band entry stacks under every regular-node
/// band entry), then the shared node paint z ([`PaintZ::node_z_at`]), then
/// the later graph entry, exactly as the node views stack (explicit band
/// wrappers, stable sibling order inside each).
fn node_candidate_from<'placed>(
    placed: &'placed PlacedNodes,
    flow: Point,
    paint: &PaintZ,
    indices: impl Iterator<Item = usize>,
) -> Option<(PlacedNode<'placed>, PaintOrder)> {
    let mut topmost: Option<(PlacedNode<'_>, PaintOrder)> = None;

    for index in indices {
        let Some(entry) = placed.payloads().get(index).map(|payload| PlacedNode {
            index,
            payload,
            rect: placed.at(index).rect,
        }) else {
            continue;
        };

        if entry.payload.hidden || !entry.rect.contains_point(flow) {
            continue;
        }

        let order = PaintOrder::node(placed, entry.index, paint);

        // `>=` keeps the later entry on an equal key: within a paint band
        // the node views stack by z over graph order, so the later sibling
        // draws on top.
        if topmost.is_none_or(|(_, best)| order >= best) {
            topmost = Some((entry, order));
        }
    }

    topmost
}

/// A uniform-grid spatial index over axis-aligned boxes.
///
/// The grid spans the union of the finite boxes at a cell size that keeps
/// each axis around `INDEX_TARGET_CELLS` cells. A box spanning more than
/// `INDEX_MAX_CELLS_PER_ITEM` cells (or a non-finite box) goes to the
/// overflow list, which every query includes; a query that covers the whole
/// grid returns every inserted index directly. Cell and overflow lists are
/// built in ascending item order, so candidate order follows graph order.
struct SpatialGrid {
    cell: f64,
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
    cols: usize,
    rows: usize,
    cells: Vec<Vec<usize>>,
    overflow: Vec<usize>,
    all: Vec<usize>,
}

/// Whether `rect` and its far corners stay finite, so the grid can place
/// it; an overflowing far corner takes the overflow list like a non-finite
/// box instead of collapsing the grid's union to an infinite extent.
fn finite_box(rect: Rect) -> bool {
    rect.is_finite() && (rect.x + rect.width).is_finite() && (rect.y + rect.height).is_finite()
}

/// The number of cells each grid axis aims for.
const INDEX_TARGET_CELLS: f64 = 64.0;

/// The most cells one box may occupy before it joins the overflow list.
const INDEX_MAX_CELLS_PER_ITEM: usize = 64;

/// A floating cell coordinate to an integer grid coordinate.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "cell coordinates lie inside the bounded grid, far below the isize range"
)]
fn grid_coord(value: f64) -> isize {
    value.floor() as isize
}

/// A finite non-negative cell count to usize.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the grid dimensions are bounded by the target cell count"
)]
fn grid_size(value: f64) -> usize {
    value.floor().max(0.0) as usize
}

/// A grid dimension to a non-negative isize coordinate.
fn grid_isize(value: usize) -> isize {
    isize::try_from(value).unwrap_or(isize::MAX)
}

/// A clamped non-negative grid coordinate to usize.
fn grid_usize(value: isize) -> usize {
    usize::try_from(value).unwrap_or(0)
}

impl SpatialGrid {
    /// Builds the grid over the boxes `rect_of` returns for `0..len`.
    ///
    /// `None` skips an item (hidden nodes, unrouted edges); a non-finite box
    /// enters the overflow list so it is still offered to every query, like
    /// the bounds gates that fall through on non-finite bounds.
    fn build(len: usize, rect_of: impl Fn(usize) -> Option<Rect>) -> Self {
        let mut union: Option<Rect> = None;

        for index in 0..len {
            let Some(rect) = rect_of(index) else {
                continue;
            };

            if !finite_box(rect) {
                continue;
            }

            let rect_points = Rect::from_points(
                Point {
                    x: rect.x,
                    y: rect.y,
                },
                Point {
                    x: rect.x + rect.width,
                    y: rect.y + rect.height,
                },
            );
            union = Some(union.map_or(rect_points, |current| current.union(rect_points)));
        }

        let (cell, min_x, min_y, max_x, max_y, cols, rows) =
            union.map_or((1.0, 0.0, 0.0, 0.0, 0.0, 0, 0), |bounds| {
                let max_x = bounds.x + bounds.width;
                let max_y = bounds.y + bounds.height;

                if !max_x.is_finite() || !max_y.is_finite() {
                    return (1.0, 0.0, 0.0, 0.0, 0.0, 0, 0);
                }

                let extent = bounds.width.max(bounds.height).max(1.0);
                let cell = (extent / INDEX_TARGET_CELLS).max(1.0);
                let cols = grid_size(bounds.width / cell) + 1;
                let rows = grid_size(bounds.height / cell) + 1;

                (cell, bounds.x, bounds.y, max_x, max_y, cols, rows)
            });

        let mut grid = Self {
            cell,
            min_x,
            min_y,
            max_x,
            max_y,
            cols,
            rows,
            cells: vec![Vec::new(); cols.saturating_mul(rows)],
            overflow: Vec::new(),
            all: Vec::with_capacity(len),
        };

        for index in 0..len {
            let Some(rect) = rect_of(index) else {
                continue;
            };

            grid.all.push(index);

            if finite_box(rect) {
                grid.insert(index, rect);
            } else {
                grid.overflow.push(index);
            }
        }

        grid
    }

    /// Inserts one finite box into every cell it covers.
    fn insert(&mut self, index: usize, rect: Rect) {
        if self.cols == 0 || self.rows == 0 {
            self.overflow.push(index);
            return;
        }

        let last_col = grid_isize(self.cols) - 1;
        let last_row = grid_isize(self.rows) - 1;
        let col_min = grid_coord((rect.x - self.min_x) / self.cell).clamp(0, last_col);
        let col_max = grid_coord((rect.x + rect.width - self.min_x) / self.cell).clamp(0, last_col);
        let row_min = grid_coord((rect.y - self.min_y) / self.cell).clamp(0, last_row);
        let row_max =
            grid_coord((rect.y + rect.height - self.min_y) / self.cell).clamp(0, last_row);
        let count = (col_max - col_min + 1).max(0) * (row_max - row_min + 1).max(0);

        if grid_usize(count) > INDEX_MAX_CELLS_PER_ITEM {
            self.overflow.push(index);
            return;
        }

        for row in row_min..=row_max {
            for col in col_min..=col_max {
                let slot = grid_usize(row) * self.cols + grid_usize(col);
                self.cells[slot].push(index);
            }
        }
    }

    /// The sorted, deduplicated items whose boxes can contain a point at
    /// `point` grown by `radius`, including the overflow list.
    fn candidates(&self, point: Point, radius: f64, out: &mut Vec<usize>) {
        out.clear();

        if self.cols == 0 || self.rows == 0 {
            out.extend_from_slice(&self.overflow);
            return;
        }

        let search = Rect {
            x: point.x - radius,
            y: point.y - radius,
            width: 2.0 * radius,
            height: 2.0 * radius,
        };

        if !search.is_finite() {
            out.extend_from_slice(&self.all);
            return;
        }

        let search_right = search.x + search.width;
        let search_bottom = search.y + search.height;

        if search.x <= self.min_x
            && search.y <= self.min_y
            && search_right >= self.max_x
            && search_bottom >= self.max_y
        {
            out.extend_from_slice(&self.all);
            return;
        }

        let last_col = grid_isize(self.cols) - 1;
        let last_row = grid_isize(self.rows) - 1;
        let col_min = grid_coord((search.x - self.min_x) / self.cell);
        let col_max = grid_coord((search_right - self.min_x) / self.cell);
        let row_min = grid_coord((search.y - self.min_y) / self.cell);
        let row_max = grid_coord((search_bottom - self.min_y) / self.cell);

        if col_min <= last_col && col_max >= 0 && row_min <= last_row && row_max >= 0 {
            let col_min = col_min.clamp(0, last_col);
            let col_max = col_max.clamp(0, last_col);
            let row_min = row_min.clamp(0, last_row);
            let row_max = row_max.clamp(0, last_row);

            for row in row_min..=row_max {
                for col in col_min..=col_max {
                    let slot = grid_usize(row) * self.cols + grid_usize(col);
                    out.extend_from_slice(&self.cells[slot]);
                }
            }
        }

        out.extend_from_slice(&self.overflow);
        out.sort_unstable();
        out.dedup();
    }
}

/// The generation-keyed hover/press candidate index and sampled-polyline
/// cache.
///
/// Built once per (live placed, edges, routed) generation: the node grid
/// covers placed boxes (hidden nodes omitted), the edge grid covers routed
/// bounds (unrouted edges omitted), and the sampled cache starts empty and
/// stores a polyline only for an edge a pointer event actually measures.
/// The scratch candidate buffer is reused across events, so a hover does not
/// allocate for its candidate list; only the first distance measure of an
/// edge allocates its sampled polyline.
pub(super) struct HitIndex {
    node_grid: SpatialGrid,
    edge_grid: SpatialGrid,
    edge_count: usize,
    max_edge_width: Option<f64>,
    sampled: RefCell<Vec<Option<Rc<[Point]>>>>,
    scratch: RefCell<Vec<usize>>,
}

/// The generation-keyed lazy cache behind `State::hit_tables`: one built
/// [`HitIndex`] plus the exact input allocations it was built from.
///
/// Pointer events check it instead of an eager memo, so a live drag frame
/// that never asks for hit testing rebuilds nothing and only allocates
/// sampled polylines when a pointer event measures an edge.
#[expect(
    clippy::rc_buffer,
    reason = "holds the shared generation payload lists by refcount for identity checks"
)]
pub(super) struct HitIndexCache {
    placed: PlacedNodes,
    edges: Rc<Vec<EdgeRender>>,
    routed: Rc<Vec<Option<RoutedEdge>>>,
    index: Rc<HitIndex>,
}

impl HitIndexCache {
    /// Builds the cache for one placed/edges/routed generation.
    #[expect(
        clippy::rc_buffer,
        reason = "takes the shared generation payload lists by refcount for identity checks"
    )]
    pub(super) fn new(
        placed: &PlacedNodes,
        edges: &Rc<Vec<EdgeRender>>,
        routed: &Rc<Vec<Option<RoutedEdge>>>,
    ) -> Self {
        Self {
            placed: placed.clone(),
            edges: Rc::clone(edges),
            routed: Rc::clone(routed),
            index: Rc::new(HitIndex::new(placed, edges.as_slice(), routed.as_slice())),
        }
    }

    /// Whether this cache was built from the same three generations.
    #[expect(
        clippy::rc_buffer,
        reason = "compares the shared generation payload lists by refcount identity"
    )]
    pub(super) fn matches(
        &self,
        placed: &PlacedNodes,
        edges: &Rc<Vec<EdgeRender>>,
        routed: &Rc<Vec<Option<RoutedEdge>>>,
    ) -> bool {
        self.placed.same_generation(placed)
            && Rc::ptr_eq(&self.edges, edges)
            && Rc::ptr_eq(&self.routed, routed)
    }

    /// The shared index built for this generation.
    pub(super) fn index(&self) -> Rc<HitIndex> {
        Rc::clone(&self.index)
    }
}

impl HitIndex {
    /// Builds the index over one placed/edges/routed generation.
    pub(super) fn new(
        placed: &PlacedNodes,
        edges: &[EdgeRender],
        routed: &[Option<RoutedEdge>],
    ) -> Self {
        let node_grid = SpatialGrid::build(placed.payloads().len(), |index| {
            let entry = placed.at(index);

            (!entry.payload.hidden).then_some(entry.rect)
        });
        let edge_grid = SpatialGrid::build(edges.len(), |index| {
            routed
                .get(index)
                .and_then(Option::as_ref)
                .map(|edge| edge.bounds)
        });
        let max_edge_width = edges
            .iter()
            .filter_map(|edge| edge.interaction_width)
            .filter(|width| width.is_finite() && *width >= 0.0)
            .reduce(f64::max);

        Self {
            node_grid,
            edge_grid,
            edge_count: edges.len(),
            max_edge_width,
            sampled: RefCell::new(vec![None; edges.len()]),
            scratch: RefCell::new(Vec::new()),
        }
    }

    /// The candidate placed-node indices for `flow`, ascending.
    fn node_candidates(&self, flow: Point, out: &mut Vec<usize>) {
        self.node_grid.candidates(flow, 0.0, out);
    }

    /// The candidate edge indices for a point at `flow` with `width`, ascending.
    fn edge_candidates(&self, flow: Point, width: f64, out: &mut Vec<usize>) {
        if !width.is_finite() || width < 0.0 {
            out.clear();
            out.extend(0..self.edge_count);
            return;
        }

        let radius = self
            .max_edge_width
            .map_or(width, |override_width| width.max(override_width));
        self.edge_grid.candidates(flow, radius, out);
    }

    /// The number of cached sampled edges and the points they hold, for the
    /// timing harness's memory report.
    #[cfg(test)]
    fn sampled_stats(&self) -> (usize, usize) {
        let sampled = self.sampled.borrow();

        sampled
            .iter()
            .fold((0, 0), |(edges, points), slot| match slot {
                Some(polyline) => (edges + 1, points + polyline.len()),
                None => (edges, points),
            })
    }

    /// The distance from `flow` to the painted edge at `index`, sampling the
    /// polyline once and reusing it for later pointer events in this
    /// generation.
    fn edge_distance(
        &self,
        index: usize,
        flow: Point,
        edge: &EdgeRender,
        routed_edge: &RoutedEdge,
    ) -> f64 {
        if let Some(points) = self
            .sampled
            .borrow()
            .get(index)
            .and_then(Option::as_ref)
            .map(Rc::clone)
        {
            return polyline_distance(flow, &points);
        }

        let resolved = &routed_edge.resolved;
        let points: Rc<[Point]> = Rc::from(edge_polyline(EdgeHit {
            id: edge.id.as_str(),
            source: routed_edge.source,
            target: routed_edge.target,
            kind: resolved.kind,
            options: resolved.path_options,
        }));
        let distance = polyline_distance(flow, &points);

        if let Some(slot) = self.sampled.borrow_mut().get_mut(index) {
            *slot = Some(points);
        }

        distance
    }
}

/// Which gates an edge hit applies.
#[derive(Debug, Clone, Copy)]
pub(super) enum EdgeHitGate {
    /// A press or context menu: the per-edge selectable flag over the
    /// global switch.
    Press { global_selectable: bool },
    /// A hover: no selectable gate; hidden edges, hidden endpoint nodes
    /// and missing endpoints are skipped.
    Hover,
}

/// `bounds` grown by `allowed` on every side.
///
/// A point exactly `allowed` from a bounds edge lies on the expanded edge,
/// and [`Rect::contains_point`] admits edge points, so such a point still
/// reaches the distance measure.
fn expanded_bounds(bounds: Rect, allowed: f64) -> Rect {
    Rect {
        x: bounds.x - allowed,
        y: bounds.y - allowed,
        width: bounds.width + 2.0 * allowed,
        height: bounds.height + 2.0 * allowed,
    }
}

/// One edge hit: its payload index and id, its distance from the pointer,
/// and its stacking key.
struct EdgeCandidate<'a> {
    index: usize,
    id: &'a str,
    distance: f64,
    order: PaintOrder,
}

/// The hit for one edge, through the same gates as paint: selectable,
/// visible, and within its interaction width.
///
/// The distance is measured on the painted route and the route-time bounds,
/// grown by the interaction width, reject a point before that measure: the
/// route lies inside the bounds, so such a point is farther than the width
/// from every point of the route, and the measure re-routes and re-samples
/// the edge. The finite guards keep degenerate widths and bounds on the
/// distance path, whose comparisons decide those cases exactly as before.
/// A huge finite width can also overflow the expanded rectangle to
/// non-finite extents; those fall through to the measure too.
#[expect(
    clippy::too_many_arguments,
    reason = "one edge resolved from the tables a pointer event already holds"
)]
fn edge_candidate<'a>(
    index: usize,
    edge: &'a EdgeRender,
    routed: &[Option<RoutedEdge>],
    visibility: &EdgeVisibilitySet,
    paint: &PaintZ,
    mode: ZIndexMode,
    flow: Point,
    width: f64,
    gate: EdgeHitGate,
    cache: Option<&HitIndex>,
) -> Option<EdgeCandidate<'a>> {
    let routed_edge = routed.get(index).and_then(Option::as_ref)?;
    let resolved = &routed_edge.resolved;
    let selectable = match gate {
        EdgeHitGate::Press { global_selectable } => {
            gate_open(edge.hidden, resolved.selectable, global_selectable)
        }
        EdgeHitGate::Hover => !edge.hidden,
    };

    if !selectable {
        return None;
    }

    // An unpainted edge cannot be hovered or pressed: the stored
    // classification carries the hidden and culling verdicts, exactly as
    // in paint, with no dragged-set bypass.
    let entry = visibility.edges.get(index)?;

    if !entry.shown(edge, None) {
        return None;
    }

    let allowed = edge_hit_width(edge, width);
    let expanded = expanded_bounds(routed_edge.bounds, allowed);

    if allowed.is_finite()
        && allowed >= 0.0
        && routed_edge.bounds.is_finite()
        && expanded.is_finite()
        && !expanded.contains_point(flow)
    {
        #[cfg(feature = "stats")]
        crate::stats::record_edge_hit_bounds_rejection();

        return None;
    }

    #[cfg(feature = "stats")]
    crate::stats::record_edge_hit_distance_check();

    let distance = cache.map_or_else(
        || {
            distance_to_edge(
                flow,
                EdgeHit {
                    id: edge.id.as_str(),
                    source: routed_edge.source,
                    target: routed_edge.target,
                    kind: resolved.kind,
                    options: resolved.path_options,
                },
            )
        },
        |hit_index| hit_index.edge_distance(index, flow, edge, routed_edge),
    );

    if distance > allowed {
        return None;
    }

    Some(EdgeCandidate {
        index,
        id: edge.id.as_str(),
        distance,
        order: PaintOrder::edge(visibility, mode, index, edge, paint),
    })
}

/// Whether `candidate` outranks `best`.
///
/// The higher paint band wins first, then the nearer distance inside one
/// band, then the higher [`PaintZ::edge_z`], then the later payload entry
/// (the order `paint_edge_set`'s stable sort uses: ties in payload order,
/// the later edge on top). A NaN distance ties with nothing and, if stored,
/// blocks every later candidate; both match the old nearest-only rule.
#[expect(
    clippy::float_cmp,
    reason = "an exact distance tie is what paint order breaks; a margin would reorder near-equal hits"
)]
fn edge_replaces(candidate: &EdgeCandidate<'_>, best: &EdgeCandidate<'_>) -> bool {
    if candidate.order.layer != best.order.layer {
        return candidate.order.layer > best.order.layer;
    }

    if candidate.distance != best.distance {
        return candidate.distance < best.distance;
    }

    candidate.order >= best.order
}

/// The best edge hit over the whole payload list.
#[cfg(test)]
#[expect(
    clippy::too_many_arguments,
    reason = "the tables a pointer event already holds, threaded to each edge"
)]
fn edge_best<'a>(
    edges: &'a [EdgeRender],
    routed: &[Option<RoutedEdge>],
    visibility: &EdgeVisibilitySet,
    paint: &PaintZ,
    mode: ZIndexMode,
    flow: Point,
    width: f64,
    gate: EdgeHitGate,
) -> Option<EdgeCandidate<'a>> {
    let mut nearest: Option<EdgeCandidate<'_>> = None;

    for (index, edge) in edges.iter().enumerate() {
        let Some(candidate) = edge_candidate(
            index, edge, routed, visibility, paint, mode, flow, width, gate, None,
        ) else {
            continue;
        };

        if nearest
            .as_ref()
            .is_none_or(|best| edge_replaces(&candidate, best))
        {
            nearest = Some(candidate);
        }
    }

    nearest
}

/// The id of the winning edge at `flow`, if any.
///
/// Hit testing reads the shared routed generation and visibility
/// classifications (callers read both memos untracked): a hit lands on
/// the painted line even mid-drag. Hits follow the painted line: an
/// edge the classification culls never hits, with no dragged-set bypass
/// (a drag owns the pointer, so no hit can arrive while one runs).
///
/// `paint` is the edge canvases' z table (`paint_z`), the one
/// `paint_edge_set` stable-sorts by: it keys on the committed placed
/// generation, the edges-elevate prop and a tracked selection. `mode`
/// splits the payload across the two edge canvases ([`EdgeVisibility::in_layer`]),
/// exactly as paint does.
#[cfg(test)]
#[expect(
    clippy::too_many_arguments,
    reason = "the tables a pointer event already holds, threaded to each edge"
)]
pub(super) fn edge_at_flow_point(
    edges: &[EdgeRender],
    routed: &[Option<RoutedEdge>],
    visibility: &EdgeVisibilitySet,
    paint: &PaintZ,
    mode: ZIndexMode,
    flow: Point,
    width: f64,
    gate: EdgeHitGate,
) -> Option<String> {
    edge_best(edges, routed, visibility, paint, mode, flow, width, gate)
        .map(|hit| hit.id.to_owned())
}

/// The winning canvas target at one pointer position.
#[derive(Debug, Clone, Copy)]
pub(super) enum CanvasTarget<'a> {
    /// The topmost node, at its graph index.
    Node(PlacedNode<'a>),
    /// The topmost edge, at its payload index.
    Edge { index: usize, id: &'a str },
}

/// Whether no edge can outrank `node`: it paints above the highest edge
/// band (the regular node band does; the container band does not).
fn node_wins_outright(node: Option<&(PlacedNode<'_>, PaintOrder)>) -> bool {
    node.is_some_and(|(_, order)| order.layer > Z_ABOVE_EDGES)
}

/// The higher stacking key wins; a node keeps an exact cross-kind tie
/// (impossible while the node and edge bands are disjoint).
fn winning_target<'a>(
    node: Option<(PlacedNode<'a>, PaintOrder)>,
    edge: Option<EdgeCandidate<'a>>,
) -> Option<CanvasTarget<'a>> {
    match (node, edge) {
        (None, None) => None,
        (Some((node, _)), None) => Some(CanvasTarget::Node(node)),
        (None, Some(edge)) => Some(CanvasTarget::Edge {
            index: edge.index,
            id: edge.id,
        }),
        (Some((node, node_order)), Some(edge)) => {
            if edge.order > node_order {
                Some(CanvasTarget::Edge {
                    index: edge.index,
                    id: edge.id,
                })
            } else {
                Some(CanvasTarget::Node(node))
            }
        }
    }
}

/// The tables one pointer event resolves against, read once from the view's
/// memos: the live placed nodes, the edge payloads, and the routed,
/// visibility and paint generations paint reads.
pub(super) struct HitTables {
    placed: PlacedNodes,
    #[expect(
        clippy::rc_buffer,
        reason = "the memo's generation clones by refcount per event, never the list"
    )]
    edges: Rc<Vec<EdgeRender>>,
    #[expect(
        clippy::rc_buffer,
        reason = "the memo's generation clones by refcount per event, never the list"
    )]
    routed: Rc<Vec<Option<RoutedEdge>>>,
    visibility: EdgeVisibilitySet,
    node_paint: Rc<PaintZ>,
    edge_paint: Rc<PaintZ>,
    mode: ZIndexMode,
    index: Rc<HitIndex>,
}

impl HitTables {
    /// Bundles one event's memo reads. Every value is a refcount clone or a
    /// copy of the memo's cached generation; no list is rebuilt.
    #[expect(
        clippy::rc_buffer,
        reason = "the memo's generation clones by refcount per event, never the list"
    )]
    #[expect(
        clippy::too_many_arguments,
        reason = "the tables one pointer event already holds, bundled once per event"
    )]
    pub(super) fn new(
        placed: PlacedNodes,
        edges: Rc<Vec<EdgeRender>>,
        routed: Rc<Vec<Option<RoutedEdge>>>,
        visibility: EdgeVisibilitySet,
        node_paint: Rc<PaintZ>,
        edge_paint: Rc<PaintZ>,
        mode: ZIndexMode,
        index: Rc<HitIndex>,
    ) -> Self {
        Self {
            placed,
            edges,
            routed,
            visibility,
            node_paint,
            edge_paint,
            mode,
            index,
        }
    }

    /// The topmost node under `flow`, through the node grid's candidates.
    fn indexed_node_candidate(&self, flow: Point) -> Option<(PlacedNode<'_>, PaintOrder)> {
        let mut out = self.index.scratch.borrow_mut();
        self.index.node_candidates(flow, &mut out);
        node_candidate_from(&self.placed, flow, &self.node_paint, out.iter().copied())
    }

    /// The best edge hit over the edge grid's candidates, in payload order.
    fn indexed_edge_best(
        &self,
        flow: Point,
        width: f64,
        gate: EdgeHitGate,
    ) -> Option<EdgeCandidate<'_>> {
        let mut out = self.index.scratch.borrow_mut();
        self.index.edge_candidates(flow, width, &mut out);

        let mut nearest: Option<EdgeCandidate<'_>> = None;

        for &index in out.iter() {
            let Some(edge) = self.edges.get(index) else {
                continue;
            };

            let Some(candidate) = edge_candidate(
                index,
                edge,
                &self.routed,
                &self.visibility,
                &self.edge_paint,
                self.mode,
                flow,
                width,
                gate,
                Some(&self.index),
            ) else {
                continue;
            };

            if nearest
                .as_ref()
                .is_none_or(|best| edge_replaces(&candidate, best))
            {
                nearest = Some(candidate);
            }
        }

        nearest
    }

    /// The winning target at `flow`: the best node and the best edge
    /// compared by the shared stacking key, so a node does not always win.
    ///
    /// `width` is the global edge interaction width and `gate` the
    /// per-event selectable rules. The node search reads the node paint
    /// snapshot and the edge search the edge canvas table, so each hit
    /// follows the stacking its paint path uses.
    pub(super) fn target(
        &self,
        flow: Point,
        width: f64,
        gate: EdgeHitGate,
    ) -> Option<CanvasTarget<'_>> {
        let node = self.indexed_node_candidate(flow);

        // No edge paints above the regular node band: a node there wins
        // outright, without scanning a single edge (the common node hover).
        if node_wins_outright(node.as_ref()) {
            return node.map(|(entry, _)| CanvasTarget::Node(entry));
        }

        let edge = self.indexed_edge_best(flow, width, gate);

        winning_target(node, edge)
    }

    /// The edge index under `flow` for a hover, or `None` when a node wins.
    ///
    /// The node lookup runs once for both the sticky re-test and the full
    /// scan. The previously hovered edge keeps the hover while it still
    /// hits and stacks above the node under the pointer, so overlapping
    /// strokes do not flicker — unless an edge from a strictly higher paint
    /// band also hits, which displaces it by paint order; otherwise the
    /// best edge is taken. The challenger check walks only the precomputed
    /// above-nodes indices (O(A) in the above-band count, not the whole
    /// payload) and is skipped outright in `Manual` mode or when the
    /// sticky edge already paints in the top edge band, where no higher
    /// band exists.
    pub(super) fn hover_edge(
        &self,
        flow: Point,
        width: f64,
        previous: Option<usize>,
    ) -> Option<usize> {
        let node = self.indexed_node_candidate(flow);

        // No edge paints above the regular node band: skip both edge
        // attempts, as the node-first hover always did.
        if node_wins_outright(node.as_ref()) {
            return None;
        }

        if let Some(index) = previous {
            let sticky = self.edges.get(index).and_then(|edge| {
                edge_candidate(
                    index,
                    edge,
                    &self.routed,
                    &self.visibility,
                    &self.edge_paint,
                    self.mode,
                    flow,
                    width,
                    EdgeHitGate::Hover,
                    Some(&self.index),
                )
            });

            if let Some(candidate) = sticky {
                let sticky_layer = candidate.order.layer;

                if matches!(
                    winning_target(node, Some(candidate)),
                    Some(CanvasTarget::Edge { .. })
                ) {
                    // Within its own band the sticky edge keeps the hover
                    // without a rescan; only a hitting edge from a strictly
                    // higher band displaces it, as paint order (and
                    // `target`) would resolve. No higher band exists in
                    // `Manual` mode (every edge is below-band there, so the
                    // mode-independent potential-above list must never be
                    // scanned) or when the sticky edge already paints in
                    // the top band. Otherwise only the precomputed
                    // above-nodes indices are challenger candidates —
                    // exactly the above-band edges in a non-`Manual` mode —
                    // so same-band edges cost nothing here.
                    if self.mode == ZIndexMode::Manual || sticky_layer >= Z_ABOVE_EDGES {
                        return Some(index);
                    }

                    let mut higher: Option<EdgeCandidate<'_>> = None;

                    for &other_index in self.visibility.above_node_indices.iter() {
                        let Some(edge) = self.edges.get(other_index) else {
                            continue;
                        };

                        let Some(challenger) = edge_candidate(
                            other_index,
                            edge,
                            &self.routed,
                            &self.visibility,
                            &self.edge_paint,
                            self.mode,
                            flow,
                            width,
                            EdgeHitGate::Hover,
                            Some(&self.index),
                        ) else {
                            continue;
                        };

                        if higher
                            .as_ref()
                            .is_none_or(|best| edge_replaces(&challenger, best))
                        {
                            higher = Some(challenger);
                        }
                    }

                    return Some(higher.map_or(index, |challenger| challenger.index));
                }
            }
        }

        let edge = self.indexed_edge_best(flow, width, EdgeHitGate::Hover);

        match winning_target(node, edge) {
            Some(CanvasTarget::Edge { index, .. }) => Some(index),
            _ => None,
        }
    }

    /// The id of the winning edge at `flow` through the indexed candidate
    /// set, without node resolution (the right-button pan arming path asks
    /// whether an edge alone is under the pointer).
    pub(super) fn edge_at_flow_point(
        &self,
        flow: Point,
        width: f64,
        gate: EdgeHitGate,
    ) -> Option<String> {
        self.indexed_edge_best(flow, width, gate)
            .map(|hit| hit.id.to_owned())
    }

    /// Whether an edge wins the press at `flow`: the node view deferring to
    /// the pane's resolution asks this.
    pub(super) fn edge_owns_press(&self, flow: Point, width: f64, global_selectable: bool) -> bool {
        matches!(
            self.target(flow, width, EdgeHitGate::Press { global_selectable }),
            Some(CanvasTarget::Edge { .. })
        )
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use super::*;
    use crate::bridge::{NodeRender, ZIndexMode};
    use crate::components::flow_view::placement::place_nodes;

    /// The paint z table the tie tests stack by: manual mode keeps each
    /// item's own `zIndex`, with no selection lift.
    fn manual_paint(placed: &PlacedNodes) -> PaintZ {
        PaintZ::new(
            placed,
            ZIndexMode::Manual,
            true,
            &BTreeSet::new(),
            &BTreeSet::new(),
        )
    }

    #[test]
    fn an_edge_hit_follows_the_painted_visibility_rule() {
        use crate::core::viewport::Rect;

        let sized = |id: &str, x: f64, label: &str| NodeRender {
            width: Some(150.0),
            height: Some(56.0),
            ..NodeRender::new(id, x, 0.0, label)
        };
        let nodes = vec![
            sized("a", 0.0, "A"),
            sized("b", 200.0, "B"),
            sized("c", 2000.0, "C"),
        ];
        let placed = place_nodes(Rc::new(nodes), Point::default());
        let registry = crate::components::connect::HandleRegistry::default();
        let edge = |id: &str, source: &str, target: &str| EdgeRender {
            id: id.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            ..EdgeRender::default()
        };
        // e1 runs a -> b; e2 runs a -> c, sharing the horizontal route
        // from a's right handle along y = 28. e1 carries the higher z, so
        // the shared segment's equal-distance tie resolves to it, as paint
        // stacks it (the stable order would put e2, later, on top at equal z).
        let mut e1 = edge("e1", "a", "b");
        e1.z_index = Some(1);
        let edges = vec![e1, edge("e2", "a", "c")];
        // Covers a and b, not c.
        let ab_visible = Rect {
            x: 0.0,
            y: 0.0,
            width: 360.0,
            height: 100.0,
        };

        let hit = |point: Point, visible: Option<crate::core::viewport::Rect>| {
            use crate::components::flow_view::placement::{derive_edge_visibility, route_edge};

            let routed: Vec<Option<RoutedEdge>> = edges
                .iter()
                .map(|edge| {
                    route_edge(
                        edge,
                        &placed,
                        &registry,
                        None,
                        crate::core::hit::ConnectionMode::Strict,
                    )
                })
                .collect();
            let visibility = derive_edge_visibility(&placed, &edges, visible);
            let z = manual_paint(&placed);

            edge_at_flow_point(
                &edges,
                &routed,
                &visibility,
                &z,
                ZIndexMode::Manual,
                point,
                10.0,
                EdgeHitGate::Hover,
            )
        };

        assert_eq!(
            hit(Point { x: 175.0, y: 28.0 }, Some(ab_visible)).as_deref(),
            Some("e1"),
            "an edge between two visible endpoints hits on its route",
        );
        assert_eq!(
            hit(Point { x: 300.0, y: 28.0 }, Some(ab_visible)).as_deref(),
            Some("e2"),
            "an edge to a culled endpoint still hits on its in-rect segment, like the paint",
        );
        assert_eq!(
            hit(
                Point { x: 175.0, y: 28.0 },
                Some(Rect {
                    x: 5000.0,
                    y: 5000.0,
                    width: 100.0,
                    height: 100.0,
                }),
            ),
            None,
            "an edge whose union box lies outside the visible rect does not hit",
        );
        assert_eq!(
            hit(Point { x: 1000.0, y: 28.0 }, None).as_deref(),
            Some("e2"),
            "with culling off the same edge hits anywhere along its route",
        );
        assert_eq!(
            hit(
                Point { x: 175.0, y: 28.0 },
                Some(Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 0.0,
                    height: 0.0,
                }),
            ),
            None,
            "a zero-area visible rect hits nothing",
        );
    }

    #[test]
    fn a_node_hit_follows_the_paint_order() {
        let node = |id: &str, z: Option<i32>, hidden: bool| {
            let mut node = NodeRender {
                width: Some(150.0),
                height: Some(56.0),
                ..NodeRender::new(id, 0.0, 0.0, id)
            };
            node.z_index = z;
            node.hidden = hidden;

            node
        };
        // Every box is the same 150 x 56 at the origin, so the point lies in
        // all of them; only the paint order decides.
        let point = Point { x: 75.0, y: 28.0 };
        let hit = |nodes: Vec<NodeRender>, mode: ZIndexMode, selected: &[&str]| {
            let placed = place_nodes(Rc::new(nodes), Point::default());
            let selected: BTreeSet<String> = selected.iter().map(|id| (*id).to_owned()).collect();
            let z = PaintZ::new(&placed, mode, true, &selected, &BTreeSet::new());

            node_candidate(&placed, point, &z).map(|(entry, _)| entry.payload.id.clone())
        };

        assert_eq!(
            hit(
                vec![node("a", Some(20), false), node("b", Some(0), false)],
                ZIndexMode::Manual,
                &[],
            )
            .as_deref(),
            Some("a"),
            "the higher manual z hits first, opposing graph order",
        );
        assert_eq!(
            hit(
                vec![node("a", Some(0), false), node("b", Some(0), false)],
                ZIndexMode::Manual,
                &[],
            )
            .as_deref(),
            Some("b"),
            "an equal z keeps the later graph entry, like the stable paint order",
        );
        assert_eq!(
            hit(
                vec![node("a", Some(0), false), node("b", Some(100), true)],
                ZIndexMode::Manual,
                &[],
            )
            .as_deref(),
            Some("a"),
            "a hidden node never hits, whatever its z",
        );
        assert_eq!(
            hit(
                vec![node("a", Some(0), false), node("b", Some(10), false)],
                ZIndexMode::Basic,
                &["a"],
            )
            .as_deref(),
            Some("a"),
            "a selected node's paint lift also lifts its hit",
        );
    }

    #[test]
    fn an_edge_hit_breaks_distance_ties_in_paint_order() {
        use crate::components::flow_view::placement::{derive_edge_visibility, route_edge};

        let sized = |id: &str, x: f64| NodeRender {
            width: Some(150.0),
            height: Some(56.0),
            ..NodeRender::new(id, x, 0.0, id)
        };
        let placed = place_nodes(
            Rc::new(vec![sized("a", 0.0), sized("b", 200.0)]),
            Point::default(),
        );
        let registry = crate::components::connect::HandleRegistry::default();
        let edge = |id: &str, z: i32| {
            let mut edge = EdgeRender {
                id: id.to_owned(),
                source: "a".to_owned(),
                target: "b".to_owned(),
                ..EdgeRender::default()
            };
            edge.z_index = Some(z);

            edge
        };
        // Every edge takes the identical a -> b route; the point sits on it,
        // so every distance ties at zero and only paint order decides.
        let point = Point { x: 175.0, y: 28.0 };
        let hit = |edges: &[EdgeRender]| {
            let routed: Vec<Option<RoutedEdge>> = edges
                .iter()
                .map(|edge| {
                    route_edge(
                        edge,
                        &placed,
                        &registry,
                        None,
                        crate::core::hit::ConnectionMode::Strict,
                    )
                })
                .collect();
            let visibility = derive_edge_visibility(&placed, edges, None);
            let z = manual_paint(&placed);

            edge_at_flow_point(
                edges,
                &routed,
                &visibility,
                &z,
                ZIndexMode::Manual,
                point,
                10.0,
                EdgeHitGate::Hover,
            )
        };

        assert_eq!(
            hit(&[edge("low", 0), edge("high", 5)]).as_deref(),
            Some("high"),
            "the higher paint z beats the first payload candidate",
        );
        assert_eq!(
            hit(&[edge("high", 5), edge("low", 0)]).as_deref(),
            Some("high"),
            "the higher paint z also beats the later payload candidate",
        );
        assert_eq!(
            hit(&[edge("first", 3), edge("second", 3)]).as_deref(),
            Some("second"),
            "an equal z keeps the later payload entry, like the stable paint order",
        );
    }

    /// A fixed-seed generator for the parity points: deterministic, no crates.
    struct Lcg(u64);

    impl Lcg {
        fn unit(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005);
            self.0 = self.0.wrapping_add(1_442_695_040_888_963_407);

            let high = u32::try_from(self.0 >> 32).unwrap_or(u32::MAX);

            f64::from(high) / 4_294_967_296.0
        }
    }

    /// The multi-edge graph the parity and counter tests hit-test over:
    /// every route kind, a hidden edge, a hidden endpoint node, selectable
    /// gates both ways, a per-edge interaction width, a differing edge z on
    /// an overlapping pair, and a fully culled pair far outside the visible
    /// rectangle.
    fn hit_parity_fixture() -> (
        Vec<EdgeRender>,
        Vec<Option<RoutedEdge>>,
        EdgeVisibilitySet,
        PaintZ,
    ) {
        use crate::bridge::EdgeKind;
        use crate::components::flow_view::placement::{derive_edge_visibility, route_edge};
        use crate::core::hit::ConnectionMode;

        let sized = |id: &str, x: f64, y: f64, label: &str| NodeRender {
            width: Some(150.0),
            height: Some(56.0),
            ..NodeRender::new(id, x, y, label)
        };
        let mut hidden_node = sized("h", 0.0, 600.0, "H");
        hidden_node.hidden = true;

        let nodes = vec![
            sized("a", 0.0, 0.0, "A"),
            sized("b", 200.0, 0.0, "B"),
            sized("g", 600.0, 0.0, "G"),
            sized("d", 0.0, 300.0, "D"),
            sized("e", 400.0, 300.0, "E"),
            hidden_node,
            sized("far1", 2000.0, 0.0, "F1"),
            sized("far2", 2400.0, 0.0, "F2"),
        ];
        let placed = place_nodes(Rc::new(nodes), Point::default());
        let registry = crate::components::connect::HandleRegistry::default();
        let edge = |id: &str, source: &str, target: &str, kind: EdgeKind| EdgeRender {
            id: id.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            kind: Some(kind),
            ..EdgeRender::default()
        };

        let mut edges = vec![
            edge("straight", "a", "b", EdgeKind::Straight),
            edge("bezier", "a", "e", EdgeKind::Bezier),
            edge("step", "d", "e", EdgeKind::Step),
            edge("smooth", "b", "e", EdgeKind::SmoothStep),
            edge("simple", "d", "b", EdgeKind::SimpleBezier),
            edge("explicit", "b", "g", EdgeKind::Straight),
            edge("unselectable", "b", "g", EdgeKind::Bezier),
            edge("hidden-edge", "a", "b", EdgeKind::Bezier),
            edge("hidden-node", "a", "h", EdgeKind::Bezier),
            edge("culled", "far1", "far2", EdgeKind::Straight),
            edge("long", "a", "far1", EdgeKind::Bezier),
        ];
        edges[2].interaction_width = Some(25.0);
        edges[5].selectable = Some(true);
        edges[6].selectable = Some(false);
        edges[7].hidden = true;
        // `straight` and `long` overlap along y = 28 at equal distance: the
        // straight edge's higher z must win that tie (the later payload
        // entry would otherwise), so the parity points exercise the z
        // tie-break, not only the payload-order one.
        edges[0].z_index = Some(1);

        let routed: Vec<Option<RoutedEdge>> = edges
            .iter()
            .map(|edge| route_edge(edge, &placed, &registry, None, ConnectionMode::Strict))
            .collect();
        // Covers a, b, g, d and e, not the far pair: the culled edge's
        // union box lies wholly outside, so it never shows.
        let visible = Rect {
            x: -100.0,
            y: -100.0,
            width: 1000.0,
            height: 800.0,
        };
        let visibility = derive_edge_visibility(&placed, &edges, Some(visible));
        let paint = PaintZ::new(
            &placed,
            ZIndexMode::Basic,
            true,
            &BTreeSet::new(),
            &BTreeSet::new(),
        );

        (edges, routed, visibility, paint)
    }

    /// The unindexed hot target, built from the free full-scan helpers for
    /// the indexed parity test.
    fn unindexed_target_name(
        tables: &HitTables,
        flow: Point,
        width: f64,
        gate: EdgeHitGate,
    ) -> Option<String> {
        let node = node_candidate(&tables.placed, flow, &tables.node_paint);
        let edge = if node_wins_outright(node.as_ref()) {
            None
        } else {
            edge_best(
                &tables.edges,
                &tables.routed,
                &tables.visibility,
                &tables.edge_paint,
                tables.mode,
                flow,
                width,
                gate,
            )
        };

        winning_target(node, edge).map(|target| match target {
            CanvasTarget::Node(node) => node.payload.id.clone(),
            CanvasTarget::Edge { id, .. } => id.to_owned(),
        })
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one parity test builds the fixture and sweeps points, widths, gates and modes"
    )]
    fn indexed_candidates_match_the_unindexed_scan() {
        use crate::bridge::{EdgeKind, ZIndexMode};
        use crate::components::flow_view::placement::{derive_edge_visibility, route_edge};
        use crate::core::hit::ConnectionMode;
        use crate::core::viewport::Rect;

        let sized = |id: &str, x: f64, y: f64| NodeRender {
            width: Some(120.0),
            height: Some(40.0),
            ..NodeRender::new(id, x, y, id)
        };
        let mut hidden = sized("hidden", 10.0, 10.0);
        hidden.hidden = true;
        let mut child = sized("child", 20.0, 20.0);
        child.parent_id = Some("group".to_owned());
        let nodes = vec![
            sized("a", 0.0, 0.0),
            sized("b", 200.0, 0.0),
            sized("c", 0.0, 200.0),
            sized("group", -20.0, -20.0),
            child,
            hidden,
            // Duplicate id: last wins for routes, both boxes hit.
            sized("dup", 100.0, 100.0),
            sized("dup", 240.0, 240.0),
            // Far diagonal endpoints make the long edge overflow the grid.
            sized("far", 4000.0, 4000.0),
            sized("far2", 3600.0, 3900.0),
        ];
        let placed = place_nodes(Rc::new(nodes), Point::default());
        let registry = crate::components::connect::HandleRegistry::default();
        let edge = |id: &str, source: &str, target: &str, kind: EdgeKind| EdgeRender {
            id: id.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            kind: Some(kind),
            ..EdgeRender::default()
        };
        let mut edges = vec![
            edge("straight", "a", "b", EdgeKind::Straight),
            edge("bezier", "a", "far", EdgeKind::Bezier),
            edge("step", "c", "dup", EdgeKind::Step),
            edge("smooth", "dup", "b", EdgeKind::SmoothStep),
            edge("simple", "c", "group", EdgeKind::SimpleBezier),
            edge("wide", "child", "dup", EdgeKind::Straight),
            edge("nan-width", "a", "c", EdgeKind::Straight),
            edge("negative-width", "b", "c", EdgeKind::Straight),
            edge("hidden-edge", "a", "c", EdgeKind::Straight),
            edge("overflow", "a", "far", EdgeKind::Straight),
            edge("culled", "far", "far2", EdgeKind::Straight),
        ];
        edges[5].interaction_width = Some(500.0);
        edges[6].interaction_width = Some(f64::NAN);
        edges[7].interaction_width = Some(-5.0);
        edges[8].hidden = true;
        edges[9].z_index = Some(3);
        edges[0].z_index = Some(1);

        let routed: Vec<Option<RoutedEdge>> = edges
            .iter()
            .map(|edge| route_edge(edge, &placed, &registry, None, ConnectionMode::Strict))
            .collect();
        let visible = Rect {
            x: -50.0,
            y: -50.0,
            width: 500.0,
            height: 500.0,
        };
        let visibility = derive_edge_visibility(&placed, &edges, Some(visible));

        for mode in [ZIndexMode::Basic, ZIndexMode::Manual] {
            let make_paint = || {
                Rc::new(PaintZ::new(
                    &placed,
                    mode,
                    true,
                    &BTreeSet::new(),
                    &BTreeSet::new(),
                ))
            };
            let edges_rc = Rc::new(edges.clone());
            let routed_rc = Rc::new(routed.clone());
            let index = Rc::new(HitIndex::new(&placed, &edges_rc, &routed_rc));
            let tables = HitTables::new(
                placed.clone(),
                edges_rc,
                routed_rc,
                visibility.clone(),
                make_paint(),
                make_paint(),
                mode,
                index,
            );

            let mut points = Vec::new();
            for x in [
                -200.0, -10.0, 0.0, 50.0, 120.0, 200.0, 300.0, 500.0, 3000.0, 4000.0,
            ] {
                for y in [-200.0, -5.0, 0.0, 30.0, 120.0, 240.0, 500.0, 3000.0, 4000.0] {
                    points.push(Point { x, y });
                }
            }
            points.extend([
                Point { x: 175.0, y: 20.0 },
                Point { x: 60.0, y: 120.0 },
                Point {
                    x: 2000.0,
                    y: 2000.0,
                },
                Point {
                    x: 10_000.0,
                    y: 10_000.0,
                },
            ]);

            for width in [0.0, 1.0, 10.0, 50.0, 500.0, 2000.0] {
                for point in &points {
                    for gate in [
                        EdgeHitGate::Hover,
                        EdgeHitGate::Press {
                            global_selectable: true,
                        },
                        EdgeHitGate::Press {
                            global_selectable: false,
                        },
                    ] {
                        let expected = unindexed_target_name(&tables, *point, width, gate);
                        let got = tables
                            .target(*point, width, gate)
                            .map(|target| match target {
                                CanvasTarget::Node(node) => node.payload.id.clone(),
                                CanvasTarget::Edge { id, .. } => id.to_owned(),
                            });
                        assert_eq!(
                            got, expected,
                            "indexed target mismatch at {point:?} width {width} gate {gate:?} mode {mode:?}",
                        );
                    }
                }
            }

            for width in [f64::NAN, f64::INFINITY, -1.0] {
                for point in points.iter().take(12) {
                    let expected =
                        unindexed_target_name(&tables, *point, width, EdgeHitGate::Hover);
                    let got = tables
                        .target(*point, width, EdgeHitGate::Hover)
                        .map(|target| match target {
                            CanvasTarget::Node(node) => node.payload.id.clone(),
                            CanvasTarget::Edge { id, .. } => id.to_owned(),
                        });
                    assert_eq!(
                        got, expected,
                        "degenerate width {width} mismatch at {point:?}",
                    );
                }
            }
        }
    }

    /// The unfiltered reference: the same selectable, visibility, width and
    /// paint-order gates as [`edge_at_flow_point`], but every surviving edge
    /// is measured with `distance_to_edge` and none is bounds-rejected.
    /// The ordering itself is the component's own ([`edge_replaces`] over
    /// [`PaintOrder`]), so only the bounds gate is being cross-checked
    /// here; the ordering directions are pinned by the dedicated
    /// cross-layer tests in this module.
    #[expect(
        clippy::too_many_arguments,
        reason = "a test reference mirrors the component's tables argument for argument"
    )]
    fn brute_force_hit(
        edges: &[EdgeRender],
        routed: &[Option<RoutedEdge>],
        visibility: &EdgeVisibilitySet,
        paint: &PaintZ,
        mode: ZIndexMode,
        flow: Point,
        width: f64,
        gate: EdgeHitGate,
    ) -> Option<String> {
        let mut nearest: Option<EdgeCandidate<'_>> = None;

        for (index, edge) in edges.iter().enumerate() {
            let Some(routed_edge) = routed.get(index).and_then(Option::as_ref) else {
                continue;
            };
            let resolved = &routed_edge.resolved;
            let selectable = match gate {
                EdgeHitGate::Press { global_selectable } => {
                    gate_open(edge.hidden, resolved.selectable, global_selectable)
                }
                EdgeHitGate::Hover => !edge.hidden,
            };

            if !selectable {
                continue;
            }

            let Some(entry) = visibility.edges.get(index) else {
                continue;
            };

            if !entry.shown(edge, None) {
                continue;
            }

            let distance = distance_to_edge(
                flow,
                EdgeHit {
                    id: edge.id.as_str(),
                    source: routed_edge.source,
                    target: routed_edge.target,
                    kind: resolved.kind,
                    options: resolved.path_options,
                },
            );

            if distance > edge_hit_width(edge, width) {
                continue;
            }

            let candidate = EdgeCandidate {
                index,
                id: edge.id.as_str(),
                distance,
                order: PaintOrder::edge(visibility, mode, index, edge, paint),
            };

            if nearest
                .as_ref()
                .is_none_or(|best| edge_replaces(&candidate, best))
            {
                nearest = Some(candidate);
            }
        }

        nearest.map(|hit| hit.id.to_owned())
    }

    #[test]
    fn bounds_rejection_matches_the_unfiltered_distance_measure() {
        let (edges, routed, visibility, paint) = hit_parity_fixture();

        let mut points = Vec::new();
        let mut lcg = Lcg(0x2545_F491_4F6C_DD1D);
        for _ in 0..400 {
            points.push(Point {
                x: -200.0 + 3000.0 * lcg.unit(),
                y: -200.0 + 1100.0 * lcg.unit(),
            });
        }

        // Exactly on the sampled routes and at their ends.
        for index in [0usize, 1, 2, 3, 4, 9] {
            let routed_edge = routed[index].as_ref().expect("the fixture edges all route");
            let sampled = crate::core::edges::routed_path(
                routed_edge.resolved.kind,
                routed_edge.source,
                routed_edge.target,
                routed_edge.resolved.path_options,
            );
            points.push(sampled.points[0]);
            points.push(sampled.points[sampled.points.len() / 2]);
            points.push(sampled.points[sampled.points.len() - 1]);
        }

        // Exactly at the allowed distance: 10 either side of the straight
        // route at y = 28, and 25 (the step edge's own width) either side
        // of its horizontal route at y = 328.
        points.push(Point { x: 175.0, y: 38.0 });
        points.push(Point { x: 175.0, y: 18.0 });
        points.push(Point { x: 275.0, y: 353.0 });
        points.push(Point { x: 275.0, y: 303.0 });

        let gates = [
            EdgeHitGate::Press {
                global_selectable: true,
            },
            EdgeHitGate::Press {
                global_selectable: false,
            },
            EdgeHitGate::Hover,
        ];

        for point in &points {
            for width in [0.0, 10.0, 25.0] {
                for gate in gates {
                    let got = edge_at_flow_point(
                        &edges,
                        &routed,
                        &visibility,
                        &paint,
                        ZIndexMode::Basic,
                        *point,
                        width,
                        gate,
                    );
                    let want = brute_force_hit(
                        &edges,
                        &routed,
                        &visibility,
                        &paint,
                        ZIndexMode::Basic,
                        *point,
                        width,
                        gate,
                    );

                    assert_eq!(
                        got, want,
                        "point {point:?} at width {width} through {gate:?} must match the unfiltered measure",
                    );
                }
            }
        }

        // The overlapping straight/long pair shares the y = 28 line, so
        // this point ties on distance: the straight edge's higher z must
        // win over the later payload entry, proving the z tie-break is
        // exercised, not only compared.
        let shared = Point { x: 175.0, y: 28.0 };
        assert_eq!(
            edge_at_flow_point(
                &edges,
                &routed,
                &visibility,
                &paint,
                ZIndexMode::Basic,
                shared,
                10.0,
                EdgeHitGate::Hover,
            )
            .as_deref(),
            Some("straight"),
            "the higher z wins the equal-distance tie over the later payload entry",
        );
    }

    #[test]
    fn rounded_bounds_contain_every_rounded_sampled_point() {
        use crate::bridge::EdgeKind;
        use crate::components::flow_view::placement::route_edge;
        use crate::core::edges::{
            PathKind, round_coord, routed_path, routed_path_only_with_bounds,
        };
        use crate::core::hit::ConnectionMode;

        // Fractional endpoints (10.04, 20.06) to (130.24, 88.06): rounding
        // moves every hull corner, unlike the integral parity fixture
        // above where `round_coord` is a no-op. Node a's right midpoint
        // and node b's left midpoint land exactly on those points.
        let sized = |id: &str, x: f64, y: f64| NodeRender {
            width: Some(150.0),
            height: Some(56.0),
            ..NodeRender::new(id, x, y, id)
        };
        let placed = place_nodes(
            Rc::new(vec![sized("a", -139.96, -7.94), sized("b", 130.24, 60.06)]),
            Point::default(),
        );
        let registry = crate::components::connect::HandleRegistry::default();

        for (edge_kind, path_kind) in [
            (EdgeKind::Straight, PathKind::Straight),
            (EdgeKind::Step, PathKind::Step),
            (EdgeKind::SmoothStep, PathKind::SmoothStep),
            (EdgeKind::Bezier, PathKind::Bezier),
            (EdgeKind::SimpleBezier, PathKind::SimpleBezier),
        ] {
            let edge = EdgeRender {
                id: "e".to_owned(),
                source: "a".to_owned(),
                target: "b".to_owned(),
                kind: Some(edge_kind),
                ..EdgeRender::default()
            };
            let routed_edge = route_edge(&edge, &placed, &registry, None, ConnectionMode::Strict)
                .expect("the fractional edge routes");

            assert_eq!(
                routed_edge.resolved.kind, path_kind,
                "the routed edge keeps the requested kind for {path_kind:?}",
            );

            let sampled = routed_path(
                path_kind,
                routed_edge.source,
                routed_edge.target,
                routed_edge.resolved.path_options,
            );
            let (_, exact_bounds) = routed_path_only_with_bounds(
                path_kind,
                routed_edge.source,
                routed_edge.target,
                routed_edge.resolved.path_options,
            );

            // Sensitivity guard: at least one rounded sample (the rounded
            // source endpoint) must fall outside the exact hull, so this
            // test would fail if the stored bounds were exact instead of
            // rounded.
            let mut saw_outside_exact = false;

            for point in &sampled.points {
                let rounded = Point {
                    x: round_coord(point.x),
                    y: round_coord(point.y),
                };

                if !exact_bounds.contains_point(rounded) {
                    saw_outside_exact = true;
                }

                assert!(
                    routed_edge.bounds.contains_point(rounded),
                    "{path_kind:?}: rounded sampled point {rounded:?} (from {point:?}) \
                     lies outside the rounded bounds {:?} (exact bounds {exact_bounds:?})",
                    routed_edge.bounds,
                );
            }

            assert!(
                saw_outside_exact,
                "{path_kind:?}: the fractional fixture must move a rounded sample \
                 outside the exact hull, or the containment check is insensitive",
            );
        }
    }

    #[test]
    fn a_width_zero_hit_lands_on_the_rounded_painted_straight_start() {
        use crate::bridge::EdgeKind;
        use crate::components::flow_view::placement::{derive_edge_visibility, route_edge};
        use crate::core::hit::ConnectionMode;

        // Node a's right midpoint is (10.04, 20.06) and node b's left
        // midpoint is (30.24, 40), so the straight edge paints
        // `M 10,20.1L 30.2,40` while its exact start sits off the painted
        // line. At a zero interaction width the painted start used to be
        // bounds-rejected (and is ~0.057 from the exact segment); hit
        // geometry now rounds with the painting, so it hits.
        let sized = |id: &str, x: f64, y: f64| NodeRender {
            width: Some(150.0),
            height: Some(56.0),
            ..NodeRender::new(id, x, y, id)
        };
        let placed = place_nodes(
            Rc::new(vec![sized("a", -139.96, -7.94), sized("b", 30.24, 12.0)]),
            Point::default(),
        );
        let registry = crate::components::connect::HandleRegistry::default();
        let edges = vec![EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            kind: Some(EdgeKind::Straight),
            ..EdgeRender::default()
        }];
        let routed: Vec<Option<RoutedEdge>> = edges
            .iter()
            .map(|edge| route_edge(edge, &placed, &registry, None, ConnectionMode::Strict))
            .collect();
        let visibility = derive_edge_visibility(&placed, &edges, None);
        let paint = manual_paint(&placed);

        let routed_edge = routed[0].as_ref().expect("the regression edge routes");
        assert_eq!(
            routed_edge.path.path.path, "M 10,20.1L 30.2,40",
            "the painted string rounds the endpoints to a tenth",
        );
        assert!(
            (routed_edge.bounds.x - 10.0).abs() < 1e-9
                && (routed_edge.bounds.y - 20.1).abs() < 1e-9
                && (routed_edge.bounds.x + routed_edge.bounds.width - 30.2).abs() < 1e-9
                && (routed_edge.bounds.y + routed_edge.bounds.height - 40.0).abs() < 1e-9,
            "the route bounds follow the rounded painted endpoints; got {:?}",
            routed_edge.bounds,
        );

        let hit = |point: Point| {
            edge_at_flow_point(
                &edges,
                &routed,
                &visibility,
                &paint,
                ZIndexMode::Manual,
                point,
                0.0,
                EdgeHitGate::Hover,
            )
        };

        assert_eq!(
            hit(Point { x: 10.0, y: 20.1 }).as_deref(),
            Some("e"),
            "a pointer exactly on the painted start hits at width zero",
        );
        assert_eq!(
            hit(Point { x: 10.04, y: 20.06 }),
            None,
            "the exact unpainted start is outside the rounded hit geometry at width zero",
        );
    }

    #[test]
    fn a_huge_interaction_width_still_hits_through_the_bounds_gate() {
        let (mut edges, routed, visibility, z) = hit_parity_fixture();

        // Wide enough that expanding the straight route's bounds by it
        // overflows the rectangle extents to infinity.
        edges[0].interaction_width = Some(f64::MAX / 2.0);

        let point = Point { x: 175.0, y: 28.0 };

        for gate in [
            EdgeHitGate::Press {
                global_selectable: true,
            },
            EdgeHitGate::Hover,
        ] {
            let got = edge_at_flow_point(
                &edges,
                &routed,
                &visibility,
                &z,
                ZIndexMode::Basic,
                point,
                10.0,
                gate,
            );
            let want = brute_force_hit(
                &edges,
                &routed,
                &visibility,
                &z,
                ZIndexMode::Basic,
                point,
                10.0,
                gate,
            );

            assert_eq!(
                got.as_deref(),
                Some("straight"),
                "a point on the route still hits through {gate:?} at an overflowing width",
            );
            assert_eq!(
                got, want,
                "the overflowing width must match the unfiltered measure through {gate:?}",
            );
        }
    }

    #[cfg(feature = "stats")]
    #[test]
    fn bounds_rejections_and_distance_checks_advance() {
        let (edges, routed, visibility, paint) = hit_parity_fixture();

        let _guard = crate::stats::test_guard();

        crate::stats::reset();
        let before = crate::stats::snapshot();

        let far = edge_at_flow_point(
            &edges,
            &routed,
            &visibility,
            &paint,
            ZIndexMode::Basic,
            Point {
                x: 10_000.0,
                y: 10_000.0,
            },
            10.0,
            EdgeHitGate::Hover,
        );
        assert_eq!(far, None, "a far point hits nothing");

        let after_far = crate::stats::snapshot();
        assert!(
            after_far.edge_hit_bounds_rejections > before.edge_hit_bounds_rejections,
            "far points are rejected by the bounds gate: before {before:?} after {after_far:?}",
        );

        let near = edge_at_flow_point(
            &edges,
            &routed,
            &visibility,
            &paint,
            ZIndexMode::Basic,
            Point { x: 175.0, y: 28.0 },
            10.0,
            EdgeHitGate::Hover,
        );
        assert_eq!(
            near.as_deref(),
            Some("straight"),
            "a point on the straight route hits it",
        );

        let after_near = crate::stats::snapshot();
        assert!(
            after_near.edge_hit_distance_checks > after_far.edge_hit_distance_checks,
            "a near point reaches the distance measure: far {after_far:?} near {after_near:?}",
        );
    }

    /// A node with an explicit box, z and optional parent.
    fn boxed_node(
        id: &str,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        z: i32,
        parent: Option<&str>,
    ) -> NodeRender {
        let mut node = NodeRender {
            width: Some(width),
            height: Some(height),
            ..NodeRender::new(id, x, y, id)
        };
        node.z_index = Some(z);
        node.parent_id = parent.map(str::to_owned);

        node
    }

    /// Routes every edge over `placed`, as the view's routed memo does.
    fn route_all(placed: &PlacedNodes, edges: &[EdgeRender]) -> Vec<Option<RoutedEdge>> {
        let registry = crate::components::connect::HandleRegistry::default();

        edges
            .iter()
            .map(|edge| {
                crate::components::flow_view::placement::route_edge(
                    edge,
                    placed,
                    &registry,
                    None,
                    crate::core::hit::ConnectionMode::Strict,
                )
            })
            .collect()
    }

    /// The hit tables over one node/edge set, both paint tables in `mode`.
    fn hit_tables(placed: &PlacedNodes, edges: &[EdgeRender], mode: ZIndexMode) -> HitTables {
        let routed = route_all(placed, edges);
        let visibility =
            crate::components::flow_view::placement::derive_edge_visibility(placed, edges, None);
        let paint = || {
            Rc::new(PaintZ::new(
                placed,
                mode,
                true,
                &BTreeSet::new(),
                &BTreeSet::new(),
            ))
        };

        let edges_rc = Rc::new(edges.to_vec());
        let routed_rc = Rc::new(routed);
        let index = Rc::new(HitIndex::new(placed, &edges_rc, &routed_rc));

        HitTables::new(
            placed.clone(),
            edges_rc,
            routed_rc,
            visibility,
            paint(),
            paint(),
            mode,
            index,
        )
    }

    /// The winning target's name: a node id or an edge id.
    fn target_name(tables: &HitTables, flow: Point, gate: EdgeHitGate) -> Option<String> {
        tables.target(flow, 10.0, gate).map(|target| match target {
            CanvasTarget::Node(node) => node.payload.id.clone(),
            CanvasTarget::Edge { id, .. } => id.to_owned(),
        })
    }

    #[test]
    fn a_regular_node_outstacks_a_container_whatever_its_z() {
        // `g` is a container (`c` names it parent): 300 x 200 at the origin.
        // `c` covers its top-left corner and `r` its top-right strip; both
        // carry z 0 against the container's z 1000.
        let placed = place_nodes(
            Rc::new(vec![
                boxed_node("g", 0.0, 0.0, 300.0, 200.0, 1000, None),
                boxed_node("c", 0.0, 0.0, 150.0, 56.0, 0, Some("g")),
                boxed_node("r", 150.0, 0.0, 150.0, 56.0, 0, None),
            ]),
            Point::default(),
        );
        // Manual mode compares the raw z: only the band can lift a node.
        let tables = hit_tables(&placed, &[], ZIndexMode::Manual);
        let hover = |x: f64, y: f64| target_name(&tables, Point { x, y }, EdgeHitGate::Hover);

        assert_eq!(
            hover(75.0, 28.0).as_deref(),
            Some("c"),
            "a child in the regular node band beats its container's z 1000",
        );
        assert_eq!(
            hover(225.0, 28.0).as_deref(),
            Some("r"),
            "a regular node beats an overlapping container's z 1000",
        );
    }

    /// The cross-layer graph: container `g` (400 x 300, z 1000), its child
    /// `k`, regular node `r` inside `g`, and two straight edges crossing
    /// `g`: `above` (`k` -> `b`, an above-nodes edge) and `below`
    /// (`a` -> `d`, a below-nodes edge), with `a`, `b` and `d` outside.
    fn cross_layer_fixture() -> (PlacedNodes, Vec<EdgeRender>) {
        let placed = place_nodes(
            Rc::new(vec![
                boxed_node("g", 0.0, 0.0, 400.0, 300.0, 1000, None),
                boxed_node("k", 10.0, 10.0, 50.0, 20.0, 0, Some("g")),
                boxed_node("r", 300.0, 60.0, 100.0, 60.0, 0, None),
                boxed_node("a", -100.0, 150.0, 50.0, 20.0, 0, None),
                boxed_node("b", 600.0, 150.0, 50.0, 20.0, 0, None),
                boxed_node("d", 700.0, 150.0, 50.0, 20.0, 0, None),
            ]),
            Point::default(),
        );
        let edge = |id: &str, source: &str, target: &str| EdgeRender {
            id: id.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            kind: Some(crate::bridge::EdgeKind::Straight),
            ..EdgeRender::default()
        };

        (
            placed,
            vec![edge("above", "k", "b"), edge("below", "a", "d")],
        )
    }

    #[test]
    fn an_edge_hit_follows_the_canvas_band_order() {
        let (placed, edges) = cross_layer_fixture();
        let tables = hit_tables(&placed, &edges, ZIndexMode::Basic);

        // `above` runs (60, 20) -> (600, 160); `below` runs (-50, 160) ->
        // (700, 160). Every point lies inside the container `g`.
        let on_above_over_container = Point { x: 195.0, y: 55.0 };
        let on_above_over_regular = Point { x: 330.0, y: 90.0 };
        let on_below_over_container = Point { x: 150.0, y: 160.0 };

        for gate in [
            EdgeHitGate::Hover,
            EdgeHitGate::Press {
                global_selectable: true,
            },
        ] {
            assert_eq!(
                target_name(&tables, on_above_over_container, gate).as_deref(),
                Some("above"),
                "an above-nodes edge beats the container under it through {gate:?}",
            );
            assert_eq!(
                target_name(&tables, on_below_over_container, gate).as_deref(),
                Some("g"),
                "a below-nodes edge loses to the container over it through {gate:?}",
            );
            assert_eq!(
                target_name(&tables, on_above_over_regular, gate).as_deref(),
                Some("r"),
                "a regular node beats the above-nodes edge crossing it through {gate:?}",
            );
        }

        assert_eq!(
            tables.hover_edge(on_above_over_container, 10.0, None),
            Some(0),
            "the hover picks the above-nodes edge",
        );
        assert_eq!(
            tables.hover_edge(on_below_over_container, 10.0, None),
            None,
            "the hover leaves a below-nodes edge to the container",
        );
    }

    #[test]
    fn cross_layer_edge_hits_match_the_unfiltered_measure() {
        let (placed, edges) = cross_layer_fixture();
        let routed = route_all(&placed, &edges);
        let visibility =
            crate::components::flow_view::placement::derive_edge_visibility(&placed, &edges, None);
        let paint = PaintZ::new(
            &placed,
            ZIndexMode::Basic,
            true,
            &BTreeSet::new(),
            &BTreeSet::new(),
        );

        let mut points = Vec::new();
        let mut lcg = Lcg(0x9E37_79B9_7F4A_7C15);
        for _ in 0..300 {
            points.push(Point {
                x: -150.0 + 1000.0 * lcg.unit(),
                y: -100.0 + 600.0 * lcg.unit(),
            });
        }
        // On both routes, and where they cross at (600, 160): there both
        // distances tie at zero, so only the band order separates them.
        points.push(Point { x: 195.0, y: 55.0 });
        points.push(Point { x: 150.0, y: 160.0 });
        points.push(Point { x: 600.0, y: 160.0 });

        for point in points {
            for width in [0.0, 10.0] {
                for gate in [
                    EdgeHitGate::Hover,
                    EdgeHitGate::Press {
                        global_selectable: true,
                    },
                ] {
                    let got = edge_at_flow_point(
                        &edges,
                        &routed,
                        &visibility,
                        &paint,
                        ZIndexMode::Basic,
                        point,
                        width,
                        gate,
                    );
                    let want = brute_force_hit(
                        &edges,
                        &routed,
                        &visibility,
                        &paint,
                        ZIndexMode::Basic,
                        point,
                        width,
                        gate,
                    );

                    assert_eq!(
                        got, want,
                        "point {point:?} at width {width} through {gate:?} must match the unfiltered measure",
                    );
                }
            }
        }

        // The crossing point ties both edges at distance zero: the
        // above-nodes band must win over the later below-nodes payload
        // entry, proving the band is compared, not only carried.
        assert_eq!(
            edge_at_flow_point(
                &edges,
                &routed,
                &visibility,
                &paint,
                ZIndexMode::Basic,
                Point { x: 600.0, y: 160.0 },
                10.0,
                EdgeHitGate::Hover,
            )
            .as_deref(),
            Some("above"),
            "the above-nodes band wins the equal-distance tie",
        );
    }

    #[test]
    fn the_sticky_hover_retests_the_hovered_edge_not_the_first() {
        let placed = place_nodes(
            Rc::new(vec![
                boxed_node("a", 0.0, 0.0, 150.0, 56.0, 0, None),
                boxed_node("b", 200.0, 0.0, 150.0, 56.0, 0, None),
                boxed_node("c", 0.0, 400.0, 150.0, 56.0, 0, None),
                boxed_node("d", 200.0, 400.0, 150.0, 56.0, 0, None),
            ]),
            Point::default(),
        );
        let edge = |id: &str, source: &str, target: &str| EdgeRender {
            id: id.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            ..EdgeRender::default()
        };
        let edges = vec![edge("first", "a", "b"), edge("second", "c", "d")];
        let tables = hit_tables(&placed, &edges, ZIndexMode::Manual);
        // On the first edge's route, far from the second's.
        let on_first = Point { x: 175.0, y: 28.0 };

        assert_eq!(
            tables.hover_edge(on_first, 10.0, Some(1)),
            Some(0),
            "the hovered edge's own route is re-tested and misses, so the scan picks the first",
        );
        assert_eq!(
            tables.hover_edge(on_first, 10.0, Some(0)),
            Some(0),
            "the hovered edge keeps the hover while its route still hits",
        );
    }

    #[test]
    fn the_sticky_hover_short_circuits_the_full_scan() {
        let placed = place_nodes(
            Rc::new(vec![
                boxed_node("a", 0.0, 0.0, 150.0, 56.0, 0, None),
                boxed_node("b", 200.0, 0.0, 150.0, 56.0, 0, None),
            ]),
            Point::default(),
        );
        let edge = |id: &str| EdgeRender {
            id: id.to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        let edges = vec![edge("e0"), edge("e1"), edge("e2")];
        let tables = hit_tables(&placed, &edges, ZIndexMode::Manual);
        let point = Point { x: 175.0, y: 28.0 };

        // Three identical routes: a full scan keeps the last entry (equal
        // distance, equal z), so keeping the middle one proves the hovered
        // edge short-circuited the scan. The exact distance-check count is
        // not asserted: the counters are process-global and sibling tests
        // add to them concurrently (`stats::test_guard`'s own note), so
        // only the resolved edge can pin the short-circuit.
        assert_eq!(tables.hover_edge(point, 10.0, Some(1)), Some(1));
        assert_eq!(tables.hover_edge(point, 10.0, None), Some(2));
    }

    #[test]
    fn the_sticky_hover_yields_to_a_higher_band_edge() {
        // A dedicated crossing fixture: `above` runs (60, 20) -> (600, 160)
        // and `below` runs (-50, 120) -> (700, 120); they cross at
        // (445.71.., 120), a point no node covers (the container spans
        // x 0..200 and every endpoint sits far off), so the rows below
        // test edge-vs-edge band order, not a node over either edge.
        let placed = place_nodes(
            Rc::new(vec![
                boxed_node("g", 0.0, 0.0, 200.0, 200.0, 1000, None),
                boxed_node("k", 10.0, 10.0, 50.0, 20.0, 0, Some("g")),
                boxed_node("a", -100.0, 110.0, 50.0, 20.0, 0, None),
                boxed_node("b", 600.0, 150.0, 50.0, 20.0, 0, None),
                boxed_node("d", 700.0, 110.0, 50.0, 20.0, 0, None),
            ]),
            Point::default(),
        );
        let edge = |id: &str, source: &str, target: &str| EdgeRender {
            id: id.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            kind: Some(crate::bridge::EdgeKind::Straight),
            ..EdgeRender::default()
        };
        let edges = vec![edge("above", "k", "b"), edge("below", "a", "d")];
        let tables = hit_tables(&placed, &edges, ZIndexMode::Basic);

        assert_eq!(
            *tables.visibility.above_node_indices,
            vec![0],
            "only the above-nodes edge is a sticky challenger candidate",
        );
        let crossing = Point {
            x: 60.0 + 540.0 * 5.0 / 7.0,
            y: 120.0,
        };
        // On `below` alone: beyond the interaction width of `above`.
        let on_below_only = Point { x: 500.0, y: 120.0 };

        assert_eq!(
            tables.hover_edge(on_below_only, 10.0, Some(1)),
            Some(1),
            "on the below edge alone the sticky hover stays below",
        );
        assert_eq!(
            tables.hover_edge(crossing, 10.0, Some(1)),
            Some(0),
            "at the crossing a hitting above-band edge displaces the sticky below edge",
        );
        assert_eq!(
            tables.hover_edge(crossing, 10.0, Some(0)),
            Some(0),
            "at the crossing the sticky above edge keeps the hover",
        );
        assert_eq!(
            target_name(&tables, crossing, EdgeHitGate::Hover).as_deref(),
            Some("above"),
            "the joint target resolves the crossing to the above edge, as the sticky hover now does",
        );

        // In `Manual` mode every edge is below-band, so no challenger can
        // displace the sticky edge even where the routes cross.
        let manual = hit_tables(&placed, &edges, ZIndexMode::Manual);
        assert_eq!(
            manual.hover_edge(crossing, 10.0, Some(1)),
            Some(1),
            "manual mode has no above band, so the sticky below edge keeps the hover",
        );
    }

    /// A sparse grid graph for the hover timing harness: `count` nodes on a
    /// grid with straight edges between horizontal neighbours; the probe
    /// point sits on the first edge, far from every other edge.
    #[expect(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        reason = "the timing harness converts its grid indices to flow coordinates"
    )]
    fn sparse_hover_tables(count: usize) -> (HitTables, Point) {
        let cols = count.isqrt().max(2);
        let mut nodes: Vec<NodeRender> = Vec::with_capacity(count);

        for index in 0..count {
            let col = index % cols;
            let row = index / cols;
            let id = format!("n{index}");
            nodes.push(NodeRender {
                width: Some(80.0),
                height: Some(20.0),
                ..NodeRender::new(id.clone(), col as f64 * 220.0, row as f64 * 100.0, id)
            });
        }

        let mut edges: Vec<EdgeRender> = Vec::with_capacity(count);

        for index in 0..count.saturating_sub(1) {
            if (index + 1) % cols == 0 {
                continue;
            }

            edges.push(EdgeRender {
                id: format!("e{index}"),
                source: format!("n{index}"),
                target: format!("n{}", index + 1),
                kind: Some(crate::bridge::EdgeKind::Straight),
                ..EdgeRender::default()
            });
        }

        let placed = place_nodes(Rc::new(nodes), Point::default());

        (
            hit_tables(&placed, &edges, ZIndexMode::Basic),
            Point { x: 150.0, y: 10.0 },
        )
    }

    /// A dense crossing graph for the hover timing harness: pairs of nodes
    /// left and right, every straight edge crossing the probe point at
    /// `(500, 0)` so every edge's bounds admit the point.
    #[expect(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        reason = "the timing harness converts its pair index to a flow coordinate"
    )]
    fn dense_hover_tables(count: usize) -> (HitTables, Point) {
        let pairs = count / 2;
        let mut nodes: Vec<NodeRender> = Vec::with_capacity(pairs * 2);
        let mut edges: Vec<EdgeRender> = Vec::with_capacity(pairs);

        for index in 0..pairs {
            let spread = (index + 1) as f64;
            let left = format!("l{index}");
            let right = format!("r{index}");
            nodes.push(NodeRender {
                width: Some(80.0),
                height: Some(20.0),
                ..NodeRender::new(left.clone(), -1100.0, spread - 10.0, left.clone())
            });
            nodes.push(NodeRender {
                width: Some(80.0),
                height: Some(20.0),
                ..NodeRender::new(right.clone(), 2020.0, -spread - 10.0, right.clone())
            });
            edges.push(EdgeRender {
                id: format!("e{index}"),
                source: left,
                target: right,
                kind: Some(crate::bridge::EdgeKind::Straight),
                ..EdgeRender::default()
            });
        }

        let placed = place_nodes(Rc::new(nodes), Point::default());

        (
            hit_tables(&placed, &edges, ZIndexMode::Basic),
            Point { x: 500.0, y: 0.0 },
        )
    }

    #[test]
    #[ignore = "manual hover-hit timing harness"]
    #[expect(
        clippy::print_stderr,
        reason = "the ignored timing harness prints its measurements when run manually"
    )]
    fn perf10_hover_timing() {
        use std::hint::black_box;
        use std::time::Instant;

        #[cfg(feature = "stats")]
        let _guard = crate::stats::test_guard();

        for (name, dense, iterations) in [
            ("sparse", false, [200usize, 100, 30]),
            ("dense", true, [50, 20, 5]),
        ] {
            for (slot, scale) in [1_000usize, 10_000, 50_000].into_iter().enumerate() {
                let (tables, point) = if dense {
                    dense_hover_tables(scale)
                } else {
                    sparse_hover_tables(scale)
                };
                let _ = black_box(tables.hover_edge(point, 10.0, None));
                let (sampled_edges, sampled_points) = tables.index.sampled_stats();
                let cached_bytes = sampled_points.saturating_mul(std::mem::size_of::<Point>());
                let index_started = Instant::now();
                let rebuilt = HitIndex::new(
                    &tables.placed,
                    tables.edges.as_slice(),
                    tables.routed.as_slice(),
                );
                let index_build = index_started.elapsed();
                black_box(&rebuilt);

                #[cfg(feature = "stats")]
                let (checks_before, bounds_before) = {
                    let snapshot = crate::stats::snapshot();
                    (
                        snapshot.edge_hit_distance_checks,
                        snapshot.edge_hit_bounds_rejections,
                    )
                };

                let started = Instant::now();
                for _ in 0..iterations[slot] {
                    black_box(tables.hover_edge(black_box(point), 10.0, None));
                }
                let per = started.elapsed() / u32::try_from(iterations[slot]).unwrap_or(1);

                #[cfg(feature = "stats")]
                let (checks, bounds) = {
                    let snapshot = crate::stats::snapshot();
                    (
                        snapshot.edge_hit_distance_checks - checks_before,
                        snapshot.edge_hit_bounds_rejections - bounds_before,
                    )
                };

                #[cfg(not(feature = "stats"))]
                let (checks, bounds) = (0_u64, 0_u64);

                eprintln!(
                    "perf10_hover scene={name} scale={scale} per={per:?} checks={checks} bounds={bounds} cached_edges={sampled_edges} cached_points={sampled_points} cached_bytes={cached_bytes} index_build={index_build:?}"
                );
            }
        }
    }
}
