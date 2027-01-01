//! Paint order and edge layers for the flow canvas.
//!
//! Z-index stacking for nodes and edges, and which canvas layer paints
//! each edge.

use std::collections::VecDeque;

use super::super::{BTreeSet, CanvasArg, EdgeRender, Ink, NodeRender, ZIndexMode};
use rustc_hash::{FxBuildHasher, FxHashMap};

#[cfg(test)]
use super::PlacedNode;
use super::PlacedNodes;

/// Orders nodes by the z-index the node views stack themselves with
/// (`zIndex`), ties in graph order.
///
/// The views keep their graph-order siblings and let `zIndex` order paint
/// and hit testing, so the logical tree (and Tab) stays graph order; tests
/// use this to assert the resulting paint order.
///
/// A selected node gains 1000 when `elevate` is on and the mode is not
/// `manual`. Every other mode also stacks a sub-flow's child above its parent,
/// so a parent is never buried under its own content.
#[cfg(test)]
pub(crate) fn sort_nodes_for_paint(nodes: &mut [super::PlacedNode<'_>], paint: &PaintZ) {
    nodes.sort_by_key(|entry| paint.node_z_at(entry.index));
}

/// The paint z-index of nodes and edges under one mode and selection.
///
/// `manual` uses the item's own `zIndex`. Every other mode lifts a selected
/// item by 1000 (when elevation is on), stacks a node above its parent, and
/// adds a parented or elevated-selected endpoint's z to its edges — the
/// reference's `calculateZ` and `getElevatedEdgeZIndex`.
///
/// Owned end to end (no borrow of the placed snapshot): the endpoint
/// contribution is keyed by id here, resolved through the snapshot's
/// last-wins index at construction, so a `PaintZ` can live in a shared
/// memo behind one `Rc` and be read per replay without re-walking any
/// parent chain.
#[derive(Clone, PartialEq)]
pub(crate) struct PaintZ {
    mode: ZIndexMode,
    elevate: bool,

    /// The selected edge ids, for the selected-edge lift in `edge_z`:
    /// read from the selection signal at construction (like the node
    /// lift reads selected nodes), never from the selection-free geometry
    /// payload lists.
    selected_edges: BTreeSet<String>,

    /// Every payload's painted z-index, in graph order, computed once here:
    /// a sort reads it per comparison, so no read may walk a parent chain.
    z_by_index: Vec<i32>,

    /// Each distinct id's contribution to an edge: its last entry's z when
    /// parented or lifted, nothing otherwise.
    endpoint_by_id: FxHashMap<String, i32>,
}

impl PaintZ {
    pub(crate) fn new(
        placed: &PlacedNodes,
        mode: ZIndexMode,
        elevate: bool,
        selected: &BTreeSet<String>,
        selected_edges: &BTreeSet<String>,
    ) -> Self {
        let payloads = placed.payloads();
        let lifts = |node: &NodeRender| {
            mode != ZIndexMode::Manual && elevate && selected.contains(&node.id)
        };
        let base: Vec<i32> = payloads
            .iter()
            .map(|node| {
                node.z_index
                    .unwrap_or(0)
                    .saturating_add(if lifts(node) { 1000 } else { 0 })
            })
            .collect();

        // Each node's z is its base, at least one step above every ancestor
        // the parent walk reaches. With distinct ids the walk is memoised:
        // a node's value follows its parent once, so a deep chain resolves
        // in one linear pass instead of repeating the chain per start (the
        // old O(N * D) walk). Each cycle resolves in O(L) with a sliding-
        // window maximum over its doubled sequence, matching the per-start
        // walk exactly (including the first repeated id stopping it). A
        // duplicated id keeps the exact per-start walk because its visited
        // marks key on the canonical (last) entry, which is not a plain
        // per-node memo.
        let z_by_index = if mode == ZIndexMode::Manual {
            base
        } else if placed.distinct_ids() == payloads.len() {
            memoised_z_by_index(placed, &base)
        } else {
            // Duplicate ids keep the exact per-start walk: exactness over speed on this rare malformed graph.
            walk_z_by_index(placed, &base)
        };

        let endpoint_by_index: Vec<i32> = payloads
            .iter()
            .enumerate()
            .map(|(index, node)| {
                if mode != ZIndexMode::Manual && (node.parent_id.is_some() || lifts(node)) {
                    z_by_index[index]
                } else {
                    0
                }
            })
            .collect();

        // Key the contributions by id at each id's canonical (last) entry,
        // the same entry `endpoint_z` resolved through the snapshot index.
        let mut endpoint_by_id: FxHashMap<String, i32> =
            FxHashMap::with_capacity_and_hasher(placed.distinct_ids(), FxBuildHasher);

        for (index, node) in payloads.iter().enumerate() {
            if placed.last_index_of(&node.id) == Some(index) {
                endpoint_by_id.insert(node.id.clone(), endpoint_by_index[index]);
            }
        }

        Self {
            mode,
            elevate,
            selected_edges: selected_edges.clone(),
            z_by_index,
            endpoint_by_id,
        }
    }

    /// The painted z-index of the payload at `index`.
    pub(crate) fn node_z_at(&self, index: usize) -> i32 {
        self.z_by_index[index]
    }

    /// The contribution of the node `id` names to an edge: its z when it is
    /// parented or lifted, nothing otherwise.
    fn endpoint_z(&self, id: &str) -> i32 {
        self.endpoint_by_id.get(id).copied().unwrap_or(0)
    }

    /// An edge's painted z-index: its own, the selection lift, and the larger
    /// endpoint contribution.
    pub(crate) fn edge_z(&self, edge: &EdgeRender) -> i32 {
        let own = edge.z_index.unwrap_or(0);

        if self.mode == ZIndexMode::Manual {
            return own;
        }

        let lifted =
            own.saturating_add(if self.elevate && self.selected_edges.contains(&edge.id) {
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

/// The per-start walk, used as the fallback when payload ids repeat: the
/// visited marks key on each id's canonical (last) entry, so one shared
/// vector (reset through the touched list) preserves the exact semantics.
fn walk_z_by_index(placed: &PlacedNodes, base: &[i32]) -> Vec<i32> {
    let payloads = placed.payloads();
    let distinct = placed.distinct_ids();
    let mut z_by_index = base.to_vec();
    let mut visited = vec![false; payloads.len()];
    let mut touched: Vec<usize> = Vec::new();

    for start in 0..payloads.len() {
        let mut z = base[start];
        let mut current = start;
        let mut depth: i32 = 1;
        let canonical = placed
            .last_index_of(&payloads[start].id)
            .expect("a placed payload's id is in its own snapshot index");
        visited[canonical] = true;
        touched.push(canonical);
        let mut seen = 1;

        while seen <= distinct {
            let Some(parent) = placed.parent_of(current) else {
                break;
            };

            if visited[parent] {
                break;
            }

            visited[parent] = true;
            touched.push(parent);
            seen += 1;
            z = z.max(base[parent].saturating_add(depth));
            current = parent;
            depth = depth.saturating_add(1);
        }

        z_by_index[start] = z;

        for slot in touched.drain(..) {
            visited[slot] = false;
        }
    }

    z_by_index
}

/// Where a node is in the memoised ancestor walk's cycle detection.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    /// Not yet on any walk.
    Unvisited,

    /// On the current walk's path: a link back here closes a cycle.
    OnPath,

    /// Fully explored by an earlier walk.
    Done,
}

/// Resolves one directed parent cycle in O(L) time.
///
/// `cycle` is in parent order (`parent_of(cycle[i]) == cycle[(i + 1) % len]`),
/// so the per-start walk from `cycle[s]` scores
/// `max_{0 <= j < len} base[cycle[(s + j) % len]] + j` (saturating at
/// `i32::MAX`): walking the whole cycle would revisit `cycle[s]` itself,
/// which the walk stops at, so `j` runs only to `len - 1`.
///
/// Over the doubled cycle a step `k` ahead scores
/// `base[cycle[k % len]] + k - s` for the window `[s, s + len)` it falls
/// in, so each start's maximum is the sliding-window maximum of
/// `base[cycle[k % len]] + k` over that window. A monotonic deque holds
/// candidates in decreasing score, making each window's maximum its
/// front. Scoring in `i64` keeps `i32::MAX + j` exact until the final
/// clamp, which reproduces the walk's saturating addition.
fn resolve_cycle(cycle: &[usize], base: &[i32], z_by_index: &mut [i32], resolved: &mut [bool]) {
    let len = cycle.len();

    if len == 0 {
        return;
    }

    // The score of doubled-cycle position `k`, in `i64` so a base at
    // `i32::MAX` plus its offset cannot overflow before the clamp.
    let value = |k: usize| {
        i64::from(base[cycle[k % len]]) + i64::try_from(k).expect("a cycle position fits i64")
    };
    let mut deque: VecDeque<usize> = VecDeque::new();

    // Windows end at `s + len - 1` for `s` in `0..len`, so positions run
    // to `2 * len - 2` inclusive.
    for k in 0..(2 * len - 1) {
        while deque.back().is_some_and(|&back| value(back) <= value(k)) {
            deque.pop_back();
        }

        deque.push_back(k);

        if k + 1 < len {
            continue;
        }

        let start = k + 1 - len;

        while deque.front().is_some_and(|&front| front < start) {
            deque.pop_front();
        }

        let best = value(
            deque
                .front()
                .copied()
                .expect("the current window is non-empty"),
        );
        let offset = i64::try_from(start).expect("a cycle start position fits i64");
        let z = (best - offset).min(i64::from(i32::MAX));

        z_by_index[cycle[start]] = i32::try_from(z).expect("z is clamped to the i32 range");
        resolved[cycle[start]] = true;
    }
}

/// Memoised ancestor resolution for a unique-id snapshot: a non-cycle
/// node's z follows its resolved parent once, so a deep chain is linear.
/// Each cycle resolves in O(L) (see [`resolve_cycle`]); trees hanging off
/// cycles follow the cycle node they reach.
fn memoised_z_by_index(placed: &PlacedNodes, base: &[i32]) -> Vec<i32> {
    let count = placed.payloads().len();
    if count == 0 {
        return Vec::new();
    }

    let mut state = vec![Visit::Unvisited; count];
    let mut z_by_index = base.to_vec();
    let mut resolved = vec![false; count];

    for start in 0..count {
        if state[start] != Visit::Unvisited {
            continue;
        }

        let mut path: Vec<usize> = Vec::new();
        let mut current = Some(start);

        while let Some(index) = current {
            match state[index] {
                Visit::Unvisited => {
                    state[index] = Visit::OnPath;
                    path.push(index);
                    current = placed.parent_of(index);
                }
                Visit::OnPath => {
                    if let Some(position) = path.iter().position(|&node| node == index) {
                        resolve_cycle(&path[position..], base, &mut z_by_index, &mut resolved);
                    }
                    break;
                }
                Visit::Done => break,
            }
        }

        for &node in &path {
            state[node] = Visit::Done;
        }
    }

    for start in 0..count {
        if resolved[start] {
            continue;
        }

        let mut path: Vec<usize> = Vec::new();
        let mut current = start;

        while !resolved[current] {
            path.push(current);
            let Some(parent) = placed.parent_of(current) else {
                break;
            };
            current = parent;
        }

        for &node in path.iter().rev() {
            let z = match placed.parent_of(node) {
                Some(parent) if resolved[parent] => {
                    base[node].max(z_by_index[parent].saturating_add(1))
                }
                _ => base[node],
            };
            z_by_index[node] = z;
            resolved[node] = true;
        }
    }

    z_by_index
}

/// Which edges one canvas layer paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EdgeLayer {
    /// Every edge, painted under the nodes.
    BelowNodes,

    /// Only edges with a parented endpoint, painted above the nodes.
    AboveNodes,
}

/// What one edge layer needs from the canvas to paint: the stroke, and
/// the focus and dash state of this commit. Routing, visibility and
/// paint z ride the shared memos the canvas reads alongside this.
#[derive(Clone)]
pub(crate) struct EdgePaint<'a> {
    /// The edge stroke.
    pub(crate) stroke: nsh_core::color::Hsla,

    /// The edge stroke width in screen points, from `nshf-edge-width`.
    pub(crate) width: f32,

    /// The bright ink a selected, hovered or focused edge paints with:
    /// `nshf-edge-stroke-selected`, else `primary`.
    pub(crate) selected_stroke: nsh_core::color::Hsla,

    /// The focus ring ink (`ring`), re-stroked wider than the bright
    /// stroke on the focused edge so focus reads apart from selection.
    pub(crate) focus_ring: nsh_core::color::Hsla,

    /// The marker ink when neither the marker nor the view names one.
    pub(crate) marker_fallback: Ink,

    /// The view's default marker color.
    pub(crate) default_marker_color: Option<&'a str>,

    /// The focused edge, if any.
    pub(crate) focused: Option<&'a str>,

    /// The edge under the pointer, if any.
    pub(crate) hovered: Option<&'a str>,

    /// The animated dash offset for this commit: the platform animated
    /// value the dash march advances, or a constant zero under reduced
    /// motion.
    pub(crate) dash_offset: CanvasArg,

    /// How the edge's `z_index` and selection combine (the layer split).
    pub(crate) mode: ZIndexMode,

    /// The selected edge ids from the selection signal, for the bright
    /// selected stroke. Geometry payload lists stay selection-free, so
    /// paint never reads selected flags from them.
    pub(crate) selected_edges: &'a BTreeSet<String>,

    /// Whether the sub-pixel width LOD elides unhighlighted edges.
    pub(crate) subpixel_elide: bool,

    /// Which edges this layer paints.
    pub(crate) layer: EdgeLayer,

    /// The ids a running node drag carries, for the incident-edge culling
    /// bypass. The endpoints themselves route against the folded live
    /// boxes (see `fold_live_boxes`), so no offset rides along.
    pub(crate) drag_ids: Option<&'a BTreeSet<String>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The placed snapshot of `nodes`, for index and paint-order tests.
    fn placed_of(nodes: Vec<NodeRender>) -> PlacedNodes {
        use std::rc::Rc;

        use crate::core::viewport::Point;

        super::super::place_nodes(Rc::new(nodes), Point::default())
    }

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
        let paint = PaintZ::new(&placed, mode, elevate, &selected, &BTreeSet::new());
        sort_nodes_for_paint(&mut ordered, &paint);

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
    fn the_memoised_walk_matches_the_per_start_walk_for_distinct_ids() {
        // A cycle with a tree hanging off it, a chain and an unrelated root:
        // the memoised resolution must equal the exact per-start walk for
        // every start, including the cycle nodes whose value depends on
        // where the walk begins.
        let placed = placed_of(vec![
            ordered_node("a", None, Some("b")),
            ordered_node("b", Some(5), Some("c")),
            ordered_node("c", Some(1), Some("a")),
            ordered_node("d", Some(2), Some("b")),
            ordered_node("e", None, Some("d")),
            ordered_node("f", Some(7), None),
            ordered_node("g", None, Some("f")),
        ]);
        let base: Vec<i32> = placed
            .payloads()
            .iter()
            .map(|node| node.z_index.unwrap_or(0))
            .collect();

        assert_eq!(
            memoised_z_by_index(&placed, &base),
            walk_z_by_index(&placed, &base),
            "the memoised and per-start walks agree on a non-trivial graph"
        );
    }

    #[test]
    fn the_memoised_walk_matches_the_per_start_walk_for_generated_unique_id_graphs() {
        use proptest::prelude::{Just, prop_assert_eq, prop_oneof};
        use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

        let base_strategy = prop_oneof![-100i32..=100, Just(i32::MIN), Just(i32::MAX)];

        // Unique ids `n0..`; each parent selector is absent, a generated
        // index (taken modulo the generated count), or 12, which names a
        // missing parent instead.
        let generated = proptest::collection::vec(
            (proptest::option::of(0..=12usize), base_strategy),
            0..=12usize,
        );

        let mut runner = TestRunner::new_with_rng(
            Config {
                cases: 128,
                failure_persistence: None,
                ..Config::default()
            },
            TestRng::deterministic_rng(RngAlgorithm::XorShift),
        );

        let result = runner.run(&generated, |parents_and_bases| {
            let count = parents_and_bases.len();
            let nodes: Vec<NodeRender> = parents_and_bases
                .iter()
                .enumerate()
                .map(|(index, &(parent, base))| {
                    let parent_id = match parent {
                        Some(12) => Some("missing".to_owned()),
                        Some(parent) if count > 0 => Some(format!("n{}", parent % count)),
                        None | Some(_) => None,
                    };

                    ordered_node(&format!("n{index}"), Some(base), parent_id.as_deref())
                })
                .collect();
            let placed = placed_of(nodes);
            let base: Vec<i32> = parents_and_bases.iter().map(|&(_, base)| base).collect();

            prop_assert_eq!(
                memoised_z_by_index(&placed, &base),
                walk_z_by_index(&placed, &base),
                "parents_and_bases: {:?}",
                parents_and_bases
            );

            Ok(())
        });

        assert!(
            result.is_ok(),
            "generated unique-id graphs must match: {result:?}"
        );
    }

    #[test]
    fn a_self_loop_two_disjoint_cycles_and_elevated_selection_paint_exact_z() {
        // Index order: self-loop; the a<->b cycle at the `i32::MAX`
        // saturation limit; the c->d->e cycle; a tail hanging off `c`; and
        // a selected root with its child. Selecting `e` and `sel` lifts
        // their bases by 1000 before any stacking.
        let placed = placed_of(vec![
            ordered_node("self", Some(-5), Some("self")),
            ordered_node("a", Some(i32::MAX), Some("b")),
            ordered_node("b", Some(-10), Some("a")),
            ordered_node("c", Some(3), Some("d")),
            ordered_node("d", Some(-100), Some("e")),
            ordered_node("e", Some(20), Some("c")),
            ordered_node("tail", Some(-50), Some("c")),
            ordered_node("sel", Some(0), None),
            ordered_node("sel_child", Some(0), Some("sel")),
        ]);
        let selected: BTreeSet<String> = ["e", "sel"].iter().map(|id| (*id).to_owned()).collect();
        let paint = PaintZ::new(
            &placed,
            ZIndexMode::Basic,
            true,
            &selected,
            &BTreeSet::new(),
        );
        let actual: Vec<i32> = (0..placed.payloads().len())
            .map(|index| paint.node_z_at(index))
            .collect();

        // e's lifted base (1020) dominates its cycle: c reads it two steps
        // ahead (1022), d one step (1021), and the tail one step past c
        // (1023). a and b both saturate at i32::MAX.
        assert_eq!(
            actual,
            vec![-5, i32::MAX, i32::MAX, 1022, 1021, 1020, 1023, 1000, 1001,],
            "self-loop, both cycles, the tail and the elevated selection"
        );
    }

    #[test]
    fn paint_z_resolves_duplicate_parents_last_wins_and_stops_at_the_id_cycle() {
        // `a` appears twice: first parented to `b`, last a root carrying the
        // high z. The former per-call walk resolved every parent id through
        // its last-wins map and stopped at a repeated *id*, so walking from
        // the first `a` reaches `b` and stops when `b`'s parent names `a`
        // again — never crediting the last `a`'s z from the first one's
        // walk. The precomputed walk keys its visited marks on the same
        // canonical (last) entry per id, so the values agree.
        let placed = placed_of(vec![
            ordered_node("a", None, Some("b")),
            ordered_node("b", Some(10), Some("a")),
            ordered_node("a", Some(100), None),
            ordered_node("d", None, None),
        ]);
        let selected = BTreeSet::new();
        let paint = PaintZ::new(
            &placed,
            ZIndexMode::Basic,
            true,
            &selected,
            &BTreeSet::new(),
        );

        assert_eq!(
            paint.node_z_at(0),
            11,
            "the first a stops at the repeated id"
        );
        assert_eq!(paint.node_z_at(1), 101, "b rides the last a it resolves to");
        assert_eq!(
            paint.node_z_at(2),
            100,
            "the last a is a root with its own z"
        );
        assert_eq!(paint.node_z_at(3), 0, "an unrelated root keeps its own z");

        // An edge endpoint also resolves last-wins: `a` reads as the root
        // last copy for edge contribution, so an a-to-d edge carries no
        // endpoint lift, while b-to-d rides b's stacked z.
        let edge = |id: &str, source: &str, target: &str| EdgeRender {
            id: id.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            ..EdgeRender::default()
        };

        assert_eq!(
            paint.edge_z(&edge("e1", "a", "d")),
            0,
            "the last a is unparented and unlifted, so it contributes nothing"
        );
        assert_eq!(
            paint.edge_z(&edge("e2", "b", "d")),
            101,
            "b is parented and rides its stacked z"
        );
    }

    // Manual harness, kept ignored: `PaintZ` is `pub(crate)`, so a separate
    // Criterion bench crate cannot reach it without widening public API.
    #[test]
    #[ignore = "manual deep-chain timing harness"]
    #[expect(
        clippy::print_stderr,
        reason = "the ignored timing harness prints its measurements when run manually"
    )]
    fn paintz_deep_chain_timing() {
        use std::hint::black_box;
        use std::time::Instant;

        for depth in [100usize, 1_000, 5_000, 10_000] {
            let nodes: Vec<NodeRender> = (0..=depth)
                .map(|index| {
                    let id = format!("c{index}");
                    ordered_node(
                        &id,
                        None,
                        (index > 0).then(|| format!("c{}", index - 1)).as_deref(),
                    )
                })
                .collect();
            let placed = placed_of(nodes);
            let iterations = match depth {
                100 => 20,
                1_000 => 5,
                5_000 => 2,
                _ => 1,
            };
            let empty = BTreeSet::new();
            let started = Instant::now();

            for _ in 0..iterations {
                let paint = PaintZ::new(&placed, ZIndexMode::Auto, true, &empty, &empty);
                black_box(paint.node_z_at(depth));
            }

            let elapsed = started.elapsed();
            eprintln!(
                "paintz_chain depth={depth} iterations={iterations} total={elapsed:?} per={:?}",
                elapsed / iterations,
            );
        }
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
        let placed = placed_of(vec![
            parent,
            child,
            nested,
            NodeRender::new("d", 400.0, 0.0, "D"),
        ]);

        assert!(
            placed.is_container("p") && placed.is_container("c"),
            "a node with a child is a container, even when it is a child itself"
        );
        assert!(
            !placed.is_container("d") && !placed.is_container("n"),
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
        let placed = placed_of(vec![parent, child, NodeRender::new("d", 400.0, 0.0, "D")]);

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

        // The layer split rides the shared visibility classification:
        // each edge belongs to exactly one band under it.
        let classified =
            super::super::derive_edge_visibility(&placed, &[child_edge, root_edge], None);
        let (child_entry, root_entry) = (classified.edges[0], classified.edges[1]);

        assert!(
            child_entry.in_layer(EdgeLayer::AboveNodes, ZIndexMode::Basic),
            "a child's edge paints above the nodes",
        );
        assert!(
            !child_entry.in_layer(EdgeLayer::BelowNodes, ZIndexMode::Basic),
            "a child's edge does not also paint below",
        );
        assert!(
            root_entry.in_layer(EdgeLayer::BelowNodes, ZIndexMode::Basic),
            "a root edge paints below the nodes",
        );
        assert!(
            !root_entry.in_layer(EdgeLayer::AboveNodes, ZIndexMode::Basic),
            "a root edge does not paint above",
        );

        // Manual mode paints every edge below, whatever it touches.
        for entry in [child_entry, root_entry] {
            assert!(
                entry.in_layer(EdgeLayer::BelowNodes, ZIndexMode::Manual),
                "manual mode paints below",
            );
            assert!(
                !entry.in_layer(EdgeLayer::AboveNodes, ZIndexMode::Manual),
                "manual mode has no above layer",
            );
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

        let placed = placed_of(vec![
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 200.0, 0.0, "B"),
        ]);
        let selected_nodes = BTreeSet::new();

        let z = |mode: ZIndexMode, edge: &EdgeRender| {
            PaintZ::new(
                &placed,
                mode,
                true,
                &selected_nodes,
                &BTreeSet::from(["e1".to_owned()]),
            )
            .edge_z(edge)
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
        let placed = placed_of(vec![parent, child, NodeRender::new("d", 400.0, 0.0, "D")]);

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
        let paint = PaintZ::new(
            &placed,
            ZIndexMode::Basic,
            true,
            &selected,
            &BTreeSet::new(),
        );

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
        let placed = placed_of(vec![parent, child, NodeRender::new("d", 400.0, 0.0, "D")]);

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

        let classified =
            super::super::derive_edge_visibility(&placed, &[child_edge, root_edge], None);

        assert!(classified.edges[0].in_subflow, "a child's edge");
        assert!(
            !classified.edges[1].in_subflow,
            "an edge between roots stays under the nodes"
        );
    }

    #[test]
    fn parented_lookup_matches_the_scan_semantics_for_duplicate_ids() {
        // `x` appears twice: once as a root, once parented. The old scan
        // answered true for `x` because any parented match counts, and the
        // snapshot index keeps that: `x` reads parented because one of its
        // copies is parented.
        let nodes = vec![
            ordered_node("p", None, None),
            ordered_node("c", None, Some("p")),
            ordered_node("d", None, None),
            ordered_node("x", None, None),
            ordered_node("x", None, Some("p")),
            ordered_node("y", None, None),
            ordered_node("y", None, None),
        ];
        let placed = placed_of(nodes.clone());

        assert!(
            placed.is_parented("c") && placed.is_parented("x"),
            "only ids with a parented copy are parented"
        );
        assert!(
            !placed.is_parented("p")
                && !placed.is_parented("d")
                && !placed.is_parented("y")
                && !placed.is_parented("missing"),
            "root-only and unknown ids are not parented"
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

        // The classification's subflow flag is the set check under test.
        let classified = super::super::derive_edge_visibility(&placed, &edges, None);

        for (edge, entry) in edges.iter().zip(classified.edges.iter()) {
            assert_eq!(
                entry.in_subflow,
                scanned(edge),
                "the set check agrees with the scan for edge {} ({} -> {})",
                edge.id,
                edge.source,
                edge.target
            );
        }

        // An empty graph parents nothing.
        let empty =
            super::super::derive_edge_visibility(&PlacedNodes::default(), &edges[..1], None);
        assert!(!empty.edges[0].in_subflow);

        // Both endpoints parented still paints above, through the `||`.
        let both = EdgeRender {
            id: "e6".to_owned(),
            source: "c".to_owned(),
            target: "x".to_owned(),
            ..EdgeRender::default()
        };
        let both_classified = super::super::derive_edge_visibility(&placed, &[both], None);
        assert!(both_classified.edges[0].in_subflow);
    }
}
