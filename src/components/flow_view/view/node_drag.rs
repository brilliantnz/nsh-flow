//! The node drag start wiring.
//!
//! The press on a node frame is claimed here: the drag set and its gates are
//! taken, the auto-pan band starts, and the gesture is reported.

use std::collections::BTreeSet;
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::bridge::NodeDragEvent;
use crate::core::viewport::Point;

use super::super::drag::select_pressed_node;
use super::super::emit::deferred_scope;
use super::super::payload::{gate_open, node_draggable};
use super::super::placement::descendant_ids_many;
use super::super::selection::{node_snapshot, selected_payloads};
use super::super::{AutoPanStart, DragItem, DragState, NshFlowViewEvent, input_allowed};
use super::State;

/// The ids a drag starting from `items` carries: the set itself plus every
/// descendant below it in `placed`.
///
/// Computed once at drag start and shared by the drag state, the live
/// layers and the node islands for the whole gesture. Ids are assumed
/// unique, as elsewhere in the graph; duplicate ids resolve by descendant
/// membership.
fn carried_ids(
    items: &[DragItem],
    placed: &crate::components::flow_view::placement::PlacedNodes,
) -> Rc<BTreeSet<String>> {
    let mut carried: BTreeSet<String> = items.iter().map(|item| item.id.clone()).collect();

    carried.extend(descendant_ids_many(
        placed,
        items.iter().map(|item| item.id.as_str()),
    ));

    Rc::new(carried)
}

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
    let start_selection = state.core.selection;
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

        let drag_selectable = gate_open(
            drag_hidden,
            drag_select_override,
            start_selectable.get_untracked(),
        );
        let select_on_drag = start_select.get_untracked() && drag_selectable;
        let current = start_nodes.get_untracked();
        let current_placed = start_placed.get_untracked();
        let pressed_selected = start_selection.get_untracked().contains_node(&pressed);

        // The node layer must not change while the native pan is running:
        // the selection binding updates the border without rebuilding
        // views, and the node list waits for the gesture's end.
        start_dragging.replace(true);

        if !pressed_selected {
            select_pressed_node(
                start_controller.as_ref(),
                start_selection,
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
            .filter(|entry| {
                if only_pressed {
                    entry.payload.id == pressed
                } else {
                    selected.contains_node(&entry.payload.id)
                }
            })
            .filter(|entry| node_draggable(entry.payload, global))
            .map(|entry| DragItem {
                id: entry.payload.id.clone(),
                x: entry.rect.x,
                y: entry.rect.y,
            })
            .collect();

        let Some(node) = current
            .iter()
            .find(|node| node.id == pressed)
            .map(|node| node_snapshot(&selected, node))
        else {
            start_dragging.replace(false);
            return;
        };

        if items.is_empty() {
            start_dragging.replace(false);
            return;
        }

        let payload_nodes = selected_payloads(
            &current,
            |node| items.iter().any(|item| item.id == node.id),
            |node| selected.contains_node(&node.id),
        );

        // The drag set and everything below it follow the shared offset;
        // only the set itself is committed, because a child's absolute move
        // is derived from its moved parent. The carried set is computed
        // once here and shared with the drag state and the live layers.
        let carried = carried_ids(&items, &current_placed);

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
            carried: Rc::clone(&carried),
        }));
        debug_assert!(
            // The live layers must read this same allocation, not a recompute.
            Rc::ptr_eq(
                &start_state
                    .get_untracked()
                    .as_ref()
                    .expect("drag state was just set")
                    .carried,
                &carried
            ),
            "DragState and follow_drag must share one carried set",
        );

        // Presence is captured once for the whole drag: whole-event-type,
        // so a host hearing only a stop event still gets the per-frame
        // reports, and no frame pays the query again.
        let reports = super::gestures::Reports::of(start_cx);

        // The edges and labels around the dragged set follow the same
        // commits the node frames move by, before the gesture commits.
        super::gestures::follow_drag(&follow, carried, reports);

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::NodeRender;

    fn node(id: &str, parent: Option<&str>) -> NodeRender {
        let mut node = NodeRender::new(id, 0.0, 0.0, id);
        node.parent_id = parent.map(str::to_owned);
        node
    }

    fn item(id: &str) -> DragItem {
        DragItem {
            id: id.to_owned(),
            x: 0.0,
            y: 0.0,
        }
    }

    fn id_set(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    /// A root and mid holding a leaf, an unrelated root holding its own
    /// child, and an orphan naming a missing parent.
    fn subflow_fixture() -> Vec<NodeRender> {
        vec![
            node("root", None),
            node("mid", Some("root")),
            node("leaf", Some("mid")),
            node("solo", None),
            node("solo-child", Some("solo")),
            node("orphan", Some("ghost")),
        ]
    }

    fn placed_of(nodes: Vec<NodeRender>) -> crate::components::flow_view::placement::PlacedNodes {
        crate::components::flow_view::placement::place_nodes(
            Rc::new(nodes),
            crate::core::viewport::Point::default(),
        )
    }

    #[test]
    fn a_dragged_parent_carries_its_child_and_grandchild_only() {
        let carried = carried_ids(&[item("root")], &placed_of(subflow_fixture()));

        assert_eq!(
            *carried,
            id_set(&["root", "mid", "leaf"]),
            "the dragged parent, its child and its grandchild follow; strangers do not"
        );
    }

    #[test]
    fn a_dragged_child_carries_its_descendants_but_not_its_parent() {
        let carried = carried_ids(&[item("mid")], &placed_of(subflow_fixture()));

        assert_eq!(
            *carried,
            id_set(&["mid", "leaf"]),
            "descendants follow the dragged node; its ancestors stay"
        );
    }

    #[test]
    fn a_parent_cycle_still_terminates() {
        let nodes = vec![node("a", Some("b")), node("b", Some("a"))];

        let carried = carried_ids(&[item("a")], &placed_of(nodes));

        assert_eq!(
            *carried,
            id_set(&["a", "b"]),
            "both nodes in the cycle are carried, and the walk ends"
        );
    }
}
