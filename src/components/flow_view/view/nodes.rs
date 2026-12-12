//! The node layer of the flow view.
//!
//! This module draws the mounted nodes: the changeset callbacks, the
//! culled and depth-sorted node views with their press, focus and drag
//! wiring. A drag starts on the node frame here; the gesture resolves in
//! [`super::gestures`]. Dots, halos and resize controls live in
//! [`super::overlays`].

use rustc_hash::{FxBuildHasher, FxHashMap};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use nsh_base::theme;
use nsh_core::prelude::*;

use crate::bridge::{NodePointerEvent, NodeRender};
use crate::components::connect::pan_activation;
use crate::components::geom::px;
use crate::core::viewport::{Point, Viewport};
use crate::{EdgeChangeset, NodeChangeset};

use super::super::changes::{edge_changes_between, node_changes_between};
use super::super::emit::{deferred, deferred_seq};
use super::super::focus::pointer_focused;
use super::super::input::multi_modifier;
use super::super::payload::{accessible_label, accessible_role, gate_open, node_draggable};
use super::super::placement::{BuiltInKind, node_visible, rect_has_area, sort_nodes_for_paint};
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

    // Nodes and edges diff in separate effects: a node commit must not clone
    // and compare the edge list, and the borrowed read avoids cloning the
    // current list twice per run.
    let previous_nodes = stored(Rc::new(Vec::<NodeRender>::new()));
    let nodes_ready = stored(false);
    let node_emit = Rc::clone(&state.core.emit);
    effect(move || {
        let changes = nodes.with(|current| {
            let had_previous = nodes_ready.replace(true);
            let previous = previous_nodes.replace(Rc::clone(current));

            if had_previous {
                node_changes_between(&previous, current)
            } else {
                NodeChangeset::new()
            }
        });

        if !changes.is_empty() {
            deferred(&node_emit, NshFlowViewEvent::NodesChange(changes));
        }
    });

    let previous_edges = stored(Rc::new(Vec::<crate::bridge::EdgeRender>::new()));
    let edges_ready = stored(false);
    let edge_emit = Rc::clone(&state.core.emit);
    effect(move || {
        let changes = edges.with(|current| {
            let had_previous = edges_ready.replace(true);
            let previous = previous_edges.replace(Rc::clone(current));

            if had_previous {
                edge_changes_between(&previous, current)
            } else {
                EdgeChangeset::new()
            }
        });

        if !changes.is_empty() {
            deferred(&edge_emit, NshFlowViewEvent::EdgesChange(changes));
        }
    });
}

/// Maps each node id to its parent id, for ancestor walks.
///
/// Duplicate ids resolve last-wins, the same precedent `PaintZ::by_id` sets
/// (note: `NodeIndex`, `PayloadIndex` and `PlacedNodes::get` keep first-wins;
/// ids are unique in valid input, so the two only differ on invalid graphs).
fn parent_index(nodes: &[NodeRender]) -> FxHashMap<&str, Option<&str>> {
    let mut parents = FxHashMap::with_capacity_and_hasher(nodes.len(), FxBuildHasher);
    parents.extend(
        nodes
            .iter()
            .map(|node| (node.id.as_str(), node.parent_id.as_deref())),
    );

    parents
}

/// Whether any ancestor of `id`, reached through `parents`, is dragged.
///
/// The walk stops at a node with no parent or no entry in `parents`, and a
/// visited set guards it against a parent cycle so invalid input cannot
/// loop forever.
fn ancestor_is_dragged(
    parents: &FxHashMap<&str, Option<&str>>,
    id: &str,
    is_dragged: impl Fn(&str) -> bool,
) -> bool {
    let mut visited = BTreeSet::from([id]);
    let mut current = id;

    while let Some(parent) = parents.get(current).copied().flatten() {
        if is_dragged(parent) {
            return true;
        }

        if !visited.insert(parent) {
            return false;
        }

        current = parent;
    }

    false
}

/// The ids the running drag carries, and whether a drag runs at all.
///
/// Reads mirror [`follows_drag`]: untracked, `live_drag` first (its ids
/// already include descendants), then the drag state's items plus every
/// descendant that follows through its parent chain. A tracked read here
/// would subscribe the island to drag state and rerun it at drag start.
fn drag_carry_ids<'a>(
    state: &State,
    parents: &FxHashMap<&str, Option<&str>>,
    placed_ids: impl Iterator<Item = &'a str>,
) -> (bool, BTreeSet<String>) {
    if let Some(live) = state.gestures.live_drag.get_untracked() {
        return (true, live.ids.as_ref().clone());
    }

    let Some(drag) = state.gestures.drag_state.get_untracked() else {
        return (false, BTreeSet::new());
    };

    let mut carry: BTreeSet<String> = drag.items.iter().map(|item| item.id.clone()).collect();

    for id in placed_ids {
        if ancestor_is_dragged(parents, id, |parent| {
            drag.items.iter().any(|item| item.id == parent)
        }) {
            carry.insert(id.to_owned());
        }
    }

    (true, carry)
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
    carry: &BTreeSet<String>,
    drag_active: bool,
) -> BTreeSet<String> {
    if drag_active {
        let mut accumulated = cell.borrow_mut();

        accumulated.extend(rect_visible.iter().cloned());
        accumulated.extend(carry.iter().cloned());

        (*accumulated).clone()
    } else {
        cell.borrow_mut().clear();

        rect_visible.clone()
    }
}

/// Whether `id` is carried by the running drag.
fn follows_drag(state: &State, id: &str, parents: &FxHashMap<&str, Option<&str>>) -> bool {
    if let Some(live) = state.gestures.live_drag.get_untracked() {
        return live.ids.contains(id);
    }

    let Some(drag) = state.gestures.drag_state.get_untracked() else {
        return false;
    };

    if drag.items.iter().any(|item| item.id == id) {
        return true;
    }

    // A descendant of a dragged node follows through its parent chain.
    ancestor_is_dragged(parents, id, |parent| {
        drag.items.iter().any(|item| item.id == parent)
    })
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
    let elevate_nodes = state.core.elevate_nodes_on_select;
    let press_nodes = state.core.nodes;
    let press_edges = state.core.edges;
    let press_selection = state.core.selection;
    let press_controller = state.core.controller.clone();
    let keyboard_node_refs = Rc::clone(&state.gestures.node_refs);
    let nodes = state.core.nodes;
    let placed = state.core.placed;
    let gates = state.gestures.gates;
    let drag_live_x = state.gestures.drag_live_x;
    let drag_live_y = state.gestures.drag_live_y;
    let drag_flow_x = state
        .gestures
        .drag_x
        .sub(&state.viewport.auto_x)
        .div(&state.viewport.zoom_display);
    let drag_flow_y = state
        .gestures
        .drag_y
        .sub(&state.viewport.auto_y)
        .div(&state.viewport.zoom_display);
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
    let nodes_connectable = state.core.props.nodes_connectable;
    let interactive = state.core.interactive;
    let interactive_prop = state.core.interactive_prop;
    // Read once, like the canvas root and `nodeOrigin`: a later island
    // rebuild must not pick up a toggled prop without a remount.
    let live_gestures = state.core.live_gestures.get_untracked();
    let owned = state.clone();

    dynamic(move || {
        let renderer = render_node.get();
        let type_registry = owned.core.node_types.get();
        let _connectable_global = nodes_connectable.get();
        let global_draggable = nodes_draggable.get();
        let current = nodes.get();
        let visible = owned.visible_rect();

        let mut items: Vec<AnyElement> = Vec::new();

        // Selected edges show one invisible hit view at each end; dragging
        // one reconnects that end while the other stays fixed. The dots
        // themselves live in the overlay layer. Only the upper island owns
        // them, so they are not built twice.
        if layer == NodeLayer::Others {
            items.extend(super::overlays::reconnect_dots(&owned));
        }

        let current_ids: BTreeSet<String> = current.iter().map(|node| node.id.clone()).collect();
        gates.with(|map| map.retain(|id, _| current_ids.contains(id)));

        let current_placed = placed.get();
        let parents = parent_index(current_placed.payloads());

        // A visible child forces its ancestors into the set for depth
        // ordering; a hidden node draws nothing either way.
        let rect_visible: BTreeSet<String> = current_placed
            .iter()
            .filter(|entry| {
                !entry.payload.hidden
                    && visible.is_none_or(|rect| {
                        rect_has_area(rect) && node_visible(entry.payload, entry.rect, rect)
                    })
            })
            .map(|entry| entry.payload.id.clone())
            .collect();

        // During a drag the carried nodes stay mounted regardless of their
        // committed rects, and every node the live rect reveals joins a
        // monotonic accumulation (see `accumulate_drag_visible`), so an
        // auto-pan never unmounts a node it just revealed — or the dragged
        // node itself — mid-gesture. Both reads are untracked, like the
        // selection read below: a tracked read would rerun this island at
        // drag start and orphan the claimed pan.
        let (drag_active, carry) = drag_carry_ids(
            &owned,
            &parents,
            current_placed.iter().map(|entry| entry.payload.id.as_str()),
        );
        let mut visible_ids = accumulate_drag_visible(
            &owned.gestures.drag_visible,
            &rect_visible,
            &carry,
            drag_active,
        );
        let mut frontier: Vec<String> = visible_ids.iter().cloned().collect();

        while let Some(id) = frontier.pop() {
            let parent = parents.get(id.as_str()).copied().flatten();

            if let Some(parent) = parent
                && visible_ids.insert(parent.to_owned())
            {
                frontier.push(parent.to_owned());
            }
        }

        // Parents build before children, and selected nodes build last
        // within their depth, so a parent is never buried under its own
        // child. The selection signal is read untracked for the same reason
        // the border binding is: a tracked read would re-run this island at
        // a drag start and orphan the claimed pan.
        // An ancestor may be in the set only to keep the depth order; a
        // hidden one still draws nothing, as the reference's hidden node
        // renders nothing.
        let mut visible_nodes: Vec<super::super::placement::PlacedNode<'_>> = current_placed
            .iter()
            .filter(|entry| visible_ids.contains(&entry.payload.id) && !entry.payload.hidden)
            .collect();

        // Both islands run this builder, so the focus handles are retained
        // against every mounted node before this island filters its layer.
        let mounted_ids: BTreeSet<&str> = visible_nodes
            .iter()
            .map(|entry| entry.payload.id.as_str())
            .collect();
        keyboard_node_refs
            .borrow_mut()
            .retain(|id, _| mounted_ids.contains(id.as_str()));

        // A container is a node some mounted node names as its parent.
        let container_ids = super::super::placement::container_ids(current_placed.payloads());
        visible_nodes.retain(|entry| {
            let container = container_ids.contains(entry.payload.id.as_str());
            match layer {
                NodeLayer::Containers => container,
                NodeLayer::Others => !container,
            }
        });

        let elevated = elevate_nodes.get();
        let selected = selection.get_untracked();
        sort_nodes_for_paint(
            &mut visible_nodes,
            owned.core.z_index_mode.get(),
            elevated,
            &selected.nodes,
            &current_placed,
        );

        for entry in visible_nodes {
            let node = entry.payload;
            let bounds = entry.rect;
            let node_id = node.id.clone();
            let handle_node = node.id.clone();
            let ref_node_id = node.id.clone();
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
            let gate = animated_value(if follows_drag(&owned, &node_id, &parents) {
                1.0
            } else {
                0.0
            });
            gates.with(|map| {
                map.insert(node_id.clone(), gate);
            });
            let offset_x = if live_gestures {
                drag_live_x.mul(&gate)
            } else {
                drag_flow_x.mul(&gate)
            };
            let offset_y = if live_gestures {
                drag_live_y.mul(&gate)
            } else {
                drag_flow_y.mul(&gate)
            };
            let event_node = Rc::new(NodeRender {
                x: bounds.x,
                y: bounds.y,
                width: Some(bounds.width),
                height: Some(bounds.height),
                ..node.clone()
            });
            let hover_emit = Rc::clone(&owned.core.emit);
            let hover_node = Rc::clone(&event_node);
            let press_emit = Rc::clone(&owned.core.emit);
            let node_armed_hub = owned.gestures.hub.clone();
            let node_armed_viewport = viewport;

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
                Some(renderer) => renderer
                    .render(node.id.clone(), (*event_node).clone())
                    .into_element(),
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
                .focus_visible(|style| {
                    style
                        .outline(nsh_core::element::px(2.0))
                        .outline_color(move || theme().ring)
                        .outline_offset(nsh_core::element::px(1.0))
                })
                .on_focus(move |_focused: &()| {
                    let from_pointer = pointer_focused(pointer_focus, &ref_node_id);
                    if disable_keyboard_a11y.get_untracked() {
                        return;
                    }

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

                    let current = viewport.get_untracked();
                    let (width, height) = size.get_untracked();
                    let visible = super::super::visible_flow_rect(current, (width, height));
                    let inside = bounds.x >= visible.x
                        && bounds.y >= visible.y
                        && bounds.x + bounds.width <= visible.x + visible.width
                        && bounds.y + bounds.height <= visible.y + visible.height;

                    if inside {
                        return;
                    }

                    let target = Viewport::centered_on(
                        bounds.center(),
                        current.zoom,
                        width,
                        height,
                        &limits,
                    );
                    focus_apply(target);
                })
                .bind_translate_x(&offset_x)
                .bind_translate_y(&offset_y)
                // A press that never pans is a selection press: replace, or
                // toggle with a multi modifier.
                .on_press(move |event: &PressEvent| {
                    if !input_allowed(interactive, interactive_prop) {
                        return;
                    }

                    let mut events = vec![NshFlowViewEvent::NodeClick(NodePointerEvent {
                        node: (*event_node).clone(),
                    })];

                    if event.clicks == 2 {
                        events.push(NshFlowViewEvent::NodeDoubleClick(NodePointerEvent {
                            node: (*event_node).clone(),
                        }));
                    }

                    deferred_seq(&press_emit, events);

                    // An armed click connection resolves on the next press,
                    // even when it lands on a node.
                    let press_flow = node_armed_viewport.get_untracked().screen_to_flow(Point {
                        x: f64::from(event.position.x.0),
                        y: f64::from(event.position.y.0),
                    });

                    if node_armed_hub
                        .state()
                        .get_untracked()
                        .is_some_and(|active| active.click)
                    {
                        node_armed_hub.press_outside(press_flow);
                        return;
                    }

                    pointer_focus.replace(Some(press_ref_id.clone()));
                    node_ref.focus();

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
                            press_nodes,
                            press_edges,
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
                        press_nodes,
                        press_edges,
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
                .key(node.id.clone());

            let drag_select_override = node.selectable;
            let drag_hidden = node.hidden;

            if draggable {
                let pressed = node.id.clone();
                let drag_x = owned.gestures.drag_x;
                let drag_y = owned.gestures.drag_y;

                frame = frame
                    .pan_values(Some(&drag_x), Some(&drag_y))
                    .pan_enabled(move || input_allowed(interactive, interactive_prop))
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

            if live_gestures {
                frame = frame.on_touch(super::gestures::live_touch_handler(
                    &owned,
                    super::gestures::LiveSource::Node,
                ));
            }

            frame = frame
                .on_mouse_enter(node_hover(
                    Rc::clone(&hover_emit),
                    Rc::clone(&hover_node),
                    NshFlowViewEvent::NodeMouseEnter,
                ))
                .on_mouse_leave(node_hover(
                    Rc::clone(&hover_emit),
                    Rc::clone(&hover_node),
                    NshFlowViewEvent::NodeMouseLeave,
                ))
                .on_mouse_move(node_hover(
                    hover_emit,
                    hover_node,
                    NshFlowViewEvent::NodeMouseMove,
                ));

            // A selected node carries a halo outside its border, the
            // reference's 4-point spread.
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

/// A hover handler that reports `make` with `node`'s payload.
fn node_hover(
    emit: Rc<dyn Fn(NshFlowViewEvent)>,
    node: Rc<NodeRender>,
    make: fn(NodePointerEvent) -> NshFlowViewEvent,
) -> impl Fn(&MouseEvent) + 'static {
    move |_event: &MouseEvent| {
        deferred(
            &emit,
            make(NodePointerEvent {
                node: (*node).clone(),
            }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A node with an id and a parent link, for ancestor-walk tests.
    fn node_with_parent(id: &str, parent: Option<&str>) -> NodeRender {
        let mut node = NodeRender::new(id, 0.0, 0.0, id);
        node.parent_id = parent.map(str::to_owned);
        node
    }

    /// A root and mid holding a leaf, plus an unrelated root.
    fn chain() -> Vec<NodeRender> {
        vec![
            node_with_parent("root", None),
            node_with_parent("mid", Some("root")),
            node_with_parent("leaf", Some("mid")),
            node_with_parent("solo", None),
        ]
    }

    #[test]
    fn parent_index_maps_ids_to_parents() {
        let nodes = chain();
        let parents = parent_index(&nodes);

        assert_eq!(
            parents.get("root").copied(),
            Some(None),
            "a root has no parent"
        );
        assert_eq!(
            parents.get("mid").copied(),
            Some(Some("root")),
            "mid sits inside root"
        );
        assert_eq!(
            parents.get("leaf").copied(),
            Some(Some("mid")),
            "leaf sits inside mid"
        );
    }

    #[test]
    fn parent_index_resolves_duplicate_ids_last_wins() {
        let nodes = vec![
            node_with_parent("x", Some("first")),
            node_with_parent("x", Some("second")),
            node_with_parent("y", Some("first")),
            node_with_parent("y", None),
        ];

        let parents = parent_index(&nodes);

        assert_eq!(
            parents.get("x").copied(),
            Some(Some("second")),
            "the last copy of a duplicate id supplies its parent"
        );
        assert_eq!(
            parents.get("y").copied(),
            Some(None),
            "a later root copy overwrites an earlier parented copy"
        );
    }

    #[test]
    fn parent_chain_reaches_a_directly_dragged_parent() {
        let nodes = chain();
        let parents = parent_index(&nodes);

        assert!(
            ancestor_is_dragged(&parents, "leaf", |id| id == "mid"),
            "leaf follows a drag on its parent mid"
        );
    }

    #[test]
    fn parent_chain_reaches_a_dragged_grandparent() {
        let nodes = chain();
        let parents = parent_index(&nodes);

        assert!(
            ancestor_is_dragged(&parents, "leaf", |id| id == "root"),
            "leaf follows a drag on its grandparent root"
        );
    }

    #[test]
    fn parent_chain_misses_unrelated_dragged_ids() {
        let nodes = chain();
        let parents = parent_index(&nodes);

        assert!(
            !ancestor_is_dragged(&parents, "leaf", |id| id == "solo"),
            "an unrelated dragged node carries nothing"
        );
        assert!(
            !ancestor_is_dragged(&parents, "solo", |id| id == "root"),
            "a root follows no ancestor drag"
        );
    }

    #[test]
    fn parent_chain_misses_ids_missing_from_the_graph() {
        let nodes = chain();
        let parents = parent_index(&nodes);

        assert!(
            !ancestor_is_dragged(&parents, "missing", |id| id == "root"),
            "an id with no entry has no ancestors to follow"
        );
    }

    fn id_set(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn a_drag_visible_set_only_grows_while_a_drag_runs() {
        let cell = Rc::new(RefCell::new(BTreeSet::new()));

        // The first run reveals `a` and force-keeps the carried `drag`;
        // `drag` is outside the rect but stays mounted.
        let first = accumulate_drag_visible(&cell, &id_set(&["a"]), &id_set(&["drag"]), true);
        assert_eq!(
            first,
            id_set(&["a", "drag"]),
            "rect-visible union carried ids mounts during the drag",
        );

        // The live rect moves past `a`; the accumulation keeps it mounted
        // and adds the newly revealed `b`.
        let second = accumulate_drag_visible(&cell, &id_set(&["b"]), &id_set(&["drag"]), true);
        assert_eq!(
            second,
            id_set(&["a", "b", "drag"]),
            "a revealed node stays mounted after the rect moves past it",
        );

        // The other island unions the same set idempotently.
        let again = accumulate_drag_visible(&cell, &id_set(&["b"]), &id_set(&["drag"]), true);
        assert_eq!(again, second, "re-running an island changes nothing");
    }

    #[test]
    fn the_drag_visible_set_clears_when_no_drag_runs() {
        let cell = Rc::new(RefCell::new(id_set(&["a", "drag"])));

        let settled = accumulate_drag_visible(&cell, &id_set(&["a"]), &BTreeSet::new(), false);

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
    fn parent_chain_terminates_on_a_cycle() {
        let nodes = vec![
            node_with_parent("a", Some("b")),
            node_with_parent("b", Some("a")),
        ];
        let parents = parent_index(&nodes);

        assert!(
            !ancestor_is_dragged(&parents, "a", |id| id == "elsewhere"),
            "a cycle with no dragged ancestor terminates without a match"
        );
        assert!(
            ancestor_is_dragged(&parents, "a", |id| id == "b"),
            "a dragged ancestor inside the cycle is still reached"
        );
    }
}
