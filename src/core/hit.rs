//! NshFlowHandle registration, hit-testing, and declarative connection rules.
//!
//! Pure geometry and rule evaluation: no NSH types and no controller. The
//! view measures handles into [`RegisteredHandle`](crate::core::hit::RegisteredHandle)
//! values in flow coordinates, then resolves a pointer point with
//! [`get_closest_handle`](crate::core::hit::get_closest_handle) and accepts or rejects
//! the pairing with [`connection_valid`](crate::core::hit::connection_valid).

use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};

use super::edges::FlowPosition;
use super::viewport::{Point, Rect};

/// Which end of an edge a handle serves.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HandleKind {
    /// The handle an edge leaves.
    Source,

    /// The handle an edge reaches.
    Target,
}

/// How a connection may pair handles.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionMode {
    /// Only opposite kinds pair: a source with a target, either way round.
    Strict,

    /// Any two different handles pair, including source to source.
    Loose,
}

/// One measured handle, in flow coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct RegisteredHandle {
    /// The node the handle belongs to.
    pub node_id: String,

    /// The handle's id within its node and kind; absent for the fallback
    /// handles.
    pub id: Option<String>,

    /// Which end of an edge the handle serves.
    pub kind: HandleKind,

    /// The node side the handle sits on.
    pub position: FlowPosition,

    /// The handle's box in flow coordinates.
    pub rect: Rect,
}

impl RegisteredHandle {
    /// The connection point of the handle: the perimeter point of its box
    /// on its own side.
    #[must_use]
    pub fn anchor(&self) -> Point {
        handle_anchor(self)
    }
}

/// The connection point of a handle: the perimeter point of its box on
/// the handle's side (top-center, right-middle, bottom-center, or
/// left-middle), so an edge ends at the outer edge of the handle dot.
#[must_use]
pub fn handle_anchor(handle: &RegisteredHandle) -> Point {
    let rect = handle.rect;

    match handle.position {
        FlowPosition::Top => Point {
            x: rect.x + rect.width * 0.5,
            y: rect.y,
        },
        FlowPosition::Right => Point {
            x: rect.x + rect.width,
            y: rect.y + rect.height * 0.5,
        },
        FlowPosition::Bottom => Point {
            x: rect.x + rect.width * 0.5,
            y: rect.y + rect.height,
        },
        FlowPosition::Left => Point {
            x: rect.x,
            y: rect.y + rect.height * 0.5,
        },
    }
}

/// Whether two registrations name the same handle.
#[must_use]
pub(crate) fn same_handle(a: &RegisteredHandle, b: &RegisteredHandle) -> bool {
    a.node_id == b.node_id
        && a.kind == b.kind
        && normalized_handle(a.id.as_deref()) == normalized_handle(b.id.as_deref())
}

/// An absent or empty handle id is the same value, as the reference treats
/// them.
#[must_use]
pub(crate) fn normalized_handle(handle: Option<&str>) -> Option<&str> {
    handle.filter(|value| !value.is_empty())
}

/// The nearest handle within `radius` of `point`, excluding `from`.
///
/// The search keeps registration order. An exact tie at the nearest distance
/// prefers a handle of the opposite kind; otherwise the first handle found
/// wins. Handles farther than `radius` are ignored.
#[must_use]
pub fn get_closest_handle<'a>(
    point: Point,
    radius: f64,
    handles: &'a [RegisteredHandle],
    from: &RegisteredHandle,
) -> Option<&'a RegisteredHandle> {
    closest_handle_in(point, radius, handles.iter(), from)
}

/// [`get_closest_handle`] over any borrowed iterator, so a registry can search
/// its entries in place instead of copying every handle into a slice first.
///
/// The tie-break rule is the same one [`get_closest_handle`] documents.
#[must_use]
#[expect(
    clippy::float_cmp,
    reason = "an exact tie is the reference's rule; a margin would merge distinct distances"
)]
pub(crate) fn closest_handle_in<'a>(
    point: Point,
    radius: f64,
    handles: impl IntoIterator<Item = &'a RegisteredHandle>,
    from: &RegisteredHandle,
) -> Option<&'a RegisteredHandle> {
    let mut best = f64::INFINITY;
    let mut nearest: Vec<&RegisteredHandle> = Vec::new();

    for handle in handles {
        if same_handle(handle, from) {
            continue;
        }

        let distance = handle_anchor(handle).distance_squared(point);
        if !within_radius(distance, radius) {
            continue;
        }

        if distance < best {
            best = distance;
            nearest.clear();
            nearest.push(handle);
        } else if distance == best {
            nearest.push(handle);
        }
    }

    if nearest.len() > 1
        && let Some(opposite) = nearest.iter().find(|handle| handle.kind != from.kind)
    {
        return Some(opposite);
    }

    nearest.first().copied()
}

/// Whether a squared distance lies within `radius`: the bound the handle
/// search and the connection snap's lock share.
pub(crate) fn within_radius(distance_squared: f64, radius: f64) -> bool {
    distance_squared <= radius * radius
}

/// Whether the kind rules allow `from` → `to`.
///
/// Strict mode requires different kinds, so a source pairs with a target in
/// either direction. Loose mode allows any two different handles.
#[must_use]
pub fn connection_allowed(
    from: &RegisteredHandle,
    to: &RegisteredHandle,
    mode: ConnectionMode,
) -> bool {
    match mode {
        ConnectionMode::Strict => from.kind != to.kind,
        ConnectionMode::Loose => !same_handle(from, to),
    }
}

/// Whether an edge `source` → `target` would close a cycle.
///
/// A cycle exists when `source` is reachable from `target` through outgoing
/// edges, or when both ends are the same node.
#[must_use]
pub fn creates_cycle(edges: &[(&str, &str)], source: &str, target: &str) -> bool {
    EdgeGraph::new(edges).creates_cycle(source, target)
}

/// Outgoing-edge adjacency for repeated cycle checks over one edge list.
///
/// A connection gesture validates many candidate targets against the same
/// edges, so the adjacency is built once and every check walks it in
/// O(V + E) instead of rescanning the edge slice per visited node.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EdgeGraph {
    outgoing: FxHashMap<String, Vec<String>>,
}

impl EdgeGraph {
    /// Indexes `edges` by source node.
    #[must_use]
    pub fn new(edges: &[(&str, &str)]) -> Self {
        let mut outgoing: FxHashMap<String, Vec<String>> =
            FxHashMap::with_capacity_and_hasher(edges.len(), FxBuildHasher);

        for (source, target) in edges {
            outgoing
                .entry((*source).to_owned())
                .or_default()
                .push((*target).to_owned());
        }

        Self { outgoing }
    }

    /// Whether an edge `source` → `target` would close a cycle.
    ///
    /// A cycle exists when `source` is reachable from `target` through
    /// outgoing edges, or when both ends are the same node.
    #[must_use]
    pub fn creates_cycle(&self, source: &str, target: &str) -> bool {
        if source == target {
            return true;
        }

        let mut stack = vec![target];
        let mut seen: FxHashSet<&str> = FxHashSet::default();

        while let Some(current) = stack.pop() {
            if current == source {
                return true;
            }

            if !seen.insert(current) {
                continue;
            }

            if let Some(next) = self.outgoing.get(current) {
                stack.extend(next.iter().map(String::as_str));
            }
        }

        false
    }
}

/// What a connection rule decides; the reference's validation callback
/// ported as data.
///
/// The view holds one rule for its whole canvas, and a handle may hold a
/// narrower one. Both must pass. Every field is optional beyond `mode`:
/// absent means no cap, no cycle ban, and no kind whitelist.
#[derive(Debug, Clone, PartialEq)]
pub struct ConnectionRule {
    /// How handles may pair.
    pub mode: ConnectionMode,

    /// The most existing connections one from-side handle may have before
    /// another is rejected. Applies per handle, not per node.
    pub max_connections: Option<usize>,

    /// Whether a connection that would close a cycle is allowed.
    pub allow_cycles: bool,

    /// Node kinds a connection's source may have, when restricted.
    pub source_kinds: Option<Vec<String>>,

    /// Node kinds a connection's target may have, when restricted.
    pub target_kinds: Option<Vec<String>>,
}

impl Default for ConnectionRule {
    fn default() -> Self {
        Self {
            mode: ConnectionMode::Strict,
            max_connections: None,
            allow_cycles: false,
            source_kinds: None,
            target_kinds: None,
        }
    }
}

/// Evaluates `rule`, and `handle_rule` when given, for a proposed connection.
///
/// `from` is the handle the gesture started at and `to` the one it dropped
/// on. `edges` are the existing edges as (source, target) node id pairs, and
/// `connections_per_handle` counts the existing edges that touch `from`.
///
/// A rule's `source_kinds` and `target_kinds` always describe the final edge
/// direction: when the gesture starts at a target handle, the direction
/// flips, so `source_kinds` matches the dropped handle's node.
#[must_use]
#[expect(
    clippy::too_many_arguments,
    reason = "the rule evaluation is a pure function over the whole connection, kept explicit for the view and tests"
)]
pub fn connection_valid(
    rule: &ConnectionRule,
    handle_rule: Option<&ConnectionRule>,
    from: &RegisteredHandle,
    to: &RegisteredHandle,
    from_kind: Option<&str>,
    to_kind: Option<&str>,
    edges: &[(&str, &str)],
    connections_per_handle: usize,
) -> bool {
    connection_valid_in(
        &EdgeGraph::new(edges),
        rule,
        handle_rule,
        from,
        to,
        from_kind,
        to_kind,
        connections_per_handle,
    )
}

/// Whether a connection may be made, judged against a prebuilt [`EdgeGraph`].
///
/// This is [`connection_valid`] for a gesture that validates many candidate
/// targets against one edge list: the graph is built once and each check only
/// walks it.
#[must_use]
#[expect(
    clippy::too_many_arguments,
    reason = "the rule evaluation is a pure function over the whole connection, kept explicit for the view and tests"
)]
pub fn connection_valid_in(
    graph: &EdgeGraph,
    rule: &ConnectionRule,
    handle_rule: Option<&ConnectionRule>,
    from: &RegisteredHandle,
    to: &RegisteredHandle,
    from_kind: Option<&str>,
    to_kind: Option<&str>,
    connections_per_handle: usize,
) -> bool {
    let endpoints = connection_endpoints(from, to);
    let node_kinds = if from.kind == HandleKind::Source {
        (from_kind, to_kind)
    } else {
        (to_kind, from_kind)
    };

    rule_allows(
        graph,
        rule,
        from,
        to,
        endpoints,
        node_kinds,
        connections_per_handle,
    ) && handle_rule.is_none_or(|handle_rule| {
        rule_allows(
            graph,
            handle_rule,
            from,
            to,
            endpoints,
            node_kinds,
            connections_per_handle,
        )
    })
}

/// The final edge endpoints for a proposed connection, as node ids.
fn connection_endpoints<'a>(
    from: &'a RegisteredHandle,
    to: &'a RegisteredHandle,
) -> (&'a str, &'a str) {
    if from.kind == HandleKind::Source {
        (&from.node_id, &to.node_id)
    } else {
        (&to.node_id, &from.node_id)
    }
}

/// Evaluates one rule; `from` is the gesture's start, `endpoints` the final
/// edge direction.
fn rule_allows(
    graph: &EdgeGraph,
    rule: &ConnectionRule,
    from: &RegisteredHandle,
    to: &RegisteredHandle,
    endpoints: (&str, &str),
    node_kinds: (Option<&str>, Option<&str>),
    connections_per_handle: usize,
) -> bool {
    if !connection_allowed(from, to, rule.mode) {
        return false;
    }

    if rule
        .max_connections
        .is_some_and(|max| connections_per_handle >= max)
    {
        return false;
    }

    if !rule.allow_cycles && graph.creates_cycle(endpoints.0, endpoints.1) {
        return false;
    }

    let (source_kind, target_kind) = node_kinds;

    if let Some(allowed) = &rule.source_kinds {
        let Some(kind) = source_kind else {
            return false;
        };

        if !allowed.iter().any(|allowed| allowed == kind) {
            return false;
        }
    }

    if let Some(allowed) = &rule.target_kinds {
        let Some(kind) = target_kind else {
            return false;
        };

        if !allowed.iter().any(|allowed| allowed == kind) {
            return false;
        }
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handle(node: &str, id: Option<&str>, kind: HandleKind, x: f64, y: f64) -> RegisteredHandle {
        RegisteredHandle {
            node_id: node.to_owned(),
            id: id.map(str::to_owned),
            kind,
            position: match kind {
                HandleKind::Source => FlowPosition::Right,
                HandleKind::Target => FlowPosition::Left,
            },
            rect: Rect {
                x: x - 3.0,
                y: y - 3.0,
                width: 6.0,
                height: 6.0,
            },
        }
    }

    fn source(node: &str, x: f64, y: f64) -> RegisteredHandle {
        handle(node, None, HandleKind::Source, x, y)
    }

    fn target(node: &str, x: f64, y: f64) -> RegisteredHandle {
        handle(node, None, HandleKind::Target, x, y)
    }

    #[test]
    fn anchor_is_the_perimeter_point_on_the_handles_side() {
        // `handle` centers a 6x6 box on (10, 20); each side's perimeter
        // point sits 3 points out from that center.
        let rect = Rect {
            x: 7.0,
            y: 17.0,
            width: 6.0,
            height: 6.0,
        };

        for (side, expected) in [
            (FlowPosition::Right, Point { x: 13.0, y: 20.0 }),
            (FlowPosition::Left, Point { x: 7.0, y: 20.0 }),
            (FlowPosition::Bottom, Point { x: 10.0, y: 23.0 }),
            (FlowPosition::Top, Point { x: 10.0, y: 17.0 }),
        ] {
            let handle = RegisteredHandle {
                node_id: "a".to_owned(),
                id: None,
                kind: HandleKind::Source,
                position: side,
                rect,
            };

            assert_eq!(
                handle_anchor(&handle),
                expected,
                "a {side:?} handle anchors on its own perimeter side",
            );
        }
    }

    #[test]
    fn closest_handle_respects_the_radius_boundary() {
        let from = source("a", 0.0, 0.0);
        let inside = target("b", 10.0, 0.0);
        let outside = target("c", 10.0, 20.0);
        let inside_list = [inside];
        let outside_list = [outside];

        let found = get_closest_handle(Point { x: 10.0, y: 0.0 }, 20.0, &inside_list, &from);
        assert!(
            found.is_some(),
            "a handle exactly on the radius boundary must be found",
        );

        // The target's perimeter anchor sits at (7, 0): 7 points from the
        // origin, outside a radius of 6.
        let missing = get_closest_handle(Point { x: 0.0, y: 0.0 }, 6.0, &inside_list, &from);
        assert!(
            missing.is_none(),
            "a handle farther than the radius must be ignored",
        );

        let far = get_closest_handle(Point { x: 0.0, y: 0.0 }, 10.0, &outside_list, &from);
        assert!(
            far.is_none(),
            "a handle outside the radius must not be picked",
        );
    }

    #[test]
    fn closest_handle_skips_the_from_handle() {
        let from = source("a", 0.0, 0.0);
        let other = target("b", 100.0, 0.0);

        let found = get_closest_handle(
            Point { x: 3.0, y: 3.0 },
            100.0,
            &[from.clone(), other],
            &from,
        )
        .cloned();

        assert_eq!(
            found.map(|handle| handle.node_id),
            Some("b".to_owned()),
            "the gesture's own handle must never be the drop target",
        );
    }

    #[test]
    fn closest_handle_returns_none_for_an_empty_list() {
        let from = source("a", 0.0, 0.0);

        assert!(
            get_closest_handle(Point { x: 0.0, y: 0.0 }, 100.0, &[], &from).is_none(),
            "an empty registry has no handle to pick",
        );
    }

    #[test]
    fn closest_handle_ties_prefer_the_opposite_kind() {
        let from = source("a", 0.0, 0.0);
        // Perimeter anchors: the source's right point is (10, 0) and the
        // target's left point is (0, 10), both 10 points from the origin.
        let same_kind = source("b", 7.0, 0.0);
        let opposite = target("c", 3.0, 10.0);

        let found = get_closest_handle(
            Point { x: 0.0, y: 0.0 },
            100.0,
            &[same_kind, opposite],
            &from,
        )
        .cloned();

        assert_eq!(
            found.map(|handle| handle.node_id),
            Some("c".to_owned()),
            "an exact tie must prefer the opposite kind over registration order",
        );
    }

    #[test]
    fn closest_handle_ties_fall_back_to_the_first_found() {
        let from = source("a", 0.0, 0.0);
        // Both right-side perimeter anchors are 10 points from the origin:
        // (10, 0) for the first and (0, 10) for the second.
        let first = source("b", 7.0, 0.0);
        let second = source("c", -3.0, 10.0);

        let found =
            get_closest_handle(Point { x: 0.0, y: 0.0 }, 100.0, &[first, second], &from).cloned();

        assert_eq!(
            found.map(|handle| handle.node_id),
            Some("b".to_owned()),
            "equal same-kind distances must keep registration order",
        );
    }

    #[test]
    fn connection_mode_truth_table() {
        let source_handle = source("a", 0.0, 0.0);
        let other_source = source("b", 10.0, 0.0);
        let target_handle = target("c", 20.0, 0.0);

        assert!(
            connection_allowed(&source_handle, &target_handle, ConnectionMode::Strict),
            "strict must allow source → target",
        );
        assert!(
            connection_allowed(&target_handle, &source_handle, ConnectionMode::Strict),
            "strict must allow target → source",
        );
        assert!(
            !connection_allowed(&source_handle, &other_source, ConnectionMode::Strict),
            "strict must reject source → source",
        );
        assert!(
            connection_allowed(&source_handle, &other_source, ConnectionMode::Loose),
            "loose must allow different source handles",
        );
        assert!(
            !connection_allowed(
                &source_handle,
                &source_handle.clone(),
                ConnectionMode::Loose
            ),
            "loose must still reject the same handle",
        );
        assert!(
            !connection_allowed(
                &target_handle,
                &target_handle.clone(),
                ConnectionMode::Strict
            ),
            "strict must reject the same handle even to itself",
        );
    }

    #[test]
    fn cycle_check_covers_chain_diamond_back_edge_and_self_edge() {
        let chain = [("a", "b"), ("b", "c")];
        assert!(
            !creates_cycle(&chain, "a", "b"),
            "an edge already in the chain does not create a cycle",
        );
        assert!(
            creates_cycle(&chain, "c", "a"),
            "a back edge closes the chain into a cycle",
        );

        let diamond = [("a", "b"), ("a", "c"), ("b", "d"), ("c", "d")];
        assert!(
            !creates_cycle(&diamond, "a", "d"),
            "a diamond's two paths to the same node are not a cycle",
        );
        assert!(
            creates_cycle(&diamond, "d", "a"),
            "closing a diamond's far end does create a cycle",
        );

        assert!(creates_cycle(&chain, "a", "a"), "a self edge is a cycle");
    }

    #[test]
    fn the_edge_graph_matches_the_edge_slice_cycle_check() {
        let edges = [
            ("a", "b"),
            ("b", "c"),
            ("c", "a"),
            ("d", "a"),
            ("d", "d"),
            ("e", "f"),
        ];
        let graph = EdgeGraph::new(&edges);

        for (source, target, expected) in [
            ("a", "b", true),
            ("c", "a", true),
            ("a", "d", true),
            ("d", "a", false),
            ("f", "e", true),
            ("e", "e", true),
        ] {
            assert_eq!(
                graph.creates_cycle(source, target),
                expected,
                "the graph must judge {source} -> {target}",
            );
            assert_eq!(
                creates_cycle(&edges, source, target),
                expected,
                "the slice must judge {source} -> {target} the same way",
            );
        }
    }

    fn rule(mode: ConnectionMode) -> ConnectionRule {
        ConnectionRule {
            mode,
            ..ConnectionRule::default()
        }
    }

    #[test]
    fn valid_rules_cover_mode_cap_cycle_and_kinds() {
        let source = source("a", 0.0, 0.0);
        let target = target("b", 20.0, 0.0);

        assert!(
            connection_valid(
                &rule(ConnectionMode::Strict),
                None,
                &source,
                &target,
                Some("input"),
                Some("default"),
                &[],
                0,
            ),
            "the default rule allows a free source → target",
        );

        assert!(
            connection_valid(
                &rule(ConnectionMode::Strict),
                None,
                &target,
                &source,
                Some("default"),
                Some("input"),
                &[],
                0,
            ),
            "a target → source gesture is a valid strict connection",
        );

        assert!(
            !connection_valid(
                &rule(ConnectionMode::Loose),
                None,
                &target,
                &target.clone(),
                Some("default"),
                Some("default"),
                &[],
                0,
            ),
            "even loose mode rejects the same handle",
        );
    }

    #[test]
    fn max_connections_caps_the_from_handle() {
        let source = source("a", 0.0, 0.0);
        let target = target("b", 20.0, 0.0);
        let capped = ConnectionRule {
            max_connections: Some(2),
            ..ConnectionRule::default()
        };

        assert!(
            connection_valid(&capped, None, &source, &target, None, None, &[], 1),
            "one existing connection is below a cap of two",
        );
        assert!(
            !connection_valid(&capped, None, &source, &target, None, None, &[], 2),
            "a from handle at its cap rejects another connection",
        );
    }

    #[test]
    fn cycles_are_blocked_unless_allowed() {
        let source = source("a", 0.0, 0.0);
        let target = target("b", 20.0, 0.0);
        let edges = [("b", "a")];

        assert!(
            !connection_valid(
                &ConnectionRule::default(),
                None,
                &source,
                &target,
                None,
                None,
                &edges,
                0,
            ),
            "the default rule rejects a closing edge",
        );

        let allowing = ConnectionRule {
            allow_cycles: true,
            ..ConnectionRule::default()
        };
        assert!(
            connection_valid(&allowing, None, &source, &target, None, None, &edges, 0),
            "allow_cycles lets a closing edge through",
        );
    }

    #[test]
    fn kind_whitelists_follow_the_final_direction() {
        let source = source("a", 0.0, 0.0);
        let target = target("b", 20.0, 0.0);
        let kinds = ConnectionRule {
            source_kinds: Some(vec!["input".to_owned()]),
            target_kinds: Some(vec!["output".to_owned()]),
            ..ConnectionRule::default()
        };

        assert!(
            connection_valid(
                &kinds,
                None,
                &source,
                &target,
                Some("input"),
                Some("output"),
                &[],
                0,
            ),
            "matching node kinds pass the whitelists",
        );
        assert!(
            !connection_valid(
                &kinds,
                None,
                &source,
                &target,
                Some("other"),
                Some("output"),
                &[],
                0,
            ),
            "a source node outside its whitelist is rejected",
        );

        assert!(
            connection_valid(
                &kinds,
                None,
                &target,
                &source,
                Some("output"),
                Some("input"),
                &[],
                0,
            ),
            "a gesture from a target flips the direction, so the whitelists still match",
        );
    }

    #[test]
    fn the_handle_rule_must_also_pass() {
        let source = source("a", 0.0, 0.0);
        let target = target("b", 20.0, 0.0);
        let narrowed = ConnectionRule {
            max_connections: Some(1),
            ..ConnectionRule::default()
        };

        assert!(
            !connection_valid(
                &ConnectionRule::default(),
                Some(&narrowed),
                &source,
                &target,
                None,
                None,
                &[],
                1,
            ),
            "the per-handle rule narrows the view rule",
        );
    }
}
