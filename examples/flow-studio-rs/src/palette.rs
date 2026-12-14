//! The node palette: searchable kind groups, each press placing a node at the
//! canvas center, each drag placing it at the drop point (the shell's
//! overlay layer tracks the pointer while the drag is held).

use nsh_base::theme;
use nsh_core::prelude::*;
use nsh_flow::Point;

use crate::catalog::{KindSpec, NODE_KINDS, PALETTE_GROUPS};
use crate::state::PALETTE_WIDTH;
use crate::ui::chrome::{badge, empty};
use crate::ui::controls::{list_item, text_input};
use crate::ui::icon::{IconName, icon};

/// Whether a kind matches the search text (label, hint or kind name).
fn matches(spec: &KindSpec, query: &str) -> bool {
    let needle = query.trim().to_lowercase();

    if needle.is_empty() {
        return true;
    }

    spec.label.to_lowercase().contains(&needle)
        || spec.hint.to_lowercase().contains(&needle)
        || spec.kind.as_str().contains(&needle)
}

/// A kind's palette test id (a fixed string per row, as a test id must be).
fn palette_test_id(spec: &KindSpec) -> &'static str {
    match spec.kind {
        crate::catalog::NodeKind::Trigger => "palette-trigger",
        crate::catalog::NodeKind::Filter => "palette-filter",
        crate::catalog::NodeKind::Transform => "palette-transform",
        crate::catalog::NodeKind::Branch => "palette-branch",
        crate::catalog::NodeKind::Merge => "palette-merge",
        crate::catalog::NodeKind::Action => "palette-action",
        crate::catalog::NodeKind::Group => "palette-group",
        crate::catalog::NodeKind::Badge => "palette-badge",
        crate::catalog::NodeKind::Hub => "palette-hub",
    }
}

/// One palette row for a kind: press places at the center, press-down arms
/// the drag the shell's overlay layer follows.
fn palette_row(spec: ReadSignal<KindSpec>, _index: ReadSignal<usize>) -> impl IntoElement {
    let _store = crate::state::store();
    let press_spec = spec;
    let down_spec = spec;

    list_item(move || {
        if crate::state::store().palette_press_suppressed() {
            return;
        }

        let kind = press_spec.get_untracked().kind;
        crate::state::store().add_node(kind, None);
    })
    .accessibility_label(move || {
        SharedString::from(format!("Add {} node", spec.with(|spec| spec.label)))
    })
    .test_id(palette_test_id(&spec.get_untracked()))
    .on_press_down(move || {
        let kind = down_spec.get_untracked().kind;
        crate::state::store().start_palette_drag(kind, Point { x: 0.0, y: 0.0 });
    })
    .on_press_up(move || crate::state::store().finish_palette_drag_here())
    .text_color(move || theme().foreground)
    .child(
        view()
            .w(px(20.0))
            .h(px(20.0))
            .items_center()
            .justify_center()
            .rounded_sm()
            .bg(move || theme().muted)
            .text_color(move || theme().muted_foreground)
            .child(dynamic(move || {
                icon(spec.with(|spec| spec.icon), 12.0).into_element()
            })),
    )
    .child(
        view()
            .min_w(px(0.0))
            .flex_1()
            .flex_col()
            .items_start()
            .child(
                text(move || SharedString::from(spec.with(|spec| spec.label)))
                    .text_xs()
                    .text_color(move || theme().foreground),
            )
            .child(
                text(move || SharedString::from(spec.with(|spec| spec.hint)))
                    .number_of_lines(1)
                    .text_xs()
                    .text_color(move || theme().muted_foreground),
            ),
    )
}

/// The palette column.
pub(crate) fn palette() -> impl IntoElement {
    // The search query is transient view state, owned by this column.
    let query = signal(String::new());
    let count_query = query;

    view()
        .flex_shrink_0()
        .flex_col()
        .border_r_1()
        .border_r_color(move || theme().border)
        .bg(move || theme().card)
        .w(px(PALETTE_WIDTH as f32))
        .child(
            view()
                .gap_2()
                .px_3()
                .py_2()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(
                            text("Nodes")
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        )
                        .child(view().flex_1())
                        .child(badge(
                            || NODE_KINDS.len().to_string(),
                            crate::ui::chrome::BadgeTone::Neutral,
                        )),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .text_color(move || theme().muted_foreground)
                        .child(icon(IconName::Search, 12.0))
                        .child(
                            text_input(
                                move || query.get(),
                                move |text| query.set(text),
                                "Search kinds",
                                "Search node kinds",
                            )
                            .flex_1(),
                        ),
                ),
        )
        .child(
            scroll().flex_1().child(
                view()
                    .gap_3()
                    .px_3()
                    .py_3()
                    .children(PALETTE_GROUPS.iter().map(|group| {
                        let group_query = query;
                        let group_name = *group;

                        view()
                            .gap_1()
                            .child(
                                text(group_name)
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(move || theme().muted_foreground),
                            )
                            .child(each(
                                move || {
                                    let query = group_query.get();
                                    NODE_KINDS
                                        .iter()
                                        .filter(|spec| {
                                            spec.group == group_name && matches(spec, &query)
                                        })
                                        .copied()
                                        .collect::<Vec<_>>()
                                },
                                |spec: &KindSpec| spec.kind,
                                palette_row,
                            ))
                    }))
                    .child(when(
                        move || {
                            let query = count_query.get();
                            !NODE_KINDS.iter().any(|spec| matches(spec, &query))
                        },
                        || {
                            empty(
                                "No kinds match",
                                Some("Try another word, or clear the search."),
                            )
                        },
                    )),
            ),
        )
        .child(
            view()
                .gap_1()
                .border_t_1()
                .border_t_color(move || theme().border)
                .px_3()
                .py_2()
                .child(
                    text("Press a kind to place it at the canvas center.")
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                )
                .child(
                    text("Drop a connection on empty canvas to create and connect a node.")
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                ),
        )
}
