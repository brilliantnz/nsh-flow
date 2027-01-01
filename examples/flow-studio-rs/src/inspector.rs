//! The inspector: selection details, canvas options, the theme lab, and the
//! capability demos. It is the product's control surface for the whole
//! library.

use nsh_base::theme;
use nsh_core::JsonValue;
use nsh_core::element::Color;
use nsh_core::platform::Appearance;
use nsh_core::prelude::*;
use nsh_flow::components::overlays::{nsh_flow_edge_text, nsh_flow_viewport_portal};
use nsh_flow::{
    BackgroundVariant, ConnectionMode, ControllerEdgePatch, ControllerNodePatch, EdgeRender,
    HandleSide, LabelCollision, MarkerType, NodeRender, PanOnScrollMode, PanelPosition,
    ResizeControlVariant, ResizeDirection, ResizePosition, SelectionMode, ToolbarAlign, Viewport,
    ZIndexMode, nsh_flow_view,
};

use crate::catalog::{EdgeRoute, NodeKind, StudioNodeData, kind_spec, node_kind};
use crate::events::clear_events;
use crate::run::{RunStatus, start_run, step_run, stop_run};
use crate::state::{
    EdgeToolbarAnchor, HandlePositionKind, INSPECTOR_WIDTH, InspectorTab, MarkerDimension,
    MarkerEnd, NodeToolbarAnchor, PathOptionKey, ProbeKind, Store, ThemePart,
};
use crate::theme::{THEME_OPTIONS, ThemeName};
use crate::ui::chrome::{BadgeTone, badge, divider, empty, metric, section};
use crate::ui::controls::{
    ButtonVariant, ControlSize, button, list_item, number_field, segmented, select_field, tab_bar,
    text_input, toggle,
};
use crate::ui::icon::icon;

const TABS: &[(InspectorTab, &str)] = &[
    (InspectorTab::Inspect, "Inspect"),
    (InspectorTab::Canvas, "Canvas"),
    (InspectorTab::Theme, "Theme"),
    (InspectorTab::Demos, "Demos"),
];

const SIDE_OPTIONS: &[(HandleSide, &str)] = &[
    (HandleSide::Left, "Left"),
    (HandleSide::Right, "Right"),
    (HandleSide::Top, "Top"),
    (HandleSide::Bottom, "Bottom"),
];

const RADIUS_OPTIONS: &[(&str, &str)] = &[
    ("0.25rem", "Tight"),
    ("0.375rem", "Compact"),
    ("0.5rem", "Soft"),
    ("0.625rem", "Round"),
];

const EDGE_WIDTH_OPTIONS: &[(&str, &str)] = &[
    ("1px", "Hairline"),
    ("1.5px", "Fine"),
    ("2px", "Regular"),
    ("3px", "Heavy"),
];

const GRID_GAP_OPTIONS: &[(&str, &str)] = &[
    ("12px", "12"),
    ("16px", "16"),
    ("20px", "20"),
    ("24px", "24"),
];

const CONNECTION_LINE_OPTIONS: &[(EdgeRoute, &str)] = &[
    (EdgeRoute::Bezier, "Bezier"),
    (EdgeRoute::Straight, "Straight"),
    (EdgeRoute::Step, "Step"),
    (EdgeRoute::SmoothStep, "Smooth"),
    (EdgeRoute::SimpleBezier, "Simple"),
];

const EDGE_TYPE_OPTIONS: &[(&str, &str)] = &[("default", "Default"), ("wire", "Wire tag")];

const ALIGN_OPTIONS: &[(&str, &str)] = &[("start", "Start"), ("center", "Center"), ("end", "End")];

const RESIZE_POSITION_OPTIONS: &[(&str, &str)] = &[
    ("topLeft", "Top left"),
    ("topRight", "Top right"),
    ("bottomLeft", "Bottom left"),
    ("bottomRight", "Bottom right"),
    ("top", "Top"),
    ("right", "Right"),
    ("bottom", "Bottom"),
    ("left", "Left"),
];

const SWATCHES: &[&str] = &[
    "primary",
    "bg",
    "card",
    "muted",
    "accent",
    "border",
    "success",
    "warning",
    "destructive",
];

/// A handle side's name in a select value.
fn side_name(side: HandleSide) -> &'static str {
    match side {
        HandleSide::Left => "left",
        HandleSide::Right => "right",
        HandleSide::Bottom => "bottom",
        _ => "top",
    }
}

/// The handle side named by a select value.
fn side_from_name(name: &str) -> HandleSide {
    match name {
        "left" => HandleSide::Left,
        "right" => HandleSide::Right,
        "bottom" => HandleSide::Bottom,
        _ => HandleSide::Top,
    }
}

/// A toolbar align's select value.
fn align_name(align: ToolbarAlign) -> &'static str {
    match align {
        ToolbarAlign::Start => "start",
        ToolbarAlign::Center => "center",
        ToolbarAlign::End => "end",
    }
}

/// The toolbar align named by a select value.
fn align_from_name(name: &str) -> Option<ToolbarAlign> {
    Some(match name {
        "start" => ToolbarAlign::Start,
        "end" => ToolbarAlign::End,
        "center" => ToolbarAlign::Center,
        _ => return None,
    })
}

/// A resize position's select value.
fn resize_position_name(position: ResizePosition) -> &'static str {
    match position {
        ResizePosition::TopLeft => "topLeft",
        ResizePosition::TopRight => "topRight",
        ResizePosition::BottomLeft => "bottomLeft",
        ResizePosition::BottomRight => "bottomRight",
        ResizePosition::Top => "top",
        ResizePosition::Right => "right",
        ResizePosition::Bottom => "bottom",
        ResizePosition::Left => "left",
        _ => "bottomRight",
    }
}

/// The resize position named by a select value.
fn resize_position_from_name(name: &str) -> Option<ResizePosition> {
    Some(match name {
        "topLeft" => ResizePosition::TopLeft,
        "topRight" => ResizePosition::TopRight,
        "bottomLeft" => ResizePosition::BottomLeft,
        "bottomRight" => ResizePosition::BottomRight,
        "top" => ResizePosition::Top,
        "right" => ResizePosition::Right,
        "bottom" => ResizePosition::Bottom,
        "left" => ResizePosition::Left,
        _ => return None,
    })
}

/// A label-plus-control row.
fn field_row(label: &'static str, content: impl IntoElement) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            text(label)
                .w(px(56.0))
                .flex_shrink_0()
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
        .child(
            view()
                .min_w(px(0.0))
                .flex_1()
                .flex_row()
                .items_center()
                .gap_2()
                .child(content),
        )
}

/// A label-plus-readout row (selectable, one line).
fn value_row(
    label: &'static str,
    value: impl Fn() -> String + Clone + 'static,
) -> impl IntoElement {
    field_row(
        label,
        text(value)
            .number_of_lines(1)
            .text_xs()
            .tabular_nums()
            .text_color(move || theme().foreground)
            .selectable(true),
    )
}

/// `(value, label)` pairs for a select field, from a static table.
fn select_items(options: &[(&str, &str)]) -> Vec<(String, String)> {
    options
        .iter()
        .map(|(value, label)| ((*value).to_owned(), (*label).to_owned()))
        .collect()
}

/// The scheme choice the Appearance segmented control writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppearanceChoice {
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

fn node_inspector() -> impl IntoElement {
    let store = crate::state::store();

    // A running drag reports its own positions, so the box readout tracks
    // the gesture before the commit.
    let position = |axis_is_x: bool| -> f64 {
        let _store = crate::state::store();
        let Some(node) = crate::state::store().selected_node() else {
            return 0.0;
        };

        if let Some(live) = crate::state::store().live_drag.get()
            && live.id.as_str() == node.id
        {
            return if axis_is_x { live.x } else { live.y };
        }

        if axis_is_x { node.x } else { node.y }
    };

    view()
        .gap_4()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    view()
                        .w(px(24.0))
                        .h(px(24.0))
                        .items_center()
                        .justify_center()
                        .rounded_sm()
                        .bg(move || theme().muted)
                        .text_color(move || theme().muted_foreground)
                        .child(dynamic(|| {
                            let node = crate::state::store().selected_node();
                            let kind = node.as_ref().map_or(NodeKind::Action, node_kind);
                            icon(kind_spec(kind).icon, 12.0).into_element()
                        })),
                )
                .child(
                    view()
                        .min_w(px(0.0))
                        .flex_1()
                        .flex_col()
                        .child(
                            text(move || {
                                SharedString::from(
                                    crate::state::store()
                                        .selected_node()
                                        .and_then(|node| node.label)
                                        .unwrap_or_else(|| "Node".to_owned()),
                                )
                            })
                            .number_of_lines(1)
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || theme().foreground),
                        )
                        .child(
                            text(move || match crate::state::store().selected_node() {
                                Some(node) => SharedString::from(format!(
                                    "{} · {}",
                                    node.id,
                                    node_kind(&node).as_str()
                                )),
                                None => SharedString::from(" · -"),
                            })
                            .number_of_lines(1)
                            .font_family(move || {
                                theme()
                                    .font_mono
                                    .clone()
                                    .unwrap_or_else(|| SharedString::from("monospace"))
                            })
                            .text_xs()
                            .tabular_nums()
                            .text_color(move || theme().muted_foreground),
                        ),
                )
                .child(badge(|| "node".to_owned(), BadgeTone::Primary)),
        )
        .child(
            section("Content", None)
                .child(field_row(
                    "Label",
                    text_input(
                        move || {
                            crate::state::store()
                                .selected_node()
                                .and_then(|node| node.label)
                                .unwrap_or_default()
                        },
                        move |value| {
                            if let Some(id) =
                                crate::state::store().selected_node().map(|node| node.id)
                            {
                                let patch = ControllerNodePatch {
                                    label: value.into(),
                                    ..Default::default()
                                };
                                crate::state::store().update_node_field(&id, patch);
                                crate::state::store().fit_node_width(&id);
                            }
                        },
                        "",
                        "Node label",
                    )
                    .flex_1(),
                ))
                .child(field_row(
                    "Note",
                    text_input(
                        move || {
                            crate::state::store()
                                .selected_node()
                                .map_or_else(String::new, |node| {
                                    StudioNodeData::decode(&node.data).note.unwrap_or_default()
                                })
                        },
                        move |value| {
                            if let Some(id) =
                                crate::state::store().selected_node().map(|node| node.id)
                            {
                                crate::state::store().update_node_data(
                                    &id,
                                    "note",
                                    &JsonValue::from(value),
                                );
                                crate::state::store().fit_node_width(&id);
                            }
                        },
                        "",
                        "Node note",
                    )
                    .flex_1(),
                )),
        )
        .child(
            section("Box", Some("flow points"))
                .child(field_row(
                    "X / Y",
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(number_field(
                            move || Some(position(true)),
                            move |value| {
                                if let (Some(value), Some(id)) = (
                                    value,
                                    crate::state::store().selected_node().map(|node| node.id),
                                ) {
                                    let patch = ControllerNodePatch {
                                        x: value.into(),
                                        ..Default::default()
                                    };
                                    crate::state::store().update_node_field(&id, patch);
                                }
                            },
                            "",
                            "Node x",
                        ))
                        .child(number_field(
                            move || Some(position(false)),
                            move |value| {
                                if let (Some(value), Some(id)) = (
                                    value,
                                    crate::state::store().selected_node().map(|node| node.id),
                                ) {
                                    let patch = ControllerNodePatch {
                                        y: value.into(),
                                        ..Default::default()
                                    };
                                    crate::state::store().update_node_field(&id, patch);
                                }
                            },
                            "",
                            "Node y",
                        )),
                ))
                .child(field_row(
                    "W / H",
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(number_field(
                            move || {
                                Some(
                                    crate::state::store()
                                        .selected_node()
                                        .and_then(|node| node.width)
                                        .unwrap_or(150.0),
                                )
                            },
                            move |value| {
                                if let (Some(value), Some(id)) = (
                                    value,
                                    crate::state::store().selected_node().map(|node| node.id),
                                ) {
                                    let patch = ControllerNodePatch {
                                        width: value.into(),
                                        ..Default::default()
                                    };
                                    crate::state::store().update_node_field(&id, patch);
                                }
                            },
                            "",
                            "Node width",
                        ))
                        .child(number_field(
                            move || {
                                Some(
                                    crate::state::store()
                                        .selected_node()
                                        .and_then(|node| node.height)
                                        .unwrap_or(56.0),
                                )
                            },
                            move |value| {
                                if let (Some(value), Some(id)) = (
                                    value,
                                    crate::state::store().selected_node().map(|node| node.id),
                                ) {
                                    let patch = ControllerNodePatch {
                                        height: value.into(),
                                        ..Default::default()
                                    };
                                    crate::state::store().update_node_field(&id, patch);
                                }
                            },
                            "",
                            "Node height",
                        )),
                ))
                .child(field_row(
                    "Z",
                    number_field(
                        move || {
                            Some(f64::from(
                                crate::state::store()
                                    .selected_node()
                                    .and_then(|node| node.z_index)
                                    .unwrap_or(0),
                            ))
                        },
                        move |value| {
                            if let (Some(value), Some(id)) = (
                                value,
                                crate::state::store().selected_node().map(|node| node.id),
                            ) {
                                let patch = ControllerNodePatch {
                                    z_index: (value as i32).into(),
                                    ..Default::default()
                                };
                                crate::state::store().update_node_field(&id, patch);
                            }
                        },
                        "",
                        "Node z index",
                    ),
                )),
        )
        .child({
            section("Handles", None)
                .child(when(
                    move || {
                        !crate::state::store()
                            .selected_node()
                            .is_some_and(|node| node_kind(&node) == NodeKind::Hub)
                    },
                    {
                        move || {
                            view()
                                .flex_col()
                                .gap_2()
                                .child(field_row(
                                    "Source",
                                    select_field(
                                        SIDE_OPTIONS
                                            .iter()
                                            .map(|(side, label)| {
                                                (side_name(*side).to_owned(), (*label).to_owned())
                                            })
                                            .collect(),
                                        {
                                            move || {
                                                side_name(Store::node_handle_position(
                                                    crate::state::store().selected_node().as_ref(),
                                                    HandlePositionKind::Source,
                                                ))
                                                .to_owned()
                                            }
                                        },
                                        {
                                            move |value: String| {
                                                if let Some(id) = crate::state::store()
                                                    .selected_node()
                                                    .map(|node| node.id)
                                                {
                                                    crate::state::store().set_node_handle_position(
                                                        &id,
                                                        HandlePositionKind::Source,
                                                        side_from_name(&value),
                                                    );
                                                }
                                            }
                                        },
                                        "Source handle side",
                                    )
                                    .flex_1(),
                                ))
                                .child(field_row(
                                    "Target",
                                    select_field(
                                        SIDE_OPTIONS
                                            .iter()
                                            .map(|(side, label)| {
                                                (side_name(*side).to_owned(), (*label).to_owned())
                                            })
                                            .collect(),
                                        move || {
                                            side_name(Store::node_handle_position(
                                                crate::state::store().selected_node().as_ref(),
                                                HandlePositionKind::Target,
                                            ))
                                            .to_owned()
                                        },
                                        move |value: String| {
                                            if let Some(id) = crate::state::store()
                                                .selected_node()
                                                .map(|node| node.id)
                                            {
                                                crate::state::store().set_node_handle_position(
                                                    &id,
                                                    HandlePositionKind::Target,
                                                    side_from_name(&value),
                                                );
                                            }
                                        },
                                        "Target handle side",
                                    )
                                    .flex_1(),
                                ))
                        }
                    },
                ))
                .child(field_row(
                    "Hit slop",
                    number_field(
                        move || {
                            crate::state::store()
                                .selected_node()
                                .and_then(|node| StudioNodeData::decode(&node.data).hit_slop)
                        },
                        move |value| {
                            if let Some(id) =
                                crate::state::store().selected_node().map(|node| node.id)
                            {
                                match value {
                                    Some(value) => crate::state::store().update_node_data(
                                        &id,
                                        "hitSlop",
                                        &JsonValue::from(value),
                                    ),
                                    None => crate::state::store().update_node_data(
                                        &id,
                                        "hitSlop",
                                        &JsonValue::Null,
                                    ),
                                }
                            }
                        },
                        "10",
                        "Handle hit slop",
                    )
                    .flex_1(),
                ))
                .child(value_row("Edges", move || {
                    let id = crate::state::store()
                        .selected_node()
                        .map_or_else(String::new, |node| node.id);
                    let known = if crate::state::store().node_by_id(&id).is_some() {
                        "connected"
                    } else {
                        "unknown"
                    };
                    let links = crate::state::store()
                        .controller
                        .with(|controller| controller.get_node_connections(id, None, None).len());
                    format!("{known} · {links} links")
                }))
        })
        .child(
            section("Flags", None)
                .child(node_toggle(
                    "Draggable",
                    move || {
                        crate::state::store()
                            .selected_node()
                            .and_then(|node| node.draggable)
                            .unwrap_or(true)
                    },
                    |_store, id, value| {
                        let patch = ControllerNodePatch {
                            draggable: value.into(),
                            ..Default::default()
                        };
                        crate::state::store().update_node_field(id, patch);
                    },
                ))
                .child(node_toggle(
                    "Connectable",
                    move || {
                        crate::state::store()
                            .selected_node()
                            .and_then(|node| node.connectable)
                            .unwrap_or(true)
                    },
                    |_store, id, value| {
                        let patch = ControllerNodePatch {
                            connectable: value.into(),
                            ..Default::default()
                        };
                        crate::state::store().update_node_field(id, patch);
                    },
                ))
                .child(node_toggle(
                    "Selectable",
                    move || {
                        crate::state::store()
                            .selected_node()
                            .and_then(|node| node.selectable)
                            .unwrap_or(true)
                    },
                    |_store, id, value| {
                        let patch = ControllerNodePatch {
                            selectable: value.into(),
                            ..Default::default()
                        };
                        crate::state::store().update_node_field(id, patch);
                    },
                ))
                .child(node_toggle(
                    "Deletable",
                    move || {
                        crate::state::store()
                            .selected_node()
                            .and_then(|node| node.deletable)
                            .unwrap_or(true)
                    },
                    |_store, id, value| {
                        let patch = ControllerNodePatch {
                            deletable: value.into(),
                            ..Default::default()
                        };
                        crate::state::store().update_node_field(id, patch);
                    },
                ))
                .child(node_toggle(
                    "Focusable",
                    move || {
                        crate::state::store()
                            .selected_node()
                            .and_then(|node| node.focusable)
                            .unwrap_or(true)
                    },
                    |_store, id, value| {
                        let patch = ControllerNodePatch {
                            focusable: value.into(),
                            ..Default::default()
                        };
                        crate::state::store().update_node_field(id, patch);
                    },
                ))
                .child(node_toggle(
                    "Hidden",
                    move || {
                        crate::state::store()
                            .selected_node()
                            .is_some_and(|node| node.hidden)
                    },
                    |_store, id, value| {
                        let patch = ControllerNodePatch {
                            hidden: value.into(),
                            ..Default::default()
                        };
                        crate::state::store().update_node_field(id, patch);
                    },
                )),
        )
        .child(when(
            move || {
                store
                    .selected_node()
                    .and_then(|node| node.parent_id)
                    .is_some()
            },
            {
                move || {
                    section("Subflow", None).child(field_row(
                        "Parent",
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                text(move || {
                                    SharedString::from(
                                        crate::state::store()
                                            .selected_node()
                                            .and_then(|node| node.parent_id)
                                            .unwrap_or_default(),
                                    )
                                })
                                .flex_1()
                                .font_family(move || {
                                    theme()
                                        .font_mono
                                        .clone()
                                        .unwrap_or_else(|| SharedString::from("monospace"))
                                })
                                .text_xs()
                                .text_color(move || theme().foreground),
                            )
                            .child(button("Detach", ButtonVariant::Default, ControlSize::Sm, {
                                move || {
                                    if let Some(id) =
                                        crate::state::store().selected_node().map(|node| node.id)
                                    {
                                        crate::state::store().replace_node_with(&id, |node| {
                                            node.parent_id = None;
                                            node.extent = None;
                                        });
                                    }
                                }
                            })),
                    ))
                }
            },
        ))
        .child(
            section("Actions", None).child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(button(
                        "Duplicate",
                        ButtonVariant::Default,
                        ControlSize::Sm,
                        || {
                            crate::state::store().duplicate_selected();
                        },
                    ))
                    .child(button(
                        "Run from",
                        ButtonVariant::Default,
                        ControlSize::Sm,
                        || {
                            let _store = crate::state::store();
                            if let Some(id) =
                                crate::state::store().selected_node().map(|node| node.id)
                            {
                                start_run(Some(&id));
                            }
                        },
                    ))
                    .child(button(
                        "Center",
                        ButtonVariant::Default,
                        ControlSize::Sm,
                        || {
                            let store = crate::state::store();
                            let (x, y) = store
                                .selected_node()
                                .map_or((0.0, 0.0), |node| (node.x, node.y));
                            crate::state::store().set_center(x, y);
                        },
                    ))
                    .child(button(
                        "Delete",
                        ButtonVariant::Danger,
                        ControlSize::Sm,
                        || {
                            crate::state::store().delete_selected();
                        },
                    )),
            ),
        )
}

/// One node flag toggle, bound to the selected node.
fn node_toggle(
    label: &'static str,
    checked: impl Fn() -> bool + Clone + 'static,
    write: fn(&Store, &str, bool),
) -> impl IntoElement {
    toggle(
        checked,
        move |value| {
            let store = crate::state::store();
            if let Some(id) = crate::state::store().selected_node().map(|node| node.id) {
                write(&store, &id, value);
            }
        },
        label,
    )
}

/// One edge flag toggle, bound to the selected edge.
fn edge_toggle(
    label: &'static str,
    checked: impl Fn() -> bool + Clone + 'static,
    write: fn(&Store, &str, bool),
) -> impl IntoElement {
    toggle(
        checked,
        move |value| {
            let store = crate::state::store();
            if let Some(id) = crate::state::store().selected_edge().map(|edge| edge.id) {
                write(&store, &id, value);
            }
        },
        label,
    )
}

fn edge_inspector() -> impl IntoElement {
    let store = crate::state::store();

    view()
        .gap_4()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    view()
                        .w(px(24.0))
                        .h(px(24.0))
                        .items_center()
                        .justify_center()
                        .rounded_sm()
                        .bg(move || theme().muted)
                        .text_color(move || theme().muted_foreground)
                        .child(icon(kind_spec(NodeKind::Branch).icon, 12.0)),
                )
                .child(
                    view()
                        .min_w(px(0.0))
                        .flex_1()
                        .flex_col()
                        .child(
                            text(move || {
                                SharedString::from(
                                    crate::state::store()
                                        .selected_edge()
                                        .map_or_else(String::new, |edge| edge.id),
                                )
                            })
                            .number_of_lines(1)
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || theme().foreground),
                        )
                        .child(
                            text(move || {
                                SharedString::from(
                                    crate::state::store().selected_edge().map_or_else(
                                        || "- → -".to_owned(),
                                        |edge| format!("{} → {}", edge.source, edge.target),
                                    ),
                                )
                            })
                            .number_of_lines(1)
                            .font_family(move || {
                                theme()
                                    .font_mono
                                    .clone()
                                    .unwrap_or_else(|| SharedString::from("monospace"))
                            })
                            .text_xs()
                            .tabular_nums()
                            .text_color(move || theme().muted_foreground),
                        ),
                )
                .child(badge(|| "edge".to_owned(), BadgeTone::Primary)),
        )
        .child(
            section("Route", None)
                .child(field_row(
                    "Kind",
                    select_field(
                        crate::catalog::EDGE_ROUTE_OPTIONS
                            .iter()
                            .map(|(route, label)| (route.as_str().to_owned(), (*label).to_owned()))
                            .collect(),
                        move || {
                            crate::state::store()
                                .selected_edge()
                                .and_then(|edge| edge.kind)
                                .map_or_else(
                                    || "bezier".to_owned(),
                                    |kind| EdgeRoute::from_edge_kind(kind).as_str().to_owned(),
                                )
                        },
                        move |value: String| {
                            if let (Some(id), Some(route)) = (
                                crate::state::store().selected_edge().map(|edge| edge.id),
                                EdgeRoute::from_name(&value),
                            ) {
                                let patch = ControllerEdgePatch {
                                    kind: route.edge_kind().into(),
                                    ..Default::default()
                                };
                                crate::state::store().update_edge_field(&id, patch);
                            }
                        },
                        "Edge route kind",
                    )
                    .flex_1(),
                ))
                .child(field_row(
                    "Type",
                    select_field(
                        select_items(EDGE_TYPE_OPTIONS),
                        move || {
                            crate::state::store()
                                .selected_edge()
                                .and_then(|edge| edge.edge_type)
                                .unwrap_or_else(|| "default".to_owned())
                        },
                        move |value: String| {
                            let Some(id) =
                                crate::state::store().selected_edge().map(|edge| edge.id)
                            else {
                                return;
                            };

                            if value == "wire" {
                                let patch = ControllerEdgePatch {
                                    edge_type: "wire".to_owned().into(),
                                    ..Default::default()
                                };
                                crate::state::store().update_edge_field(&id, patch);
                            } else {
                                crate::state::store().replace_edge_with(&id, |edge| {
                                    edge.edge_type = None;
                                });
                            }
                        },
                        "Edge content type",
                    )
                    .flex_1(),
                ))
                .child(field_row(
                    "Label",
                    text_input(
                        move || {
                            crate::state::store()
                                .selected_edge()
                                .and_then(|edge| edge.label)
                                .unwrap_or_default()
                        },
                        move |value| {
                            if let Some(id) =
                                crate::state::store().selected_edge().map(|edge| edge.id)
                            {
                                let patch = ControllerEdgePatch {
                                    label: value.into(),
                                    ..Default::default()
                                };
                                crate::state::store().update_edge_field(&id, patch);
                            }
                        },
                        "",
                        "Edge label",
                    )
                    .flex_1(),
                ))
                .child(edge_toggle(
                    "Animated",
                    move || store.selected_edge().is_some_and(|edge| edge.animated),
                    |_store, id, value| {
                        let patch = ControllerEdgePatch {
                            animated: value.into(),
                            ..Default::default()
                        };
                        crate::state::store().update_edge_field(id, patch);
                    },
                ))
                .child(edge_toggle(
                    "Label background",
                    move || {
                        crate::state::store()
                            .selected_edge()
                            .and_then(|edge| edge.label_show_bg)
                            .unwrap_or(true)
                    },
                    |_store, id, value| {
                        let patch = ControllerEdgePatch {
                            label_show_bg: value.into(),
                            ..Default::default()
                        };
                        crate::state::store().update_edge_field(id, patch);
                    },
                ))
                .child(field_row(
                    "Label padding",
                    number_field(
                        move || {
                            crate::state::store()
                                .selected_edge()
                                .and_then(|edge| edge.label_bg_padding)
                        },
                        move |value| {
                            if let (Some(value), Some(id)) = (
                                value,
                                crate::state::store().selected_edge().map(|edge| edge.id),
                            ) {
                                let patch = ControllerEdgePatch {
                                    label_bg_padding: value.into(),
                                    ..Default::default()
                                };
                                crate::state::store().update_edge_field(&id, patch);
                            }
                        },
                        "4",
                        "Label background padding",
                    )
                    .flex_1(),
                ))
                .child(field_row(
                    "Label radius",
                    number_field(
                        move || {
                            crate::state::store()
                                .selected_edge()
                                .and_then(|edge| edge.label_bg_radius)
                        },
                        move |value| {
                            if let (Some(value), Some(id)) = (
                                value,
                                crate::state::store().selected_edge().map(|edge| edge.id),
                            ) {
                                let patch = ControllerEdgePatch {
                                    label_bg_radius: value.into(),
                                    ..Default::default()
                                };
                                crate::state::store().update_edge_field(&id, patch);
                            }
                        },
                        "2",
                        "Label background radius",
                    )
                    .flex_1(),
                )),
        )
        .child(
            section("Markers", None)
                .child(marker_row(MarkerEnd::Start, "Start"))
                .child(marker_color_row(MarkerEnd::Start))
                .child(marker_row(MarkerEnd::End, "End"))
                .child(marker_color_row(MarkerEnd::End))
                .child(button(
                    "Clear markers",
                    ButtonVariant::Default,
                    ControlSize::Sm,
                    || {
                        if let Some(id) = crate::state::store().selected_edge().map(|edge| edge.id)
                        {
                            crate::state::store().clear_markers(&id);
                        }
                    },
                )),
        )
        .child(
            section("Path options", Some("kind-dependent"))
                .child(path_option_row(
                    "Offset",
                    PathOptionKey::Offset,
                    20.0,
                    "Path offset",
                ))
                .child(path_option_row(
                    "Radius",
                    PathOptionKey::BorderRadius,
                    5.0,
                    "Path corner radius",
                ))
                .child(path_option_row(
                    "Curve",
                    PathOptionKey::Curvature,
                    0.25,
                    "Path curvature",
                ))
                .child(path_option_row(
                    "Step at",
                    PathOptionKey::StepPosition,
                    0.5,
                    "Smooth step position",
                ))
                .child(center_axis_row(true))
                .child(center_axis_row(false)),
        )
        .child(
            section("Hit and paint", None)
                .child(field_row(
                    "Hit width",
                    number_field(
                        move || {
                            Some(
                                crate::state::store()
                                    .selected_edge()
                                    .and_then(|edge| edge.interaction_width)
                                    .unwrap_or(10.0),
                            )
                        },
                        move |value| {
                            if let (Some(value), Some(id)) = (
                                value,
                                crate::state::store().selected_edge().map(|edge| edge.id),
                            ) {
                                let patch = ControllerEdgePatch {
                                    interaction_width: value.into(),
                                    ..Default::default()
                                };
                                crate::state::store().update_edge_field(&id, patch);
                            }
                        },
                        "",
                        "Edge interaction width",
                    ),
                ))
                .child(field_row(
                    "Z",
                    number_field(
                        move || {
                            Some(f64::from(
                                crate::state::store()
                                    .selected_edge()
                                    .and_then(|edge| edge.z_index)
                                    .unwrap_or(0),
                            ))
                        },
                        move |value| {
                            if let (Some(value), Some(id)) = (
                                value,
                                crate::state::store().selected_edge().map(|edge| edge.id),
                            ) {
                                let patch = ControllerEdgePatch {
                                    z_index: (value as i32).into(),
                                    ..Default::default()
                                };
                                crate::state::store().update_edge_field(&id, patch);
                            }
                        },
                        "",
                        "Edge z index",
                    ),
                )),
        )
        .child(
            section("Flags", None)
                .child(edge_toggle(
                    "Selectable",
                    move || {
                        crate::state::store()
                            .selected_edge()
                            .and_then(|edge| edge.selectable)
                            .unwrap_or(true)
                    },
                    |_store, id, value| {
                        let patch = ControllerEdgePatch {
                            selectable: value.into(),
                            ..Default::default()
                        };
                        crate::state::store().update_edge_field(id, patch);
                    },
                ))
                .child(edge_toggle(
                    "Reconnectable",
                    move || {
                        crate::state::store()
                            .selected_edge()
                            .and_then(|edge| edge.reconnectable)
                            .unwrap_or(true)
                    },
                    |_store, id, value| {
                        let patch = ControllerEdgePatch {
                            reconnectable: value.into(),
                            ..Default::default()
                        };
                        crate::state::store().update_edge_field(id, patch);
                    },
                ))
                .child(edge_toggle(
                    "Deletable",
                    move || {
                        crate::state::store()
                            .selected_edge()
                            .and_then(|edge| edge.deletable)
                            .unwrap_or(true)
                    },
                    |_store, id, value| {
                        let patch = ControllerEdgePatch {
                            deletable: value.into(),
                            ..Default::default()
                        };
                        crate::state::store().update_edge_field(id, patch);
                    },
                ))
                .child(edge_toggle(
                    "Focusable",
                    move || {
                        crate::state::store()
                            .selected_edge()
                            .and_then(|edge| edge.focusable)
                            .unwrap_or(true)
                    },
                    |_store, id, value| {
                        let patch = ControllerEdgePatch {
                            focusable: value.into(),
                            ..Default::default()
                        };
                        crate::state::store().update_edge_field(id, patch);
                    },
                ))
                .child(edge_toggle(
                    "Hidden",
                    move || {
                        crate::state::store()
                            .selected_edge()
                            .is_some_and(|edge| edge.hidden)
                    },
                    |_store, id, value| {
                        let patch = ControllerEdgePatch {
                            hidden: value.into(),
                            ..Default::default()
                        };
                        crate::state::store().update_edge_field(id, patch);
                    },
                )),
        )
        .child(
            section("Actions", None).child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(button(
                        "Reverse",
                        ButtonVariant::Default,
                        ControlSize::Sm,
                        || {
                            if let Some(id) =
                                crate::state::store().selected_edge().map(|edge| edge.id)
                            {
                                crate::state::store().reverse_edge(&id);
                            }
                        },
                    ))
                    .child(button(
                        "Delete",
                        ButtonVariant::Danger,
                        ControlSize::Sm,
                        || {
                            crate::state::store().delete_selected();
                        },
                    )),
            ),
        )
}

/// The marker a selected edge carries at one end, in a binding.
fn marker_at(_store: &Store, end: MarkerEnd) -> Option<nsh_flow::EdgeMarker> {
    let edge = crate::state::store().selected_edge()?;

    match end {
        MarkerEnd::Start => edge.marker_start,
        MarkerEnd::End => edge.marker_end,
    }
}

/// One marker end's row: the cycling kind button plus its three dimension
/// fields.
fn marker_row(end: MarkerEnd, label: &'static str) -> impl IntoElement {
    let end_name = match end {
        MarkerEnd::Start => "Start",
        MarkerEnd::End => "End",
    };

    let dimension = |which: MarkerDimension| {
        let store = crate::state::store();
        move || {
            let marker = marker_at(&store, end)?;
            match which {
                MarkerDimension::Width => marker.width,
                MarkerDimension::Height => marker.height,
                MarkerDimension::StrokeWidth => marker.stroke_width,
            }
        }
    };

    field_row(
        label,
        view()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                button(
                    move || {
                        SharedString::from(marker_at(&crate::state::store(), end).map_or_else(
                            || "none".to_owned(),
                            |marker| match marker.kind {
                                MarkerType::Arrow => "arrow".to_owned(),
                                _ => "arrowClosed".to_owned(),
                            },
                        ))
                    },
                    ButtonVariant::Default,
                    ControlSize::Sm,
                    move || {
                        if let Some(id) = crate::state::store().selected_edge().map(|edge| edge.id)
                        {
                            crate::state::store().cycle_marker(&id, end);
                        }
                    },
                )
                .flex_shrink_0(),
            )
            .child(
                number_field(
                    dimension(MarkerDimension::Width),
                    move |value| {
                        if let Some(id) = crate::state::store().selected_edge().map(|edge| edge.id)
                        {
                            crate::state::store().set_marker_dimension(
                                &id,
                                end,
                                MarkerDimension::Width,
                                value,
                            );
                        }
                    },
                    "20",
                    format!("{end_name} marker width"),
                )
                .min_w(px(0.0)),
            )
            .child(
                number_field(
                    dimension(MarkerDimension::Height),
                    move |value| {
                        if let Some(id) = crate::state::store().selected_edge().map(|edge| edge.id)
                        {
                            crate::state::store().set_marker_dimension(
                                &id,
                                end,
                                MarkerDimension::Height,
                                value,
                            );
                        }
                    },
                    "20",
                    format!("{end_name} marker height"),
                )
                .min_w(px(0.0)),
            )
            .child(
                number_field(
                    dimension(MarkerDimension::StrokeWidth),
                    move |value| {
                        if let Some(id) = crate::state::store().selected_edge().map(|edge| edge.id)
                        {
                            crate::state::store().set_marker_dimension(
                                &id,
                                end,
                                MarkerDimension::StrokeWidth,
                                value,
                            );
                        }
                    },
                    "1",
                    format!("{end_name} marker stroke width"),
                )
                .min_w(px(0.0)),
            ),
    )
}

/// One marker end's color row.
fn marker_color_row(end: MarkerEnd) -> impl IntoElement {
    let store = crate::state::store();
    let end_name = match end {
        MarkerEnd::Start => "Start",
        MarkerEnd::End => "End",
    };

    field_row(
        match end {
            MarkerEnd::Start => "Start color",
            MarkerEnd::End => "End color",
        },
        text_input(
            move || {
                marker_at(&store, end)
                    .and_then(|marker| marker.color)
                    .unwrap_or_default()
            },
            move |value| {
                if let Some(id) = crate::state::store().selected_edge().map(|edge| edge.id) {
                    crate::state::store().set_marker_color(&id, end, Some(&value));
                }
            },
            "token default",
            format!("{end_name} marker color"),
        )
        .flex_1(),
    )
}

/// One path-option field.
fn path_option_row(
    label: &'static str,
    key: PathOptionKey,
    fallback: f64,
    accessibility: &'static str,
) -> impl IntoElement {
    let store = crate::state::store();

    field_row(
        label,
        number_field(
            move || {
                Some(
                    store
                        .selected_edge()
                        .and_then(|edge| edge.path_options)
                        .and_then(|options| match key {
                            PathOptionKey::Curvature => options.curvature,
                            PathOptionKey::Offset => options.offset,
                            PathOptionKey::BorderRadius => options.border_radius,
                            PathOptionKey::StepPosition => options.step_position,
                        })
                        .unwrap_or(fallback),
                )
            },
            move |value| {
                if let (Some(value), Some(id)) = (
                    value,
                    crate::state::store().selected_edge().map(|edge| edge.id),
                ) {
                    crate::state::store().set_edge_path_option(&id, key, value);
                }
            },
            "",
            accessibility,
        ),
    )
}

/// One center-axis field.
fn center_axis_row(axis_is_x: bool) -> impl IntoElement {
    let store = crate::state::store();
    let (label, accessibility) = if axis_is_x {
        ("Center X", "Path center x")
    } else {
        ("Center Y", "Path center y")
    };

    field_row(
        label,
        number_field(
            move || {
                store
                    .selected_edge()
                    .and_then(|edge| edge.path_options)
                    .and_then(|options| options.center)
                    .map(|center| if axis_is_x { center.x } else { center.y })
            },
            move |value| {
                let _store = crate::state::store();
                if let Some(id) = crate::state::store().selected_edge().map(|edge| edge.id) {
                    crate::state::store().set_edge_center_axis(&id, axis_is_x, value);
                }
            },
            "auto",
            accessibility,
        )
        .flex_1(),
    )
}

fn graph_summary() -> impl IntoElement {
    let _store = crate::state::store();

    view()
        .gap_4()
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(metric("Nodes", move || {
                    crate::state::store().stats().nodes.to_string()
                }))
                .child(metric("Edges", move || {
                    crate::state::store().stats().edges.to_string()
                }))
                .child(metric("Groups", move || {
                    crate::state::store().stats().groups.to_string()
                })),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(metric("Zoom", move || {
                    format!("{:.2}×", crate::state::store().viewport.get().zoom)
                }))
                .child(metric("Selected", move || {
                    crate::state::store().stats().selected.to_string()
                })),
        )
        .child(divider())
        .child(
            section("Viewport", None)
                .child(value_row("Now", move || {
                    let viewport = crate::state::store().viewport.get();
                    format!(
                        "{}, {} · {:.2}×",
                        viewport.x.round(),
                        viewport.y.round(),
                        viewport.zoom
                    )
                }))
                .child(value_row("Center", move || {
                    crate::state::store().canvas_center_text()
                }))
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(button(
                            "Fit graph",
                            ButtonVariant::Default,
                            ControlSize::Sm,
                            || {
                                crate::state::store().fit_graph();
                            },
                        ))
                        .child(button(
                            "Identity",
                            ButtonVariant::Default,
                            ControlSize::Sm,
                            || {
                                crate::state::store().note_viewport_gesture();
                                crate::state::store().set_viewport(Viewport {
                                    x: 0.0,
                                    y: 0.0,
                                    zoom: 1.0,
                                });
                            },
                        )),
                )
                // Viewport actions drive the controller itself (zoom steps,
                // centering, fit-bounds, size report), unlike the Fit/Identity
                // buttons above which set the viewport directly.
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            button("Zoom in", ButtonVariant::Default, ControlSize::Sm, || {
                                crate::state::store().zoom_in_viewport()
                            })
                            .test_id("viewport-zoom-in"),
                        )
                        .child(
                            button("Zoom out", ButtonVariant::Default, ControlSize::Sm, || {
                                crate::state::store().zoom_out_viewport()
                            })
                            .test_id("viewport-zoom-out"),
                        )
                        .child(
                            button(
                                "Zoom to 1.5",
                                ButtonVariant::Default,
                                ControlSize::Sm,
                                || crate::state::store().zoom_to_viewport(),
                            )
                            .test_id("viewport-zoom-to"),
                        )
                        .child(
                            button(
                                "Center selection",
                                ButtonVariant::Default,
                                ControlSize::Sm,
                                || crate::state::store().center_view_selection(),
                            )
                            .test_id("viewport-center-selection"),
                        )
                        .child(
                            button(
                                "Fit bounds",
                                ButtonVariant::Default,
                                ControlSize::Sm,
                                || crate::state::store().fit_bounds_view(),
                            )
                            .test_id("viewport-fit-bounds"),
                        )
                        .child(
                            button(
                                "Report size",
                                ButtonVariant::Default,
                                ControlSize::Sm,
                                || crate::state::store().report_view_size(),
                            )
                            .test_id("viewport-report-size"),
                        ),
                ),
        )
        .child(
            section("Snapshot", Some("controller.toSnapshot()"))
                .child(
                    text(move || SharedString::from(crate::state::store().snapshot_text.get()))
                        .text_xs()
                        .tabular_nums()
                        .text_color(move || theme().muted_foreground),
                )
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(button(
                            "Capture",
                            ButtonVariant::Default,
                            ControlSize::Sm,
                            || {
                                crate::state::store().capture_snapshot();
                            },
                        ))
                        .child(button(
                            "Restore",
                            ButtonVariant::Default,
                            ControlSize::Sm,
                            || {
                                crate::state::store().restore_snapshot();
                            },
                        )),
                ),
        )
        .child(
            section("Controller probes", Some("read-only"))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        // Probes are read-only Controller/Geometry calls reported
                        // into probeText; the second row covers intersection,
                        // edge-id, zoom and pure Geometry helpers the first row
                        // does not reach.
                        .child(
                            button("Bounds", ButtonVariant::Default, ControlSize::Sm, || {
                                crate::state::store().probe_controller(ProbeKind::Bounds);
                            })
                            .test_id("probe-bounds"),
                        )
                        .child(
                            button("Measure", ButtonVariant::Default, ControlSize::Sm, || {
                                crate::state::store().probe_controller(ProbeKind::Measure);
                            })
                            .test_id("probe-measure"),
                        )
                        .child(
                            button("Links", ButtonVariant::Default, ControlSize::Sm, || {
                                crate::state::store().probe_controller(ProbeKind::Connections);
                            })
                            .test_id("probe-links"),
                        )
                        .child(
                            button("Viewport", ButtonVariant::Default, ControlSize::Sm, || {
                                crate::state::store().probe_controller(ProbeKind::Viewport);
                            })
                            .test_id("probe-viewport"),
                        )
                        .child(
                            button("Geometry", ButtonVariant::Default, ControlSize::Sm, || {
                                crate::state::store().probe_controller(ProbeKind::Geometry);
                            })
                            .test_id("probe-geometry"),
                        )
                        .child(
                            button("Intersect", ButtonVariant::Default, ControlSize::Sm, || {
                                crate::state::store().probe_controller(ProbeKind::Intersect);
                            })
                            .test_id("probe-intersect"),
                        )
                        .child(
                            button(
                                "Intersect rect",
                                ButtonVariant::Default,
                                ControlSize::Sm,
                                || {
                                    crate::state::store()
                                        .probe_controller(ProbeKind::IntersectRect);
                                },
                            )
                            .test_id("probe-intersect-rect"),
                        )
                        .child(
                            button(
                                "Node intersect",
                                ButtonVariant::Default,
                                ControlSize::Sm,
                                || {
                                    crate::state::store()
                                        .probe_controller(ProbeKind::NodeIntersect);
                                },
                            )
                            .test_id("probe-node-intersect"),
                        )
                        .child(
                            button("Edge id", ButtonVariant::Default, ControlSize::Sm, || {
                                crate::state::store().probe_controller(ProbeKind::EdgeId);
                            })
                            .test_id("probe-edge-id"),
                        )
                        .child(
                            button("Zoom", ButtonVariant::Default, ControlSize::Sm, || {
                                crate::state::store().probe_controller(ProbeKind::Zoom);
                            })
                            .test_id("probe-zoom"),
                        )
                        .child(
                            button(
                                "Flow to screen",
                                ButtonVariant::Default,
                                ControlSize::Sm,
                                || {
                                    crate::state::store().probe_controller(ProbeKind::FlowToScreen);
                                },
                            )
                            .test_id("probe-flow-to-screen"),
                        )
                        .child(
                            button(
                                "Zoom around",
                                ButtonVariant::Default,
                                ControlSize::Sm,
                                || {
                                    crate::state::store().probe_controller(ProbeKind::ZoomAround);
                                },
                            )
                            .test_id("probe-zoom-around"),
                        )
                        .child(
                            button("Geom edge", ButtonVariant::Default, ControlSize::Sm, || {
                                crate::state::store().probe_controller(ProbeKind::GeomEdge);
                            })
                            .test_id("probe-geom-edge"),
                        )
                        .child(
                            button(
                                "Geom reconnect",
                                ButtonVariant::Default,
                                ControlSize::Sm,
                                || {
                                    crate::state::store()
                                        .probe_controller(ProbeKind::GeomReconnect);
                                },
                            )
                            .test_id("probe-geom-reconnect"),
                        ),
                )
                .child(
                    text(move || SharedString::from(crate::state::store().probe_text.get()))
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
        // Batch actions go through updateNodes/updateEdges/updateEdgeData in
        // one notification each and report into the same probeText readout.
        .child(
            section("Batch writes", Some("controller batches")).child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        button(
                            "Batch nodes",
                            ButtonVariant::Default,
                            ControlSize::Sm,
                            || crate::state::store().batch_update_nodes(),
                        )
                        .test_id("batch-update-nodes"),
                    )
                    .child(
                        button(
                            "Batch edges",
                            ButtonVariant::Default,
                            ControlSize::Sm,
                            || crate::state::store().batch_update_edges(),
                        )
                        .test_id("batch-update-edges"),
                    )
                    .child(
                        button(
                            "Patch edge data",
                            ButtonVariant::Default,
                            ControlSize::Sm,
                            || crate::state::store().patch_selected_edge_data(),
                        )
                        .test_id("patch-edge-data"),
                    ),
            ),
        )
        .child(
            section("Selection", None)
                .child(
                    text(move || SharedString::from(crate::state::store().selection_text()))
                        .text_xs()
                        .tabular_nums()
                        .text_color(move || theme().muted_foreground),
                )
                .child(empty(
                    "Nothing selected",
                    Some("Press a node or an edge; the inspector follows the selection."),
                )),
        )
        .child(
            section("Edges", Some("select to inspect"))
                .child(each(
                    crate::state::store().edges,
                    |edge: &nsh_flow::ControllerEdge| edge.id.clone(),
                    |edge, _index| {
                        let id = edge.get_untracked().id.clone();
                        let test_id = format!("graph-edge-{id}");

                        list_item(move || crate::state::store().select_edge(&id))
                            .accessibility_label(move || {
                                SharedString::from(format!(
                                    "Select edge {}",
                                    edge.with(|edge| edge.id.clone())
                                ))
                            })
                            .test_id(&test_id)
                            .child(
                                view()
                                    .min_w(px(0.0))
                                    .flex_1()
                                    .flex_col()
                                    .items_start()
                                    .child(
                                        text(move || {
                                            SharedString::from(edge.with(|edge| edge.id.clone()))
                                        })
                                        .number_of_lines(1)
                                        .text_xs()
                                        .text_color(move || theme().foreground),
                                    )
                                    .child(
                                        text(move || {
                                            SharedString::from(edge.with(|edge| {
                                                format!("{} → {}", edge.source, edge.target)
                                            }))
                                        })
                                        .number_of_lines(1)
                                        .font_family(move || {
                                            theme()
                                                .font_mono
                                                .clone()
                                                .unwrap_or_else(|| SharedString::from("monospace"))
                                        })
                                        .text_xs()
                                        .tabular_nums()
                                        .text_color(move || theme().muted_foreground),
                                    ),
                            )
                    },
                ))
                .child(when(
                    move || crate::state::store().edges.with(|edges| edges.is_empty()),
                    || empty("No edges", Some("Connect two handles to add one.")),
                )),
        )
        .child(section("Danger", None).child(button(
            "Reset graph to seed",
            ButtonVariant::Danger,
            ControlSize::Sm,
            || crate::state::store().reset_graph(),
        )))
}

fn inspect_pane() -> impl IntoElement {
    when(
        move || crate::state::store().selected_node().is_some(),
        node_inspector,
    )
    .otherwise(|| {
        when(
            move || crate::state::store().selected_edge().is_some(),
            edge_inspector,
        )
        .otherwise(graph_summary)
    })
}

/// One Canvas-tab toggle bound to a store signal.
fn option_toggle(
    label: &'static str,
    read: fn(&Store) -> bool,
    write: fn(&Store, bool),
) -> impl IntoElement {
    toggle(
        move || read(&crate::state::store()),
        move |value| write(&crate::state::store(), value),
        label,
    )
}

/// One Canvas-tab number field bound to a plain store signal; clearing the
/// field leaves the value unchanged, as the TSX guards do.
fn float_field_row(
    label: &'static str,
    accessibility: &'static str,
    read: fn(&Store) -> f64,
    write: fn(&Store, f64),
) -> impl IntoElement {
    field_row(
        label,
        number_field(
            move || Some(read(&crate::state::store())),
            move |value| {
                if let Some(value) = value {
                    write(&crate::state::store(), value);
                }
            },
            "",
            accessibility,
        )
        .flex_1(),
    )
}

/// One Canvas-tab number field bound to a nullable store signal; clearing
/// the field stores `None`, restoring the token/default look.
fn nullable_field_row(
    label: &'static str,
    placeholder: &'static str,
    accessibility: &'static str,
    read: fn(&Store) -> Option<f64>,
    write: fn(&Store, Option<f64>),
) -> impl IntoElement {
    field_row(
        label,
        number_field(
            move || read(&crate::state::store()),
            move |value| write(&crate::state::store(), value),
            placeholder,
            accessibility,
        )
        .flex_1(),
    )
}

/// One Canvas-tab text field bound to a store signal.
fn text_field_row(
    label: &'static str,
    placeholder: &'static str,
    accessibility: &'static str,
    read: fn(&Store) -> String,
    write: fn(&Store, String),
) -> impl IntoElement {
    field_row(
        label,
        text_input(
            move || read(&crate::state::store()),
            move |value| write(&crate::state::store(), value),
            placeholder,
            accessibility,
        )
        .flex_1(),
    )
}

fn canvas_pane() -> impl IntoElement {
    let _store = crate::state::store();

    view()
        .gap_4()
        .child(
            section("Interaction", None)
                .child(option_toggle(
                    "Interactive",
                    |s| s.interactive.get(),
                    |s, v| s.interactive.set(v),
                ))
                .child(option_toggle(
                    "Nodes draggable",
                    |s| s.nodes_draggable.get(),
                    |s, v| s.nodes_draggable.set(v),
                ))
                .child(option_toggle(
                    "Nodes connectable",
                    |s| s.nodes_connectable.get(),
                    |s, v| s.nodes_connectable.set(v),
                ))
                .child(option_toggle(
                    "Elements selectable",
                    |s| s.elements_selectable.get(),
                    |s, v| s.elements_selectable.set(v),
                ))
                .child(option_toggle(
                    "Pan on drag",
                    |s| s.pan_on_drag.get(),
                    |s, v| s.pan_on_drag.set(v),
                ))
                .child(option_toggle(
                    "Pan on scroll",
                    |s| s.pan_on_scroll.get(),
                    |s, v| s.pan_on_scroll.set(v),
                ))
                // Wheel and pinch rates: Pan speed scales panOnScroll deltas,
                // and the pinch toggle gates trackpad pinch zoom separately
                // from zoomOnScroll.
                .child(float_field_row(
                    "Pan speed",
                    "Pan on scroll speed",
                    |s| s.pan_on_scroll_speed.get(),
                    |s, v| s.pan_on_scroll_speed.set(v),
                ))
                .child(option_toggle(
                    "Zoom on pinch",
                    |s| s.zoom_on_pinch.get(),
                    |s, v| s.zoom_on_pinch.set(v),
                ))
                .child(option_toggle(
                    "Animate viewport",
                    |s| s.animate_viewport.get(),
                    |s, v| s.animate_viewport.set(v),
                ))
                .child(option_toggle(
                    "Select nodes on drag",
                    |s| s.select_nodes_on_drag.get(),
                    |s, v| s.select_nodes_on_drag.set(v),
                ))
                .child(option_toggle(
                    "Zoom on scroll",
                    |s| s.zoom_on_scroll.get(),
                    |s, v| s.zoom_on_scroll.set(v),
                ))
                .child(option_toggle(
                    "Zoom on double press",
                    |s| s.zoom_on_double_click.get(),
                    |s, v| s.zoom_on_double_click.set(v),
                ))
                .child(option_toggle(
                    "Selection on drag",
                    |s| s.selection_on_drag.get(),
                    |s, v| s.selection_on_drag.set(v),
                ))
                .child(option_toggle(
                    "Live tracking",
                    |s| s.live_tracking.get(),
                    |s, v| s.live_tracking.set(v),
                ))
                .child(option_toggle(
                    "Auto-pan node drag",
                    |s| s.auto_pan_on_node_drag.get(),
                    |s, v| s.auto_pan_on_node_drag.set(v),
                ))
                .child(option_toggle(
                    "Auto-pan connect",
                    |s| s.auto_pan_on_connect.get(),
                    |s, v| s.auto_pan_on_connect.set(v),
                ))
                .child(option_toggle(
                    "Auto-pan selection",
                    |s| s.auto_pan_on_selection.get(),
                    |s, v| s.auto_pan_on_selection.set(v),
                ))
                .child(float_field_row(
                    "Auto-pan speed",
                    "Auto-pan speed",
                    |s| s.auto_pan_speed.get(),
                    |s, v| s.auto_pan_speed.set(v),
                ))
                .child(option_toggle(
                    "Limit pan to extent",
                    |s| s.translate_extent_on.get(),
                    |s, v| s.translate_extent_on.set(v),
                ))
                .child(option_toggle(
                    "Node resize controls",
                    |s| s.show_resize_controls.get(),
                    |s, v| s.show_resize_controls.set(v),
                ))
                .child(field_row(
                    "Pan mode",
                    segmented(
                        &[
                            (PanOnScrollMode::Free, "Free"),
                            (PanOnScrollMode::Vertical, "Vertical"),
                            (PanOnScrollMode::Horizontal, "Horizontal"),
                        ],
                        move || crate::state::store().pan_on_scroll_mode.get(),
                        move |value| crate::state::store().pan_on_scroll_mode.set(value),
                    )
                    .flex_1(),
                ))
                // Animated-dash replay cap: 30 fps is the library default and
                // keeps an idle canvas cheap; Uncapped replays at display
                // rate for a perfectly smooth march, at noticeably more CPU
                // while an animated edge is on screen (compare in Activity
                // Monitor).
                .child(field_row(
                    "Dash rate",
                    select_field(
                        vec![
                            ("10".to_owned(), "10 fps".to_owned()),
                            ("30".to_owned(), "30 fps".to_owned()),
                            ("60".to_owned(), "60 fps".to_owned()),
                            ("0".to_owned(), "Uncapped".to_owned()),
                        ],
                        move || (crate::state::store().dash_frame_rate.get() as i64).to_string(),
                        move |value: String| {
                            if let Ok(rate) = value.parse::<f64>() {
                                crate::state::store().dash_frame_rate.set(rate);
                            }
                        },
                        "Dash frame rate",
                    )
                    .flex_1(),
                )),
        )
        .child(
            section("Layout", None)
                .child(option_toggle(
                    "Snap to grid",
                    |s| s.snap_enabled.get(),
                    |s, v| s.snap_enabled.set(v),
                ))
                .child(option_toggle(
                    "Node extent",
                    |s| s.extent_enabled.get(),
                    |s, v| s.extent_enabled.set(v),
                ))
                .child(option_toggle(
                    "Render Only Visible Elements",
                    |s| s.culling.get(),
                    |s, v| s.culling.set(v),
                ))
                .child(option_toggle(
                    "Elevate selected nodes",
                    |s| s.elevate_nodes.get(),
                    |s, v| s.elevate_nodes.set(v),
                ))
                .child(option_toggle(
                    "Elevate selected edges",
                    |s| s.elevate_edges.get(),
                    |s, v| s.elevate_edges.set(v),
                ))
                .child(field_row(
                    "Z mode",
                    segmented(
                        &[
                            (ZIndexMode::Auto, "Auto"),
                            (ZIndexMode::Basic, "Basic"),
                            (ZIndexMode::Manual, "Manual"),
                        ],
                        move || crate::state::store().z_index_mode.get(),
                        move |value| crate::state::store().z_index_mode.set(value),
                    )
                    .flex_1(),
                ))
                .child(field_row(
                    "Select",
                    segmented(
                        &[
                            (SelectionMode::Partial, "Overlap"),
                            (SelectionMode::Full, "Contain"),
                        ],
                        move || crate::state::store().selection_mode.get(),
                        move |value| crate::state::store().selection_mode.set(value),
                    )
                    .flex_1(),
                )),
        )
        .child(
            section("Connect", None)
                .child(field_row(
                    "Mode",
                    segmented(
                        &[
                            (ConnectionMode::Strict, "Strict"),
                            (ConnectionMode::Loose, "Loose"),
                        ],
                        move || crate::state::store().connection_mode.get(),
                        move |value| crate::state::store().connection_mode.set(value),
                    )
                    .flex_1(),
                ))
                .child(field_row(
                    "Line",
                    select_field(
                        CONNECTION_LINE_OPTIONS
                            .iter()
                            .map(|(route, label)| (route.as_str().to_owned(), (*label).to_owned()))
                            .collect(),
                        move || {
                            EdgeRoute::from_edge_kind(
                                crate::state::store().connection_line_kind.get(),
                            )
                            .as_str()
                            .to_owned()
                        },
                        move |value: String| {
                            if let Some(route) = EdgeRoute::from_name(&value) {
                                crate::state::store()
                                    .connection_line_kind
                                    .set(route.edge_kind());
                            }
                        },
                        "Connection line kind",
                    )
                    .flex_1(),
                ))
                .child(option_toggle(
                    "Connect on click",
                    |s| s.connect_on_click.get(),
                    |s, v| s.connect_on_click.set(v),
                ))
                .child(option_toggle(
                    "Edges reconnectable",
                    |s| s.edges_reconnectable.get(),
                    |s, v| s.edges_reconnectable.set(v),
                ))
                .child(option_toggle(
                    "Custom preview line",
                    |s| s.custom_connection_line.get(),
                    |s, v| s.custom_connection_line.set(v),
                ))
                .child(option_toggle(
                    "Allow cycles",
                    |s| s.allow_cycles.get(),
                    |s, v| s.allow_cycles.set(v),
                ))
                // Per-handle connectability gates and the preview line's
                // container class / edge hit width live here so connection
                // behaviour is tunable in one place.
                .child(option_toggle(
                    "Handle connectable",
                    |s| s.handle_connectable.get(),
                    |s, v| s.handle_connectable.set(v),
                ))
                .child(option_toggle(
                    "Handle connectable start",
                    |s| s.handle_connectable_start.get(),
                    |s, v| s.handle_connectable_start.set(v),
                ))
                .child(option_toggle(
                    "Handle connectable end",
                    |s| s.handle_connectable_end.get(),
                    |s, v| s.handle_connectable_end.set(v),
                ))
                .child(text_field_row(
                    "Line class",
                    "container class",
                    "Connection line container class",
                    |s| s.connection_line_container_class.get(),
                    |s, v| s.connection_line_container_class.set(v),
                ))
                .child(float_field_row(
                    "Edge hit width",
                    "Edge interaction width",
                    |s| s.edge_interaction_width.get(),
                    |s, v| s.edge_interaction_width.set(v),
                ))
                .child(field_row(
                    "Max links",
                    number_field(
                        move || Some(crate::state::store().max_connections.get()),
                        move |value| {
                            if let Some(value) = value {
                                crate::state::store().max_connections.set(value);
                            }
                        },
                        "",
                        "Max connections",
                    )
                    .flex_1(),
                ))
                .child(field_row(
                    "Snap radius",
                    number_field(
                        move || Some(crate::state::store().connection_radius.get()),
                        move |value| {
                            if let Some(value) = value {
                                crate::state::store().connection_radius.set(value);
                            }
                        },
                        "",
                        "Connection radius",
                    )
                    .flex_1(),
                ))
                .child(field_row(
                    "Re-link radius",
                    number_field(
                        move || Some(crate::state::store().reconnect_radius.get()),
                        move |value| {
                            if let Some(value) = value {
                                crate::state::store().reconnect_radius.set(value);
                            }
                        },
                        "",
                        "Reconnect radius",
                    )
                    .flex_1(),
                )),
        )
        .child(
            section("Chrome", None)
                .child(field_row(
                    "Grid",
                    segmented(
                        &[
                            (BackgroundVariant::Dots, "Dots"),
                            (BackgroundVariant::Lines, "Lines"),
                            (BackgroundVariant::Cross, "Cross"),
                        ],
                        move || crate::state::store().grid_variant.get(),
                        move |value| crate::state::store().grid_variant.set(value),
                    )
                    .flex_1(),
                ))
                // Built-in edge labels avoid overlaps only when set: Hide
                // moves a colliding label along its route or hides it, Dodge
                // also offsets it beside the route, and Off keeps the
                // midpoint. The Demos tab's crowded labels action seeds a
                // colliding set; off is the default so the common canvas pays
                // no collision pass cost.
                .child(field_row(
                    "Label collision",
                    select_field(
                        vec![
                            ("off".to_owned(), "Off".to_owned()),
                            ("hide".to_owned(), "Hide".to_owned()),
                            ("dodge".to_owned(), "Dodge".to_owned()),
                        ],
                        move || match crate::state::store().label_collision.get() {
                            Some(LabelCollision::Hide) => "hide".to_owned(),
                            Some(LabelCollision::Dodge) => "dodge".to_owned(),
                            _ => "off".to_owned(),
                        },
                        move |value: String| {
                            let next = match value.as_str() {
                                "hide" => Some(LabelCollision::Hide),
                                "dodge" => Some(LabelCollision::Dodge),
                                _ => None,
                            };
                            crate::state::store().label_collision.set(next);
                        },
                        "Label collision",
                    )
                    .flex_1(),
                ))
                .child(option_toggle(
                    "Minimap edges",
                    |s| s.show_minimap_edges.get(),
                    |s, v| s.show_minimap_edges.set(v),
                ))
                .child(option_toggle(
                    "Protect start node from delete",
                    |s| s.protect_start.get(),
                    |s, v| s.protect_start.set(v),
                ))
                .child(option_toggle(
                    "Verbose pointer events",
                    |s| s.verbose_events.get(),
                    |s, v| s.verbose_events.set(v),
                ))
                .child(option_toggle(
                    "Zoom buttons",
                    |s| s.show_zoom_buttons.get(),
                    |s, v| s.show_zoom_buttons.set(v),
                ))
                .child(option_toggle(
                    "Fit button",
                    |s| s.show_fit_button.get(),
                    |s, v| s.show_fit_button.set(v),
                ))
                .child(option_toggle(
                    "Lock button",
                    |s| s.show_interactive_button.get(),
                    |s, v| s.show_interactive_button.set(v),
                ))
                .child(option_toggle(
                    "Minimap inverse pan",
                    |s| s.minimap_inverse_pan.get(),
                    |s, v| s.minimap_inverse_pan.set(v),
                ))
                .child(field_row(
                    "Map zoom step",
                    number_field(
                        move || Some(crate::state::store().minimap_zoom_step.get()),
                        move |value| {
                            if let Some(value) = value {
                                crate::state::store().minimap_zoom_step.set(value);
                            }
                        },
                        "",
                        "Minimap zoom step",
                    )
                    .flex_1(),
                ))
                .child(field_row(
                    "Status panel",
                    select_field(
                        panel_position_options(),
                        move || {
                            panel_position_name(crate::state::store().status_panel_position.get())
                                .to_owned()
                        },
                        move |value: String| {
                            if let Some(position) = panel_position_from_name(&value) {
                                crate::state::store().status_panel_position.set(position);
                            }
                        },
                        "Status panel position",
                    )
                    .flex_1(),
                ))
                // Marker ink and attribution: an empty marker color falls back
                // to the token ink, and builtInAttribution swaps the custom
                // attribution for the library's own mark at the chosen panel
                // position.
                .child(text_field_row(
                    "Marker color",
                    "token default",
                    "Default marker color",
                    |s| s.default_marker_color.get(),
                    |s, v| s.default_marker_color.set(v),
                ))
                .child(field_row(
                    "Attribution",
                    select_field(
                        panel_position_options(),
                        move || {
                            panel_position_name(crate::state::store().attribution_position.get())
                                .to_owned()
                        },
                        move |value: String| {
                            if let Some(position) = panel_position_from_name(&value) {
                                crate::state::store().attribution_position.set(position);
                            }
                        },
                        "Attribution position",
                    )
                    .flex_1(),
                ))
                .child(option_toggle(
                    "Built-in attribution",
                    |s| s.built_in_attribution.get(),
                    |s, v| s.built_in_attribution.set(v),
                ))
                .child(option_toggle(
                    "Custom button disabled",
                    |s| s.custom_button_disabled.get(),
                    |s, v| s.custom_button_disabled.set(v),
                ))
                .child(option_toggle(
                    "Custom button selected",
                    |s| s.custom_button_selected.get(),
                    |s, v| s.custom_button_selected.set(v),
                )),
        )
        // Background pattern density and inks: null gap/size and empty colors
        // fall back to the theme grid tokens, so clearing a field restores the
        // token look instead of hiding the pattern.
        .child(
            section("Background", Some("empty = token default"))
                .child(nullable_field_row(
                    "Gap",
                    "token",
                    "Background gap",
                    |s| s.background_gap.get(),
                    |s, v| s.background_gap.set(v),
                ))
                .child(nullable_field_row(
                    "Size",
                    "token",
                    "Background size",
                    |s| s.background_size.get(),
                    |s, v| s.background_size.set(v),
                ))
                .child(float_field_row(
                    "Offset X",
                    "Background offset x",
                    |s| s.background_offset_x.get(),
                    |s, v| s.background_offset_x.set(v),
                ))
                .child(float_field_row(
                    "Offset Y",
                    "Background offset y",
                    |s| s.background_offset_y.get(),
                    |s, v| s.background_offset_y.set(v),
                ))
                .child(text_field_row(
                    "Pattern color",
                    "token ink",
                    "Background pattern color",
                    |s| s.background_color.get(),
                    |s, v| s.background_color.set(v),
                ))
                .child(text_field_row(
                    "Bg color",
                    "token",
                    "Background background color",
                    |s| s.background_bg_color.get(),
                    |s, v| s.background_bg_color.set(v),
                )),
        )
        // MiniMap inks and stroke widths: empty/null falls back to the minimap
        // tokens and built-in widths.
        .child(
            section("MiniMap", Some("empty = token default"))
                .child(text_field_row(
                    "Node color",
                    "token",
                    "Minimap node color",
                    |s| s.minimap_node_color.get(),
                    |s, v| s.minimap_node_color.set(v),
                ))
                .child(text_field_row(
                    "Node stroke",
                    "token",
                    "Minimap node stroke color",
                    |s| s.minimap_node_stroke_color.get(),
                    |s, v| s.minimap_node_stroke_color.set(v),
                ))
                .child(nullable_field_row(
                    "Stroke width",
                    "default",
                    "Minimap node stroke width",
                    |s| s.minimap_node_stroke_width.get(),
                    |s, v| s.minimap_node_stroke_width.set(v),
                ))
                .child(text_field_row(
                    "Bg color",
                    "token",
                    "Minimap background color",
                    |s| s.minimap_bg_color.get(),
                    |s, v| s.minimap_bg_color.set(v),
                ))
                .child(text_field_row(
                    "Mask color",
                    "token",
                    "Minimap mask color",
                    |s| s.minimap_mask_color.get(),
                    |s, v| s.minimap_mask_color.set(v),
                ))
                .child(text_field_row(
                    "Mask stroke",
                    "token",
                    "Minimap mask stroke color",
                    |s| s.minimap_mask_stroke_color.get(),
                    |s, v| s.minimap_mask_stroke_color.set(v),
                ))
                .child(nullable_field_row(
                    "Mask width",
                    "default",
                    "Minimap mask stroke width",
                    |s| s.minimap_mask_stroke_width.get(),
                    |s, v| s.minimap_mask_stroke_width.set(v),
                )),
        )
        // Toolbars: alignment plus which selection the toolbar anchors to
        // (selection, one node/edge, or a fixed node list).
        .child(
            section("Toolbars", None)
                .child(field_row(
                    "Node align",
                    select_field(
                        select_items(ALIGN_OPTIONS),
                        move || {
                            align_name(crate::state::store().node_toolbar_align.get()).to_owned()
                        },
                        move |value: String| {
                            if let Some(align) = align_from_name(&value) {
                                crate::state::store().node_toolbar_align.set(align);
                            }
                        },
                        "Node toolbar align",
                    )
                    .flex_1(),
                ))
                .child(option_toggle(
                    "Node toolbar visible",
                    |s| s.node_toolbar_visible.get(),
                    |s, v| s.node_toolbar_visible.set(v),
                ))
                .child(field_row(
                    "Node anchor",
                    select_field(
                        vec![
                            ("selection".to_owned(), "Selection".to_owned()),
                            ("node".to_owned(), "Node".to_owned()),
                            ("nodes".to_owned(), "Nodes".to_owned()),
                        ],
                        move || match crate::state::store().node_toolbar_anchor.get() {
                            NodeToolbarAnchor::Node => "node".to_owned(),
                            NodeToolbarAnchor::Nodes => "nodes".to_owned(),
                            NodeToolbarAnchor::Selection => "selection".to_owned(),
                        },
                        move |value: String| {
                            let anchor = match value.as_str() {
                                "node" => NodeToolbarAnchor::Node,
                                "nodes" => NodeToolbarAnchor::Nodes,
                                _ => NodeToolbarAnchor::Selection,
                            };
                            crate::state::store().node_toolbar_anchor.set(anchor);
                        },
                        "Node toolbar anchor",
                    )
                    .flex_1(),
                ))
                .child(field_row(
                    "Edge align",
                    select_field(
                        select_items(ALIGN_OPTIONS),
                        move || {
                            align_name(crate::state::store().edge_toolbar_align.get()).to_owned()
                        },
                        move |value: String| {
                            if let Some(align) = align_from_name(&value) {
                                crate::state::store().edge_toolbar_align.set(align);
                            }
                        },
                        "Edge toolbar align",
                    )
                    .flex_1(),
                ))
                .child(option_toggle(
                    "Edge toolbar visible",
                    |s| s.edge_toolbar_visible.get(),
                    |s, v| s.edge_toolbar_visible.set(v),
                ))
                .child(field_row(
                    "Edge anchor",
                    select_field(
                        vec![
                            ("selection".to_owned(), "Selection".to_owned()),
                            ("edge".to_owned(), "Edge".to_owned()),
                        ],
                        move || match crate::state::store().edge_toolbar_anchor.get() {
                            EdgeToolbarAnchor::Edge => "edge".to_owned(),
                            EdgeToolbarAnchor::Selection => "selection".to_owned(),
                        },
                        move |value: String| {
                            let anchor = if value == "edge" {
                                EdgeToolbarAnchor::Edge
                            } else {
                                EdgeToolbarAnchor::Selection
                            };
                            crate::state::store().edge_toolbar_anchor.set(anchor);
                        },
                        "Edge toolbar anchor",
                    )
                    .flex_1(),
                )),
        )
        // Resizer and resize control share these props; visibility is split so
        // the resizer outline and the corner control can be shown separately.
        // Null max sizes are unbounded and an empty color uses the token ink.
        .child(
            section("Resizer", Some("empty = token default"))
                .child(text_field_row(
                    "Color",
                    "token ink",
                    "Resize color",
                    |s| s.resize_color.get(),
                    |s, v| s.resize_color.set(v),
                ))
                .child(option_toggle(
                    "Resizer visible",
                    |s| s.resizer_visible.get(),
                    |s, v| s.resizer_visible.set(v),
                ))
                .child(option_toggle(
                    "Resize control visible",
                    |s| s.resize_control_visible.get(),
                    |s, v| s.resize_control_visible.set(v),
                ))
                .child(nullable_field_row(
                    "Max width",
                    "unbounded",
                    "Resize max width",
                    |s| s.resize_max_width.get(),
                    |s, v| s.resize_max_width.set(v),
                ))
                .child(nullable_field_row(
                    "Max height",
                    "unbounded",
                    "Resize max height",
                    |s| s.resize_max_height.get(),
                    |s, v| s.resize_max_height.set(v),
                ))
                .child(option_toggle(
                    "Keep aspect",
                    |s| s.resize_keep_aspect.get(),
                    |s, v| s.resize_keep_aspect.set(v),
                ))
                .child(option_toggle(
                    "Auto scale",
                    |s| s.resize_auto_scale.get(),
                    |s, v| s.resize_auto_scale.set(v),
                ))
                .child(option_toggle(
                    "Resize allowed",
                    |s| s.resize_allowed.get(),
                    |s, v| s.resize_allowed.set(v),
                ))
                .child(field_row(
                    "Position",
                    select_field(
                        select_items(RESIZE_POSITION_OPTIONS),
                        move || {
                            resize_position_name(
                                crate::state::store().resize_control_position.get(),
                            )
                            .to_owned()
                        },
                        move |value: String| {
                            if let Some(position) = resize_position_from_name(&value) {
                                crate::state::store().resize_control_position.set(position);
                            }
                        },
                        "Resize control position",
                    )
                    .flex_1(),
                ))
                .child(field_row(
                    "Variant",
                    select_field(
                        vec![
                            ("handle".to_owned(), "Handle".to_owned()),
                            ("line".to_owned(), "Line".to_owned()),
                        ],
                        move || match crate::state::store().resize_control_variant.get() {
                            ResizeControlVariant::Line => "line".to_owned(),
                            _ => "handle".to_owned(),
                        },
                        move |value: String| {
                            let variant = if value == "line" {
                                ResizeControlVariant::Line
                            } else {
                                ResizeControlVariant::Handle
                            };
                            crate::state::store().resize_control_variant.set(variant);
                        },
                        "Resize control variant",
                    )
                    .flex_1(),
                ))
                .child(field_row(
                    "Direction",
                    select_field(
                        vec![
                            ("".to_owned(), "Any".to_owned()),
                            ("horizontal".to_owned(), "Horizontal".to_owned()),
                            ("vertical".to_owned(), "Vertical".to_owned()),
                        ],
                        move || match crate::state::store().resize_control_direction.get() {
                            Some(ResizeDirection::Horizontal) => "horizontal".to_owned(),
                            Some(ResizeDirection::Vertical) => "vertical".to_owned(),
                            _ => String::new(),
                        },
                        move |value: String| {
                            let direction = match value.as_str() {
                                "horizontal" => Some(ResizeDirection::Horizontal),
                                "vertical" => Some(ResizeDirection::Vertical),
                                _ => None,
                            };
                            crate::state::store()
                                .resize_control_direction
                                .set(direction);
                        },
                        "Resize control direction",
                    )
                    .flex_1(),
                )),
        )
        .child(
            section("Keyboard", Some("empty = library default"))
                // Focus stops and activation keys: disableKeyboardA11y turns
                // the whole keyboard accessibility layer off, and
                // autoPanOnNodeFocus pans a focused node into view.
                .child(option_toggle(
                    "Nodes focusable",
                    |s| s.nodes_focusable.get(),
                    |s, v| s.nodes_focusable.set(v),
                ))
                .child(option_toggle(
                    "Edges focusable",
                    |s| s.edges_focusable.get(),
                    |s, v| s.edges_focusable.set(v),
                ))
                .child(option_toggle(
                    "Disable keyboard a11y",
                    |s| s.disable_keyboard_a11y.get(),
                    |s, v| s.disable_keyboard_a11y.set(v),
                ))
                .child(option_toggle(
                    "Auto-pan on node focus",
                    |s| s.auto_pan_on_node_focus.get(),
                    |s, v| s.auto_pan_on_node_focus.set(v),
                ))
                .child(field_row(
                    "Delete key",
                    text_input(
                        move || crate::state::store().delete_key_code.get(),
                        move |value| crate::state::store().delete_key_code.set(value),
                        "Backspace",
                        "Delete key code",
                    )
                    .flex_1(),
                ))
                .child(field_row(
                    "Selection key",
                    text_input(
                        move || crate::state::store().selection_key_code.get(),
                        move |value| crate::state::store().selection_key_code.set(value),
                        "Shift",
                        "Selection key code",
                    )
                    .flex_1(),
                ))
                .child(field_row(
                    "Multi-select key",
                    text_input(
                        move || crate::state::store().multi_selection_key_code.get(),
                        move |value| crate::state::store().multi_selection_key_code.set(value),
                        "Meta",
                        "Multi-select key code",
                    )
                    .flex_1(),
                ))
                .child(text_field_row(
                    "Zoom key",
                    "always on",
                    "Zoom activation key code",
                    |s| s.zoom_activation_key_code.get(),
                    |s, v| s.zoom_activation_key_code.set(v),
                ))
                .child(text_field_row(
                    "Pan key",
                    "always on",
                    "Pan activation key code",
                    |s| s.pan_activation_key_code.get(),
                    |s, v| s.pan_activation_key_code.set(v),
                )),
        )
        .child(
            section("Read once at mount", Some("fixed for this session"))
                .child(value_row("Zoom", || "0.2 – 2.5".to_owned()))
                .child(value_row("Origin", || "0, 0".to_owned()))
                // Mount-time drag thresholds: node, pane and connection drags
                // each start after 1pt, matching the values the canvas was
                // mounted with.
                .child(value_row("Node drag", || "1".to_owned()))
                .child(value_row("Pane drag", || "1".to_owned()))
                .child(value_row("Connect drag", || "1".to_owned()))
                .child(value_row("Gestures", || "live samples on".to_owned()))
                .child(value_row("Delete", || "Backspace / Delete".to_owned())),
        )
}

/// A status panel position's select value.
fn panel_position_name(position: PanelPosition) -> &'static str {
    match position {
        PanelPosition::TopLeft => "topLeft",
        PanelPosition::TopCenter => "topCenter",
        PanelPosition::TopRight => "topRight",
        PanelPosition::CenterLeft => "centerLeft",
        PanelPosition::CenterRight => "centerRight",
        PanelPosition::BottomLeft => "bottomLeft",
        PanelPosition::BottomCenter => "bottomCenter",
        PanelPosition::BottomRight => "bottomRight",
        _ => "topLeft",
    }
}

/// The status panel position named by a select value.
fn panel_position_from_name(name: &str) -> Option<PanelPosition> {
    Some(match name {
        "topLeft" => PanelPosition::TopLeft,
        "topCenter" => PanelPosition::TopCenter,
        "topRight" => PanelPosition::TopRight,
        "centerLeft" => PanelPosition::CenterLeft,
        "centerRight" => PanelPosition::CenterRight,
        "bottomLeft" => PanelPosition::BottomLeft,
        "bottomCenter" => PanelPosition::BottomCenter,
        "bottomRight" => PanelPosition::BottomRight,
        _ => return None,
    })
}

/// The status panel position select's items.
fn panel_position_options() -> Vec<(String, String)> {
    [
        (PanelPosition::TopLeft, "Top left"),
        (PanelPosition::TopCenter, "Top center"),
        (PanelPosition::TopRight, "Top right"),
        (PanelPosition::CenterLeft, "Left center"),
        (PanelPosition::CenterRight, "Right center"),
        (PanelPosition::BottomLeft, "Bottom left"),
        (PanelPosition::BottomCenter, "Bottom center"),
        (PanelPosition::BottomRight, "Bottom right"),
    ]
    .iter()
    .map(|(position, label)| {
        (
            panel_position_name(*position).to_owned(),
            (*label).to_owned(),
        )
    })
    .collect()
}

/// A swatch's test id.
fn swatch_test_id(label: &str) -> &'static str {
    match label {
        "primary" => "swatch-primary",
        "bg" => "swatch-bg",
        "card" => "swatch-card",
        "muted" => "swatch-muted",
        "accent" => "swatch-accent",
        "border" => "swatch-border",
        "success" => "swatch-success",
        "warning" => "swatch-warning",
        _ => "swatch-destructive",
    }
}

fn theme_pane() -> impl IntoElement {
    let _store = crate::state::store();

    view()
        .gap_4()
        .child(
            section("Preset", Some("setTheme at runtime")).child(
                segmented(
                    THEME_OPTIONS,
                    move || crate::state::store().theme_name.get(),
                    move |value| crate::state::store().choose_theme(value),
                )
                .flex_1(),
            ),
        )
        .child(
            section("Appearance", Some("overrides the system")).child(
                segmented(
                    &[
                        (AppearanceChoice::Light, "Light"),
                        (AppearanceChoice::Dark, "Dark"),
                    ],
                    || {
                        if dark() {
                            AppearanceChoice::Dark
                        } else {
                            AppearanceChoice::Light
                        }
                    },
                    |value| {
                        set_color_scheme(match value {
                            AppearanceChoice::Light => Appearance::Light,
                            AppearanceChoice::Dark => Appearance::Dark,
                        });
                    },
                )
                .flex_1(),
            ),
        )
        .child(
            section("Compact tuning", Some("Not for Neutral"))
                .child(field_row(
                    "Radius",
                    select_field(
                        select_items(RADIUS_OPTIONS),
                        move || crate::state::store().theme_radius.get().to_string(),
                        move |value: String| crate::state::store().tune_theme(ThemePart::Radius, &value),
                        "Corner radius",
                    )
                    .flex_1(),
                ))
                .child(field_row(
                    "Edge",
                    select_field(
                        select_items(EDGE_WIDTH_OPTIONS),
                        move || crate::state::store().theme_edge_width.get().to_string(),
                        move |value: String| crate::state::store().tune_theme(ThemePart::Edge, &value),
                        "Edge width",
                    )
                    .flex_1(),
                ))
                .child(field_row(
                    "Grid",
                    select_field(
                        select_items(GRID_GAP_OPTIONS),
                        move || crate::state::store().theme_grid_gap.get().to_string(),
                        move |value: String| crate::state::store().tune_theme(ThemePart::Gap, &value),
                        "Grid gap",
                    )
                    .flex_1(),
                )),
        )
        .child(
            section("Tokens", Some("semantic roles")).child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .children(SWATCHES.iter().map(|label| {
                        view()
                            .gap_1()
                            .child(
                                view()
                                    .test_id(swatch_test_id(label))
                                    .h(px(24.0))
                                    .w(px(40.0))
                                    .rounded(move || theme().radius)
                                    .border_1()
                                    .border_color(move || theme().border)
                                    .bg(move || match *label {
                                        "primary" => theme().primary,
                                        "bg" => theme().background,
                                        "card" => theme().card,
                                        "muted" => theme().muted,
                                        "accent" => theme().accent,
                                        "border" => theme().border,
                                        "success" => theme()
                                            .color("success")
                                            .unwrap_or_else(|| theme().foreground),
                                        "warning" => theme()
                                            .color("warning")
                                            .unwrap_or_else(|| theme().foreground),
                                        _ => theme().destructive,
                                    }),
                            )
                            .child(
                                text(*label)
                                    .text_xs()
                                    .text_color(move || theme().muted_foreground),
                            )
                    })),
            ),
        )
        .child(
            text("Flow surfaces read nshf-* tokens first and semantic roles second, so the canvas can be restyled without changing the app around it.")
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
}

/// One demo action row: what it sets up, and the button that does it.
fn demo_action(
    title: &'static str,
    hint: String,
    test_id: &'static str,
    action_label: &'static str,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().background)
        .px_2()
        .py(px(6.0))
        .child(
            view()
                .min_w(px(0.0))
                .flex_1()
                .flex_col()
                .child(
                    text(title)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(hint)
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                ),
        )
        .child(
            button(
                action_label,
                ButtonVariant::Default,
                ControlSize::Sm,
                on_press,
            )
            .test_id(test_id),
        )
}

/// The uncontrolled mini canvas's nodes: built-in chrome, no controller.
fn demo_nodes() -> Vec<NodeRender> {
    let mut a = NodeRender::new("demo-a", 16.0, 20.0, "Built-in A");
    a.width = Some(132.0);
    a.height = Some(44.0);
    let mut b = NodeRender::new("demo-b", 150.0, 96.0, "Built-in B");
    b.width = Some(132.0);
    b.height = Some(44.0);
    let mut c = NodeRender::new("demo-c", 60.0, 168.0, "Built-in C");
    c.width = Some(132.0);
    c.height = Some(44.0);
    vec![a, b, c]
}

/// The uncontrolled mini canvas's edges.
fn demo_edges() -> Vec<EdgeRender> {
    vec![
        EdgeRender {
            id: "demo-ab".to_owned(),
            source: "demo-a".to_owned(),
            target: "demo-b".to_owned(),
            ..EdgeRender::default()
        },
        EdgeRender {
            id: "demo-bc".to_owned(),
            source: "demo-b".to_owned(),
            target: "demo-c".to_owned(),
            ..EdgeRender::default()
        },
    ]
}

fn demos_pane() -> impl IntoElement {
    let store = crate::state::store();

    view()
        .gap_4()
        .child(
            text("Each action sets up one capability so you can inspect it on the canvas, in the wiretap, or in this inspector.")
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
        .child(
            view()
                .gap_2()
                .child(demo_action(
                    "All five edge routes",
                    "Spreads bezier, straight, step, smooth step and simple bezier across the graph.".to_owned(),
                    "demo-routes",
                    "Try",
                    || crate::state::store().spread_edge_routes(),
                ))
                .child(demo_action(
                    "One of each node kind",
                    "Places every kind the palette offers around the canvas center.".to_owned(),
                    "demo-kinds",
                    "Try",
                    || crate::state::store().add_all_kinds(),
                ))
                .child(demo_action(
                    "Subflow group",
                    "Adds a resizable group with one child inside its extent.".to_owned(),
                    "demo-subflow",
                    "Try",
                    || crate::state::store().seed_subflow(),
                ))
                .child(demo_action(
                    "Group the selection",
                    "Wraps selected top-level nodes in a group; select a few first.".to_owned(),
                    "demo-group",
                    "Try",
                    || crate::state::store().group_selected(),
                ))
                .child(demo_action(
                    "Inspect an edge",
                    "Selects a seeded edge with a marker and a label.".to_owned(),
                    "demo-inspect-edge",
                    "Try",
                    || {
                        let _store = crate::state::store();
                        let patch = ControllerEdgePatch { selected: true.into(), ..Default::default() };
                        crate::state::store().update_edge_field("notify-merge", patch);
                        crate::state::store().inspector_tab.set(InspectorTab::Inspect);
                    },
                ))
                .child(demo_action(
                    "Inspect a group",
                    "Selects the seeded subflow group and shows its resizer.".to_owned(),
                    "demo-inspect-group",
                    "Try",
                    || {
                        let _store = crate::state::store();
                        let patch = ControllerNodePatch { selected: true.into(), ..Default::default() };
                        crate::state::store().update_node_field("group-1", patch);
                        crate::state::store().inspector_tab.set(InspectorTab::Inspect);
                    },
                ))
                .child(demo_action(
                    "Wire edge tag",
                    "Adds an edge whose content comes from NshFlowEdgeType.".to_owned(),
                    "demo-wire-edge",
                    "Try",
                    || crate::state::store().add_wire_edge(),
                ))
                .child(demo_action(
                    "Crowded labels",
                    "Adds a clear row of four labelled edges below the graph and turns on Hide collision so the Canvas tab can compare Off, Hide and Dodge.".to_owned(),
                    "demo-crowded-labels",
                    "Try",
                    || crate::state::store().crowded_labels(),
                ))
                .child(demo_action(
                    "Run from start",
                    "Marks nodes in order and marches their outgoing edges.".to_owned(),
                    "demo-run",
                    "Run",
                    || start_run(Some("start")),
                ))
                .child(demo_action(
                    "Step once",
                    "Advances one node without a timer.".to_owned(),
                    "demo-step",
                    "Step",
                    || step_run(Some("start")),
                ))
                .child(demo_action(
                    "Stop the run",
                    "Clears the marks and restores the edges.".to_owned(),
                    "demo-stop",
                    "Stop",
                    || stop_run(true),
                ))
                .child(demo_action(
                    "Blueprint theme",
                    "Switches the whole app to the cool preset.".to_owned(),
                    "demo-theme",
                    "Apply",
                    || crate::state::store().choose_theme(ThemeName::Blueprint),
                ))
                .child(demo_action(
                    "Wiretap",
                    "Clears the event log so the next interaction is easy to read.".to_owned(),
                    "demo-clear-events",
                    "Clear",
                    clear_events,
                ))
                .child(demo_action(
                    "Snapshot",
                    "Captures the graph and viewport for a later restore.".to_owned(),
                    "demo-snapshot",
                    "Capture",
                    || crate::state::store().capture_snapshot(),
                ))
                .child(demo_action(
                    "Unused kinds",
                    format!(
                        "Palette holds {} kinds; every one has a renderer registered.",
                        crate::catalog::NODE_KINDS.len()
                    ),
                    "demo-add-branch",
                    "Add",
                    || {
                        crate::state::store().add_node(NodeKind::Branch, None);
                    },
                )),
        )
        .child(divider())
        .child(
            section("Uncontrolled canvas", Some("built-in chrome, no controller"))
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(button("Pan", ButtonVariant::Default, ControlSize::Sm, {
                            let _store = store.clone();
                            move || {
                                crate::state::store().demo_viewport.update(|current| {
                                    current.x += 40.0;
                                    current.y += 20.0;
                                });
                            }
                        }))
                        .child(button("Zoom", ButtonVariant::Default, ControlSize::Sm, {
                            let _store = store.clone();
                            move || {
                                crate::state::store().demo_viewport.update(|current| {
                                    current.zoom = if current.zoom == 1.0 { 1.2 } else { 1.0 };
                                });
                            }
                        }))
                        .child(button("Reset", ButtonVariant::Default, ControlSize::Sm, {
                            let _store = store.clone();
                            move || crate::state::store().demo_viewport.set(Viewport::default())
                        })),
                )
                .child(
                    view()
                        .h(px(240.0))
                        .flex_col()
                        .overflow_hidden()
                        .rounded(move || theme().radius)
                        .border_1()
                        .border_color(move || theme().border)
                        .bg(move || theme().background)
                        .child(
                            nsh_flow_view()
                                .default_nodes(demo_nodes())
                                .default_edges(demo_edges())
                                .viewport(move || Some(crate::state::store().demo_viewport.get()))
                                .on_viewport_change(move |next: &Viewport| {
                                    crate::state::store().demo_viewport.set(*next);
                                })
                                .fit_view(true)
                                .flex_1()
                                .min_h(px(0.0)),
                        ),
                ),
        )
        // Props canvas: a no-controller canvas driven purely by the view's
        // nodes/edges props, so toggling a prop node proves the graph follows
        // prop updates. EdgeText and ViewportPortal render in flow points
        // inside this canvas; their controls below edit them live.
        .child(
            section("Props canvas", Some("nodes/edges props, no controller"))
                .child(float_field_row(
                    "Edge text X",
                    "Edge text x",
                    |s| s.edge_text_x.get(),
                    |s, v| s.edge_text_x.set(v),
                ))
                .child(float_field_row(
                    "Edge text Y",
                    "Edge text y",
                    |s| s.edge_text_y.get(),
                    |s, v| s.edge_text_y.set(v),
                ))
                .child(text_field_row(
                    "Label",
                    "",
                    "Edge text label",
                    |s| s.edge_text_label.get(),
                    |s, v| s.edge_text_label.set(v),
                ))
                .child(option_toggle(
                    "Edge text background",
                    |s| s.edge_text_show_bg.get(),
                    |s, v| s.edge_text_show_bg.set(v),
                ))
                .child(float_field_row(
                    "Bg padding",
                    "Edge text background padding",
                    |s| s.edge_text_bg_padding.get(),
                    |s, v| s.edge_text_bg_padding.set(v),
                ))
                .child(float_field_row(
                    "Bg radius",
                    "Edge text background radius",
                    |s| s.edge_text_bg_radius.get(),
                    |s, v| s.edge_text_bg_radius.set(v),
                ))
                .child(text_field_row(
                    "Color",
                    "token default",
                    "Edge text color",
                    |s| s.edge_text_color.get(),
                    |s, v| s.edge_text_color.set(v),
                ))
                .child(text_field_row(
                    "Portal label",
                    "",
                    "Portal label",
                    |s| s.portal_label.get(),
                    |s, v| s.portal_label.set(v),
                ))
                .child(button(
                    "Toggle prop node",
                    ButtonVariant::Default,
                    ControlSize::Sm,
                    || crate::state::store().toggle_prop_node(),
                ).test_id("demo-toggle-prop-node"))
                .child(
                    view()
                        .h(px(240.0))
                        .flex_col()
                        .overflow_hidden()
                        .rounded(move || theme().radius)
                        .border_1()
                        .border_color(move || theme().border)
                        .bg(move || theme().background)
                        .child(
                            nsh_flow_view()
                                .nodes(move || crate::state::store().prop_nodes.get())
                                .edges(move || crate::state::store().prop_edges.get())
                                .default_viewport(Some(
                                    crate::state::store().prop_viewport.get_untracked(),
                                ))
                                .on_viewport_change(move |next: &Viewport| {
                                    crate::state::store().prop_viewport.set(*next);
                                })
                                .flex_1()
                                .min_h(px(0.0))
                                .child(
                                    nsh_flow_edge_text()
                                        .x(move || crate::state::store().edge_text_x.get())
                                        .y(move || crate::state::store().edge_text_y.get())
                                        .label(move || crate::state::store().edge_text_label.get())
                                        .show_bg(move || crate::state::store().edge_text_show_bg.get())
                                        .bg_padding(move || {
                                            crate::state::store().edge_text_bg_padding.get()
                                        })
                                        .bg_radius(move || {
                                            crate::state::store().edge_text_bg_radius.get()
                                        })
                                        .color(move || {
                                            let value = crate::state::store().edge_text_color.get();

                                            if value.is_empty() {
                                                None
                                            } else {
                                                Color::parse(&value)
                                            }
                                        }),
                                )
                                .child(
                                    nsh_flow_viewport_portal()
                                        .label(move || {
                                            Some(crate::state::store().portal_label.get())
                                        })
                                        .child(
                                            view()
                                                .absolute()
                                                .left(px(140.0))
                                                .top(px(200.0))
                                                .rounded(move || theme().radius)
                                                .border_1()
                                                .border_color(move || theme().border)
                                                .bg(move || theme().background)
                                                .px(px(8.0))
                                                .py(px(4.0))
                                                .child(
                                                    text("Portal badge")
                                                        .text_xs()
                                                        .text_color(move || theme().foreground),
                                                ),
                                        ),
                                ),
                        ),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(when(
                    move || crate::state::store().run_status.get() == RunStatus::Running,
                    || {
                        badge(
                            || {
                                format!(
                                    "run {}",
                                    match crate::state::store().run_status.get() {
                                        RunStatus::Running => "running",
                                        RunStatus::Done => "done",
                                        RunStatus::Idle => "idle",
                                    }
                                )
                            },
                            BadgeTone::Primary,
                        )
                    },
                ).otherwise(|| {
                    badge(
                        || {
                            format!(
                                "run {}",
                                match crate::state::store().run_status.get() {
                                    RunStatus::Running => "running",
                                    RunStatus::Done => "done",
                                    RunStatus::Idle => "idle",
                                }
                            )
                        },
                        BadgeTone::Neutral,
                    )
                }))
                .child(badge(
                    move || format!("step {}", crate::state::store().run_step.get()),
                    BadgeTone::Neutral,
                )),
        )
}

/// The inspector column.
pub(crate) fn inspector() -> impl IntoElement {
    let _store = crate::state::store();

    view()
        .w(px(INSPECTOR_WIDTH as f32))
        .flex_shrink_0()
        .flex_col()
        .border_l_1()
        .border_l_color(move || theme().border)
        .bg(move || theme().card)
        .child(
            view()
                .gap_2()
                .border_b_1()
                .border_b_color(move || theme().border)
                .px_3()
                .py_2()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            text("Inspector")
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        )
                        .child(view().flex_1())
                        .child(badge(
                            move || crate::state::store().selection_text(),
                            BadgeTone::Neutral,
                        )),
                )
                .child(tab_bar(
                    TABS,
                    move || crate::state::store().inspector_tab.get(),
                    move |value| crate::state::store().inspector_tab.set(value),
                    "Inspector sections",
                )),
        )
        .child(
            scroll().flex_1().child(
                view().p_3().child(
                    when(
                        move || crate::state::store().inspector_tab.get() == InspectorTab::Inspect,
                        inspect_pane,
                    )
                    .otherwise(|| {
                        when(
                            move || {
                                crate::state::store().inspector_tab.get() == InspectorTab::Canvas
                            },
                            canvas_pane,
                        )
                        .otherwise(|| {
                            when(
                                move || {
                                    crate::state::store().inspector_tab.get() == InspectorTab::Theme
                                },
                                theme_pane,
                            )
                            .otherwise(demos_pane)
                        })
                    }),
                ),
            ),
        )
}
