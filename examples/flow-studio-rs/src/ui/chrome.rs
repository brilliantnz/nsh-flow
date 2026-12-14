//! The app's layout vocabulary: sections, surfaces, rows, badges and
//! readouts.

use nsh_base::theme;
use nsh_core::element::AdaptiveColor;
use nsh_core::prelude::*;

/// A flexible spacer.
pub(crate) fn spacer() -> View {
    view().flex_1()
}

/// A hairline divider.
pub(crate) fn divider() -> View {
    view().h(px(1.0)).bg(move || theme().border)
}

/// A titled section: the title and hint (or a spacer) in a header row,
/// then whatever the caller chains with `.child(..)`.
pub(crate) fn section(title: &'static str, hint: Option<&'static str>) -> View {
    view().gap_2().child(
        view()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                text(title)
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || theme().foreground),
            )
            .child(match hint {
                Some(hint) => text(hint)
                    .flex_1()
                    .text_xs()
                    .text_color(move || theme().muted_foreground)
                    .into_element(),
                None => spacer().into_element(),
            }),
    )
}

/// A badge tone: neutral, or one semantic accent at low strength.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BadgeTone {
    /// Border and muted fill.
    Neutral,
    /// The preset's primary.
    Primary,
    /// The warning role.
    Warning,
}

/// The warning role's ink (this app's own token; every preset sets it).
fn warning() -> AdaptiveColor {
    theme()
        .color("warning")
        .unwrap_or_else(|| theme().foreground)
}

/// A small status pill. Its colors are closures over the theme, so a
/// runtime preset switch re-inks a mounted badge.
pub(crate) fn badge(label: impl Fn() -> String + Clone + 'static, tone: BadgeTone) -> View {
    let view = view().rounded_sm().border_1().px(px(6.0)).py(px(2.0));

    match tone {
        BadgeTone::Neutral => view
            .border_color(move || theme().border)
            .bg(move || theme().muted)
            .child(
                text(label)
                    .text_xs()
                    .text_color(move || theme().muted_foreground),
            ),
        BadgeTone::Primary => view
            .border_color(move || theme().primary.opacity(0.3))
            .bg(move || theme().primary.opacity(0.1))
            .child(text(label).text_xs().text_color(move || theme().primary)),
        BadgeTone::Warning => view
            .border_color(|| warning().opacity(0.3))
            .bg(|| warning().opacity(0.1))
            .child(text(label).text_xs().text_color(warning)),
    }
}

/// A labelled metric readout.
pub(crate) fn metric(label: &'static str, value: impl Fn() -> String + Clone + 'static) -> View {
    view()
        .flex_1()
        .gap(px(2.0))
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().background)
        .px_2()
        .py(px(6.0))
        .child(
            text(label)
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
        .child(
            text(value)
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .tabular_nums()
                .text_color(move || theme().foreground),
        )
}

/// An empty-state readout.
pub(crate) fn empty(title: &'static str, hint: Option<&'static str>) -> View {
    let mut view = view().items_center().justify_center().gap_1().p_4().child(
        text(title)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(move || theme().foreground),
    );

    if let Some(hint) = hint {
        view = view.child(
            text(hint)
                .text_center()
                .text_xs()
                .text_color(move || theme().muted_foreground),
        );
    }

    view
}
