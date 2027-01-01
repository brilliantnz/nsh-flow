//! The press, wheel and key routing of the flow view.
//!
//! This module owns the root's input configuration (which gestures the
//! platform may start), the modifier capture a press leaves behind, the
//! delete and arrow keys, the pan start that opens a viewport pan or a
//! selection box, the wheel routing, and the pane and context presses. Every
//! handler reads the app's toggles when it runs, so a prop change takes
//! effect without remounting.

use std::collections::BTreeSet;
use std::rc::Rc;

use nsh_core::keymap::{Keystroke, Modifiers};
use nsh_core::prelude::*;

use crate::bridge::{
    AuxClickButton, AuxClickEvent, EdgePointerEvent, Extent, PaneEvent, PaneScrollEvent,
};
use crate::components::geom::px;
use crate::core::select::{nodes_in_box, rect_from_points};
use crate::core::viewport::{Point, Viewport, usable_zoom};

use super::super::delete::{DeleteGuard, delete_set, request_delete};
use super::super::drag::MoveTarget;
use super::super::emit::{deferred, deferred_scope, deferred_seq};
use super::super::hit::{CanvasTarget, EdgeHitGate, edge_at_flow_point};
use super::super::input::{multi_modifier, selection_modifier, spec_matches};
use super::super::payload::usable_width;
use super::super::selection::{
    Selection, apply_selection, box_selection, edge_snapshot, node_snapshot, render_core_nodes,
    resolve_box_multi, sync_selection, toggle_id,
};
use super::super::viewport_ops::wheel_pan_delta;
use super::super::{
    AutoPanStart, DEFAULT_EDGE_INTERACTION_WIDTH, NshFlowViewEvent, WHEEL_END_DEBOUNCE,
    input_allowed, viewport_changed, wheel_zoom_target,
};
use super::State;
use super::gestures::{
    Gesture, Reports, RightPan, arm_suppression, collapse_quiet_right_pan, follow_pan, pairing,
    rest_pan_values, settle_pan_at_leave, settle_running_gesture, update_right_pan,
};

/// Whether the platform may start a background gesture.
///
/// A background drag is a viewport pan, a selection box, or nothing,
/// depending on the selection props; the platform only starts one when
/// the gesture can do something.
pub(super) fn pan_enabled(state: &State) -> impl Fn() -> bool + 'static {
    let interactive = state.core.interactive;
    let interactive_prop = state.core.interactive_prop;
    let pan_on_drag = state.core.pan_on_drag;
    let elements_selectable = state.core.elements_selectable;
    let selection_on_drag = state.core.selection_on_drag;
    let selection_key_code = state.core.selection_key_code;

    move || {
        // Tracked reads: a canvas mounted locked must re-enable its background
        // gesture when it unlocks, and an untracked gate would freeze here.
        (interactive.get() && interactive_prop.get())
            && (pan_on_drag.get()
                || (elements_selectable.get()
                    && (selection_on_drag.get()
                        || selection_key_code
                            .get()
                            .is_some_and(|spec| spec.codes().iter().any(|code| !code.is_empty())))))
    }
}

/// Measures the root's page origin once laid out.
///
/// A pan reports its origin in the surface's points; the canvas's own
/// origin turns it into the point in this view.
pub(super) fn measure_page_origin(state: &State) -> impl Fn(&Bounds<Points>) + 'static {
    let measure_ref = state.gestures.root_ref;
    let page_origin = state.gestures.page_origin;

    move |_bounds: &Bounds<Points>| {
        // A pan reports its origin in the surface's points; the canvas's
        // own origin turns it into the point in this view.
        let measure_ref = measure_ref;
        spawn(async move {
            if let Some(measured) = measure_ref.measure().await {
                page_origin.replace(Point {
                    x: f64::from(measured.page.x.0),
                    y: f64::from(measured.page.y.0),
                });
            }
        });
    }
}

/// Captures the press's modifiers for the gesture that follows.
///
/// Pan events carry no modifiers on this platform: the start press is
/// the stand-in a box selection reads for its multi and selection keys.
pub(super) fn press_down(state: &State) -> impl Fn(&PressEvent) + 'static {
    let press_modifiers = state.gestures.press_modifiers;
    let press_multi = state.gestures.press_multi;
    let pointer_modifiers = state.gestures.pointer_modifiers;
    let multi_selection_key_code = state.core.multi_selection_key_code;

    move |event: &PressEvent| {
        press_modifiers.replace(event.modifiers);
        pointer_modifiers.set(event.modifiers);
        press_multi.replace(multi_modifier(
            event.modifiers,
            multi_selection_key_code.get_untracked().as_ref(),
        ));
    }
}

/// Registers the delete key.
///
/// The delete key is a global shortcut, the way the reference's
/// `deleteKeyCode` is: it fires with the canvas in view whatever holds
/// the keyboard focus. The default Backspace also accepts Delete.
pub(super) fn register_delete_key(state: &State) {
    let delete_key_code = state.core.delete_key_code;
    let key_controller = state.core.controller.clone();
    let key_emit = Rc::clone(&state.core.emit);
    let delete_defaults = state.gestures.default_edge_options.clone();
    let nodes = state.core.nodes;
    let edges = state.core.edges;
    let placed = state.core.placed;
    let node_origin = state.core.node_origin;
    let selection = state.core.selection;
    let before_delete = state.core.before_delete;
    let deletion_announced = state.gestures.deletion_announced;
    let disable_keyboard_a11y = state.core.disable_keyboard_a11y;
    let aria = state.core.aria;

    // The binding follows its prop reactively: the only tracked read is
    // `delete_key_code`. Re-registration cannot double-bind because
    // `on_key_with` (nsh-core `element/ambient.rs`) binds under
    // `Owner::current()` and registers a cleanup that removes the binding,
    // and an effect re-run cleans its previous run's owner first.
    effect(move || {
        let Some(spec) = delete_key_code.get() else {
            return;
        };

        let mut keys: Vec<String> = Vec::new();
        for code in spec.codes() {
            if code.is_empty() {
                continue;
            }

            keys.push(code.clone());

            // The default Backspace also accepts Delete.
            if code.eq_ignore_ascii_case("backspace") {
                keys.push("delete".to_owned());
            }
        }

        // An app can name any keystroke: skip the ones the platform cannot
        // bind instead of panicking the view, and register each once. The
        // parse mirrors `on_key_with`, which binds with `parse_with` and the
        // same Apple-keyboard convention, so a stroke that passes here
        // cannot panic there.
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let keys: Vec<String> = keys
            .into_iter()
            .filter(|key| seen.insert(key.clone()))
            .filter(|key| {
                let Ok(stroke) = Keystroke::parse_with(key, apple_keys()) else {
                    return false;
                };

                stroke.reserved(os()).is_none()
            })
            .collect();

        for key in keys {
            let key_controller = key_controller.clone();
            let key_emit = Rc::clone(&key_emit);
            let delete_defaults = delete_defaults.clone();

            on_key(&key, move |_keys: &str| {
                // Upstream deletes whatever is selected; delete_set applies
                // the per-item deletable gates.
                let set = delete_set(
                    &placed.get_untracked(),
                    &edges.get_untracked(),
                    &selection.get_untracked(),
                    delete_defaults.as_ref(),
                );

                if set.nodes.is_empty() && set.edges.is_empty() {
                    return;
                }

                let announce = if disable_keyboard_a11y.get_untracked() {
                    None
                } else {
                    Some(aria.get_untracked())
                };

                request_delete(
                    key_controller.clone(),
                    nodes,
                    edges,
                    selection,
                    node_origin,
                    DeleteGuard {
                        veto: before_delete.get_untracked(),
                        announced: deletion_announced,
                        announce,
                        defaults: delete_defaults.clone(),
                    },
                    &key_emit,
                    set,
                );
            });
        }
    });
}

/// Registers the arrow keys.
///
/// The arrow keys move the selection: five flow points, four times that
/// with Shift, and one grid cell per press when snapping. A text field
/// keeps its own arrows (the platform's key guard).
pub(super) fn register_arrows(state: &State) {
    let move_snap = state.core.props.snap_to_grid;
    let move_draggable = state.core.props.nodes_draggable;
    let move_grid = state.core.props.snap_grid;
    let move_extent = state.core.props.node_extent;
    let move_origin = state.core.node_origin;
    let move_controller = state.core.controller.clone();
    let move_aria = state.core.aria;
    let nodes = state.core.nodes;
    let selection = state.core.selection;
    let drag_state = state.gestures.drag_state;
    let gesture = state.gestures.gesture;
    let disable_keyboard_a11y = state.core.disable_keyboard_a11y;

    // The arrows follow their prop reactively: the only tracked read is
    // `disable_keyboard_a11y`. As in `register_delete_key`, `on_key_with`
    // (nsh-core `element/ambient.rs`) binds under `Owner::current()` with a
    // cleanup that removes the binding, so an effect re-run replaces the
    // previous run's arrows instead of stacking on them.
    effect(move || {
        if disable_keyboard_a11y.get() {
            return;
        }

        let arrows = [
            ("up", 0.0, -5.0, "up"),
            ("down", 0.0, 5.0, "down"),
            ("left", -5.0, 0.0, "left"),
            ("right", 5.0, 0.0, "right"),
        ];

        for (key, dx, dy, direction) in arrows {
            for (shifted, factor) in [(false, 1.0), (true, 4.0)] {
                let stroke = if shifted {
                    format!("shift+{key}")
                } else {
                    key.to_owned()
                };
                let move_controller = move_controller.clone();

                // Held arrows repeat at the system rate. The headless harness
                // does not fabricate repeats, so this is checked by hand.
                on_key_with(
                    &stroke,
                    KeyOptions {
                        repeat: true,
                        ..KeyOptions::default()
                    },
                    move |_keys: &str| {
                        // A gesture's own commit owns the positions while it runs.
                        if drag_state.get_untracked().is_some()
                            || matches!(gesture.get_untracked(), Gesture::Box { .. })
                        {
                            return;
                        }

                        let target = MoveTarget {
                            controller: move_controller.clone(),
                            nodes,
                            node_origin: move_origin,
                            selection,
                            draggable: move_draggable.get_untracked(),
                            snap: move_snap.get_untracked(),
                            grid: move_grid.get_untracked().map(Into::into),
                            extent: move_extent
                                .get_untracked()
                                .and_then(Extent::rect)
                                .map(Into::into),
                        };

                        let Some(commit) = target.move_selected(dx, dy, factor) else {
                            return;
                        };

                        if !disable_keyboard_a11y.get_untracked() {
                            announce_for_accessibility(
                                move_aria
                                    .get_untracked()
                                    .move_text(direction, commit.x, commit.y),
                            );
                        }
                    },
                );
            }
        }
    });
}

/// Updates the running box's live modifier and previews its selection.
///
/// The platform reports a mouse move at most once per frame and carries the
/// modifiers held now, so the preview follows a key pressed or released
/// mid-box. The end path stays the authority; this only paints the set the
/// box currently covers.
fn preview_box_selection(state: &State, event: &MouseEvent) {
    if !input_allowed(state.core.interactive, state.core.interactive_prop) {
        return;
    }

    if !matches!(state.gestures.gesture.get_untracked(), Gesture::Box { .. }) {
        return;
    }

    let multi = resolve_box_multi(
        state.gestures.press_multi.with(|multi| *multi),
        Some(event.modifiers),
        state.core.multi_selection_key_code.get_untracked().as_ref(),
    );
    let pointer = Point {
        x: f64::from(event.position.x.0),
        y: f64::from(event.position.y.0),
    };

    // The live viewport includes the auto-pan a box folds in at its end, so
    // the free corner stays under the pointer while the start follows the
    // content.
    let viewport = state.viewport.viewport.get_untracked();
    let auto = state.viewport.auto_shift.get();
    let zoom = usable_zoom(viewport.zoom, 1.0);
    let flow = viewport.screen_to_flow(Point {
        x: f64::from(event.position.x.0),
        y: f64::from(event.position.y.0),
    });
    let flow = Point {
        x: flow.x - auto.x / zoom,
        y: flow.y - auto.y / zoom,
    };

    let gesture = state.gestures.gesture;
    let Some((start, base)) = gesture.with_untracked(|current| match current {
        Gesture::Box { start, base, .. } => Some((*start, Rc::clone(base))),
        _ => None,
    }) else {
        return;
    };
    let rect = rect_from_points(start, flow);
    let core = render_core_nodes(
        &state.live_placed.get_untracked(),
        state.core.elements_selectable.get_untracked(),
    );
    let mode = state.core.selection_mode.get_untracked().into();
    let covered: BTreeSet<String> = nodes_in_box(&core, rect, Point::default(), mode)
        .into_iter()
        .map(|node| node.id.clone())
        .collect();
    let next = box_selection(&base.nodes, covered, multi);

    let unchanged = gesture.with_untracked(|current| match current {
        Gesture::Box {
            multi: current_multi,
            pointer: current_pointer,
            preview: current_preview,
            ..
        } => {
            *current_multi == multi && *current_pointer == Some(pointer) && *current_preview == next
        }
        _ => false,
    });

    if unchanged {
        return;
    }

    let updated = gesture.with_untracked(|current| match current {
        Gesture::Box { start, base, .. } => Some(Gesture::Box {
            start: *start,
            pointer: Some(pointer),
            base: Rc::clone(base),
            multi,
            preview: next.clone(),
        }),
        _ => None,
    });

    if let Some(updated) = updated {
        gesture.set(updated);
    }

    if state.core.selection.get_untracked().nodes == next {
        return;
    }

    // Previews stay local: the controller learns the selection at commit, so
    // the echo can no longer fight the live preview.
    sync_selection(
        state.core.selection,
        &Selection {
            nodes: next,
            edges: BTreeSet::new(),
        },
    );
}

/// The root pan start: a viewport pan or a selection box.
///
/// A locked canvas never opens a pan: no live translation, no `MoveStart`.
/// A box starts on the pane. A drag that starts on a node that cannot drag
/// keeps panning the view, as it falls through to the canvas today.
pub(super) fn pan_start(state: &State) -> impl Fn(&PanEvent) + 'static {
    let state = state.clone();

    move |event: &PanEvent| {
        // A locked canvas never opens a pan: no live translation, no
        // `MoveStart`. The mirror stays at rest — a locked pan never
        // starts, and the mirror guard makes any stray platform write
        // harmless.
        if !input_allowed(state.core.interactive, state.core.interactive_prop) {
            rest_pan_values(&state);
            return;
        }

        state.gestures.root_ref.focus();

        let origin = Point {
            x: f64::from(event.origin.x.0) - state.gestures.page_origin.with(|origin| origin.x),
            y: f64::from(event.origin.y.0) - state.gestures.page_origin.with(|origin| origin.y),
        };
        let flow = state
            .viewport
            .viewport
            .get_untracked()
            .screen_to_flow(origin);

        // A second pointer while a box runs must not start a pan.
        if matches!(state.gestures.gesture.get_untracked(), Gesture::Box { .. }) {
            return;
        }

        // A box starts on the pane. A drag that starts on a node that
        // cannot drag keeps panning the view, as it falls through to the
        // canvas today.
        let selection_key = state.core.selection_key_code.get_untracked();
        let held = state.gestures.press_modifiers.with(|modifiers| *modifiers);
        let boxed = input_allowed(state.core.interactive, state.core.interactive_prop)
            && state.core.elements_selectable.get_untracked()
            && (state.core.selection_on_drag.get_untracked()
                || selection_modifier(held, selection_key.as_ref()))
            && !state.gestures.hub.point_on_node(flow)
            && !state.gestures.hub.point_on_handle(flow);

        if boxed {
            // A new box supersedes the running gesture: settle it first so
            // an announced pair stays balanced and no stale translation
            // feeds the box's auto-pan start, then recompute the flow in
            // the folded viewport.
            settle_running_gesture(&state, Some(origin));

            let viewport = state.viewport.viewport.get_untracked();
            let flow = viewport.screen_to_flow(origin);

            let press_multi = state.gestures.press_multi.with(|multi| *multi);
            state.gestures.box_start_x.set(px(flow.x));
            state.gestures.box_start_y.set(px(flow.y));
            state.gestures.gesture.set(Gesture::Box {
                start: flow,
                pointer: None,
                base: Rc::new(state.core.selection.get_untracked()),
                multi: press_multi,
                preview: BTreeSet::new(),
            });
            deferred_scope(
                state.core.cx,
                NshFlowViewEvent::SelectionStart(PaneEvent {
                    position: flow.into(),
                }),
            );
            // The settle above parked the pan mirror at rest, and a box never
            // writes it: the layers stay put while the marquee runs.
            (state.gestures.start_auto_pan)(AutoPanStart {
                value_x: state.viewport.gesture_x,
                value_y: state.viewport.gesture_y,
                origin,
                pan: state.core.auto_pan_on_selection.get_untracked(),
                connection: None,
            });
            return;
        }

        if !state.core.pan_on_drag.get_untracked() {
            // The gesture was claimed for the selection key; without the
            // key held it does nothing, and the view must not move. The
            // settle above parked the pan mirror at rest, and nothing here
            // writes it.
            return;
        }

        // A new gesture supersedes the running one: close it first so every
        // announced pair stays balanced.
        settle_running_gesture(&state, Some(origin));

        // Report the drag per frame, not only when it ends. The follow loop
        // mirrors the platform's offset into the layers while this pan owns
        // the drag. Presence is captured once here, at the gesture's start:
        // it is whole-event-type, so any handler for the component's events
        // keeps today's report stream, and no handler skips only the payloads.
        let generation = pairing(&state).open_pan(
            state.viewport.viewport.get_untracked(),
            Reports::of(state.core.cx),
        );
        follow_pan(&state, generation);
    }
}

/// The wheel: a pane scroll report plus a zoom or a pan.
///
/// An activation key gates the wheel: unset leaves the gesture always
/// available, set requires the named modifier on the event. A
/// Control-wheel is a trackpad pinch on some platforms, so it zooms even
/// when the wheel otherwise pans.
pub(super) fn wheel(state: &State) -> impl Fn(&WheelEvent) + 'static {
    let state = state.clone();

    move |event: &WheelEvent| {
        if !input_allowed(state.core.interactive, state.core.interactive_prop) {
            return;
        }

        let anchor = Point {
            x: f64::from(event.position.x.0),
            y: f64::from(event.position.y.0),
        };

        // An activation key gates the wheel: unset leaves the gesture
        // always available, set requires the named modifier on the event.
        let zooming = state
            .core
            .zoom_activation_key_code
            .get_untracked()
            .as_ref()
            .is_none_or(|spec| spec_matches(event.modifiers, spec));
        let panning = state
            .core
            .pan_activation_key_code
            .get_untracked()
            .as_ref()
            .is_none_or(|spec| spec_matches(event.modifiers, spec));

        // The wheel's effect depends only on props, modifiers, and gates —
        // not on the viewport — so the no-op check below can run before
        // anything is disturbed.
        let compute = |current: Viewport| -> Option<Viewport> {
            // A Control-wheel is a trackpad pinch on some platforms, so it
            // zooms even when the wheel otherwise pans.
            if event.modifiers.ctrl {
                if !state.core.zoom_on_pinch.get_untracked() || !zooming {
                    return None;
                }

                let target = wheel_zoom_target(current.zoom, event.delta, true);
                Some(current.zoomed_around(anchor, target, &state.core.limits))
            } else if state.core.pan_on_scroll.get_untracked() && panning {
                let (delta_x, delta_y) =
                    wheel_pan_delta(event.delta, state.core.pan_on_scroll_mode.get_untracked());
                let speed = state.core.pan_on_scroll_speed.get_untracked();

                Some(Viewport {
                    x: current.x - (delta_x / current.zoom) * speed,
                    y: current.y - (delta_y / current.zoom) * speed,
                    zoom: current.zoom,
                })
            } else if state.core.zoom_on_scroll.get_untracked() && zooming {
                let target = wheel_zoom_target(current.zoom, event.delta, false);
                Some(current.zoomed_around(anchor, target, &state.core.limits))
            } else {
                None
            }
        };

        let scrolled = state.viewport.viewport.get_untracked();

        if compute(scrolled).is_none_or(|next| !viewport_changed(scrolled, next)) {
            // The wheel cannot move the viewport, but it still scrolled over
            // the pane: report it, as every accepted wheel does, without
            // disturbing the running gesture.
            let wheel_points = event.delta.points(Points(16.0));
            deferred(
                &state.core.emit,
                NshFlowViewEvent::PaneScroll(PaneScrollEvent {
                    position: scrolled.screen_to_flow(anchor).into(),
                    delta: crate::bridge::Point {
                        x: f64::from(wheel_points.x.0),
                        y: f64::from(wheel_points.y.0),
                    },
                }),
            );
            return;
        }

        // Settle first: a folded auto-pan changes the committed viewport,
        // so the applied value below is computed from the post-fold state —
        // applying a pre-fold value would undo the fold and the content
        // would jump back. A wheel extends its own burst, so a running
        // wheel is left alone: settling it would end the burst the wheel
        // below is about to extend.
        if !matches!(
            state.gestures.gesture.get_untracked(),
            Gesture::Wheel { .. }
        ) {
            settle_running_gesture(&state, Some(anchor));
        }

        let current = state.viewport.viewport.get_untracked();
        let wheel_points = event.delta.points(Points(16.0));

        deferred(
            &state.core.emit,
            NshFlowViewEvent::PaneScroll(PaneScrollEvent {
                position: current.screen_to_flow(anchor).into(),
                delta: crate::bridge::Point {
                    x: f64::from(wheel_points.x.0),
                    y: f64::from(wheel_points.y.0),
                },
            }),
        );

        let Some(next) = compute(current) else {
            // The gates cannot change mid-handler; the pre-settle check
            // above already selected an effect.
            return;
        };

        if !viewport_changed(current, next) {
            return;
        }

        let final_viewport = (state.wiring.apply)(next);

        // One timer per wheel; only the newest generation reports the
        // end, so a stale timer ends quietly and its task ends with it.
        // Presence is captured once per burst: extending keeps the capture
        // the burst opened with.
        let moves = pairing(&state);
        let generation = moves.wheel_move(final_viewport, || Reports::of(state.core.cx));
        let target = state.viewport.viewport;

        set_timeout(WHEEL_END_DEBOUNCE, move || {
            moves.wheel_end(generation, target.get_untracked());
        });
    }
}

/// The pane press: edges, double-press zoom, or clearing the selection.
///
/// An armed click connection consumes the press before the pane sees it. A
/// handle claims its press before the node does. Only the pane's double
/// press zooms: a double press on a node or handle belongs to that element.
/// An edge under the pointer takes the press: it selects (or toggles with a
/// multi modifier) even on a double press, which only zooms over empty pane.
#[expect(clippy::too_many_lines, reason = "one match arm per press target")]
pub(super) fn pane_press(state: &State) -> impl Fn(&PressEvent) + 'static {
    let state = state.clone();

    move |event: &PressEvent| {
        if !input_allowed(state.core.interactive, state.core.interactive_prop) {
            return;
        }

        state.gestures.root_ref.focus();
        state.gestures.focused_node.set(None);
        state.gestures.focused_edge.set(None);
        state.gestures.focus_visible.set(false);
        // The pane takes the focus from the node under the pointer, so a
        // record the node's press left behind must not outlive it.
        state.gestures.pointer_focus.replace(None);

        let flow = state
            .viewport
            .viewport
            .get_untracked()
            .screen_to_flow(Point {
                x: f64::from(event.position.x.0),
                y: f64::from(event.position.y.0),
            });

        // An armed click connection consumes the press before the pane
        // sees it.
        let armed = state
            .gestures
            .hub
            .state()
            .get_untracked()
            .is_some_and(|active| active.click);
        state.gestures.hub.press_outside(flow);

        // A handle claims its press before the node does.
        if !armed && state.gestures.hub.point_on_handle(flow) {
            return;
        }

        // An armed click connection consumes the press before the pane
        // sees it (the handle check above already skipped its own claim).
        if armed {
            return;
        }

        // The joint resolution picks the topmost target by paint stacking.
        // A node keeps the press: its own view handles it. An edge wins only
        // where it paints above every node, which is exactly the case the
        // node view defers on (`press_owns_edge`), so one press acts once.
        // Per-item selectability wins over the view switch, so the
        // resolver runs even when the global gate is off.
        let hits = state.hit_tables();
        let target = hits.target(
            flow,
            edge_width(&state),
            EdgeHitGate::Press {
                global_selectable: state.core.elements_selectable.get_untracked(),
            },
        );

        if matches!(target, Some(CanvasTarget::Node(_))) {
            return;
        }

        // A container's resize control paints in the container band and
        // owns its press: where the joint resolution would claim an edge,
        // the control still claims its pan, so the pane must not also
        // select the edge (`on_container_resize_control` mirrors the drawn
        // controls' boxes and hit slop).
        if matches!(target, Some(CanvasTarget::Edge { .. }))
            && crate::components::resizer::on_container_resize_control(
                &state.core.resize.get_untracked(),
                &state.live_placed.get_untracked(),
                &state.core.selection.get_untracked(),
                flow,
            )
        {
            return;
        }

        // An edge under the pointer takes the press: it selects (or
        // toggles with a multi modifier) even on a double press, which
        // only zooms over empty pane.
        if let Some(CanvasTarget::Edge { id, .. }) = target {
            let edge_id = id.to_owned();
            if let Some(payload) = edge_payload(&state, &state.core.edges.get_untracked(), &edge_id)
            {
                let mut events = vec![NshFlowViewEvent::EdgeClick(EdgePointerEvent {
                    edge: payload.clone(),
                })];

                if event.clicks == 2 {
                    events.push(NshFlowViewEvent::EdgeDoubleClick(EdgePointerEvent {
                        edge: payload,
                    }));
                }

                deferred_seq(&state.core.emit, events);
            }

            // A press on the line focuses the edge's focus stop, as a press
            // on a node focuses the node: Tab then continues from this edge.
            // The pointer focus record keeps it silent (selection reports)
            // and without a focus ring (`focus_visible`).
            if let Some(stop_ref) = state.gestures.edge_refs.borrow().get(&edge_id).copied() {
                state.gestures.pointer_focus.replace(Some(edge_id.clone()));
                stop_ref.focus();
            }

            let multi = multi_modifier(
                event.modifiers,
                state.core.multi_selection_key_code.get_untracked().as_ref(),
            );
            let current = state.core.selection.get_untracked();
            let next = if multi {
                toggle_id(current.edges, edge_id)
            } else {
                BTreeSet::from([edge_id])
            };

            if !matches!(state.gestures.gesture.get_untracked(), Gesture::Box { .. }) {
                apply_selection(
                    state.core.controller.as_ref(),
                    state.core.selection,
                    &Selection {
                        nodes: BTreeSet::new(),
                        edges: next,
                    },
                );
            }

            return;
        }

        if event.clicks == 2 {
            if state.core.zoom_on_double_click.get_untracked() {
                let current = state.viewport.viewport.get_untracked();
                (state.wiring.apply_animated)(current.zoomed_around(
                    Point {
                        x: f64::from(event.position.x.0),
                        y: f64::from(event.position.y.0),
                    },
                    current.zoom * 2.0,
                    &state.core.limits,
                ));
            }

            return;
        }

        // On empty pane, a press clears the selection; a box gesture
        // keeps its own committed result.
        if state.core.elements_selectable.get_untracked()
            && !matches!(state.gestures.gesture.get_untracked(), Gesture::Box { .. })
        {
            apply_selection(
                state.core.controller.as_ref(),
                state.core.selection,
                &Selection::default(),
            );
        }

        state.core.cx.emit(NshFlowViewEvent::PanePress(PaneEvent {
            position: flow.into(),
        }));
    }
}

/// The flow point a mouse event is at, in canvas coordinates.
fn mouse_flow(state: &State, event: &MouseEvent) -> Point {
    state
        .viewport
        .viewport
        .get_untracked()
        .screen_to_flow(Point {
            x: f64::from(event.position.x.0),
            y: f64::from(event.position.y.0),
        })
}

/// The index of the edge under `flow` for a hover, if any: a node the edge
/// does not paint above wins, and a hover skips the selectable gates a press
/// applies.
///
/// `previous` is the edge hovered before this move: it keeps the hover while
/// it still hits and stacks above the node under the pointer. The node
/// lookup runs once for both that re-test and the full scan.
fn hover_edge_hit(state: &State, flow: Point, width: f64, previous: Option<&str>) -> Option<usize> {
    let previous = previous.and_then(|id| state.edges_by_id.get_untracked().get(id).copied());

    state.hit_tables().hover_edge(flow, width, previous)
}

/// The interaction width for edge hit-testing.
pub(super) fn edge_width(state: &State) -> f64 {
    usable_width(
        state.core.edge_interaction_width.get_untracked(),
        DEFAULT_EDGE_INTERACTION_WIDTH,
    )
}

/// Whether an edge paints above every node at `flow` for a press: the node
/// view then defers to the pane's joint resolution.
pub(super) fn press_owns_edge(state: &State, flow: Point, global_selectable: bool) -> bool {
    state
        .hit_tables()
        .edge_owns_press(flow, edge_width(state), global_selectable)
}

/// The edge with `id` in the payload list, carrying the live selection flag.
///
/// The payload list is geometry state; the selected flag is snapshotted from
/// the selection signal when an event needs the full edge.
fn edge_payload(
    state: &State,
    edges: &[crate::bridge::EdgeRender],
    id: &str,
) -> Option<crate::bridge::EdgeRender> {
    let selected = state.core.selection.get_untracked();

    state
        .edges_by_id
        .get_untracked()
        .get(id)
        .and_then(|&index| edges.get(index))
        .map(|edge| edge_snapshot(&selected, edge))
}

/// The viewport a secondary-button pan shows for a pointer `delta`.
fn right_pan_viewport(start: Viewport, delta: Point) -> Viewport {
    Viewport {
        x: start.x + delta.x,
        y: start.y + delta.y,
        zoom: start.zoom,
    }
}

/// Starts or continues the manual secondary-button pan.
///
/// There is no mouse capture, so the pan follows the pointer only while it
/// stays over the canvas; moves past its edge stop arriving, the known limit.
#[expect(
    clippy::too_many_lines,
    reason = "one block per right-pan stage: arm, gate, track, threshold, report"
)]
fn right_button_move(state: &State, event: &MouseEvent) {
    if event.pressed_button != Some(MouseButton::Right) {
        return;
    }

    if !state.core.pan_on_drag.get_untracked() {
        cancel_right_pan(state);
        return;
    }

    if !input_allowed(state.core.interactive, state.core.interactive_prop) {
        end_right_pan(state);
        return;
    }

    let point = Point {
        x: f64::from(event.position.x.0),
        y: f64::from(event.position.y.0),
    };
    let gesture = state.gestures.gesture;
    let clock = Rc::clone(&state.gestures.generation);

    // A right press claims the pointer: settle whatever runs first — a
    // marquee commits where the press lands instead of leaking its
    // auto-pan loop — then arm the right lifecycle, preserving nothing
    // but a fresh menu generation. The viewport and flow below are read
    // after the settle, so a folded auto-pan cannot leave them describing
    // the pre-fold state.
    if !matches!(gesture.get_untracked(), Gesture::RightPan { .. }) {
        settle_running_gesture(state, Some(point));
        let next = clock.get().wrapping_add(1);
        clock.set(next);
        gesture.set(Gesture::RightPan {
            pan: None,
            blocked: false,
            menu_generation: next,
        });
    }

    let viewport = state.viewport.viewport.get_untracked();
    let flow = viewport.screen_to_flow(point);

    if gesture.with_untracked(|current| matches!(current, Gesture::RightPan { blocked: true, .. }))
    {
        return;
    }

    let armed = gesture.with_untracked(|current| match current {
        Gesture::RightPan { pan, .. } => pan.as_ref().copied(),
        _ => None,
    });

    if armed.is_none() {
        // The platform has no press event for the secondary button, so a
        // move over a node, a handle or an edge must not start the pan.
        let on_edge = state.core.edges.with(|edges| {
            let routed = state.routed_edges.get_untracked();
            let visibility = state.edge_visibility.get_untracked();
            let z = state.paint_z.get_untracked();

            edge_at_flow_point(
                edges,
                &routed,
                &visibility,
                &z,
                state.core.z_index_mode.get_untracked(),
                flow,
                edge_width(state),
                EdgeHitGate::Press {
                    global_selectable: state.core.elements_selectable.get_untracked(),
                },
            )
            .is_some()
        });

        if state.gestures.hub.point_on_node(flow)
            || state.gestures.hub.point_on_handle(flow)
            || on_edge
        {
            update_right_pan(gesture, |current| {
                if let Gesture::RightPan { blocked, .. } = current {
                    *blocked = true;
                }
            });

            return;
        }

        update_right_pan(gesture, |current| {
            if let Gesture::RightPan { pan, .. } = current {
                *pan = Some(RightPan {
                    start: point,
                    viewport,
                    flow,
                    tracking: false,
                    moved: false,
                    started: false,
                    // Captured once when the pan is armed: the per-move
                    // reports below read it off the pan.
                    reports: Reports::of(state.core.cx),
                });
            }
        });
    }

    let pan = gesture
        .with_untracked(|current| match current {
            Gesture::RightPan { pan, .. } => pan.as_ref().copied(),
            _ => None,
        })
        .expect("a right pan is armed over empty pane");

    if !pan.tracking {
        let next = clock.get().wrapping_add(1);
        clock.set(next);
        update_right_pan(gesture, |current| {
            if let Gesture::RightPan {
                pan,
                menu_generation,
                ..
            } = current
            {
                if let Some(pan) = pan.as_mut() {
                    pan.tracking = true;
                }
                *menu_generation = next;
            }
        });
    }

    let delta = Point {
        x: point.x - pan.start.x,
        y: point.y - pan.start.y,
    };
    let threshold = state.core.pane_drag_threshold.get_untracked().max(0.0);
    let distance = delta.x.hypot(delta.y);
    let moved = pan.moved || (distance > 0.0 && distance >= threshold);

    if moved && !pan.moved {
        update_right_pan(gesture, |current| {
            if let Gesture::RightPan { pan: Some(pan), .. } = current {
                pan.tracking = true;
                pan.moved = true;
            }
        });
    }

    let pair = pairing(state);

    if moved && !pan.started {
        pair.right_begin(state.viewport.viewport.get_untracked());
    }

    if !moved {
        return;
    }

    let next = (state.wiring.apply)(right_pan_viewport(pan.viewport, delta));
    pair.report(next);
}

/// Ends a manual right pan without a release (a lock or a leave).
fn end_right_pan(state: &State) {
    cancel_right_pan(state);
}

/// Ends a right pan held by a lock or a leave, answering its start.
///
/// The pan ends if it started, then the lifecycle collapses straight to
/// idle: the hit-test gate is released with it, and a pending deferred
/// menu dies on the variant mismatch. Menu suppression lives apart in
/// `menu_suppressed`, so it rides out the collapse. An absent right
/// gesture stays a no-op.
pub(super) fn cancel_right_pan(state: &State) {
    let armed = state
        .gestures
        .gesture
        .with_untracked(|current| matches!(current, Gesture::RightPan { pan: Some(_), .. }));

    if !armed {
        return;
    }

    pairing(state).right_end(state.viewport.viewport.get_untracked());
    state.gestures.gesture.set(Gesture::Idle);
}

/// Ends the secondary gesture on release, or reports its deferred menu.
pub(super) fn right_button_up(state: &State) -> impl Fn(&MouseEvent) + 'static {
    let state = state.clone();

    move |event: &MouseEvent| {
        if event.button != Some(MouseButton::Right) {
            return;
        }

        let gesture = state.gestures.gesture;

        if !matches!(gesture.get_untracked(), Gesture::RightPan { .. }) {
            return;
        }

        // The release reopens the hit-test gate; the pan itself is answered
        // below.
        update_right_pan(gesture, |current| {
            if let Gesture::RightPan { blocked, .. } = current {
                *blocked = false;
            }
        });

        let started = gesture.with_untracked(|current| {
            matches!(
                current,
                Gesture::RightPan { pan: Some(pan), .. } if pan.started
            )
        });
        let flow = gesture.with_untracked(|current| match current {
            Gesture::RightPan { pan, .. } => pan.as_ref().map(|pan| pan.flow),
            _ => None,
        });

        if started {
            pairing(&state).right_end(state.viewport.viewport.get_untracked());

            // Some platforms report the context menu on release: a drag must
            // not open one. The suppression lives apart from the gesture, and
            // a timer clears it once it lapses.
            arm_suppression(&state);
            return;
        }

        let Some(flow) = flow else {
            // Nothing was ever armed: collapse a quiet claim back to idle.
            collapse_quiet_right_pan(gesture);
            return;
        };

        // A press that never became a drag is a context menu; release is the
        // point it can no longer become one, and a platform that repeats the
        // release as its own menu event must not open a second one.
        update_right_pan(gesture, |current| {
            if let Gesture::RightPan { pan, blocked, .. } = current {
                *pan = None;
                *blocked = false;
            }
        });

        super::overlays::emit_pane_context_menu(&state, flow);

        arm_suppression(&state);
    }
}

/// Reports the non-primary click: the pane, a node or an edge it landed on.
///
/// The platform sends it after the button's mouse up, and only when no
/// action (a context menu, back navigation) took the press, so this handler
/// never duplicates those. A locked canvas reports nothing, like every
/// pointer handler. The target follows the context menu's precedence: the
/// topmost node, then the nearest painted edge, then the pane. The reported
/// position is the flow point under the pointer, read from the committed
/// viewport.
pub(super) fn aux_click(state: &State) -> impl Fn(&nsh_core::AuxClickEvent) + 'static {
    let state = state.clone();

    move |event: &nsh_core::AuxClickEvent| {
        if !input_allowed(state.core.interactive, state.core.interactive_prop) {
            return;
        }

        let screen = Point {
            x: f64::from(event.position.x.0),
            y: f64::from(event.position.y.0),
        };

        // Settle first: a folded auto-pan or damped wheel changes the
        // committed viewport, so the hit test and reported point below must
        // read post-fold state, like the context menu does.
        settle_running_gesture(&state, Some(screen));
        let flow = state
            .viewport
            .viewport
            .get_untracked()
            .screen_to_flow(screen);
        let (button, native_button) = AuxClickButton::from_native(event.button);

        let nodes = state.core.nodes.get_untracked();
        let hits = state.hit_tables();
        // One joint resolution: the topmost node or edge by paint stacking,
        // so the reported target is the one the pointer sees.
        let target = hits.target(
            flow,
            edge_width(&state),
            EdgeHitGate::Press {
                global_selectable: state.core.elements_selectable.get_untracked(),
            },
        );

        let (node, edge) = match target {
            Some(CanvasTarget::Node(hit)) => {
                let Some(node) = nodes.iter().find(|node| node.id == hit.payload.id) else {
                    // A placed node without a payload cannot be reported; the
                    // same inconsistent state drops the context menu.
                    return;
                };

                let selected = state.core.selection.get_untracked();

                (Some(node_snapshot(&selected, node)), None)
            }
            Some(CanvasTarget::Edge { id, .. }) => {
                let edges = state.core.edges.get_untracked();

                (None, edge_payload(&state, &edges, id))
            }
            None => (None, None),
        };

        deferred(
            &state.core.emit,
            NshFlowViewEvent::AuxClick(AuxClickEvent {
                button,
                native_button,
                position: flow.into(),
                node,
                edge,
            }),
        );
    }
}

/// Records the pointer's current modifiers for the pane cursor.
///
/// macOS re-dispatches mouse-move while the pointer rests on a modifier
/// change, so holding the selection key flips the cursor without moving;
/// other platforms pick the change up on the next mouse event or press.
/// The write is skipped when nothing changed, so a plain move never
/// reruns the cursor binding.
fn track_pointer_modifiers(state: &State, modifiers: Modifiers) {
    let pointer_modifiers = state.gestures.pointer_modifiers;

    if pointer_modifiers.get_untracked() != modifiers {
        pointer_modifiers.set(modifiers);
    }
}

/// The pointer entered the pane.
pub(super) fn pane_mouse_enter(state: &State) -> impl Fn(&MouseEvent) + 'static {
    let state = state.clone();

    move |event: &MouseEvent| {
        track_pointer_modifiers(&state, event.modifiers);

        let flow = mouse_flow(&state, event);
        deferred(
            &state.core.emit,
            NshFlowViewEvent::PaneMouseEnter(PaneEvent {
                position: flow.into(),
            }),
        );
    }
}

/// The pointer left the pane; an edge it was over reports its leave first,
/// as the edge is inside the pane.
pub(super) fn pane_mouse_leave(state: &State) -> impl Fn(&MouseEvent) + 'static {
    let state = state.clone();

    move |event: &MouseEvent| {
        // The pointer left: forget its modifiers until it re-enters.
        track_pointer_modifiers(&state, Modifiers::default());

        // No capture: a drag that leaves the canvas ends at its edge instead
        // of waiting for a release the view will not hear.
        let right_panning = state
            .gestures
            .gesture
            .with_untracked(|current| matches!(current, Gesture::RightPan { pan: Some(_), .. }));

        if right_panning {
            end_right_pan(&state);
        }

        // A primary pan settles where the pointer left: its live viewport
        // commits once and its pair ends, so further travel over the sidebar
        // never moves the canvas and the later release only cleans up.
        settle_pan_at_leave(&state);

        let flow = mouse_flow(&state, event);
        let mut events = Vec::new();

        let left = state.core.hovered_edge.get_untracked();

        if left.is_some() {
            state.core.hovered_edge.set(None);
        }

        if let Some(id) = left {
            let edges = state.core.edges.get_untracked();
            if let Some(edge) = edge_payload(&state, &edges, &id) {
                events.push(NshFlowViewEvent::EdgeMouseLeave(EdgePointerEvent { edge }));
            }
        }

        events.push(NshFlowViewEvent::PaneMouseLeave(PaneEvent {
            position: flow.into(),
        }));
        deferred_seq(&state.core.emit, events);
    }
}

/// The pointer moved over the pane; the edge under it reports enter, move
/// and leave as it comes and goes, before the pane's own move.
pub(super) fn pane_mouse_move(state: &State) -> impl Fn(&MouseEvent) + 'static {
    let state = state.clone();

    move |event: &MouseEvent| {
        track_pointer_modifiers(&state, event.modifiers);

        right_button_move(&state, event);
        preview_box_selection(&state, event);

        let flow = mouse_flow(&state, event);
        let edges = state.core.edges.get_untracked();
        let width = edge_width(&state);
        let previous = state.core.hovered_edge.get_untracked();

        // The common case is the pointer staying on the same edge: re-test
        // that one route before scanning every edge. Sticky by design: the
        // hovered edge keeps the hover while the pointer stays within its
        // width, so overlapping strokes do not flicker. The node under the
        // pointer is resolved once for both attempts.
        let next = hover_edge_hit(&state, flow, width, previous.as_deref())
            .map(|index| edges[index].id.clone());

        let mut events = Vec::new();

        let next_edge = next
            .as_deref()
            .and_then(|id| edge_payload(&state, &edges, id));

        if previous != next {
            if let Some(edge) = previous
                .as_deref()
                .and_then(|id| edge_payload(&state, &edges, id))
            {
                events.push(NshFlowViewEvent::EdgeMouseLeave(EdgePointerEvent { edge }));
            }

            if let Some(edge) = &next_edge {
                events.push(NshFlowViewEvent::EdgeMouseEnter(EdgePointerEvent {
                    edge: edge.clone(),
                }));
            }

            state.core.hovered_edge.set(next);
        }

        if let Some(edge) = next_edge {
            events.push(NshFlowViewEvent::EdgeMouseMove(EdgePointerEvent { edge }));
        }

        // The edge is inside the pane, so its events come before the pane's.
        events.push(NshFlowViewEvent::PaneMouseMove(PaneEvent {
            position: flow.into(),
        }));
        deferred_seq(&state.core.emit, events);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_right_pan_moves_the_viewport_by_the_pointer_delta() {
        let start = Viewport {
            x: 10.0,
            y: 20.0,
            zoom: 1.5,
        };

        let next = right_pan_viewport(start, Point { x: 30.0, y: -5.0 });

        assert_eq!(
            next,
            Viewport {
                x: 40.0,
                y: 15.0,
                zoom: 1.5,
            },
            "the content stays under the cursor and the zoom does not change",
        );
    }
}
