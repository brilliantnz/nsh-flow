//! `NshFlowControls`: zoom, fit, and lock buttons for the canvas.

use nsh_base::{button, theme};
use nsh_core::element::{Painter, Styled};
use nsh_core::prelude::*;

use crate::bridge::{
    ControlHandler, ControlHandlerInner, PanelPosition, ToggleHandler, ToggleHandlerInner,
};
use crate::components::flow_view::NshFlowViewScope;
use crate::controller::Controller;
use crate::core::viewport::{Point, Viewport, ZoomRange};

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
        .bg(move || theme().card)
        .hover(|style| style.bg(move || theme().muted))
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

/// The icons the buttons draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ControlIcon {
    /// A plus.
    ZoomIn,

    /// A minus.
    ZoomOut,

    /// Four corner brackets.
    Fit,

    /// A closed padlock.
    Lock,

    /// An open padlock.
    Unlock,
}

/// The zoom one press applies around the viewport center.
const ZOOM_STEP: f64 = 1.2;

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

    // Rebuilt when the config or a toggle changes, so the names, the visible
    // buttons, and the corner all follow the app.
    view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::BoxNone)
        .child(dynamic(move || {
            let labels = labels.get();
            let position = position.get();
            let limits = effective_limits(&scope);
            let mut buttons: Vec<AnyElement> = Vec::new();

            if show_zoom.get() {
                let zoom_in_scope = scope.clone();
                let zoom_in_gate = zoom_in_scope.clone();
                let zoom_in_handler = on_zoom_in;
                buttons.push(
                    nsh_flow_control_button()
                        .label(Some(labels.zoom_in.clone()))
                        .disabled(move || zoom_at_limit(&zoom_in_gate, limits, true))
                        .on_press(Some(ControlHandler::native(move || {
                            zoom_by(&zoom_in_scope, ZOOM_STEP, limits);
                            fire_control(zoom_in_handler.get().as_ref());
                        })))
                        .child(icon_element(ControlIcon::ZoomIn))
                        .into_element(),
                );

                let zoom_out_scope = scope.clone();
                let zoom_out_gate = zoom_out_scope.clone();
                let zoom_out_handler = on_zoom_out;
                buttons.push(
                    nsh_flow_control_button()
                        .label(Some(labels.zoom_out.clone()))
                        .disabled(move || zoom_at_limit(&zoom_out_gate, limits, false))
                        .on_press(Some(ControlHandler::native(move || {
                            zoom_by(&zoom_out_scope, 1.0 / ZOOM_STEP, limits);
                            fire_control(zoom_out_handler.get().as_ref());
                        })))
                        .child(icon_element(ControlIcon::ZoomOut))
                        .into_element(),
                );
            }

            if show_fit_view.get() {
                let fit_scope = scope.clone();
                let fit_handler = on_fit_view;
                buttons.push(
                    nsh_flow_control_button()
                        .label(Some(labels.fit_view.clone()))
                        .on_press(Some(ControlHandler::native(move || {
                            (fit_scope.fit_view)();
                            fire_control(fit_handler.get().as_ref());
                        })))
                        .child(icon_element(ControlIcon::Fit))
                        .into_element(),
                );
            }

            if show_interactive.get() {
                // One toggle: its name and icon follow the effective gate (the
                // lock and the app's `interactive` prop), so an app that mounts
                // a locked canvas shows "Unlock canvas" even though the lock
                // itself is on.
                let toggle_enabled = scope.interactive;
                let toggle_effective = scope.input_enabled;
                let toggle_app = scope.input_prop;
                let toggle_handler = on_interactive_change;
                let lock = labels.lock.clone();
                let unlock = labels.unlock.clone();

                buttons.push(
                    nsh_flow_control_button()
                        .label(move || {
                            Some(if toggle_effective.get() {
                                lock.clone()
                            } else {
                                unlock.clone()
                            })
                        })
                        .selected(move || !toggle_effective.get())
                        .style_when(move || !toggle_app.get(), Styled::hidden)
                        .on_press(Some(ControlHandler::native(move || {
                            let next = !toggle_effective.get_untracked();
                            toggle_enabled.set(next);
                            fire_toggle(toggle_handler.get().as_ref(), next);
                        })))
                        .child(
                            canvas(move || {
                                paint_icon(if toggle_effective.get() {
                                    ControlIcon::Lock
                                } else {
                                    ControlIcon::Unlock
                                })
                            })
                            .w(px(14.0))
                            .h(px(14.0))
                            .pointer_events(PointerEvents::None),
                        )
                        .into_element(),
                );
            }

            buttons.push(children.get().into_element());

            let mut toolbar = view()
                .pointer_events(PointerEvents::Auto)
                .role(AccessibilityRole::Toolbar)
                .label(labels.controls)
                .gap_1()
                .p_1()
                .rounded(move || theme().radius)
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().popover)
                .shadow_sm();

            toolbar = if orientation.get() == ControlOrientation::Horizontal {
                toolbar.flex_row()
            } else {
                toolbar.flex_col()
            };

            let (vertical, horizontal) = match position {
                PanelPosition::TopLeft => (Align::Start, Align::Start),
                PanelPosition::TopCenter => (Align::Start, Align::Center),
                PanelPosition::TopRight => (Align::Start, Align::End),
                PanelPosition::CenterLeft => (Align::Center, Align::Start),
                PanelPosition::CenterRight => (Align::Center, Align::End),
                PanelPosition::BottomLeft => (Align::End, Align::Start),
                PanelPosition::BottomCenter => (Align::End, Align::Center),
                PanelPosition::BottomRight => (Align::End, Align::End),
            };

            let mut slot = view()
                .absolute()
                .inset_0()
                .p_2()
                // The slot covers the canvas but takes nothing itself: only the
                // toolbar receives presses.
                .pointer_events(PointerEvents::BoxNone);

            // The slot is a column: its main axis is vertical, its cross axis
            // horizontal.
            slot = match vertical {
                Align::Start => slot.justify_start(),
                Align::Center => slot.justify_center(),
                Align::End => slot.justify_end(),
            };

            slot = match horizontal {
                Align::Start => slot.items_start(),
                Align::Center => slot.items_center(),
                Align::End => slot.items_end(),
            };

            slot.child(toolbar.children(buttons)).into_element()
        }))
        // The island's own frame passes presses through too: only the toolbar
        // inside it takes them.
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

/// The vertical alignment of the toolbar slot.
#[derive(Clone, Copy)]
enum Align {
    /// Top/left.
    Start,

    /// Center.
    Center,

    /// Bottom/right.
    End,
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
/// tightened by the controller's own range. Resolved once per rebuild so the
/// per-commit gate never borrows the controller.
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
fn paint_icon(icon: ControlIcon) -> Painter {
    let ink = color(theme().foreground);

    let mut painter = Painter::new()
        .stroke_color(ink)
        .line_width(1.5)
        .line_cap(nsh_core::canvas::LineCap::Round);

    match icon {
        ControlIcon::ZoomIn => {
            painter = painter
                .begin_path()
                .move_to(px(7.0), px(3.0))
                .line_to(px(7.0), px(11.0))
                .move_to(px(3.0), px(7.0))
                .line_to(px(11.0), px(7.0))
                .stroke();
        }
        ControlIcon::ZoomOut => {
            painter = painter
                .begin_path()
                .move_to(px(3.0), px(7.0))
                .line_to(px(11.0), px(7.0))
                .stroke();
        }
        ControlIcon::Fit => {
            painter = painter
                .begin_path()
                .move_to(px(3.0), px(5.0))
                .line_to(px(3.0), px(3.0))
                .line_to(px(5.0), px(3.0))
                .move_to(px(9.0), px(3.0))
                .line_to(px(11.0), px(3.0))
                .line_to(px(11.0), px(5.0))
                .move_to(px(11.0), px(9.0))
                .line_to(px(11.0), px(11.0))
                .line_to(px(9.0), px(11.0))
                .move_to(px(5.0), px(11.0))
                .line_to(px(3.0), px(11.0))
                .line_to(px(3.0), px(9.0))
                .stroke();
        }
        ControlIcon::Lock | ControlIcon::Unlock => {
            let shackle_x = if icon == ControlIcon::Lock { 7.0 } else { 9.0 };

            painter = painter
                .begin_path()
                .move_to(px(4.0), px(7.0))
                .line_to(px(10.0), px(7.0))
                .line_to(px(10.0), px(12.0))
                .line_to(px(4.0), px(12.0))
                .close_path()
                .stroke()
                .begin_path()
                .arc(
                    px(shackle_x),
                    px(7.0),
                    px(3.0),
                    Radians(std::f32::consts::PI),
                    Radians(std::f32::consts::TAU),
                )
                .stroke();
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
    fn an_unsized_canvas_has_no_zoom_center() {
        let limits = ZoomRange::try_new(0.5, 2.0).expect("a valid range");

        assert_eq!(
            zoomed_by(Viewport::default(), (0.0, 0.0), ZOOM_STEP, &limits),
            None,
        );
    }
}
