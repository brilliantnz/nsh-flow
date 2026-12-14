//! The wiretap strip: every recorded canvas event, newest first, with
//! category filters and a pause switch.

use nsh_base::theme;
use nsh_core::prelude::*;

use crate::events::{
    EVENT_CATEGORIES, WireEvent, clear_events, toggle_wire_collapsed, toggle_wire_pause,
    visible_events,
};
use crate::state::WIRETAP_HEIGHT;
use crate::ui::chrome::{BadgeTone, badge, empty};
use crate::ui::controls::{chip, icon_button_plain};
use crate::ui::icon::IconName;

/// One event row.
fn event_row(event: ReadSignal<WireEvent>, _index: ReadSignal<usize>) -> impl IntoElement {
    view()
        .h(px(20.0))
        .flex_row()
        .items_center()
        .gap_2()
        .rounded_sm()
        .px_1()
        .hover(|style| style.bg(move || theme().muted))
        .child(
            text(move || SharedString::from(event.with(|event| event.seq.to_string())))
                .w(px(32.0))
                .text_right()
                .font_family(move || {
                    theme()
                        .font_mono
                        .clone()
                        .unwrap_or_else(|| SharedString::from("monospace"))
                })
                .text_xs()
                .tabular_nums()
                .text_color(move || theme().muted_foreground),
        )
        .child(
            text(move || SharedString::from(event.with(|event| event.category.as_str())))
                .w(px(56.0))
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
        .child(
            text(move || SharedString::from(event.with(|event| event.name.clone())))
                .w(px(96.0))
                .text_xs()
                .text_color(move || theme().foreground),
        )
        .child(
            view().min_w(px(0.0)).flex_1().child(
                text(move || SharedString::from(event.with(|event| event.detail.clone())))
                    .number_of_lines(1)
                    .font_family(move || {
                        theme()
                            .font_mono
                            .clone()
                            .unwrap_or_else(|| SharedString::from("monospace"))
                    })
                    .text_xs()
                    .tabular_nums()
                    .text_color(move || theme().muted_foreground)
                    .selectable(true),
            ),
        )
}

/// The wiretap strip.
pub(crate) fn wiretap() -> impl IntoElement {
    let _store = crate::state::store();

    view()
        .flex_shrink_0()
        .flex_col()
        .border_t_1()
        .border_t_color(move || theme().border)
        .bg(move || theme().card)
        .h(move || {
            px(if crate::state::store().wire_collapsed.get() {
                28.0
            } else {
                WIRETAP_HEIGHT as f32
            })
        })
        .child(
            view()
                .h(px(28.0))
                .flex_row()
                .items_center()
                .gap_1()
                .px_2()
                .child(when(
                    move || crate::state::store().wire_collapsed.get(),
                    || {
                        icon_button_plain(
                            IconName::ChevronRight,
                            "Expand wiretap",
                            crate::ui::controls::ButtonVariant::Ghost,
                            crate::ui::controls::ControlSize::Sm,
                            toggle_wire_collapsed,
                        )
                    },
                ).otherwise(|| {
                    icon_button_plain(
                        IconName::ChevronDown,
                        "Collapse wiretap",
                        crate::ui::controls::ButtonVariant::Ghost,
                        crate::ui::controls::ControlSize::Sm,
                        toggle_wire_collapsed,
                    )
                }))
                .child(
                    text("Wiretap")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(badge(
                    move || crate::state::store().wire_entries.with(|entries| entries.len().to_string()),
                    BadgeTone::Neutral,
                ))
                .child(when(
                    move || crate::state::store().wire_paused.get(),
                    || badge(|| "paused".to_owned(), BadgeTone::Warning),
                ))
                .child(view().flex_1())
                .child(when(
                    move || crate::state::store().wire_paused.get(),
                    || {
                        icon_button_plain(
                            IconName::Play,
                            "Resume recording",
                            crate::ui::controls::ButtonVariant::Ghost,
                            crate::ui::controls::ControlSize::Sm,
                            toggle_wire_pause,
                        )
                    },
                ).otherwise(|| {
                    icon_button_plain(
                        IconName::Pause,
                        "Pause recording",
                        crate::ui::controls::ButtonVariant::Ghost,
                        crate::ui::controls::ControlSize::Sm,
                        toggle_wire_pause,
                    )
                }))
                .child(icon_button_plain(
                    IconName::Trash2,
                    "Clear events",
                    crate::ui::controls::ButtonVariant::Ghost,
                    crate::ui::controls::ControlSize::Sm,
                    clear_events,
                )),
        )
        .child(when(
            move || !crate::state::store().wire_collapsed.get(),
            move || {
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex_col()
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_1()
                            .px_2()
                            .pb_1()
                            .children(EVENT_CATEGORIES.iter().map(|&(filter, label)| {
                                chip(
                                    label,
                                    move || crate::state::store().wire_filter.get() == filter,
                                    move || crate::state::store().wire_filter.set(filter),
                                )
                            })),
                    )
                    .child(
                        scroll()
                            .flex_1()
                            .min_h(px(0.0))
                            .child(
                                view().px_2().pb_1().child(when(
                                    move || visible_events().is_empty(),
                                    || {
                                        empty(
                                            "No events yet",
                                            Some(
                                                "Press, drag, connect or resize on the canvas; the wiretap records it.",
                                            ),
                                        )
                                    },
                                ).otherwise(|| {
                                    each(visible_events, |event: &WireEvent| event.seq, event_row)
                                })),
                            ),
                    )
            },
        ))
}
