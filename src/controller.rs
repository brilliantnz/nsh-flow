//! The `Controller` class and the `Geometry` module.
//!
//! A controller owns a flow graph's canonical state as plain Rust fields and
//! reports changes through listeners. Synchronous class members run outside
//! the engine's reactive runtime, so a controller owns no signals; a view or
//! an app mirrors its state into signals through the `on_*` listeners.
//!
//! The mutation methods build the same [`NodeChange`] and [`EdgeChange`]
//! values every other path uses and apply them with the core's change
//! batches, so the controller never reimplements the reference's update
//! semantics.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use nsh_core::JsonValue;
use nsh_core::element::{Arg, CallbackArgs, JsHost, JsIn, JsOwned, PropError, Ret, TsTypes};
use nsh_core::prelude::*;

use crate::bridge::{
    Connection, ControllerConfig, ControllerEdge, ControllerEdgePatch, ControllerEdgeUpdate,
    ControllerNode, ControllerNodePatch, ControllerNodeUpdate, DefaultEdgeOptions, Deletion,
    EdgeIdFormat, Extent, FitViewOptions, NodeConnection, Point, ReconnectOptions, Rect, Snapshot,
    Viewport,
};
use crate::core::changes::{
    EdgeChange, NodeChange, PatchField, apply_edge_changes_owned, apply_node_changes_owned,
};
use crate::core::elements::{Edge, ElementData, Node, Size};
use crate::core::graph::{
    IntersectionMode, get_nodes_bounds as collect_nodes_bounds, get_nodes_bounds_for_ids,
    intersecting_positions, placed_boxes, rects_intersect,
};
use crate::core::hit::normalized_handle;
use crate::core::subflows::{PlacementNode, absolute_box_of, absolute_boxes, children_index};
use crate::core::viewport::{
    DEFAULT_MAX_ZOOM, DEFAULT_MIN_ZOOM, Point as CorePoint, Rect as CoreRect,
    Viewport as CoreViewport, ZOOM_STEP, ZoomRange, constrain_viewport, fit_padding,
    fit_zoom_range, get_viewport_for_bounds,
};

/// The zoom step of `zoom_in` and `zoom_out`, matching the reference's
/// `scaleBy(1.2)` and `scaleBy(1 / 1.2)`.
/// A viewport operation queued before the view reported its size.
///
/// Only the last operation is kept: applying every earlier one would be
/// invisible, and a queued fit must use the nodes as they are when the size
/// arrives.
#[derive(Clone)]
enum PendingViewport {
    /// Set an explicit viewport.
    Set(CoreViewport),

    /// Center a flow point, with an optional zoom.
    Center { x: f64, y: f64, zoom: Option<f64> },

    /// Zoom in one step around the view center.
    ZoomIn,

    /// Zoom out one step around the view center.
    ZoomOut,

    /// Zoom to a target around the view center.
    ZoomTo(f64),

    /// Fit the current nodes with the given options.
    FitView { options: Option<FitViewOptions> },

    /// Fit a rectangle with the given padding.
    FitBounds {
        bounds: CoreRect,
        padding: Option<f64>,
    },
}

/// Prefix of the id a connection without one gets.
const EDGE_ID_PREFIX: &str = "nshf-edge__";

/// A listener list shared with the [`Stop`] values that remove entries.
type Listeners<T> = Rc<RefCell<Vec<(u64, Callback<T>)>>>;

/// A Rust listener of controller state: a closure run on the spot.
type NativeListener<T> = Rc<dyn Fn(&T)>;

/// A Rust listener list: the native counterpart of [`Listeners`], for a
/// component that runs in Rust on any host and cannot make a JS [`Callback`].
type NativeListeners<T> = Rc<RefCell<Vec<(u64, NativeListener<T>)>>>;

/// The next id handed to a listener; ids only need to be unique per list.
static NEXT_LISTENER_ID: AtomicU64 = AtomicU64::new(1);

/// Returns a fresh listener id.
fn next_listener_id() -> u64 {
    NEXT_LISTENER_ID.fetch_add(1, Ordering::Relaxed)
}

/// Creates an empty listener list.
fn new_listeners<T>() -> Listeners<T> {
    Rc::new(RefCell::new(Vec::new()))
}

/// Validates a pair of optional zoom bounds, defaulting each one on its own
/// the way the reference defaults `minZoom` and `maxZoom`, and falling back
/// to the whole default range when the pair is invalid.
fn zoom_limits(min_zoom: Option<f64>, max_zoom: Option<f64>) -> ZoomRange {
    let min = min_zoom.unwrap_or(DEFAULT_MIN_ZOOM);
    let max = max_zoom.unwrap_or(DEFAULT_MAX_ZOOM);

    ZoomRange::try_new(min, max).unwrap_or_default()
}

/// The intersection mode a `partially` flag asks for.
fn intersection_mode(partially: bool) -> IntersectionMode {
    if partially {
        IntersectionMode::Partial
    } else {
        IntersectionMode::Contained
    }
}

/// Adds a listener and returns the [`Stop`] that removes it.
///
/// The stop holds the list weakly, so stopping after the controller is gone
/// does nothing instead of panicking.
// `Callback` has no public constructor from a Rust closure (it wraps a JS
// function), so listener firing is exercised by the TSX tests.
fn add_listener<T: 'static>(listeners: &Listeners<T>, listener: Callback<T>) -> Stop {
    let id = next_listener_id();

    // A listener is only ever added outside a notification, so the failed
    // borrow this `try_` guards against is unreachable.
    if let Ok(mut list) = listeners.try_borrow_mut() {
        list.push((id, listener));
    }

    let weak = Rc::downgrade(listeners);
    Stop::new(move || {
        let Some(listeners) = weak.upgrade() else {
            return;
        };
        let Ok(mut list) = listeners.try_borrow_mut() else {
            return;
        };
        list.retain(|(listener_id, _)| *listener_id != id);
    })
}

/// Creates an empty Rust listener list.
fn new_native<T: ?Sized + 'static>() -> NativeListeners<T> {
    Rc::new(RefCell::new(Vec::new()))
}

/// Adds a Rust listener and returns the [`Stop`] that removes it.
///
/// The stop holds the list weakly, so dropping it after the controller is
/// gone does nothing instead of panicking.
fn add_native<T: ?Sized + 'static>(
    listeners: &NativeListeners<T>,
    listener: Rc<dyn Fn(&T)>,
) -> Stop {
    let id = next_listener_id();

    // A listener is only ever added outside a notification, so the failed
    // borrow this `try_` guards against is unreachable.
    let mut list = listeners
        .try_borrow_mut()
        .expect("native listeners are not borrowed while adding");
    list.push((id, listener));
    drop(list);

    let weak = Rc::downgrade(listeners);

    Stop::new(move || {
        let Some(listeners) = weak.upgrade() else {
            return;
        };
        let Ok(mut list) = listeners.try_borrow_mut() else {
            return;
        };
        list.retain(|(listener_id, _)| *listener_id != id);
    })
}

/// Calls every Rust listener in `listeners` with `value`.
///
/// Native listeners run on the spot, outside the reactive runtime when the
/// call comes from JavaScript: they must only store state and wake, never
/// write signals directly (see `Wake` in `components/flow_view.rs`).
fn notify_native<T: ?Sized>(listeners: &NativeListeners<T>, value: &T) {
    // The list is never borrowed while notifying: a listener stores and
    // wakes only, and the task that writes signals runs later.
    let callbacks: Vec<NativeListener<T>> = {
        let list = listeners
            .try_borrow()
            .expect("native listeners are not borrowed while notifying");
        list.iter()
            .map(|(_, callback)| Rc::clone(callback))
            .collect()
    };

    for callback in callbacks {
        callback(value);
    }
}

/// Posts `value` to every listener in `listeners`.
///
/// Listener callbacks are called in the next JS turn, the way platform
/// listeners outside a synchronous call are.
fn notify<T>(listeners: &Listeners<T>, value: &T)
where
    T: Clone + CallbackArgs + 'static,
{
    // `post` delivers on the next JS turn, so no callback below can re-enter
    // this list while it is borrowed; the failed borrow is unreachable.
    let callbacks: Vec<Callback<T>> = {
        let Ok(list) = listeners.try_borrow() else {
            return;
        };
        list.iter().map(|(_, callback)| callback.clone()).collect()
    };

    for callback in callbacks {
        callback.post(value.clone());
    }
}

/// The payload one `update_node` patch writes, resolved exactly once.
///
/// The label lives in the payload's `label` key, so a label write applies to
/// the payload the same patch writes (`Set`, or `null` for `Clear`), never to
/// the payload being replaced. The current payload is cloned only when the
/// patch keeps `data` but writes the label. `None` means the patch touches
/// neither field, so no data change is pushed at all.
#[must_use]
fn resolve_data(
    data: PatchField<JsonValue>,
    label: PatchField<String>,
    current: &JsonValue,
) -> Option<JsonValue> {
    match (data, label) {
        (PatchField::Keep, PatchField::Keep) => None,
        (PatchField::Keep, PatchField::Set(label)) => {
            Some(crate::bridge::with_data_label(current.clone(), &label))
        }
        (PatchField::Keep, PatchField::Clear) => {
            Some(crate::bridge::without_data_label(current.clone()))
        }
        (PatchField::Set(payload), PatchField::Keep) => Some(payload),
        (PatchField::Set(payload), PatchField::Set(label)) => {
            Some(crate::bridge::with_data_label(payload, &label))
        }
        (PatchField::Set(payload), PatchField::Clear) => {
            Some(crate::bridge::without_data_label(payload))
        }
        (PatchField::Clear, PatchField::Keep) => Some(JsonValue::Null),
        (PatchField::Clear, PatchField::Set(label)) => {
            Some(crate::bridge::with_data_label(JsonValue::Null, &label))
        }
        (PatchField::Clear, PatchField::Clear) => {
            Some(crate::bridge::without_data_label(JsonValue::Null))
        }
    }
}

/// One node patch prepared against the node's current state: the core
/// changes it writes, plus the draggable and kind side-map writes.
///
/// Shared by `update_node` and `update_nodes` so a batch resolves payloads
/// exactly as the single form does. The payload fields come out before the
/// core patch is built, so the final payload is resolved once here instead
/// of twice: the core patch must not also write `data`, or a label change
/// built from the old payload would overwrite the new one.
struct PreparedNodePatch {
    /// The core changes the patch writes, in application order.
    changes: Vec<NodeChange<JsonValue>>,

    /// The draggable side-map write the patch carries.
    draggable: PatchField<bool>,

    /// The kind side-map write the patch carries.
    kind: PatchField<String>,
}

/// Prepares `patch` against `current`, the node it writes.
fn prepare_node_patch(
    current: &Node<JsonValue>,
    id: &str,
    patch: ControllerNodePatch,
) -> PreparedNodePatch {
    let origin = current.position;

    let mut patch = patch;
    let data = std::mem::take(&mut patch.data);
    let label = std::mem::take(&mut patch.label);
    let kind = std::mem::take(&mut patch.kind);
    let draggable = patch.draggable;
    let node_patch = patch.into_node_patch(origin);

    let resolved_data = resolve_data(data, label, &current.data);

    let mut changes = vec![NodeChange::Update {
        id: id.to_owned(),
        patch: node_patch,
    }];

    if let Some(data) = resolved_data {
        // The label lives in the node's data, so a data or label patch
        // writes the one resolved payload. A non-object payload has no
        // keys to write, so a label patch leaves it as it is instead of
        // replacing it with the label object.
        changes.push(NodeChange::Data {
            id: id.to_owned(),
            data,
            replace: true,
        });
    }

    PreparedNodePatch {
        changes,
        draggable,
        kind,
    }
}

/// Reference spread semantics: an object patch merges key-wise (patch wins);
/// anything else replaces.
impl ElementData for JsonValue {
    fn merge(&self, patch: &Self) -> Self {
        match (self, patch) {
            (Self::Object(current), Self::Object(patch)) => {
                let mut merged = current.clone();
                for (key, value) in patch {
                    merged.insert(key.clone(), value.clone());
                }
                Self::Object(merged)
            }
            _ => patch.clone(),
        }
    }
}

/// A live [`Controller`] crossing to the `NshFlowView` `controller` prop.
///
/// One object per instance: two handles of one controller are equal. The
/// handle keeps the Rust value instead of copying its graph, so every
/// gesture the view reports writes the controller the app holds.
#[derive(Debug, Clone)]
pub struct ControllerHandle(Instance<Controller>);

impl ControllerHandle {
    /// A handle of `controller`.
    pub fn new(controller: Instance<Controller>) -> Self {
        Self(controller)
    }

    /// Runs `f` with the controller borrowed.
    ///
    /// # Panics
    ///
    /// When the controller was disposed, or `f` borrows it re-entrantly.
    #[track_caller]
    pub(crate) fn with<R>(&self, f: impl FnOnce(&Controller) -> R) -> R {
        self.0.with(f)
    }

    /// Runs `f` with the controller borrowed mutably.
    ///
    /// # Panics
    ///
    /// When the controller was disposed, or `f` borrows it re-entrantly.
    #[track_caller]
    pub(crate) fn with_mut<R>(&self, f: impl FnOnce(&mut Controller) -> R) -> R {
        self.0.with_mut(f)
    }
}

/// The same controller instance.
impl PartialEq for ControllerHandle {
    fn eq(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
    }
}

/// TS: a `Controller` instance.
impl JsValue for ControllerHandle {
    fn ts_type(types: &mut TsTypes) -> String {
        <Instance<Controller> as Arg>::ts_type(types)
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        <Instance<Controller> as Arg>::from_js(value).map(Self)
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        Ret::into_js(self.0.clone(), host)
    }
}

/// Owns a flow graph's nodes, edges and viewport, and changes them for TSX
/// and Rust apps through the reference implementation's semantics.
#[class]
pub struct Controller {
    /// The canonical nodes, with JSON data payloads.
    nodes: Vec<Node<JsonValue>>,

    /// Per-node drag overrides kept beside the core nodes, keyed by node id.
    ///
    /// This map is the source of truth after construction: `update_node`
    /// writes it and `get_nodes` overlays it. The core row keeps the value it
    /// was built with until `set_nodes` rebuilds both maps from a new list.
    draggables: BTreeMap<String, bool>,

    /// Node kinds kept beside the core nodes, keyed by node id.
    ///
    /// Overlaid on reads like [`Self::draggables`].
    kinds: BTreeMap<String, String>,

    /// The canonical edges, with JSON data payloads.
    edges: Vec<Edge<JsonValue>>,

    /// The current viewport.
    viewport: CoreViewport,

    /// The inclusive zoom range every operation clamps to.
    limits: ZoomRange,

    /// The view size in points, once a view has reported it.
    view_size: Option<(f64, f64)>,

    /// The viewport operation waiting for the first view size.
    pending_viewport: Option<PendingViewport>,

    /// The flow-space rectangle the visible view stays inside.
    translate_extent: Option<CoreRect>,

    /// The fraction of a node's own size its position refers to.
    node_origin: CorePoint,

    /// How generated edge ids encode the endpoint parts.
    edge_id_format: EdgeIdFormat,

    /// Listeners told about node changes.
    nodes_listeners: Listeners<Vec<ControllerNode>>,

    /// Listeners told about edge changes.
    edges_listeners: Listeners<Vec<ControllerEdge>>,

    /// Listeners told about viewport changes.
    viewport_listeners: Listeners<Viewport>,

    /// Rust listeners told about node changes.
    nodes_native: NativeListeners<[ControllerNode]>,

    /// Rust listeners told about edge changes.
    edges_native: NativeListeners<[ControllerEdge]>,

    /// Rust listeners told about viewport changes.
    viewport_native: NativeListeners<CoreViewport>,
}

/// The graph's shape; listeners hold closures that have no debug form.
#[expect(
    clippy::missing_fields_in_debug,
    reason = "the listener lists hold closures without a debug form"
)]
impl std::fmt::Debug for Controller {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Controller")
            .field("nodes", &self.nodes.len())
            .field("edges", &self.edges.len())
            .field("viewport", &self.viewport)
            .finish()
    }
}

/// The controller's own accessors, kept out of the TSX class surface.
impl Controller {
    /// The zoom range the controller clamps to.
    pub(crate) fn zoom_limits(&self) -> ZoomRange {
        self.limits
    }
}

#[class]
impl Controller {
    /// Creates a controller over the config's nodes and edges.
    ///
    /// The zoom limits default to 0.5–2 when either is missing or the pair
    /// is invalid, and the viewport defaults to the identity transform.
    pub fn new(config: ControllerConfig) -> Self {
        let draggables = config
            .initial_nodes
            .iter()
            .filter_map(|node| node.draggable.map(|draggable| (node.id.clone(), draggable)))
            .collect();
        let kinds = config
            .initial_nodes
            .iter()
            .filter_map(|node| {
                node.kind
                    .as_ref()
                    .map(|kind| (node.id.clone(), kind.clone()))
            })
            .collect();

        Self {
            nodes: config.initial_nodes.into_iter().map(Node::from).collect(),
            draggables,
            kinds,
            edges: config.initial_edges.into_iter().map(Edge::from).collect(),
            viewport: config
                .viewport
                .map_or_else(CoreViewport::default, CoreViewport::from),
            limits: zoom_limits(config.min_zoom, config.max_zoom),
            view_size: None,
            pending_viewport: None,
            translate_extent: config
                .translate_extent
                .and_then(|extent: Extent| extent.rect().map(Into::into)),
            node_origin: config.node_origin.map_or_default(Into::into),
            edge_id_format: config.edge_id_format,
            nodes_listeners: new_listeners(),
            edges_listeners: new_listeners(),
            viewport_listeners: new_listeners(),
            nodes_native: new_native(),
            edges_native: new_native(),
            viewport_native: new_native(),
        }
    }

    /// Returns every node, in graph order.
    pub fn get_nodes(&self) -> Vec<ControllerNode> {
        self.nodes.iter().map(|node| self.node_view(node)).collect()
    }

    /// Returns the node with `id`, or `null` when there is none.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a TSX member takes its argument by value"
    )]
    pub fn get_node(&self, id: String) -> Option<ControllerNode> {
        self.nodes
            .iter()
            .find(|node| node.id == id)
            .map(|node| self.node_view(node))
    }

    /// Returns the connections that touch `node`.
    ///
    /// `kind` limits the result to edges leaving (`source`) or reaching
    /// (`target`) the node. `handle` limits it to that handle id and is only
    /// read together with a `kind`, the way the reference uses it.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a TSX member takes its arguments by value"
    )]
    pub fn get_node_connections(
        &self,
        node: String,
        kind: Option<crate::bridge::HandleType>,
        handle: Option<String>,
    ) -> Vec<NodeConnection> {
        let handle = handle.filter(|_| kind.is_some());

        self.edges
            .iter()
            .filter(|edge| {
                let leaves = edge.source == node;
                let reaches = edge.target == node;

                match kind {
                    Some(crate::bridge::HandleType::Source) if !leaves => return false,
                    Some(crate::bridge::HandleType::Target) if !reaches => return false,
                    Some(_) if !leaves && !reaches => return false,
                    _ => {}
                }

                if let Some(handle) = &handle {
                    let matches = (leaves
                        && edge.source_handle.as_deref() == Some(handle.as_str()))
                        || (reaches && edge.target_handle.as_deref() == Some(handle.as_str()));

                    if !matches {
                        return false;
                    }
                }

                leaves || reaches
            })
            .map(|edge| NodeConnection {
                source: edge.source.clone(),
                source_handle: edge.source_handle.clone(),
                target: edge.target.clone(),
                target_handle: edge.target_handle.clone(),
                edge_id: edge.id.clone(),
            })
            .collect()
    }

    /// Returns the nodes intersecting the box of the node named `node`.
    ///
    /// `partially` defaults to true (any overlap); false requires containment.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a TSX member takes its arguments by value"
    )]
    pub fn get_intersecting_nodes(
        &self,
        node: String,
        partially: Option<bool>,
    ) -> Vec<ControllerNode> {
        let placed = placed_boxes(&self.nodes, self.node_origin);

        let Some((_, rect)) = placed
            .iter()
            .find(|(position, _)| self.nodes[*position].id == node)
        else {
            return Vec::new();
        };

        // The reference node is never part of its own result, matching the
        // reference's `getIntersectingNodes`.
        intersecting_positions(*rect, &placed, intersection_mode(partially.unwrap_or(true)))
            .into_iter()
            .filter(|position| self.nodes[*position].id != node)
            .map(|position| self.node_view(&self.nodes[position]))
            .collect()
    }

    /// Returns the nodes intersecting `rect`.
    pub fn get_intersecting_nodes_in(
        &self,
        rect: Rect,
        partially: Option<bool>,
    ) -> Vec<ControllerNode> {
        let placed = placed_boxes(&self.nodes, self.node_origin);

        intersecting_positions(
            rect.into(),
            &placed,
            intersection_mode(partially.unwrap_or(true)),
        )
        .into_iter()
        .map(|position| self.node_view(&self.nodes[position]))
        .collect()
    }

    /// Whether the node named `node` intersects `rect`.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a TSX member takes its arguments by value"
    )]
    pub fn is_node_intersecting(&self, node: String, rect: Rect, partially: Option<bool>) -> bool {
        let Some(reference) = self.node_rect(&node) else {
            return false;
        };

        rects_intersect(
            reference,
            rect.into(),
            intersection_mode(partially.unwrap_or(true)),
        )
    }

    /// Returns the current boxes of the named nodes.
    ///
    /// This is the crate's `measure`: the canvas has no DOM measurement pass,
    /// so a box is read from the payload's explicit size, else its measured
    /// size, else the fallback size. Call it after a resize or a dimension
    /// change to read the new boxes; a handle offset never moves a node box.
    /// Unknown ids are skipped.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a TSX member takes its arguments by value"
    )]
    pub fn measure(&self, ids: Vec<String>) -> Vec<Rect> {
        if ids.is_empty() {
            return Vec::new();
        }

        let boxes = self.resolved_boxes();

        ids.iter()
            .filter_map(|id| boxes.get(id).copied().map(Into::into))
            .collect()
    }

    /// Every node's box, with parent chains resolved once.
    fn resolved_boxes(&self) -> HashMap<String, CoreRect> {
        let placements: Vec<_> = self.nodes.iter().map(PlacementNode::placement).collect();

        absolute_boxes(&placements, self.node_origin)
    }

    /// The placed box of one node, resolving its parent chain.
    fn node_rect(&self, id: &str) -> Option<CoreRect> {
        absolute_box_of(id, &self.nodes, self.node_origin)
    }

    /// Replaces every node with `nodes`.
    pub fn set_nodes(&mut self, nodes: Vec<ControllerNode>) {
        self.draggables = nodes
            .iter()
            .filter_map(|node| node.draggable.map(|draggable| (node.id.clone(), draggable)))
            .collect();
        self.kinds = nodes
            .iter()
            .filter_map(|node| {
                node.kind
                    .as_ref()
                    .map(|kind| (node.id.clone(), kind.clone()))
            })
            .collect();
        self.nodes = nodes.into_iter().map(Node::from).collect();
        self.notify_nodes();
    }

    /// Appends `nodes`, skipping ids that already exist.
    ///
    /// Duplicate ids inside one call resolve the core queue's way: the last
    /// one wins. A call that carries no new id changes nothing and notifies
    /// no one.
    pub fn add_nodes(&mut self, nodes: Vec<ControllerNode>) {
        // Last id in the call wins, the way the core's add queue resolves
        // duplicates, so the stored node and its data come from one item.
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut unique: Vec<ControllerNode> = Vec::new();
        for node in nodes.into_iter().rev() {
            if seen.insert(node.id.clone()) {
                unique.push(node);
            }
        }
        unique.reverse();

        let existing: BTreeSet<String> = self.nodes.iter().map(|node| node.id.clone()).collect();
        let fresh: Vec<ControllerNode> = unique
            .into_iter()
            .filter(|node| !existing.contains(&node.id))
            .collect();

        if fresh.is_empty() {
            return;
        }

        for node in &fresh {
            if let Some(draggable) = node.draggable {
                self.draggables.insert(node.id.clone(), draggable);
            }

            if let Some(kind) = &node.kind {
                self.kinds.insert(node.id.clone(), kind.clone());
            }
        }

        let changes: Vec<NodeChange<JsonValue>> = fresh
            .into_iter()
            .map(|node| {
                let id = node.id.clone();
                NodeChange::Add {
                    id,
                    item: Node::from(node),
                    index: None,
                }
            })
            .collect();

        self.nodes = apply_node_changes_owned(std::mem::take(&mut self.nodes), &changes);
        self.notify_nodes();
    }

    /// Returns every edge, in graph order.
    pub fn get_edges(&self) -> Vec<ControllerEdge> {
        self.edges
            .iter()
            .cloned()
            .map(ControllerEdge::from)
            .collect()
    }

    /// Returns the edge with `id`, or `null` when there is none.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a TSX member takes its argument by value"
    )]
    pub fn get_edge(&self, id: String) -> Option<ControllerEdge> {
        self.edges
            .iter()
            .find(|edge| edge.id == id)
            .cloned()
            .map(ControllerEdge::from)
    }

    /// Replaces every edge with `edges`.
    pub fn set_edges(&mut self, edges: Vec<ControllerEdge>) {
        self.edges = edges.into_iter().map(Edge::from).collect();
        self.notify_edges();
    }

    /// Appends `edges`, skipping ids that already exist.
    ///
    /// A call that carries no new id changes nothing and notifies no one.
    pub fn add_edges(&mut self, edges: Vec<ControllerEdge>) {
        let existing: BTreeSet<String> = self.edges.iter().map(|edge| edge.id.clone()).collect();
        let fresh: Vec<ControllerEdge> = edges
            .into_iter()
            .filter(|edge| !existing.contains(&edge.id))
            .collect();

        if fresh.is_empty() {
            return;
        }

        let changes: Vec<EdgeChange<JsonValue>> = fresh
            .into_iter()
            .map(|edge| {
                let id = edge.id.clone();
                EdgeChange::Add {
                    id,
                    item: Edge::from(edge),
                    index: None,
                }
            })
            .collect();

        self.edges = apply_edge_changes_owned(std::mem::take(&mut self.edges), &changes);
        self.notify_edges();
    }

    /// Writes the patch onto the node with `id`.
    ///
    /// An absent field keeps its current value, a value writes it, and
    /// `null` clears it (see [`ControllerNodePatch`]). An update of one axis
    /// leaves the other coordinate alone. An unknown id changes nothing
    /// and notifies no one.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a TSX member takes its argument by value"
    )]
    pub fn update_node(&mut self, id: String, patch: ControllerNodePatch) {
        let Some(current) = self.nodes.iter().find(|node| node.id == id) else {
            return;
        };

        let prepared = prepare_node_patch(current, &id, patch);

        self.nodes = apply_node_changes_owned(std::mem::take(&mut self.nodes), &prepared.changes);

        self.apply_node_side_maps(&id, prepared.draggable, prepared.kind);

        self.notify_nodes();
    }

    /// Writes every patch in `updates`, then reports the result once.
    ///
    /// Each entry follows [`Controller::update_node`]'s rules. Entries
    /// for one id resolve sequentially against the evolving node, so a
    /// batch carrying an x entry then a y entry for one id lands both
    /// axes, and a data entry then a label entry lands both — exactly
    /// as the same entries through repeated `update_node` calls; the
    /// prepared changes then apply in entry order in one list rebuild.
    /// Unknown ids are skipped, and a batch that changes nothing
    /// notifies no one. Listeners hear the final list exactly once,
    /// where the same entries through `update_node` would rebuild and
    /// notify per entry.
    pub fn update_nodes(&mut self, updates: Vec<ControllerNodeUpdate>) {
        // One id-to-index map for the whole batch (first occurrence
        // wins, as `update_node`'s find resolves), built before any
        // mutation so the prepare phase stays immutable.
        let mut node_index: HashMap<&str, usize> = HashMap::with_capacity(self.nodes.len());

        for (index, node) in self.nodes.iter().enumerate() {
            node_index.entry(node.id.as_str()).or_insert(index);
        }

        // Entries grouped by id in first-appearance order, each group
        // keeping its entry order for the sequential resolution below.
        let mut groups: Vec<(String, Vec<ControllerNodePatch>)> = Vec::new();
        let mut group_index: HashMap<String, usize> = HashMap::new();

        for update in updates {
            let ControllerNodeUpdate { id, patch } = update;

            if let Some(&group) = group_index.get(&id) {
                groups[group].1.push(patch);
            } else {
                group_index.insert(id.clone(), groups.len());
                groups.push((id, vec![patch]));
            }
        }

        let mut changes: Vec<NodeChange<JsonValue>> = Vec::new();
        let mut side_maps: Vec<(String, PatchField<bool>, PatchField<String>)> = Vec::new();

        for (id, patches) in groups {
            let Some(&index) = node_index.get(id.as_str()) else {
                continue;
            };

            if patches.len() == 1 {
                let mut patches = patches;

                if let Some(patch) = patches.pop() {
                    let prepared = prepare_node_patch(&self.nodes[index], &id, patch);
                    changes.extend(prepared.changes);
                    side_maps.push((id, prepared.draggable, prepared.kind));
                }
            } else if !patches.is_empty() {
                // A repeated id resolves against its evolving state:
                // each entry prepares against the working node the
                // previous entry left, mirroring sequential calls.
                let mut working = self.nodes[index].clone();

                for patch in patches {
                    let prepared = prepare_node_patch(&working, &id, patch);
                    let applied = apply_node_changes_owned(vec![working], &prepared.changes);
                    let Some(node) = applied.into_iter().next() else {
                        break;
                    };
                    working = node;
                    changes.extend(prepared.changes);
                    side_maps.push((id.clone(), prepared.draggable, prepared.kind));
                }
            }
        }

        if changes.is_empty() {
            return;
        }

        self.nodes = apply_node_changes_owned(std::mem::take(&mut self.nodes), &changes);

        for (id, draggable, kind) in side_maps {
            self.apply_node_side_maps(&id, draggable, kind);
        }

        self.notify_nodes();
    }

    /// Applies one prepared patch's side-map writes. Callers only reach
    /// here for nodes that resolved before the apply, and node updates
    /// never remove nodes, so the node is always present.
    fn apply_node_side_maps(
        &mut self,
        id: &str,
        draggable: PatchField<bool>,
        kind: PatchField<String>,
    ) {
        match draggable {
            PatchField::Keep => {}
            PatchField::Set(draggable) => {
                self.draggables.insert(id.to_owned(), draggable);
            }
            PatchField::Clear => {
                self.draggables.remove(id);
            }
        }

        match kind {
            PatchField::Keep => {}
            PatchField::Set(kind) => {
                self.kinds.insert(id.to_owned(), kind);
            }
            PatchField::Clear => {
                self.kinds.remove(id);
            }
        }
    }

    /// Replaces or merges the node's data payload.
    ///
    /// An object patch merges key-wise by default; `replace` writes it over
    /// the whole payload instead. An unknown id changes nothing and
    /// notifies no one.
    pub fn update_node_data(&mut self, id: String, data: JsonValue, replace: Option<bool>) {
        if !self.nodes.iter().any(|node| node.id == id) {
            return;
        }

        self.nodes = apply_node_changes_owned(
            std::mem::take(&mut self.nodes),
            &[NodeChange::Data {
                id,
                data,
                replace: replace.unwrap_or(false),
            }],
        );

        self.notify_nodes();
    }

    /// Writes the patch onto the edge with `id`.
    ///
    /// An absent field keeps its current value, a value writes it, and
    /// `null` clears it (see [`ControllerEdgePatch`]). An unknown id changes
    /// nothing and notifies no one.
    pub fn update_edge(&mut self, id: String, patch: ControllerEdgePatch) {
        if !self.edges.iter().any(|edge| edge.id == id) {
            return;
        }

        self.edges = apply_edge_changes_owned(
            std::mem::take(&mut self.edges),
            &[EdgeChange::Update {
                id,
                patch: patch.into_edge_patch(),
            }],
        );

        self.notify_edges();
    }

    /// Writes every patch in `updates`, then reports the result once.
    ///
    /// Each entry follows [`Controller::update_edge`]'s rules; the changes
    /// apply in entry order in one list rebuild, so a repeated id's later
    /// entry wins. Unknown ids are skipped, and a batch that changes
    /// nothing notifies no one. Listeners hear the final list exactly
    /// once, where the same entries through `update_edge` would rebuild
    /// and notify per entry.
    pub fn update_edges(&mut self, updates: Vec<ControllerEdgeUpdate>) {
        // One id-to-index map for the whole batch (first occurrence
        // wins), built before any mutation.
        let mut edge_index: HashMap<&str, usize> = HashMap::with_capacity(self.edges.len());

        for (index, edge) in self.edges.iter().enumerate() {
            edge_index.entry(edge.id.as_str()).or_insert(index);
        }

        let mut changes: Vec<EdgeChange<JsonValue>> = Vec::new();

        for update in updates {
            let ControllerEdgeUpdate { id, patch } = update;

            if !edge_index.contains_key(id.as_str()) {
                continue;
            }

            changes.push(EdgeChange::Update {
                id,
                patch: patch.into_edge_patch(),
            });
        }

        if changes.is_empty() {
            return;
        }

        self.edges = apply_edge_changes_owned(std::mem::take(&mut self.edges), &changes);

        self.notify_edges();
    }

    /// Replaces or merges the edge's data payload.
    ///
    /// An object patch merges key-wise by default; `replace` writes it over
    /// the whole payload instead. An unknown id changes nothing and
    /// notifies no one.
    pub fn update_edge_data(&mut self, id: String, data: JsonValue, replace: Option<bool>) {
        if !self.edges.iter().any(|edge| edge.id == id) {
            return;
        }

        self.edges = apply_edge_changes_owned(
            std::mem::take(&mut self.edges),
            &[EdgeChange::Data {
                id,
                data,
                replace: replace.unwrap_or(false),
            }],
        );

        self.notify_edges();
    }

    /// Removes the named nodes, every edge touching a removed node, and the
    /// named edges, returning what was actually removed.
    ///
    /// Unknown ids are ignored, and an unknown node id does not remove the
    /// edges that would touch it. A call that removes nothing notifies no
    /// one.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a TSX member takes its argument by value"
    )]
    pub fn delete_elements(&mut self, nodes: Vec<String>, edges: Vec<String>) -> Deletion {
        let requested_nodes: BTreeSet<&str> = nodes.iter().map(String::as_str).collect();

        // A subtree goes with its parent: every child of a removed node that
        // may be removed joins the set. A node that forbids deletion keeps
        // itself and hides its own children from the walk.
        let mut included: BTreeSet<&str> = self
            .nodes
            .iter()
            .filter(|node| {
                node.deletable != Some(false) && requested_nodes.contains(node.id.as_str())
            })
            .map(|node| node.id.as_str())
            .collect();
        let mut frontier: Vec<&str> = included.iter().copied().collect();
        let index = children_index(&self.nodes, |node| node.parent_id.as_deref());

        while let Some(parent) = frontier.pop() {
            if let Some(children) = index.get(parent) {
                for node in children {
                    if node.deletable != Some(false) && included.insert(node.id.as_str()) {
                        frontier.push(node.id.as_str());
                    }
                }
            }
        }

        let removed_nodes: Vec<Node<JsonValue>> = self
            .nodes
            .iter()
            .filter(|node| included.contains(node.id.as_str()))
            .cloned()
            .collect();
        let removed_node_ids: BTreeSet<&str> =
            removed_nodes.iter().map(|node| node.id.as_str()).collect();

        let requested_edges: BTreeSet<&str> = edges.iter().map(String::as_str).collect();
        let removed_edges: Vec<Edge<JsonValue>> = self
            .edges
            .iter()
            .filter(|edge| {
                edge.deletable != Some(false)
                    && (requested_edges.contains(edge.id.as_str())
                        || removed_node_ids.contains(edge.source.as_str())
                        || removed_node_ids.contains(edge.target.as_str()))
            })
            .cloned()
            .collect();

        if removed_nodes.is_empty() && removed_edges.is_empty() {
            return Deletion {
                deleted_nodes: Vec::new(),
                deleted_edges: Vec::new(),
            };
        }

        let deleted_nodes = removed_nodes
            .iter()
            .map(|node| self.node_view(node))
            .collect();
        let deleted_edges = removed_edges
            .iter()
            .cloned()
            .map(ControllerEdge::from)
            .collect();

        let node_changes: Vec<NodeChange<JsonValue>> = removed_nodes
            .iter()
            .map(|node| NodeChange::Remove {
                id: node.id.clone(),
            })
            .collect();
        let edge_changes: Vec<EdgeChange<JsonValue>> = removed_edges
            .iter()
            .map(|edge| EdgeChange::Remove {
                id: edge.id.clone(),
            })
            .collect();

        self.nodes = apply_node_changes_owned(std::mem::take(&mut self.nodes), &node_changes);
        self.edges = apply_edge_changes_owned(std::mem::take(&mut self.edges), &edge_changes);

        for id in &removed_node_ids {
            self.draggables.remove(*id);
            self.kinds.remove(*id);
        }

        self.notify_nodes();
        self.notify_edges();

        Deletion {
            deleted_nodes,
            deleted_edges,
        }
    }

    /// Returns the id a connection without one gets.
    ///
    /// The format is [`ControllerConfig::edge_id_format`], the injective
    /// bracket form by default, with this library's `nshf-edge__` prefix.
    /// `edge_id_format` replaced the former `edge_id_separator` flag; see
    /// [`EdgeIdFormat`] for the mapping.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a TSX member takes its argument by value"
    )]
    pub fn edge_id(&self, connection: Connection) -> String {
        format_edge_id_of(
            &connection.source,
            connection.source_handle.as_deref(),
            &connection.target,
            connection.target_handle.as_deref(),
            self.edge_id_format,
        )
    }

    /// Reconnects the edge `old_id` to `connection`.
    ///
    /// The old edge is removed and the new one appended, following the
    /// reference. It keeps its data, selection, route and markers; its id is
    /// regenerated from the connection (with the controller's id format and
    /// separator) unless [`ReconnectOptions::should_replace_id`] is false.
    /// Listeners hear one change.
    ///
    /// Returns whether the edge was found and rewritten.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a TSX member takes its arguments by value"
    )]
    pub fn reconnect_edge(
        &mut self,
        old_id: String,
        connection: Connection,
        options: ReconnectOptions,
    ) -> bool {
        if connection.source.is_empty() || connection.target.is_empty() {
            return false;
        }

        let Some(index) = self.edges.iter().position(|edge| edge.id == old_id) else {
            return false;
        };

        let previous = self.edges.remove(index);
        let id = reconnected_edge_id(&previous.id, &connection, options, self.edge_id_format);

        self.edges.push(Edge {
            id,
            source: connection.source,
            source_handle: connection.source_handle,
            target: connection.target,
            target_handle: connection.target_handle,
            ..previous
        });

        self.notify_edges();
        true
    }

    /// Returns a save/restore snapshot of the nodes, edges and viewport.
    pub fn to_snapshot(&self) -> Snapshot {
        Snapshot {
            nodes: self.get_nodes(),
            edges: self.get_edges(),
            viewport: self.get_viewport(),
        }
    }

    /// Returns the current viewport.
    pub fn get_viewport(&self) -> Viewport {
        self.viewport.into()
    }

    /// Sets the viewport, clamping its zoom into the configured range.
    ///
    /// A non-finite zoom is rejected: it cannot be clamped and would poison
    /// every later operation. Before a view size is reported the write is
    /// queued and applied when the size arrives.
    pub fn set_viewport(&mut self, viewport: Viewport) {
        if !viewport.zoom.is_finite() || !viewport.x.is_finite() || !viewport.y.is_finite() {
            return;
        }

        if self.view_size.is_none() {
            self.pending_viewport = Some(PendingViewport::Set(viewport.into()));
            return;
        }

        self.viewport = self.constrained(CoreViewport {
            x: viewport.x,
            y: viewport.y,
            zoom: self.limits.clamp_zoom(viewport.zoom),
        });
        self.notify_viewport();
    }

    /// Returns the current zoom.
    pub fn get_zoom(&self) -> f64 {
        self.viewport.zoom
    }

    /// Zooms in one step (1.2×) around the view center.
    ///
    /// Before a view size is reported the step is queued and applied when
    /// the size arrives.
    pub fn zoom_in(&mut self) {
        if self.view_size.is_none() {
            self.pending_viewport = Some(PendingViewport::ZoomIn);
            return;
        }

        self.zoom_around_center(self.viewport.zoom * ZOOM_STEP);
    }

    /// Zooms out one step (1 / 1.2×) around the view center.
    ///
    /// Before a view size is reported the step is queued and applied when
    /// the size arrives.
    pub fn zoom_out(&mut self) {
        if self.view_size.is_none() {
            self.pending_viewport = Some(PendingViewport::ZoomOut);
            return;
        }

        self.zoom_around_center(self.viewport.zoom / ZOOM_STEP);
    }

    /// Zooms to `zoom`, clamped to the configured range, around the view
    /// center.
    ///
    /// A non-finite zoom is rejected. Before a view size is reported the
    /// write is queued and applied when the size arrives.
    pub fn zoom_to(&mut self, zoom: f64) {
        if !zoom.is_finite() {
            return;
        }

        if self.view_size.is_none() {
            self.pending_viewport = Some(PendingViewport::ZoomTo(zoom));
            return;
        }

        self.zoom_around_center(zoom);
    }

    /// Places the flow point (`x`, `y`) at the view center.
    ///
    /// The zoom stays `zoom` when given and the current zoom otherwise; it is
    /// clamped to the configured range, and a non-finite `x`, `y`, or zoom is
    /// rejected. Before a view size is reported the write is queued and
    /// applied when the size arrives.
    pub fn set_center(&mut self, x: f64, y: f64, zoom: Option<f64>) {
        if !x.is_finite() || !y.is_finite() || zoom.is_some_and(|zoom| !zoom.is_finite()) {
            return;
        }

        let Some((width, height)) = self.view_size else {
            self.pending_viewport = Some(PendingViewport::Center { x, y, zoom });
            return;
        };

        let zoom = zoom.unwrap_or(self.viewport.zoom);

        self.viewport = self.constrained(CoreViewport::centered_on(
            CorePoint { x, y },
            zoom,
            width,
            height,
            &self.limits,
        ));
        self.notify_viewport();
    }

    /// Fits every node into the view, with the options' padding (5% by
    /// default), hidden-node handling and zoom range.
    ///
    /// The options' zoom bounds replace the controller's own; `animate` is
    /// inert here because the view decides how a controller change is
    /// applied. Before a view size is reported the fit is queued and applied
    /// when the size arrives, using the nodes as they are at that moment. With
    /// no nodes (or none visible) it does nothing.
    pub fn fit_view(&mut self, options: Option<FitViewOptions>) {
        if self.view_size.is_none() {
            self.pending_viewport = Some(PendingViewport::FitView { options });
            return;
        }

        if self.nodes.is_empty() {
            return;
        }

        let include_hidden = options
            .as_ref()
            .and_then(|options| options.include_hidden_nodes)
            .unwrap_or(false);
        // Bounds resolve parent chains through the whole node list, so a
        // visible child of a hidden group frames where it is drawn.
        let framed_ids: Vec<String> = self
            .nodes
            .iter()
            .filter(|node| include_hidden || !node.hidden)
            .map(|node| node.id.clone())
            .collect();

        if framed_ids.is_empty() {
            return;
        }

        let bounds = get_nodes_bounds_for_ids(&framed_ids, &self.nodes, self.node_origin);
        let padding = fit_padding(options.as_ref().and_then(|options| options.padding));
        let range = fit_zoom_range(
            &self.limits,
            options.as_ref().and_then(|options| options.min_zoom),
            options.as_ref().and_then(|options| options.max_zoom),
        );

        self.fit_bounds_in(bounds, Some(padding), range);
    }

    /// Fits `bounds` with `padding` and a zoom range, keeping the controller's
    /// translate extent.
    fn fit_bounds_in(&mut self, bounds: CoreRect, padding: Option<f64>, range: ZoomRange) {
        let Some((width, height)) = self.view_size else {
            self.pending_viewport = Some(PendingViewport::FitBounds { bounds, padding });
            return;
        };

        let Some(viewport) =
            get_viewport_for_bounds(bounds, width, height, &range, fit_padding(padding))
        else {
            return;
        };

        self.viewport = self.constrained(viewport);
        self.notify_viewport();
    }

    /// Fits `bounds` into the view, with 5% padding per side by default.
    ///
    /// Before a view size is reported the fit is queued and applied when the
    /// size arrives.
    pub fn fit_bounds(&mut self, bounds: Rect, padding: Option<f64>) {
        self.fit_bounds_in(bounds.into(), padding, self.limits);
    }

    /// Returns the flow-space bounding box of every node.
    ///
    /// Positions are used as authored (node origin 0, 0), and sizes come from
    /// the explicit width and height; a node without one contributes a
    /// zero-size box at its position.
    pub fn get_nodes_bounds(&self) -> Rect {
        collect_nodes_bounds(&self.nodes, CorePoint::default()).into()
    }

    /// Reports the view's size in points, the signal the canvas sends on
    /// layout.
    ///
    /// Only finite positive sizes are stored; anything else leaves the
    /// previous size, or the uninitialized state, unchanged.
    pub fn set_view_size(&mut self, width: f64, height: f64) {
        if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 {
            self.view_size = Some((width, height));

            if let Some(pending) = self.pending_viewport.take() {
                self.apply_pending(pending);
            }
        }
    }

    /// Reports whether a view size has been reported.
    pub fn viewport_initialized(&self) -> bool {
        self.view_size.is_some()
    }

    /// Calls `listener` with every node after a node change.
    ///
    /// Returns a function that stops it; stopping after the controller is
    /// gone does nothing.
    pub fn on_nodes_change(&self, listener: Callback<Vec<ControllerNode>>) -> Stop {
        add_listener(&self.nodes_listeners, listener)
    }

    /// Calls `listener` with every edge after an edge change.
    ///
    /// Returns a function that stops it; stopping after the controller is
    /// gone does nothing.
    pub fn on_edges_change(&self, listener: Callback<Vec<ControllerEdge>>) -> Stop {
        add_listener(&self.edges_listeners, listener)
    }

    /// Calls `listener` with the new viewport after a viewport change.
    ///
    /// Returns a function that stops it; stopping after the controller is
    /// gone does nothing.
    pub fn on_viewport_change(&self, listener: Callback<Viewport>) -> Stop {
        add_listener(&self.viewport_listeners, listener)
    }

    /// The authored view of one core node, with its label and drag override
    /// when it has one.
    fn node_view(&self, node: &Node<JsonValue>) -> ControllerNode {
        let mut view = ControllerNode::from(node.clone());
        view.draggable = self.draggables.get(&node.id).copied();
        view.kind = self.kinds.get(&node.id).cloned();
        view
    }

    /// Applies the operation that waited for the first view size.
    fn apply_pending(&mut self, pending: PendingViewport) {
        match pending {
            PendingViewport::Set(viewport) => self.set_viewport(viewport.into()),
            PendingViewport::Center { x, y, zoom } => self.set_center(x, y, zoom),
            PendingViewport::ZoomIn => self.zoom_in(),
            PendingViewport::ZoomOut => self.zoom_out(),
            PendingViewport::ZoomTo(zoom) => self.zoom_to(zoom),
            PendingViewport::FitView { options } => self.fit_view(options),
            PendingViewport::FitBounds { bounds, padding } => {
                self.fit_bounds(bounds.into(), padding);
            }
        }
    }

    /// Zooms around the center of the reported view.
    fn zoom_around_center(&mut self, target_zoom: f64) {
        let Some((width, height)) = self.view_size else {
            return;
        };

        let anchor = CorePoint {
            x: width / 2.0,
            y: height / 2.0,
        };
        self.viewport = self.constrained(self.viewport.zoomed_around(
            anchor,
            target_zoom,
            &self.limits,
        ));
        self.notify_viewport();
    }

    /// Constrains `viewport` to the configured translate extent and the
    /// reported view size, once its zoom is already clamped.
    fn constrained(&self, viewport: CoreViewport) -> CoreViewport {
        let Some((width, height)) = self.view_size else {
            return viewport;
        };

        constrain_viewport(viewport, Size { width, height }, self.translate_extent)
    }

    /// Posts the current nodes to their listeners.
    fn notify_nodes(&self) {
        let nodes = self.get_nodes();
        notify_native(&self.nodes_native, &nodes);
        notify(&self.nodes_listeners, &nodes);
    }

    /// Posts the current edges to their listeners.
    fn notify_edges(&self) {
        let edges = self.get_edges();
        notify_native(&self.edges_native, &edges);
        notify(&self.edges_listeners, &edges);
    }

    /// Posts the current viewport to its listeners.
    fn notify_viewport(&self) {
        let viewport: Viewport = self.viewport.into();

        notify_native(&self.viewport_native, &self.viewport);
        notify(&self.viewport_listeners, &viewport);
    }
}

/// Rust listeners, outside the class surface: a Rust host runs no JavaScript,
/// so it cannot make the [`Callback`] the `on_*` members take.
impl Controller {
    /// Calls the Rust `listener` with every node after a node change.
    ///
    /// `NshFlowView` uses this form to mirror the controller without a JS
    /// callback. Returns a [`Stop`] that removes the listener on drop.
    pub(crate) fn on_nodes_change_native(
        &self,
        listener: impl Fn(&[ControllerNode]) + 'static,
    ) -> Stop {
        add_native(&self.nodes_native, Rc::new(listener))
    }

    /// Calls the Rust `listener` with every edge after an edge change.
    ///
    /// Returns a [`Stop`] that removes the listener on drop.
    pub(crate) fn on_edges_change_native(
        &self,
        listener: impl Fn(&[ControllerEdge]) + 'static,
    ) -> Stop {
        add_native(&self.edges_native, Rc::new(listener))
    }

    /// Calls the Rust `listener` with the new viewport after a viewport
    /// change.
    ///
    /// Returns a [`Stop`] that removes the listener on drop.
    pub(crate) fn on_viewport_change_native(
        &self,
        listener: impl Fn(&CoreViewport) + 'static,
    ) -> Stop {
        add_native(&self.viewport_native, Rc::new(listener))
    }
}

/// Pure viewport and edge-id helpers, usable without a controller.
#[module]
#[derive(Debug)]
pub struct Geometry;

#[module]
impl Geometry {
    /// Zooms `viewport` around a screen point, clamping the zoom into the
    /// given range (0.5–2 when either bound is missing or invalid).
    pub fn zoom_around_point(
        viewport: Viewport,
        x: f64,
        y: f64,
        zoom: f64,
        min_zoom: Option<f64>,
        max_zoom: Option<f64>,
    ) -> Viewport {
        let limits = zoom_limits(min_zoom, max_zoom);
        let core: CoreViewport = viewport.into();

        core.zoomed_around(CorePoint { x, y }, zoom, &limits).into()
    }

    /// Converts a flow point into screen coordinates through `viewport`.
    pub fn flow_to_screen(viewport: Viewport, x: f64, y: f64) -> Point {
        CoreViewport::from(viewport)
            .flow_to_screen(CorePoint { x, y })
            .into()
    }

    /// Converts a screen point into flow coordinates through `viewport`.
    ///
    /// The viewport's zoom should be non-zero; a zero zoom makes the
    /// division undefined.
    pub fn screen_to_flow(viewport: Viewport, x: f64, y: f64) -> Point {
        CoreViewport::from(viewport)
            .screen_to_flow(CorePoint { x, y })
            .into()
    }

    /// Returns the id a connection without one gets.
    ///
    /// The format is the injective bracket form with this library's
    /// `nshf-edge__` prefix:
    /// `nshf-edge__{source}[{sourceHandle}]->{target}[{targetHandle}]`, with
    /// `\`, `[`, `]` and `>` escaped inside each part. A [`Controller`]
    /// configured with [`EdgeIdFormat::Legacy`] uses the reference's plain
    /// concatenation instead; see [`EdgeIdFormat`] for the former
    /// `edge_id_separator` mapping.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a TSX module function takes its argument by value"
    )]
    pub fn edge_id(connection: Connection) -> String {
        format_edge_id(
            &connection.source,
            connection.source_handle.as_deref(),
            &connection.target,
            connection.target_handle.as_deref(),
        )
    }

    /// Adds the connection as an edge, unless it has no source or target or
    /// an edge between the same endpoints already exists.
    ///
    /// Handles compare the reference's way: an absent handle and an empty
    /// one are the same. The new edge is unselected with `null` data.
    pub fn add_edge(connection: Connection, mut edges: Vec<ControllerEdge>) -> Vec<ControllerEdge> {
        if connection.source.is_empty() || connection.target.is_empty() {
            return edges;
        }

        let edge = ControllerEdge {
            id: format_edge_id(
                &connection.source,
                connection.source_handle.as_deref(),
                &connection.target,
                connection.target_handle.as_deref(),
            ),
            source: connection.source,
            target: connection.target,
            source_handle: connection.source_handle,
            target_handle: connection.target_handle,
            selected: false,
            data: JsonValue::Null,
            ..ControllerEdge::default()
        };

        if edges.iter().any(|existing| same_edge(existing, &edge)) {
            return edges;
        }

        edges.push(edge);
        edges
    }

    /// Adds the connection as an edge, filling the default edge options.
    ///
    /// The same no-op and dedupe rules as [`Geometry::add_edge`] apply. The
    /// new edge takes the defaults' `kind`, `path_options`, and markers; a
    /// caller that sets fields on the returned edge afterwards wins. The
    /// reserved `animated`/`selectable`/`deletable` flags are accepted and
    /// ignored until the edge payload carries them.
    pub fn add_edge_with_defaults(
        connection: Connection,
        mut edges: Vec<ControllerEdge>,
        defaults: DefaultEdgeOptions,
    ) -> Vec<ControllerEdge> {
        let before = edges.len();
        edges = Self::add_edge(connection, edges);

        // A rejected connection (missing endpoint or duplicate) must not gain
        // an edge just to carry the defaults.
        if edges.len() > before
            && let Some(edge) = edges.last_mut()
        {
            edge.kind = defaults.kind;
            edge.path_options = defaults.path_options;
            edge.marker_start = defaults.marker_start;
            edge.marker_end = defaults.marker_end;
            edge.animated = defaults.animated.unwrap_or(false);
            edge.selectable = defaults.selectable;
            edge.deletable = defaults.deletable;
        }

        edges
    }

    /// Replaces the edge `old` with `connection`.
    ///
    /// The old edge is removed and the new one appended, following the
    /// reference: its data, selection, route and markers survive, and its id
    /// is regenerated from the connection unless the options keep it.
    ///
    /// The id format here is the injective default. A controller configured
    /// with [`EdgeIdFormat::Legacy`] should reconnect through
    /// [`Controller::reconnect_edge`] so the new id uses the same format.
    ///
    /// An `old` edge that is not in `edges`, or a connection missing its
    /// source or target, leaves the list unchanged.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a TSX module function takes its arguments by value"
    )]
    pub fn reconnect_edge(
        old: ControllerEdge,
        connection: Connection,
        mut edges: Vec<ControllerEdge>,
        options: ReconnectOptions,
    ) -> Vec<ControllerEdge> {
        if connection.source.is_empty() || connection.target.is_empty() {
            return edges;
        }

        let Some(index) = edges.iter().position(|edge| edge.id == old.id) else {
            return edges;
        };

        let previous = edges.remove(index);
        let id = reconnected_edge_id(&previous.id, &connection, options, EdgeIdFormat::Injective);

        edges.push(ControllerEdge {
            id,
            source: connection.source,
            source_handle: connection.source_handle,
            target: connection.target,
            target_handle: connection.target_handle,
            ..previous
        });

        edges
    }
}

/// The id a reconnected edge keeps or regenerates.
///
/// `format` is the controller's id format: the geometry helpers always use
/// the injective default, while the controller honors its configured
/// [`ControllerConfig::edge_id_format`].
fn reconnected_edge_id(
    previous_id: &str,
    connection: &Connection,
    options: ReconnectOptions,
    format: EdgeIdFormat,
) -> String {
    if !options.should_replace_id {
        return previous_id.to_owned();
    }

    format_edge_id_of(
        &connection.source,
        connection.source_handle.as_deref(),
        &connection.target,
        connection.target_handle.as_deref(),
        format,
    )
}

/// Formats the id of a connection in the injective default format.
fn format_edge_id(
    source: &str,
    source_handle: Option<&str>,
    target: &str,
    target_handle: Option<&str>,
) -> String {
    format_edge_id_of(
        source,
        source_handle,
        target,
        target_handle,
        EdgeIdFormat::Injective,
    )
}

/// Formats the id of a connection in `format`.
///
/// The injective form brackets each handle and joins the endpoints with `->`,
/// escaping `\`, `[`, `]` and `>` inside every part, so two connections share
/// an id only when they are the same connection. The legacy form concatenates
/// the parts like the reference and can collide.
fn format_edge_id_of(
    source: &str,
    source_handle: Option<&str>,
    target: &str,
    target_handle: Option<&str>,
    format: EdgeIdFormat,
) -> String {
    match format {
        EdgeIdFormat::Legacy => format!(
            "{EDGE_ID_PREFIX}{}{}-{}{}",
            source,
            source_handle.unwrap_or(""),
            target,
            target_handle.unwrap_or(""),
        ),
        EdgeIdFormat::Injective => format!(
            "{EDGE_ID_PREFIX}{}[{}]->{}[{}]",
            escape_id_part(source),
            escape_id_part(source_handle.unwrap_or("")),
            escape_id_part(target),
            escape_id_part(target_handle.unwrap_or("")),
        ),
    }
}

/// Escapes the injective form's delimiters inside one id part.
///
/// `\`, `[` and `]` are what unambiguity needs; `>` is escaped too so a naive
/// `split("->")` reader cannot mistake a part for the framing either. `-` is
/// deliberately not escaped: framing always pivots on an unescaped bracket.
fn escape_id_part(part: &str) -> String {
    let mut escaped = String::with_capacity(part.len());

    for character in part.chars() {
        if matches!(character, '\\' | '[' | ']' | '>') {
            escaped.push('\\');
        }

        escaped.push(character);
    }

    escaped
}

/// Whether two edges connect the same endpoints under the reference's
/// falsy-handle rule.
fn same_edge(a: &ControllerEdge, b: &ControllerEdge) -> bool {
    a.source == b.source
        && a.target == b.target
        && normalized_handle(a.source_handle.as_deref())
            == normalized_handle(b.source_handle.as_deref())
        && normalized_handle(a.target_handle.as_deref())
            == normalized_handle(b.target_handle.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(got: f64, want: f64, context: &str) {
        assert!(
            (got - want).abs() < 1e-9,
            "{context}: got {got}, want {want}",
        );
    }

    #[expect(
        clippy::default_trait_access,
        reason = "serde_json's map type is not nameable from this crate"
    )]
    fn object(entries: &[(&str, JsonValue)]) -> JsonValue {
        let mut value = JsonValue::Object(Default::default());
        let Some(map) = value.as_object_mut() else {
            return value;
        };
        for (key, entry) in entries {
            map.insert((*key).to_owned(), entry.clone());
        }
        value
    }

    fn node(id: &str, x: f64, y: f64) -> ControllerNode {
        ControllerNode {
            id: id.to_owned(),
            x,
            y,
            width: None,
            height: None,
            selected: false,
            label: None,
            draggable: None,
            kind: None,
            data: JsonValue::Null,
            ..Default::default()
        }
    }

    fn sized_node(id: &str, x: f64, y: f64, width: f64, height: f64) -> ControllerNode {
        ControllerNode {
            width: Some(width),
            height: Some(height),
            ..node(id, x, y)
        }
    }

    fn edge(id: &str, source: &str, target: &str) -> ControllerEdge {
        ControllerEdge {
            id: id.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            source_handle: None,
            target_handle: None,
            selected: false,
            data: JsonValue::Null,
            ..ControllerEdge::default()
        }
    }

    fn connection(source: &str, target: &str) -> Connection {
        Connection {
            source: source.to_owned(),
            source_handle: None,
            target: target.to_owned(),
            target_handle: None,
        }
    }

    fn controller(nodes: Vec<ControllerNode>, edges: Vec<ControllerEdge>) -> Controller {
        Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: nodes,
            initial_edges: edges,
            ..ControllerConfig::default()
        })
    }

    fn controller_with_data(data: JsonValue) -> Controller {
        controller(
            vec![ControllerNode {
                data,
                ..node("a", 0.0, 0.0)
            }],
            vec![],
        )
    }

    fn node_data(flow: &Controller, id: &str) -> JsonValue {
        flow.get_node(id.to_owned()).expect("the node exists").data
    }

    /// A small deterministic property runner: fixed seed, limited cases.
    fn property_runner() -> proptest::test_runner::TestRunner {
        use proptest::test_runner::{Config, RngAlgorithm, TestRng};

        proptest::test_runner::TestRunner::new_with_rng(
            Config {
                cases: 256,
                failure_persistence: None,
                ..Config::default()
            },
            TestRng::deterministic_rng(RngAlgorithm::XorShift),
        )
    }

    #[test]
    fn new_starts_empty_with_identity_viewport() {
        let flow = Controller::new(ControllerConfig::default());

        assert!(flow.get_nodes().is_empty(), "a new controller has no nodes");
        assert!(flow.get_edges().is_empty(), "a new controller has no edges");
        assert_eq!(
            flow.get_viewport(),
            Viewport::default(),
            "a new controller starts at the identity viewport",
        );
        assert_close(flow.get_zoom(), 1.0, "the default zoom is 1");
        assert!(
            !flow.viewport_initialized(),
            "no view size has been reported yet",
        );
    }

    #[test]
    fn new_honors_the_config_and_its_zoom_limits() {
        let mut flow = Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: vec![node("a", 10.0, 20.0)],
            initial_edges: vec![edge("e", "a", "b")],
            viewport: Some(Viewport {
                x: 10.0,
                y: 20.0,
                zoom: 1.5,
            }),
            min_zoom: Some(0.25),
            max_zoom: Some(4.0),
            translate_extent: None,
            edge_id_format: EdgeIdFormat::Injective,
        });

        assert_eq!(
            flow.get_node("a".to_owned()),
            Some(node("a", 10.0, 20.0)),
            "the initial node must be readable",
        );
        assert_eq!(
            flow.get_edge("e".to_owned()),
            Some(edge("e", "a", "b")),
            "the initial edge must be readable",
        );
        assert_eq!(
            flow.get_viewport(),
            Viewport {
                x: 10.0,
                y: 20.0,
                zoom: 1.5,
            },
            "the configured viewport must be used",
        );

        flow.set_view_size(1200.0, 700.0);
        flow.zoom_to(10.0);
        assert_close(flow.get_zoom(), 4.0, "the custom maximum must clamp");
        flow.zoom_to(0.01);
        assert_close(flow.get_zoom(), 0.25, "the custom minimum must clamp");
    }

    #[test]
    fn invalid_zoom_limits_fall_back_to_the_defaults() {
        let mut flow = Controller::new(ControllerConfig {
            node_origin: None,
            min_zoom: Some(2.0),
            max_zoom: Some(0.5),
            ..ControllerConfig::default()
        });
        flow.set_view_size(1200.0, 700.0);

        flow.zoom_to(10.0);
        assert_close(flow.get_zoom(), 2.0, "a descending range falls back to 2");
        flow.zoom_to(0.01);
        assert_close(flow.get_zoom(), 0.5, "a descending range falls back to 0.5");
    }

    #[test]
    fn each_zoom_limit_defaults_on_its_own() {
        let mut min_only = Controller::new(ControllerConfig {
            node_origin: None,
            min_zoom: Some(0.25),
            ..ControllerConfig::default()
        });
        min_only.set_view_size(1200.0, 700.0);

        min_only.zoom_to(0.01);
        assert_close(
            min_only.get_zoom(),
            0.25,
            "a lone minimum must apply with the default maximum",
        );
        min_only.zoom_to(10.0);
        assert_close(min_only.get_zoom(), 2.0, "the default maximum still clamps");

        let mut max_only = Controller::new(ControllerConfig {
            node_origin: None,
            max_zoom: Some(4.0),
            ..ControllerConfig::default()
        });
        max_only.set_view_size(1200.0, 700.0);

        max_only.zoom_to(10.0);
        assert_close(
            max_only.get_zoom(),
            4.0,
            "a lone maximum must apply with the default minimum",
        );
        max_only.zoom_to(0.01);
        assert_close(max_only.get_zoom(), 0.5, "the default minimum still clamps");
    }

    #[test]
    fn non_finite_zooms_are_rejected() {
        let mut flow = controller(vec![], vec![]);
        flow.set_view_size(1200.0, 700.0);

        flow.set_viewport(Viewport {
            x: f64::NAN,
            y: f64::NAN,
            zoom: f64::NAN,
        });
        assert_eq!(
            flow.get_viewport(),
            Viewport::default(),
            "a NaN zoom must not poison the viewport",
        );

        flow.zoom_to(f64::NAN);
        assert_eq!(
            flow.get_viewport(),
            Viewport::default(),
            "a NaN zoom_to must be a no-op",
        );

        flow.set_center(100.0, 50.0, Some(f64::NAN));
        assert_eq!(
            flow.get_viewport(),
            Viewport::default(),
            "a NaN set_center zoom must be a no-op",
        );

        for (x, y, label) in [
            (f64::NAN, 50.0, "a NaN set_center x"),
            (f64::INFINITY, 50.0, "an infinite set_center x"),
            (f64::NEG_INFINITY, 50.0, "a negative-infinite set_center x"),
            (100.0, f64::NAN, "a NaN set_center y"),
            (100.0, f64::INFINITY, "an infinite set_center y"),
            (100.0, f64::NEG_INFINITY, "a negative-infinite set_center y"),
        ] {
            flow.set_center(x, y, Some(1.0));
            assert_eq!(
                flow.get_viewport(),
                Viewport::default(),
                "{label} must be a no-op",
            );

            let mut queued = controller(vec![], vec![]);
            queued.set_center(x, y, Some(1.0));
            queued.set_view_size(1200.0, 700.0);
            assert_eq!(
                queued.get_viewport(),
                Viewport::default(),
                "{label} queued before the size must not poison the viewport",
            );
        }
    }

    fn demo_extent() -> Rect {
        Rect {
            x: -200.0,
            y: -200.0,
            width: 1400.0,
            height: 1000.0,
        }
    }

    fn assert_viewport_inside(viewport: Viewport, width: f64, height: f64, extent: Rect) {
        let core = viewport;
        let top_left = core.screen_to_flow(Point { x: 0.0, y: 0.0 });
        let bottom_right = core.screen_to_flow(Point {
            x: width,
            y: height,
        });
        let epsilon = 1e-9;

        assert!(
            top_left.x >= extent.x - epsilon
                && top_left.y >= extent.y - epsilon
                && bottom_right.x <= extent.x + extent.width + epsilon
                && bottom_right.y <= extent.y + extent.height + epsilon,
            "the visible rectangle ({top_left:?}..{bottom_right:?}) must stay inside {extent:?}",
        );
    }

    #[test]
    fn extent_clamps_out_of_range_writes() {
        let mut flow = Controller::new(ControllerConfig {
            node_origin: None,
            translate_extent: Some(Extent::Rect(demo_extent())),
            ..ControllerConfig::default()
        });
        flow.set_view_size(900.0, 600.0);

        flow.set_viewport(Viewport {
            x: 5000.0,
            y: 5000.0,
            zoom: 1.0,
        });
        let set = flow.get_viewport();
        assert_close(set.x, 200.0, "a far-right write must clamp its left edge");
        assert_close(set.y, 200.0, "a far-bottom write must clamp its top edge");
        assert_close(set.zoom, 1.0, "constraining must not change the zoom");
        assert_viewport_inside(set, 900.0, 600.0, demo_extent());

        flow.set_viewport(Viewport::default());
        flow.set_center(5000.0, 5000.0, Some(1.0));
        assert_viewport_inside(flow.get_viewport(), 900.0, 600.0, demo_extent());

        flow.set_viewport(Viewport::default());
        flow.zoom_to(1.5);
        assert_viewport_inside(flow.get_viewport(), 900.0, 600.0, demo_extent());

        flow.set_viewport(Viewport {
            x: 5000.0,
            y: 5000.0,
            zoom: 9.0,
        });
        let clamped = flow.get_viewport();
        assert_close(clamped.zoom, 2.0, "the zoom must clamp before the extent");
        assert_viewport_inside(clamped, 900.0, 600.0, demo_extent());
    }

    #[test]
    fn fit_honors_the_extent() {
        let mut flow = Controller::new(ControllerConfig {
            node_origin: None,
            translate_extent: Some(Extent::Rect(demo_extent())),
            ..ControllerConfig::default()
        });
        flow.set_view_size(900.0, 600.0);

        flow.fit_bounds(
            Rect {
                x: 5000.0,
                y: 5000.0,
                width: 100.0,
                height: 100.0,
            },
            None,
        );

        assert_viewport_inside(flow.get_viewport(), 900.0, 600.0, demo_extent());

        let mut nodes = Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: vec![sized_node("far", 5000.0, 5000.0, 150.0, 56.0)],
            translate_extent: Some(Extent::Rect(demo_extent())),
            ..ControllerConfig::default()
        });
        nodes.set_view_size(900.0, 600.0);
        nodes.fit_view(None);

        assert_viewport_inside(nodes.get_viewport(), 900.0, 600.0, demo_extent());
    }

    #[test]
    fn without_an_extent_writes_keep_their_translation() {
        let mut flow = Controller::new(ControllerConfig::default());
        flow.set_view_size(900.0, 600.0);

        flow.set_viewport(Viewport {
            x: 5000.0,
            y: -5000.0,
            zoom: 1.0,
        });

        assert_eq!(
            flow.get_viewport(),
            Viewport {
                x: 5000.0,
                y: -5000.0,
                zoom: 1.0,
            },
            "a controller without an extent must not move the translation",
        );
    }

    #[test]
    fn unknown_ids_change_nothing() {
        let mut flow = controller(
            vec![ControllerNode {
                label: Some("A".to_owned()),
                data: object(&[("kind", JsonValue::from("start"))]),
                ..node("a", 10.0, 20.0)
            }],
            vec![edge("e", "a", "b")],
        );

        flow.update_node(
            "missing".to_owned(),
            ControllerNodePatch {
                x: 99.0.into(),
                label: "Ghost".to_owned().into(),
                ..ControllerNodePatch::default()
            },
        );
        flow.update_node_data(
            "missing".to_owned(),
            object(&[("k", JsonValue::from(1))]),
            None,
        );
        flow.update_edge(
            "missing".to_owned(),
            ControllerEdgePatch {
                target: "z".to_owned().into(),
                ..ControllerEdgePatch::default()
            },
        );
        flow.update_edge_data(
            "missing".to_owned(),
            object(&[("k", JsonValue::from(1))]),
            None,
        );

        assert_eq!(
            flow.get_node("a".to_owned()),
            Some(ControllerNode {
                label: Some("A".to_owned()),
                data: object(&[
                    ("kind", JsonValue::from("start")),
                    ("label", JsonValue::from("A")),
                ]),
                ..node("a", 10.0, 20.0)
            }),
            "an unknown id must leave the node alone",
        );
        assert_eq!(
            flow.get_edges(),
            vec![edge("e", "a", "b")],
            "an unknown id must leave the edge alone",
        );
    }

    #[test]
    fn add_nodes_resolves_duplicate_ids_last_wins() {
        let mut flow = controller(vec![], vec![]);

        flow.add_nodes(vec![
            ControllerNode {
                label: Some("First".to_owned()),
                ..node("b", 1.0, 1.0)
            },
            node("b", 2.0, 2.0),
        ]);

        let nodes = flow.get_nodes();
        assert_eq!(nodes.len(), 1, "one call cannot add one id twice");
        assert_close(nodes[0].x, 2.0, "the last duplicate wins");
        assert_eq!(
            nodes[0].label, None,
            "the winning duplicate's (absent) label is the one kept",
        );
    }

    #[test]
    fn add_nodes_with_only_existing_ids_notifies_no_one() {
        let mut flow = controller(vec![node("a", 10.0, 20.0)], vec![]);

        flow.add_nodes(vec![node("a", 999.0, 999.0)]);

        assert_eq!(
            flow.get_node("a".to_owned()),
            Some(node("a", 10.0, 20.0)),
            "an add of only existing ids must leave the node alone",
        );
    }

    #[test]
    fn unknown_ids_have_no_node_or_edge() {
        let flow = controller(vec![node("a", 0.0, 0.0)], vec![edge("e", "a", "b")]);

        assert_eq!(flow.get_node("missing".to_owned()), None);
        assert_eq!(flow.get_edge("missing".to_owned()), None);
    }

    #[test]
    fn node_labels_are_read_from_the_data() {
        let data_node = ControllerNode {
            label: None,
            data: object(&[("label", JsonValue::from("From data"))]),
            ..node("a", 0.0, 0.0)
        };
        let flow = controller(vec![data_node], vec![]);
        assert_eq!(
            flow.get_node("a".to_owned())
                .expect("the node exists")
                .label
                .as_deref(),
            Some("From data"),
            "the authored label mirrors `data.label`",
        );

        let seeded = controller(
            vec![ControllerNode {
                label: Some("Named".to_owned()),
                data: JsonValue::Null,
                ..node("a", 0.0, 0.0)
            }],
            vec![],
        );
        assert_eq!(
            seeded
                .get_node("a".to_owned())
                .expect("the node exists")
                .data,
            object(&[("label", JsonValue::from("Named"))]),
            "a label input seeds the data label key when data has none",
        );

        let empty = controller(
            vec![ControllerNode {
                data: object(&[("label", JsonValue::from(""))]),
                ..node("a", 0.0, 0.0)
            }],
            vec![],
        );
        assert_eq!(
            empty
                .get_node("a".to_owned())
                .expect("the node exists")
                .label,
            None,
            "an empty data label is not a label",
        );
    }

    #[test]
    fn set_nodes_replaces_every_node_and_its_labels() {
        let mut flow = controller(
            vec![ControllerNode {
                label: Some("Old".to_owned()),
                ..node("old", 0.0, 0.0)
            }],
            vec![],
        );

        flow.set_nodes(vec![ControllerNode {
            label: Some("New".to_owned()),
            data: object(&[("label", JsonValue::from("New"))]),
            ..node("new", 5.0, 6.0)
        }]);

        let nodes = flow.get_nodes();
        assert_eq!(nodes.len(), 1, "set_nodes must replace the whole list");
        assert_eq!(nodes[0].id, "new", "the old node must be gone");
        assert_eq!(nodes[0].label.as_deref(), Some("New"));
        assert_eq!(
            nodes[0].data,
            object(&[("label", JsonValue::from("New"))]),
            "the node's data must be kept",
        );
    }

    #[test]
    fn add_nodes_appends_new_ids_and_suppresses_existing_ones() {
        let mut flow = controller(
            vec![ControllerNode {
                label: Some("A".to_owned()),
                ..node("a", 10.0, 20.0)
            }],
            vec![],
        );

        flow.add_nodes(vec![
            ControllerNode {
                label: Some("Ignored".to_owned()),
                ..node("a", 999.0, 999.0)
            },
            ControllerNode {
                label: Some("B".to_owned()),
                ..node("b", 30.0, 40.0)
            },
        ]);

        let nodes = flow.get_nodes();
        assert_eq!(nodes.len(), 2, "only the new node is appended");
        assert_eq!(nodes[0].id, "a");
        assert_close(nodes[0].x, 10.0, "an existing node keeps its position");
        assert_eq!(
            nodes[0].label.as_deref(),
            Some("A"),
            "an existing node keeps its label",
        );
        assert_eq!(nodes[1].id, "b");
        assert_eq!(nodes[1].label.as_deref(), Some("B"));
    }

    #[test]
    fn set_edges_replaces_and_add_edges_deduplicates_ids() {
        let mut flow = controller(vec![], vec![edge("e1", "a", "b")]);

        flow.set_edges(vec![edge("e2", "b", "c")]);
        assert_eq!(
            flow.get_edges(),
            vec![edge("e2", "b", "c")],
            "set_edges must replace the whole list",
        );

        flow.add_edges(vec![edge("e2", "x", "y"), edge("e3", "c", "d")]);
        let edges = flow.get_edges();
        assert_eq!(edges.len(), 2, "an existing id is not appended twice");
        assert_eq!(edges[0].id, "e2", "the existing edge is unchanged");
        assert_eq!(edges[0].source, "b");
        assert_eq!(edges[1].id, "e3");
    }

    #[test]
    fn update_node_writes_only_the_set_fields() {
        let mut flow = controller(
            vec![ControllerNode {
                width: Some(150.0),
                height: Some(56.0),
                label: Some("A".to_owned()),
                data: object(&[("kind", JsonValue::from("start"))]),
                ..node("a", 10.0, 20.0)
            }],
            vec![],
        );

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                x: 50.0.into(),
                selected: true.into(),
                label: "A2".to_owned().into(),
                ..ControllerNodePatch::default()
            },
        );

        let updated = flow
            .get_node("a".to_owned())
            .expect("the node still exists");
        assert_close(updated.x, 50.0, "the set x must be written");
        assert_close(updated.y, 20.0, "the unset y must be kept");
        assert_close(
            updated.width.expect("the width stays set"),
            150.0,
            "the unset width must be kept",
        );
        assert!(updated.selected, "the set selection flag is written");
        assert_eq!(updated.label.as_deref(), Some("A2"));
        assert_eq!(
            updated.data,
            object(&[
                ("kind", JsonValue::from("start")),
                ("label", JsonValue::from("A2")),
            ]),
            "a label patch writes the label data key and keeps the rest",
        );

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                y: 80.0.into(),
                ..ControllerNodePatch::default()
            },
        );
        let moved = flow
            .get_node("a".to_owned())
            .expect("the node still exists");
        assert_close(moved.x, 50.0, "a y-only update keeps x");
        assert_close(moved.y, 80.0, "a y-only update writes y");
    }

    #[test]
    fn update_nodes_applies_every_patch_and_notifies_once() {
        let mut flow = controller(
            vec![
                node("a", 10.0, 20.0),
                node("b", 100.0, 200.0),
                node("c", 300.0, 400.0),
            ],
            vec![],
        );
        let notices = Rc::new(std::cell::Cell::new(0_usize));
        let count = Rc::clone(&notices);
        let _stop = flow.on_nodes_change_native(move |_nodes| count.set(count.get() + 1));

        flow.update_nodes(vec![
            ControllerNodeUpdate {
                id: "a".to_owned(),
                patch: ControllerNodePatch {
                    x: 50.0.into(),
                    selected: true.into(),
                    ..ControllerNodePatch::default()
                },
            },
            ControllerNodeUpdate {
                id: "missing".to_owned(),
                patch: ControllerNodePatch {
                    x: 1.0.into(),
                    ..ControllerNodePatch::default()
                },
            },
            ControllerNodeUpdate {
                id: "b".to_owned(),
                patch: ControllerNodePatch {
                    y: 250.0.into(),
                    ..ControllerNodePatch::default()
                },
            },
        ]);

        assert_eq!(notices.get(), 1, "one batch notifies exactly once");

        let a = flow.get_node("a".to_owned()).expect("a exists");
        assert_close(a.x, 50.0, "the batched x write lands");
        assert_close(a.y, 20.0, "the unset axis keeps its value");
        assert!(a.selected, "the batched selection write lands");

        let b = flow.get_node("b".to_owned()).expect("b exists");
        assert_close(b.x, 100.0, "the other axis keeps its value");
        assert_close(b.y, 250.0, "the batched y write lands");

        let c = flow.get_node("c".to_owned()).expect("c exists");
        assert_close(c.x, 300.0, "an unpatched node keeps its box");

        flow.update_nodes(vec![ControllerNodeUpdate {
            id: "missing".to_owned(),
            patch: ControllerNodePatch {
                x: 2.0.into(),
                ..ControllerNodePatch::default()
            },
        }]);
        assert_eq!(notices.get(), 1, "an unknown-only batch notifies no one");
    }

    #[test]
    fn update_nodes_duplicate_ids_apply_sequentially() {
        let mut flow = controller(
            vec![ControllerNode {
                data: object(&[("kind", JsonValue::from("start"))]),
                ..node("a", 10.0, 20.0)
            }],
            vec![],
        );

        // Two entries on different axes land both, as sequential calls do.
        flow.update_nodes(vec![
            ControllerNodeUpdate {
                id: "a".to_owned(),
                patch: ControllerNodePatch {
                    x: 50.0.into(),
                    ..ControllerNodePatch::default()
                },
            },
            ControllerNodeUpdate {
                id: "a".to_owned(),
                patch: ControllerNodePatch {
                    y: 250.0.into(),
                    ..ControllerNodePatch::default()
                },
            },
        ]);

        let moved = flow.get_node("a".to_owned()).expect("a exists");
        assert_close(moved.x, 50.0, "the first entry's axis lands");
        assert_close(moved.y, 250.0, "the second entry's axis lands");

        // A data entry then a label entry: both are present afterwards,
        // because the label resolved against the data the first entry left.
        flow.update_nodes(vec![
            ControllerNodeUpdate {
                id: "a".to_owned(),
                patch: ControllerNodePatch {
                    data: object(&[("extra", JsonValue::from(true))]).into(),
                    ..ControllerNodePatch::default()
                },
            },
            ControllerNodeUpdate {
                id: "a".to_owned(),
                patch: ControllerNodePatch {
                    label: "L2".to_owned().into(),
                    ..ControllerNodePatch::default()
                },
            },
        ]);

        let labelled = flow.get_node("a".to_owned()).expect("a exists");
        assert_eq!(
            labelled.data,
            object(&[
                ("extra", JsonValue::from(true)),
                ("label", JsonValue::from("L2")),
            ]),
            "the label lands on the payload the data entry left",
        );

        // And the reverse order follows the sequence too: a data entry
        // after a label entry replaces the payload wholesale.
        flow.update_nodes(vec![
            ControllerNodeUpdate {
                id: "a".to_owned(),
                patch: ControllerNodePatch {
                    label: "L3".to_owned().into(),
                    ..ControllerNodePatch::default()
                },
            },
            ControllerNodeUpdate {
                id: "a".to_owned(),
                patch: ControllerNodePatch {
                    data: object(&[("only", JsonValue::from(1))]).into(),
                    ..ControllerNodePatch::default()
                },
            },
        ]);

        let replaced = flow.get_node("a".to_owned()).expect("a exists");
        assert_eq!(
            replaced.data,
            object(&[("only", JsonValue::from(1))]),
            "the later data entry replaces, exactly as sequential calls do",
        );
    }

    #[test]
    fn update_nodes_unknown_interleaved_duplicate_keeps_last_kind() {
        let mut flow = controller(vec![node("a", 10.0, 20.0)], vec![]);
        let notices = Rc::new(std::cell::Cell::new(0_usize));
        let count = Rc::clone(&notices);
        let _stop = flow.on_nodes_change_native(move |_nodes| count.set(count.get() + 1));

        flow.update_nodes(vec![
            ControllerNodeUpdate {
                id: "a".to_owned(),
                patch: ControllerNodePatch {
                    kind: "alpha".to_owned().into(),
                    ..ControllerNodePatch::default()
                },
            },
            ControllerNodeUpdate {
                id: "missing".to_owned(),
                patch: ControllerNodePatch {
                    x: 99.0.into(),
                    ..ControllerNodePatch::default()
                },
            },
            ControllerNodeUpdate {
                id: "a".to_owned(),
                patch: ControllerNodePatch {
                    kind: "beta".to_owned().into(),
                    ..ControllerNodePatch::default()
                },
            },
        ]);

        assert_eq!(notices.get(), 1, "the whole batch notifies exactly once");

        let updated = flow.get_node("a".to_owned()).expect("a exists");
        assert_eq!(
            updated.kind.as_deref(),
            Some("beta"),
            "the last duplicate entry's kind wins",
        );
        assert_close(updated.x, 10.0, "the skipped entry wrote nothing");
    }

    #[test]
    fn update_edges_applies_every_patch_and_notifies_once() {
        let mut flow = controller(vec![], vec![edge("e1", "a", "b"), edge("e2", "c", "d")]);
        let notices = Rc::new(std::cell::Cell::new(0_usize));
        let count = Rc::clone(&notices);
        let _stop = flow.on_edges_change_native(move |_edges| count.set(count.get() + 1));

        flow.update_edges(vec![
            ControllerEdgeUpdate {
                id: "e1".to_owned(),
                patch: ControllerEdgePatch {
                    selected: true.into(),
                    ..ControllerEdgePatch::default()
                },
            },
            ControllerEdgeUpdate {
                id: "missing".to_owned(),
                patch: ControllerEdgePatch {
                    selected: true.into(),
                    ..ControllerEdgePatch::default()
                },
            },
            ControllerEdgeUpdate {
                id: "e2".to_owned(),
                patch: ControllerEdgePatch {
                    selected: true.into(),
                    ..ControllerEdgePatch::default()
                },
            },
        ]);

        assert_eq!(notices.get(), 1, "one batch notifies exactly once");
        assert!(
            flow.get_edge("e1".to_owned()).expect("e1 exists").selected,
            "the first batched flag lands",
        );
        assert!(
            flow.get_edge("e2".to_owned()).expect("e2 exists").selected,
            "the second batched flag lands",
        );
    }

    #[test]
    fn update_edges_repeated_id_later_entry_wins() {
        let mut flow = controller(vec![], vec![edge("e1", "a", "b")]);
        let notices = Rc::new(std::cell::Cell::new(0_usize));
        let count = Rc::clone(&notices);
        let _stop = flow.on_edges_change_native(move |_edges| count.set(count.get() + 1));

        flow.update_edges(vec![
            ControllerEdgeUpdate {
                id: "e1".to_owned(),
                patch: ControllerEdgePatch {
                    selected: true.into(),
                    ..ControllerEdgePatch::default()
                },
            },
            ControllerEdgeUpdate {
                id: "e1".to_owned(),
                patch: ControllerEdgePatch {
                    selected: false.into(),
                    ..ControllerEdgePatch::default()
                },
            },
        ]);

        assert_eq!(notices.get(), 1, "one batch notifies exactly once");
        assert!(
            !flow.get_edge("e1".to_owned()).expect("e1 exists").selected,
            "the later duplicate entry wins, as sequential calls do",
        );
    }

    #[test]
    fn dropping_the_native_stop_unregisters_its_listener() {
        let mut flow = controller(vec![node("a", 10.0, 20.0)], vec![]);
        let notices = Rc::new(std::cell::Cell::new(0_usize));
        let count = Rc::clone(&notices);
        let stop = flow.on_nodes_change_native(move |_nodes| count.set(count.get() + 1));

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                x: 50.0.into(),
                ..ControllerNodePatch::default()
            },
        );
        assert_eq!(notices.get(), 1, "the live listener hears the change");
        assert_eq!(
            flow.nodes_native.borrow().len(),
            1,
            "the listener stays registered while its stop lives",
        );

        drop(stop);

        assert_eq!(
            flow.nodes_native.borrow().len(),
            0,
            "dropping the stop removes the listener exactly once",
        );

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                x: 60.0.into(),
                ..ControllerNodePatch::default()
            },
        );
        assert_eq!(notices.get(), 1, "the dropped listener hears nothing more");

        // Dropping a stop after its controller is gone is a no-op, and the
        // weak capture must not keep the listener list alive.
        let weak_list;
        let orphan_stop = {
            let gone = controller(vec![node("a", 10.0, 20.0)], vec![]);
            weak_list = Rc::downgrade(&gone.nodes_native);
            gone.on_nodes_change_native(move |_nodes| {})
        };
        assert!(
            weak_list.upgrade().is_none(),
            "the stop's weak capture must not keep the listener list alive",
        );
        drop(orphan_stop);
    }

    #[test]
    fn update_node_clears_axes_to_zero() {
        let mut flow = controller(vec![node("a", 10.0, 20.0)], vec![]);

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                x: PatchField::Clear,
                ..ControllerNodePatch::default()
            },
        );
        let cleared = flow.get_node("a".to_owned()).expect("the node exists");
        assert_close(cleared.x, 0.0, "a cleared x writes 0");
        assert_close(cleared.y, 20.0, "a cleared x leaves y alone");

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                y: PatchField::Clear,
                ..ControllerNodePatch::default()
            },
        );
        let cleared = flow.get_node("a".to_owned()).expect("the node exists");
        assert_close(cleared.x, 0.0, "a cleared y leaves x alone");
        assert_close(cleared.y, 0.0, "a cleared y writes 0");

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                x: 30.0.into(),
                y: 40.0.into(),
                ..ControllerNodePatch::default()
            },
        );
        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                x: PatchField::Clear,
                y: PatchField::Clear,
                ..ControllerNodePatch::default()
            },
        );
        let cleared = flow.get_node("a".to_owned()).expect("the node exists");
        assert_close(cleared.x, 0.0, "both axes cleared write 0 for x");
        assert_close(cleared.y, 0.0, "both axes cleared write 0 for y");

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                x: 50.0.into(),
                y: PatchField::Clear,
                ..ControllerNodePatch::default()
            },
        );
        let moved = flow.get_node("a".to_owned()).expect("the node exists");
        assert_close(moved.x, 50.0, "a set x writes its value");
        assert_close(moved.y, 0.0, "a cleared y writes 0 alongside a set x");
    }

    #[test]
    fn label_patch_keeps_a_non_object_payload() {
        let mut flow = controller(
            vec![ControllerNode {
                data: JsonValue::from("scalar payload"),
                ..node("a", 0.0, 0.0)
            }],
            vec![],
        );

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                label: "Named".to_owned().into(),
                ..ControllerNodePatch::default()
            },
        );

        let updated = flow
            .get_node("a".to_owned())
            .expect("the node still exists");
        assert_eq!(
            updated.data,
            JsonValue::from("scalar payload"),
            "a label patch must not replace a non-object payload",
        );
        assert_eq!(
            updated.label, None,
            "a scalar payload has no label key to read",
        );
    }

    #[test]
    fn update_node_data_and_label_set_applies_the_label_to_the_new_payload() {
        let mut flow = controller_with_data(object(&[
            ("kind", JsonValue::from("start")),
            ("label", JsonValue::from("Old")),
            ("stale", JsonValue::from(1)),
        ]));

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                data: object(&[("fresh", JsonValue::from(true))]).into(),
                label: "New".to_owned().into(),
                ..ControllerNodePatch::default()
            },
        );

        let updated = flow.get_node("a".to_owned()).expect("the node exists");

        assert_eq!(
            updated.data,
            object(&[
                ("fresh", JsonValue::from(true)),
                ("label", JsonValue::from("New")),
            ]),
            "the label must land on the new payload, with no keys from the old one",
        );
        assert_eq!(updated.label.as_deref(), Some("New"));
    }

    #[test]
    fn update_node_data_set_and_label_clear_removes_the_label_from_the_new_payload() {
        let mut flow = controller_with_data(object(&[
            ("label", JsonValue::from("Old")),
            ("stale", JsonValue::from(9)),
        ]));

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                data: object(&[
                    ("keep", JsonValue::from(1)),
                    ("label", JsonValue::from("ToClear")),
                ])
                .into(),
                label: PatchField::Clear,
                ..ControllerNodePatch::default()
            },
        );

        let updated = flow.get_node("a".to_owned()).expect("the node exists");

        assert_eq!(
            updated.data,
            object(&[("keep", JsonValue::from(1))]),
            "clearing the label must remove only its key from the new payload",
        );
        assert_eq!(updated.label, None);
    }

    #[test]
    fn update_node_data_clear_and_label_set_writes_only_the_label() {
        let mut flow = controller_with_data(object(&[
            ("keep", JsonValue::from(1)),
            ("label", JsonValue::from("Old")),
        ]));

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                data: PatchField::Clear,
                label: "New".to_owned().into(),
                ..ControllerNodePatch::default()
            },
        );

        let updated = flow.get_node("a".to_owned()).expect("the node exists");

        assert_eq!(
            updated.data,
            object(&[("label", JsonValue::from("New"))]),
            "a cleared payload starts from null, so only the label object remains",
        );
        assert_eq!(updated.label.as_deref(), Some("New"));
    }

    #[test]
    fn update_node_data_clear_and_label_clear_writes_null() {
        let mut flow = controller_with_data(object(&[
            ("keep", JsonValue::from(1)),
            ("label", JsonValue::from("Old")),
        ]));

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                data: PatchField::Clear,
                label: PatchField::Clear,
                ..ControllerNodePatch::default()
            },
        );

        assert_eq!(
            node_data(&flow, "a"),
            JsonValue::Null,
            "clearing both fields writes a null payload",
        );
    }

    #[test]
    fn update_node_data_clear_alone_writes_null() {
        let mut flow = controller_with_data(object(&[("keep", JsonValue::from(1))]));

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                data: PatchField::Clear,
                ..ControllerNodePatch::default()
            },
        );

        assert_eq!(
            node_data(&flow, "a"),
            JsonValue::Null,
            "a cleared data field writes a null payload",
        );
    }

    #[test]
    fn update_node_data_set_alone_writes_the_payload_exactly() {
        let mut flow = controller_with_data(object(&[("stale", JsonValue::from(1))]));
        let payload = object(&[
            ("label", JsonValue::from("Given")),
            ("only", JsonValue::from(true)),
        ]);

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                data: payload.clone().into(),
                ..ControllerNodePatch::default()
            },
        );

        assert_eq!(
            node_data(&flow, "a"),
            payload,
            "a data-only patch writes the payload exactly as given",
        );
    }

    #[test]
    fn update_node_label_clear_alone_removes_only_the_label() {
        let mut flow = controller_with_data(object(&[
            ("keep", JsonValue::from(1)),
            ("label", JsonValue::from("Old")),
        ]));

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                label: PatchField::Clear,
                ..ControllerNodePatch::default()
            },
        );

        let updated = flow.get_node("a".to_owned()).expect("the node exists");

        assert_eq!(
            updated.data,
            object(&[("keep", JsonValue::from(1))]),
            "clearing the label alone keeps the other payload keys",
        );
        assert_eq!(updated.label, None);
    }

    #[test]
    fn update_node_label_set_alone_writes_only_the_label() {
        let mut flow = controller_with_data(object(&[("keep", JsonValue::from(1))]));

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                label: "New".to_owned().into(),
                ..ControllerNodePatch::default()
            },
        );

        let updated = flow.get_node("a".to_owned()).expect("the node exists");

        assert_eq!(
            updated.data,
            object(&[
                ("keep", JsonValue::from(1)),
                ("label", JsonValue::from("New")),
            ]),
            "setting the label alone keeps the other payload keys",
        );
        assert_eq!(updated.label.as_deref(), Some("New"));
    }

    #[test]
    fn update_node_data_set_scalar_and_label_set_keeps_the_scalar() {
        let mut flow = controller_with_data(object(&[("keep", JsonValue::from(1))]));

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                data: JsonValue::from("scalar payload").into(),
                label: "Named".to_owned().into(),
                ..ControllerNodePatch::default()
            },
        );

        let updated = flow.get_node("a".to_owned()).expect("the node exists");

        assert_eq!(
            updated.data,
            JsonValue::from("scalar payload"),
            "a label patch must not replace a scalar payload with an object",
        );
        assert_eq!(
            updated.label, None,
            "a scalar payload has no label key to read",
        );
    }

    #[test]
    fn update_node_selected_only_patch_leaves_the_payload_untouched() {
        let payload = object(&[
            ("keep", JsonValue::from(1)),
            ("label", JsonValue::from("Kept")),
        ]);
        let mut flow = controller_with_data(payload.clone());

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                selected: true.into(),
                ..ControllerNodePatch::default()
            },
        );

        let updated = flow.get_node("a".to_owned()).expect("the node exists");

        assert!(updated.selected, "the set selection flag is written");
        assert_eq!(
            updated.data, payload,
            "a patch that sets neither data nor label leaves the payload untouched",
        );
    }

    #[test]
    fn update_node_data_merges_objects_and_replaces_other_patches() {
        let mut flow = controller(
            vec![ControllerNode {
                data: object(&[("a", JsonValue::from(1)), ("b", JsonValue::from(2))]),
                ..node("n", 0.0, 0.0)
            }],
            vec![],
        );

        flow.update_node_data(
            "n".to_owned(),
            object(&[("b", JsonValue::from(9)), ("c", JsonValue::from(3))]),
            None,
        );
        assert_eq!(
            flow.get_node("n".to_owned()).expect("the node exists").data,
            object(&[
                ("a", JsonValue::from(1)),
                ("b", JsonValue::from(9)),
                ("c", JsonValue::from(3)),
            ]),
            "an object patch merges and its keys win",
        );

        flow.update_node_data(
            "n".to_owned(),
            object(&[("only", JsonValue::from(true))]),
            Some(true),
        );
        assert_eq!(
            flow.get_node("n".to_owned()).expect("the node exists").data,
            object(&[("only", JsonValue::from(true))]),
            "replace writes the patch over the payload",
        );

        flow.update_node_data("n".to_owned(), JsonValue::from("text"), None);
        assert_eq!(
            flow.get_node("n".to_owned()).expect("the node exists").data,
            JsonValue::from("text"),
            "a non-object patch replaces the payload",
        );
    }

    #[test]
    fn json_data_merge_follows_object_spread_semantics() {
        let current = object(&[("a", JsonValue::from(1)), ("b", JsonValue::from(2))]);
        let patch = object(&[("b", JsonValue::from(3)), ("c", JsonValue::from(4))]);

        assert_eq!(
            current.merge(&patch),
            object(&[
                ("a", JsonValue::from(1)),
                ("b", JsonValue::from(3)),
                ("c", JsonValue::from(4)),
            ]),
            "object patches merge with the patch's keys winning",
        );

        assert_eq!(
            JsonValue::from("current").merge(&patch),
            patch,
            "an object patch replaces a non-object payload",
        );
        assert_eq!(
            current.merge(&JsonValue::Array(vec![JsonValue::from(1)])),
            JsonValue::Array(vec![JsonValue::from(1)]),
            "a non-object patch replaces the payload",
        );
        assert_eq!(
            JsonValue::Null.merge(&JsonValue::Null),
            JsonValue::Null,
            "null replaces null",
        );
    }

    #[test]
    fn update_edge_writes_only_the_set_fields() {
        let mut flow = controller(vec![], vec![edge("e", "a", "b")]);

        flow.update_edge(
            "e".to_owned(),
            ControllerEdgePatch {
                target: "c".to_owned().into(),
                source_handle: "out".to_owned().into(),
                selected: true.into(),
                data: PatchField::Set(object(&[("weight", JsonValue::from(2))])),
                ..ControllerEdgePatch::default()
            },
        );

        let updated = flow
            .get_edge("e".to_owned())
            .expect("the edge still exists");
        assert_eq!(updated.source, "a", "the unset source must be kept");
        assert_eq!(updated.target, "c", "the set target is written");
        assert_eq!(updated.source_handle.as_deref(), Some("out"));
        assert_eq!(updated.target_handle, None, "the unset handle stays absent");
        assert!(updated.selected);
        assert_eq!(
            updated.data,
            object(&[("weight", JsonValue::from(2))]),
            "an edge update replaces its data with the patch's",
        );
    }

    #[test]
    fn edge_route_fields_round_trip_through_the_controller() {
        use crate::bridge::{EdgeKind, EdgeMarker, EdgePathOptions, MarkerType};

        let mut flow = controller(vec![], vec![edge("e", "a", "b")]);
        let default = flow.get_edge("e".to_owned()).expect("the edge exists");
        assert_eq!(
            default.kind, None,
            "an edge starts without an explicit route",
        );
        assert_eq!(default.path_options, None);
        assert_eq!(default.marker_start, None);
        assert_eq!(default.marker_end, None);

        flow.update_edge(
            "e".to_owned(),
            ControllerEdgePatch {
                kind: EdgeKind::SmoothStep.into(),
                path_options: PatchField::Set(EdgePathOptions {
                    border_radius: Some(8.0),
                    offset: Some(24.0),
                    step_position: Some(0.2),
                    ..EdgePathOptions::default()
                }),
                marker_start: PatchField::Set(EdgeMarker {
                    kind: MarkerType::Arrow,
                    ..EdgeMarker::default()
                }),
                marker_end: PatchField::Set(EdgeMarker {
                    kind: MarkerType::ArrowClosed,
                    width: Some(10.0),
                    ..EdgeMarker::default()
                }),
                ..ControllerEdgePatch::default()
            },
        );

        let updated = flow.get_edge("e".to_owned()).expect("the edge exists");
        assert_eq!(updated.kind, Some(EdgeKind::SmoothStep));
        assert_eq!(
            updated.path_options,
            Some(EdgePathOptions {
                border_radius: Some(8.0),
                offset: Some(24.0),
                step_position: Some(0.2),
                ..EdgePathOptions::default()
            }),
        );
        assert_eq!(
            updated.marker_start,
            Some(EdgeMarker {
                kind: MarkerType::Arrow,
                ..EdgeMarker::default()
            }),
        );
        assert_eq!(
            updated.marker_end,
            Some(EdgeMarker {
                kind: MarkerType::ArrowClosed,
                width: Some(10.0),
                ..EdgeMarker::default()
            }),
        );
    }

    /// A three-node flow with two handled edges, for the query tests.
    fn query_flow() -> Controller {
        controller(
            vec![
                ControllerNode {
                    width: Some(150.0),
                    height: Some(56.0),
                    ..node("a", 0.0, 0.0)
                },
                ControllerNode {
                    width: Some(150.0),
                    height: Some(56.0),
                    ..node("b", 100.0, 0.0)
                },
                ControllerNode {
                    width: Some(150.0),
                    height: Some(56.0),
                    ..node("c", 400.0, 0.0)
                },
            ],
            vec![
                ControllerEdge {
                    source_handle: Some("out".to_owned()),
                    target_handle: Some("in".to_owned()),
                    ..edge("e1", "a", "b")
                },
                ControllerEdge {
                    source_handle: Some("out".to_owned()),
                    target_handle: Some("in".to_owned()),
                    ..edge("e2", "b", "c")
                },
            ],
        )
    }

    #[test]
    fn connections_report_both_endpoints_and_their_edges() {
        use crate::bridge::HandleType;

        let mut flow = query_flow();

        let from_a = flow.get_node_connections("a".to_owned(), None, None);
        assert_eq!(from_a.len(), 1);
        assert_eq!(from_a[0].target, "b");

        let source_b = flow.get_node_connections(
            "b".to_owned(),
            Some(HandleType::Source),
            Some("out".to_owned()),
        );
        assert_eq!(source_b.len(), 1);
        assert_eq!(source_b[0].target, "c");

        let target_b = flow.get_node_connections("b".to_owned(), Some(HandleType::Target), None);
        assert_eq!(target_b.len(), 1);
        assert_eq!(target_b[0].source, "a");

        let handle_only = flow.get_node_connections("b".to_owned(), None, Some("out".to_owned()));
        assert_eq!(
            handle_only.len(),
            2,
            "a handle alone is ignored, the way the reference uses it",
        );

        let after = flow.get_node_connections("a".to_owned(), None, None);
        assert_eq!(after[0].edge_id, "e1", "a connection names its edge");

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                selected: true.into(),
                ..ControllerNodePatch::default()
            },
        );
        let selected = flow.get_node_connections("a".to_owned(), None, None);
        assert_eq!(selected, after, "queries read the current graph");
    }

    #[test]
    fn intersections_report_partial_and_contained_matches() {
        let mut flow = query_flow();

        let overlaps = flow.get_intersecting_nodes("a".to_owned(), None);
        assert_eq!(
            overlaps
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            ["b"],
            "a and b overlap; the node itself and c are not in its own result",
        );

        let contained = flow.get_intersecting_nodes("a".to_owned(), Some(false));
        assert!(
            contained.is_empty(),
            "b is not contained by a, and a is not part of its own result",
        );

        let c = flow.get_intersecting_nodes_in(
            Rect {
                x: 390.0,
                y: 0.0,
                width: 200.0,
                height: 60.0,
            },
            None,
        );
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].id, "c");

        assert!(flow.is_node_intersecting(
            "c".to_owned(),
            Rect {
                x: 400.0,
                y: 0.0,
                width: 10.0,
                height: 10.0
            },
            None,
        ));
        assert!(!flow.is_node_intersecting(
            "a".to_owned(),
            Rect {
                x: 400.0,
                y: 0.0,
                width: 10.0,
                height: 10.0
            },
            None,
        ));

        let boxes = flow.measure(vec!["a".to_owned(), "c".to_owned(), "missing".to_owned()]);
        assert_eq!(boxes.len(), 2);
        assert_eq!(boxes[0].width, 150.0);
        assert_eq!(boxes[1].x, 400.0);

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                width: 220.0.into(),
                ..ControllerNodePatch::default()
            },
        );
        let resized = flow.measure(vec!["a".to_owned()]);
        assert_eq!(resized.len(), 1);
        assert_eq!(
            resized[0].width, 220.0,
            "measure reads the box after a dimension change",
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one property test covers every resolved query variant"
    )]
    fn resolved_queries_match_the_per_id_resolution() {
        use crate::core::graph::{IntersectionMode, get_intersecting_nodes};
        use crate::core::subflows::absolute_box_of;
        use proptest::prelude::{any, prop, prop_assert_eq};

        // Nested chains: node n is a child of n-1 for three of every four
        // nodes, so parent chains resolve through several levels.
        let flow = controller(
            (0..12u32)
                .map(|index| ControllerNode {
                    parent_id: (index % 4 != 0).then(|| format!("n{}", index - 1)),
                    ..sized_node(
                        &format!("n{index}"),
                        f64::from(index) * 30.0,
                        f64::from(index % 3) * 40.0,
                        100.0,
                        50.0,
                    )
                })
                // One duplicate id: the resolver places it once from the last
                // entry and every copy shares that box.
                .chain([sized_node("n0", 500.0, 500.0, 100.0, 50.0)])
                .collect(),
            vec![],
        );
        let node_ids: Vec<String> = flow.nodes.iter().map(|node| node.id.clone()).collect();
        let mut runner = property_runner();

        let result = runner.run(
            &(
                prop::collection::vec(0..node_ids.len() + 2, 0..10),
                -100.0..600.0f64,
                -100.0..600.0f64,
                10.0..300.0f64,
                10.0..300.0f64,
                any::<bool>(),
            ),
            |(picked, x, y, width, height, partially)| {
                let requested: Vec<String> = picked
                    .iter()
                    .map(|index| {
                        node_ids
                            .get(*index)
                            .cloned()
                            .unwrap_or_else(|| format!("missing{index}"))
                    })
                    .collect();
                let rect = Rect {
                    x,
                    y,
                    width,
                    height,
                };

                let fast = flow.measure(requested.clone());
                let legacy: Vec<Rect> = requested
                    .iter()
                    .filter_map(|id| {
                        absolute_box_of(id, &flow.nodes, flow.node_origin).map(Into::into)
                    })
                    .collect();
                prop_assert_eq!(fast, legacy);

                let mode = if partially {
                    IntersectionMode::Partial
                } else {
                    IntersectionMode::Contained
                };

                let fast_in: Vec<String> = flow
                    .get_intersecting_nodes_in(rect, Some(partially))
                    .into_iter()
                    .map(|node| node.id)
                    .collect();
                let legacy_in: Vec<String> =
                    get_intersecting_nodes(rect.into(), &flow.nodes, flow.node_origin, mode)
                        .into_iter()
                        .map(|node| node.id.clone())
                        .collect();
                prop_assert_eq!(fast_in, legacy_in);

                if let Some(reference) = requested.first() {
                    let fast_node: Vec<String> = flow
                        .get_intersecting_nodes(reference.clone(), Some(partially))
                        .into_iter()
                        .map(|node| node.id)
                        .collect();
                    let legacy_node: Vec<String> =
                        flow.node_rect(reference)
                            .map_or_else(Vec::new, |reference_rect| {
                                get_intersecting_nodes(
                                    reference_rect,
                                    &flow.nodes,
                                    flow.node_origin,
                                    mode,
                                )
                                .into_iter()
                                .filter(|node| node.id != *reference)
                                .map(|node| node.id.clone())
                                .collect()
                            });
                    prop_assert_eq!(fast_node, legacy_node);

                    let fast_bool =
                        flow.is_node_intersecting(reference.clone(), rect, Some(partially));
                    let legacy_bool = flow.node_rect(reference).is_some_and(|reference_rect| {
                        rects_intersect(reference_rect, rect.into(), mode)
                    });
                    prop_assert_eq!(fast_bool, legacy_bool);
                }

                Ok(())
            },
        );

        assert!(result.is_ok(), "resolved queries must match: {result:?}");
    }

    #[test]
    fn patch_fields_keep_set_and_clear() {
        let mut flow = controller(
            vec![
                sized_node("parent", 100.0, 50.0, 200.0, 100.0),
                ControllerNode {
                    parent_id: Some("parent".to_owned()),
                    ..sized_node("child", 10.0, 5.0, 50.0, 20.0)
                },
            ],
            vec![edge("e1", "parent", "child")],
        );

        let boxed = flow.measure(vec!["child".to_owned()])[0];
        assert_eq!(
            (boxed.x, boxed.y),
            (110.0, 55.0),
            "the child starts inside its parent",
        );

        // A kept field leaves the parent link alone.
        flow.update_node(
            "child".to_owned(),
            ControllerNodePatch {
                selected: PatchField::Set(true),
                ..ControllerNodePatch::default()
            },
        );
        assert_eq!(
            flow.get_node("child".to_owned())
                .and_then(|node| node.parent_id),
            Some("parent".to_owned()),
            "a kept field keeps the parent",
        );

        // Clearing the parent reparents the node to a root.
        flow.update_node(
            "child".to_owned(),
            ControllerNodePatch {
                parent_id: PatchField::Clear,
                ..ControllerNodePatch::default()
            },
        );
        assert_eq!(
            flow.get_node("child".to_owned())
                .and_then(|node| node.parent_id),
            None,
            "clearing the parent reparents to a root",
        );
        let rooted = flow.measure(vec!["child".to_owned()])[0];
        assert_eq!(
            (rooted.x, rooted.y),
            (10.0, 5.0),
            "the node keeps its own position once it is a root",
        );

        // A label clear removes the data key instead of writing an empty one.
        flow.update_node(
            "child".to_owned(),
            ControllerNodePatch {
                label: PatchField::Set("Child".to_owned()),
                ..ControllerNodePatch::default()
            },
        );
        assert_eq!(
            flow.get_node("child".to_owned())
                .and_then(|node| node.label),
            Some("Child".to_owned()),
        );

        flow.update_node(
            "child".to_owned(),
            ControllerNodePatch {
                label: PatchField::Clear,
                ..ControllerNodePatch::default()
            },
        );
        let cleared = flow.get_node("child".to_owned()).expect("the node exists");
        assert_eq!(cleared.label, None, "the label is gone");
        assert!(
            cleared.data.get("label").is_none(),
            "clearing a label removes the data key: {:?}",
            cleared.data,
        );

        // The kind and drag maps clear too.
        flow.update_node(
            "child".to_owned(),
            ControllerNodePatch {
                draggable: PatchField::Set(false),
                kind: PatchField::Set("card".to_owned()),
                ..ControllerNodePatch::default()
            },
        );
        let flags = flow.get_node("child".to_owned()).expect("the node exists");
        assert_eq!(flags.draggable, Some(false));
        assert_eq!(flags.kind.as_deref(), Some("card"));

        flow.update_node(
            "child".to_owned(),
            ControllerNodePatch {
                draggable: PatchField::Clear,
                kind: PatchField::Clear,
                ..ControllerNodePatch::default()
            },
        );
        let flags = flow.get_node("child".to_owned()).expect("the node exists");
        assert_eq!(flags.draggable, None);
        assert_eq!(flags.kind, None);
    }

    #[test]
    fn edge_patch_fields_clear_optional_parts() {
        let mut flow = controller(
            vec![sized_node("a", 0.0, 0.0, 100.0, 50.0)],
            vec![edge("e1", "a", "b")],
        );

        flow.update_edge(
            "e1".to_owned(),
            ControllerEdgePatch {
                path_options: PatchField::Set(crate::bridge::EdgePathOptions {
                    border_radius: Some(8.0),
                    ..crate::bridge::EdgePathOptions::default()
                }),
                ..ControllerEdgePatch::default()
            },
        );
        assert_eq!(
            flow.get_edge("e1".to_owned())
                .and_then(|edge| edge.path_options)
                .and_then(|options| options.border_radius),
            Some(8.0),
            "a set field writes the route options",
        );

        flow.update_edge(
            "e1".to_owned(),
            ControllerEdgePatch {
                path_options: PatchField::Clear,
                ..ControllerEdgePatch::default()
            },
        );
        assert_eq!(
            flow.get_edge("e1".to_owned())
                .and_then(|edge| edge.path_options)
                .and_then(|options| options.border_radius),
            None,
            "a cleared field writes the default options",
        );

        flow.update_edge(
            "e1".to_owned(),
            ControllerEdgePatch {
                marker_end: PatchField::Set(crate::bridge::EdgeMarker {
                    kind: crate::bridge::MarkerType::Arrow,
                    ..crate::bridge::EdgeMarker::default()
                }),
                ..ControllerEdgePatch::default()
            },
        );
        assert!(
            flow.get_edge("e1".to_owned())
                .is_some_and(|edge| edge.marker_end.is_some()),
            "a set field writes the marker",
        );

        flow.update_edge(
            "e1".to_owned(),
            ControllerEdgePatch {
                marker_end: PatchField::Clear,
                ..ControllerEdgePatch::default()
            },
        );
        assert!(
            flow.get_edge("e1".to_owned())
                .is_some_and(|edge| edge.marker_end.is_none()),
            "a cleared field removes the marker",
        );

        // `data` is the tri-state exception: null is a payload value.
        flow.update_edge(
            "e1".to_owned(),
            ControllerEdgePatch {
                data: PatchField::Clear,
                ..ControllerEdgePatch::default()
            },
        );
        assert_eq!(
            flow.get_edge("e1".to_owned()).map(|edge| edge.data),
            Some(JsonValue::Null),
            "a cleared data field writes a null payload",
        );
    }

    #[test]
    fn measure_and_intersections_resolve_the_graph_once() {
        use crate::core::subflows::{reset_resolution_count, resolution_count};

        let flow = controller(
            (0..2000u32)
                .map(|index| ControllerNode {
                    parent_id: (index % 20 != 0).then(|| format!("n{}", index - 1)),
                    ..sized_node(&format!("n{index}"), 10.0, 5.0, 150.0, 56.0)
                })
                .collect(),
            vec![],
        );
        let ids: Vec<String> = flow
            .nodes
            .iter()
            .step_by(2)
            .map(|node| node.id.clone())
            .collect();
        let rect = Rect {
            x: 0.0,
            y: 0.0,
            width: 500.0,
            height: 500.0,
        };

        reset_resolution_count();
        let empty = flow.measure(Vec::new());
        assert!(empty.is_empty(), "empty request resolves to no boxes");
        assert_eq!(resolution_count(), 0, "measure([]) resolves nothing");

        reset_resolution_count();
        let boxes = flow.measure(ids);
        assert_eq!(boxes.len(), 1000, "every requested id resolves");
        assert_eq!(resolution_count(), 1, "measure resolves the graph once");

        reset_resolution_count();
        flow.get_intersecting_nodes_in(rect, None);
        assert_eq!(resolution_count(), 1, "the rect query resolves once");

        reset_resolution_count();
        flow.get_intersecting_nodes("n500".to_owned(), None);
        assert_eq!(resolution_count(), 1, "the node query resolves once");

        reset_resolution_count();
        flow.is_node_intersecting("n500".to_owned(), rect, None);
        assert_eq!(resolution_count(), 1, "the single-node query resolves once");
    }

    #[test]
    fn node_item_flags_round_trip_through_the_controller() {
        use crate::bridge::HandleSide;

        let mut flow = controller(
            vec![ControllerNode {
                hidden: true,
                connectable: Some(false),
                selectable: Some(false),
                deletable: Some(false),
                focusable: Some(false),
                dragging: true,
                resizing: true,
                z_index: Some(7),
                source_position: Some(HandleSide::Top),
                target_position: Some(HandleSide::Bottom),
                aria_label: Some("Delivery".to_owned()),
                data: object(&[("kind", JsonValue::from("task"))]),
                ..node("a", 10.0, 20.0)
            }],
            vec![],
        );

        let stored = flow.get_node("a".to_owned()).expect("the node exists");
        assert!(stored.hidden);
        assert_eq!(stored.connectable, Some(false));
        assert_eq!(stored.selectable, Some(false));
        assert_eq!(stored.deletable, Some(false));
        assert_eq!(stored.focusable, Some(false));
        assert!(stored.dragging);
        assert!(stored.resizing);
        assert_eq!(stored.z_index, Some(7));
        assert_eq!(stored.source_position, Some(HandleSide::Top));
        assert_eq!(stored.target_position, Some(HandleSide::Bottom));
        assert_eq!(stored.aria_label.as_deref(), Some("Delivery"));
        assert_eq!(
            stored.data,
            object(&[("kind", JsonValue::from("task"))]),
            "the node payload survives the controller",
        );

        flow.update_node(
            "a".to_owned(),
            ControllerNodePatch {
                hidden: false.into(),
                connectable: true.into(),
                selectable: true.into(),
                deletable: true.into(),
                focusable: true.into(),
                resizing: false.into(),
                z_index: 9.into(),
                aria_label: "Renamed".to_owned().into(),
                ..ControllerNodePatch::default()
            },
        );

        let updated = flow.get_node("a".to_owned()).expect("the node exists");
        assert!(!updated.hidden);
        assert_eq!(updated.connectable, Some(true));
        assert_eq!(updated.selectable, Some(true));
        assert_eq!(updated.deletable, Some(true));
        assert_eq!(updated.focusable, Some(true));
        assert!(!updated.resizing);
        assert_eq!(updated.z_index, Some(9));
        assert_eq!(updated.aria_label.as_deref(), Some("Renamed"));
    }

    #[test]
    fn edge_item_flags_round_trip_through_the_controller() {
        let mut flow = controller(vec![], vec![edge("e", "a", "b")]);

        flow.update_edge(
            "e".to_owned(),
            ControllerEdgePatch {
                label: "approved".to_owned().into(),
                label_show_bg: false.into(),
                label_bg_padding: 6.0.into(),
                label_bg_radius: 3.0.into(),
                hidden: true.into(),
                selectable: false.into(),
                deletable: false.into(),
                focusable: false.into(),
                reconnectable: false.into(),
                interaction_width: 32.0.into(),
                z_index: 4.into(),
                animated: true.into(),
                aria_label: "Approval link".to_owned().into(),
                ..ControllerEdgePatch::default()
            },
        );

        let updated = flow.get_edge("e".to_owned()).expect("the edge exists");
        assert_eq!(updated.label.as_deref(), Some("approved"));
        assert_eq!(updated.label_show_bg, Some(false));
        assert_eq!(updated.label_bg_padding, Some(6.0));
        assert_eq!(updated.label_bg_radius, Some(3.0));
        assert!(updated.hidden);
        assert_eq!(updated.selectable, Some(false));
        assert_eq!(updated.deletable, Some(false));
        assert_eq!(updated.focusable, Some(false));
        assert_eq!(updated.reconnectable, Some(false));
        assert_eq!(updated.interaction_width, Some(32.0));
        assert_eq!(updated.z_index, Some(4));
        assert!(updated.animated);
        assert_eq!(updated.aria_label.as_deref(), Some("Approval link"));
    }

    #[test]
    fn generated_edges_keep_the_default_route() {
        let edges = Geometry::add_edge(connection("a", "b"), vec![]);

        assert_eq!(edges[0].kind, None);
        assert_eq!(edges[0].path_options, None);
        assert_eq!(edges[0].marker_start, None);
        assert_eq!(edges[0].marker_end, None);
    }

    #[test]
    fn update_edge_data_merges_and_replaces() {
        let mut flow = controller(
            vec![],
            vec![ControllerEdge {
                data: object(&[("a", JsonValue::from(1))]),
                ..edge("e", "a", "b")
            }],
        );

        flow.update_edge_data("e".to_owned(), object(&[("b", JsonValue::from(2))]), None);
        assert_eq!(
            flow.get_edge("e".to_owned()).expect("the edge exists").data,
            object(&[("a", JsonValue::from(1)), ("b", JsonValue::from(2)),]),
            "an edge data patch merges by default",
        );

        flow.update_edge_data("e".to_owned(), JsonValue::Null, Some(true));
        assert_eq!(
            flow.get_edge("e".to_owned()).expect("the edge exists").data,
            JsonValue::Null,
            "replace writes the whole payload",
        );
    }

    #[test]
    fn delete_elements_removes_named_nodes_their_edges_and_named_edges() {
        let mut flow = controller(
            vec![
                ControllerNode {
                    label: Some("A".to_owned()),
                    ..node("a", 0.0, 0.0)
                },
                node("b", 10.0, 0.0),
                node("c", 20.0, 0.0),
            ],
            vec![
                edge("e1", "a", "b"),
                edge("e2", "b", "c"),
                edge("e3", "c", "a"),
            ],
        );

        let deletion = flow.delete_elements(vec!["a".to_owned()], vec!["e3".to_owned()]);

        assert_eq!(
            deletion
                .deleted_nodes
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            vec!["a"],
        );
        assert_eq!(
            deletion
                .deleted_edges
                .iter()
                .map(|edge| edge.id.as_str())
                .collect::<Vec<_>>(),
            vec!["e1", "e3"],
            "edges touching the removed node and the named edge are removed",
        );
        assert_eq!(
            deletion.deleted_nodes[0].label.as_deref(),
            Some("A"),
            "the deletion reports the removed node as it was",
        );

        assert_eq!(
            flow.get_nodes()
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            vec!["b", "c"],
        );
        assert_eq!(
            flow.get_edges()
                .iter()
                .map(|edge| edge.id.as_str())
                .collect::<Vec<_>>(),
            vec!["e2"],
        );
        assert_eq!(
            flow.get_node("a".to_owned()),
            None,
            "the removed node is gone",
        );
    }

    #[test]
    fn delete_elements_respects_the_deletable_flag() {
        let mut flow = controller(
            vec![
                ControllerNode {
                    deletable: Some(false),
                    ..node("a", 0.0, 0.0)
                },
                node("b", 10.0, 0.0),
                node("c", 20.0, 0.0),
            ],
            vec![
                ControllerEdge {
                    deletable: Some(false),
                    ..edge("e1", "a", "b")
                },
                edge("e2", "b", "c"),
            ],
        );

        let deletion = flow.delete_elements(vec!["a".to_owned()], vec!["e1".to_owned()]);

        assert!(
            deletion.deleted_nodes.is_empty(),
            "a node with deletable: false stays, even when named",
        );
        assert!(
            deletion.deleted_edges.is_empty(),
            "a deletable: false edge stays, even when named or attached",
        );
        assert_eq!(
            flow.get_nodes()
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            ["a", "b", "c"],
        );
        assert_eq!(
            flow.get_edges()
                .iter()
                .map(|edge| edge.id.as_str())
                .collect::<Vec<_>>(),
            ["e1", "e2"],
        );

        // Removing a deletable node still cascades into its deletable edges.
        let deletion = flow.delete_elements(vec!["b".to_owned()], vec![]);
        assert_eq!(
            deletion
                .deleted_edges
                .iter()
                .map(|edge| edge.id.as_str())
                .collect::<Vec<_>>(),
            ["e2"],
            "the blocked e1 survives the cascade, e2 does not",
        );
    }

    #[test]
    fn delete_elements_ignores_unknown_ids() {
        let mut flow = controller(
            vec![node("a", 0.0, 0.0), node("b", 10.0, 0.0)],
            vec![edge("e1", "a", "b")],
        );

        let deletion = flow.delete_elements(vec!["missing".to_owned()], vec!["nope".to_owned()]);

        assert!(
            deletion.deleted_nodes.is_empty(),
            "an unknown node id removes nothing",
        );
        assert!(
            deletion.deleted_edges.is_empty(),
            "an unknown node id does not remove the edges touching it",
        );
        assert_eq!(flow.get_nodes().len(), 2);
        assert_eq!(flow.get_edges().len(), 1);
    }

    #[test]
    fn snapshot_round_trips_the_graph_and_viewport() {
        let mut flow = controller(
            vec![ControllerNode {
                width: Some(150.0),
                height: Some(56.0),
                label: Some("A".to_owned()),
                data: object(&[("label", JsonValue::from("A"))]),
                selected: true,
                ..node("a", 10.0, 20.0)
            }],
            vec![edge("e", "a", "b")],
        );
        flow.set_view_size(1200.0, 700.0);
        flow.set_viewport(Viewport {
            x: 12.0,
            y: 34.0,
            zoom: 1.5,
        });

        let snapshot = flow.to_snapshot();
        let restored = Controller::new(ControllerConfig {
            node_origin: None,
            initial_nodes: snapshot.nodes.clone(),
            initial_edges: snapshot.edges.clone(),
            viewport: Some(snapshot.viewport),
            ..ControllerConfig::default()
        });

        assert_eq!(
            restored.to_snapshot(),
            snapshot,
            "a snapshot must restore the same nodes, edges and viewport",
        );
    }

    #[test]
    fn set_viewport_clamps_zoom_and_keeps_the_translation() {
        let mut flow = controller(vec![], vec![]);
        flow.set_view_size(900.0, 600.0);

        flow.set_viewport(Viewport {
            x: 12.0,
            y: 34.0,
            zoom: 10.0,
        });
        assert_eq!(
            flow.get_viewport(),
            Viewport {
                x: 12.0,
                y: 34.0,
                zoom: 2.0,
            },
            "a zoom above the range clamps to the maximum",
        );

        flow.set_viewport(Viewport {
            x: 5.0,
            y: 6.0,
            zoom: 0.1,
        });
        assert_eq!(
            flow.get_viewport(),
            Viewport {
                x: 5.0,
                y: 6.0,
                zoom: 0.5,
            },
            "a zoom below the range clamps to the minimum",
        );
    }

    #[test]
    fn zoom_steps_anchor_the_view_center() {
        let mut flow = controller(vec![], vec![]);
        flow.set_view_size(1200.0, 700.0);

        flow.zoom_in();
        assert_close(flow.get_zoom(), 1.2, "zoom_in multiplies by 1.2");
        assert_eq!(
            flow.get_viewport(),
            Viewport {
                x: -120.0,
                y: -70.0,
                zoom: 1.2,
            },
            "the flow point at the view center must stay at the center",
        );

        flow.zoom_out();
        assert_close(flow.get_zoom(), 1.0, "zoom_out divides by 1.2");
        assert_close(flow.get_viewport().x, 0.0, "the translation returns to 0");
        assert_close(flow.get_viewport().y, 0.0, "the translation returns to 0");

        flow.zoom_to(10.0);
        assert_eq!(
            flow.get_viewport(),
            Viewport {
                x: -600.0,
                y: -350.0,
                zoom: 2.0,
            },
            "zoom_to clamps to the maximum and keeps the center fixed",
        );

        flow.zoom_to(0.01);
        assert_eq!(
            flow.get_viewport(),
            Viewport {
                x: 300.0,
                y: 175.0,
                zoom: 0.5,
            },
            "zoom_to clamps to the minimum and keeps the center fixed",
        );
    }

    #[test]
    fn zoom_steps_keep_the_flow_point_under_the_center_fixed() {
        let mut flow = controller(vec![], vec![]);
        flow.set_view_size(1200.0, 700.0);
        flow.set_viewport(Viewport {
            x: 40.0,
            y: -10.0,
            zoom: 1.0,
        });

        let center = CorePoint { x: 600.0, y: 350.0 };
        let before = flow.viewport.screen_to_flow(center);
        flow.zoom_in();

        assert_close(flow.get_zoom(), 1.2, "zoom_in multiplies by 1.2");
        let after = flow.viewport.screen_to_flow(center);
        assert_close(after.x, before.x, "the center's flow x must stay fixed");
        assert_close(after.y, before.y, "the center's flow y must stay fixed");
    }

    #[test]
    fn viewport_operations_wait_for_a_view_size() {
        let mut flow = controller(vec![sized_node("a", 0.0, 0.0, 400.0, 300.0)], vec![]);

        flow.zoom_in();
        flow.zoom_out();
        flow.zoom_to(1.5);
        flow.set_center(100.0, 100.0, Some(1.5));
        flow.fit_view(None);
        flow.fit_bounds(
            Rect {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 100.0,
            },
            None,
        );

        assert_eq!(
            flow.get_viewport(),
            Viewport::default(),
            "a queued viewport operation does not apply before the size",
        );
        assert!(
            !flow.viewport_initialized(),
            "no view size makes the viewport uninitialized",
        );
    }

    #[test]
    fn queued_viewport_keeps_only_the_last_operation() {
        let mut flow = controller(vec![], vec![]);

        flow.zoom_in();
        flow.zoom_to(1.5);
        assert_eq!(
            flow.get_viewport(),
            Viewport::default(),
            "nothing applies before the size",
        );

        flow.set_view_size(1200.0, 700.0);
        assert_close(flow.get_zoom(), 1.5, "only the last operation applies");
        assert_eq!(
            flow.get_viewport(),
            Viewport {
                x: -300.0,
                y: -175.0,
                zoom: 1.5,
            },
            "the queued zoom_to centers around the reported view",
        );
    }

    #[test]
    fn set_viewport_before_size_applies_when_it_arrives() {
        let mut flow = controller(vec![], vec![]);

        flow.set_viewport(Viewport {
            x: 12.0,
            y: 34.0,
            zoom: 10.0,
        });
        assert_eq!(
            flow.get_viewport(),
            Viewport::default(),
            "the write waits for the size",
        );

        flow.set_view_size(1200.0, 700.0);
        assert_eq!(
            flow.get_viewport(),
            Viewport {
                x: 12.0,
                y: 34.0,
                zoom: 2.0,
            },
            "the queued write applies with its zoom clamped",
        );
    }

    #[test]
    fn fit_before_size_then_size_fits() {
        let mut flow = controller(
            vec![
                sized_node("a", 0.0, 0.0, 400.0, 300.0),
                sized_node("b", 400.0, 300.0, 400.0, 300.0),
            ],
            vec![],
        );

        flow.fit_view(None);
        assert_eq!(
            flow.get_viewport(),
            Viewport::default(),
            "a fit before the size waits for it",
        );

        flow.set_view_size(1200.0, 700.0);
        assert_close(
            flow.get_zoom(),
            1.05,
            "the queued fit uses the reported view size",
        );
        assert_close(
            flow.get_viewport().x,
            180.0,
            "the bounds center is centered",
        );
        assert_close(flow.get_viewport().y, 35.0, "the bounds center is centered");
    }

    #[test]
    fn set_center_places_the_flow_point_at_the_view_center() {
        let mut flow = controller(vec![], vec![]);
        flow.set_view_size(1200.0, 700.0);

        flow.set_center(100.0, 50.0, Some(1.5));
        assert_eq!(
            flow.get_viewport(),
            Viewport {
                x: 450.0,
                y: 275.0,
                zoom: 1.5,
            },
            "the flow point must land at the view's center",
        );

        flow.set_center(0.0, 0.0, None);
        assert_eq!(
            flow.get_viewport(),
            Viewport {
                x: 600.0,
                y: 350.0,
                zoom: 1.5,
            },
            "an omitted zoom keeps the current one",
        );
    }

    #[test]
    fn fit_view_uses_the_default_padding_and_clamps() {
        let mut flow = controller(
            vec![
                sized_node("a", 0.0, 0.0, 400.0, 300.0),
                sized_node("b", 400.0, 300.0, 400.0, 300.0),
            ],
            vec![],
        );
        flow.set_view_size(1200.0, 700.0);

        flow.fit_view(None);
        assert_close(
            flow.get_zoom(),
            1.05,
            "the fit zoom is the smaller padded ratio",
        );
        assert_close(
            flow.get_viewport().x,
            180.0,
            "the bounds center is centered",
        );
        assert_close(flow.get_viewport().y, 35.0, "the bounds center is centered");

        flow.fit_view(Some(FitViewOptions {
            padding: Some(0.0),
            ..FitViewOptions::default()
        }));
        assert_close(
            flow.get_zoom(),
            700.0 / 600.0,
            "zero padding fills the shorter axis",
        );

        let mut huge = controller(vec![sized_node("a", 0.0, 0.0, 4000.0, 3000.0)], vec![]);
        huge.set_view_size(1200.0, 700.0);
        huge.fit_view(None);
        assert_close(huge.get_zoom(), 0.5, "an oversized bounds clamps to min");
    }

    #[test]
    fn a_queued_fit_keeps_its_options_until_the_size_arrives() {
        let mut hidden = sized_node("hidden", 0.0, 500.0, 100.0, 100.0);
        hidden.hidden = true;
        let mut flow = controller(
            vec![
                sized_node("a", 0.0, 0.0, 100.0, 100.0),
                sized_node("b", 200.0, 0.0, 100.0, 100.0),
                hidden,
            ],
            vec![],
        );

        // Queued before the view reports its size.
        flow.fit_view(Some(FitViewOptions {
            padding: Some(0.0),
            max_zoom: Some(1.0),
            ..FitViewOptions::default()
        }));
        flow.set_view_size(900.0, 600.0);

        assert_close(flow.get_zoom(), 1.0, "the queued option caps the zoom");
        assert_close(flow.get_viewport().y, 250.0, "the hidden node stays out");
    }

    #[test]
    fn an_invalid_fit_padding_uses_the_default() {
        let mut flow = controller(
            vec![
                sized_node("a", 0.0, 0.0, 400.0, 300.0),
                sized_node("b", 400.0, 300.0, 400.0, 300.0),
            ],
            vec![],
        );
        flow.set_view_size(1200.0, 700.0);

        flow.fit_view(Some(FitViewOptions {
            padding: Some(0.9),
            ..FitViewOptions::default()
        }));
        assert_close(
            flow.get_zoom(),
            1.05,
            "an out-of-range padding fits with the 5% default",
        );
    }

    #[test]
    fn fit_view_options_frame_hidden_nodes_only_when_asked() {
        let mut hidden = sized_node("hidden", 0.0, 500.0, 100.0, 100.0);
        hidden.hidden = true;
        let mut flow = controller(
            vec![
                sized_node("a", 0.0, 0.0, 100.0, 100.0),
                sized_node("b", 200.0, 0.0, 100.0, 100.0),
                hidden,
            ],
            vec![],
        );
        flow.set_view_size(900.0, 600.0);

        // The visible pair is 300 wide: capped at zoom 1 it centres at x 300
        // and y 250.
        flow.fit_view(Some(FitViewOptions {
            padding: Some(0.0),
            max_zoom: Some(1.0),
            ..FitViewOptions::default()
        }));
        assert_close(flow.get_zoom(), 1.0, "the zoom option caps the fit");
        assert_close(flow.get_viewport().x, 300.0, "the visible pair centres");
        assert_close(flow.get_viewport().y, 250.0, "the hidden node is left out");

        // Including it grows the box to the full height, which pins y to 0.
        flow.fit_view(Some(FitViewOptions {
            padding: Some(0.0),
            include_hidden_nodes: Some(true),
            ..FitViewOptions::default()
        }));
        assert_close(flow.get_viewport().y, 0.0, "the hidden node joins the box");
    }

    #[test]
    fn fit_view_frames_a_visible_child_at_its_absolute_position() {
        let mut parent = sized_node("parent", 100.0, 100.0, 200.0, 200.0);
        parent.hidden = true;

        let mut flow = controller(
            vec![
                parent,
                ControllerNode {
                    parent_id: Some("parent".to_owned()),
                    ..sized_node("child", 10.0, 10.0, 100.0, 100.0)
                },
            ],
            vec![],
        );
        flow.set_view_size(900.0, 600.0);

        flow.fit_view(Some(FitViewOptions {
            padding: Some(0.0),
            max_zoom: Some(1.0),
            ..FitViewOptions::default()
        }));

        // The child's absolute box is (110, 110) to (210, 210), centred at
        // (160, 160): at zoom 1 the 900x600 view therefore starts at
        // (450 - 160, 300 - 160). Framing its relative position would centre
        // on (60, 60), and framing the hidden parent on (200, 200).
        assert_close(flow.get_zoom(), 1.0, "the zoom option caps the fit");
        assert_close(
            flow.get_viewport().x,
            290.0,
            "the visible child centres at its absolute centre",
        );
        assert_close(
            flow.get_viewport().y,
            140.0,
            "the visible child centres at its absolute centre",
        );
    }

    #[test]
    fn fit_view_does_nothing_without_nodes_or_sizes() {
        let mut empty = controller(vec![], vec![]);
        empty.set_view_size(1200.0, 700.0);
        empty.fit_view(None);
        assert_eq!(
            empty.get_viewport(),
            Viewport::default(),
            "there is nothing to fit",
        );

        let mut sizeless = controller(vec![node("a", 10.0, 10.0)], vec![]);
        sizeless.set_view_size(1200.0, 700.0);
        sizeless.fit_view(None);
        assert_eq!(
            sizeless.get_viewport(),
            Viewport::default(),
            "zero-size bounds cannot produce a fitted viewport",
        );
    }

    #[test]
    fn fit_bounds_fits_the_given_rectangle() {
        let mut flow = controller(vec![], vec![]);
        flow.set_view_size(1200.0, 700.0);

        flow.fit_bounds(
            Rect {
                x: 0.0,
                y: 0.0,
                width: 800.0,
                height: 600.0,
            },
            None,
        );

        assert_close(
            flow.get_zoom(),
            1.05,
            "the rectangle is fitted with padding",
        );
        assert_close(
            flow.get_viewport().x,
            180.0,
            "the rectangle's center is centered",
        );
        assert_close(
            flow.get_viewport().y,
            35.0,
            "the rectangle's center is centered",
        );
    }

    #[test]
    fn get_nodes_bounds_uses_explicit_sizes_at_the_origin() {
        let flow = controller(
            vec![
                sized_node("a", 10.0, 20.0, 100.0, 50.0),
                sized_node("b", -5.0, 40.0, 20.0, 10.0),
            ],
            vec![],
        );

        assert_eq!(
            flow.get_nodes_bounds(),
            Rect {
                x: -5.0,
                y: 20.0,
                width: 115.0,
                height: 50.0,
            },
            "the bounds are the union of the nodes' explicit boxes",
        );
    }

    #[test]
    fn set_view_size_accepts_only_finite_positive_dimensions() {
        let mut flow = controller(vec![], vec![]);

        for (width, height) in [
            (f64::NAN, 700.0),
            (1200.0, f64::INFINITY),
            (0.0, 700.0),
            (1200.0, -1.0),
        ] {
            flow.set_view_size(width, height);
            assert!(
                !flow.viewport_initialized(),
                "the invalid size ({width}, {height}) must be rejected",
            );
        }

        flow.set_view_size(1200.0, 700.0);
        assert!(
            flow.viewport_initialized(),
            "a finite positive size initializes the viewport",
        );
    }

    #[test]
    fn geometry_zooms_around_the_point_and_clamps() {
        let before = Viewport {
            x: 40.0,
            y: -10.0,
            zoom: 1.0,
        };
        let anchor = Point { x: 120.0, y: 90.0 };

        let after = Geometry::zoom_around_point(before, anchor.x, anchor.y, 1.75, None, None);

        assert_close(after.zoom, 1.75, "an in-range zoom is used");
        let after_core = after;
        assert_close(
            after_core.screen_to_flow(anchor).x,
            before.screen_to_flow(anchor).x,
            "the anchored flow x stays fixed",
        );
        assert_close(
            after_core.screen_to_flow(anchor).y,
            before.screen_to_flow(anchor).y,
            "the anchored flow y stays fixed",
        );

        let clamped =
            Geometry::zoom_around_point(before, anchor.x, anchor.y, 10.0, Some(0.25), Some(1.5));
        assert_close(clamped.zoom, 1.5, "the custom maximum clamps");
    }

    #[test]
    fn geometry_converts_flow_and_screen_points() {
        let viewport = Viewport {
            x: 40.0,
            y: -10.0,
            zoom: 1.7,
        };

        let screen = Geometry::flow_to_screen(viewport, 10.0, 20.0);
        assert_close(screen.x, 40.0 + 1.7 * 10.0, "flow -> screen x");
        assert_close(screen.y, -10.0 + 1.7 * 20.0, "flow -> screen y");

        let flow = Geometry::screen_to_flow(viewport, screen.x, screen.y);
        assert_close(flow.x, 10.0, "screen -> flow round-trips x");
        assert_close(flow.y, 20.0, "screen -> flow round-trips y");
    }

    #[test]
    fn geometry_edge_id_uses_the_injective_format() {
        assert_eq!(
            Geometry::edge_id(connection("a", "b")),
            "nshf-edge__a[]->b[]",
            "a connection without handles has empty handle parts",
        );

        let with_handles = Connection {
            source_handle: Some("out".to_owned()),
            target_handle: Some("in".to_owned()),
            ..connection("a", "b")
        };
        assert_eq!(
            Geometry::edge_id(with_handles),
            "nshf-edge__a[out]->b[in]",
            "the handles are bracketed into the id",
        );
    }

    #[test]
    fn the_injective_edge_id_format_keeps_parts_apart() {
        let flow = Controller::new(ControllerConfig::default());

        let first = flow.edge_id(Connection {
            source: "a".to_owned(),
            source_handle: None,
            target: "bc".to_owned(),
            target_handle: None,
        });
        let second = flow.edge_id(Connection {
            source: "ab".to_owned(),
            source_handle: None,
            target: "c".to_owned(),
            target_handle: None,
        });

        assert_eq!(first, "nshf-edge__a[]->bc[]");
        assert_eq!(second, "nshf-edge__ab[]->c[]");
        assert_ne!(first, second, "distinct endpoints must not share an id");

        // A handle and a longer source used to concatenate into one id.
        let handled = Connection {
            source: "a".to_owned(),
            source_handle: Some("b".to_owned()),
            target: "c".to_owned(),
            target_handle: None,
        };
        let longer_source = Connection {
            source: "ab".to_owned(),
            source_handle: None,
            target: "c".to_owned(),
            target_handle: None,
        };
        assert_ne!(
            Geometry::edge_id(handled.clone()),
            Geometry::edge_id(longer_source.clone()),
            "a handle stays apart from the source",
        );
        assert_eq!(
            flow.edge_id(handled.clone()),
            Geometry::edge_id(handled),
            "the controller default agrees with Geometry",
        );
        assert_eq!(
            flow.edge_id(longer_source.clone()),
            Geometry::edge_id(longer_source),
            "the controller default agrees with Geometry",
        );

        let with_handles = flow.edge_id(Connection {
            source: "a".to_owned(),
            source_handle: Some("out".to_owned()),
            target: "b".to_owned(),
            target_handle: Some("in".to_owned()),
        });
        assert_eq!(with_handles, "nshf-edge__a[out]->b[in]");
    }

    #[test]
    fn the_legacy_edge_id_format_keeps_the_reference_concatenation() {
        let flow = Controller::new(ControllerConfig {
            edge_id_format: EdgeIdFormat::Legacy,
            ..ControllerConfig::default()
        });

        let handled = Connection {
            source: "a".to_owned(),
            source_handle: Some("b".to_owned()),
            target: "c".to_owned(),
            target_handle: None,
        };
        let longer_source = Connection {
            source: "ab".to_owned(),
            source_handle: None,
            target: "c".to_owned(),
            target_handle: None,
        };

        assert_eq!(flow.edge_id(handled.clone()), "nshf-edge__ab-c");
        assert_eq!(
            flow.edge_id(handled),
            flow.edge_id(longer_source),
            "the legacy format preserves the reference's collision",
        );
    }

    /// One id part, including the delimiters and non-ASCII text.
    fn edge_part() -> impl proptest::prelude::Strategy<Value = String> {
        use proptest::prelude::{Strategy, any, prop, prop_oneof};

        prop_oneof![
            prop::sample::select(vec![
                "", "a", "b", "ab", "-", "->", "]->", "][", "[]->", "[", "]", ">", "\\", "\\\\",
                "\\[", "a[b", "b[", "üñî",
            ])
            .prop_map(str::to_owned),
            any::<String>(),
        ]
    }

    /// One connection from generated parts.
    fn connection_parts() -> impl proptest::prelude::Strategy<Value = Connection> {
        use proptest::prelude::{Strategy, prop};

        (
            edge_part(),
            prop::option::of(edge_part()),
            edge_part(),
            prop::option::of(edge_part()),
        )
            .prop_map(
                |(source, source_handle, target, target_handle)| Connection {
                    source,
                    source_handle,
                    target,
                    target_handle,
                },
            )
    }

    #[test]
    fn generated_edge_ids_are_injective() {
        use proptest::prelude::prop_assert_eq;

        let flow = Controller::new(ControllerConfig::default());
        let mut runner = property_runner();

        let result = runner.run(&(connection_parts(), connection_parts()), |(a, b)| {
            let same_connection = a.source == b.source
                && normalized_handle(a.source_handle.as_deref())
                    == normalized_handle(b.source_handle.as_deref())
                && a.target == b.target
                && normalized_handle(a.target_handle.as_deref())
                    == normalized_handle(b.target_handle.as_deref());

            prop_assert_eq!(
                Geometry::edge_id(a.clone()) == Geometry::edge_id(b.clone()),
                same_connection,
                "two ids are equal exactly for one normalized connection: {:?} vs {:?}",
                a,
                b
            );
            prop_assert_eq!(flow.edge_id(a.clone()), Geometry::edge_id(a));
            prop_assert_eq!(flow.edge_id(b.clone()), Geometry::edge_id(b));

            Ok(())
        });

        assert!(
            result.is_ok(),
            "generated ids must be injective: {result:?}"
        );
    }

    #[test]
    fn formerly_colliding_connections_stay_separately_addressable() {
        let handled = Connection {
            source: "a".to_owned(),
            source_handle: Some("b".to_owned()),
            target: "c".to_owned(),
            target_handle: None,
        };
        let longer_source = Connection {
            source: "ab".to_owned(),
            source_handle: None,
            target: "c".to_owned(),
            target_handle: None,
        };

        // Both connections are kept: the dedupe compares endpoints, not ids.
        let edges = Geometry::add_edge(handled, vec![]);
        let edges = Geometry::add_edge(longer_source, edges);
        assert_eq!(edges.len(), 2, "both distinct connections are kept");
        assert_ne!(
            edges[0].id, edges[1].id,
            "distinct connections get distinct ids",
        );

        let first = edges[0].id.clone();
        let second = edges[1].id.clone();
        let mut flow = Controller::new(ControllerConfig {
            initial_edges: edges,
            ..ControllerConfig::default()
        });

        // Each edge is addressable by its own id.
        flow.update_edge(
            first.clone(),
            ControllerEdgePatch {
                selected: true.into(),
                ..ControllerEdgePatch::default()
            },
        );
        assert_eq!(
            flow.get_edge(first.clone()).map(|edge| edge.selected),
            Some(true),
        );
        assert_eq!(
            flow.get_edge(second.clone()).map(|edge| edge.selected),
            Some(false),
            "the update names one edge, not the first with a former shared id",
        );

        flow.delete_elements(vec![], vec![second.clone()]);
        assert!(
            flow.get_edge(first).is_some(),
            "the other edge survives the delete",
        );
        assert!(
            flow.get_edge(second).is_none(),
            "only the named edge is removed",
        );
    }

    #[test]
    fn add_edge_appends_a_generated_edge() {
        let edges = Geometry::add_edge(connection("a", "b"), vec![]);

        assert_eq!(edges.len(), 1, "the connection becomes one edge");
        assert_eq!(edges[0].id, "nshf-edge__a[]->b[]");
        assert!(!edges[0].selected, "a generated edge is unselected");
        assert_eq!(
            edges[0].data,
            JsonValue::Null,
            "a generated edge has null data"
        );
    }

    #[test]
    fn add_edge_with_defaults_keeps_the_no_op_rules() {
        use crate::bridge::{DefaultEdgeOptions, EdgeKind};

        let defaults = || DefaultEdgeOptions {
            kind: Some(EdgeKind::Step),
            ..DefaultEdgeOptions::default()
        };

        let existing = vec![edge("e", "a", "b")];
        assert_eq!(
            Geometry::add_edge_with_defaults(connection("a", "b"), existing.clone(), defaults()),
            existing,
            "a duplicate stays a duplicate even with defaults",
        );

        let missing = Connection {
            source: String::new(),
            ..connection("a", "b")
        };
        assert!(
            Geometry::add_edge_with_defaults(missing, vec![], defaults()).is_empty(),
            "a missing endpoint stays a no-op even with defaults",
        );
    }

    #[test]
    fn add_edge_ignores_missing_endpoints_and_duplicates() {
        let empty_source = Connection {
            source: String::new(),
            target: "b".to_owned(),
            ..connection("a", "b")
        };
        assert!(
            Geometry::add_edge(empty_source, vec![edge("e", "x", "y")]).len() == 1,
            "a connection without a source is a no-op",
        );

        let empty_target = Connection {
            target: String::new(),
            ..connection("a", "b")
        };
        assert!(
            Geometry::add_edge(empty_target, vec![]).is_empty(),
            "a connection without a target is a no-op",
        );

        let existing = vec![edge("e", "a", "b")];
        let duplicates = Geometry::add_edge(connection("a", "b"), existing.clone());
        assert_eq!(
            duplicates, existing,
            "an edge between the same endpoints is not added again",
        );

        let explicit_empty_handle = vec![ControllerEdge {
            source_handle: Some(String::new()),
            ..edge("e", "a", "b")
        }];
        assert_eq!(
            Geometry::add_edge(connection("a", "b"), explicit_empty_handle.clone()),
            explicit_empty_handle,
            "an empty handle is falsy, so it matches an absent one",
        );

        let different_handle = vec![ControllerEdge {
            source_handle: Some("out".to_owned()),
            ..edge("e", "a", "b")
        }];
        assert_eq!(
            Geometry::add_edge(connection("a", "b"), different_handle).len(),
            2,
            "a different handle makes a different edge",
        );
    }
    #[test]
    fn add_edge_with_defaults_fills_the_route_and_markers() {
        use crate::bridge::{
            DefaultEdgeOptions, EdgeKind, EdgeMarker, EdgePathOptions, MarkerType,
        };

        let defaults = DefaultEdgeOptions {
            kind: Some(EdgeKind::Step),
            path_options: Some(EdgePathOptions {
                offset: Some(24.0),
                ..EdgePathOptions::default()
            }),
            marker_start: Some(EdgeMarker {
                kind: MarkerType::Arrow,
                ..EdgeMarker::default()
            }),
            marker_end: Some(EdgeMarker {
                kind: MarkerType::ArrowClosed,
                width: Some(10.0),
                ..EdgeMarker::default()
            }),
            ..DefaultEdgeOptions::default()
        };

        let edges = Geometry::add_edge_with_defaults(connection("a", "b"), vec![], defaults);

        assert_eq!(edges.len(), 1);
        assert_eq!(edges[0].kind, Some(EdgeKind::Step));
        assert_eq!(
            edges[0]
                .path_options
                .as_ref()
                .and_then(|options| options.offset),
            Some(24.0),
        );
        assert_eq!(
            edges[0].marker_start.as_ref().map(|marker| marker.kind),
            Some(MarkerType::Arrow),
        );
        assert_eq!(
            edges[0].marker_end.as_ref().and_then(|marker| marker.width),
            Some(10.0),
        );

        // The plain helper keeps the old behavior: no kind and no markers.
        let plain = Geometry::add_edge(connection("a", "b"), vec![]);
        assert_eq!(plain[0].kind, None);
        assert!(plain[0].marker_start.is_none());
    }

    #[test]
    fn reconnect_edge_regenerates_the_id_by_default() {
        let old = ControllerEdge {
            kind: Some(crate::bridge::EdgeKind::Step),
            data: object(&[("k", JsonValue::from(1))]),
            selected: true,
            ..edge("e1", "a", "b")
        };
        let next = Geometry::reconnect_edge(
            old.clone(),
            Connection {
                source: "a".into(),
                source_handle: Some("out".into()),
                target: "c".into(),
                target_handle: Some("in".into()),
            },
            vec![old, edge("e2", "b", "c")],
            ReconnectOptions::default(),
        );

        assert_eq!(next.len(), 2);
        assert_eq!(
            next[1].id, "nshf-edge__a[out]->c[in]",
            "the regenerated id is appended last",
        );
        assert_eq!(next[1].kind, Some(crate::bridge::EdgeKind::Step));
        assert!(next[1].selected, "the route and selection survive");
        assert_eq!(
            next[1].data,
            object(&[("k", JsonValue::from(1))]),
            "the data survives",
        );
        assert_eq!(next[0].id, "e2", "the other edge keeps its place");
    }

    #[test]
    fn controller_reconnect_edge_appends_and_can_keep_the_id() {
        let mut flow = controller(vec![], vec![edge("e1", "a", "b"), edge("e2", "b", "c")]);

        assert!(flow.reconnect_edge(
            "e1".to_owned(),
            Connection {
                source: "a".into(),
                source_handle: None,
                target: "d".into(),
                target_handle: None,
            },
            ReconnectOptions {
                should_replace_id: false,
            },
        ));

        let edges = flow.get_edges();
        assert_eq!(edges[0].id, "e2", "the other edge keeps its place");
        assert_eq!(edges[1].id, "e1", "the reconnected edge is appended");
        assert_eq!(edges[1].target, "d");

        assert!(flow.reconnect_edge(
            "e1".to_owned(),
            Connection {
                source: "a".into(),
                source_handle: None,
                target: "c".into(),
                target_handle: None,
            },
            ReconnectOptions::default(),
        ));
        let edges = flow.get_edges();
        assert_eq!(edges[0].id, "e2");
        assert_eq!(
            edges[1].id, "nshf-edge__a[]->c[]",
            "the default regenerates and appends"
        );
        assert_eq!(edges[1].target, "c");
    }

    #[test]
    fn reconnect_edge_rewrites_endpoints_and_can_keep_identity() {
        let old = ControllerEdge {
            source_handle: Some("out".into()),
            target_handle: Some("in".into()),
            selected: true,
            ..edge("e1", "a", "b")
        };
        let next = Geometry::reconnect_edge(
            old.clone(),
            Connection {
                source: "a".into(),
                source_handle: Some("out".into()),
                target: "c".into(),
                target_handle: Some("in".into()),
            },
            vec![old, edge("e2", "b", "c")],
            ReconnectOptions {
                should_replace_id: false,
            },
        );

        assert_eq!(next.len(), 2, "a reconnect keeps the list's length");
        assert_eq!(next[0].id, "e2", "other edges keep their place");
        assert_eq!(next[1].id, "e1", "keeping the id appends the edge last");
        assert_eq!(next[1].target, "c", "the target is the new endpoint");
        assert_eq!(
            next[1].target_handle.as_deref(),
            Some("in"),
            "the new target handle is written",
        );
        assert!(next[1].selected, "the edge keeps its selection");
    }

    #[test]
    fn reconnect_edge_ignores_an_unknown_old_edge() {
        let next = Geometry::reconnect_edge(
            edge("missing", "a", "b"),
            connection("a", "c"),
            vec![edge("e1", "a", "b")],
            ReconnectOptions::default(),
        );

        assert_eq!(
            next,
            vec![edge("e1", "a", "b")],
            "an unknown edge id leaves the list unchanged",
        );
    }

    #[test]
    fn reconnect_edge_requires_both_endpoints() {
        let edges = vec![edge("e1", "a", "b")];
        let missing_source = Connection {
            source: String::new(),
            ..connection("a", "c")
        };
        let missing_target = Connection {
            target: String::new(),
            ..connection("a", "c")
        };

        assert_eq!(
            Geometry::reconnect_edge(
                edge("e1", "a", "b"),
                missing_source,
                edges.clone(),
                ReconnectOptions::default(),
            ),
            edges,
            "a connection without a source leaves the list unchanged",
        );
        assert_eq!(
            Geometry::reconnect_edge(
                edge("e1", "a", "b"),
                missing_target,
                edges.clone(),
                ReconnectOptions::default(),
            ),
            edges,
            "a connection without a target leaves the list unchanged",
        );
    }
}
