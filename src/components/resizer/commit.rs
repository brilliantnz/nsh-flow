//! The commit path of a resize gesture.
//!
//! Event payloads, lifecycle handlers, the guard, the box write, and the
//! canvas registration a resize control mounts.

use std::cell::Cell;
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::bridge::{
    NodeRender, NodeResizeEvent, ResizeHandler, ResizeHandlerInner, ResizeParams,
    ResizeParamsWithDirection, ShouldResize, ShouldResizeInner, node_bounds,
};
use crate::components::flow_view::placement::PlacedNodes;
use crate::components::flow_view::{
    NodeBoxCommit, Selection, commit_boxes, node_snapshot, nodes_snapshot, refresh_nodes,
};
use crate::core::viewport::{Point, Rect};

use super::{ResizeGesture, ResizeLayerParts, ResizeSpec};

/// The event payload for `id` at `params`, when the node is still drawn.
pub(crate) fn resize_event(
    placed: &PlacedNodes,
    nodes: &[NodeRender],
    selection: &Selection,
    id: &str,
    params: ResizeParams,
) -> Option<NodeResizeEvent> {
    let node = node_snapshot(selection, placed.get(id)?.payload);
    // `params` is the placed box; the event's node keeps the payload position
    // the app wrote, which is relative to its parent.
    let node = NodeRender {
        width: Some(params.width),
        height: Some(params.height),
        ..node
    };

    Some(NodeResizeEvent {
        node,
        params,
        nodes: nodes_snapshot(selection, nodes),
    })
}

/// Calls a component's resize lifecycle handler, if the app gave one.
pub(crate) fn fire_handler(handler: Option<&ResizeHandler>, event: &NodeResizeEvent) {
    let Some(handler) = handler else {
        return;
    };

    match handler.inner() {
        ResizeHandlerInner::Js(callback) => callback.post(event.clone()),
        ResizeHandlerInner::Native(call) => call(event),
    }
}

/// The commits a resize writes: the resized box, and every child kept where
/// it draws when the box's corner moves.
///
/// A child keeps its flow position when the parent's corner moves: its
/// committed box is the one it already draws at, and the conversion to a
/// relative position absorbs the parent's move. A resize that leaves the
/// corner alone needs no child write.
fn resize_commits(placed: &PlacedNodes, node: &str, next: Rect) -> Vec<NodeBoxCommit> {
    let mut commits = vec![NodeBoxCommit {
        id: node.to_owned(),
        x: next.x,
        y: next.y,
        width: Some(next.width),
        height: Some(next.height),
    }];

    let current = placed.box_of(node);
    let corner_moved = current.is_none_or(|current| {
        (next.x - current.x).abs() >= 1e-9 || (next.y - current.y).abs() >= 1e-9
    });

    if corner_moved {
        for entry in placed
            .iter()
            .filter(|entry| entry.payload.parent_id.as_deref() == Some(node))
        {
            commits.push(NodeBoxCommit {
                id: entry.payload.id.clone(),
                x: entry.rect.x,
                y: entry.rect.y,
                width: None,
                height: None,
            });
        }
    }

    commits
}

/// Writes one preview box of a running resize, keeping every child where it
/// draws.
pub(crate) fn commit_live_resize(parts: &ResizeLayerParts, node: &str, next: Rect) {
    let placed = parts.placed.get_untracked();
    let commits = resize_commits(&placed, node, next);

    commit_boxes(
        parts.controller.as_ref(),
        parts.nodes,
        &commits,
        &placed,
        parts.node_origin,
    );
}

/// Puts the node back at the box its gesture started from, after previews.
fn restore_start(parts: &ResizeLayerParts, state: &ResizeGesture) {
    let Some(drawn) = parts.placed.get_untracked().box_of(&state.node) else {
        // The node left the graph: its start is already answered.
        return;
    };

    if drawn == state.start {
        return;
    }

    commit_live_resize(parts, &state.node, state.start);
    refresh_nodes(parts.controller.as_ref(), parts.nodes, parts.selection);
}

/// Releases one running gesture; the last one settles the controls.
///
/// The count is given back once: a gesture that died with its view was
/// already released by that view's cleanup. The layer's version is derived
/// from this count (see [`resize_layer`](super::resize_layer)): giving it
/// back settles the controls when it reaches zero.
fn release(parts: &ResizeLayerParts, running: &Cell<bool>) {
    if !running.replace(false) {
        return;
    }

    parts.active.update(|active| {
        debug_assert!(*active > 0, "a resize end must own one running gesture");
        *active = active.saturating_sub(1);
    });
}

/// Reports a gesture's end, then releases it.
///
/// A node that left the graph mid-gesture still ends it: the event carries
/// the render the gesture started from, at the box it started from, so a
/// start never goes unanswered.
fn report_end(
    parts: &ResizeLayerParts,
    spec: &ResizeSpec,
    state: &ResizeGesture,
    running: &Cell<bool>,
) {
    let node_list = parts.nodes.get_untracked();
    let placed = parts.placed.get_untracked();
    let selection = parts.selection.get_untracked();

    let (node, params) = if let Some(entry) = placed.get(&state.node) {
        (
            node_snapshot(&selection, entry.payload),
            ResizeParams::from_rect(node_bounds(entry.payload)),
        )
    } else {
        let mut node = state.render.clone();
        node.x = state.start.x;
        node.y = state.start.y;
        node.width = Some(state.start.width);
        node.height = Some(state.start.height);
        (
            node_snapshot(&selection, &node),
            ResizeParams::from_rect(state.start.into()),
        )
    };

    let event = NodeResizeEvent {
        node,
        params,
        nodes: nodes_snapshot(&selection, &node_list),
    };

    fire_handler(spec.on_end.as_ref(), &event);

    release(parts, running);
}

/// Reports a gesture that changed nothing: its end is still a resize end.
pub(crate) fn finish_without_commit(
    parts: &ResizeLayerParts,
    spec: &ResizeSpec,
    state: &ResizeGesture,
    running: &Cell<bool>,
) {
    // The live preview goes back to the box the gesture started from, so
    // the end reports the committed box.
    restore_start(parts, state);

    report_end(parts, spec, state, running);
}

/// Reports the end of a gesture a newer gesture superseded.
///
/// The new gesture owns the boxes and the layer now, so this end writes
/// nothing back and only answers its own start.
pub(crate) fn finish_superseded(
    parts: &ResizeLayerParts,
    spec: &ResizeSpec,
    state: &ResizeGesture,
    running: &Cell<bool>,
) {
    report_end(parts, spec, state, running);
}

/// Asks the guard, then commits and reports the resize when it allows it.
pub(crate) fn commit_guarded(
    parts: &ResizeLayerParts,
    spec: &Rc<ResizeSpec>,
    gesture_id: Rc<Cell<u64>>,
    running: Rc<Cell<bool>>,
    state: &ResizeGesture,
    next: Rect,
    direction: Point,
) {
    let params = ResizeParamsWithDirection::new(next.into(), direction.into());

    match spec.should_resize.as_ref().map(ShouldResize::inner) {
        None => commit_resize(parts, spec, state, next, &running),
        Some(ShouldResizeInner::Native(guard)) => {
            if guard(&params) {
                commit_resize(parts, spec, state, next, &running);
            } else {
                finish_without_commit(parts, spec, state, &running);
            }
        }
        Some(ShouldResizeInner::Js(callback)) => {
            // The task outlives the guard borrow; the commit and both events
            // wait for its answer, so the order matches the native guard.
            let callback = callback.clone();
            let parts = parts.clone();
            let spec = Rc::clone(spec);
            let state = state.clone();

            spawn(async move {
                let allowed = matches!(callback.call_async(params).await, Ok(true));

                // A gesture that started while the guard ran owns the boxes
                // now, even if it already finished; this end must not commit
                // or restore over it.
                if gesture_id.get() != state.id {
                    finish_superseded(&parts, &spec, &state, &running);
                    return;
                }

                if allowed {
                    commit_resize(&parts, &spec, &state, next, &running);
                } else {
                    finish_without_commit(&parts, &spec, &state, &running);
                }
            });
        }
    }
}

/// Writes the resized box, then reports the resize and its end.
fn commit_resize(
    parts: &ResizeLayerParts,
    spec: &ResizeSpec,
    state: &ResizeGesture,
    next: Rect,
    running: &Cell<bool>,
) {
    let placed = parts.placed.get_untracked();
    let commits = resize_commits(&placed, &state.node, next);

    commit_boxes(
        parts.controller.as_ref(),
        parts.nodes,
        &commits,
        &placed,
        parts.node_origin,
    );
    refresh_nodes(parts.controller.as_ref(), parts.nodes, parts.selection);

    // Post-write snapshot: the commit event's node agrees with the last
    // preview frame (with a controller, the write + refresh above land first).
    let placed = parts.placed.get_untracked();
    let node_list = parts.nodes.get_untracked();
    let selection = parts.selection.get_untracked();
    let params = ResizeParams::from_rect(next.into());

    if let Some(event) = resize_event(&placed, &node_list, &selection, &state.node, params) {
        fire_handler(spec.on_resize.as_ref(), &event);
    }

    // The end reports the committed box; a node that left while an async
    // guard was pending still answers its start.
    report_end(parts, spec, state, running);
}

/// Registers a spec with the canvas for as long as the effect lives.
pub(crate) fn register(target: Signal<Vec<Rc<ResizeSpec>>>, spec: Rc<ResizeSpec>) {
    // A lifecycle step, not a computation: deliberately untracked so the
    // debug effect-write diagnostic does not report it (nsh-core treats
    // untracked writes as deliberate steps, as a resource's load). The
    // update itself does not subscribe to the list either way.
    untracked(|| target.update(|registered| registered.push(Rc::clone(&spec))));

    // The registration belongs to the effect: a prop change or an unmount
    // takes it back, and a sibling's registration stays untouched.
    cleanup(move || {
        target.update(|registered| registered.retain(|entry| !Rc::ptr_eq(entry, &spec)));
    });
}
