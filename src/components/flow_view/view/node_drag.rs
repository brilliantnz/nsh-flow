//! The node drag start wiring.
//!
//! The press on a node frame is claimed here: the drag set and its gates are
//! taken, the auto-pan band starts, and the gesture is reported.

use std::collections::BTreeSet;
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::bridge::{NodeDragEvent, NodeRender};
use crate::core::viewport::Point;

use super::super::drag::select_pressed_node;
use super::super::emit::deferred_scope;
use super::super::payload::node_draggable;
use super::super::placement::descendant_ids_many;
use super::super::{AutoPanStart, DragItem, DragState, NshFlowViewEvent, input_allowed};
use super::State;

/// The node drag start: claims the drag set and reports the gesture.
///
/// At most one drag runs: a second pointer must not take the state and the
/// end of the first. The node layer must not change while the native pan is
/// running: the selection binding updates the border without rebuilding
/// views, and the node list waits for the gesture's end.
#[expect(clippy::too_many_lines, reason = "one closure per drag start path")]
pub(super) fn node_drag_start(
    state: &State,
    pressed: String,
    drag_select_override: Option<bool>,
    drag_hidden: bool,
) -> impl Fn(&PanEvent) + 'static {
    let start_nodes = state.core.nodes;
    let start_placed = state.core.placed;
    let start_state = state.gestures.drag_state;
    let start_selection = state.core.selected_ids;
    let start_dragging = state.gestures.dragging;
    let start_gates = state.gestures.gates;
    let start_controller = state.core.controller.clone();
    let start_select = state.core.props.select_nodes_on_drag;
    let start_selectable = state.core.elements_selectable;
    let start_cx = state.core.cx;
    let start_auto = Rc::clone(&state.gestures.start_auto_pan);
    let start_auto_origin = state.gestures.page_origin;
    let start_auto_pans = state.core.auto_pan_on_node_drag;
    let move_draggable = state.core.props.nodes_draggable;
    let drag_x = state.gestures.drag_x;
    let drag_y = state.gestures.drag_y;
    let interactive = state.core.interactive;
    let interactive_prop = state.core.interactive_prop;
    let live_gestures = state.core.live_gestures.get_untracked();
    let follow = state.clone();

    move |event: &PanEvent| {
        // At most one drag runs: a second pointer must not take the state
        // and the end of the first.
        if start_state.get_untracked().is_some() {
            return;
        }

        if !input_allowed(interactive, interactive_prop) {
            // The platform still tracks the gesture's values: hold this
            // node still and leave the next drag a clean base.
            if let Some(gate) = start_gates.with(|map| map.get(&pressed).copied()) {
                gate.set(0.0);
            }
            drag_x.set(0.0);
            drag_y.set(0.0);
            return;
        }

        let drag_selectable =
            !drag_hidden && drag_select_override.unwrap_or(start_selectable.get_untracked());
        let select_on_drag = start_select.get_untracked() && drag_selectable;
        let current = start_nodes.get_untracked();
        let current_placed = start_placed.get_untracked();
        let pressed_selected = start_selection.get_untracked().contains(&pressed);

        // The node layer must not change while the native pan is running:
        // the selection binding updates the border without rebuilding
        // views, and the node list waits for the gesture's end.
        start_dragging.replace(true);

        if !pressed_selected {
            select_pressed_node(
                start_controller.as_ref(),
                start_selection,
                &current,
                &pressed,
                select_on_drag,
            );
        }

        let selected = start_selection.get_untracked();
        // Reference semantics: a press on an unselected node drags only that
        // node, even when the press selects it; a press on a selected node
        // drags the whole selection.
        let only_pressed = !pressed_selected;
        let global = move_draggable.get_untracked();
        // The drag set is placed geometry: a commit writes absolute boxes
        // and converts back to each node's parent.
        let items: Vec<DragItem> = current_placed
            .iter()
            .filter(|node| {
                if only_pressed {
                    node.id == pressed
                } else {
                    selected.contains(&node.id)
                }
            })
            .filter(|node| node_draggable(node, global))
            .map(|node| DragItem {
                id: node.id.clone(),
                x: node.x,
                y: node.y,
            })
            .collect();

        let Some(node) = current.iter().find(|node| node.id == pressed).cloned() else {
            start_dragging.replace(false);
            return;
        };

        if items.is_empty() {
            start_dragging.replace(false);
            return;
        }

        let payload_nodes: Vec<NodeRender> = items
            .iter()
            .filter_map(|item| {
                current
                    .iter()
                    .find(|node| node.id == item.id)
                    .cloned()
                    .map(|node| NodeRender {
                        selected: selected.contains(&node.id),
                        ..node
                    })
            })
            .collect();

        // The drag set and everything below it follow the shared offset;
        // only the set itself is committed, because a child's absolute move
        // is derived from its moved parent.
        let mut carried: BTreeSet<String> = items.iter().map(|item| item.id.clone()).collect();

        carried.extend(descendant_ids_many(
            items.iter().map(|item| item.id.as_str()),
            &current_placed,
        ));

        start_gates.with(|gates| {
            for (id, gate) in gates {
                gate.set(if carried.contains(id) { 1.0 } else { 0.0 });
            }
        });

        drag_x.set(0.0);
        drag_y.set(0.0);
        start_state.set(Some(DragState {
            pressed: pressed.clone(),
            items,
        }));

        // The edges and labels around the dragged set follow the same offset
        // the node frames move by, before the gesture commits.
        if live_gestures {
            super::gestures::follow_drag(&follow, Rc::new(carried));
        }

        // The band is measured from the canvas edge, so the press point
        // loses the canvas's page origin.
        start_auto(AutoPanStart {
            value_x: drag_x,
            value_y: drag_y,
            origin: Point {
                x: f64::from(event.origin.x.0) - start_auto_origin.with(|origin| origin.x),
                y: f64::from(event.origin.y.0) - start_auto_origin.with(|origin| origin.y),
            },
            pan: start_auto_pans.get_untracked(),
            connection: None,
        });

        if payload_nodes.len() > 1 {
            let event = crate::bridge::SelectionDragEvent {
                nodes: payload_nodes.clone(),
            };
            deferred_scope(start_cx, NshFlowViewEvent::SelectionDragStart(event));
        }

        start_cx.emit(NshFlowViewEvent::NodeDragStart(NodeDragEvent {
            node,
            nodes: payload_nodes,
        }));
    }
}
