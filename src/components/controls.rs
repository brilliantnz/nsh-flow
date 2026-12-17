//! `NshFlowControls`: zoom, fit, and lock buttons for the canvas.

use nsh_base::{button, theme};
use nsh_core::element::{Painter, Styled};
use nsh_core::prelude::*;

use crate::bridge::{
    ControlHandler, ControlHandlerInner, PanelPosition, ToggleHandler, ToggleHandlerInner,
};
use crate::components::flow_view::NshFlowViewScope;
use crate::components::tokens;
use crate::controller::Controller;
use crate::core::viewport::{Point, Viewport, ZOOM_STEP, ZoomRange};

/// How the controls stack.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum ControlOrientation {
    /// A column.
    #[default]
    Vertical,

    /// A row.
    Horizontal,
}

/// The props of [`NshFlowControls`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct NshFlowControlsProps {
    /// Where the toolbar sits over the canvas (default: bottom-left).
    #[prop(default = PanelPosition::BottomLeft)]
    pub position: Prop<PanelPosition>,

    /// Whether the zoom buttons show (default: true).
    #[prop(default = true)]
    pub show_zoom: Prop<bool>,

    /// Whether the fit-view button shows (default: true).
    #[prop(default = true)]
    pub show_fit_view: Prop<bool>,

    /// Whether the lock button shows (default: true).
    #[prop(default = true)]
    pub show_interactive: Prop<bool>,

    /// How the buttons stack (default: vertical).
    #[prop(default)]
    pub orientation: Prop<ControlOrientation>,

    /// Called after the zoom-in button zooms.
    pub on_zoom_in: Prop<Option<ControlHandler>>,

    /// Called after the zoom-out button zooms.
    pub on_zoom_out: Prop<Option<ControlHandler>>,

    /// Called after the fit button fits.
    pub on_fit_view: Prop<Option<ControlHandler>>,

    /// Called with the new state when the lock toggles the canvas.
    pub on_interactive_change: Prop<Option<ToggleHandler>>,

    /// Extra content after the built-in buttons.
    pub children: Prop<Children>,
}

/// The props of [`NshFlowControlButton`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct NshFlowControlButtonProps {
    /// What the button is for; its accessible name and, on the desktop, its
    /// hover text.
    pub label: Prop<Option<String>>,

    /// Whether the button refuses presses (default: false).
    #[prop(default)]
    pub disabled: Prop<bool>,

    /// Whether the button is a toggled-on state; screen readers say so.
    #[prop(default)]
    pub selected: Prop<bool>,

    /// Called when the button is pressed.
    pub on_press: Prop<Option<ControlHandler>>,

    /// The button's content, usually an icon.
    pub children: Prop<Children>,
}

/// One control-bar button: a 28-point square that hosts any content.
///
/// [`NshFlowControls`] uses it for its built-in buttons; an app can put its
/// own in the controls' `children` slot.
#[component]
pub fn NshFlowControlButton(props: NshFlowControlButtonProps) -> impl IntoElement {
    let label = props.label;
    let disabled = props.disabled;
    let selected = props.selected;
    let on_press = props.on_press;

    button()
        .w(px(28.0))
        .h(px(28.0))
        .items_center()
        .justify_center()
        .rounded(move || theme().radius)
        .bg(move || tokens::color(tokens::CONTROLS_BUTTON_BACKGROUND, || theme().card))
        // The button has no border by default; setting the border token to
        // a painting ink adds a 1-point edge, so an unset (or transparent)
        // token keeps today's borderless card.
        .border(move || {
            px(
                if tokens::color_opt(tokens::CONTROLS_BUTTON_BORDER).is_some_and(tokens::paints) {
                    1.0
                } else {
                    0.0
                },
            )
        })
        .border_color(move || tokens::color(tokens::CONTROLS_BUTTON_BORDER, || theme().border))
        .hover(|style| {
            style.bg(move || {
                tokens::color(tokens::CONTROLS_BUTTON_BACKGROUND_HOVER, || theme().muted)
            })
        })
        .active(|style| style.scale(0.97))
        .disabled(disabled)
        .selected(selected)
        .accessibility_label(move || label.get().map(SharedString::from))
        .focus_visible(|style| {
            style
                .outline(px(2.0))
                .outline_color(move || theme().ring)
                .outline_offset(px(1.0))
        })
        .on_press(move || fire_control(on_press.get().as_ref()))
        .child(props.children.get())
}

/// The icons the buttons draw: Lucide designs on a 24x24 viewBox, scaled by
/// [`paint_icon`] into the 14-point box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ControlIcon {
    /// A plus (Lucide `zoom-in`).
    ZoomIn,

    /// A minus (Lucide `zoom-out`).
    ZoomOut,

    /// Four rounded corner brackets (Lucide `scan`).
    Fit,

    /// A closed padlock (Lucide `lock`).
    Lock,

    /// An open padlock (Lucide `lock-open`).
    Unlock,
}

/// The zoom one press applies around the viewport center.
/// A small toolbar that zooms, fits the graph, and locks the canvas.
///
/// It is a child of [`NshFlowView`](crate::NshFlowView) and reads the canvas
/// through its context; every action calls the canvas, so the app sees the
/// usual viewport events.
#[component]
pub fn NshFlowControls(props: NshFlowControlsProps) -> impl IntoElement {
    let Some(scope) = use_context::<NshFlowViewScope>() else {
        return view().into_element();
    };

    let labels = scope.labels;
    let position = props.position;
    let orientation = props.orientation;
    let show_zoom = props.show_zoom;
    let show_fit_view = props.show_fit_view;
    let show_interactive = props.show_interactive;
    let on_zoom_in = props.on_zoom_in;
    let on_zoom_out = props.on_zoom_out;
    let on_fit_view = props.on_fit_view;
    let on_interactive_change = props.on_interactive_change;
    let children = props.children;

    // Built once, on purpose: the toolbar is never rebuilt. Every config
    // prop reaches the tree through a binding (button labels and disabled
    // gates, the hidden buttons, the toolbar's direction, the slot's
    // alignment), so a change re-styles this same tree — and the app's own
    // children, placed once at the end, are never placed a second time.
    let mut buttons: Vec<AnyElement> = Vec::new();

    let zoom_in_for_press = scope.clone();
    let zoom_in_for_gate = scope.clone();
    let zoom_in_handler = on_zoom_in;
    let zoom_in_labels = labels;
    let zoom_in_show = show_zoom;

    buttons.push(
        nsh_flow_control_button()
            .label(move || Some(zoom_in_labels.get().zoom_in))
            .disabled(move || {
                zoom_at_limit(&zoom_in_for_gate, effective_limits(&zoom_in_for_gate), true)
            })
            .style_when(move || !zoom_in_show.get(), Styled::hidden)
            .on_press(Some(ControlHandler::native(move || {
                let limits = effective_limits(&zoom_in_for_press);

                zoom_by(&zoom_in_for_press, ZOOM_STEP, limits);
                fire_control(zoom_in_handler.get().as_ref());
            })))
            .child(icon_element(ControlIcon::ZoomIn))
            .into_element(),
    );

    let zoom_out_for_press = scope.clone();
    let zoom_out_for_gate = scope.clone();
    let zoom_out_handler = on_zoom_out;
    let zoom_out_labels = labels;
    let zoom_out_show = show_zoom;

    buttons.push(
        nsh_flow_control_button()
            .label(move || Some(zoom_out_labels.get().zoom_out))
            .disabled(move || {
                zoom_at_limit(
                    &zoom_out_for_gate,
                    effective_limits(&zoom_out_for_gate),
                    false,
                )
            })
            .style_when(move || !zoom_out_show.get(), Styled::hidden)
            .on_press(Some(ControlHandler::native(move || {
                let limits = effective_limits(&zoom_out_for_press);

                zoom_by(&zoom_out_for_press, 1.0 / ZOOM_STEP, limits);
                fire_control(zoom_out_handler.get().as_ref());
            })))
            .child(icon_element(ControlIcon::ZoomOut))
            .into_element(),
    );

    let fit_scope = scope.clone();
    let fit_handler = on_fit_view;
    let fit_labels = labels;

    buttons.push(
        nsh_flow_control_button()
            .label(move || Some(fit_labels.get().fit_view))
            .style_when(move || !show_fit_view.get(), Styled::hidden)
            .on_press(Some(ControlHandler::native(move || {
                (fit_scope.fit_view)();
                fire_control(fit_handler.get().as_ref());
            })))
            .child(icon_element(ControlIcon::Fit))
            .into_element(),
    );

    // One toggle: its name follows the action it takes ("Lock
    // canvas" while interactive), while its icon follows the
    // effective state (open padlock while interactive, closed
    // while locked), so an app that mounts a locked canvas shows
    // "Unlock canvas" under a closed padlock.
    let toggle_enabled = scope.interactive;
    let toggle_effective = scope.input_enabled;
    let toggle_app = scope.input_prop;
    let toggle_lock = scope.lock_reaction;
    let toggle_handler = on_interactive_change;
    let lock_labels = labels;

    buttons.push(
        nsh_flow_control_button()
            .label(move || {
                let labels = lock_labels.get();

                Some(if toggle_effective.get() {
                    labels.lock
                } else {
                    labels.unlock
                })
            })
            .selected(move || !toggle_effective.get())
            .style_when(
                move || !show_interactive.get() || !toggle_app.get(),
                Styled::hidden,
            )
            .on_press(Some(ControlHandler::native(move || {
                let next = !toggle_effective.get_untracked();
                let was_enabled = toggle_enabled.get_untracked();
                let was_prop = toggle_app.get_untracked();

                // One batch keeps the write, the app's callback and the
                // reaction in the press's own round. The old effects ran the
                // reaction at this round's end, after the callback; the
                // callback still goes first here, and the reaction follows any
                // write it made to the gates, so the callback sees the state
                // it saw before. The effects that follow the round then find
                // nothing left to write.
                batch(|| {
                    toggle_enabled.set(next);
                    fire_toggle(toggle_handler.get().as_ref(), next);

                    let gate_changed = toggle_enabled.get_untracked() != was_enabled
                        || toggle_app.get_untracked() != was_prop;
                    if gate_changed
                        && (!toggle_enabled.get_untracked() || !toggle_app.get_untracked())
                    {
                        toggle_lock();
                    }
                });
            })))
            .child(
                canvas(move || {
                    paint_icon(if toggle_effective.get() {
                        ControlIcon::Unlock
                    } else {
                        ControlIcon::Lock
                    })
                })
                .w(px(14.0))
                .h(px(14.0))
                .pointer_events(PointerEvents::None),
            )
            .into_element(),
    );

    buttons.push(children.get().into_element());

    let toolbar = view()
        .pointer_events(PointerEvents::Auto)
        .role(AccessibilityRole::Toolbar)
        .label(move || labels.get().controls)
        .gap_1()
        .p_1()
        .flex_col()
        .style_when(
            move || orientation.get() == ControlOrientation::Horizontal,
            Styled::flex_row,
        )
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().popover)
        .shadow_sm()
        .children(buttons);

    let slot = view()
        .absolute()
        .inset_0()
        .p_2()
        .pointer_events(PointerEvents::BoxNone)
        .justify_start()
        .items_start()
        .style_when(
            move || position.get().aligns().0 == Align::Center,
            Styled::justify_center,
        )
        .style_when(
            move || position.get().aligns().0 == Align::End,
            Styled::justify_end,
        )
        .style_when(
            move || position.get().aligns().1 == Align::Center,
            Styled::items_center,
        )
        .style_when(
            move || position.get().aligns().1 == Align::End,
            Styled::items_end,
        );

    // The island's own frame passes presses through too: only the toolbar
    // inside it takes them.
    slot.child(toolbar)
        .pointer_events(PointerEvents::BoxNone)
        .into_element()
}

/// Calls a control handler, JS first through its queue.
fn fire_control(handler: Option<&ControlHandler>) {
    match handler.map(ControlHandler::inner) {
        Some(ControlHandlerInner::Js(callback)) => callback.post(()),
        Some(ControlHandlerInner::Native(call)) => call(),
        None => {}
    }
}

/// Calls an interactive-change handler with the new state.
fn fire_toggle(handler: Option<&ToggleHandler>, interactive: bool) {
    match handler.map(ToggleHandler::inner) {
        Some(ToggleHandlerInner::Js(callback)) => callback.post(interactive),
        Some(ToggleHandlerInner::Native(call)) => call(interactive),
        None => {}
    }
}

/// The 14-point icon canvas a control button draws.
fn icon_element(icon: ControlIcon) -> AnyElement {
    canvas(move || paint_icon(icon))
        .w(px(14.0))
        .h(px(14.0))
        .pointer_events(PointerEvents::None)
        .into_element()
}

/// Whether the canvas sits at the zoom limit in one direction, so a zoom
/// button can disable itself.
fn zoom_at_limit(scope: &NshFlowViewScope, limits: ZoomRange, zoom_in: bool) -> bool {
    let zoom = scope.viewport.get().zoom;

    if zoom_in {
        zoom >= limits.max_zoom()
    } else {
        zoom <= limits.min_zoom()
    }
}

/// Zooms the canvas by `factor` around the viewport center.
///
/// Zoom and fit stay live while the canvas is locked: they are how an app
/// moves a locked view.
fn zoom_by(scope: &NshFlowViewScope, factor: f64, limits: ZoomRange) {
    let current = scope.viewport.get_untracked();
    let (width, height) = scope.size.get_untracked();

    if let Some(next) = zoomed_by(current, (width, height), factor, &limits) {
        (scope.set_viewport)(next);
    }
}

/// The range both the zoom step and its disabled gate use: the view props,
/// tightened by the controller's own range. Resolved at each evaluation, so
/// a gate or a press always reads the current range.
fn effective_limits(scope: &NshFlowViewScope) -> ZoomRange {
    let view = ZoomRange::try_new(scope.min_zoom, scope.max_zoom).unwrap_or_default();
    let Some(handle) = scope.controller.as_ref() else {
        return view;
    };

    let owned = handle.with(Controller::zoom_limits);
    ZoomRange::try_new(
        view.min_zoom().max(owned.min_zoom()),
        view.max_zoom().min(owned.max_zoom()),
    )
    .unwrap_or(view)
}

/// The viewport one zoom step from `current`, centered on a canvas of `size`.
///
/// `None` before the canvas has a size: an unsized canvas has no center to
/// zoom around.
fn zoomed_by(
    current: Viewport,
    size: (f64, f64),
    factor: f64,
    limits: &ZoomRange,
) -> Option<Viewport> {
    if size.0 <= 0.0 || size.1 <= 0.0 || !factor.is_finite() || factor <= 0.0 {
        return None;
    }

    let anchor = Point {
        x: size.0 / 2.0,
        y: size.1 / 2.0,
    };

    Some(current.zoomed_around(anchor, current.zoom * factor, limits))
}

/// Paints one icon in the button's foreground color, in a 14-point box.
///
/// The geometry is Lucide's, drawn on its 24x24 viewBox and scaled to the
/// box by 14/24 (see `u` in [`paint_icon_path`]): every coordinate and
/// radius goes through `u`.
fn paint_icon(icon: ControlIcon) -> Painter {
    // The icon reads the button-color token at paint time; no hover variant
    // exists because no hover state reaches this canvas (see themes/README).
    let ink = color(tokens::color(tokens::CONTROLS_BUTTON_COLOR, || {
        theme().foreground
    }));

    let painter = Painter::new()
        .stroke_color(ink)
        .line_width(1.5)
        .line_cap(nsh_core::canvas::LineCap::Round);

    paint_icon_path(icon, painter)
}

/// The strokes of one icon on a painter already set to its ink, width, and
/// cap. Split so tests can inspect the path without the theme ambient.
fn paint_icon_path(icon: ControlIcon, mut painter: Painter) -> Painter {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};

    // Lucide's 24x24 viewBox scaled into the 14-point box.
    let u = |v: f32| px(v * 14.0 / 24.0);

    match icon {
        ControlIcon::ZoomIn => {
            painter = painter
                .begin_path()
                .move_to(u(5.0), u(12.0))
                .line_to(u(19.0), u(12.0))
                .move_to(u(12.0), u(5.0))
                .line_to(u(12.0), u(19.0))
                .stroke();
        }
        ControlIcon::ZoomOut => {
            painter = painter
                .begin_path()
                .move_to(u(5.0), u(12.0))
                .line_to(u(19.0), u(12.0))
                .stroke();
        }
        ControlIcon::Fit => {
            painter = painter
                .begin_path()
                .move_to(u(3.0), u(7.0))
                .line_to(u(3.0), u(5.0))
                .arc(u(5.0), u(5.0), u(2.0), Radians(PI), Radians(3.0 * PI / 2.0))
                .line_to(u(7.0), u(3.0));

            painter = painter
                .move_to(u(17.0), u(3.0))
                .line_to(u(19.0), u(3.0))
                .arc(
                    u(19.0),
                    u(5.0),
                    u(2.0),
                    Radians(3.0 * PI / 2.0),
                    Radians(TAU),
                )
                .line_to(u(21.0), u(7.0));

            painter = painter
                .move_to(u(21.0), u(17.0))
                .line_to(u(21.0), u(19.0))
                .arc(u(19.0), u(19.0), u(2.0), Radians(0.0), Radians(FRAC_PI_2))
                .line_to(u(17.0), u(21.0));

            painter = painter
                .move_to(u(7.0), u(21.0))
                .line_to(u(5.0), u(21.0))
                .arc(u(5.0), u(19.0), u(2.0), Radians(FRAC_PI_2), Radians(PI))
                .line_to(u(3.0), u(17.0))
                .stroke();
        }
        ControlIcon::Lock | ControlIcon::Unlock => {
            painter = painter
                .begin_path()
                .move_to(u(3.0), u(13.0))
                .arc(
                    u(5.0),
                    u(13.0),
                    u(2.0),
                    Radians(PI),
                    Radians(3.0 * PI / 2.0),
                )
                .line_to(u(19.0), u(11.0))
                .arc(
                    u(19.0),
                    u(13.0),
                    u(2.0),
                    Radians(3.0 * PI / 2.0),
                    Radians(TAU),
                )
                .line_to(u(21.0), u(20.0))
                .arc(u(19.0), u(20.0), u(2.0), Radians(0.0), Radians(FRAC_PI_2))
                .line_to(u(5.0), u(22.0))
                .arc(u(5.0), u(20.0), u(2.0), Radians(FRAC_PI_2), Radians(PI))
                .close_path()
                .stroke();

            // Unlock: TAU - 0.2 approximates Lucide's (16.9, 6) arc end; subpixel at 14pt.
            let shackle_end = if icon == ControlIcon::Lock {
                TAU
            } else {
                TAU - 0.2
            };

            painter = painter
                .begin_path()
                .move_to(u(7.0), u(11.0))
                .line_to(u(7.0), u(7.0))
                .arc(u(12.0), u(7.0), u(5.0), Radians(PI), Radians(shackle_end));

            if icon == ControlIcon::Lock {
                painter = painter.line_to(u(17.0), u(11.0));
            }

            painter = painter.stroke();
        }
    }

    painter
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zoom_step_is_the_reference_s_factor() {
        assert!((ZOOM_STEP - 1.2).abs() < f64::EPSILON);
    }

    #[test]
    fn a_zoom_step_is_clamped_and_anchored_at_the_center() {
        let limits = ZoomRange::try_new(0.5, 2.0).expect("a valid range");
        let current = Viewport::default();
        let center = Point { x: 450.0, y: 300.0 };

        let next =
            zoomed_by(current, (900.0, 600.0), ZOOM_STEP, &limits).expect("a sized canvas zooms");
        assert!(
            (next.zoom - 1.2).abs() < 1e-9,
            "the step multiplies the zoom"
        );

        let before = current.screen_to_flow(center);
        let after = next.screen_to_flow(center);
        assert!(
            (before.x - after.x).abs() < 1e-6 && (before.y - after.y).abs() < 1e-6,
            "the viewport center keeps its flow point",
        );
    }

    #[test]
    fn a_zoom_step_stops_at_the_range() {
        let limits = ZoomRange::try_new(0.5, 2.0).expect("a valid range");
        let at_max = Viewport {
            zoom: 2.0,
            ..Viewport::default()
        };

        let next =
            zoomed_by(at_max, (900.0, 600.0), ZOOM_STEP, &limits).expect("a sized canvas zooms");
        assert!(
            (next.zoom - 2.0).abs() < 1e-9,
            "the step must not pass the max"
        );

        let at_min = Viewport {
            zoom: 0.5,
            ..Viewport::default()
        };
        let next = zoomed_by(at_min, (900.0, 600.0), 1.0 / ZOOM_STEP, &limits)
            .expect("a sized canvas zooms");
        assert!(
            (next.zoom - 0.5).abs() < 1e-9,
            "the step must not pass the min"
        );
    }

    #[test]
    fn zoom_in_paints_the_scaled_lucide_plus() {
        use nsh_core::canvas::{CanvasOp, Num, PathOp};

        let drawing = paint_icon_path(ControlIcon::ZoomIn, Painter::new()).finish();
        let points: Vec<(f32, f32)> = drawing
            .ops
            .iter()
            .filter_map(|op| match op {
                CanvasOp::Path(
                    PathOp::MoveTo(Num::Const(x), Num::Const(y))
                    | PathOp::LineTo(Num::Const(x), Num::Const(y)),
                ) => Some((*x, *y)),
                _ => None,
            })
            .collect();

        let scale: f32 = 14.0 / 24.0;
        let expected = [(5.0, 12.0), (19.0, 12.0), (12.0, 5.0), (12.0, 19.0)];

        assert_eq!(points.len(), expected.len(), "the plus has two segments");
        for (point, (x, y)) in points.iter().zip(expected) {
            assert!(
                (point.0 - x * scale).abs() < 1e-6 && (point.1 - y * scale).abs() < 1e-6,
                "endpoint {point:?} is the scaled ({x}, {y})",
            );
        }
    }

    #[test]
    fn lock_and_unlock_differ_only_in_the_shackle_end() {
        use nsh_core::canvas::{CanvasOp, Num, PathOp};
        use std::f32::consts::TAU;

        fn points_and_shackle_end(icon: ControlIcon) -> (Vec<(f32, f32)>, f32) {
            let drawing = paint_icon_path(icon, Painter::new()).finish();
            let scale: f32 = 14.0 / 24.0;
            let mut points = Vec::new();
            let mut shackle_end = None;

            for op in &drawing.ops {
                match op {
                    CanvasOp::Path(
                        PathOp::MoveTo(Num::Const(x), Num::Const(y))
                        | PathOp::LineTo(Num::Const(x), Num::Const(y)),
                    ) => points.push((*x, *y)),
                    CanvasOp::Path(PathOp::Arc {
                        radius: Num::Const(radius),
                        end: Num::Const(end),
                        ..
                    }) if (*radius - 5.0 * scale).abs() < 1e-6 => {
                        shackle_end = Some(*end);
                    }
                    _ => {}
                }
            }

            (points, shackle_end.expect("the shackle arc is painted"))
        }

        let (lock_points, lock_end) = points_and_shackle_end(ControlIcon::Lock);
        let (unlock_points, unlock_end) = points_and_shackle_end(ControlIcon::Unlock);
        let scale: f32 = 14.0 / 24.0;

        assert!(
            (lock_end - TAU).abs() < 1e-6,
            "the closed shackle sweeps the full semicircle to TAU, got {lock_end}",
        );
        assert!(
            (unlock_end - (TAU - 0.2)).abs() < 1e-6,
            "the open shackle stops short at TAU - 0.2, got {unlock_end}",
        );

        let (last, body) = lock_points.split_last().expect("the lock paints points");

        assert_eq!(body, unlock_points.as_slice(), "the bodies are identical");
        assert!(
            (last.0 - 17.0 * scale).abs() < 1e-6 && (last.1 - 11.0 * scale).abs() < 1e-6,
            "only the closed lock drops the shackle's right side to (17, 11), got {last:?}",
        );
    }

    #[test]
    fn an_unsized_canvas_has_no_zoom_center() {
        let limits = ZoomRange::try_new(0.5, 2.0).expect("a valid range");

        assert_eq!(
            zoomed_by(Viewport::default(), (0.0, 0.0), ZOOM_STEP, &limits),
            None,
        );
    }
}
