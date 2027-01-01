//! The controller subscription wiring and the viewport mirror task.
//!
//! This module subscribes to the controller when the canvas has one (and
//! mirrors the app props when it does not), reports committed selection and
//! focus changes, mirrors the `viewport` prop, folds finished gestures into
//! the committed viewport, and reports development diagnostics. Every write
//! goes through the [`WiringState`] fold so gestures, wheels and fits share
//! one constrained path.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::bridge::{
    ConnectionRule, ControllerEdge, ControllerNode, EdgeRender, ErrorHandler, Extent, FlowError,
    FlowErrorCode, NodeRender, SelectionEvent,
};
use crate::components::connect::{
    ActiveConnection, ConnectionContext, ConnectionParts, HandleRegistry,
};
use crate::controller::{Controller, ControllerHandle};
use crate::core::elements::NodeExtent;
use crate::core::hit::ConnectionMode;
use crate::core::viewport::{Point, Viewport, constrain_viewport};

use super::super::drag::{apply_layers, apply_visuals};
use super::super::payload::{
    render_controller_edge, render_controller_node, selected_node_ids, selected_render_ids,
};
use super::super::placement::{built_in_edge_type_name, built_in_kind_name, report_once};
use super::super::selection::{Selection, apply_selection, selected_edge_ids, selected_payloads};
use super::super::viewport_ops::{clamp_viewport, stored_controller_value};
use super::super::{AutoPanFold, AutoPanStart, NshFlowViewEvent, NshFlowViewProps, Wake};
use super::{
    CoreState, ViewportState,
    gestures::{Gesture, GestureState, MovePairing, collapse_quiet_right_pan, update_right_pan},
};

/// The viewport write fold the gestures commit through.
///
/// Built after the gesture state, which reads the fold through its
/// late-bound slot.
#[derive(Clone)]
pub(super) struct WiringState {
    /// Writes a viewport into both layers without animation.
    pub(super) apply: Rc<dyn Fn(Viewport) -> Viewport>,

    /// Writes a viewport into both layers, animated.
    pub(super) apply_animated: Rc<dyn Fn(Viewport) -> Viewport>,

    /// Ends a gesture's tracking and returns the offset it folded in.
    pub(super) end_auto_pan: Rc<dyn Fn() -> Point>,
}

/// Reads what the lock clear reacts to and decides what it clears.
type LockDecide = Rc<dyn Fn() -> LockClear>;

/// Performs a decided lock clear.
type LockApply = Rc<dyn Fn(LockClear)>;

/// The reaction to input turning off, shared by its triggers.
///
/// The lock press writes `interactive` and runs the whole reaction itself;
/// the effects that follow the write (the app's `interactive` prop and
/// programmatic focus or selection writes while locked) run the same parts.
/// Every step is idempotent, so a reaction the press already took leaves
/// the effects' follow-up runs with nothing to write.
pub(super) struct LockReaction {
    /// Ends an armed click connection and a running right pan.
    arm: Rc<dyn Fn()>,

    /// Reads what the clear reacts to (tracked) and decides what it clears.
    decide: Rc<dyn Fn() -> LockClear>,

    /// Performs a decided clear: the deliberate writes of the reaction.
    apply: Rc<dyn Fn(LockClear)>,

    /// Clears the selection and the focus unless a box owns them.
    clear: Rc<dyn Fn()>,
}

impl LockReaction {
    /// Builds the reaction over one canvas's signals.
    pub(super) fn new(core: &CoreState, gestures: &GestureState, viewport: &ViewportState) -> Self {
        let (decide, apply) = clear_reaction(core, gestures);
        let clear = {
            let decide = Rc::clone(&decide);
            let apply = Rc::clone(&apply);

            Rc::new(move || apply(decide()))
        };

        Self {
            arm: arm_reaction(core, gestures, viewport),
            decide,
            apply,
            clear,
        }
    }

    /// The armed-connection and right-pan part.
    fn arm(&self) -> Rc<dyn Fn()> {
        Rc::clone(&self.arm)
    }

    /// The selection and focus part.
    fn clear(&self) -> Rc<dyn Fn()> {
        Rc::clone(&self.clear)
    }

    /// The whole reaction, in the effects' creation order, for the press
    /// that writes `interactive` itself.
    pub(super) fn runner(&self) -> Rc<dyn Fn()> {
        let arm = self.arm();
        let clear = self.clear();

        Rc::new(move || {
            arm();
            clear();
        })
    }
}

/// The armed-connection and right-pan part of the lock reaction.
///
/// A lock also drops an armed click connection: the pane press that would
/// cancel it is gated while the canvas ignores input. Callers check the
/// lock gate; this closure only performs the reaction.
fn arm_reaction(
    core: &CoreState,
    gestures: &GestureState,
    viewport: &ViewportState,
) -> Rc<dyn Fn()> {
    let armed_hub = gestures.hub.clone();
    // A lock ends a manual right pan, so its `MoveStart` always gets a
    // `MoveEnd` even when no further move or leave arrives.
    let gesture = gestures.gesture;
    let clock = Rc::clone(&gestures.generation);
    let viewport_signal = viewport.viewport;
    let emit = Rc::clone(&core.emit);

    Rc::new(move || {
        armed_hub.cancel_armed();

        let armed = gesture
            .with_untracked(|current| matches!(current, Gesture::RightPan { pan: Some(_), .. }));

        if !armed {
            return;
        }

        let moves = MovePairing::new(Rc::clone(&emit), gesture, Rc::clone(&clock));
        moves.right_end(viewport_signal.get_untracked());

        // The gate reopens with the pan; a quiet lifecycle collapses
        // back to idle while suppression, which lives apart, rides out
        // the lock.
        update_right_pan(gesture, |current| {
            if let Gesture::RightPan { pan, blocked, .. } = current {
                *pan = None;
                *blocked = false;
            }
        });
        collapse_quiet_right_pan(gesture);
    })
}

/// Clears the selection and the focus when the canvas stops accepting
/// input.
///
/// A lock must not leave indicators behind that no press can dismiss: the
/// pane press that would clear them is gated too. Only a running box keeps
/// its own end path in charge, because only a box end writes the selection
/// (the commit or the press-time restore); a locked box still restores its
/// press-time selection at the drop, an accepted limitation. Node drags,
/// resizes and connection drags live outside [`Gesture`], so a lock during
/// one clears the selection under it: their end paths restore nothing, which
/// is benign.
fn clear_reaction(core: &CoreState, gestures: &GestureState) -> (LockDecide, LockApply) {
    let controller = core.controller.clone();
    let selection = core.selection;
    let focused_node = gestures.focused_node;
    let focused_edge = gestures.focused_edge;
    let focus_visible = gestures.focus_visible;
    let pointer_focus = gestures.pointer_focus;
    let gesture = gestures.gesture;

    // The decision subscribes the caller to selection and explicit focus
    // writes (`watch_writes`), so a focus acquired while locked (keyboard,
    // a11y or an app write) must rerun the caller and clear too. The
    // pointer-focus record is a plain stored value, not a signal, so it
    // stays untracked.
    let decide = move || {
        // Only a box end path writes the selection (commit or press-time
        // restore), so only a running box keeps its own end path in charge.
        let box_running = gesture.with_untracked(|current| matches!(current, Gesture::Box { .. }));
        focused_node.watch_writes();
        focused_edge.watch_writes();
        let focus_set = focused_node.get_untracked().is_some()
            || focused_edge.get_untracked().is_some()
            || pointer_focus.with(|slot| slot.is_some());
        let current = selection.get();

        lock_clear(&current, focus_set, box_running)
    };

    let apply = move |clear: LockClear| {
        if clear.selection {
            apply_selection(controller.as_ref(), selection, &Selection::default());
        }

        if clear.focus {
            focus_visible.set(false);
            focused_node.set(None);
            focused_edge.set(None);
            pointer_focus.replace(None);
        }
    };

    (Rc::new(decide), Rc::new(apply))
}

/// Runs the armed-connection and right-pan reaction when input turns off.
pub(super) fn arm_lock(core: &CoreState, lock: &LockReaction) {
    let interactive = core.interactive;
    let interactive_prop = core.interactive_prop;
    let arm = lock.arm();

    effect(move || {
        if !interactive.get() || !interactive_prop.get() {
            // The lock reaction transitions the gesture state and emits the
            // ended gesture's events: a deliberate step, so untracked.
            untracked(|| arm());
        }
    });
}

/// The connection mode the current rule selects, read tracked.
///
/// The routed-edge memo reads it inside its computed, so a mode change
/// re-routes every edge in one generation; gesture validation reads the
/// same prop live in the hub, so rendering and validation never disagree.
pub(super) fn current_connection_mode(rule: Prop<Option<ConnectionRule>>) -> ConnectionMode {
    rule.get()
        .unwrap_or_default()
        .mode
        .unwrap_or_default()
        .into()
}

/// Builds the shared connection hub the handles resolve through.
///
/// Every handle below the canvas owner finds the registry, the shared
/// values, and the rules through this one context.
#[expect(
    clippy::too_many_arguments,
    reason = "the hub shares one handle per canvas value, like its struct"
)]
pub(super) fn build_hub(
    core: &CoreState,
    viewport: &ViewportState,
    conn_x: AnimatedValue,
    conn_y: AnimatedValue,
    connection_state: Signal<Option<ActiveConnection>>,
    page_origin: Stored<Point>,
    start_auto_pan: &Rc<dyn Fn(AutoPanStart)>,
    auto_pan_fold: &AutoPanFold,
    stop_auto_pan: &Rc<dyn Fn()>,
) -> ConnectionContext {
    let handle_version = signal(0_u64);
    let registry = HandleRegistry::with_version(handle_version);
    // Mount-time snapshots by intent: radius/click arm gestures at mount,
    // unlike `connection_rule`, which validation reads live per gesture.
    let connection_radius = core.props.connection_radius.get();
    let connect_on_click = core.props.connect_on_click.get();

    ConnectionContext::new(ConnectionParts {
        registry,
        conn_x,
        conn_y,
        state: connection_state,
        nodes: core.nodes,
        placed: core.placed,
        edges: core.edges,
        viewport: viewport.viewport,
        page_origin,
        rule_prop: core.props.connection_rule,
        radius: connection_radius,
        drag_threshold: core.connection_drag_threshold.get_untracked(),
        connect_on_click,
        node_connectable: {
            let connectable_nodes = core.nodes;
            let connectable_prop = core.props.nodes_connectable;
            Rc::new(move |id: &str| {
                connectable_nodes
                    .get_untracked()
                    .iter()
                    .find(|node| node.id == id)
                    .and_then(|node| node.connectable)
                    .unwrap_or_else(|| connectable_prop.get_untracked())
            })
        },
        input_allowed: {
            let scope_enabled = core.interactive;
            let prop_enabled = core.interactive_prop;
            // Tracked reads: the hub's `pan_enabled` bindings freeze at their
            // last value when a lock rebuilds them, so the gate itself must
            // be a dependency or they stay disabled after unlock.
            Rc::new(move || scope_enabled.get() && prop_enabled.get())
        },
        emit: Rc::clone(&core.emit),
        auto_pan_start: {
            let start = Rc::clone(start_auto_pan);
            let hub_origin = page_origin;
            let auto_pan_on_connect = core.auto_pan_on_connect;

            Rc::new(move |origin, flow| {
                // The band is measured from the canvas edge; the gesture
                // reports its origin in surface points.
                let origin = Point {
                    x: origin.x - hub_origin.with(|page| page.x),
                    y: origin.y - hub_origin.with(|page| page.y),
                };

                start(AutoPanStart {
                    value_x: conn_x,
                    value_y: conn_y,
                    origin,
                    pan: auto_pan_on_connect.get_untracked(),
                    connection: Some(flow),
                });
            })
        },
        auto_pan_end: {
            let fold = Rc::clone(auto_pan_fold);
            let stop = Rc::clone(stop_auto_pan);

            Rc::new(move || {
                // Stop the loop with the fold, as `end_auto_pan` does for
                // the other gestures: a tick of the finished connection
                // must not resurrect its auto-pan (or its culling mirror)
                // after the fold cleared both.
                stop();
                fold.borrow()
                    .as_ref()
                    .map_or(Point::default(), |fold| fold())
            })
        },
    })
}

/// The payloads and selection the canvas starts with.
///
/// With a controller, its node and edge lists seed both payload signals and
/// the selection (from their `selected` flags); without one, the app's props
/// seed them, an empty list prop falling back to its defaults. `CoreState`
/// creates the signals with these values, so the mount-time seeding is signal
/// creation rather than a write from the component body; [`mirror`] only
/// subscribes after that.
#[expect(
    clippy::rc_buffer,
    reason = "the signals share one list by refcount, and commits need Rc::make_mut"
)]
pub(super) fn seed_payloads(
    props: &NshFlowViewProps,
    controller: Option<&ControllerHandle>,
) -> (Rc<Vec<NodeRender>>, Rc<Vec<EdgeRender>>, Selection) {
    if let Some(handle) = controller {
        let initial_nodes: Vec<_> = handle.with(Controller::get_nodes);
        let initial_edges = handle.with(Controller::get_edges);
        let rendered_nodes: Vec<_> = initial_nodes.iter().map(render_controller_node).collect();
        let rendered_edges: Vec<_> = initial_edges.iter().map(render_controller_edge).collect();
        let selection = Selection {
            nodes: selected_node_ids(&initial_nodes),
            edges: selected_edge_ids(&rendered_edges),
        };

        return (Rc::new(rendered_nodes), Rc::new(rendered_edges), selection);
    }

    let initial_nodes = props.nodes.get();
    let initial_edges = props.edges.get();
    let defaults_nodes = props.default_nodes.get();
    let first_nodes = if initial_nodes.is_empty() && !defaults_nodes.is_empty() {
        defaults_nodes
    } else {
        initial_nodes
    };
    let defaults_edges = props.default_edges.get();
    let first_edges = if initial_edges.is_empty() && !defaults_edges.is_empty() {
        defaults_edges
    } else {
        initial_edges
    };
    let selection = Selection {
        nodes: selected_render_ids(&first_nodes),
        edges: selected_edge_ids(&first_edges),
    };

    (Rc::new(first_nodes), Rc::new(first_edges), selection)
}

/// Whether two controller node lists differ only in their `selected` flags.
///
/// Selection is interaction state; the view's geometry, routes and indexes
/// must not rebuild when only the flags change.
#[expect(
    clippy::float_cmp,
    reason = "controller echoes carry the exact stored coordinates"
)]
fn same_node_geometry(a: &ControllerNode, b: &ControllerNode) -> bool {
    a.id == b.id
        && a.x == b.x
        && a.y == b.y
        && a.width == b.width
        && a.height == b.height
        && a.label == b.label
        && a.draggable == b.draggable
        && a.kind == b.kind
        && a.data == b.data
        && a.hidden == b.hidden
        && a.connectable == b.connectable
        && a.selectable == b.selectable
        && a.deletable == b.deletable
        && a.focusable == b.focusable
        && a.dragging == b.dragging
        && a.resizing == b.resizing
        && a.z_index == b.z_index
        && a.source_position == b.source_position
        && a.target_position == b.target_position
        && a.aria_label == b.aria_label
        && a.aria_role == b.aria_role
        && a.parent_id == b.parent_id
        && a.extent == b.extent
        && a.expand_parent == b.expand_parent
        && a.origin == b.origin
        && a.initial_width == b.initial_width
        && a.initial_height == b.initial_height
}

/// Whether two controller edge lists differ only in their `selected` flags.
fn same_edge_geometry(a: &ControllerEdge, b: &ControllerEdge) -> bool {
    a.id == b.id
        && a.source == b.source
        && a.source_handle == b.source_handle
        && a.target == b.target
        && a.target_handle == b.target_handle
        && a.kind == b.kind
        && a.path_options == b.path_options
        && a.marker_start == b.marker_start
        && a.marker_end == b.marker_end
        && a.data == b.data
        && a.label == b.label
        && a.label_show_bg == b.label_show_bg
        && a.label_bg_padding == b.label_bg_padding
        && a.label_bg_radius == b.label_bg_radius
        && a.hidden == b.hidden
        && a.selectable == b.selectable
        && a.deletable == b.deletable
        && a.focusable == b.focusable
        && a.reconnectable == b.reconnectable
        && a.interaction_width == b.interaction_width
        && a.z_index == b.z_index
        && a.animated == b.animated
        && a.aria_label == b.aria_label
        && a.aria_role == b.aria_role
        && a.edge_type == b.edge_type
}

/// Whether two render-node payloads differ only in their `selected` flags.
#[expect(
    clippy::float_cmp,
    reason = "prop mirrors carry the exact stored coordinates"
)]
fn same_render_node_geometry(a: &NodeRender, b: &NodeRender) -> bool {
    a.id == b.id
        && a.x == b.x
        && a.y == b.y
        && a.width == b.width
        && a.height == b.height
        && a.label == b.label
        && a.draggable == b.draggable
        && a.kind == b.kind
        && a.data == b.data
        && a.hidden == b.hidden
        && a.connectable == b.connectable
        && a.selectable == b.selectable
        && a.deletable == b.deletable
        && a.focusable == b.focusable
        && a.dragging == b.dragging
        && a.resizing == b.resizing
        && a.z_index == b.z_index
        && a.source_position == b.source_position
        && a.target_position == b.target_position
        && a.aria_label == b.aria_label
        && a.aria_role == b.aria_role
        && a.parent_id == b.parent_id
        && a.extent == b.extent
        && a.expand_parent == b.expand_parent
        && a.origin == b.origin
        && a.initial_width == b.initial_width
        && a.initial_height == b.initial_height
}

/// Whether two render-edge payloads differ only in their `selected` flags.
fn same_render_edge_geometry(a: &EdgeRender, b: &EdgeRender) -> bool {
    a.id == b.id
        && a.source == b.source
        && a.source_handle == b.source_handle
        && a.target == b.target
        && a.target_handle == b.target_handle
        && a.kind == b.kind
        && a.path_options == b.path_options
        && a.marker_start == b.marker_start
        && a.marker_end == b.marker_end
        && a.data == b.data
        && a.label == b.label
        && a.label_show_bg == b.label_show_bg
        && a.label_bg_padding == b.label_bg_padding
        && a.label_bg_radius == b.label_bg_radius
        && a.hidden == b.hidden
        && a.selectable == b.selectable
        && a.deletable == b.deletable
        && a.focusable == b.focusable
        && a.reconnectable == b.reconnectable
        && a.interaction_width == b.interaction_width
        && a.z_index == b.z_index
        && a.animated == b.animated
        && a.aria_label == b.aria_label
        && a.aria_role == b.aria_role
        && a.edge_type == b.edge_type
}

/// Mirrors the controller into the view, or the app props without one.
///
/// A controller method called from JavaScript runs where the components'
/// graph is not entered. The listeners store the latest value and wake a
/// task, which writes the view's signals inside the runtime.
#[expect(
    clippy::too_many_lines,
    reason = "one subscription per controller surface"
)]
pub(super) fn mirror(core: &CoreState, gestures: &GestureState, viewport: &ViewportState) {
    let controller = core.controller.clone();
    let nodes = core.nodes;
    let edges = core.edges;
    let viewport_target = viewport.viewport;
    let viewport_committed = viewport.committed;
    let pan_x = viewport.pan_x;
    let pan_y = viewport.pan_y;
    let zoom = viewport.zoom;
    let selection = core.selection;
    let dragging = gestures.dragging;
    let animate_viewport = core.animate_viewport;
    let self_write_task = core.self_write;

    let pending_nodes = Rc::new(RefCell::new(None::<Vec<ControllerNode>>));
    let pending_edges = Rc::new(RefCell::new(None::<Vec<ControllerEdge>>));
    let pending_viewport = Rc::new(RefCell::new(None::<Viewport>));
    let wake = Wake::default();

    if let Some(handle) = &controller {
        // A controller method called from JavaScript runs where the
        // components' graph is not entered. The listeners store the latest
        // value and wake a task, which writes the view's signals inside the
        // runtime.
        let stop_nodes = handle.with(|flow| {
            let pending = Rc::clone(&pending_nodes);
            let wake = wake.clone();
            flow.on_nodes_change_native(move |next| {
                *pending.borrow_mut() = Some(next.to_vec());
                wake.wake();
            })
        });
        let stop_edges = handle.with(|flow| {
            let pending = Rc::clone(&pending_edges);
            let wake = wake.clone();
            flow.on_edges_change_native(move |next| {
                *pending.borrow_mut() = Some(next.to_vec());
                wake.wake();
            })
        });
        let stop_viewport = handle.with(|flow| {
            let pending = Rc::clone(&pending_viewport);
            let wake = wake.clone();
            flow.on_viewport_change_native(move |next| {
                *pending.borrow_mut() = Some(*next);
                wake.wake();
            })
        });

        let wake_task = wake;
        let nodes_task = pending_nodes;
        let edges_task = pending_edges;
        let viewport_task = pending_viewport;
        let node_targets = nodes;
        let edge_targets = edges;
        let selection_task = selection;
        let mut last_nodes = handle.with(Controller::get_nodes);
        let mut last_edges = handle.with(Controller::get_edges);

        spawn(async move {
            loop {
                wake_task.wait().await;

                let next = nodes_task.borrow_mut().take();

                if let Some(next) = next {
                    // Each list arrival updates its own half: a node write
                    // never clears an edge selection the edge list has not
                    // confirmed yet, and the reverse. The write is gated on
                    // a real change, like the set it replaces: an unchanged
                    // echo must not rebuild the layers mid-gesture.
                    let nodes = selected_node_ids(&next);
                    let current = selection_task.get_untracked();
                    if current.nodes != nodes {
                        selection_task.set(Selection {
                            nodes,
                            edges: current.edges,
                        });
                    }

                    let geometry_changed = last_nodes.len() != next.len()
                        || last_nodes
                            .iter()
                            .zip(&next)
                            .any(|(old, new)| !same_node_geometry(old, new));

                    // The native pan belongs to a node view; replacing the
                    // node layer mid-gesture would end it. The commit
                    // refreshes the layer once the gesture is over. A
                    // selection-only change leaves the geometry payloads
                    // alone, so placement, routing and islands stay put.
                    if geometry_changed && !dragging.get() {
                        node_targets
                            .set(Rc::new(next.iter().map(render_controller_node).collect()));
                    }

                    last_nodes = next;
                }

                let next = edges_task.borrow_mut().take();

                if let Some(next) = next {
                    let geometry_changed = last_edges.len() != next.len()
                        || last_edges
                            .iter()
                            .zip(&next)
                            .any(|(old, new)| !same_edge_geometry(old, new));
                    let edges: BTreeSet<String> = next
                        .iter()
                        .filter(|edge| edge.selected)
                        .map(|edge| edge.id.clone())
                        .collect();
                    let current = selection_task.get_untracked();
                    if current.edges != edges {
                        selection_task.set(Selection {
                            nodes: current.nodes,
                            edges,
                        });
                    }

                    if geometry_changed {
                        let rendered: Vec<_> = next.iter().map(render_controller_edge).collect();
                        edge_targets.set(Rc::new(rendered));
                    }

                    last_edges = next;
                }

                let next = viewport_task.borrow_mut().take();

                if let Some(next) = next {
                    // A view-originated write already moved the layers and
                    // started any ease it asked for; replaying the echo
                    // (which would have to be direct) would stop that ease at
                    // its end. The echo is recognized by value, so an app
                    // write coalesced into the same pending slot still
                    // animates through the branch below.
                    let from_self = self_write_task.replace(None) == Some(next);

                    if !from_self {
                        apply_visuals(
                            pan_x,
                            pan_y,
                            zoom,
                            viewport_target,
                            viewport_committed,
                            next,
                            animate_viewport.get_untracked(),
                        );
                    }
                }
            }
        });

        // The stops remove the listeners when the component's owner goes.
        let _listeners = stored(vec![stop_nodes, stop_edges, stop_viewport]);
    } else {
        // The app's props stay the source of truth: mirror them into the
        // signals the layers read, and a drag commit writes the same signal.
        // The first values were seeded when the signals were created (see
        // `seed_payloads`), so the selection a host starts with is the
        // baseline `SelectionChange` compares against. Without a list prop,
        // the defaults seed the signals once and the canvas owns them.
        let props_nodes = core.props.nodes;
        let props_edges = core.props.edges;
        let props_default_nodes = core.props.default_nodes;
        let props_default_edges = core.props.default_edges;
        let seeded = props_nodes.get().is_empty() && !props_default_nodes.get().is_empty();
        let seeded_edges = props_edges.get().is_empty() && !props_default_edges.get().is_empty();

        // A default-seeded list stays the canvas's own until the app writes a
        // real one; from then on the prop is the source of truth, empty
        // included.
        let nodes_taken = Rc::new(Cell::new(false));
        let edges_taken = Rc::new(Cell::new(false));
        let target = nodes;
        let nodes_selection = selection;
        // A write landing mid-drag waits here instead of being dropped:
        // the drag's end settles the latest list (see
        // `apply_pending_props_nodes`), so the app's write survives.
        let pending = Rc::clone(&core.pending_props_nodes);
        effect(move || {
            let next = props_nodes.get();

            // The mirror writes are deliberate steps, not a derived value:
            // the seeded/taken ownership and the mid-drag deferral need the
            // current list and the pending slot, so the prop read above stays
            // tracked while the writes run untracked.
            untracked(|| {
                if !next.is_empty() {
                    nodes_taken.set(true);
                }

                if seeded && next.is_empty() && !nodes_taken.get() {
                    return;
                }

                // Gated like the set it replaces: an unchanged echo must not
                // rebuild the layers mid-gesture.
                let nodes = selected_render_ids(&next);
                let current = nodes_selection.get_untracked();
                if current.nodes != nodes {
                    nodes_selection.set(Selection {
                        nodes,
                        edges: current.edges,
                    });
                }

                let geometry_changed = target.with_untracked(|current| {
                    current.len() != next.len()
                        || current
                            .iter()
                            .zip(&next)
                            .any(|(old, new)| !same_render_node_geometry(old, new))
                });

                if geometry_changed {
                    if dragging.get() {
                        *pending.borrow_mut() = Some(next);
                    } else {
                        target.set(Rc::new(next));
                    }
                }
            });
        });

        let target = edges;
        let edges_selection = selection;
        effect(move || {
            let next = props_edges.get();

            // As above: the edge half follows only its own prop and defers
            // nothing, but its writes stay a deliberate step.
            untracked(|| {
                if !next.is_empty() {
                    edges_taken.set(true);
                }

                if seeded_edges && next.is_empty() && !edges_taken.get() {
                    return;
                }

                // Gated like the set it replaces: an unchanged echo must not
                // rebuild the layers mid-gesture.
                let edges = selected_edge_ids(&next);
                let current = edges_selection.get_untracked();
                if current.edges != edges {
                    edges_selection.set(Selection {
                        nodes: current.nodes,
                        edges,
                    });
                }

                let geometry_changed = target.with_untracked(|current| {
                    current.len() != next.len()
                        || current
                            .iter()
                            .zip(&next)
                            .any(|(old, new)| !same_render_edge_geometry(old, new))
                });

                if geometry_changed {
                    target.set(Rc::new(next));
                }
            });
        });
    }
}

/// Reports a committed selection change once, with the selected payloads.
///
/// It covers both the view's own gestures and an app's writes through the
/// controller: both end as a committed node or edge list.
pub(super) fn report_selection(core: &CoreState, gestures: &GestureState) {
    // The baseline `SelectionChange` compares against: the mount-time value,
    // read directly instead of scanning payload flags.
    gestures
        .last_selection
        .replace(core.selection.get_untracked());

    let emit_selection = Rc::clone(&core.emit);
    let nodes = core.nodes;
    let edges = core.edges;
    let selection = core.selection;
    let last_selection = gestures.last_selection;
    let deletion_announced = gestures.deletion_announced;
    let disable_keyboard_a11y = core.disable_keyboard_a11y;
    let aria = core.aria;
    effect(move || {
        let current_nodes = nodes.get();
        let current_edges = edges.get();
        let current = selection.get();

        let changed = last_selection.with(|last| *last != current);
        if !changed {
            return;
        }

        last_selection.replace(current.clone());

        let payload_nodes = selected_payloads(
            &current_nodes,
            |node| current.contains_node(&node.id),
            |_| true,
        );
        let payload_edges: Vec<EdgeRender> = current_edges
            .iter()
            .filter(|edge| current.contains_edge(&edge.id))
            .cloned()
            .map(|edge| EdgeRender {
                selected: true,
                ..edge
            })
            .collect();

        // A deletion already announced itself once; the selection clear that
        // follows it must not add "Nothing selected" on top.
        let deleted = deletion_announced.with(|announced| std::mem::replace(announced, false));
        if !deleted && !disable_keyboard_a11y.get_untracked() {
            let spoken =
                aria.with(|aria| aria.selection_text(payload_nodes.len(), payload_edges.len()));
            announce_for_accessibility(spoken);
        }

        emit_selection(NshFlowViewEvent::SelectionChange(SelectionEvent {
            nodes: payload_nodes,
            edges: payload_edges,
        }));
    });
}

/// Runs the selection and focus clear when input turns off.
///
/// The effect stays subscribed to selection and explicit focus writes while
/// locked: a value acquired then (keyboard, a11y or an app write) must rerun
/// it and clear too. The lock press runs the same clear itself first, so this
/// run has nothing left to write.
pub(super) fn clear_on_lock(core: &CoreState, lock: &LockReaction) {
    let interactive = core.interactive;
    let interactive_prop = core.interactive_prop;
    let decide = Rc::clone(&lock.decide);
    let apply = Rc::clone(&lock.apply);

    effect(move || {
        // Read both signals separately so the effect tracks each one even
        // when the first already disables input.
        let enabled = interactive.get();
        let prop_enabled = interactive_prop.get();
        if enabled && prop_enabled {
            return;
        }

        let plan = decide();

        // The writes are a deliberate reaction, not a computation: run
        // untracked so the debug effect-write diagnostic does not report
        // them while the decision above stays tracked (nsh-core treats
        // untracked writes as deliberate steps, as a resource's load).
        untracked(|| apply(plan));
    });
}

/// The parts of selection and focus a lock clears.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct LockClear {
    /// The selection was non-empty.
    selection: bool,

    /// A focus indicator or the pointer-focus record was set.
    focus: bool,
}

/// Decides what a lock clears.
///
/// A running box keeps its own end path, and an already-clear canvas stays
/// untouched, so no spurious selection change is reported.
fn lock_clear(selection: &Selection, focus_set: bool, box_running: bool) -> LockClear {
    if box_running {
        return LockClear::default();
    }

    LockClear {
        selection: !selection.is_empty(),
        focus: focus_set,
    }
}

/// Mirrors the `viewport` prop when no controller is given.
///
/// Every change it reports moves the layers without waiting for a gesture.
pub(super) fn mirror_viewport_prop(core: &CoreState, viewport_state: &ViewportState) {
    let props_controller = core.controller.clone();
    let viewport_prop = core.props.viewport;
    let limits = core.limits;
    let pan_x = viewport_state.pan_x;
    let pan_y = viewport_state.pan_y;
    let zoom = viewport_state.zoom;
    let animate_viewport = core.animate_viewport;
    effect(move || {
        if props_controller.is_some() {
            return;
        }

        if let Some(next) = viewport_prop.get() {
            let next = clamp_viewport(next.into(), &limits);

            // The committed viewport follows the prop through its linked
            // signal; this run only moves the animated layers, which is not
            // a signal write. A prop that turns `None` does nothing here:
            // the linked source keeps the current viewport.
            apply_layers(pan_x, pan_y, zoom, next, animate_viewport.get_untracked());
        }
    });
}

/// Builds the viewport fold the gestures commit through.
///
/// Writes a viewport into both layers and the internal signal, then tells
/// the app. Pan, wheel, pinch, and the initial fit all go through here.
/// `animate` is used for discrete changes (a double press, a controller
/// write); a gesture always applies its values directly.
pub(super) fn init(
    core: &CoreState,
    gestures: &GestureState,
    viewport_state: &ViewportState,
) -> WiringState {
    let limits = core.limits;
    let controller_handle = core.controller.clone();
    let self_write = core.self_write;
    let size = core.size;
    let translate_extent = core.translate_extent;
    let cx = core.cx;
    let pan_x = viewport_state.pan_x;
    let pan_y = viewport_state.pan_y;
    let zoom = viewport_state.zoom;
    let viewport = viewport_state.viewport;
    let committed = viewport_state.committed;

    // Writes a viewport into both layers and the internal signal, then tells
    // the app. Pan, wheel, pinch, and the initial fit all go through here.
    // `animate` is used for discrete changes (a double press, a controller
    // write); a gesture always applies its values directly.
    let apply_with: Rc<dyn Fn(Viewport, bool) -> Viewport> =
        Rc::new(move |next: Viewport, animate: bool| -> Viewport {
            let finalize = |viewport: Viewport| {
                let clamped = clamp_viewport(viewport, &limits);
                let (width, height) = size.get_untracked();

                constrain_viewport(
                    clamped,
                    crate::core::elements::Size { width, height },
                    translate_extent
                        .get_untracked()
                        .and_then(Extent::rect)
                        .map(Into::into),
                )
            };

            if let Some(handle) = &controller_handle {
                let stored = handle.with_mut(|flow| {
                    flow.set_viewport(next.into());
                    flow.get_viewport()
                });

                let stored = finalize(stored.into());

                // The controller constrains with its own extent; when the view's
                // extent is tighter, the constrained value goes back so the one
                // source of truth holds what the layers show.
                if stored != stored_controller_value(handle) {
                    handle.with_mut(|flow| flow.set_viewport(stored.into()));
                }

                // The controller's notification echoes this write back through
                // the mirror task; record the post-writeback value so the task
                // recognizes and skips exactly that echo instead of snapping
                // the layers to its end. The pending slot holds the latest
                // notification, which is this final write, so the comparison
                // there is exact.
                self_write.replace(Some(stored));

                apply_visuals(pan_x, pan_y, zoom, viewport, committed, stored, animate);
                cx.emit(NshFlowViewEvent::ViewportChange(stored.into()));
                return stored;
            }

            let next = finalize(next);
            apply_visuals(pan_x, pan_y, zoom, viewport, committed, next, animate);
            cx.emit(NshFlowViewEvent::ViewportChange(next.into()));
            next
        });

    let apply: Rc<dyn Fn(Viewport) -> Viewport> = {
        let apply_with = Rc::clone(&apply_with);
        Rc::new(move |next: Viewport| apply_with(next, false))
    };
    let apply_animated: Rc<dyn Fn(Viewport) -> Viewport> = {
        let apply_with = Rc::clone(&apply_with);
        Rc::new(move |next: Viewport| apply_with(next, true))
    };

    // Folds a finished gesture's auto-pan offset into the committed
    // viewport, so the layers stay where the gesture left them. The offset
    // is read before it is cleared, so a caller can settle the gesture with
    // the same value.
    let fold_auto_pan: Rc<dyn Fn() -> Point> = {
        let finish_apply = Rc::clone(&apply);
        let auto_x = viewport_state.auto_x;
        let auto_y = viewport_state.auto_y;
        let auto_shift = viewport_state.auto_shift;
        let live_pointer = gestures.live_pointer;
        let viewport = viewport_state.viewport;
        let live_viewport = viewport_state.live_viewport;
        let auto_pan_live = Rc::clone(&gestures.auto_pan_live);

        Rc::new(move || {
            let total = auto_shift.get_untracked();
            auto_x.set(0.0);
            auto_y.set(0.0);
            auto_shift.set(Point::default());
            live_pointer.set(None);
            // The tick mirrored its clamped candidate into the live
            // viewport for culling; the fold drops that mirror (while it
            // still owns it) as the committed viewport below takes over.
            super::gestures::clear_auto_pan_live(&auto_pan_live, live_viewport);

            if total == Point::default() {
                return total;
            }

            let current = viewport.get_untracked();
            finish_apply(Viewport {
                x: current.x + total.x,
                y: current.y + total.y,
                zoom: current.zoom,
            });

            total
        })
    };
    *gestures.auto_pan_fold.borrow_mut() = Some(Rc::clone(&fold_auto_pan));

    // Ends a gesture's tracking and returns the offset it folded in.
    let end_auto_pan: Rc<dyn Fn() -> Point> = {
        let fold = Rc::clone(&fold_auto_pan);
        let stop = Rc::clone(&gestures.stop_auto_pan);

        Rc::new(move || {
            stop();
            fold()
        })
    };

    WiringState {
        apply,
        apply_animated,
        end_auto_pan,
    }
}

/// Reports development diagnostics once per case and kind.
///
/// An unknown node or edge type, or a parent extent on a parentless node.
/// Each case and kind is reported once per handler; replacing the handler
/// replays the live ones.
pub(super) fn diagnostics(core: &CoreState) {
    let on_error = core.props.on_error;
    let node_registry = core.node_types;
    let edge_registry = core.edge_types;
    let nodes = core.nodes;
    let edges = core.edges;
    let reported = stored(BTreeSet::<String>::new());
    let seen_handler = stored(Option::<ErrorHandler>::None);

    effect(move || {
        let Some(handler) = on_error.get() else {
            return;
        };

        // A new handler has not seen anything yet.
        if seen_handler.with(|seen| seen.as_ref() != Some(&handler)) {
            seen_handler.replace(Some(handler.clone()));
            reported.with(BTreeSet::clear);
        }

        let node_list = nodes.get();
        let edge_list = edges.get();
        let known_nodes = node_registry.get();
        let known_edges = edge_registry.get();
        let ids: BTreeSet<&str> = node_list.iter().map(|node| node.id.as_str()).collect();
        let mut live: BTreeSet<String> = BTreeSet::new();

        for node in node_list.iter() {
            if let Some(kind) = node.kind.as_deref()
                && !built_in_kind_name(kind)
                && !known_nodes.iter().any(|entry| entry.kind == kind)
            {
                let key = format!("node:{kind}");

                live.insert(key.clone());
                report_once(
                    reported,
                    &handler,
                    &key,
                    FlowError::new(
                        FlowErrorCode::UnknownNodeType,
                        format!("Node type \"{kind}\" not found. Using fallback type \"default\"."),
                    ),
                );
            }

            // The reference reports a missing parent, and an expanding
            // child is never clamped, so it reports neither.
            let missing_parent = node
                .parent_id
                .as_deref()
                .is_none_or(|parent| !ids.contains(parent));

            if node.extent == Some(NodeExtent::Parent) && !node.expand_parent && missing_parent {
                let key = format!("extent:{}", node.id);

                live.insert(key.clone());
                report_once(
                    reported,
                    &handler,
                    &key,
                    FlowError::new(
                        FlowErrorCode::ParentExtentWithoutParent,
                        "Only child nodes can use a parent extent.",
                    ),
                );
            }
        }

        for edge in edge_list.iter() {
            if let Some(name) = edge.edge_type.as_deref()
                && !built_in_edge_type_name(name)
                && !known_edges.iter().any(|entry| entry.kind == name)
            {
                let key = format!("edge:{name}");

                live.insert(key.clone());
                report_once(
                    reported,
                    &handler,
                    &key,
                    FlowError::new(
                        FlowErrorCode::UnknownEdgeType,
                        format!("Edge type \"{name}\" not found. Using fallback type \"default\"."),
                    ),
                );
            }
        }

        // Forget a case that no longer applies, so a later regression
        // reports again.
        reported.with(|seen| seen.retain(|key| live.contains(key)));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selected_a() -> Selection {
        Selection {
            nodes: ["a".to_owned()].into_iter().collect(),
            edges: BTreeSet::default(),
        }
    }

    #[test]
    fn a_lock_clears_only_what_is_set() {
        assert_eq!(
            lock_clear(&selected_a(), true, false),
            LockClear {
                selection: true,
                focus: true,
            },
        );

        assert_eq!(
            lock_clear(&Selection::default(), false, false),
            LockClear::default(),
            "an already-clear canvas is left untouched, so no selection change is reported",
        );
    }

    #[test]
    fn a_running_box_keeps_the_clear_for_its_end_path() {
        assert_eq!(
            lock_clear(&selected_a(), true, true),
            LockClear::default(),
            "a locked box restores its press-time selection at the drop",
        );

        assert_eq!(
            lock_clear(&selected_a(), true, false),
            LockClear {
                selection: true,
                focus: true,
            },
            "a pan or wheel end writes no selection, so the lock still clears",
        );
    }
}
