//! Connection machinery shared by `FlowView` and `Handle`.
//!
//! The view publishes one [`ConnectionContext`] to its whole subtree. A
//! handle registers its measured box here, starts and ends gestures here, and
//! reads the in-progress state for its visual bindings. Drop resolution is a
//! single pure evaluation at release, never a per-move callback.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::bridge::{
    ConnectEndEvent, ConnectStartEvent, ConnectionRule, FlowConnection, FlowEdgeRender,
    FlowNodeRender, HandleSide, HandleType, Point, ReconnectEndEvent, ReconnectEvent,
};
use crate::components::flow_view::FlowViewEvent;
use crate::core::edges::FlowPosition;
use crate::core::hit::{
    ConnectionRule as CoreConnectionRule, HandleKind, RegisteredHandle, connection_valid,
    get_closest_handle,
};
use crate::core::viewport::{FlowPoint, FlowRect, FlowViewport};

/// The reference implementation's default connection radius in points.
pub(crate) const DEFAULT_CONNECTION_RADIUS: f64 = 20.0;

/// The reference implementation's default reconnect radius in points.
pub(crate) const DEFAULT_RECONNECT_RADIUS: f64 = 10.0;

/// The diameter of a handle dot in flow points.
pub(crate) const HANDLE_DOT: f64 = 6.0;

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
}

impl std::fmt::Debug for HandleRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HandleRegistry")
            .field("handles", &self.handles.borrow().len())
            .finish()
    }
}

impl HandleRegistry {
    /// Registers or replaces one handle.
    pub(crate) fn insert(&self, key: String, entry: RegisteredEntry) {
        self.handles.borrow_mut().insert(key, entry);
    }

    /// Removes one handle.
    pub(crate) fn remove(&self, key: &str) {
        self.handles.borrow_mut().remove(key);
    }

    /// Every registered handle in stable key order.
    pub(crate) fn handles(&self) -> Vec<RegisteredHandle> {
        self.handles
            .borrow()
            .values()
            .map(|entry| entry.handle.clone())
            .collect()
    }

    /// Every entry in stable key order.
    fn entries(&self) -> Vec<RegisteredEntry> {
        self.handles.borrow().values().cloned().collect()
    }

    /// The entry for one handle, when registered.
    fn find(&self, node: &str, kind: HandleKind, id: Option<&str>) -> Option<RegisteredEntry> {
        self.handles
            .borrow()
            .get(&handle_key(node, kind, id))
            .cloned()
    }
}

/// The registry key of a handle.
pub(crate) fn handle_key(node: &str, kind: HandleKind, id: Option<&str>) -> String {
    format!(
        "{node}\u{1f}{}\u{1f}{}",
        kind_tag(kind),
        id.unwrap_or_default()
    )
}

/// A stable text form of the handle kind.
pub(crate) fn kind_tag(kind: HandleKind) -> &'static str {
    match kind {
        HandleKind::Source => "source",
        HandleKind::Target => "target",
    }
}

/// The core handle kind of a bridge [`HandleType`].
pub(crate) fn core_kind(kind: HandleType) -> HandleKind {
    match kind {
        HandleType::Source => HandleKind::Source,
        HandleType::Target => HandleKind::Target,
    }
}

/// The bridge handle kind of a core [`HandleKind`].
pub(crate) fn bridge_kind(kind: HandleKind) -> HandleType {
    match kind {
        HandleKind::Source => HandleType::Source,
        HandleKind::Target => HandleType::Target,
    }
}

/// The core node side of a bridge [`HandleSide`].
pub(crate) fn core_side(side: HandleSide) -> FlowPosition {
    match side {
        HandleSide::Left => FlowPosition::Left,
        HandleSide::Right => FlowPosition::Right,
        HandleSide::Top => FlowPosition::Top,
        HandleSide::Bottom => FlowPosition::Bottom,
    }
}

/// The box of a handle anchored at its node's side midpoint.
pub(crate) fn handle_rect(bounds: FlowRect, side: FlowPosition) -> FlowRect {
    let half = HANDLE_DOT * 0.5;
    let (x, y) = match side {
        FlowPosition::Left => (bounds.x, bounds.y + bounds.height * 0.5),
        FlowPosition::Right => (bounds.x + bounds.width, bounds.y + bounds.height * 0.5),
        FlowPosition::Top => (bounds.x + bounds.width * 0.5, bounds.y),
        FlowPosition::Bottom => (bounds.x + bounds.width * 0.5, bounds.y + bounds.height),
    };

    FlowRect {
        x: x - half,
        y: y - half,
        width: HANDLE_DOT,
        height: HANDLE_DOT,
    }
}

/// A handle a gesture started at.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ActiveConnection {
    /// The fixed end of the line.
    pub from: RegisteredHandle,

    /// The flow point the pointer went down at; the line's far end is this
    /// point plus the gesture's offset.
    pub start: FlowPoint,

    /// The edge being reconnected, when the gesture moves one end of it.
    pub reconnect: Option<FlowEdgeRender>,

    /// Whether the gesture was armed with a press rather than a drag.
    pub click: bool,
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
    nodes: Signal<Vec<FlowNodeRender>>,
    edges: Signal<Vec<FlowEdgeRender>>,
    viewport: Signal<FlowViewport>,
    rule: CoreConnectionRule,
    radius: f64,
    connect_on_click: bool,
    input_allowed: Rc<dyn Fn() -> bool>,
    emit: Rc<dyn Fn(FlowViewEvent)>,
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
pub(crate) struct ConnectionParts<'a> {
    pub registry: HandleRegistry,
    pub conn_x: AnimatedValue,
    pub conn_y: AnimatedValue,
    pub state: Signal<Option<ActiveConnection>>,
    pub nodes: Signal<Vec<FlowNodeRender>>,
    pub edges: Signal<Vec<FlowEdgeRender>>,
    pub viewport: Signal<FlowViewport>,
    pub rule: &'a ConnectionRule,
    pub radius: Option<f64>,
    pub connect_on_click: bool,
    pub input_allowed: Rc<dyn Fn() -> bool>,
    pub emit: Rc<dyn Fn(FlowViewEvent)>,
}

impl ConnectionContext {
    /// Builds the context the view provides.
    pub(crate) fn new(parts: ConnectionParts<'_>) -> Self {
        Self(Rc::new(ConnectionInner {
            registry: parts.registry,
            conn_x: parts.conn_x,
            conn_y: parts.conn_y,
            state: parts.state,
            nodes: parts.nodes,
            edges: parts.edges,
            viewport: parts.viewport,
            rule: parts.rule.to_core(),
            radius: parts.radius.unwrap_or(DEFAULT_CONNECTION_RADIUS),
            connect_on_click: parts.connect_on_click,
            input_allowed: parts.input_allowed,
            emit: parts.emit,
        }))
    }

    /// The shared handle registry.
    pub(crate) fn registry(&self) -> &HandleRegistry {
        &self.0.registry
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
    pub(crate) fn node_bounds(&self, node: &str) -> Option<FlowRect> {
        self.0
            .nodes
            .get()
            .iter()
            .find(|candidate| candidate.id == node)
            .map(crate::bridge::node_bounds)
    }

    /// The flow-space bounds of a node, without tracking the node list.
    pub(crate) fn node_bounds_untracked(&self, node: &str) -> Option<FlowRect> {
        self.0
            .nodes
            .get_untracked()
            .iter()
            .find(|candidate| candidate.id == node)
            .map(crate::bridge::node_bounds)
    }

    /// The current zoom.
    pub(crate) fn zoom(&self) -> f64 {
        self.0.viewport.get_untracked().zoom
    }

    /// Starts a connection from `from`.
    pub(crate) fn begin(
        &self,
        from: RegisteredHandle,
        start: FlowPoint,
        reconnect: Option<&FlowEdgeRender>,
        click: bool,
    ) {
        // The gate holds here too, not only in the callers' press handlers.
        if !self.input_allowed() {
            return;
        }

        self.0.conn_x.set(0.0);
        self.0.conn_y.set(0.0);
        self.0.state.set(Some(ActiveConnection {
            from: from.clone(),
            start,
            reconnect: reconnect.cloned(),
            click,
        }));

        if reconnect.is_none() {
            (self.0.emit)(FlowViewEvent::ConnectStart(ConnectStartEvent {
                node: from.node_id,
                handle: from.id,
                kind: bridge_kind(from.kind),
            }));
        }
    }

    /// Handles a press on a handle when `connect_on_click` is on.
    pub(crate) fn press(&self, entry: &RegisteredEntry) {
        if !self.input_allowed()
            || !self.0.connect_on_click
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
    }

    /// Finishes a pan gesture at the pointer's flow point.
    pub(crate) fn finish_pan(&self, screen_x: f32, screen_y: f32) {
        let Some(active) = self.0.state.get_untracked() else {
            return;
        };

        let zoom = self.zoom();
        let point = FlowPoint {
            x: active.start.x + f64::from(screen_x) / zoom,
            y: active.start.y + f64::from(screen_y) / zoom,
        };

        self.finish(point);
    }

    /// Aborts the gesture, reporting an empty end at its start point.
    ///
    /// The platform cancels a pan when it is interrupted or another gesture
    /// takes over; a cancelled connection must not resolve into an edge.
    pub(crate) fn cancel_pan(&self) {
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
    pub(crate) fn press_outside(&self, flow: FlowPoint) {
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
    pub(crate) fn point_on_handle(&self, flow: FlowPoint) -> bool {
        const HANDLE_SLOP: f64 = 19.0;

        self.0.registry.handles().iter().any(|handle| {
            let rect = handle.rect;
            flow.x >= rect.x - HANDLE_SLOP
                && flow.x <= rect.x + rect.width + HANDLE_SLOP
                && flow.y >= rect.y - HANDLE_SLOP
                && flow.y <= rect.y + rect.height + HANDLE_SLOP
        })
    }

    /// Whether `flow` lies inside any node's drawn box.
    pub(crate) fn point_on_node(&self, flow: FlowPoint) -> bool {
        self.0.nodes.get_untracked().iter().any(|node| {
            let rect = crate::bridge::node_bounds(node);
            flow.x >= rect.x
                && flow.x <= rect.x + rect.width
                && flow.y >= rect.y
                && flow.y <= rect.y + rect.height
        })
    }

    /// Cancels the gesture, reporting an empty end at `point`.
    fn cancel_at(&self, point: FlowPoint) {
        let Some(active) = self.0.state.get_untracked() else {
            return;
        };

        if let Some(edge) = active.reconnect {
            (self.0.emit)(FlowViewEvent::ReconnectEnd(ReconnectEndEvent {
                edge,
                connection: None,
            }));
        } else {
            (self.0.emit)(FlowViewEvent::ConnectEnd(ConnectEndEvent {
                connection: None,
                position: Point::from(point),
            }));
        }

        self.clear();
    }

    /// Resolves the gesture at a flow point: validates, emits, and clears.
    fn finish(&self, point: FlowPoint) {
        let Some(active) = self.0.state.get_untracked() else {
            return;
        };

        let entries = self.0.registry.entries();
        let handles: Vec<RegisteredHandle> =
            entries.iter().map(|entry| entry.handle.clone()).collect();

        let target =
            get_closest_handle(point, self.0.radius, &handles, &active.from).and_then(|closest| {
                entries
                    .iter()
                    .find(|entry| same_handle(&entry.handle, closest))
            });

        let accepted = target.and_then(|entry| {
            if !entry.connectable || !entry.connectable_end {
                return None;
            }

            let nodes = self.0.nodes.get_untracked();
            let kind_of = |node: &str| {
                nodes
                    .iter()
                    .find(|candidate| candidate.id == node)
                    .and_then(|candidate| candidate.kind.as_deref())
            };
            let edges = self.0.edges.get_untracked();
            let pairs: Vec<(&str, &str)> = edges
                .iter()
                .map(|edge| (edge.source.as_str(), edge.target.as_str()))
                .collect();
            let connections = connections_from(
                &active.from,
                &edges,
                active.reconnect.as_ref().map(|edge| edge.id.as_str()),
            );

            connection_valid(
                &self.0.rule,
                entry.rule.as_ref(),
                &active.from,
                &entry.handle,
                kind_of(&active.from.node_id),
                kind_of(&entry.handle.node_id),
                &pairs,
                connections,
            )
            .then(|| connection_for(&active.from, &entry.handle))
        });

        if let Some(connection) = &accepted {
            if let Some(edge) = &active.reconnect {
                (self.0.emit)(FlowViewEvent::Reconnect(ReconnectEvent {
                    edge: edge.clone(),
                    connection: connection.clone(),
                }));
            } else {
                (self.0.emit)(FlowViewEvent::Connect(connection.clone()));
            }
        }

        if let Some(edge) = active.reconnect {
            (self.0.emit)(FlowViewEvent::ReconnectEnd(ReconnectEndEvent {
                edge,
                connection: accepted,
            }));
        } else {
            (self.0.emit)(FlowViewEvent::ConnectEnd(ConnectEndEvent {
                connection: accepted,
                position: Point::from(point),
            }));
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
            rect: handle_rect(bounds, side),
        })
    }
}

/// The connection an accepted pair asks for.
fn connection_for(from: &RegisteredHandle, to: &RegisteredHandle) -> FlowConnection {
    if from.kind == HandleKind::Source {
        FlowConnection {
            source: from.node_id.clone(),
            source_handle: from.id.clone(),
            target: to.node_id.clone(),
            target_handle: to.id.clone(),
        }
    } else {
        FlowConnection {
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
    edges: &[FlowEdgeRender],
    excluding: Option<&str>,
) -> usize {
    edges
        .iter()
        .filter(|edge| excluding != Some(edge.id.as_str()))
        .filter(|edge| match from.kind {
            HandleKind::Source => {
                edge.source == from.node_id
                    && normalized(edge.source_handle.as_deref()) == normalized(from.id.as_deref())
            }
            HandleKind::Target => {
                edge.target == from.node_id
                    && normalized(edge.target_handle.as_deref()) == normalized(from.id.as_deref())
            }
        })
        .count()
}

/// Whether two registrations name the same handle.
pub(crate) fn same_handle(a: &RegisteredHandle, b: &RegisteredHandle) -> bool {
    a.node_id == b.node_id && a.kind == b.kind && a.id == b.id
}

/// An absent or empty handle id is the same value, as in the controller.
fn normalized(handle: Option<&str>) -> Option<&str> {
    handle.filter(|value| !value.is_empty())
}
