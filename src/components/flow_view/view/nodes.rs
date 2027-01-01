//! The node layer of the flow view.
//!
//! This module draws the mounted nodes: the changeset callbacks, the
//! culled and depth-sorted node views with their press, focus and drag
//! wiring. A drag starts on the node frame here; the gesture resolves in
//! [`super::gestures`]. Dots, halos and resize controls live in
//! [`super::overlays`].

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use nsh_base::theme;
use nsh_core::prelude::*;

use crate::bridge::{NodePointerEvent, NodeRender};
use crate::components::connect::pan_activation;
use crate::components::geom::px;
use crate::core::viewport::Point;
use crate::{EdgeChangeset, NodeChangeset};

use super::super::changes::{edge_changes_between, node_changes_between};
use super::super::emit::{deferred, deferred_seq};
use super::super::focus::{clear_pointer_focus, follow_focus, pointer_focused};
use super::super::input::multi_modifier;
use super::super::payload::{accessible_label, accessible_role, gate_open, node_draggable};
use super::super::placement::{BuiltInKind, ancestor_closure, fold_live_boxes};
use super::super::selection::{Selection, apply_selection, toggle_id};
use super::super::{NODE_BORDER_WIDTH, NODE_CHROME_PADDING};
use super::super::{NshFlowViewEvent, input_allowed};
use super::State;
use super::node_drag::node_drag_start;

/// Reports committed node and edge changes as the reference's changesets.
///
/// This runs as its own effect rather than inside the node layer: an edge
/// selection must not rebuild the node views, whose pressed view owns the
/// native pan of a running drag.
pub(super) fn register_changes(state: &State) {
    let nodes = state.core.nodes;
    let edges = state.core.edges;
    let selection = state.core.selection;
    // The payload lists stay geometry state: selection lives in its own
    // signal and the changeset diffs read it through these half memos, so a
    // node selection write does not rerun the edge diff and the reverse.
    let node_selection = computed(move || selection.get().nodes);
    let edge_selection = computed(move || selection.get().edges);

    // Nodes and edges diff in separate effects: a node commit must not clone
    // and compare the edge list, and the borrowed read avoids cloning the
    // current list twice per run.
    let previous_nodes = stored(Rc::new(Vec::<NodeRender>::new()));
    let previous_node_selection = stored(BTreeSet::new());
    let nodes_ready = stored(false);
    let node_emit = Rc::clone(&state.core.emit);
    effect(move || {
        let current_selection = node_selection.get();
        let changes = nodes.with(|current| {
            let had_previous = nodes_ready.replace(true);
            let previous = previous_nodes.replace(Rc::clone(current));
            let previous_selection = previous_node_selection.replace(current_selection.clone());

            if had_previous {
                node_changes_between(&previous, current, &previous_selection, &current_selection)
            } else {
                NodeChangeset::new()
            }
        });

        if !changes.is_empty() {
            deferred(&node_emit, NshFlowViewEvent::NodesChange(changes));
        }
    });

    let previous_edges = stored(Rc::new(Vec::<crate::bridge::EdgeRender>::new()));
    let previous_edge_selection = stored(BTreeSet::new());
    let edges_ready = stored(false);
    let edge_emit = Rc::clone(&state.core.emit);
    effect(move || {
        let current_selection = edge_selection.get();
        let changes = edges.with(|current| {
            let had_previous = edges_ready.replace(true);
            let previous = previous_edges.replace(Rc::clone(current));
            let previous_selection = previous_edge_selection.replace(current_selection.clone());

            if had_previous {
                edge_changes_between(&previous, current, &previous_selection, &current_selection)
            } else {
                EdgeChangeset::new()
            }
        });

        if !changes.is_empty() {
            deferred(&edge_emit, NshFlowViewEvent::EdgesChange(changes));
        }
    });
}

/// The ids the running drag carries, if a drag runs at all.
///
/// The carried set is computed once when the drag starts and stored in the
/// drag state; the live layers hold that same set, so one untracked read
/// per island run answers for every node instead of an ancestor walk per
/// node. A tracked read here would subscribe the island to drag state and
/// rerun it at drag start.
fn drag_carry_ids(state: &State) -> Option<Rc<BTreeSet<String>>> {
    if let Some(live) = state.gestures.live_drag.get_untracked() {
        return Some(live.ids);
    }

    state
        .gestures
        .drag_state
        .get_untracked()
        .map(|drag| drag.carried)
}

/// The visible set for one island run, monotonic while a drag runs.
///
/// While a drag is active the set only grows: every rect-visible id and
/// every carried id accumulates, so a node the auto-pan revealed stays
/// mounted even after the live rect moves past it, and the dragged nodes
/// stay mounted wherever their committed rects sit. With no drag the
/// accumulation clears and the rect alone decides. The cell is a plain
/// `RefCell`, not a signal, so accumulating never subscribes the islands
/// to a new signal (a rebuild at drag start could orphan the pressed
/// view); both islands union into it idempotently, and deletions mid-drag
/// are safe because the builder filters it against the current placed
/// nodes.
fn accumulate_drag_visible(
    cell: &Rc<RefCell<BTreeSet<String>>>,
    rect_visible: &BTreeSet<String>,
    carry: Option<&BTreeSet<String>>,
) -> BTreeSet<String> {
    if let Some(carry) = carry {
        let mut accumulated = cell.borrow_mut();

        accumulated.extend(rect_visible.iter().cloned());
        accumulated.extend(carry.iter().cloned());

        (*accumulated).clone()
    } else {
        cell.borrow_mut().clear();

        rect_visible.clone()
    }
}

/// Which nodes one island paints.
///
/// A sub-flow container paints below the edges that reach into it, while the
/// nodes it holds paint above the whole graph. The view builds the two islands
/// around those edge layers, so a mixed connection never crosses over a
/// regular node and the container never hides a child's edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NodeLayer {
    /// Nodes that are the parent of another node.
    Containers,

    /// Every other node: the regular ones and the children inside a container.
    /// A container that is itself a child (a nested sub-flow) stays in the
    /// container band; only its own children paint above it.
    Others,
}

/// The node island: the mounted node views in flow coordinates.
///
/// Only a mounted node has a focus stop, so only it keeps a focus handle:
/// a culled or deleted node must not leave a stale one behind, and arrow
/// navigation must not target a stop that is not there. The layer keeps that
/// contract across both islands by retaining against every mounted node, not
/// only the ones this island draws.
#[expect(clippy::too_many_lines, reason = "one builder per node layer")]
pub(super) fn node_island(state: &State, layer: NodeLayer) -> AnyElement {
    let render_node = state.core.props.render_node;
    let nodes_draggable = state.core.props.nodes_draggable;
    let selection = state.core.selection;
    let selectable = state.core.elements_selectable;
    let press_selection = state.core.selection;
    let press_controller = state.core.controller.clone();
    let keyboard_node_refs = Rc::clone(&state.gestures.node_refs);
    let nodes = state.core.nodes;
    let placed = state.core.placed;
    let node_visibility = state.node_visibility;
    let paint_z_live = state.node_paint_z;
    let gates = state.gestures.gates;
    let drag_offsets = state.gestures.drag_offsets;
    let viewport = state.viewport.viewport;
    let size = state.core.size;
    let limits = state.core.limits;
    let aria = state.core.aria;
    let nodes_focusable = state.core.nodes_focusable;
    let disable_keyboard_a11y = state.core.disable_keyboard_a11y;
    let auto_pan_on_node_focus = state.core.auto_pan_on_node_focus;
    let multi_selection_key_code = state.core.multi_selection_key_code;
    let pointer_focus = state.gestures.pointer_focus;
    let focused_node = state.gestures.focused_node;
    let focused_edge = state.gestures.focused_edge;
    let focus_visible = state.gestures.focus_visible;
    let nodes_connectable = state.core.props.nodes_connectable;
    let interactive = state.core.interactive;
    let interactive_prop = state.core.interactive_prop;
    let owned = state.clone();

    dynamic(move || {
        let renderer = render_node.get();
        let type_registry = owned.core.node_types.get();
        let _connectable_global = nodes_connectable.get();
        let global_draggable = nodes_draggable.get();
        let current = nodes.get();

        let mut items: Vec<AnyElement> = Vec::new();

        // Selected edges show one invisible hit view at each end; dragging
        // one reconnects that end while the other stays fixed. The dots
        // themselves live in the overlay layer. Only the upper island owns
        // them, so they are not built twice.
        if layer == NodeLayer::Others {
            items.push(super::overlays::reconnect_dots(&owned));
        }

        let current_ids: BTreeSet<String> = current.iter().map(|node| node.id.clone()).collect();
        gates.with(|map| map.retain(|id, _| current_ids.contains(id)));
        drag_offsets.with(|map| map.retain(|id, _| current_ids.contains(id)));

        let current_placed = placed.get();

        // The shared node derivation: the rect-visible set, its ancestor
        // frontier and the two unsorted bands, computed once for both
        // islands per placed or rectangle change. Its key holds no edge
        // list and no drag state, so this tracked read reruns the island
        // on the placed and rectangle writes it always reran on — and a
        // drag start still cannot rerun it: the carried set below stays
        // an untracked read, as before.
        let derived = node_visibility.get();

        // During a drag the carried nodes stay mounted regardless of their
        // committed rects, and every node the derivation's rectangle
        // reveals joins a monotonic accumulation (see
        // `accumulate_drag_visible`), so an auto-pan never unmounts a node
        // it just revealed — or the dragged node itself — mid-gesture.
        // Both reads are untracked, like the selection read below: a
        // tracked read would rerun this island at drag start and orphan
        // the claimed pan.
        let carry = drag_carry_ids(&owned);

        // A rebuild landing mid-drag seeds each frame's offset pair from
        // the live fold, so a rebuilt node continues at its current
        // delta instead of restarting at zero for a frame. Untracked,
        // like the carry read above: subscribing here would rerun the
        // island per follow frame.
        let initial_fold = owned
            .gestures
            .live_drag
            .get_untracked()
            .map(|live| fold_live_boxes(&current_placed, &live.ids, &live.commits));

        let accumulated = accumulate_drag_visible(
            &owned.gestures.drag_visible,
            &derived.rect_visible_ids,
            carry.as_deref(),
        );

        // Parents build before children; the stacking value that lifts
        // selected nodes (and their children) is bound per node from
        // `node_paint_z`, so selection elevation updates without rebuilding
        // this island. An ancestor may be in the set only to keep the depth
        // order; a hidden one still draws nothing, as the reference's hidden
        // node renders nothing.
        let visible_nodes: Vec<super::super::placement::PlacedNode<'_>> = if carry.is_none() {
            // No drag: the accumulation is the rectangle set itself (the
            // call above also cleared the drag cell, as it always has), so
            // the derivation's frontier-closed band is this island's list
            // outright. The focus handles retain against the union of both
            // bands, as both islands together have always retained them.
            keyboard_node_refs
                .borrow_mut()
                .retain(|id, _| derived.mounted_ids.contains(id.as_str()));

            let band = match layer {
                NodeLayer::Containers => derived.containers.as_slice(),
                NodeLayer::Others => derived.others.as_slice(),
            };

            band.iter().map(|&index| current_placed.at(index)).collect()
        } else {
            // A drag is running: the accumulated set outgrows the
            // rectangle (carried and previously revealed nodes), so its
            // frontier closure runs here over the accumulated ids and the
            // band filter reads the placed container set directly.
            let closed = ancestor_closure(&current_placed, &accumulated);

            let mut carried_nodes: Vec<super::super::placement::PlacedNode<'_>> = current_placed
                .iter()
                .filter(|entry| closed.contains(&entry.payload.id) && !entry.payload.hidden)
                .collect();

            // Both islands run this builder, so the focus handles are
            // retained against every mounted node before this island
            // filters its layer.
            let mounted_ids: BTreeSet<&str> = carried_nodes
                .iter()
                .map(|entry| entry.payload.id.as_str())
                .collect();
            keyboard_node_refs
                .borrow_mut()
                .retain(|id, _| mounted_ids.contains(id.as_str()));

            // A container is a node some mounted node names as its parent;
            // the placed snapshot's container set answers it directly.
            carried_nodes.retain(|entry| {
                let container = current_placed.is_container(entry.payload.id.as_str());
                match layer {
                    NodeLayer::Containers => container,
                    NodeLayer::Others => !container,
                }
            });

            carried_nodes
        };

        // Paint order is the native stacking value, never the sibling
        // order: the bands stay in graph order so Tab follows the
        // logical tree regardless of selection elevation or z-index. Each
        // node's stacking value binds to the tracked paint-z memo, so a
        // selection lift updates the z binding without rebuilding the
        // island (the selection no longer writes the geometry payload).
        // The press handler resolves the same hit tables as the pane: one
        // state clone per island build, refcounted into each node's press
        // closure instead of cloned per node.
        let press_hit_state = Rc::new(owned.clone());

        for entry in visible_nodes {
            let node = entry.payload;
            let bounds = entry.rect;
            let node_index = entry.index;
            let node_id = node.id.clone();
            let edge_source_id = node.id.clone();
            let canonical_source =
                current_placed.last_index_of(node.id.as_str()) == Some(entry.index);
            let handle_node = node.id.clone();
            let ref_node_id = node.id.clone();
            let blur_node_id = node.id.clone();
            let press_ref_id = node.id.clone();
            let node_ref = element_ref();
            let key_refs = Rc::clone(&keyboard_node_refs);
            key_refs.borrow_mut().insert(ref_node_id.clone(), node_ref);
            // Untracked reads only: a tracked `selection.get()` here would
            // re-run this island when a drag start selects the node,
            // recreating the views the native pan claimed and orphaning the
            // gesture. The border and the a11y state track `selection`
            // themselves.
            let label =
                accessible_label(node.aria_label.as_deref(), aria.get().node_label(&node_id));
            let draggable = node_draggable(node, global_draggable);
            let ref_label = label.clone();
            // Copy the gate flags: the closures below outlive this
            // iteration, so they cannot borrow `node`, and cloning the
            // whole payload just to read two flags is the waste being
            // removed.
            let node_hidden = node.hidden;
            let node_selectable_gate = node.selectable;
            let node_focusable_gate = node.focusable;

            // This run's gate; a committed drag makes the region run again
            // with every gate at zero.
            // A rebuild can land mid-drag (an app change to another layer);
            // the node must keep following the gesture it is already in
            // instead of starting at zero.
            let follows = carry
                .as_ref()
                .is_some_and(|carried| carried.contains(&node_id));
            let gate = animated_value(if follows { 1.0 } else { 0.0 });
            gates.with(|map| {
                map.insert(node_id.clone(), gate);
            });

            // This node's own live offset pair: seeded from the fold
            // when a drag is already running, then written by the
            // follow loop per frame with the node's own commit delta
            // (its ancestor's, for a descendant). Through the gate, a
            // node the gesture does not carry never moves.
            let initial = initial_fold
                .as_ref()
                .and_then(|folded| folded.delta_of(&node_id))
                .unwrap_or_default();
            let node_offset_x = animated_value(px(initial.x));
            let node_offset_y = animated_value(px(initial.y));
            drag_offsets.with(|map| {
                map.insert(node_id.clone(), (node_offset_x, node_offset_y));
            });
            let offset_x = node_offset_x.mul(&gate);
            let offset_y = node_offset_y.mul(&gate);
            let event_node = Rc::new(NodeRender {
                x: bounds.x,
                y: bounds.y,
                width: Some(bounds.width),
                height: Some(bounds.height),
                // Selection lives in its own signal now; the payload list
                // carries geometry, so snapshot the live flag here.
                selected: selection.get_untracked().nodes.contains(node.id.as_str()),
                ..node.clone()
            });
            let hover_emit = Rc::clone(&owned.core.emit);
            let hover_node = Rc::clone(&event_node);
            let press_emit = Rc::clone(&owned.core.emit);
            let node_armed_hub = owned.gestures.hub.clone();

            // A registered node kind wins over the single renderer; an
            // unknown kind falls through to it, then to the built-in box.
            let node_renderer = node
                .kind
                .as_deref()
                .and_then(|kind| type_registry.iter().rev().find(|entry| entry.kind == kind))
                .map(|entry| entry.renderer.clone())
                .or_else(|| renderer.clone());

            // The built-in kind drives the frame's chrome (group tokens,
            // halo suppression) whether or not a renderer draws the
            // content; the renderer only replaces the content and the
            // fallback handles.
            let built_in = BuiltInKind::of(node.kind.as_deref());

            let content = match node_renderer.as_ref() {
                Some(renderer) => {
                    // A custom renderer receives the live selected flag: the
                    // per-node memo only notifies when this node's own
                    // selected state flips, so a selection change reruns the
                    // changed nodes' content without rebuilding the island or
                    // any geometry/routing work.
                    let renderer = renderer.clone();
                    let render_node_id = node.id.clone();
                    let selected_source = selection;
                    let selected_node_id = node.id.clone();
                    let live_node = Rc::clone(&event_node);
                    let selected = computed(move || {
                        selected_source
                            .get()
                            .nodes
                            .contains(selected_node_id.as_str())
                    });

                    dynamic(move || {
                        let mut snapshot = (*live_node).clone();
                        snapshot.selected = selected.get();

                        renderer
                            .render(render_node_id.clone(), snapshot)
                            .into_element()
                    })
                }
                None => text(node.label.clone())
                    .text_size(move || {
                        nsh_core::element::px(px(crate::components::tokens::number(
                            crate::components::tokens::CHROME_TEXT_SIZE,
                            12.0,
                        )))
                    })
                    .text_color(move || {
                        crate::components::tokens::color(
                            crate::components::tokens::NODE_FOREGROUND,
                            || theme().card_foreground,
                        )
                    })
                    .into_element(),
            };

            // The box, not its content, is what a drag presses: a native
            // text child would win hit testing on the desktop and keep the
            // pan from starting on the node.
            let mut inner = view().absolute().inset_0().p(nsh_core::element::px(px(
                crate::components::tokens::number(
                    crate::components::tokens::CHROME_PADDING,
                    NODE_CHROME_PADDING,
                ),
            )));

            if node_renderer.is_none() && built_in != BuiltInKind::Group {
                inner = inner.items_center().justify_center();
            }

            let border_selected = node_id.clone();
            let hover_selected = node_id.clone();
            let press = node_id.clone();
            let press_hit_state = Rc::clone(&press_hit_state);
            // Only a container can have an edge painting above it: the
            // above-edges band sits under the regular node band.
            let press_container = current_placed.is_container(node.id.as_str());
            let press_entry_selection = press_selection;
            let press_entry_controller = press_controller.clone();
            let halo_selected = node_id.clone();
            let halo_group = built_in == BuiltInKind::Group;
            let accessibility_selected = node_id;
            let node_role = node.aria_role.clone();
            let focus_apply = Rc::clone(&owned.wiring.apply_animated);
            let box_view = view()
                .absolute()
                .inset_0()
                .rounded(move || {
                    nsh_core::element::px(px(crate::components::tokens::number(
                        crate::components::tokens::CHROME_RADIUS,
                        f64::from(theme().radius.0),
                    )))
                })
                .border(nsh_core::element::px(px(NODE_BORDER_WIDTH)))
                .border_color(move || {
                    // A selected group keeps a visible selection: its group
                    // border is transparent by default.
                    if built_in == BuiltInKind::Group
                        && selection.get().nodes.contains(&border_selected)
                    {
                        crate::components::tokens::color(
                            crate::components::tokens::NODE_BORDER_SELECTED,
                            || theme().primary,
                        )
                    } else if built_in == BuiltInKind::Group {
                        crate::components::tokens::color(
                            crate::components::tokens::NODE_GROUP_BORDER,
                            || AdaptiveColor::TRANSPARENT,
                        )
                    } else if selection.get().nodes.contains(&border_selected) {
                        crate::components::tokens::color(
                            crate::components::tokens::NODE_BORDER_SELECTED,
                            || theme().primary,
                        )
                    } else {
                        crate::components::tokens::color(
                            crate::components::tokens::NODE_BORDER,
                            || theme().border,
                        )
                    }
                })
                // The hover border reads its own token first, then the idle
                // border's resolution, so an unset hover token changes
                // nothing; a selected node keeps its selected border.
                .hover(|style| {
                    style.border_color(move || {
                        if built_in == BuiltInKind::Group
                            && selection.get().nodes.contains(&hover_selected)
                        {
                            crate::components::tokens::color(
                                crate::components::tokens::NODE_BORDER_SELECTED,
                                || theme().primary,
                            )
                        } else if built_in == BuiltInKind::Group {
                            crate::components::tokens::chain_color(
                                &[
                                    crate::components::tokens::NODE_BORDER_HOVER,
                                    crate::components::tokens::NODE_GROUP_BORDER,
                                ],
                                || AdaptiveColor::TRANSPARENT,
                            )
                        } else if selection.get().nodes.contains(&hover_selected) {
                            crate::components::tokens::color(
                                crate::components::tokens::NODE_BORDER_SELECTED,
                                || theme().primary,
                            )
                        } else {
                            crate::components::tokens::chain_color(
                                &[
                                    crate::components::tokens::NODE_BORDER_HOVER,
                                    crate::components::tokens::NODE_BORDER,
                                ],
                                || theme().border,
                            )
                        }
                    })
                })
                .bg(move || {
                    if built_in == BuiltInKind::Group {
                        crate::components::tokens::color(
                            crate::components::tokens::NODE_GROUP_BACKGROUND,
                            || AdaptiveColor::TRANSPARENT,
                        )
                    } else {
                        crate::components::tokens::color(
                            crate::components::tokens::NODE_BACKGROUND,
                            || theme().card,
                        )
                    }
                })
                .shadow_sm()
                .role(accessible_role(
                    node_role.as_deref(),
                    AccessibilityRole::Group,
                ))
                .label(label)
                .accessibility_state(move || AccessibilityState {
                    selected: selection.get().nodes.contains(&accessibility_selected),
                    ..AccessibilityState::default()
                })
                // A focus stop with a visible ring: a press and the keyboard
                // reach the same node. Arrow keys move the focus, Space
                // toggles the node.
                .focusable(move || {
                    !disable_keyboard_a11y.get_untracked()
                        && gate_open(
                            node_hidden,
                            node_focusable_gate,
                            nodes_focusable.get_untracked(),
                        )
                })
                .element_ref(&node_ref)
                // Focus draws its ring as the node's own overlay
                // (`node_focus_ring`) rather than an outline here: the
                // platform's focus outline is clamped inside nodes near the
                // flow origin or beyond the view's raw size. The ring shows
                // for keyboard/assistive focus only (`focus_visible`), as
                // CSS `:focus-visible` does; a pointer press still focuses
                // the node so keys and pointer agree.
                .on_focus(move |_focused: &()| {
                    let from_pointer = pointer_focused(pointer_focus, &ref_node_id);
                    if disable_keyboard_a11y.get_untracked() {
                        return;
                    }

                    focus_visible.set(!from_pointer);
                    focused_node.set(Some(ref_node_id.clone()));
                    focused_edge.set(None);

                    // A pointer press focuses so the keyboard and the
                    // pointer agree; it reports through the selection
                    // change, so it neither announces the focus nor moves
                    // the viewport.
                    if from_pointer {
                        return;
                    }

                    let spoken = ref_label.clone();
                    announce_for_accessibility(spoken);

                    if !auto_pan_on_node_focus.get_untracked() {
                        return;
                    }

                    follow_focus(bounds, viewport, size, limits, &focus_apply);
                })
                // Clearing on blur keeps the ring from outliving the focus
                // when Tab or a press moves it out of the canvas.
                .on_blur(move |_blurred: &()| {
                    // Drop a pointer-focus record a press on an already
                    // focused node left behind, without taking the record a
                    // press on the incoming node recorded for its focus.
                    clear_pointer_focus(pointer_focus, &blur_node_id);

                    if focused_node.get_untracked().as_deref() == Some(blur_node_id.as_str()) {
                        focus_visible.set(false);
                        focused_node.set(None);
                    }
                })
                .bind_translate_x(&offset_x)
                .bind_translate_y(&offset_y)
                // A press that never pans is a selection press: replace, or
                // toggle with a multi modifier.
                .on_press(move |event: &PressEvent| {
                    if !input_allowed(interactive, interactive_prop) {
                        return;
                    }

                    let armed = node_armed_hub
                        .state()
                        .get_untracked()
                        .is_some_and(|active| active.click);

                    // Press positions are view-local with transforms
                    // undone, so both the armed-connection check and the
                    // stacking deferral convert them by adding the node's
                    // placed origin.
                    let stacked_flow = Point {
                        x: bounds.x + f64::from(event.position.x.0),
                        y: bounds.y + f64::from(event.position.y.0),
                    };

                    // An edge painting above this node owns the press: the
                    // pane's joint resolution reports it, so this view must
                    // not also select (or report a node click).
                    if !armed
                        && press_container
                        && super::input::press_owns_edge(
                            &press_hit_state,
                            stacked_flow,
                            selectable.get_untracked(),
                        )
                    {
                        return;
                    }

                    let mut pressed_node = (*event_node).clone();
                    pressed_node.selected = press_entry_selection
                        .get_untracked()
                        .nodes
                        .contains(&event_node.id);
                    let mut events = vec![NshFlowViewEvent::NodeClick(NodePointerEvent {
                        node: pressed_node.clone(),
                    })];

                    if event.clicks == 2 {
                        events.push(NshFlowViewEvent::NodeDoubleClick(NodePointerEvent {
                            node: pressed_node,
                        }));
                    }

                    deferred_seq(&press_emit, events);

                    // An armed click connection resolves on the next press,
                    // even when it lands on a node.
                    if armed {
                        node_armed_hub.press_outside(stacked_flow);
                        return;
                    }

                    pointer_focus.replace(Some(press_ref_id.clone()));
                    node_ref.focus();
                    if event.clicks > 0 {
                        // A pointer press focuses without a ring, like CSS
                        // `:focus-visible`: even pressing an already
                        // keyboard-focused node drops the ring.
                        focus_visible.set(false);
                    }

                    if !gate_open(
                        node_hidden,
                        node_selectable_gate,
                        selectable.get_untracked(),
                    ) {
                        return;
                    }

                    // Activation (a keyboard, a screen reader) toggles the
                    // node like a multi press. A pointer press always reports
                    // at least one click; zero means no pointer.
                    if event.clicks == 0 {
                        if disable_keyboard_a11y.get_untracked() {
                            return;
                        }
                        let selected = press_entry_selection.get_untracked();
                        let next = Selection {
                            nodes: toggle_id(selected.nodes.clone(), press.clone()),
                            edges: selected.edges,
                        };

                        apply_selection(
                            press_entry_controller.as_ref(),
                            press_entry_selection,
                            &next,
                        );
                        return;
                    }

                    let multi = multi_modifier(
                        event.modifiers,
                        multi_selection_key_code.get_untracked().as_ref(),
                    );
                    let selected = press_entry_selection.get_untracked();
                    let is_selected = selected.contains_node(&press);

                    let next_nodes = if is_selected {
                        if !multi {
                            return;
                        }

                        let mut set = selected.nodes.clone();
                        set.remove(&press);
                        set
                    } else if multi {
                        let mut set = selected.nodes.clone();
                        set.insert(press.clone());
                        set
                    } else {
                        BTreeSet::from([press.clone()])
                    };

                    let next_edges = if multi {
                        selected.edges
                    } else {
                        BTreeSet::new()
                    };

                    apply_selection(
                        press_entry_controller.as_ref(),
                        press_entry_selection,
                        &Selection {
                            nodes: next_nodes,
                            edges: next_edges,
                        },
                    );
                });

            // Position by layout (`left`/`top`), not a transform: selectors,
            // accessibility bounds and pointer hit testing all read layout,
            // and a transform-only box would report itself at the layer's
            // origin on the desktop.
            let mut frame = view()
                .absolute()
                .left(nsh_core::element::px(px(bounds.x)))
                .top(nsh_core::element::px(px(bounds.y)))
                .w(nsh_core::element::px(px(bounds.width)))
                .h(nsh_core::element::px(px(bounds.height)))
                // Nodes never take the pane's grab/grabbing: Pointer only
                // while interactive and draggable or selectable, else the
                // default arrow. The flags are copied above so this closure
                // never borrows `node`.
                .cursor(move || {
                    if node_hidden || !interactive.get() || !interactive_prop.get() {
                        Cursor::Default
                    } else if draggable
                        || gate_open(node_hidden, node_selectable_gate, selectable.get())
                    {
                        Cursor::Pointer
                    } else {
                        Cursor::Default
                    }
                })
                // zIndex stacks the native/DOM siblings for paint and
                // hit testing while the logical tree (and so Tab) keeps
                // graph order; selecting a node no longer moves its stop.
                .z_index(move || paint_z_live.get().node_z_at(node_index))
                .key(node.id.clone());

            let drag_select_override = node.selectable;
            let drag_hidden = node.hidden;

            if draggable {
                let pressed = node.id.clone();
                let drag_x = owned.gestures.drag_x;
                let drag_y = owned.gestures.drag_y;

                frame = frame
                    .pan_values(Some(&drag_x), Some(&drag_y))
                    // Tracked: a lock rebuilds the node frame, and an
                    // untracked gate would freeze it disabled after unlock.
                    .pan_enabled(move || interactive.get() && interactive_prop.get())
                    .pan_activation(pan_activation(
                        owned.core.node_drag_threshold.get_untracked(),
                    ))
                    .on_pan_start(node_drag_start(
                        &owned,
                        pressed.clone(),
                        drag_select_override,
                        drag_hidden,
                    ))
                    .on_pan_end(super::gestures::node_drag_end(&owned, pressed));
            }

            frame = frame
                .on_mouse_enter(node_hover(
                    Rc::clone(&hover_emit),
                    Rc::clone(&hover_node),
                    selection,
                    NshFlowViewEvent::NodeMouseEnter,
                ))
                .on_mouse_leave(node_hover(
                    Rc::clone(&hover_emit),
                    Rc::clone(&hover_node),
                    selection,
                    NshFlowViewEvent::NodeMouseLeave,
                ))
                .on_mouse_move(node_hover(
                    hover_emit,
                    hover_node,
                    selection,
                    NshFlowViewEvent::NodeMouseMove,
                ));

            // A selected node carries a halo outside its border, the
            // reference's 4-point spread, and a focused node carries its
            // ring outside that halo.
            let mut node_box = box_view
                .child(super::overlays::node_halo(
                    &owned,
                    halo_group,
                    halo_selected,
                ))
                .child(inner.child(content));

            // The fallback box's decorative dots are real handles: a source
            // on its right edge and a target on its left, at their midpoints.
            // The built-in kinds use one of them, or none.
            if node_renderer.is_none() {
                for dot in super::overlays::fallback_handles(handle_node, built_in) {
                    node_box = node_box.child(dot);
                }
            }

            items.push(frame.child(node_box).into_element());

            // The node's outgoing edge focus stops follow its own stop and
            // handles in the tree, so Tab walks node, handles, then its
            // edges. Only the canonical entry of a duplicated id carries
            // them.
            if canonical_source {
                items.push(super::edges::node_edge_stops(&owned, edge_source_id));
            }
        }

        // The island covers the canvas so its nodes can be placed in flow
        // coordinates, but it must never swallow a press: an empty part of
        // the upper island falls through to the container island and the
        // root gesture behind it.
        view()
            .absolute()
            .inset_0()
            .pointer_events(PointerEvents::BoxNone)
            .children(items)
    })
}

/// A hover handler that reports `make` with `node`'s payload and the live
/// selection flag.
fn node_hover(
    emit: Rc<dyn Fn(NshFlowViewEvent)>,
    node: Rc<NodeRender>,
    selection: Signal<Selection>,
    make: fn(NodePointerEvent) -> NshFlowViewEvent,
) -> impl Fn(&MouseEvent) + 'static {
    move |_event: &MouseEvent| {
        let mut snapshot = (*node).clone();
        snapshot.selected = selection.get_untracked().nodes.contains(&snapshot.id);
        deferred(&emit, make(NodePointerEvent { node: snapshot }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id_set(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn a_drag_visible_set_only_grows_while_a_drag_runs() {
        let cell = Rc::new(RefCell::new(BTreeSet::new()));

        let drag = id_set(&["drag"]);

        // The first run reveals `a` and force-keeps the carried `drag`;
        // `drag` is outside the rect but stays mounted.
        let first = accumulate_drag_visible(&cell, &id_set(&["a"]), Some(&drag));
        assert_eq!(
            first,
            id_set(&["a", "drag"]),
            "rect-visible union carried ids mounts during the drag",
        );

        // The live rect moves past `a`; the accumulation keeps it mounted
        // and adds the newly revealed `b`.
        let second = accumulate_drag_visible(&cell, &id_set(&["b"]), Some(&drag));
        assert_eq!(
            second,
            id_set(&["a", "b", "drag"]),
            "a revealed node stays mounted after the rect moves past it",
        );

        // The other island unions the same set idempotently.
        let again = accumulate_drag_visible(&cell, &id_set(&["b"]), Some(&drag));
        assert_eq!(again, second, "re-running an island changes nothing");
    }

    #[test]
    fn the_drag_visible_set_clears_when_no_drag_runs() {
        let cell = Rc::new(RefCell::new(id_set(&["a", "drag"])));

        let settled = accumulate_drag_visible(&cell, &id_set(&["a"]), None);

        assert_eq!(
            settled,
            id_set(&["a"]),
            "after the drag only the rect decides again",
        );
        assert!(
            cell.borrow().is_empty(),
            "the accumulation cell is empty at rest",
        );
    }

    #[test]
    fn the_focus_ring_abuts_the_selection_halo_or_border() {
        use super::super::super::{
            FOCUS_RING_MIN_SCREEN_WIDTH, FOCUS_RING_WIDTH, NODE_BORDER_WIDTH, focus_ring_width_at,
        };
        use super::super::overlays::{node_focus_ring_radius, node_focus_ring_reach};

        // With a selection halo drawn, the ring starts at the halo's outer
        // edge: no gap, so focus just thickens the halo band.
        let halo = crate::components::tokens::DEFAULT_HALO_WIDTH;
        assert_eq!(
            node_focus_ring_reach(Some(halo), 1.0),
            halo - NODE_BORDER_WIDTH + FOCUS_RING_WIDTH,
            "the shared ring abuts the halo's outer edge past the border box",
        );
        assert_eq!(
            node_focus_ring_reach(Some(8.0), 1.0),
            FOCUS_RING_WIDTH + 8.0 - NODE_BORDER_WIDTH,
            "a wider themed halo still abuts the ring",
        );

        // Without a halo (unselected, or a group) the ring abuts the node
        // border box, so a focused unselected node still has no gap.
        assert_eq!(
            node_focus_ring_reach(None, 1.0),
            FOCUS_RING_WIDTH,
            "the ring abuts the node border when no halo is drawn",
        );

        assert_eq!(
            node_focus_ring_radius(6.0, Some(2.0), 1.0),
            6.0 + 2.0 + FOCUS_RING_WIDTH,
            "the ring radius extends past the halo's",
        );
        assert_eq!(
            node_focus_ring_radius(6.0, None, 1.0),
            6.0 + FOCUS_RING_WIDTH,
            "without a halo the ring radius grows only by the ring width",
        );

        // Zoomed out, the ring keeps its minimum on-screen width in flow
        // points instead of shrinking with the canvas.
        let zoom = 0.25;
        assert_eq!(
            focus_ring_width_at(zoom) * zoom,
            FOCUS_RING_MIN_SCREEN_WIDTH
        );
        assert!(
            focus_ring_width_at(zoom) > FOCUS_RING_WIDTH,
            "the ring widens past its design width at low zoom",
        );
        assert_eq!(
            node_focus_ring_reach(Some(halo), zoom),
            halo - NODE_BORDER_WIDTH + focus_ring_width_at(zoom),
            "the reach uses the zoom-floored width",
        );
        assert_eq!(
            focus_ring_width_at(4.0),
            FOCUS_RING_WIDTH,
            "above zoom 1 the ring keeps its flow-point width",
        );
    }
}
