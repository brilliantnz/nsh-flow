//! The window's own title bar and the studio's command strip.

use nsh_base::theme;
use nsh_core::element::desktop::title_bar;
use nsh_core::platform::Appearance;
use nsh_core::prelude::*;

use crate::run::{RunMode, RunStatus, start_run, step_run, stop_run};
use crate::state::InspectorTab;
use crate::ui::chrome::{BadgeTone, badge};
use crate::ui::controls::{ButtonVariant, ControlSize, icon_button, spinner};
use crate::ui::icon::{IconName, icon};

/// The top bar: brand and file name, the run controls with their status,
/// and the graph commands. It is the window's drag region (the buttons
/// opt out), and its side padding clears the platform's title-bar
/// controls, as the TSX studio reserves `titleBar().left/right`.
#[expect(
    clippy::redundant_closure,
    reason = "a closure binding re-reads dark() when the appearance changes; the fn-pointer form clippy suggests evaluates once"
)]
pub(crate) fn top_bar() -> impl IntoElement {
    let _store = crate::state::store();

    view()
        .window_drag(true)
        .h(px(36.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap_2()
        .border_b_1()
        .border_b_color(move || theme().border)
        .bg(move || theme().card)
        .pl(move || px(title_bar().left.0 + 8.0))
        .pr(move || px(title_bar().right.0 + 8.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    view()
                        .w(px(20.0))
                        .h(px(20.0))
                        .items_center()
                        .justify_center()
                        .rounded_sm()
                        .bg(move || theme().primary)
                        .text_color(move || theme().primary_foreground)
                        .child(icon(IconName::Workflow, 13.0)),
                )
                .child(
                    text("Flow Studio")
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(badge(|| "RS".to_owned(), BadgeTone::Neutral)),
        )
        .child(
            text("untitled.flow")
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
        .child(view().flex_1())
        .child(
            view()
                .window_drag(false)
                .flex_row()
                .items_center()
                .gap_1()
                .child(
                    when(
                        move || crate::state::store().run_status.get() == RunStatus::Running,
                        || {
                            icon_button(
                                IconName::Play,
                                "Run simulation",
                                ButtonVariant::Primary,
                                ControlSize::Sm,
                                || start_run(None),
                            )
                        },
                    )
                    .otherwise(|| {
                        icon_button(
                            IconName::Play,
                            "Run simulation",
                            ButtonVariant::Ghost,
                            ControlSize::Sm,
                            || start_run(None),
                        )
                    }),
                )
                .child(icon_button(
                    IconName::CornerDownRight,
                    "Step simulation",
                    ButtonVariant::Ghost,
                    ControlSize::Sm,
                    || step_run(None),
                ))
                .child(
                    icon_button(
                        IconName::Square,
                        "Stop simulation",
                        ButtonVariant::Ghost,
                        ControlSize::Sm,
                        || stop_run(true),
                    )
                    .disabled(move || crate::state::store().run_status.get() != RunStatus::Running),
                )
                .child(
                    view()
                        .w(px(80.0))
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            view()
                                .w(px(12.0))
                                .h(px(12.0))
                                .items_center()
                                .justify_center()
                                .child(
                                    when(
                                        move || {
                                            crate::state::store().run_status.get()
                                                == RunStatus::Running
                                                && crate::state::store().run_mode.get()
                                                    == RunMode::Auto
                                        },
                                        || spinner(12.0).text_color(move || theme().primary),
                                    )
                                    .otherwise(|| {
                                        view().w(px(6.0)).h(px(6.0)).rounded_full().bg(move || {
                                            if crate::state::store().run_status.get()
                                                == RunStatus::Running
                                            {
                                                theme().primary
                                            } else {
                                                theme().muted_foreground.opacity(0.4)
                                            }
                                        })
                                    }),
                                ),
                        )
                        .child(
                            text(move || {
                                if crate::state::store().run_status.get() == RunStatus::Idle {
                                    SharedString::from("idle")
                                } else {
                                    SharedString::from(format!(
                                        "run {}/{}",
                                        crate::state::store().run_step.get(),
                                        crate::state::store().run_order.with(|order| order.len())
                                    ))
                                }
                            })
                            .text_xs()
                            .tabular_nums()
                            .text_color(move || theme().muted_foreground),
                        ),
                ),
        )
        .child(view().w(px(1.0)).h(px(16.0)).bg(move || theme().border))
        .child(
            view()
                .window_drag(false)
                .flex_row()
                .items_center()
                .gap_1()
                .child(icon_button(
                    IconName::Boxes,
                    "Group selected nodes",
                    ButtonVariant::Ghost,
                    ControlSize::Sm,
                    move || crate::state::store().group_selected(),
                ))
                .child(icon_button(
                    IconName::Maximize2,
                    "Fit graph",
                    ButtonVariant::Ghost,
                    ControlSize::Sm,
                    move || crate::state::store().fit_graph(),
                ))
                .child(icon_button(
                    IconName::Save,
                    "Capture snapshot",
                    ButtonVariant::Ghost,
                    ControlSize::Sm,
                    move || crate::state::store().capture_snapshot(),
                ))
                .child(icon_button(
                    IconName::RotateCcw,
                    "Reset graph",
                    ButtonVariant::Ghost,
                    ControlSize::Sm,
                    move || crate::state::store().reset_graph(),
                ))
                .child(
                    when(
                        move || dark(),
                        || {
                            icon_button(
                                IconName::Sun,
                                "Toggle dark mode",
                                ButtonVariant::Ghost,
                                ControlSize::Sm,
                                || set_color_scheme(Appearance::Light),
                            )
                        },
                    )
                    .otherwise(|| {
                        icon_button(
                            IconName::Moon,
                            "Toggle dark mode",
                            ButtonVariant::Ghost,
                            ControlSize::Sm,
                            || set_color_scheme(Appearance::Dark),
                        )
                    }),
                )
                .child(icon_button(
                    IconName::Palette,
                    "Theme lab",
                    ButtonVariant::Ghost,
                    ControlSize::Sm,
                    move || crate::state::store().inspector_tab.set(InspectorTab::Theme),
                ))
                .child(icon_button(
                    IconName::Sparkles,
                    "Capability demos",
                    ButtonVariant::Ghost,
                    ControlSize::Sm,
                    move || crate::state::store().inspector_tab.set(InspectorTab::Demos),
                )),
        )
}
