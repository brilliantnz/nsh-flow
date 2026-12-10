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

use nsh_core::keymap::Keystroke;
use nsh_core::platform::Os;
use nsh_core::prelude::*;

use crate::bridge::{EdgePointerEvent, Extent, MoveEvent, PaneEvent, PaneScrollEvent};
use crate::components::geom::px;
use crate::core::select::{nodes_in_box, rect_from_points};
use crate::core::viewport::{Point, Viewport};

use super::super::delete::{DeleteGuard, delete_set, request_delete};
use super::super::drag::MoveTarget;
use super::super::emit::{deferred, deferred_scope, deferred_seq};
use super::super::hit::{EdgeHitGate, edge_at_flow_point, node_at_flow_point};
use super::super::input::{multi_modifier, selection_modifier, spec_matches};
use super::super::selection::{
    apply_selection, box_selection, render_core_nodes, resolve_box_multi, selected_edge_ids,
    toggle_id,
};
use super::super::viewport_ops::wheel_pan_delta;
use super::super::{
    AutoPanStart, BoxGesture, DEFAULT_EDGE_INTERACTION_WIDTH, NshFlowViewEvent, WHEEL_END_DEBOUNCE,
    input_allowed, viewport_changed, wheel_zoom_target,
};
use super::State;
use super::gestures::RightPan;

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
        input_allowed(interactive, interactive_prop)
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
    let multi_selection_key_code = state.core.multi_selection_key_code;

    move |event: &PressEvent| {
        press_modifiers.replace(event.modifiers);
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
    let Some(spec) = state.core.delete_key_code.get() else {
        return;
    };
    let key_controller = state.core.controller.clone();
    let key_emit = Rc::clone(&state.core.emit);
    let delete_defaults = state.gestures.default_edge_options.clone();
    let nodes = state.core.nodes;
    let edges = state.core.edges;
    let selected_ids = state.core.selected_ids;
    let before_delete = state.core.before_delete;
    let deletion_announced = state.gestures.deletion_announced;
    let disable_keyboard_a11y = state.core.disable_keyboard_a11y;
    let aria = state.core.aria;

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
    // bind instead of panicking the view, and register each once.
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let keys: Vec<String> = keys
        .into_iter()
        .filter(|key| seen.insert(key.clone()))
        .filter(|key| {
            let Ok(stroke) = Keystroke::parse(key, os()) else {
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
                &nodes.get_untracked(),
                &edges.get_untracked(),
                &selected_ids.get_untracked(),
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
                selected_ids,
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
}

/// Registers the arrow keys.
///
/// The arrow keys move the selection: five flow points, four times that
/// with Shift, and one grid cell per press when snapping. A text field
/// keeps its own arrows (the platform's key guard).
pub(super) fn register_arrows(state: &State) {
    if state.core.disable_keyboard_a11y.get() {
        return;
    }

    let arrows = [
        ("up", 0.0, -5.0, "up"),
        ("down", 0.0, 5.0, "down"),
        ("left", -5.0, 0.0, "left"),
        ("right", 5.0, 0.0, "right"),
    ];
    let move_snap = state.core.props.snap_to_grid;
    let move_draggable = state.core.props.nodes_draggable;
    let move_grid = state.core.props.snap_grid;
    let move_extent = state.core.props.node_extent;
    let move_origin = state.core.node_origin;
    let move_controller = state.core.controller.clone();
    let move_aria = state.core.aria;
    let nodes = state.core.nodes;
    let selected_ids = state.core.selected_ids;
    let drag_state = state.gestures.drag_state;
    let box_gesture = state.gestures.box_gesture;
    let disable_keyboard_a11y = state.core.disable_keyboard_a11y;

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
                    if drag_state.get_untracked().is_some() || box_gesture.get_untracked().is_some()
                    {
                        return;
                    }

                    let target = MoveTarget {
                        controller: move_controller.clone(),
                        nodes,
                        node_origin: move_origin,
                        selection: selected_ids,
                        draggable: move_draggable.get_untracked(),
                        snap: move_snap.get_untracked(),
                        grid: move_grid.get_untracked(),
                        extent: move_extent.get_untracked().and_then(Extent::rect),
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

    let Some(boxed) = state.gestures.box_gesture.get_untracked() else {
        return;
    };

    let multi = resolve_box_multi(
        state.gestures.press_multi.with(|multi| *multi),
        Some(event.modifiers),
        state.core.multi_selection_key_code.get_untracked().as_ref(),
    );
    if state.gestures.box_multi.with(|current| *current) != multi {
        state.gestures.box_multi.replace(multi);
    }

    // The live viewport includes the auto-pan a box folds in at its end, so
    // the free corner stays under the pointer while the start follows the
    // content.
    let viewport = state.viewport.viewport.get_untracked();
    let auto = state.viewport.auto_shift.get();
    let zoom = if viewport.zoom.is_finite() && viewport.zoom > 0.0 {
        viewport.zoom
    } else {
        1.0
    };
    let flow = viewport.screen_to_flow(Point {
        x: f64::from(event.position.x.0),
        y: f64::from(event.position.y.0),
    });
    let flow = Point {
        x: flow.x - auto.x / zoom,
        y: flow.y - auto.y / zoom,
    };
    let rect = rect_from_points(boxed.start, flow);
    state.gestures.box_pointer.set(Some(Point {
        x: f64::from(event.position.x.0),
        y: f64::from(event.position.y.0),
    }));
    let core = render_core_nodes(
        &state.core.placed.get_untracked(),
        state.core.elements_selectable.get_untracked(),
    );
    let mode = state.core.selection_mode.get_untracked().into();
    let covered: BTreeSet<String> = nodes_in_box(&core, rect, Point::default(), mode)
        .into_iter()
        .map(|node| node.id.clone())
        .collect();
    let base = state.gestures.box_base.with(|base| base.clone());
    let next = box_selection(&base, covered, multi);

    if state.gestures.box_preview.with(|preview| *preview == next) {
        return;
    }

    state.gestures.box_preview.replace(next.clone());
    if state.core.selected_ids.get_untracked() == next {
        return;
    }

    apply_selection(
        state.core.controller.as_ref(),
        state.core.nodes,
        state.core.edges,
        state.core.selected_ids,
        next,
        &BTreeSet::new(),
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
        // `MoveStart`.
        if !input_allowed(state.core.interactive, state.core.interactive_prop) {
            state.viewport.gesture_gate.set(0.0);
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
        if state.gestures.box_gesture.get_untracked().is_some() {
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
            && state.gestures.box_gesture.get_untracked().is_none()
            && !state.gestures.hub.point_on_node(flow)
            && !state.gestures.hub.point_on_handle(flow);

        if boxed {
            let press_multi = state.gestures.press_multi.with(|multi| *multi);
            state.gestures.box_start_x.set(px(flow.x));
            state.gestures.box_start_y.set(px(flow.y));
            state
                .gestures
                .box_base
                .replace(state.core.selected_ids.get_untracked());
            state
                .gestures
                .box_base_edges
                .replace(selected_edge_ids(&state.core.edges.get_untracked()));
            state.gestures.box_multi.replace(press_multi);
            state.gestures.box_preview.replace(BTreeSet::new());
            state
                .gestures
                .box_gesture
                .set(Some(BoxGesture { start: flow }));
            deferred_scope(
                state.core.cx,
                NshFlowViewEvent::SelectionStart(PaneEvent { position: flow }),
            );
            state.viewport.gesture_gate.set(0.0);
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
            // key held it does nothing, and the view must not move.
            state.viewport.gesture_gate.set(0.0);
            return;
        }

        state.viewport.gesture_gate.set(1.0);
        state.gestures.pan_open.replace(true);
        state.core.cx.emit(NshFlowViewEvent::MoveStart(MoveEvent {
            viewport: state.viewport.viewport.get_untracked(),
        }));
        // Report the drag per frame, not only when it ends.
        super::gestures::follow_pan(&state);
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

        let current = state.viewport.viewport.get_untracked();
        let anchor = Point {
            x: f64::from(event.position.x.0),
            y: f64::from(event.position.y.0),
        };
        let wheel_points = event.delta.points(Points(16.0));

        deferred(
            &state.core.emit,
            NshFlowViewEvent::PaneScroll(PaneScrollEvent {
                position: current.screen_to_flow(anchor),
                delta: Point {
                    x: f64::from(wheel_points.x.0),
                    y: f64::from(wheel_points.y.0),
                },
            }),
        );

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

        // A Control-wheel is a trackpad pinch on some platforms, so it
        // zooms even when the wheel otherwise pans.
        let next = if event.modifiers.ctrl {
            if !state.core.zoom_on_pinch.get_untracked() || !zooming {
                return;
            }

            let target = wheel_zoom_target(current.zoom, event.delta, true, os() == Os::MacOs);
            current.zoomed_around(anchor, target, &state.core.limits)
        } else if state.core.pan_on_scroll.get_untracked() && panning {
            let (delta_x, delta_y) =
                wheel_pan_delta(event.delta, state.core.pan_on_scroll_mode.get_untracked());
            let speed = state.core.pan_on_scroll_speed.get_untracked();

            Viewport {
                x: current.x - (delta_x / current.zoom) * speed,
                y: current.y - (delta_y / current.zoom) * speed,
                zoom: current.zoom,
            }
        } else if state.core.zoom_on_scroll.get_untracked() && zooming {
            let target = wheel_zoom_target(current.zoom, event.delta, false, os() == Os::MacOs);
            current.zoomed_around(anchor, target, &state.core.limits)
        } else {
            return;
        };

        if !viewport_changed(current, next) {
            return;
        }

        let final_viewport = (state.wiring.apply)(next);
        let event = MoveEvent {
            viewport: final_viewport,
        };

        if !state.core.wheel_active.replace(true) {
            state
                .core
                .cx
                .emit(NshFlowViewEvent::MoveStart(event.clone()));
        }

        state.core.cx.emit(NshFlowViewEvent::Move(event));

        // One timer per wheel; only the newest generation reports the
        // end, so a stale timer ends quietly and its task ends with it.
        let generation = state.core.wheel_burst.get() + 1;
        state.core.wheel_burst.replace(generation);
        let burst = state.core.wheel_burst;
        let active = state.core.wheel_active;
        let target = state.viewport.viewport;
        let emit = Rc::clone(&state.core.emit);

        set_timeout(WHEEL_END_DEBOUNCE, move || {
            if burst.get() != generation {
                return;
            }

            active.replace(false);
            emit(NshFlowViewEvent::MoveEnd(MoveEvent {
                viewport: target.get_untracked(),
            }));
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

        // Only the pane's double press zooms: a double press on a node
        // or handle belongs to that element.
        if armed || state.gestures.hub.point_on_node(flow) {
            return;
        }

        // An edge under the pointer takes the press: it selects (or
        // toggles with a multi modifier) even on a double press, which
        // only zooms over empty pane.
        // Per-item selectability wins over the view switch, so the
        // resolver runs even when the global gate is off.
        let width = edge_width(&state);
        // Borrow the payloads: a deep clone of every node and edge belongs to
        // no pointer move, let alone each of four hit-test call sites.
        let hit_edge = state.core.placed.with(|placed| {
            state.core.edges.with(|edges| {
                edge_at_flow_point(
                    placed,
                    edges,
                    state.gestures.hub.registry(),
                    state.gestures.default_edge_options.as_ref(),
                    flow,
                    width,
                    EdgeHitGate::Press {
                        global_selectable: state.core.elements_selectable.get_untracked(),
                    },
                )
            })
        });

        if let Some(edge_id) = hit_edge {
            if let Some(payload) = state
                .core
                .edges
                .with(|edges| edges.iter().find(|edge| edge.id == edge_id).cloned())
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

            let multi = multi_modifier(
                event.modifiers,
                state.core.multi_selection_key_code.get_untracked().as_ref(),
            );
            let current: BTreeSet<String> = state
                .core
                .edges
                .with_untracked(|edges| selected_edge_ids(edges));
            let next = if multi {
                toggle_id(current, edge_id)
            } else {
                BTreeSet::from([edge_id])
            };

            if state.gestures.box_gesture.get_untracked().is_none() {
                apply_selection(
                    state.core.controller.as_ref(),
                    state.core.nodes,
                    state.core.edges,
                    state.core.selected_ids,
                    BTreeSet::new(),
                    &next,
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
            && state.gestures.box_gesture.get_untracked().is_none()
        {
            apply_selection(
                state.core.controller.as_ref(),
                state.core.nodes,
                state.core.edges,
                state.core.selected_ids,
                BTreeSet::new(),
                &BTreeSet::new(),
            );
        }

        state
            .core
            .cx
            .emit(NshFlowViewEvent::PanePress(PaneEvent { position: flow }));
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

/// The id of the edge under `flow`, if any: a node over it wins, and a
/// hover skips the selectable gates a press applies.
fn edge_hit(
    state: &State,
    placed: &crate::components::flow_view::placement::PlacedNodes,
    edges: &[crate::bridge::EdgeRender],
    flow: Point,
    width: f64,
) -> Option<String> {
    if node_at_flow_point(placed, flow).is_some() {
        return None;
    }

    edge_at_flow_point(
        placed,
        edges,
        state.gestures.hub.registry(),
        state.gestures.default_edge_options.as_ref(),
        flow,
        width,
        EdgeHitGate::Hover,
    )
}

/// The interaction width for edge hit-testing.
fn edge_width(state: &State) -> f64 {
    state
        .core
        .edge_interaction_width
        .get_untracked()
        .filter(|width| width.is_finite() && *width >= 0.0)
        .unwrap_or(DEFAULT_EDGE_INTERACTION_WIDTH)
}

/// The edge with `id` in the payload list.
fn edge_payload(
    edges: &[crate::bridge::EdgeRender],
    id: &str,
) -> Option<crate::bridge::EdgeRender> {
    edges.iter().find(|edge| edge.id == id).cloned()
}

/// How long a finished right drag suppresses a context menu some platforms
/// report on release.
const RIGHT_MENU_SUPPRESS: std::time::Duration = std::time::Duration::from_millis(250);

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

    if state.gestures.right_blocked.with(|blocked| *blocked) {
        return;
    }

    let point = Point {
        x: f64::from(event.position.x.0),
        y: f64::from(event.position.y.0),
    };
    let viewport = state.viewport.viewport.get_untracked();
    let flow = viewport.screen_to_flow(point);
    let pan = if let Some(pan) = state.gestures.right_pan.with(|pan| *pan) {
        pan
    } else {
        // The platform has no press event for the secondary button, so a
        // move over a node, a handle or an edge must not start the pan.
        let on_edge = state.core.placed.with(|placed| {
            state.core.edges.with(|edges| {
                edge_at_flow_point(
                    placed,
                    edges,
                    state.gestures.hub.registry(),
                    state.gestures.default_edge_options.as_ref(),
                    flow,
                    edge_width(state),
                    EdgeHitGate::Press {
                        global_selectable: state.core.elements_selectable.get_untracked(),
                    },
                )
                .is_some()
            })
        });

        if state.gestures.hub.point_on_node(flow)
            || state.gestures.hub.point_on_handle(flow)
            || on_edge
        {
            state.gestures.right_blocked.replace(true);
            return;
        }

        RightPan {
            start: point,
            viewport,
            flow,
            tracking: false,
            moved: false,
            started: false,
        }
    };

    if !pan.tracking {
        let generation = state.gestures.right_menu_generation.get().wrapping_add(1);
        state.gestures.right_menu_generation.replace(generation);
    }

    let delta = Point {
        x: point.x - pan.start.x,
        y: point.y - pan.start.y,
    };
    let threshold = state.core.pane_drag_threshold.get_untracked().max(0.0);
    let distance = delta.x.hypot(delta.y);
    let moved = pan.moved || (distance > 0.0 && distance >= threshold);
    let started = pan.started || moved;

    if started && !pan.started {
        state.core.cx.emit(NshFlowViewEvent::MoveStart(MoveEvent {
            viewport: state.viewport.viewport.get_untracked(),
        }));
    }

    state.gestures.right_pan.replace(Some(RightPan {
        tracking: true,
        moved,
        started,
        ..pan
    }));

    if !moved {
        return;
    }

    let next = (state.wiring.apply)(right_pan_viewport(pan.viewport, delta));
    state
        .core
        .cx
        .emit(NshFlowViewEvent::Move(MoveEvent { viewport: next }));
}

/// Ends a manual right pan without a release (a lock or a leave).
fn end_right_pan(state: &State) {
    cancel_right_pan(state);
}

/// Ends a right pan held by a lock or a leave, answering its start.
pub(super) fn cancel_right_pan(state: &State) {
    let gestures = &state.gestures;
    let Some(pan) = gestures.right_pan.replace(None) else {
        return;
    };

    gestures
        .right_menu_generation
        .replace(gestures.right_menu_generation.get().wrapping_add(1));
    gestures.right_blocked.replace(false);

    if pan.started {
        state.core.cx.emit(NshFlowViewEvent::MoveEnd(MoveEvent {
            viewport: state.viewport.viewport.get_untracked(),
        }));
    }
}

/// Ends the secondary gesture on release, or reports its deferred menu.
pub(super) fn right_button_up(state: &State) -> impl Fn(&MouseEvent) + 'static {
    let state = state.clone();

    move |event: &MouseEvent| {
        if event.button != Some(MouseButton::Right) {
            return;
        }

        state.gestures.right_blocked.replace(false);
        let Some(pan) = state.gestures.right_pan.replace(None) else {
            return;
        };

        if pan.started {
            state.core.cx.emit(NshFlowViewEvent::MoveEnd(MoveEvent {
                viewport: state.viewport.viewport.get_untracked(),
            }));

            // Some platforms report the context menu on release: a drag must
            // not open one.
            state.gestures.right_consumed.replace(true);
            let consumed = state.gestures.right_consumed;
            set_timeout(RIGHT_MENU_SUPPRESS, move || {
                consumed.replace(false);
            });
            return;
        }

        // A press that never became a drag is a context menu; release is the
        // point it can no longer become one, and a platform that repeats the
        // release as its own menu event must not open a second one.
        state
            .gestures
            .right_menu_generation
            .replace(state.gestures.right_menu_generation.get().wrapping_add(1));
        super::overlays::emit_pane_context_menu(&state, pan.flow);

        state.gestures.right_consumed.replace(true);
        let consumed = state.gestures.right_consumed;
        set_timeout(RIGHT_MENU_SUPPRESS, move || {
            consumed.replace(false);
        });
    }
}

/// The pointer entered the pane.
pub(super) fn pane_mouse_enter(state: &State) -> impl Fn(&MouseEvent) + 'static {
    let state = state.clone();

    move |event: &MouseEvent| {
        let flow = mouse_flow(&state, event);
        deferred(
            &state.core.emit,
            NshFlowViewEvent::PaneMouseEnter(PaneEvent { position: flow }),
        );
    }
}

/// The pointer left the pane; an edge it was over reports its leave first,
/// as the edge is inside the pane.
pub(super) fn pane_mouse_leave(state: &State) -> impl Fn(&MouseEvent) + 'static {
    let state = state.clone();

    move |event: &MouseEvent| {
        // No capture: a drag that leaves the canvas ends at its edge instead
        // of waiting for a release the view will not hear.
        if state.gestures.right_pan.with(|pan| pan.is_some()) {
            end_right_pan(&state);
        }

        let flow = mouse_flow(&state, event);
        let mut events = Vec::new();

        if let Some(id) = state.core.hovered_edge.replace(None) {
            let edges = state.core.edges.get_untracked();
            if let Some(edge) = edge_payload(&edges, &id) {
                events.push(NshFlowViewEvent::EdgeMouseLeave(EdgePointerEvent { edge }));
            }
        }

        events.push(NshFlowViewEvent::PaneMouseLeave(PaneEvent {
            position: flow,
        }));
        deferred_seq(&state.core.emit, events);
    }
}

/// The pointer moved over the pane; the edge under it reports enter, move
/// and leave as it comes and goes, before the pane's own move.
pub(super) fn pane_mouse_move(state: &State) -> impl Fn(&MouseEvent) + 'static {
    let state = state.clone();

    move |event: &MouseEvent| {
        right_button_move(&state, event);
        preview_box_selection(&state, event);

        let flow = mouse_flow(&state, event);
        let nodes = state.core.placed.get_untracked();
        let edges = state.core.edges.get_untracked();
        let width = edge_width(&state);
        let previous = state.core.hovered_edge.get();

        // The common case is the pointer staying on the same edge: re-test
        // that one route before scanning every edge. Sticky by design: the
        // hovered edge keeps the hover while the pointer stays within its
        // width, so overlapping strokes do not flicker.
        let mut next = previous.as_deref().and_then(|id| {
            let index = edges.iter().position(|edge| edge.id == id)?;
            edge_hit(&state, &nodes, &edges[index..=index], flow, width)
        });

        if next.is_none() {
            next = edge_hit(&state, &nodes, &edges, flow, width);
        }

        let mut events = Vec::new();

        let next_edge = next.as_deref().and_then(|id| edge_payload(&edges, id));

        if previous != next {
            if let Some(edge) = previous.as_deref().and_then(|id| edge_payload(&edges, id)) {
                events.push(NshFlowViewEvent::EdgeMouseLeave(EdgePointerEvent { edge }));
            }

            if let Some(edge) = &next_edge {
                events.push(NshFlowViewEvent::EdgeMouseEnter(EdgePointerEvent {
                    edge: edge.clone(),
                }));
            }

            state.core.hovered_edge.replace(next);
        }

        if let Some(edge) = next_edge {
            events.push(NshFlowViewEvent::EdgeMouseMove(EdgePointerEvent { edge }));
        }

        // The edge is inside the pane, so its events come before the pane's.
        events.push(NshFlowViewEvent::PaneMouseMove(PaneEvent {
            position: flow,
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
