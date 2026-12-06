//! `FlowControls`: zoom, fit, and lock buttons for the canvas.

use std::rc::Rc;

use nsh_base::{ButtonElement, button, theme};
use nsh_core::element::{Painter, Styled};
use nsh_core::prelude::*;

use crate::bridge::PanelPosition;
use crate::components::flow_view::FlowViewScope;
use crate::core::viewport::{FlowPoint, ZoomRange};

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

/// The props of [`FlowControls`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct FlowControlsProps {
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
/// It is a child of [`FlowView`](crate::FlowView) and reads the canvas
/// through its context; every action calls the canvas, so the app sees the
/// usual viewport events.
#[component]
pub fn FlowControls(props: FlowControlsProps) -> impl IntoElement {
    let Some(scope) = use_context::<FlowViewScope>() else {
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
                let lock_enabled = scope.interactive;
                buttons.push(
                    icon_button(
                        lock_label,
                        ControlIcon::Lock,
                        Rc::new(move || {
                            lock_enabled.set(false);
                        }),
                    )
                    .style_when(move || !lock_enabled.get(), Styled::hidden)
                    .selected(move || !lock_enabled.get())
                    .into_element(),
                );

                let unlock_enabled = scope.interactive;
                buttons.push(
                    icon_button(
                        unlock_label,
                        ControlIcon::Unlock,
                        Rc::new(move || {
                            unlock_enabled.set(true);
                        }),
                    )
                    .style_when(move || unlock_enabled.get(), Styled::hidden)
                    .selected(move || !unlock_enabled.get())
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
fn zoom_by(scope: &FlowViewScope, factor: f64) {
    let current = scope.viewport.get_untracked();
    let (width, height) = scope.size.get_untracked();
    if width <= 0.0 || height <= 0.0 {
        return;
    }

    let limits = ZoomRange::try_new(scope.min_zoom, scope.max_zoom).unwrap_or_default();
    let anchor = FlowPoint {
        x: width / 2.0,
        y: height / 2.0,
    };
    let next = current.zoomed_around(anchor, current.zoom * factor, &limits);

    (scope.set_viewport)(next);
}

/// Paints one icon in the button's foreground color, in a 14-point box.
fn paint_icon(icon: ControlIcon) -> Painter {
    let ink = if dark() {
        theme().foreground.dark
    } else {
        theme().foreground.light
    };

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
}
