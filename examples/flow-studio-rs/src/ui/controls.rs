//! The app's styled controls, each a wrapper around its `nsh-base` element
//! with the studio's compact look. Features import these, never the base
//! controls, and never restyle them per screen.

use nsh_base::{
    ButtonElement, Input, SelectElement, SelectItem, SwitchElement, TabsElement,
    ToggleGroupElement, button as base_button, input, select, switch, tab, tabs, theme,
    toggle as base_toggle, toggle_group, tooltip,
};
use nsh_core::element::{AdaptiveColor, Easing, Svg};
use nsh_core::geometry::Axis;
use nsh_core::prelude::*;

use super::icon::{IconName, icon};

/// A control height: the compact `sm` (24 points) or the `md` (28).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ControlSize {
    /// 24 points tall, 12-point glyphs.
    Sm,
}

impl ControlSize {
    /// This size's height in points.
    const fn height(self) -> f32 {
        match self {
            ControlSize::Sm => 24.0,
        }
    }

    /// This size's horizontal padding in points.
    const fn padding_x(self) -> f32 {
        match self {
            ControlSize::Sm => 8.0,
        }
    }

    /// This size's glyph in points.
    const fn glyph(self) -> f64 {
        match self {
            ControlSize::Sm => 12.0,
        }
    }
}

/// A button's look: the accent, the neutral fills, or danger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ButtonVariant {
    /// The preset's primary ink.
    Primary,
    /// The secondary fill.
    Default,
    /// No fill until hover.
    Ghost,
    /// The destructive ink.
    Danger,
}

/// Press and focus feedback every studio control shares: a soft settle on
/// press activation, a ring on keyboard focus, dimmed when disabled. (The
/// TSX also scales 0.97 on press; the Rust style system has no static
/// press scale, so the settle is opacity, as on the palette rows.)
fn press_feedback(button: ButtonElement, variant: ButtonVariant) -> ButtonElement {
    let styled = match variant {
        ButtonVariant::Primary => button
            .border_1()
            .border_color(move || theme().primary)
            .bg(move || theme().primary)
            .hover(|style| style.bg(move || theme().primary.opacity(0.9))),
        ButtonVariant::Default => button
            .border_1()
            .border_color(move || theme().border)
            .bg(move || theme().secondary)
            .hover(|style| style.bg(move || theme().accent)),
        ButtonVariant::Ghost => button
            .border_1()
            .border_color(|| AdaptiveColor::TRANSPARENT)
            .bg(|| AdaptiveColor::TRANSPARENT)
            .hover(|style| style.bg(move || theme().accent)),
        ButtonVariant::Danger => button
            .border_1()
            .border_color(move || theme().destructive.opacity(0.4))
            .bg(|| AdaptiveColor::TRANSPARENT)
            .hover(|style| style.bg(move || theme().destructive.opacity(0.1))),
    };

    styled
        .active(|style| style.opacity(0.9))
        .focus_visible(|style| {
            style
                .outline(px(2.0))
                .outline_color(move || theme().ring)
                .outline_offset(px(2.0))
        })
        .disabled_style(|style| style.opacity(0.4))
        .text_color(match variant {
            ButtonVariant::Primary => || theme().primary_foreground,
            ButtonVariant::Default => || theme().secondary_foreground,
            ButtonVariant::Ghost => || theme().muted_foreground,
            ButtonVariant::Danger => || theme().destructive,
        })
}

/// A labelled button: the studio's one button look in five variants.
pub(crate) fn button(
    label: impl IntoReactive<SharedString>,
    variant: ButtonVariant,
    size: ControlSize,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    press_feedback(
        base_button()
            .flex_row()
            .items_center()
            .justify_center()
            .gap_1()
            .h(px(size.height()))
            .px(px(size.padding_x()))
            .rounded(move || theme().radius)
            .on_press(on_press),
        variant,
    )
    .child(text(label).text_xs())
}

/// An icon-only button with its label as a hover tooltip and its
/// accessible name.
pub(crate) fn icon_button(
    glyph: IconName,
    label: &'static str,
    variant: ButtonVariant,
    size: ControlSize,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    icon_button_inner(glyph, label, variant, size, true, on_press)
}

/// An icon-only button with no tooltip (the canvas toolbars, whose
/// surface already says what they are).
pub(crate) fn icon_button_plain(
    glyph: IconName,
    label: &'static str,
    variant: ButtonVariant,
    size: ControlSize,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    icon_button_inner(glyph, label, variant, size, false, on_press)
}

fn icon_button_inner(
    glyph: IconName,
    label: &'static str,
    variant: ButtonVariant,
    size: ControlSize,
    show_tooltip: bool,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    let square = size.height();
    let base = press_feedback(
        base_button()
            .accessibility_label(label)
            .items_center()
            .justify_center()
            .w(px(square))
            .h(px(square))
            .rounded(move || theme().radius)
            .on_press(on_press)
            .child(icon(glyph, size.glyph())),
        variant,
    );

    if show_tooltip {
        base.tooltip(
            tooltip().child(
                view()
                    .rounded(move || theme().radius)
                    .border_1()
                    .border_color(move || theme().border)
                    .bg(move || theme().popover)
                    .px_2()
                    .py_1()
                    .shadow_md()
                    .child(
                        text(label)
                            .text_xs()
                            .text_color(move || theme().popover_foreground),
                    ),
            ),
        )
    } else {
        base
    }
}

/// A full-width row that acts like a button, for palettes and pickers.
/// The caller adds its content and any press-down/up handlers.
pub(crate) fn list_item(on_press: impl Fn() + 'static) -> ButtonElement {
    base_button()
        .w_full()
        .flex_row()
        .items_center()
        .gap_2()
        .rounded(move || theme().radius)
        .border_1()
        .border_color(|| AdaptiveColor::TRANSPARENT)
        .px(px(6.0))
        .py(px(4.0))
        .hover(|style| style.bg(move || theme().accent))
        .active(|style| style.opacity(0.8))
        .focus_visible(|style| {
            style
                .outline(px(2.0))
                .outline_color(move || theme().ring)
                .outline_offset(px(1.0))
        })
        .disabled_style(|style| style.opacity(0.4))
        .selected_style(|style| style.bg(move || theme().muted))
        .on_press(on_press)
}

/// A compact filter chip.
pub(crate) fn chip(
    label: &'static str,
    selected: impl Fn() -> bool + Clone + 'static,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    let border_selected = selected.clone();
    let bg_selected = selected.clone();
    let hover_selected = selected.clone();
    let text_selected = selected.clone();

    base_button()
        .h(px(24.0))
        .flex_row()
        .items_center()
        .rounded_full()
        .border_1()
        .border_color(move || {
            if border_selected() {
                theme().primary
            } else {
                theme().border
            }
        })
        .bg(move || {
            if bg_selected() {
                theme().primary
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .hover(|style| {
            style.bg(move || {
                if hover_selected() {
                    theme().primary.opacity(0.9)
                } else {
                    theme().accent
                }
            })
        })
        .active(|style| style.opacity(0.8))
        .focus_visible(|style| {
            style
                .outline(px(2.0))
                .outline_color(move || theme().ring)
                .outline_offset(px(1.0))
        })
        .px_2()
        .on_press(on_press)
        .child(text(label).text_xs().text_color(move || {
            if text_selected() {
                theme().primary_foreground
            } else {
                theme().muted_foreground
            }
        }))
}

/// A compact tab strip; each tab is a real `Tab` in one `Tabs` list.
pub(crate) fn tab_bar<T: Copy + PartialEq + 'static>(
    options: &[(T, &'static str)],
    value: impl Fn() -> T + Clone + 'static,
    on_change: impl Fn(T) + Clone + 'static,
    label: &'static str,
) -> TabsElement {
    let mut strip = tabs()
        .accessibility_label(label)
        .flex_row()
        .items_center()
        .gap(px(2.0));

    for &(option, label_text) in options {
        let selected = value.clone();
        let text_value = value.clone();
        let choose = on_change.clone();

        strip = strip.child(
            tab()
                .selected(move || selected() == option)
                .on_press(move |_pressed: &()| choose(option))
                .rounded(move || theme().radius)
                .px(px(6.0))
                .py(px(4.0))
                .hover(|style| style.bg(move || theme().accent))
                .active(|style| style.opacity(0.8))
                .selected_style(|style| style.bg(move || theme().muted))
                .focus_visible(|style| {
                    style
                        .outline(px(2.0))
                        .outline_color(move || theme().ring)
                        .outline_offset(px(1.0))
                })
                .child(text(label_text).text_xs().text_color(move || {
                    if text_value() == option {
                        theme().foreground
                    } else {
                        theme().muted_foreground
                    }
                })),
        );
    }

    strip
}

/// A compact text field bound to the caller's string.
pub(crate) fn text_input(
    value: impl Fn() -> String + Clone + 'static,
    on_change: impl Fn(String) + 'static,
    placeholder: &'static str,
    label: impl Into<SharedString>,
) -> Input {
    input()
        .value(value)
        .on_change(move |text: &str| on_change(text.to_owned()))
        .placeholder(placeholder)
        .label(label.into())
        .placeholder_color(|| color(theme().muted_foreground))
        .caret_color(|| color(theme().primary))
        .h(px(24.0))
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().input)
        .bg(move || theme().background)
        .hover(|style| style.bg(move || theme().accent.opacity(0.5)))
        .focus(|style| style.border_color(move || theme().ring))
        .px_2()
        .text_xs()
        .text_color(move || theme().foreground)
}

/// A compact number field. `on_change` hears `Some(value)` for a finite
/// number typed, and `None` when the field is cleared — the TSX routes
/// the clear to its `onClear` only where one is set, so callers that
/// cannot take an unset value simply ignore `None`.
pub(crate) fn number_field(
    value: impl Fn() -> Option<f64> + Clone + 'static,
    on_change: impl Fn(Option<f64>) + 'static,
    placeholder: &'static str,
    label: impl Into<SharedString>,
) -> Input {
    input()
        .value(move || match value() {
            Some(number) => {
                let rounded = (number * 100.0).round() / 100.0;
                format!("{rounded}")
            }
            None => String::new(),
        })
        .on_change(move |text: &str| {
            if text.trim().is_empty() {
                on_change(None);
                return;
            }

            if let Ok(next) = text.parse::<f64>()
                && next.is_finite()
            {
                on_change(Some(next));
            }
        })
        .placeholder(placeholder)
        .label(label.into())
        .placeholder_color(|| color(theme().muted_foreground))
        .caret_color(|| color(theme().primary))
        .h(px(24.0))
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().input)
        .bg(move || theme().background)
        .hover(|style| style.bg(move || theme().accent.opacity(0.5)))
        .focus(|style| style.border_color(move || theme().ring))
        .px_2()
        .text_xs()
        .text_color(move || theme().foreground)
        .tabular_nums()
}

/// A labelled switch: the app owns the checked value and writes it back
/// in `on_change`. Its track and thumb parts carry the studio look here,
/// once, so every toggle draws the same.
pub(crate) fn toggle(
    checked: impl Fn() -> bool + Clone + 'static,
    on_change: impl Fn(bool) + 'static,
    label: &'static str,
) -> SwitchElement {
    switch()
        .checked(checked)
        .on_change(move |next: &bool| on_change(*next))
        .accessibility_label(label)
        .flex_row()
        .items_center()
        .gap_2()
        .hover(|style| style.opacity(0.9))
        .active(|style| style.opacity(0.8))
        .focus_visible(|style| style.outline(px(2.0)).outline_color(move || theme().ring))
        .disabled_style(|style| style.opacity(0.4))
        .track_style(|style| {
            style
                .h(px(14.0))
                .w(px(24.0))
                .rounded_full()
                .bg(move || theme().muted)
                .p_0p5()
                .checked(|style| style.bg(move || theme().primary))
        })
        .thumb_style(|style| {
            style
                .w(px(10.0))
                .h(px(10.0))
                .rounded_full()
                .bg(move || theme().background)
                .checked(|style| style.translate_x(px(10.0)))
        })
        .child(text(label).text_xs().text_color(move || theme().foreground))
}

/// A compact segmented choice: one option of a `ToggleGroup`, pressed
/// when it is the value. (The TSX control accepts an accessibility label
/// but never forwards one to its group; each option carries its own name
/// here, as there.)
pub(crate) fn segmented<T: Copy + PartialEq + 'static>(
    options: &[(T, &'static str)],
    value: impl Fn() -> T + Clone + 'static,
    on_change: impl Fn(T) + Clone + 'static,
) -> ToggleGroupElement {
    let mut group = toggle_group()
        .axis(Axis::Horizontal)
        .flex_row()
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().muted)
        .p_0p5();

    for &(option, label_text) in options {
        let pressed = value.clone();
        let choose = on_change.clone();
        let label_pressed = value.clone();

        group = group.child(
            base_toggle()
                .pressed(move || pressed() == option)
                .on_change(move |_next: &bool| choose(option))
                .accessibility_label(label_text)
                .flex_1()
                .h(px(20.0))
                .flex_row()
                .items_center()
                .justify_center()
                .rounded_sm()
                .px(px(6.0))
                .hover(|style| {
                    style
                        .bg(move || theme().accent)
                        .text_color(move || theme().foreground)
                })
                .active(|style| style.opacity(0.8))
                .pressed_style(|style| style.bg(move || theme().background).shadow_sm())
                .focus_visible(|style| {
                    style
                        .outline(px(2.0))
                        .outline_color(move || theme().ring)
                        .outline_offset(px(1.0))
                })
                .child(text(label_text).text_xs().text_color(move || {
                    if label_pressed() == option {
                        theme().foreground
                    } else {
                        theme().muted_foreground
                    }
                })),
        );
    }

    group
}

/// A compact select: the trigger shows the chosen item's title, the popup
/// carries the studio look.
pub(crate) fn select_field(
    items: Vec<(String, String)>,
    value: impl Fn() -> String + Clone + 'static,
    on_change: impl Fn(String) + 'static,
    label: &'static str,
) -> SelectElement {
    let trigger_value = value.clone();
    let trigger_title = items.clone();
    let title = move || {
        let current = trigger_value();
        trigger_title
            .iter()
            .find(|(item_value, _)| *item_value == current)
            .map_or_else(|| current.clone(), |(_, item_label)| item_label.clone())
    };

    select()
        .items(
            items
                .into_iter()
                .map(|(item_value, item_label)| SelectItem::new(item_value, item_label))
                .collect::<Vec<_>>(),
        )
        .value(move || Some(SharedString::from(value())))
        .on_change(move |next: &Option<SharedString>| {
            if let Some(next) = next {
                on_change(next.to_string());
            }
        })
        .accessibility_label(label)
        .offset(px(4.0))
        .popup_style(|style| {
            style
                .p_1()
                .rounded(move || theme().radius)
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().popover)
                .shadow_lg()
        })
        .item_class(
            "rounded-sm px-2 py-1 text-xs text-popover-foreground hover:bg-accent focus:bg-accent selected:bg-muted",
        )
        .trigger(
            view()
                .h(px(24.0))
                .flex_row()
                .items_center()
                .justify_between()
                .gap_1()
                .rounded(move || theme().radius)
                .border_1()
                .border_color(move || theme().input)
                .bg(move || theme().background)
                .hover(|style| style.bg(move || theme().accent))
                .active(|style| style.opacity(0.9))
                .px_2()
                .child(
                    text(move || SharedString::from(title()))
                        .text_xs()
                        .text_color(move || theme().foreground),
                )
                .child(
                    icon(IconName::ChevronDown, 12.0)
                        .text_color(move || theme().muted_foreground),
                ),
        )
}

/// A spinning loader for work in progress, driven by an `AnimatedValue`
/// loop (the TSX `animate-spin` class has no typed-style equivalent;
/// reduced motion leaves the glyph still, as the class did).
///
/// The loop is an owned task: it belongs to the owner that built this
/// spinner (a node card's content root, a `when` branch), so disposal
/// cancels it — the explicit `cleanup` cancel below makes that ownership
/// visible at the call site rather than relying on it silently, the same
/// handle pattern `run.rs` uses for its step timer. Reduced motion is
/// re-checked every turn, so turning it on stops the spin at the loop's
/// next boundary instead of after a remount.
pub(crate) fn spinner(size: f64) -> Svg {
    let spin = animated_value(0.0);

    let task = spawn(async move {
        while !reduce_motion() {
            spin.timing(360.0, 1000.0, Easing::Linear).await;
            spin.set(0.0);
        }
    });
    cleanup(move || task.cancel());

    icon(IconName::LoaderCircle, size).bind_rotate(&spin)
}
