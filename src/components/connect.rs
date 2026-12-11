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

use nsh_core::prelude::*;

use crate::bridge::{
    ConnectEndEvent, ConnectStartEvent, Connection, ConnectionRule, EdgeRender, HandleType,
    NodeRender, ReconnectEndEvent, ReconnectEvent, ReconnectStartEvent,
};
use crate::components::flow_view::NshFlowViewEvent;
use crate::components::flow_view::placement::PlacedNodes;
use crate::core::edges::FlowPosition;
use crate::core::hit::{
    ConnectionRule as CoreConnectionRule, EdgeGraph, HandleKind, RegisteredHandle,
    connection_valid_in, handle_anchor, normalized_handle, same_handle,
};
use crate::core::viewport::{Point, Rect, Viewport};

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

    /// The handle's narrowing rule, `ANDed` with the view's rule.
    pub rule: Option<CoreConnectionRule>,

    /// Whether the handle participates in connections at all.
    pub connectable: bool,

    /// Whether a gesture may start here.
    pub connectable_start: bool,

    /// Whether a gesture may drop here.
    pub connectable_end: bool,
}

/// The view's handle registry, keyed by node, kind, and handle id.
#[derive(Clone, Default)]
pub(crate) struct HandleRegistry {
    handles: Rc<RefCell<BTreeMap<String, RegisteredEntry>>>,

    /// Every key in first-registration order, so an id-less lookup can take
    /// the first registered handle the way the reference takes the first
    /// handle in a node's bounds. The map alone is key-ordered, not
    /// registration-ordered.
    order: Rc<RefCell<Vec<String>>>,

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
            order: Rc::new(RefCell::new(Vec::new())),
            version: Some(version),
        }
    }

    /// The signal bumped when a handle box changes, when the view has one.
    pub(crate) fn version(&self) -> Option<Signal<u64>> {
        self.version
    }

    /// Registers or replaces one handle, waking the version when it changed.
    ///
    /// A first registration appends the key to the registration order; a
    /// replacement keeps its place, so the first-registered handle stays
    /// first until it unregisters.
    pub(crate) fn insert(&self, key: String, entry: RegisteredEntry) {
        let first_registration = {
            let mut handles = self.handles.borrow_mut();

            if handles.get(&key) == Some(&entry) {
                return;
            }

            let first = !handles.contains_key(&key);

            handles.insert(key.clone(), entry);
            first
        };

        if first_registration {
            self.order.borrow_mut().push(key);
        }

        if let Some(version) = self.version {
            version.update(|value| *value += 1);
        }
    }

    /// Removes one handle, waking the version when one was present.
    pub(crate) fn remove(&self, key: &str) {
        let removed = self.handles.borrow_mut().remove(key).is_some();

        if removed {
            self.order
                .borrow_mut()
                .retain(|candidate| candidate.as_str() != key);
        }

        if removed && let Some(version) = self.version {
            version.update(|value| *value += 1);
        }
    }

    /// Every registered handle in stable key order.
    pub(crate) fn handles(&self) -> Vec<RegisteredHandle> {
        self.handles
            .borrow()
            .values()
            .map(|entry| entry.handle.clone())
            .collect()
    }

    /// Whether `point` lies within the touch slop of any accepted handle.
    pub(crate) fn any_in_slop(
        &self,
        point: Point,
        mut accept: impl FnMut(&RegisteredEntry) -> bool,
    ) -> bool {
        const HANDLE_SLOP: f64 = 19.0;

        let handles = self.handles.borrow();

        handles.values().any(|entry| {
            if !accept(entry) {
                return false;
            }

            let rect = entry.handle.rect;

            point.x >= rect.x - HANDLE_SLOP
                && point.x <= rect.x + rect.width + HANDLE_SLOP
                && point.y >= rect.y - HANDLE_SLOP
                && point.y <= rect.y + rect.height + HANDLE_SLOP
        })
    }

    /// The entry nearest `point` within `radius`, excluding `from`.
    ///
    /// Searches the registered entries in place and copies only the winner, so
    /// a pointer move during a connection does not clone the whole registry.
    fn closest_entry(
        &self,
        point: Point,
        radius: f64,
        from: &RegisteredHandle,
    ) -> Option<RegisteredEntry> {
        let handles = self.handles.borrow();
        let closest = crate::core::hit::closest_handle_in(
            point,
            radius,
            handles.values().map(|entry| &entry.handle),
            from,
        )?;

        handles
            .values()
            .find(|entry| same_handle(&entry.handle, closest))
            .cloned()
    }

    /// The entry for one handle, when registered.
    fn find(&self, node: &str, kind: HandleKind, id: Option<&str>) -> Option<RegisteredEntry> {
        self.handles
            .borrow()
            .get(&handle_key(node, kind, id))
            .cloned()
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
    /// This scans the registry values; the scan is over nothing — and so
    /// free — while no handle is registered.
    pub(crate) fn has_any_handle(&self, node: &str) -> bool {
        self.handles
            .borrow()
            .values()
            .any(|entry| entry.handle.node_id == node)
    }

    /// The first registered handle for `node` and `kind`, in registration
    /// order, when one exists.
    pub(crate) fn first_handle(&self, node: &str, kind: HandleKind) -> Option<RegisteredHandle> {
        let order = self.order.borrow();
        let handles = self.handles.borrow();

        order
            .iter()
            .filter_map(|key| handles.get(key))
            .map(|entry| &entry.handle)
            .find(|handle| handle.node_id == node && handle.kind == kind)
            .cloned()
    }
}

/// A handle a gesture started at.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ActiveConnection {
    /// The fixed end of the line.
    pub from: RegisteredHandle,

    /// The flow point the pointer went down at; the line's far end is this
    /// point plus the gesture's offset.
    pub start: Point,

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
    viewport: Signal<Viewport>,

    /// The view's connection rule prop, read live at each validation so a
    /// runtime rule change reaches gestures as it reaches rendering.
    rule_prop: Prop<Option<ConnectionRule>>,
    radius: f64,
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
    pub viewport: Signal<Viewport>,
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
            rule_prop: parts.rule_prop,
            radius: parts.radius.unwrap_or(DEFAULT_CONNECTION_RADIUS),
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

    /// Whether a press arms and completes connections.
    pub(crate) fn connect_on_click(&self) -> bool {
        self.0.connect_on_click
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

        let nodes = self.0.nodes.get_untracked();
        let edges = self.0.edges.get_untracked();
        let validation = ConnectionValidation::new(&nodes, &edges, &from, reconnect);

        self.0.state.set(Some(ActiveConnection {
            from: from.clone(),
            start,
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
        self.begin(from, start, reconnect, false);

        if self.0.state.get_untracked().is_some() {
            (self.0.auto_pan_start)(origin, start);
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
        self.begin(entry.handle.clone(), start, None, true);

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
            active.start,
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
                    position: point,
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
        let entry = self
            .0
            .registry
            .closest_entry(point, self.0.radius, &active.from)?;

        if !self.node_connectable(&active.from.node_id)
            || !self.node_connectable(&entry.handle.node_id)
        {
            return None;
        }

        if !entry.connectable || !entry.connectable_end {
            return None;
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
        .then_some(entry)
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
                    position: point,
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
        self.0.state.set(None);
    }

    /// The registered entry for a reconnect endpoint, or a synthetic one at
    /// the node's side midpoint when the view never registered it.
    pub(crate) fn reconnect_endpoint(
        &self,
        node: &str,
        kind: HandleKind,
        id: Option<&str>,
    ) -> Option<RegisteredHandle> {
        if let Some(entry) = self.0.registry.find(node, kind, id) {
            return Some(entry.handle);
        }

        let bounds = self.node_bounds_untracked(node)?;
        let side = match kind {
            HandleKind::Source => FlowPosition::Right,
            HandleKind::Target => FlowPosition::Left,
        };

        Some(RegisteredHandle {
            node_id: node.to_owned(),
            id: id.map(str::to_owned),
            kind,
            position: side,
            rect: handle_rect(bounds, side, 0.0, HANDLE_DOT),
        })
    }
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

/// The flow point a connection gesture ends at.
///
/// The screen translation is measured from the gesture's start, so the
/// auto-pan the view applied under the pointer comes out of it, and the
/// zoom turns the rest into flow points.
fn connection_end_point(start: Point, screen: (f32, f32), pan: Point, zoom: f64) -> Point {
    let zoom = if zoom.is_finite() && zoom > 0.0 {
        zoom
    } else {
        1.0
    };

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
    fn registration_order_survives_replacement_and_tracks_reregistration() {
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

        // Removing the first handle promotes the second; re-registering
        // the first appends it behind.
        registry.remove(&first_key);

        assert_eq!(
            registry.first_handle("a", HandleKind::Source),
            Some(second.clone()),
            "the second handle becomes first once the first unregisters",
        );

        registry.insert(first_key, entry(&first));

        assert_eq!(
            registry.first_handle("a", HandleKind::Source),
            Some(second),
            "a re-registered handle joins the back of the order",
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
