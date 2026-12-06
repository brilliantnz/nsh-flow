//! `NshFlowControls`: zoom, fit, and lock buttons for the canvas.

use std::rc::Rc;

use nsh_base::{ButtonElement, button, theme};
use nsh_core::element::{Painter, Styled};
use nsh_core::prelude::*;

use crate::bridge::PanelPosition;
use crate::components::flow_view::NshFlowViewScope;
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

    // Rebuilt when the config or a toggle changes, so the names, the visible
    // buttons, and the corner all follow the app.
    view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::BoxNone)
        .child(dynamic(move || {
            let labels = labels.get();
            let position = position.get();
            let mut buttons: Vec<AnyElement> = Vec::new();

            if show_zoom.get() {
                let zoom_in_scope = scope.clone();
                buttons.push(
                    icon_button(
                        labels.zoom_in.clone(),
                        ControlIcon::ZoomIn,
                        Rc::new(move || zoom_by(&zoom_in_scope, ZOOM_STEP)),
                    )
                    .into_element(),
                );

                let zoom_out_scope = scope.clone();
                buttons.push(
                    icon_button(
                        labels.zoom_out.clone(),
                        ControlIcon::ZoomOut,
                        Rc::new(move || zoom_by(&zoom_out_scope, 1.0 / ZOOM_STEP)),
                    )
                    .into_element(),
                );
            }

            if show_fit_view.get() {
                let fit_scope = scope.clone();
                buttons.push(
                    icon_button(
                        labels.fit_view.clone(),
                        ControlIcon::Fit,
                        Rc::new(move || (fit_scope.fit_view)()),
                    )
                    .into_element(),
                );
            }

            if show_interactive.get() {
                let lock_label: SharedString = labels.lock.clone().into();
                let unlock_label: SharedString = labels.unlock.clone().into();

                // Two buttons rather than one relabelled one: the platform reads
                // a button's accessible name when it is built, so the pair is
                // hidden and shown reactively instead.
                //
                // The label follows the effective gate (the lock and the app's
                // `interactive` prop), so an app that mounts a locked canvas
                // shows "Unlock canvas" even though the lock itself is on.
                let lock_enabled = scope.interactive;
                let lock_effective = scope.input_enabled;
                let lock_app = scope.input_prop;
                buttons.push(
                    icon_button(
                        lock_label,
                        ControlIcon::Lock,
                        Rc::new(move || {
                            lock_enabled.set(false);
                        }),
                    )
                    .style_when(
                        move || !lock_effective.get() || !lock_app.get(),
                        Styled::hidden,
                    )
                    .selected(move || !lock_effective.get())
                    .into_element(),
                );

                let unlock_enabled = scope.interactive;
                let unlock_effective = scope.input_enabled;
                let unlock_app = scope.input_prop;
                buttons.push(
                    icon_button(
                        unlock_label,
                        ControlIcon::Unlock,
                        Rc::new(move || {
                            unlock_enabled.set(true);
                        }),
                    )
                    .style_when(
                        move || unlock_effective.get() || !unlock_app.get(),
                        Styled::hidden,
                    )
                    .selected(move || !unlock_effective.get())
                    .into_element(),
                );
            }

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

/// One 28-point square button with a drawn icon.
fn icon_button(
    label: impl Into<SharedString>,
    icon: ControlIcon,
    on_press: Rc<dyn Fn()>,
) -> ButtonElement {
    button()
        .w(px(28.0))
        .h(px(28.0))
        .items_center()
        .justify_center()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .hover(|style| style.bg(move || theme().muted))
        .active(|style| style.scale(0.97))
        .accessibility_label(Some(label.into()))
        .focus_visible(|style| {
            style
                .outline(px(2.0))
                .outline_color(move || theme().ring)
                .outline_offset(px(1.0))
        })
        .on_press(move || on_press())
        .child(
            canvas(move || paint_icon(icon))
                .w(px(14.0))
                .h(px(14.0))
                .pointer_events(PointerEvents::None),
        )
}

/// Zooms the canvas by `factor` around the viewport center.
///
/// Zoom and fit stay live while the canvas is locked: they are how an app
/// moves a locked view.
fn zoom_by(scope: &NshFlowViewScope, factor: f64) {
    let current = scope.viewport.get_untracked();
    let (width, height) = scope.size.get_untracked();
    let limits = ZoomRange::try_new(scope.min_zoom, scope.max_zoom).unwrap_or_default();

    if let Some(next) = zoomed_by(current, (width, height), factor, &limits) {
        (scope.set_viewport)(next);
    }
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
