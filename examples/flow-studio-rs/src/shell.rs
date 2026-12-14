//! The studio shell: title bar, three working columns, the wiretap, and the
//! palette drag layer while a drag is active.

use nsh_base::theme;
use nsh_core::prelude::*;
use nsh_flow::Point as FlowPoint;

use crate::canvas::canvas;
use crate::catalog::kind_spec;
use crate::inspector::inspector;
use crate::palette::palette;
use crate::topbar::top_bar;
use crate::ui::icon::icon;
use crate::wiretap::wiretap;

// While a palette item is held, this layer takes the pointer moves and the
// release, so the drop point is known even outside the palette's frame. It
// is mounted only during the drag: a permanent layer would cover the canvas.
fn palette_drag_layer() -> impl IntoElement {
    let store = crate::state::store();

    when(
        move || crate::state::store().palette_drag.get().is_some(),
        {
            let _store = store.clone();
            move || {
                overlay().child(
                    view()
                        .absolute()
                        .inset_0()
                        .on_mouse_move(move |event: &MouseEvent| {
                            let point = event.page_position;
                            crate::state::store().move_palette_drag(FlowPoint {
                                x: f64::from(point.x.0),
                                y: f64::from(point.y.0),
                            });
                        })
                        .on_mouse_up(move |event: &MouseEvent| {
                            let point = event.page_position;
                            crate::state::store().drop_palette_drag(FlowPoint {
                                x: f64::from(point.x.0),
                                y: f64::from(point.y.0),
                            });
                        })
                        .child(
                            view()
                                .absolute()
                                .left(move || px(crate::state::store().canvas_page_rect().x as f32))
                                .top(move || px(crate::state::store().canvas_page_rect().y as f32))
                                .w(
                                    move || {
                                        px(crate::state::store().canvas_page_rect().width as f32)
                                    },
                                )
                                .h(move || {
                                    px(crate::state::store().canvas_page_rect().height as f32)
                                })
                                .border_1()
                                .border_color(move || theme().primary.opacity(0.4))
                                .bg(move || theme().primary.opacity(0.05))
                                .border_dashed(),
                        )
                        .child(
                            view()
                                .absolute()
                                .left(move || {
                                    px((crate::state::store()
                                        .palette_drag
                                        .get()
                                        .map_or(0.0, |drag| drag.point.x)
                                        + 12.0) as f32)
                                })
                                .top(move || {
                                    px((crate::state::store()
                                        .palette_drag
                                        .get()
                                        .map_or(0.0, |drag| drag.point.y)
                                        + 12.0) as f32)
                                })
                                .child(dynamic(|| {
                                    let _store = crate::state::store();
                                    let Some(drag) = crate::state::store().palette_drag.get()
                                    else {
                                        return view().into_element();
                                    };
                                    let spec = kind_spec(drag.kind);

                                    untracked(|| {
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .gap_1()
                                            .rounded(move || theme().radius)
                                            .border_1()
                                            .border_color(move || theme().primary)
                                            .bg(move || theme().card)
                                            .px_3()
                                            .py(px(6.0))
                                            .shadow_sm()
                                            .text_color(move || theme().primary)
                                            .child(icon(spec.icon, 12.0))
                                            .child(
                                                text(spec.label)
                                                    .text_xs()
                                                    .text_color(move || theme().foreground),
                                            )
                                            .into_element()
                                    })
                                })),
                        ),
                )
            }
        },
    )
}

/// The studio layout.
pub(crate) fn shell() -> impl IntoElement {
    // The selected theme is applied once the reactive runtime is up (a
    // module-level set before the app exists would be lost); `nsh.json`'s
    // `theme.json` already paints the same studio preset at launch, so
    // this first application changes nothing the eye can see.
    let _store = crate::state::store();
    crate::theme::apply_theme(
        crate::state::store().theme_name.get_untracked(),
        crate::state::store().theme_tuning(),
    );

    view()
        .flex_1()
        .flex_col()
        .bg(move || theme().background)
        .child(top_bar())
        .child(
            view()
                .min_h(px(0.0))
                .flex_1()
                .flex_row()
                .child(palette())
                .child(canvas())
                .child(inspector()),
        )
        .child(wiretap())
        .child(palette_drag_layer())
}
