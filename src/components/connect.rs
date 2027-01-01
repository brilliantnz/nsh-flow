//! Connection machinery shared by `NshFlowView` and `NshFlowHandle`.
//!
//! The view publishes one [`ConnectionContext`] to its whole subtree. A
//! handle registers its measured box here, starts and ends gestures here, and
//! reads the in-progress state for its visual bindings. Drop resolution is a
//! single pure evaluation at release, never a per-move callback.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use nsh_core::element::LinkedSignal;
use nsh_core::prelude::*;

use crate::bridge::{
    ConnectEndEvent, ConnectStartEvent, Connection, ConnectionRule, EdgeRender, HandleType,
    NodeRender, ReconnectEndEvent, ReconnectEvent, ReconnectStartEvent,
};
use crate::components::flow_view::NshFlowViewEvent;
use crate::components::flow_view::placement::PlacedNodes;
use crate::core::edges::FlowPosition;
use crate::core::hit::{
    ConnectionMode, ConnectionRule as CoreConnectionRule, EdgeGraph, HandleKind, RegisteredHandle,
    connection_valid_in, handle_anchor, normalized_handle, same_handle, within_radius,
};
use crate::core::viewport::{Point, Rect, Viewport, usable_zoom};

mod keys;

pub(crate) use keys::*;

/// The reference implementation's default connection radius in points.
pub(crate) const DEFAULT_CONNECTION_RADIUS: f64 = 20.0;

/// The reference implementation's default reconnect radius in points.
pub(crate) const DEFAULT_RECONNECT_RADIUS: f64 = 10.0;

/// One measured handle plus the rules its component carries.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RegisteredEntry {
    /// The measured box and identity.
    pub handle: RegisteredHandle,

    /// The node bounds the handle was measured against, captured at
    /// insert. A tombstoned entry recomputes its rect from the node's
    /// current bounds and the along-side offset measured against these,
    /// so a culled node's edges keep anchoring where its handles were.
    pub node_bounds: Rect,

    /// The handle's narrowing rule, `ANDed` with the view's rule.
    pub rule: Option<CoreConnectionRule>,

    /// Whether the handle participates in connections at all.
    pub connectable: bool,

    /// Whether a gesture may start here.
    pub connectable_start: bool,

    /// Whether a gesture may drop here.
    pub connectable_end: bool,
}

/// Dead registration-order keys kept past the live handles: remounts and
/// connectable toggles re-register within moments and keep their stable
/// place, while keys shed past this bound (oldest first) simply take the
/// back slot if they ever return. Live keys are always kept.
const MAX_TOMBSTONES: usize = 1024;

/// The view's handle registry, keyed by node, kind, and handle id.
#[derive(Clone, Default)]
pub(crate) struct HandleRegistry {
    handles: Rc<RefCell<BTreeMap<String, RegisteredEntry>>>,

    /// Entries retired on unmount, kept so a culled node's edges anchor
    /// at its measured handles (recomputed on its current bounds) instead
    /// of jumping to a side-midpoint fallback. Bounded by the same
    /// [`MAX_TOMBSTONES`] shed discipline as the order keys; a live
    /// re-insert clears its dead entry, and a plain `remove` (the
    /// connectable-off path) never creates one.
    dead: Rc<RefCell<BTreeMap<String, RegisteredEntry>>>,

    /// Every key ever registered, in first-registration order, so an
    /// id-less lookup can take the first registered handle the way the
    /// reference takes the first handle in a node's bounds. The map alone
    /// is key-ordered, not registration-ordered. Removal keeps the key
    /// here as a tombstone: a handle that unmounts and re-registers (a
    /// connectable toggle, a remount) returns to its original place
    /// instead of silently moving behind handles registered after it, so
    /// a falsy-id edge keeps anchoring on the same handle across remounts.
    order: Rc<RefCell<Vec<String>>>,

    /// Registration slot of every key in `order`, by key: O(1)
    /// membership plus the first-registered comparison, without
    /// scanning `order`. A key's slot is its index in `order`, rebuilt
    /// from the surviving order when dead keys are shed. Like `order`,
    /// a key's slot survives plain removal and retirement (tombstones),
    /// so re-registering resumes its first-registered place.
    ///
    /// Invariant: `seqs[k]` is exactly `k`'s index in `order`, for
    /// every key in either store. Both maps are kept (rather than
    /// deriving slots by scanning `order`) because first-registered
    /// comparisons run on the per-endpoint resolve path, where a
    /// position scan would cost O(order) per candidate instead of O(1).
    seqs: Rc<RefCell<HashMap<String, usize>>>,

    /// Bumped when a handle box changes, so a canvas paint that reads the
    /// registry re-runs after the handles measure.
    version: Option<Signal<u64>>,
}

impl std::fmt::Debug for HandleRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HandleRegistry")
            .field("handles", &self.handles.borrow().len())
            .finish_non_exhaustive()
    }
}

impl HandleRegistry {
    /// A registry whose insertions wake `version` readers.
    pub(crate) fn with_version(version: Signal<u64>) -> Self {
        Self {
            handles: Rc::new(RefCell::new(BTreeMap::new())),
            dead: Rc::new(RefCell::new(BTreeMap::new())),
            order: Rc::new(RefCell::new(Vec::new())),
            seqs: Rc::new(RefCell::new(HashMap::new())),
            version: Some(version),
        }
    }

    /// The signal bumped when a handle box changes, when the view has one.
    pub(crate) fn version(&self) -> Option<Signal<u64>> {
        self.version
    }

    /// Registers or replaces one handle, waking the version when it changed.
    ///
    /// A first-ever registration appends the key to the registration
    /// order; a replacement keeps its place, and a re-registration after a
    /// removal returns to its tombstoned place, so the first-registered
    /// handle stays first across remounts.
    pub(crate) fn insert(&self, key: String, entry: RegisteredEntry) {
        // Live wins over dead: a re-registered handle supersedes the
        // tombstone retired for it, bounds and all.
        self.dead.borrow_mut().remove(&key);

        let first_ever = {
            let mut handles = self.handles.borrow_mut();

            if handles.get(&key) == Some(&entry) {
                return;
            }

            handles.insert(key.clone(), entry);
            key
        };

        // A first-ever registration takes the slot it is about to occupy
        // at the end of `order`; a tombstoned key already holds its
        // slot, so a re-registration resumes its first-registered place
        // instead of taking a new one at the back.
        let first_ever_registered = {
            let mut seqs = self.seqs.borrow_mut();

            if seqs.contains_key(&first_ever) {
                false
            } else {
                seqs.insert(first_ever.clone(), self.order.borrow().len());

                true
            }
        };

        if first_ever_registered {
            self.order.borrow_mut().push(first_ever);
            self.shed_dead_keys();
        }

        if let Some(version) = self.version {
            version.update(|value| *value += 1);
        }
    }

    /// Sheds the oldest dead registration keys once the order grows past
    /// [`MAX_TOMBSTONES`], so long-lived canvases with node churn do not
    /// retain every key ever registered. Live keys always survive.
    /// Retired entries shed with their keys, and the dead store itself is
    /// bounded the same way, oldest first.
    fn shed_dead_keys(&self) {
        let survivors = {
            let mut order = self.order.borrow_mut();

            if order.len() <= MAX_TOMBSTONES {
                return;
            }

            let handles = self.handles.borrow();
            let mut excess = order.len() - MAX_TOMBSTONES;

            order.retain(|key| {
                if handles.contains_key(key) {
                    return true;
                }

                if excess > 0 {
                    excess -= 1;
                    return false;
                }

                true
            });

            order.clone()
        };

        // Slots are the surviving order's indexes, so the shed keeps
        // every survivor's relative first-registered place, and a key
        // that returns after being shed takes a fresh slot at the back.
        *self.seqs.borrow_mut() = survivors
            .iter()
            .enumerate()
            .map(|(slot, key)| (key.clone(), slot))
            .collect();

        let survivor_set: HashSet<&str> = survivors.iter().map(String::as_str).collect();
        let mut dead = self.dead.borrow_mut();

        dead.retain(|key, _| survivor_set.contains(key.as_str()));

        // Dead keys are a subset of order keys, so the retain bounds this store; the cap guards the bound if that invariant changes.
        debug_assert!(
            dead.len() <= MAX_TOMBSTONES,
            "the retained dead store must already satisfy the tombstone bound"
        );

        if dead.len() > MAX_TOMBSTONES {
            let mut excess = dead.len() - MAX_TOMBSTONES;

            for key in &survivors {
                if excess == 0 {
                    break;
                }

                if dead.remove(key).is_some() {
                    excess -= 1;
                }
            }
        }
    }

    /// Removes one handle outright, waking the version when one was
    /// present. No tombstone entry is kept: this is the path for a handle
    /// whose node stops being connectable, where the node's edges keep
    /// today's handle-less fallback. The key stays in the registration
    /// order as a tombstone (see the `order` field), so a later
    /// re-registration resumes its place.
    pub(crate) fn remove(&self, key: &str) {
        self.dead.borrow_mut().remove(key);
        let removed = self.handles.borrow_mut().remove(key).is_some();

        if removed && let Some(version) = self.version {
            version.update(|value| *value += 1);
        }
    }

    /// Retires one handle on unmount, waking the version when one was
    /// present.
    ///
    /// Unlike [`HandleRegistry::remove`], the entry moves into the dead
    /// store: a node culled by `only_render_visible_elements` unmounts
    /// its handles, and its edges keep anchoring at the measured handle
    /// positions (recomputed on the node's current bounds) instead of
    /// jumping to a side midpoint. The registration-order key already
    /// stays as a tombstone either way.
    pub(crate) fn retire(&self, key: &str) {
        let retired = self.handles.borrow_mut().remove(key);

        if let Some(entry) = retired {
            self.dead.borrow_mut().insert(key.to_owned(), entry);

            if let Some(version) = self.version {
                version.update(|value| *value += 1);
            }
        }
    }

    /// Every registered handle in first-registration order.
    pub(crate) fn handles(&self) -> Vec<RegisteredHandle> {
        let order = self.order.borrow();
        let handles = self.handles.borrow();

        order
            .iter()
            .filter_map(|key| handles.get(key))
            .map(|entry| entry.handle.clone())
            .collect()
    }

    /// Whether `point` lies within the touch slop of any accepted handle.
    pub(crate) fn any_in_slop(
        &self,
        point: Point,
        mut accept: impl FnMut(&RegisteredEntry) -> bool,
    ) -> bool {
        let handles = self.handles.borrow();

        handles.values().any(|entry| {
            if !accept(entry) {
                return false;
            }

            let rect = entry.handle.rect;

            point.x >= rect.x - HANDLE_CONNECTION_SLOP
                && point.x <= rect.x + rect.width + HANDLE_CONNECTION_SLOP
                && point.y >= rect.y - HANDLE_CONNECTION_SLOP
                && point.y <= rect.y + rect.height + HANDLE_CONNECTION_SLOP
        })
    }

    /// The entry nearest `point` within `radius`, excluding `from`.
    ///
    /// Searches the registered entries in first-registration order — the
    /// same order `first_handle` anchors a falsy id on — so an equidistant
    /// tie drops onto the handle paint picks. Entries are searched in
    /// place and only the winner is copied, so a pointer move during a
    /// connection does not clone the whole registry.
    fn closest_entry(
        &self,
        point: Point,
        radius: f64,
        from: &RegisteredHandle,
    ) -> Option<RegisteredEntry> {
        let order = self.order.borrow();
        let handles = self.handles.borrow();
        let closest = crate::core::hit::closest_handle_in(
            point,
            radius,
            order
                .iter()
                .filter_map(|key| handles.get(key))
                .map(|entry| &entry.handle),
            from,
        )?;

        let key = handle_key(&closest.node_id, closest.kind, closest.id.as_deref());

        handles.get(&key).cloned()
    }

    /// The entry for one handle, when registered.
    fn find(&self, node: &str, kind: HandleKind, id: Option<&str>) -> Option<RegisteredEntry> {
        self.handles
            .borrow()
            .get(&handle_key(node, kind, id))
            .cloned()
    }

    /// The retired entry for one handle, when unmounted and not shed.
    fn dead_entry(
        &self,
        node: &str,
        kind: HandleKind,
        id: Option<&str>,
    ) -> Option<RegisteredEntry> {
        self.dead.borrow().get(&handle_key(node, kind, id)).cloned()
    }

    /// The entries under `prefix` in key order. Registry keys are
    /// `"{node}\u{1f}{kind}\u{1f}{id}"`, so one node's (one kind's)
    /// entries are a single contiguous `BTreeMap` range: seeking to the
    /// prefix and stopping at the first key outside it touches only
    /// that node's entries, never the whole registry.
    fn prefixed<'a>(
        store: &'a BTreeMap<String, RegisteredEntry>,
        prefix: &'a str,
    ) -> impl Iterator<Item = (&'a String, &'a RegisteredEntry)> + 'a {
        store
            .range(prefix.to_owned()..)
            .take_while(move |(key, _)| key.starts_with(prefix))
    }

    /// The earliest-registered entry among `candidates`, by
    /// registration slot. A candidate with no slot — impossible for
    /// entries this registry inserted, whose keys always hold one
    /// until shed — sorts last rather than winning by accident.
    fn earliest<'a>(
        candidates: impl Iterator<Item = (&'a String, &'a RegisteredEntry)>,
        seqs: &HashMap<String, usize>,
    ) -> Option<&'a RegisteredEntry> {
        candidates
            .min_by_key(|(key, _)| seqs.get(key.as_str()).copied().unwrap_or(usize::MAX))
            .map(|(_, entry)| entry)
    }

    /// The first retired entry for `node` and `kind`, in registration
    /// order, when one exists.
    fn first_dead_entry(&self, node: &str, kind: HandleKind) -> Option<RegisteredEntry> {
        let prefix = format!("{node}\u{1f}{}\u{1f}", kind_tag(kind));
        let dead = self.dead.borrow();
        let seqs = self.seqs.borrow();

        Self::earliest(Self::prefixed(&dead, &prefix), &seqs).cloned()
    }

    /// The registered handle for `node`, `kind` and `id`, when it exists.
    pub(crate) fn handle(
        &self,
        node: &str,
        kind: HandleKind,
        id: Option<&str>,
    ) -> Option<RegisteredHandle> {
        self.find(node, kind, id).map(|entry| entry.handle)
    }

    /// Whether any handle is registered on `node`, under either kind and any
    /// id.
    ///
    /// The node's keys share the `"{node}\u{1f}"` prefix, so this seeks
    /// to that range's start instead of scanning every registered
    /// handle — the scan ran per edge end on every canvas repaint,
    /// including each repaint a mounting handle's version bump caused.
    pub(crate) fn has_any_handle(&self, node: &str) -> bool {
        let prefix = format!("{node}\u{1f}");

        self.handles
            .borrow()
            .range(prefix.clone()..)
            .next()
            .is_some_and(|(key, _)| key.starts_with(&prefix))
    }

    /// The first registered handle for `node` and `kind`, in registration
    /// order, when one exists.
    ///
    /// The candidates are the node's entries for `kind` (a key-prefix
    /// range, usually one); registration order among them comes from
    /// their slots in `seqs`, not from key order, which is
    /// lexicographic by handle id.
    pub(crate) fn first_handle(&self, node: &str, kind: HandleKind) -> Option<RegisteredHandle> {
        let prefix = format!("{node}\u{1f}{}\u{1f}", kind_tag(kind));
        let handles = self.handles.borrow();
        let seqs = self.seqs.borrow();

        Self::earliest(Self::prefixed(&handles, &prefix), &seqs).map(|entry| entry.handle.clone())
    }
}

/// The registered handle one edge end anchors on, or `None` when it
/// anchors nowhere.
///
/// This is the one resolution paint, hit-testing and reconnect share. An
/// exact id looks the requested kind up first, then — for a target end in
/// loose mode only — the source kind. A falsy id (absent or empty) never
/// exact-matches: it takes the first registered eligible handle, targets
/// before sources for a loose target end. A missing id on a handled node
/// resolves nowhere; the caller decides the handle-less fallback.
pub(crate) fn resolve_endpoint_handle(
    registry: &HandleRegistry,
    node: &str,
    kind: HandleKind,
    id: Option<&str>,
    mode: ConnectionMode,
) -> Option<RegisteredHandle> {
    if normalized_handle(id).is_none() {
        return match (kind, mode) {
            (HandleKind::Target, ConnectionMode::Loose) => registry
                .first_handle(node, HandleKind::Target)
                .or_else(|| registry.first_handle(node, HandleKind::Source)),
            _ => registry.first_handle(node, kind),
        };
    }

    registry.handle(node, kind, id).or_else(|| {
        if matches!((kind, mode), (HandleKind::Target, ConnectionMode::Loose)) {
            registry.handle(node, HandleKind::Source, id)
        } else {
            None
        }
    })
}

/// The dead handle one edge end anchors on, recomputed on the node's
/// current bounds, or `None` when no retired handle is eligible.
///
/// Eligibility mirrors [`resolve_endpoint_handle`] over the retired
/// entries: an exact id looks the requested kind up first, then — for a
/// target end in loose mode only — the source kind; a falsy id takes the
/// first retired eligible handle in registration order, targets before
/// sources for a loose target end. Callers gate this behind "no live
/// handle is registered on the node", so a handled node's live miss
/// (wrong kind, unknown id) still resolves nowhere.
pub(crate) fn resolve_dead_handle(
    registry: &HandleRegistry,
    node: &str,
    kind: HandleKind,
    id: Option<&str>,
    mode: ConnectionMode,
    current_bounds: Rect,
) -> Option<RegisteredHandle> {
    let entry = if normalized_handle(id).is_none() {
        match (kind, mode) {
            (HandleKind::Target, ConnectionMode::Loose) => registry
                .first_dead_entry(node, HandleKind::Target)
                .or_else(|| registry.first_dead_entry(node, HandleKind::Source)),
            _ => registry.first_dead_entry(node, kind),
        }
    } else {
        registry.dead_entry(node, kind, id).or_else(|| {
            if matches!((kind, mode), (HandleKind::Target, ConnectionMode::Loose)) {
                registry.dead_entry(node, HandleKind::Source, id)
            } else {
                None
            }
        })
    }?;

    Some(recomputed_dead_handle(&entry, current_bounds))
}

/// One retired entry's handle, re-anchored on `current_bounds`.
///
/// The handle rect was measured against the entry's stored node bounds:
/// its center's displacement from that side's midpoint, along the side,
/// is carried over, and the rect is rebuilt at the current bounds'
/// midpoint plus that offset, at the stored rect's size. Translation and
/// resizing of the node therefore move the anchor exactly as a live
/// handle's would, and at unchanged bounds the rect comes back identical.
fn recomputed_dead_handle(entry: &RegisteredEntry, current_bounds: Rect) -> RegisteredHandle {
    let handle = &entry.handle;
    let side = handle.position;
    let rect = handle.rect;
    let center = Point {
        x: rect.x + rect.width * 0.5,
        y: rect.y + rect.height * 0.5,
    };
    let midpoint = entry.node_bounds.side_midpoint(side);
    let offset = match side {
        FlowPosition::Left | FlowPosition::Right => center.y - midpoint.y,
        FlowPosition::Top | FlowPosition::Bottom => center.x - midpoint.x,
    };

    RegisteredHandle {
        rect: handle_rect(current_bounds, side, offset, rect.width),
        ..handle.clone()
    }
}

/// The synthetic handle for an end on a node with no registered handles:
/// the node's declared side for the end, else source-right / target-left,
/// at that side's midpoint.
pub(crate) fn synthetic_handle(
    node: &str,
    kind: HandleKind,
    id: Option<&str>,
    bounds: Rect,
    declared: Option<FlowPosition>,
) -> RegisteredHandle {
    let side = declared.unwrap_or(match kind {
        HandleKind::Source => FlowPosition::Right,
        HandleKind::Target => FlowPosition::Left,
    });

    // Zero-size at the midpoint, so `handle_anchor` (the perimeter
    // point) coincides with the painted fallback midpoint in
    // `edge_endpoint` instead of floating 3 points outside the border.
    let midpoint = bounds.side_midpoint(side);

    RegisteredHandle {
        node_id: node.to_owned(),
        id: id.map(str::to_owned),
        kind,
        position: side,
        rect: Rect {
            x: midpoint.x,
            y: midpoint.y,
            width: 0.0,
            height: 0.0,
        },
    }
}

/// The handle a reconnect drag starts from for one edge end, resolved
/// exactly as paint resolves the endpoint: an eligible live handle, else
/// a culled node's retired handle recomputed on its current bounds, else
/// a synthetic handle at the node's declared (else default) side midpoint
/// for a node with no live handles. A handled node with no
/// eligible handle resolves nowhere, as paint draws no edge there.
///
/// `bounds` and `declared` are lazy so the eligible case pays neither the
/// placement lookup nor the node-list scan for the declared side. The
/// returned handle's kind is the requested end's, so the fixed end keeps
/// the edge's direction when the resolved handle serves the other kind.
fn resolve_reconnect_endpoint(
    registry: &HandleRegistry,
    node: &str,
    kind: HandleKind,
    id: Option<&str>,
    mode: ConnectionMode,
    bounds: impl FnOnce() -> Option<Rect>,
    declared: impl FnOnce() -> Option<FlowPosition>,
) -> Option<RegisteredHandle> {
    if let Some(handle) = resolve_endpoint_handle(registry, node, kind, id, mode) {
        return Some(RegisteredHandle { kind, ..handle });
    }

    // Handles are registered on this node, but none is eligible for this
    // id, kind and mode: paint draws no edge here (`edge_endpoint`
    // returns `None`), so no reconnect dot either. Only a node with no
    // live handles reaches the retired-handle and synthetic fallbacks.
    if registry.has_any_handle(node) {
        return None;
    }

    let bounds = bounds()?;

    // No live handle resolves. A culled node's retired handle keeps
    // the dot (and a gesture's fixed end) anchored where paint puts
    // the endpoint.
    if let Some(dead) = resolve_dead_handle(registry, node, kind, id, mode, bounds) {
        return Some(RegisteredHandle { kind, ..dead });
    }

    Some(synthetic_handle(node, kind, id, bounds, declared()))
}

/// A handle a gesture started at.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ActiveConnection {
    /// The fixed end of the line.
    pub from: RegisteredHandle,

    /// The anchor (start) point reported on cancel.
    pub start: Point,

    /// The flow point the pointer went down at; the free end's base. Click
    /// gestures have no surface origin, so there `press` is the start anchor.
    pub press: Point,

    /// The edge being reconnected, when the gesture moves one end of it.
    pub reconnect: Option<EdgeRender>,

    /// Whether the gesture was armed with a press rather than a drag.
    pub click: bool,

    /// The graph and handle facts, fixed when the gesture began.
    validation: ConnectionValidation,
}

/// The gesture-fixed facts a connection validates against.
///
/// The graph does not change during one connection gesture, so the edge
/// adjacency, the node kinds and the start handle's connection count are
/// built once when the gesture begins and reused for every pointer move.
#[derive(Debug, Clone, PartialEq)]
struct ConnectionValidation {
    graph: EdgeGraph,
    kinds: HashMap<String, Option<String>>,
    connections: usize,
}

impl ConnectionValidation {
    fn new(
        nodes: &[NodeRender],
        edges: &[EdgeRender],
        from: &RegisteredHandle,
        reconnect: Option<&EdgeRender>,
    ) -> Self {
        let excluded = reconnect.map(|edge| edge.id.as_str());
        let pairs: Vec<(&str, &str)> = edges
            .iter()
            .filter(|edge| excluded != Some(edge.id.as_str()))
            .map(|edge| (edge.source.as_str(), edge.target.as_str()))
            .collect();
        let mut kinds: HashMap<String, Option<String>> = HashMap::with_capacity(nodes.len());

        for node in nodes {
            kinds
                .entry(node.id.clone())
                .or_insert_with(|| node.kind.clone());
        }

        Self {
            graph: EdgeGraph::new(&pairs),
            kinds,
            connections: connections_from(from, edges, excluded),
        }
    }

    /// A node's kind, when the node is known and declares one.
    fn kind_of(&self, node: &str) -> Option<&str> {
        self.kinds.get(node)?.as_deref()
    }
}

/// The view's connection context.
#[derive(Clone)]
pub(crate) struct ConnectionContext(Rc<ConnectionInner>);

/// What the context holds: the registry, the gesture's values, and the
/// state the layers read.
struct ConnectionInner {
    registry: HandleRegistry,
    conn_x: AnimatedValue,
    conn_y: AnimatedValue,
    state: Signal<Option<ActiveConnection>>,
    #[expect(
        clippy::rc_buffer,
        reason = "shared list needs Rc::make_mut for copy-on-write commits"
    )]
    nodes: Signal<Rc<Vec<NodeRender>>>,
    placed: Memo<PlacedNodes>,
    #[expect(
        clippy::rc_buffer,
        reason = "shared list needs Rc::make_mut for copy-on-write commits"
    )]
    edges: Signal<Rc<Vec<EdgeRender>>>,
    viewport: LinkedSignal<Viewport>,
    page_origin: Stored<Point>,

    /// The view's connection rule prop, read live at each validation so a
    /// runtime rule change reaches gestures as it reaches rendering.
    rule_prop: Prop<Option<ConnectionRule>>,
    radius: f64,
    /// The handle the snap locked onto for the rest of this gesture, kept
    /// while the pointer stays within `radius` of its anchor.
    latched: Stored<Option<RegisteredHandle>>,
    drag_threshold: f64,
    connect_on_click: bool,
    node_connectable: Rc<dyn Fn(&str) -> bool>,
    input_allowed: Rc<dyn Fn() -> bool>,
    emit: Rc<dyn Fn(NshFlowViewEvent)>,
    auto_pan_start: Rc<dyn Fn(Point, Point)>,
    auto_pan_end: Rc<dyn Fn() -> Point>,
}

impl std::fmt::Debug for ConnectionContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectionContext")
            .field("handles", &self.0.registry.handles().len())
            .field("connect_on_click", &self.0.connect_on_click)
            .finish()
    }
}

/// Everything the view hands its handles.
/// The live connection target a tick resolved: whether the pointer would
/// connect here, and the handle anchor it snaps to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LiveConnection {
    /// Whether a drop at the pointer would connect.
    pub valid: bool,

    /// The pointer that produced this result, in flow coordinates.
    pub pointer: Point,

    /// The target handle's flow anchor, when the pointer snaps to one.
    pub snap: Option<Point>,
}

impl LiveConnection {
    /// The line's free end: the locked target's anchor when snapped, else
    /// the pointer.
    pub(crate) fn end(&self) -> Point {
        self.snap.unwrap_or(self.pointer)
    }
}

pub(crate) struct ConnectionParts {
    pub registry: HandleRegistry,
    pub conn_x: AnimatedValue,
    pub conn_y: AnimatedValue,
    pub state: Signal<Option<ActiveConnection>>,
    #[expect(
        clippy::rc_buffer,
        reason = "shared list needs Rc::make_mut for copy-on-write commits"
    )]
    pub nodes: Signal<Rc<Vec<NodeRender>>>,
    pub placed: Memo<PlacedNodes>,
    #[expect(
        clippy::rc_buffer,
        reason = "shared list needs Rc::make_mut for copy-on-write commits"
    )]
    pub edges: Signal<Rc<Vec<EdgeRender>>>,
    pub viewport: LinkedSignal<Viewport>,
    pub page_origin: Stored<Point>,
    /// The view's connection-rule prop, read live at each validation.
    pub rule_prop: Prop<Option<ConnectionRule>>,
    pub radius: Option<f64>,
    pub drag_threshold: f64,
    pub connect_on_click: bool,
    pub node_connectable: Rc<dyn Fn(&str) -> bool>,
    pub input_allowed: Rc<dyn Fn() -> bool>,
    pub emit: Rc<dyn Fn(NshFlowViewEvent)>,

    /// Starts the gesture's tracking loop at a pointer origin and a flow
    /// start point.
    pub auto_pan_start: Rc<dyn Fn(Point, Point)>,

    /// Stops the loop, folding its offset into the viewport and returning
    /// that offset.
    pub auto_pan_end: Rc<dyn Fn() -> Point>,
}

impl ConnectionContext {
    /// Builds the context the view provides.
    pub(crate) fn new(parts: ConnectionParts) -> Self {
        Self(Rc::new(ConnectionInner {
            registry: parts.registry,
            conn_x: parts.conn_x,
            conn_y: parts.conn_y,
            state: parts.state,
            nodes: parts.nodes,
            placed: parts.placed,
            edges: parts.edges,
            viewport: parts.viewport,
            page_origin: parts.page_origin,
            rule_prop: parts.rule_prop,
            radius: parts.radius.unwrap_or(DEFAULT_CONNECTION_RADIUS),
            latched: stored(None),
            drag_threshold: parts.drag_threshold,
            connect_on_click: parts.connect_on_click,
            node_connectable: parts.node_connectable,
            input_allowed: parts.input_allowed,
            emit: parts.emit,
            auto_pan_start: parts.auto_pan_start,
            auto_pan_end: parts.auto_pan_end,
        }))
    }

    /// The shared handle registry.
    pub(crate) fn registry(&self) -> &HandleRegistry {
        &self.0.registry
    }

    /// How far a press moves before a connection drag starts, in points.
    pub(crate) fn drag_threshold(&self) -> f64 {
        self.0.drag_threshold
    }

    /// Whether the node's payload allows connections (global switch when the
    /// node has no override).
    pub(crate) fn node_connectable(&self, node: &str) -> bool {
        (self.0.node_connectable)(node)
    }

    /// Emits `event` after the current input batch, so the host delivers it
    /// as its own event.
    fn emit_later(&self, event: NshFlowViewEvent) {
        let emit = Rc::clone(&self.0.emit);
        Owner::detached().run(move || {
            set_timeout(Duration::ZERO, move || emit(event));
        });
    }

    /// The gesture's screen-space x value.
    pub(crate) fn conn_x(&self) -> AnimatedValue {
        self.0.conn_x
    }

    /// The gesture's screen-space y value.
    pub(crate) fn conn_y(&self) -> AnimatedValue {
        self.0.conn_y
    }

    /// The in-progress connection, for bindings.
    pub(crate) fn state(&self) -> Signal<Option<ActiveConnection>> {
        self.0.state
    }

    /// Whether the canvas currently accepts input.
    pub(crate) fn input_allowed(&self) -> bool {
        (self.0.input_allowed)()
    }

    /// The flow-space bounds of a node, when the view knows it.
    pub(crate) fn node_bounds(&self, node: &str) -> Option<Rect> {
        self.0.placed.get().box_of(node)
    }

    /// The flow-space bounds of a node, without tracking the node list.
    pub(crate) fn node_bounds_untracked(&self, node: &str) -> Option<Rect> {
        self.0.placed.get_untracked().box_of(node)
    }

    /// The current zoom.
    pub(crate) fn zoom(&self) -> f64 {
        self.0.viewport.get_untracked().zoom
    }

    /// Starts a connection from `from`.
    pub(crate) fn begin(
        &self,
        from: RegisteredHandle,
        start: Point,
        press: Point,
        reconnect: Option<&EdgeRender>,
        click: bool,
    ) {
        // The gate holds here too, not only in the callers' press handlers.
        if !self.input_allowed() {
            return;
        }

        if reconnect.is_none() && !self.node_connectable(&from.node_id) {
            return;
        }

        self.0.conn_x.set(0.0);
        self.0.conn_y.set(0.0);
        self.0.latched.replace(None);

        let nodes = self.0.nodes.get_untracked();
        let edges = self.0.edges.get_untracked();
        let validation = ConnectionValidation::new(&nodes, &edges, &from, reconnect);

        self.0.state.set(Some(ActiveConnection {
            from: from.clone(),
            start,
            press,
            reconnect: reconnect.cloned(),
            click,
            validation,
        }));

        // A click connection reports its own start; the drag pair only
        // brackets a press-drag-release, as the reference does.
        if reconnect.is_none() && !click {
            (self.0.emit)(NshFlowViewEvent::ConnectStart(ConnectStartEvent {
                node: from.node_id,
                handle: from.id,
                kind: HandleType::from(from.kind),
            }));
        }
    }

    /// Starts a pan connection at `from`, tracking the pointer live.
    ///
    /// `origin` is the gesture's surface point; the view maps it to the
    /// canvas before the band test.
    pub(crate) fn begin_pan(
        &self,
        from: RegisteredHandle,
        start: Point,
        origin: Point,
        reconnect: Option<&EdgeRender>,
    ) {
        let viewport = self.0.viewport.get_untracked();
        let page_origin = self.0.page_origin.with(|page| *page);
        let press = press_flow_point(origin, page_origin, viewport);

        self.begin(from, start, press, reconnect, false);

        if self.0.state.get_untracked().is_some() {
            (self.0.auto_pan_start)(origin, press);
        }
    }

    /// The live target a drop at `point` would resolve, for the gesture's
    /// line and feedback.
    pub(crate) fn live_connection_at(&self, point: Point) -> Option<LiveConnection> {
        let active = self.0.state.get_untracked()?;
        let entry = self.accepted_entry(&active, point);

        Some(match entry {
            None => LiveConnection {
                valid: false,
                pointer: point,
                snap: None,
            },
            Some(entry) => LiveConnection {
                valid: true,
                pointer: point,
                snap: Some(handle_anchor(&entry.handle)),
            },
        })
    }

    /// Announces the start of a reconnect gesture at `side`.
    pub(crate) fn emit_reconnect_start(&self, edge: &EdgeRender, side: HandleType) {
        (self.0.emit)(NshFlowViewEvent::ReconnectStart(ReconnectStartEvent {
            edge: edge.clone(),
            side,
        }));
    }

    /// Handles a press on a handle when `connect_on_click` is on.
    pub(crate) fn press(&self, entry: &RegisteredEntry) {
        if !self.input_allowed()
            || !self.0.connect_on_click
            || !self.node_connectable(&entry.handle.node_id)
            || !entry.connectable
            || !entry.connectable_start
        {
            return;
        }

        let anchor = crate::core::hit::handle_anchor(&entry.handle);

        if let Some(active) = self.0.state.get_untracked() {
            let same = same_handle(&active.from, &entry.handle);
            if same {
                self.cancel_at(anchor);
            } else {
                self.finish(anchor);
            }

            return;
        }

        let start = crate::core::hit::handle_anchor(&entry.handle);
        self.begin(entry.handle.clone(), start, start, None, true);

        self.emit_later(NshFlowViewEvent::ClickConnectStart(ConnectStartEvent {
            node: entry.handle.node_id.clone(),
            handle: entry.handle.id.clone(),
            kind: HandleType::from(entry.handle.kind),
        }));
    }

    /// Finishes a pan gesture at the pointer's flow point.
    pub(crate) fn finish_pan(&self, screen_x: f32, screen_y: f32) {
        let offset = (self.0.auto_pan_end)();

        let Some(active) = self.0.state.get_untracked() else {
            return;
        };

        self.finish(connection_end_point(
            active.press,
            (screen_x, screen_y),
            offset,
            self.zoom(),
        ));
    }

    /// Aborts the gesture, reporting an empty end at its start point.
    ///
    /// The platform cancels a pan when it is interrupted or another gesture
    /// takes over; a cancelled connection must not resolve into an edge.
    pub(crate) fn cancel_pan(&self) {
        let _ = (self.0.auto_pan_end)();

        let Some(active) = self.0.state.get_untracked() else {
            return;
        };

        self.cancel_at(active.start);
    }

    /// Drops an armed click connection without resolving it.
    ///
    /// A lock turns the pane press off, so nothing would reach `press_outside`
    /// to cancel an armed connection; the gate turns it off itself instead of
    /// leaving it armed across the lock.
    pub(crate) fn cancel_armed(&self) {
        if let Some(active) = self.0.state.get_untracked()
            && active.click
        {
            self.cancel_at(active.start);
        }
    }

    /// Ends the gesture on a press outside any handle.
    ///
    /// On a desktop the platform delivers a press on a handle to the views
    /// around it as well, so a press whose point lies on a handle (with the
    /// handle's touch slop) never cancels an armed click connection.
    pub(crate) fn press_outside(&self, flow: Point) {
        let Some(active) = self.0.state.get_untracked() else {
            return;
        };

        if !active.click {
            return;
        }

        if self.point_on_handle(flow) {
            return;
        }

        self.cancel_at(flow);
    }

    /// Whether `flow` lies on a registered handle, allowing for its touch
    /// slop.
    pub(crate) fn point_on_handle(&self, flow: Point) -> bool {
        let nodes = self.0.nodes.get_untracked();

        let hidden: HashSet<&str> = nodes
            .iter()
            .filter(|node| node.hidden)
            .map(|node| node.id.as_str())
            .collect();

        self.0.registry.any_in_slop(flow, |entry| {
            self.node_connectable(&entry.handle.node_id)
                && !hidden.contains(entry.handle.node_id.as_str())
        })
    }

    /// Whether `flow` lies inside any node's drawn box.
    pub(crate) fn point_on_node(&self, flow: Point) -> bool {
        self.0.placed.get_untracked().iter().any(|entry| {
            if entry.payload.hidden {
                return false;
            }

            let rect = entry.rect;
            flow.x >= rect.x
                && flow.x <= rect.x + rect.width
                && flow.y >= rect.y
                && flow.y <= rect.y + rect.height
        })
    }

    /// Cancels the gesture, reporting an empty end at `point`.
    fn cancel_at(&self, point: Point) {
        let Some(active) = self.0.state.get_untracked() else {
            return;
        };

        if let Some(edge) = active.reconnect {
            (self.0.emit)(NshFlowViewEvent::ReconnectEnd(ReconnectEndEvent {
                edge,
                connection: None,
            }));
        } else {
            // A click connection closes with its own end event, so no drag
            // pair is reported for a press that never dragged.
            if !active.click {
                (self.0.emit)(NshFlowViewEvent::ConnectEnd(ConnectEndEvent {
                    connection: None,
                    position: point.into(),
                }));
            }

            if active.click {
                self.emit_later(NshFlowViewEvent::ClickConnectEnd(
                    crate::bridge::ClickConnectEndEvent { connection: None },
                ));
            }
        }

        self.clear();
    }

    /// The connection a drop at `point` would accept, if any.
    fn accepted_at(&self, active: &ActiveConnection, point: Point) -> Option<Connection> {
        self.accepted_entry(active, point)
            .map(|entry| connection_for(&active.from, &entry.handle))
    }

    /// The handle a drop at `point` would accept, if any.
    fn accepted_entry(&self, active: &ActiveConnection, point: Point) -> Option<RegisteredEntry> {
        self.0.latched.with(|latched| {
            snap_entry(
                &self.0.registry,
                latched,
                point,
                self.0.radius,
                &active.from,
                |entry| self.accepts(active, entry),
            )
        })
    }

    /// Whether `entry` is a valid drop target for `active`.
    fn accepts(&self, active: &ActiveConnection, entry: &RegisteredEntry) -> bool {
        if !self.node_connectable(&active.from.node_id)
            || !self.node_connectable(&entry.handle.node_id)
        {
            return false;
        }

        if !entry.connectable || !entry.connectable_end {
            return false;
        }

        let validation = &active.validation;

        // The rule reads live at validation time, as rendering reads it, so
        // a runtime change applies to the gesture in flight.
        let rule = self
            .0
            .rule_prop
            .get_untracked()
            .unwrap_or_default()
            .to_core();

        connection_valid_in(
            &validation.graph,
            &rule,
            entry.rule.as_ref(),
            &active.from,
            &entry.handle,
            validation.kind_of(&active.from.node_id),
            validation.kind_of(&entry.handle.node_id),
            validation.connections,
        )
    }

    /// Resolves the gesture at a flow point: validates, emits, and clears.
    fn finish(&self, point: Point) {
        let Some(active) = self.0.state.get_untracked() else {
            return;
        };

        let accepted = self.accepted_at(&active, point);

        if let Some(connection) = &accepted {
            if let Some(edge) = &active.reconnect {
                (self.0.emit)(NshFlowViewEvent::Reconnect(ReconnectEvent {
                    old_edge: edge.clone(),
                    connection: connection.clone(),
                }));
            } else {
                (self.0.emit)(NshFlowViewEvent::Connect(connection.clone()));
            }
        }

        if let Some(edge) = active.reconnect {
            (self.0.emit)(NshFlowViewEvent::ReconnectEnd(ReconnectEndEvent {
                edge,
                connection: accepted,
            }));
        } else {
            // The drag pair ends only a press-drag-release; a click
            // connection closes with its own end event.
            if !active.click {
                (self.0.emit)(NshFlowViewEvent::ConnectEnd(ConnectEndEvent {
                    connection: accepted.clone(),
                    position: point.into(),
                }));
            }

            if active.click {
                self.emit_later(NshFlowViewEvent::ClickConnectEnd(
                    crate::bridge::ClickConnectEndEvent {
                        connection: accepted,
                    },
                ));
            }
        }

        self.clear();
    }

    /// Puts the gesture's values and state back to rest.
    fn clear(&self) {
        self.0.conn_x.set(0.0);
        self.0.conn_y.set(0.0);
        self.0.latched.replace(None);
        self.0.state.set(None);
    }

    /// The handle a reconnect drag starts from for one edge end.
    ///
    /// Resolution is the paint path's ([`resolve_endpoint_handle`]) under
    /// the view's current connection mode: exact id, then a falsy id's
    /// first eligible handle (a loose target end may land on a source
    /// handle). The returned handle's kind is the requested end's, so the
    /// fixed end keeps the edge's direction when the resolved handle
    /// serves the other kind. A missing id on a handled node resolves
    /// nowhere — paint draws no edge there, so no dot either. A culled
    /// node's retired handle resolves dead, recomputed on its current
    /// bounds; only a node that never registered handles falls back to a
    /// synthetic handle at its declared (else default) side midpoint.
    pub(crate) fn reconnect_endpoint(
        &self,
        node: &str,
        kind: HandleKind,
        id: Option<&str>,
    ) -> Option<RegisteredHandle> {
        let mode = self
            .0
            .rule_prop
            .get_untracked()
            .unwrap_or_default()
            .to_core()
            .mode;

        resolve_reconnect_endpoint(
            &self.0.registry,
            node,
            kind,
            id,
            mode,
            || self.node_bounds_untracked(node),
            || {
                self.0
                    .nodes
                    .get_untracked()
                    .iter()
                    .find(|candidate| candidate.id == node)
                    .and_then(|candidate| match kind {
                        HandleKind::Source => candidate.source_position,
                        HandleKind::Target => candidate.target_position,
                    })
                    .map(FlowPosition::from)
            },
        )
    }
}

/// The snap candidate for `point`: the gesture's locked handle while the
/// pointer stays within `radius` of its anchor, else the nearest handle.
///
/// A locked handle does not switch to a nearer one and does not drop at the
/// radius boundary under a moving pointer; leaving the radius releases it
/// and the next candidate re-latches. `accept` is the drop validation, so an
/// invalid handle never stays locked.
fn snap_entry(
    registry: &HandleRegistry,
    latched: &mut Option<RegisteredHandle>,
    point: Point,
    radius: f64,
    from: &RegisteredHandle,
    accept: impl Fn(&RegisteredEntry) -> bool,
) -> Option<RegisteredEntry> {
    if let Some(handle) = latched.as_ref() {
        if within_radius(handle_anchor(handle).distance_squared(point), radius)
            && let Some(entry) = registry.find(&handle.node_id, handle.kind, handle.id.as_deref())
            && accept(&entry)
        {
            return Some(entry);
        }
        *latched = None;
    }

    let entry = registry.closest_entry(point, radius, from)?;
    if !accept(&entry) {
        return None;
    }
    *latched = Some(entry.handle.clone());
    Some(entry)
}

/// The connection an accepted pair asks for.
fn connection_for(from: &RegisteredHandle, to: &RegisteredHandle) -> Connection {
    if from.kind == HandleKind::Source {
        Connection {
            source: from.node_id.clone(),
            source_handle: from.id.clone(),
            target: to.node_id.clone(),
            target_handle: to.id.clone(),
        }
    } else {
        Connection {
            source: to.node_id.clone(),
            source_handle: to.id.clone(),
            target: from.node_id.clone(),
            target_handle: from.id.clone(),
        }
    }
}

/// Counts the edges touching `from`'s handle.
fn connections_from(
    from: &RegisteredHandle,
    edges: &[EdgeRender],
    excluding: Option<&str>,
) -> usize {
    edges
        .iter()
        .filter(|edge| excluding != Some(edge.id.as_str()))
        .filter(|edge| match from.kind {
            HandleKind::Source => {
                edge.source == from.node_id
                    && normalized_handle(edge.source_handle.as_deref())
                        == normalized_handle(from.id.as_deref())
            }
            HandleKind::Target => {
                edge.target == from.node_id
                    && normalized_handle(edge.target_handle.as_deref())
                        == normalized_handle(from.id.as_deref())
            }
        })
        .count()
}

/// The flow point the pointer went down at, from its surface point.
///
/// `origin` is in surface coordinates; subtracting `page_origin` gives the
/// canvas-local point, and the viewport's translation and zoom turn that
/// into flow coordinates. A non-finite or non-positive zoom falls back to
/// 1.0, mirroring [`connection_end_point`]. `page_origin` is measured on
/// layout and defaults to `(0, 0)` before the first measure, so a gesture
/// that starts in that window biases `press` by the canvas offset.
fn press_flow_point(origin: Point, page_origin: Point, viewport: Viewport) -> Point {
    let zoom = usable_zoom(viewport.zoom, 1.0);

    let local = Point {
        x: origin.x - page_origin.x,
        y: origin.y - page_origin.y,
    };

    Viewport { zoom, ..viewport }.screen_to_flow(local)
}

/// The flow point a connection gesture ends at.
///
/// The screen translation is measured from the gesture's start, so the
/// auto-pan the view applied under the pointer comes out of it, and the
/// zoom turns the rest into flow points.
fn connection_end_point(start: Point, screen: (f32, f32), pan: Point, zoom: f64) -> Point {
    let zoom = usable_zoom(zoom, 1.0);

    Point {
        x: start.x + (f64::from(screen.0) - pan.x) / zoom,
        y: start.y + (f64::from(screen.1) - pan.y) / zoom,
    }
}

/// The native pan activation for a press threshold in points.
///
/// A non-finite or negative threshold falls back to the default one point.
/// The platform activates on either axis, while the reference compares the
/// Euclidean distance: a diagonal drag needs the full threshold on one axis
/// here instead of the shorter diagonal distance.
pub(crate) fn pan_activation(threshold: f64) -> PanActivation {
    let threshold = if threshold.is_finite() && threshold >= 0.0 {
        threshold
    } else {
        1.0
    };

    #[expect(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        reason = "the threshold is saturated to f32's range first"
    )]
    let threshold = threshold.min(f64::from(f32::MAX)) as f32;

    PanActivation {
        active_offset_x: Some(px(threshold)),
        active_offset_y: Some(px(threshold)),
        ..PanActivation::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::hit::get_closest_handle;

    #[test]
    fn a_connection_end_point_takes_the_auto_pan_out() {
        let start = Point { x: 100.0, y: 50.0 };

        assert_eq!(
            connection_end_point(start, (20.0, 30.0), Point::default(), 1.0),
            Point { x: 120.0, y: 80.0 },
            "without a pan the translation is the flow delta",
        );

        assert_eq!(
            connection_end_point(start, (20.0, 30.0), Point { x: 20.0, y: 10.0 }, 1.0),
            Point { x: 100.0, y: 70.0 },
            "the pan came out of the translation",
        );

        assert_eq!(
            connection_end_point(start, (20.0, 30.0), Point::default(), 2.0),
            Point { x: 110.0, y: 65.0 },
            "the rest divides by the zoom",
        );

        assert_eq!(
            connection_end_point(start, (0.0, 0.0), Point::default(), 0.0),
            start,
            "a zero zoom leaves the start point alone",
        );
    }

    #[test]
    fn a_press_flow_point_maps_the_surface_origin_through_the_viewport() {
        let origin = Point { x: 110.0, y: 60.0 };
        let page_origin = Point { x: 10.0, y: 10.0 };
        let viewport = Viewport {
            x: 20.0,
            y: 5.0,
            zoom: 2.0,
        };

        assert_eq!(
            press_flow_point(origin, page_origin, viewport),
            Point { x: 40.0, y: 22.5 },
            "local (100, 50) minus the viewport translation, divided by the zoom",
        );

        for zoom in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let unzoomed = Viewport { zoom, ..viewport };

            assert_eq!(
                press_flow_point(origin, page_origin, unzoomed),
                Point { x: 80.0, y: 45.0 },
                "zoom {zoom} is unusable and falls back to dividing by 1.0",
            );
        }
    }

    // No plain unit test builds a ConnectionContext to pin the press
    // wiring end to end: its animated values need the engine's
    // executor, which only a running surface installs. The mapping
    // test above pins the math; the headless drop test in lib.rs pins
    // the finish wiring through the engine.

    #[test]
    fn the_registry_finds_the_same_handle_as_the_slice_search() {
        let registry = HandleRegistry::default();
        let handles = [
            handle("a", HandleKind::Source, 0.0, 0.0),
            handle("b", HandleKind::Target, 30.0, 0.0),
            handle("c", HandleKind::Target, 0.0, 40.0),
        ];

        for registered in &handles {
            registry.insert(
                handle_key(&registered.node_id, registered.kind, None),
                entry(registered),
            );
        }

        let from = handles[0].clone();
        let point = Point { x: 28.0, y: 2.0 };
        let slice = get_closest_handle(point, 100.0, &handles, &from);
        let found = registry.closest_entry(point, 100.0, &from);

        assert_eq!(
            found.as_ref().map(|entry| &entry.handle),
            slice,
            "the registry search must pick the same handle as the slice search",
        );
    }

    #[test]
    fn a_registry_search_outside_the_radius_finds_nothing() {
        let registry = HandleRegistry::default();
        let near = handle("a", HandleKind::Source, 0.0, 0.0);
        let far = handle("b", HandleKind::Target, 500.0, 500.0);
        registry.insert(handle_key(&near.node_id, near.kind, None), entry(&near));
        registry.insert(handle_key(&far.node_id, far.kind, None), entry(&far));

        let found = registry.closest_entry(Point { x: 0.0, y: 0.0 }, 10.0, &near);

        assert!(found.is_none(), "a handle beyond the radius is ignored");
    }

    #[test]
    fn a_registry_tie_prefers_the_opposite_kind() {
        let registry = HandleRegistry::default();
        let from = handle("a", HandleKind::Source, 0.0, 0.0);
        let same_kind = handle("b", HandleKind::Source, 20.0, 0.0);
        let opposite = handle("c", HandleKind::Target, -20.0, 0.0);

        for candidate in [&from, &same_kind, &opposite] {
            registry.insert(
                handle_key(&candidate.node_id, candidate.kind, None),
                entry(candidate),
            );
        }

        let found = registry
            .closest_entry(Point { x: 0.0, y: 0.0 }, 100.0, &from)
            .expect("an equally near opposite-kind handle must be found");

        assert_eq!(
            found.handle.kind,
            HandleKind::Target,
            "a tie prefers the opposite kind, like the slice search",
        );
    }

    #[test]
    fn a_registry_search_skips_the_from_handle() {
        let registry = HandleRegistry::default();
        let from = handle("a", HandleKind::Source, 0.0, 0.0);
        registry.insert(handle_key(&from.node_id, from.kind, None), entry(&from));

        let found = registry.closest_entry(Point { x: 0.0, y: 0.0 }, 100.0, &from);

        assert!(
            found.is_none(),
            "the handle a gesture started at is skipped"
        );
    }

    /// A registry holding `handles`, keyed as the component registers them.
    fn snap_registry(handles: &[RegisteredHandle]) -> HandleRegistry {
        let registry = HandleRegistry::default();

        for handle in handles {
            registry.insert(
                handle_key(&handle.node_id, handle.kind, handle.id.as_deref()),
                entry(handle),
            );
        }

        registry
    }

    #[test]
    fn the_snap_lock_keeps_its_handle_while_another_is_nearer() {
        let a = handle("a", HandleKind::Target, 0.0, 0.0);
        let b = handle("b", HandleKind::Target, 10.0, 0.0);
        let registry = snap_registry(&[a.clone(), b]);
        let from = handle("from", HandleKind::Source, 500.0, 500.0);
        let mut latched = Some(a);

        // a is 8 away and b only 2, both inside the radius of 20.
        let found = snap_entry(
            &registry,
            &mut latched,
            Point { x: 8.0, y: 0.0 },
            20.0,
            &from,
            |_| true,
        );

        assert_eq!(
            found.map(|entry| entry.handle.node_id),
            Some("a".to_owned()),
            "a nearer handle must not steal the lock while the pointer stays in radius",
        );
        assert_eq!(
            latched.map(|handle| handle.node_id),
            Some("a".to_owned()),
            "the lock still holds the first handle",
        );
    }

    #[test]
    fn the_snap_lock_releases_past_the_radius() {
        let a = handle("a", HandleKind::Target, 0.0, 0.0);
        let b = handle("b", HandleKind::Target, 10.0, 0.0);
        let registry = snap_registry(&[a.clone(), b]);
        let from = handle("from", HandleKind::Source, 500.0, 500.0);
        let mut latched = Some(a);

        let found = snap_entry(
            &registry,
            &mut latched,
            Point { x: 21.0, y: 0.0 },
            20.0,
            &from,
            |_| true,
        );

        assert_eq!(
            found.map(|entry| entry.handle.node_id),
            Some("b".to_owned()),
            "leaving the radius releases the lock and re-latches the nearest handle",
        );
        assert_eq!(
            latched.map(|handle| handle.node_id),
            Some("b".to_owned()),
            "the lock now holds the nearest handle",
        );
    }

    #[test]
    fn the_snap_lock_latches_the_nearest_on_a_fresh_resolve() {
        let a = handle("a", HandleKind::Target, 0.0, 0.0);
        let b = handle("b", HandleKind::Target, 10.0, 0.0);
        let registry = snap_registry(&[a, b]);
        let from = handle("from", HandleKind::Source, 500.0, 500.0);
        let mut latched = None;

        let found = snap_entry(
            &registry,
            &mut latched,
            Point { x: 9.0, y: 0.0 },
            20.0,
            &from,
            |_| true,
        );

        assert_eq!(
            found.map(|entry| entry.handle.node_id),
            Some("b".to_owned()),
            "a fresh resolve takes the nearest handle",
        );
        assert_eq!(
            latched.map(|handle| handle.node_id),
            Some("b".to_owned()),
            "the lock holds the resolved handle",
        );
    }

    #[test]
    fn an_invalid_handle_never_stays_locked() {
        let a = handle("a", HandleKind::Target, 0.0, 0.0);
        let b = handle("b", HandleKind::Target, 10.0, 0.0);
        let registry = snap_registry(&[a.clone(), b]);
        let from = handle("from", HandleKind::Source, 500.0, 500.0);
        let accept = |entry: &RegisteredEntry| entry.handle.node_id != "a";

        // Only the invalid a is in range: the lock releases and nothing
        // re-latches.
        let mut latched = Some(a.clone());
        let found = snap_entry(
            &registry,
            &mut latched,
            Point { x: 0.0, y: 0.0 },
            20.0,
            &from,
            accept,
        );

        assert_eq!(found, None, "an invalid nearest handle resolves no snap");
        assert_eq!(latched, None, "an invalid locked handle is released");

        // b is the accepted nearest: the lock moves to it.
        let mut latched = Some(a);
        let found = snap_entry(
            &registry,
            &mut latched,
            Point { x: 8.0, y: 0.0 },
            20.0,
            &from,
            accept,
        );

        assert_eq!(
            found.map(|entry| entry.handle.node_id),
            Some("b".to_owned()),
            "the accepted nearest handle re-latches",
        );
        assert_eq!(
            latched.map(|handle| handle.node_id),
            Some("b".to_owned()),
            "the lock follows the accepted handle",
        );
    }

    #[test]
    fn the_snap_lock_ignores_a_handle_outside_the_radius_on_acquire() {
        let registry = snap_registry(&[handle("a", HandleKind::Target, 100.0, 0.0)]);
        let from = handle("from", HandleKind::Source, 500.0, 500.0);
        let mut latched = None;

        let found = snap_entry(
            &registry,
            &mut latched,
            Point { x: 0.0, y: 0.0 },
            20.0,
            &from,
            |_| true,
        );

        assert_eq!(
            found, None,
            "a fresh resolve with nothing in radius finds nothing"
        );
        assert_eq!(latched, None, "nothing latches when nothing is in radius");
    }

    #[test]
    fn the_snap_lock_holds_and_is_idempotent_on_the_radius_boundary() {
        let a = handle("a", HandleKind::Target, 0.0, 0.0);
        let b = handle("b", HandleKind::Target, 10.0, 0.0);
        let registry = snap_registry(&[a.clone(), b]);
        let from = handle("from", HandleKind::Source, 500.0, 500.0);
        let mut latched = Some(a.clone());

        // a is exactly 20 away (the radius boundary holds the lock) and b is
        // exactly 10 away (nearer).
        let first = snap_entry(
            &registry,
            &mut latched,
            Point { x: 20.0, y: 0.0 },
            20.0,
            &from,
            |_| true,
        );
        let second = snap_entry(
            &registry,
            &mut latched,
            Point { x: 20.0, y: 0.0 },
            20.0,
            &from,
            |_| true,
        );

        assert_eq!(
            first.as_ref().map(|entry| entry.handle.node_id.as_str()),
            Some("a"),
            "the exact radius boundary still holds the lock",
        );
        assert_eq!(second, first, "two resolutions in one frame must agree");
        assert_eq!(latched, Some(a), "the lock still holds the boundary handle");
    }

    #[test]
    fn a_registry_slop_search_respects_the_boundary_and_the_filter() {
        let registry = HandleRegistry::default();
        let near = handle("a", HandleKind::Source, 100.0, 100.0);
        registry.insert(handle_key(&near.node_id, near.kind, None), entry(&near));

        assert!(
            registry.any_in_slop(Point { x: 81.0, y: 100.0 }, |_| true),
            "the lower x boundary is inside the slop",
        );
        assert!(
            registry.any_in_slop(Point { x: 119.0, y: 119.0 }, |_| true),
            "the upper corner is inside the slop",
        );
        assert!(
            !registry.any_in_slop(Point { x: 80.9, y: 100.0 }, |_| true),
            "beyond the slop is outside",
        );
        assert!(
            !registry.any_in_slop(Point { x: 100.0, y: 100.0 }, |_| false),
            "a rejected handle never matches",
        );
    }

    #[test]
    fn dead_registration_keys_are_shed_past_the_bound() {
        let registry = HandleRegistry::default();

        for index in 0..(MAX_TOMBSTONES + 8) {
            let node = format!("node-{index}");

            registry.insert(
                handle_key(&node, HandleKind::Source, None),
                entry(&handle(&node, HandleKind::Source, 0.0, 0.0)),
            );
        }

        // The eight oldest handles die; their keys sit dead at the front
        // of the order until the next first-ever registration sheds them.
        for index in 0..8 {
            registry.remove(&handle_key(
                &format!("node-{index}"),
                HandleKind::Source,
                None,
            ));
        }

        registry.insert(
            handle_key("node-new", HandleKind::Source, None),
            entry(&handle("node-new", HandleKind::Source, 0.0, 0.0)),
        );

        assert!(
            !registry
                .order
                .borrow()
                .contains(&handle_key("node-0", HandleKind::Source, None)),
            "the oldest dead key is shed past the bound",
        );
        assert!(
            registry
                .order
                .borrow()
                .contains(&handle_key("node-8", HandleKind::Source, None)),
            "live keys always survive shedding",
        );
        assert!(
            registry
                .first_handle("node-9", HandleKind::Source)
                .is_some(),
            "a live handle still resolves after shedding",
        );
    }

    #[test]
    fn registration_order_survives_replacement_and_reregistration() {
        let registry = HandleRegistry::default();
        let first = RegisteredHandle {
            id: Some("first".to_owned()),
            ..handle("a", HandleKind::Source, 0.0, 0.0)
        };
        let second = RegisteredHandle {
            id: Some("second".to_owned()),
            ..handle("a", HandleKind::Source, 10.0, 0.0)
        };
        let first_key = handle_key("a", HandleKind::Source, Some("first"));
        let second_key = handle_key("a", HandleKind::Source, Some("second"));

        registry.insert(first_key.clone(), entry(&first));
        registry.insert(second_key, entry(&second));

        assert_eq!(
            registry.first_handle("a", HandleKind::Source),
            Some(first.clone()),
            "the first registered handle is first",
        );

        // Replacing the first handle's box keeps its place in the order.
        let moved = RegisteredHandle {
            rect: Rect {
                x: 5.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            },
            ..first.clone()
        };
        registry.insert(first_key.clone(), entry(&moved));

        assert_eq!(
            registry.first_handle("a", HandleKind::Source),
            Some(moved.clone()),
            "a replacement stays first, at its new box",
        );

        // Re-inserting the identical entry changes nothing.
        registry.insert(first_key.clone(), entry(&moved));

        assert_eq!(
            registry.first_handle("a", HandleKind::Source),
            Some(moved),
            "an identical re-insert leaves the order unchanged",
        );

        // Removing the first handle promotes the second while it is gone.
        registry.remove(&first_key);

        assert_eq!(
            registry.first_handle("a", HandleKind::Source),
            Some(second.clone()),
            "the second handle becomes first once the first unregisters",
        );

        // Re-registering the first handle (a remount, a connectable
        // toggle) returns it to its original place: the order is a
        // tombstone order, so a falsy-id edge keeps anchoring on the
        // first-registered-ever handle across remounts instead of
        // silently re-anchoring on whichever handle stayed mounted.
        registry.insert(first_key, entry(&first));

        assert_eq!(
            registry.first_handle("a", HandleKind::Source),
            Some(first.clone()),
            "a re-registered handle resumes its first-registered place",
        );
        assert_eq!(
            registry.handles(),
            vec![first, second],
            "the ordered registry view follows the same tombstone order",
        );
    }

    #[test]
    fn the_first_registered_handle_wins_over_key_order_live_and_dead() {
        let registry = HandleRegistry::default();
        let bounds = Rect {
            x: 0.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };
        // Registered in reverse-alphabetical id order: the key-prefix
        // range visits "aaa" first, registration order took "zzz" first.
        let first = measured_entry(
            "n",
            HandleKind::Source,
            Some("zzz"),
            bounds,
            FlowPosition::Right,
            0.0,
        );
        let second = measured_entry(
            "n",
            HandleKind::Source,
            Some("aaa"),
            bounds,
            FlowPosition::Right,
            10.0,
        );
        let first_key = handle_key("n", HandleKind::Source, Some("zzz"));
        let second_key = handle_key("n", HandleKind::Source, Some("aaa"));

        registry.insert(first_key.clone(), first.clone());
        registry.insert(second_key.clone(), second.clone());

        assert_eq!(
            registry.first_handle("n", HandleKind::Source),
            Some(first.handle.clone()),
            "the first registered handle wins, not the lexicographically first key",
        );

        // Retire and remount: the slot is retained, live first again.
        registry.retire(&first_key);
        registry.insert(first_key.clone(), first.clone());

        assert_eq!(
            registry.first_handle("n", HandleKind::Source),
            Some(first.handle.clone()),
            "a remounted handle resumes its first-registered slot",
        );

        // Plain removal keeps the slot too (the connectable-off path).
        registry.remove(&first_key);

        assert_eq!(
            registry.first_handle("n", HandleKind::Source),
            Some(second.handle),
            "while removed, the second handle is first",
        );
        registry.insert(first_key.clone(), first.clone());

        assert_eq!(
            registry.first_handle("n", HandleKind::Source),
            Some(first.handle),
            "a plainly removed handle resumes its slot on re-registration",
        );

        // Dead with both retired (in either retirement order): the
        // falsy-id dead anchor is still the first registered.
        registry.retire(&second_key);
        registry.retire(&first_key);

        let dead = resolve_dead_handle(
            &registry,
            "n",
            HandleKind::Source,
            None,
            ConnectionMode::Strict,
            bounds,
        )
        .expect("a retired handle resolves dead for a falsy id");

        assert_eq!(
            dead.id.as_deref(),
            Some("zzz"),
            "dead resolution keeps registration order over key order",
        );
    }

    #[test]
    fn prefix_lookups_do_not_bleed_into_longer_node_ids() {
        let registry = HandleRegistry::default();
        let registered = handle("n10", HandleKind::Source, 0.0, 0.0);

        registry.insert(
            handle_key(&registered.node_id, registered.kind, None),
            entry(&registered),
        );

        assert!(registry.has_any_handle("n10"), "node n10 has its handle");
        assert!(
            !registry.has_any_handle("n1"),
            "the separator keeps n1's prefix off n10's keys",
        );
        assert!(
            registry.first_handle("n1", HandleKind::Source).is_none(),
            "no source handle is first for a handle-less node",
        );
        assert!(
            registry.first_handle("n10", HandleKind::Target).is_none(),
            "the kind segment keeps the other kind's handles out",
        );
    }

    #[test]
    fn a_shed_key_takes_the_back_slot_when_it_returns() {
        let registry = HandleRegistry::default();
        let first = handle("s", HandleKind::Target, 0.0, 0.0);
        let first = RegisteredHandle {
            id: Some("zzz".to_owned()),
            ..first
        };
        let second = RegisteredHandle {
            id: Some("aaa".to_owned()),
            ..handle("s", HandleKind::Target, 10.0, 0.0)
        };
        let first_key = handle_key("s", HandleKind::Target, Some("zzz"));

        registry.insert(first_key.clone(), entry(&first));
        registry.insert(
            handle_key("s", HandleKind::Target, Some("aaa")),
            entry(&second),
        );

        assert_eq!(
            registry.first_handle("s", HandleKind::Target),
            Some(first.clone()),
            "the first registered handle is first before any shedding",
        );

        for index in 0..(MAX_TOMBSTONES + 16) {
            let node = format!("filler-{index}");

            registry.insert(
                handle_key(&node, HandleKind::Source, None),
                entry(&handle(&node, HandleKind::Source, 0.0, 0.0)),
            );
        }

        // The oldest key leaves the order as a non-live tombstone; one
        // fresh registration sheds it past the bound.
        registry.remove(&first_key);
        registry.insert(
            handle_key("node-new", HandleKind::Source, None),
            entry(&handle("node-new", HandleKind::Source, 0.0, 0.0)),
        );
        registry.insert(first_key, entry(&first));

        assert_eq!(
            registry.first_handle("s", HandleKind::Target),
            Some(second.clone()),
            "a shed key loses its slot and returns behind its younger sibling",
        );

        let order = registry.order.borrow();
        let seqs = registry.seqs.borrow();

        for (slot, key) in order.iter().enumerate() {
            assert_eq!(
                seqs.get(key),
                Some(&slot),
                "every surviving key's slot is its index in the order",
            );
        }

        drop(order);
        drop(seqs);

        // Retiring both survivors, neither first, still resolves the
        // dead falsy lookup to the earlier rebuilt slot, and no live
        // handle remains on the node.
        let second_key = handle_key("s", HandleKind::Target, Some("aaa"));
        let first_again = handle_key("s", HandleKind::Target, Some("zzz"));

        registry.retire(&first_again);
        registry.retire(&second_key);

        assert!(
            !registry.has_any_handle("s"),
            "with both handles retired, no live handle remains on the node",
        );
        assert_eq!(
            registry
                .first_dead_entry("s", HandleKind::Target)
                .map(|entry| entry.handle),
            Some(second),
            "the dead falsy lookup follows the rebuilt slots after the shed",
        );
    }

    #[test]
    fn a_registry_tie_among_same_kind_handles_picks_the_first_registered() {
        let registry = HandleRegistry::default();
        let from = handle("a", HandleKind::Source, 0.0, 0.0);
        // Both candidates are 10 points from the origin. Key order would
        // take "b" before "z"; registration order took "z" first.
        let first = handle("z", HandleKind::Target, 10.0, 0.0);
        let second = handle("b", HandleKind::Target, -10.0, 0.0);

        for candidate in [&from, &first, &second] {
            registry.insert(
                handle_key(&candidate.node_id, candidate.kind, None),
                entry(candidate),
            );
        }

        let found = registry
            .closest_entry(Point { x: 0.0, y: 0.0 }, 100.0, &from)
            .expect("an equally near handle must be found");

        assert_eq!(
            found.handle.node_id, "z",
            "a same-kind tie drops on the first-registered handle, the one paint anchors to",
        );
    }

    /// A measured entry: `handle` built at `side` of `bounds`, moved
    /// `offset` along that side, remembering the bounds it measured
    /// against — the shape the handle component inserts.
    fn measured_entry(
        node: &str,
        kind: HandleKind,
        id: Option<&str>,
        bounds: Rect,
        side: FlowPosition,
        offset: f64,
    ) -> RegisteredEntry {
        RegisteredEntry {
            handle: RegisteredHandle {
                node_id: node.to_owned(),
                id: id.map(str::to_owned),
                kind,
                position: side,
                rect: handle_rect(bounds, side, offset, HANDLE_DOT),
            },
            node_bounds: bounds,
            rule: None,
            connectable: true,
            connectable_start: true,
            connectable_end: true,
        }
    }

    #[test]
    fn a_retired_handle_resolves_dead_at_the_same_anchor() {
        let registry = HandleRegistry::default();
        let bounds = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };
        let live = measured_entry(
            "b",
            HandleKind::Target,
            Some("in"),
            bounds,
            FlowPosition::Top,
            10.0,
        );
        let key = handle_key("b", HandleKind::Target, Some("in"));

        registry.insert(key.clone(), live.clone());
        registry.retire(&key);

        let dead = resolve_dead_handle(
            &registry,
            "b",
            HandleKind::Target,
            Some("in"),
            ConnectionMode::Strict,
            bounds,
        )
        .expect("the retired handle resolves dead");

        assert_eq!(
            dead, live.handle,
            "at unchanged bounds the rect is identical"
        );
        assert_eq!(
            handle_anchor(&dead),
            handle_anchor(&live.handle),
            "and so is its anchor",
        );
        assert!(
            registry
                .handle("b", HandleKind::Target, Some("in"))
                .is_none(),
            "the retired handle is not live",
        );
    }

    #[test]
    fn a_falsy_id_takes_the_first_retired_handle_in_registration_order() {
        let registry = HandleRegistry::default();
        let bounds = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };
        let first = measured_entry(
            "b",
            HandleKind::Target,
            Some("in"),
            bounds,
            FlowPosition::Left,
            -10.0,
        );
        let later = measured_entry(
            "b",
            HandleKind::Target,
            Some("aaa"),
            bounds,
            FlowPosition::Top,
            0.0,
        );
        let first_key = handle_key("b", HandleKind::Target, Some("in"));
        let later_key = handle_key("b", HandleKind::Target, Some("aaa"));

        registry.insert(first_key.clone(), first);
        registry.insert(later_key.clone(), later);
        registry.retire(&first_key);
        registry.retire(&later_key);

        let dead = resolve_dead_handle(
            &registry,
            "b",
            HandleKind::Target,
            None,
            ConnectionMode::Strict,
            bounds,
        )
        .expect("a retired handle resolves dead for a falsy id");

        assert_eq!(
            dead.id.as_deref(),
            Some("in"),
            "registration order, not key order, picks the dead anchor",
        );
    }

    #[test]
    fn a_reinsert_clears_the_tombstone_so_live_wins() {
        let registry = HandleRegistry::default();
        let bounds = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };
        let key = handle_key("b", HandleKind::Target, Some("in"));

        registry.insert(
            key.clone(),
            measured_entry(
                "b",
                HandleKind::Target,
                Some("in"),
                bounds,
                FlowPosition::Top,
                0.0,
            ),
        );
        registry.retire(&key);

        let moved_bounds = Rect {
            x: 500.0,
            y: 100.0,
            width: 200.0,
            height: 80.0,
        };
        let live = measured_entry(
            "b",
            HandleKind::Target,
            Some("in"),
            moved_bounds,
            FlowPosition::Top,
            0.0,
        );
        registry.insert(key, live.clone());

        assert!(
            resolve_dead_handle(
                &registry,
                "b",
                HandleKind::Target,
                Some("in"),
                ConnectionMode::Strict,
                bounds,
            )
            .is_none(),
            "no dead entry survives a live re-insert",
        );
        assert_eq!(
            registry.handle("b", HandleKind::Target, Some("in")),
            Some(live.handle),
            "the live handle is the re-inserted one, at its new bounds",
        );
    }

    #[test]
    fn a_plain_remove_keeps_no_dead_entry() {
        let registry = HandleRegistry::default();
        let bounds = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };
        let key = handle_key("b", HandleKind::Target, Some("in"));

        registry.insert(
            key.clone(),
            measured_entry(
                "b",
                HandleKind::Target,
                Some("in"),
                bounds,
                FlowPosition::Top,
                0.0,
            ),
        );
        registry.remove(&key);

        assert!(
            resolve_dead_handle(
                &registry,
                "b",
                HandleKind::Target,
                Some("in"),
                ConnectionMode::Strict,
                bounds,
            )
            .is_none(),
            "the connectable-off removal path keeps no tombstone to anchor on",
        );
    }

    #[test]
    fn a_dead_handle_follows_a_moved_and_resized_node() {
        let registry = HandleRegistry::default();
        let bounds = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };
        let key = handle_key("b", HandleKind::Target, Some("in"));

        registry.insert(
            key.clone(),
            measured_entry(
                "b",
                HandleKind::Target,
                Some("in"),
                bounds,
                FlowPosition::Top,
                10.0,
            ),
        );
        registry.retire(&key);

        // The node moved to (300, 100) and grew to 200x80 while culled:
        // stored top midpoint x=275, measured center x=285 (offset 10);
        // current top midpoint x=400, so the anchor lands at (410, 96).
        let current = Rect {
            x: 300.0,
            y: 100.0,
            width: 200.0,
            height: 80.0,
        };
        let dead = resolve_dead_handle(
            &registry,
            "b",
            HandleKind::Target,
            Some("in"),
            ConnectionMode::Strict,
            current,
        )
        .expect("the retired handle resolves dead");

        assert_eq!(
            dead.rect,
            Rect {
                x: 406.0,
                y: 96.0,
                width: HANDLE_DOT,
                height: HANDLE_DOT,
            },
            "the rect rebuilds at the current midpoint plus the preserved offset",
        );
        assert_eq!(
            handle_anchor(&dead),
            Point { x: 410.0, y: 96.0 },
            "the anchor follows the moved, resized bounds",
        );
        assert_eq!(dead.position, FlowPosition::Top);
    }

    #[test]
    fn retired_entries_shed_oldest_first_past_the_bound() {
        let registry = HandleRegistry::default();

        for index in 0..(MAX_TOMBSTONES + 8) {
            let node = format!("node-{index}");

            registry.insert(
                handle_key(&node, HandleKind::Source, None),
                entry(&handle(&node, HandleKind::Source, 0.0, 0.0)),
            );
        }

        for index in (100..=1000).step_by(100) {
            registry.retire(&handle_key(
                &format!("node-{index}"),
                HandleKind::Source,
                None,
            ));
        }

        // One fresh registration sheds the nine oldest dead keys.
        registry.insert(
            handle_key("node-new", HandleKind::Source, None),
            entry(&handle("node-new", HandleKind::Source, 0.0, 0.0)),
        );

        let bounds = Rect {
            x: 0.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };

        assert!(
            resolve_dead_handle(
                &registry,
                "node-100",
                HandleKind::Source,
                None,
                ConnectionMode::Strict,
                bounds,
            )
            .is_none(),
            "the oldest retired entry is shed past the bound",
        );
        assert!(
            resolve_dead_handle(
                &registry,
                "node-1000",
                HandleKind::Source,
                None,
                ConnectionMode::Strict,
                bounds,
            )
            .is_some(),
            "a younger retired entry survives shedding",
        );
    }

    #[test]
    fn a_loose_dead_target_falls_through_to_the_retired_source_handle() {
        let registry = HandleRegistry::default();
        let bounds = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };
        let source_key = handle_key("b", HandleKind::Source, Some("out"));

        registry.insert(
            source_key.clone(),
            measured_entry(
                "b",
                HandleKind::Source,
                Some("out"),
                bounds,
                FlowPosition::Bottom,
                10.0,
            ),
        );
        registry.retire(&source_key);

        // Falsy id: no retired target exists, so the loose target end
        // takes the retired source handle (bottom side, offset kept).
        let falsy = resolve_dead_handle(
            &registry,
            "b",
            HandleKind::Target,
            None,
            ConnectionMode::Loose,
            bounds,
        )
        .expect("the loose dead target falls through to the source entry");

        assert_eq!(falsy.id.as_deref(), Some("out"));
        assert_eq!(falsy.position, FlowPosition::Bottom);
        assert_eq!(
            handle_anchor(&falsy),
            Point { x: 285.0, y: 60.0 },
            "the anchor is the retired source handle's, recomputed on the same bounds",
        );

        // Exact id: a target end naming the source handle's id in loose
        // mode reaches the same retired entry.
        let named = resolve_dead_handle(
            &registry,
            "b",
            HandleKind::Target,
            Some("out"),
            ConnectionMode::Loose,
            bounds,
        )
        .expect("the loose dead target reaches the named source entry");

        assert_eq!(named, falsy, "the exact-id chain lands on the same entry");

        assert!(
            resolve_dead_handle(
                &registry,
                "b",
                HandleKind::Target,
                None,
                ConnectionMode::Strict,
                bounds,
            )
            .is_none(),
            "strict mode never falls through to the retired source handle",
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one parity table over every id case reads clearest together"
    )]
    fn endpoint_resolution_matches_paint_for_every_id_case() {
        let registry = HandleRegistry::default();
        let named = |node: &str, kind: HandleKind, id: &str, x: f64| RegisteredHandle {
            id: Some(id.to_owned()),
            ..handle(node, kind, x, 0.0)
        };
        let out = named("n", HandleKind::Source, "out", 10.0);
        let inbound = named("n", HandleKind::Target, "in", 20.0);
        let only_source = named("m", HandleKind::Source, "only-src", 30.0);

        for registered in [&out, &inbound, &only_source] {
            registry.insert(
                handle_key(
                    &registered.node_id,
                    registered.kind,
                    registered.id.as_deref(),
                ),
                entry(registered),
            );
        }

        // Exact ids resolve their own handle in both modes.
        for mode in [ConnectionMode::Strict, ConnectionMode::Loose] {
            assert_eq!(
                resolve_endpoint_handle(&registry, "n", HandleKind::Source, Some("out"), mode),
                Some(out.clone()),
                "an exact source id resolves its handle in {mode:?} mode",
            );
            assert_eq!(
                resolve_endpoint_handle(&registry, "n", HandleKind::Target, Some("in"), mode),
                Some(inbound.clone()),
                "an exact target id resolves its handle in {mode:?} mode",
            );
        }

        // A falsy id takes the first registered eligible handle.
        assert_eq!(
            resolve_endpoint_handle(
                &registry,
                "n",
                HandleKind::Source,
                None,
                ConnectionMode::Strict,
            ),
            Some(out),
            "a falsy source id takes the first source handle",
        );
        assert_eq!(
            resolve_endpoint_handle(
                &registry,
                "n",
                HandleKind::Target,
                Some(""),
                ConnectionMode::Strict,
            ),
            Some(inbound),
            "an empty target id is falsy too",
        );
        assert_eq!(
            resolve_endpoint_handle(
                &registry,
                "m",
                HandleKind::Target,
                None,
                ConnectionMode::Loose,
            ),
            Some(only_source.clone()),
            "a falsy loose target falls through to the first source handle",
        );

        // A target naming a source handle resolves only in loose mode.
        assert_eq!(
            resolve_endpoint_handle(
                &registry,
                "m",
                HandleKind::Target,
                Some("only-src"),
                ConnectionMode::Strict,
            ),
            None,
            "strict mode never anchors a target end on a source handle",
        );
        assert_eq!(
            resolve_endpoint_handle(
                &registry,
                "m",
                HandleKind::Target,
                Some("only-src"),
                ConnectionMode::Loose,
            ),
            Some(only_source),
            "loose mode anchors a target end on the named source handle",
        );

        // A missing id on a handled node resolves nowhere, so neither
        // paint nor a reconnect dot draws there.
        assert_eq!(
            resolve_endpoint_handle(
                &registry,
                "n",
                HandleKind::Source,
                Some("nope"),
                ConnectionMode::Loose,
            ),
            None,
            "an unknown id on a handled node resolves nowhere",
        );
        assert!(registry.has_any_handle("n"), "node n has handles");
        assert!(
            !registry.has_any_handle("ghost"),
            "an unhandled node has no handles",
        );

        // A node with no handles at all takes the synthetic midpoint
        // handle, at its declared side when it carries one.
        let bounds = Rect {
            x: 100.0,
            y: 50.0,
            width: 150.0,
            height: 56.0,
        };
        let fallback = synthetic_handle("ghost", HandleKind::Target, None, bounds, None);

        assert_eq!(fallback.position, FlowPosition::Left);
        assert_eq!(
            fallback.rect,
            Rect {
                x: 100.0,
                y: 78.0,
                width: 0.0,
                height: 0.0
            },
            "the synthetic box is zero-size at the painted fallback midpoint",
        );

        let declared = synthetic_handle(
            "ghost",
            HandleKind::Source,
            Some("missing"),
            bounds,
            Some(FlowPosition::Bottom),
        );

        assert_eq!(declared.position, FlowPosition::Bottom);
        assert_eq!(
            declared.rect,
            Rect {
                x: 175.0,
                y: 106.0,
                width: 0.0,
                height: 0.0
            },
            "a declared side also anchors zero-size at its midpoint",
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one parity table over every eligibility case reads clearest together"
    )]
    fn a_reconnect_endpoint_mirrors_paint_eligibility() {
        let registry = HandleRegistry::default();
        let bounds = Rect {
            x: 100.0,
            y: 50.0,
            width: 150.0,
            height: 56.0,
        };
        let out = RegisteredHandle {
            id: Some("out".to_owned()),
            ..handle("n", HandleKind::Source, 10.0, 0.0)
        };

        registry.insert(
            handle_key("n", HandleKind::Source, Some("out")),
            entry(&out),
        );

        // An eligible handle resolves the dot at the handle itself.
        assert_eq!(
            resolve_reconnect_endpoint(
                &registry,
                "n",
                HandleKind::Source,
                Some("out"),
                ConnectionMode::Strict,
                || Some(bounds),
                || None,
            ),
            Some(out),
            "an eligible source id resolves its registered handle",
        );

        // A handled node with no eligible handle resolves nowhere: paint
        // draws no edge there, so no reconnect dot either.
        assert_eq!(
            resolve_reconnect_endpoint(
                &registry,
                "n",
                HandleKind::Source,
                Some("nope"),
                ConnectionMode::Strict,
                || Some(bounds),
                || None,
            ),
            None,
            "an unknown id on a handled node shows no reconnect dot",
        );
        assert_eq!(
            resolve_reconnect_endpoint(
                &registry,
                "n",
                HandleKind::Target,
                Some("out"),
                ConnectionMode::Strict,
                || Some(bounds),
                || None,
            ),
            None,
            "strict mode never anchors a target end on a source handle, so no dot either",
        );
        // Loose mode anchors a target end on the named source handle,
        // keeping the requested end's kind for the edge's direction.
        assert_eq!(
            resolve_reconnect_endpoint(
                &registry,
                "n",
                HandleKind::Target,
                Some("out"),
                ConnectionMode::Loose,
                || Some(bounds),
                || None,
            ),
            Some(RegisteredHandle {
                id: Some("out".to_owned()),
                kind: HandleKind::Target,
                ..handle("n", HandleKind::Source, 10.0, 0.0)
            }),
            "loose mode anchors a target end on the named source handle",
        );

        // A node with no handles at all keeps the synthetic midpoint dot
        // paint falls back to, at its declared side when it carries one.
        assert_eq!(
            resolve_reconnect_endpoint(
                &registry,
                "ghost",
                HandleKind::Target,
                None,
                ConnectionMode::Strict,
                || Some(bounds),
                || None,
            ),
            Some(synthetic_handle(
                "ghost",
                HandleKind::Target,
                None,
                bounds,
                None,
            )),
            "a handle-less node keeps the synthetic target-left dot",
        );
        assert_eq!(
            resolve_reconnect_endpoint(
                &registry,
                "ghost",
                HandleKind::Source,
                None,
                ConnectionMode::Strict,
                || Some(bounds),
                || Some(FlowPosition::Bottom),
            ),
            Some(synthetic_handle(
                "ghost",
                HandleKind::Source,
                None,
                bounds,
                Some(FlowPosition::Bottom),
            )),
            "a declared side wins over the default in the synthetic fallback",
        );

        // A culled node's retired handle keeps the dot where paint anchors.
        let retired = measured_entry(
            "b",
            HandleKind::Target,
            Some("in"),
            bounds,
            FlowPosition::Left,
            0.0,
        );
        let dead_key = handle_key("b", HandleKind::Target, Some("in"));

        registry.insert(dead_key.clone(), retired.clone());
        registry.retire(&dead_key);

        assert_eq!(
            resolve_reconnect_endpoint(
                &registry,
                "b",
                HandleKind::Target,
                Some("in"),
                ConnectionMode::Strict,
                || Some(bounds),
                || None,
            ),
            Some(retired.handle),
            "a retired handle resolves dead at unchanged bounds",
        );

        // An unknown node has no bounds to anchor on, so nowhere.
        assert_eq!(
            resolve_reconnect_endpoint(
                &registry,
                "ghost",
                HandleKind::Target,
                None,
                ConnectionMode::Strict,
                || None,
                || None,
            ),
            None,
            "a node without bounds resolves no reconnect dot",
        );
    }

    #[test]
    fn synthetic_fallback_anchor_equals_the_painted_midpoint() {
        let bounds = Rect {
            x: 100.0,
            y: 50.0,
            width: 150.0,
            height: 56.0,
        };

        for (kind, side) in [
            (HandleKind::Source, FlowPosition::Right),
            (HandleKind::Target, FlowPosition::Left),
        ] {
            let synthetic = synthetic_handle("ghost", kind, None, bounds, None);

            assert_eq!(
                crate::core::hit::handle_anchor(&synthetic),
                bounds.side_midpoint(side),
                "the synthetic anchor coincides with the painted midpoint",
            );
        }
    }

    #[test]
    fn end_is_the_snap_anchor_when_snapped_and_the_pointer_otherwise() {
        let pointer = Point { x: 10.0, y: 20.0 };
        let snap = Point { x: 13.0, y: 17.0 };

        assert_eq!(
            LiveConnection {
                valid: true,
                pointer,
                snap: Some(snap),
            }
            .end(),
            snap,
            "a snapped line ends exactly on the locked target's anchor",
        );
        assert_eq!(
            LiveConnection {
                valid: true,
                pointer,
                snap: None,
            }
            .end(),
            pointer,
            "an unsnapped line ends at the pointer",
        );
    }

    /// A handle box whose center is `(x, y)`.
    fn handle(node: &str, kind: HandleKind, x: f64, y: f64) -> RegisteredHandle {
        RegisteredHandle {
            node_id: node.to_owned(),
            id: None,
            kind,
            position: FlowPosition::Right,
            rect: Rect {
                x,
                y,
                width: 0.0,
                height: 0.0,
            },
        }
    }

    /// A connectable entry around `handle`.
    fn entry(handle: &RegisteredHandle) -> RegisteredEntry {
        RegisteredEntry {
            handle: handle.clone(),
            node_bounds: Rect::default(),
            rule: None,
            connectable: true,
            connectable_start: true,
            connectable_end: true,
        }
    }

    #[test]
    fn the_validation_context_leaves_out_the_reconnected_edge() {
        let nodes = [
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 0.0, 0.0, "B"),
        ];
        let edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        let edges = [edge.clone()];
        let from = handle("a", HandleKind::Source, 0.0, 0.0);

        let live = ConnectionValidation::new(&nodes, &edges, &from, None);

        assert!(
            live.graph.creates_cycle("b", "a"),
            "the live edge closes a cycle",
        );
        assert_eq!(
            live.connections, 1,
            "the live edge counts for the start handle",
        );

        let replacing = ConnectionValidation::new(&nodes, &edges, &from, Some(&edge));

        assert!(
            !replacing.graph.creates_cycle("b", "a"),
            "the edge being replaced is not in the graph",
        );
        assert_eq!(
            replacing.connections, 0,
            "the edge being replaced does not count",
        );
    }

    #[test]
    fn pan_activation_applies_the_threshold() {
        let activation = pan_activation(20.0);
        assert_eq!(activation.active_offset_x, Some(px(20.0)));
        assert_eq!(activation.active_offset_y, Some(px(20.0)));

        let fallback = pan_activation(-1.0);
        assert_eq!(fallback.active_offset_x, Some(px(1.0)));
        assert_eq!(fallback.active_offset_y, Some(px(1.0)));

        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.5] {
            assert_eq!(pan_activation(bad).active_offset_x, Some(px(1.0)));
        }

        assert_eq!(pan_activation(0.0).active_offset_x, Some(px(0.0)));
        assert_eq!(pan_activation(1e300).active_offset_x, Some(px(f32::MAX)));
    }
}
