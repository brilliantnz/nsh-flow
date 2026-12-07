//! The commit path of a resize gesture.
//!
//! Event payloads, lifecycle handlers, the guard, the box write, and the
//! canvas registration a resize control mounts.

use std::rc::Rc;

use nsh_core::prelude::*;

use crate::bridge::{
    NodeRender, NodeResizeEvent, ResizeHandler, ResizeHandlerInner, ResizeParams,
    ResizeParamsWithDirection, ShouldResize, ShouldResizeInner, node_bounds,
};
use crate::components::flow_view::{NodeBoxCommit, NshFlowViewEvent, commit_boxes, refresh_nodes};
use crate::core::viewport::{Point, Rect};

use super::{ResizeGesture, ResizeLayerParts, ResizeSpec};

/// The event payload for `id` at `params`, when the node is still drawn.
pub(crate) fn resize_event(
    nodes: &[NodeRender],
    id: &str,
    params: ResizeParams,
) -> Option<NodeResizeEvent> {
    let node = nodes.iter().find(|node| node.id == id)?.clone();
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
        nodes: nodes.to_vec(),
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

/// Reports a gesture that changed nothing: its end is still a resize end.
pub(crate) fn finish_without_commit(
    parts: &ResizeLayerParts,
    spec: &ResizeSpec,
    state: &ResizeGesture,
) {
    let node_list = parts.nodes.get_untracked();

    // A node that left the graph mid-gesture still ends it: the event carries
    // the box the gesture started from, so a start never goes unanswered.
    let (node, params) = if let Some(node) = node_list.iter().find(|node| node.id == state.node) {
        (node.clone(), ResizeParams::from_rect(node_bounds(node)))
    } else {
        // The node left the graph mid-gesture: report the render the gesture
        // started from, at the box it started from.
        let mut node = state.render.clone();
        node.x = state.start.x;
        node.y = state.start.y;
        node.width = Some(state.start.width);
        node.height = Some(state.start.height);
        (node, ResizeParams::from_rect(state.start))
    };

    let event = NodeResizeEvent {
        node,
        params,
        nodes: node_list,
    };

    fire_handler(spec.on_end.as_ref(), &event);
    (parts.emit)(NshFlowViewEvent::NodeResizeEnd(event));
}

/// Asks the guard, then commits and reports the resize when it allows it.
pub(crate) fn commit_guarded(
    parts: &ResizeLayerParts,
    spec: &Rc<ResizeSpec>,
    state: &ResizeGesture,
    next: Rect,
    direction: Point,
) {
    let params = ResizeParamsWithDirection::new(next, direction);

    match spec.should_resize.as_ref().map(ShouldResize::inner) {
        None => commit_resize(parts, spec, state, next),
        Some(ShouldResizeInner::Native(guard)) => {
            if guard(&params) {
                commit_resize(parts, spec, state, next);
            } else {
                finish_without_commit(parts, spec, state);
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
                if matches!(callback.call_async(params).await, Ok(true)) {
                    commit_resize(&parts, &spec, &state, next);
                } else {
                    finish_without_commit(&parts, &spec, &state);
                }
            });
        }
    }
}

/// Writes the resized box, then reports the resize and its end.
fn commit_resize(parts: &ResizeLayerParts, spec: &ResizeSpec, state: &ResizeGesture, next: Rect) {
    let placed = parts.placed.get_untracked();
    let mut commits = vec![NodeBoxCommit {
        id: state.node.clone(),
        x: next.x,
        y: next.y,
        width: Some(next.width),
        height: Some(next.height),
    }];

    // A child keeps its flow position when the parent's left or top edge
    // moves: its committed box is the one it already draws at, and the
    // conversion to a relative position absorbs the parent's move. A resize
    // that leaves the corner alone needs no child write.
    if (next.x - state.start.x).abs() >= 1e-9 || (next.y - state.start.y).abs() >= 1e-9 {
        for child in placed
            .iter()
            .filter(|node| node.parent_id.as_deref() == Some(state.node.as_str()))
        {
            commits.push(NodeBoxCommit {
                id: child.id.clone(),
                x: child.x,
                y: child.y,
                width: None,
                height: None,
            });
        }
    }

    commit_boxes(
        parts.controller.as_ref(),
        parts.nodes,
        &commits,
        &placed,
        parts.node_origin,
    );
    refresh_nodes(parts.controller.as_ref(), parts.nodes, parts.selection);

    let node_list = parts.nodes.get_untracked();
    let params = ResizeParams::from_rect(next);

    if let Some(event) = resize_event(&node_list, &state.node, params) {
        fire_handler(spec.on_resize.as_ref(), &event);
        (parts.emit)(NshFlowViewEvent::NodeResize(event));
    }

    let Some(event) = resize_event(&node_list, &state.node, params) else {
        // The node left while an async guard was pending: nothing committed,
        // but the start still gets its end.
        finish_without_commit(parts, spec, state);
        return;
    };

    fire_handler(spec.on_end.as_ref(), &event);
    (parts.emit)(NshFlowViewEvent::NodeResizeEnd(event));
}

/// Registers a spec with the canvas for as long as the effect lives.
pub(crate) fn register(target: Signal<Vec<Rc<ResizeSpec>>>, spec: Rc<ResizeSpec>) {
    target.update(|registered| registered.push(Rc::clone(&spec)));

    // The registration belongs to the effect: a prop change or an unmount
    // takes it back, and a sibling's registration stays untouched.
    cleanup(move || {
        target.update(|registered| registered.retain(|entry| !Rc::ptr_eq(entry, &spec)));
    });
}
