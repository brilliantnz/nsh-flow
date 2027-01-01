//! Render payloads and item flags for the flow canvas.
//!
//! The view mirrors controller items as render payloads and resolves every
//! per-item switch over the view's own switches: a node's own override wins,
//! a hidden node never takes selection or focus, and an edge falls back to
//! the view defaults and its data payload.

use std::collections::BTreeSet;

use nsh_core::element::AccessibilityRole;

use crate::bridge::{
    ControllerEdge, ControllerNode, DefaultEdgeOptions, EdgeRender, NodeRender, data_label,
};

use super::placement::resolved_edge_options;

/// Maps a controller node to the render payload, deriving its label from the
/// node's data `label` string when it is non-empty, else its id.
pub(super) fn render_controller_node(node: &ControllerNode) -> NodeRender {
    NodeRender {
        id: node.id.clone(),
        x: node.x,
        y: node.y,
        width: node.width,
        height: node.height,
        label: data_label(&node.data).unwrap_or_else(|| node.id.clone()),
        selected: node.selected,
        draggable: node.draggable,
        kind: node.kind.clone(),
        data: node.data.clone(),
        hidden: node.hidden,
        connectable: node.connectable,
        selectable: node.selectable,
        deletable: node.deletable,
        focusable: node.focusable,
        dragging: node.dragging,
        resizing: node.resizing,
        z_index: node.z_index,
        source_position: node.source_position,
        target_position: node.target_position,
        aria_label: node.aria_label.clone(),
        aria_role: node.aria_role.clone(),
        parent_id: node.parent_id.clone(),
        extent: node.extent,
        expand_parent: node.expand_parent,
        origin: node.origin,
        initial_width: node.initial_width,
        initial_height: node.initial_height,
    }
}

/// Maps a controller edge to the render payload.
pub(super) fn render_controller_edge(edge: &ControllerEdge) -> EdgeRender {
    EdgeRender {
        id: edge.id.clone(),
        source: edge.source.clone(),
        source_handle: edge.source_handle.clone(),
        target: edge.target.clone(),
        target_handle: edge.target_handle.clone(),
        selected: edge.selected,
        kind: edge.kind,
        path_options: edge.path_options.clone(),
        marker_start: edge.marker_start.clone(),
        marker_end: edge.marker_end.clone(),
        data: edge.data.clone(),
        label: edge.label.clone(),
        label_show_bg: edge.label_show_bg,
        label_bg_padding: edge.label_bg_padding,
        label_bg_radius: edge.label_bg_radius,
        hidden: edge.hidden,
        selectable: edge.selectable,
        deletable: edge.deletable,
        focusable: edge.focusable,
        reconnectable: edge.reconnectable,
        interaction_width: edge.interaction_width,
        z_index: edge.z_index,
        animated: edge.animated,
        aria_label: edge.aria_label.clone(),
        aria_role: edge.aria_role.clone(),
        edge_type: edge.edge_type.clone(),
    }
}

/// The platform role an accessible-role name asks for, or `fallback` when it
/// names none of the mapped roles.
///
/// The reference's `ariaRole` takes a DOM role; the platform has a subset, so
/// only `group`, `list`, `listitem`, `region`, `button` and `splitter` map,
/// and anything else keeps the built-in role.
pub(super) fn accessible_role(
    name: Option<&str>,
    fallback: AccessibilityRole,
) -> AccessibilityRole {
    let Some(name) = name else {
        return fallback;
    };

    match name.trim().to_ascii_lowercase().as_str() {
        "group" => AccessibilityRole::Group,
        "list" | "listitem" => AccessibilityRole::List,
        "region" => AccessibilityRole::Region,
        "button" => AccessibilityRole::Button,
        "splitter" => AccessibilityRole::Splitter,
        _ => fallback,
    }
}

/// The accessible name: an explicit non-empty override, else the fallback.
pub(super) fn accessible_label(override_label: Option<&str>, fallback: String) -> String {
    override_label
        .filter(|label| !label.is_empty())
        .map_or(fallback, str::to_owned)
}

/// Whether an item gate is open: a hidden item is never gated in, and its
/// own override wins over the global switch.
pub(super) fn gate_open(hidden: bool, per_item: Option<bool>, global: bool) -> bool {
    !hidden && per_item.unwrap_or(global)
}

/// A width a computation may use: the value when it is finite and
/// non-negative, else the global fallback, which is used as-is.
pub(super) fn usable_width(value: Option<f64>, global: f64) -> f64 {
    value
        .filter(|width| width.is_finite() && *width >= 0.0)
        .unwrap_or(global)
}

/// Whether `node` may be dragged: its own override wins, else the global
/// switch.
pub(super) fn node_draggable(node: &NodeRender, global: bool) -> bool {
    node.draggable.unwrap_or(global)
}

/// Whether `node` takes selection presses: its own gate wins, else the global
/// switch, and a hidden node never does.
pub(super) fn node_selectable(node: &NodeRender, global: bool) -> bool {
    gate_open(node.hidden, node.selectable, global)
}

/// Whether the delete key may remove `node` (default: yes).
pub(super) fn node_deletable(node: &NodeRender) -> bool {
    node.deletable.unwrap_or(true)
}

/// Whether `edge` is a focus stop: its own gate wins, else the global switch,
/// and a hidden edge never is.
pub(super) fn edge_focusable(edge: &EdgeRender, global: bool) -> bool {
    gate_open(edge.hidden, edge.focusable, global)
}

/// Whether the delete key may remove `edge` (default: yes).
pub(super) fn edge_deletable(edge: &EdgeRender, defaults: Option<&DefaultEdgeOptions>) -> bool {
    resolved_edge_options(edge, defaults)
        .deletable
        .unwrap_or(true)
}

/// Whether an edge's endpoints may be dragged to new handles.
pub(super) fn edge_reconnectable(edge: &EdgeRender, global: bool) -> bool {
    gate_open(edge.hidden, edge.reconnectable, global)
}

/// The hit width of an edge: its own override, else the view's.
pub(super) fn edge_hit_width(edge: &EdgeRender, global: f64) -> f64 {
    usable_width(edge.interaction_width, global)
}

/// Whether an edge or one of its endpoint nodes is hidden.
pub(super) fn edge_hidden(edge: &EdgeRender, source: &NodeRender, target: &NodeRender) -> bool {
    edge.hidden || source.hidden || target.hidden
}

/// The edge's text label: its own, else a non-empty `data.label`.
pub(super) fn edge_label(edge: &EdgeRender) -> Option<String> {
    edge.label
        .clone()
        .or_else(|| data_label(&edge.data))
        .filter(|label| !label.is_empty())
}

/// The ids of the selected controller nodes.
pub(super) fn selected_node_ids(nodes: &[ControllerNode]) -> BTreeSet<String> {
    nodes
        .iter()
        .filter(|node| node.selected)
        .map(|node| node.id.clone())
        .collect()
}

/// The ids of the selected render nodes.
pub(super) fn selected_render_ids(nodes: &[NodeRender]) -> BTreeSet<String> {
    nodes
        .iter()
        .filter(|node| node.selected)
        .map(|node| node.id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::JsonValue;

    /// A JSON object from key/value pairs, for payload fixtures.
    #[expect(
        clippy::default_trait_access,
        reason = "serde_json's map type is not nameable from this crate"
    )]
    fn json_object(entries: &[(&str, JsonValue)]) -> JsonValue {
        let mut value = JsonValue::Object(Default::default());

        if let JsonValue::Object(map) = &mut value {
            for (key, item) in entries {
                map.insert((*key).to_owned(), item.clone());
            }
        }

        value
    }

    #[test]
    fn render_payloads_carry_data_and_item_flags() {
        use crate::bridge::{ControllerEdge, ControllerNode, HandleSide};
        use nsh_core::JsonValue;

        let data = json_object(&[("label", JsonValue::from("Payload"))]);

        let node = render_controller_node(&ControllerNode {
            aria_label: Some("Spoken".to_owned()),
            source_position: Some(HandleSide::Top),
            hidden: false,
            data,
            ..ControllerNode::default()
        });
        assert_eq!(
            node.data,
            json_object(&[("label", JsonValue::from("Payload"))]),
        );
        assert_eq!(node.aria_label.as_deref(), Some("Spoken"));
        assert_eq!(node.source_position, Some(HandleSide::Top));

        let edge = render_controller_edge(&ControllerEdge {
            id: "e".to_owned(),
            label: Some("Approved".to_owned()),
            animated: true,
            aria_label: Some("Approval link".to_owned()),
            ..ControllerEdge::default()
        });
        assert_eq!(edge.label.as_deref(), Some("Approved"));
        assert!(edge.animated);
        assert_eq!(edge.aria_label.as_deref(), Some("Approval link"));
    }

    #[test]
    fn item_flags_resolve_over_the_view_switches() {
        let mut visible = NodeRender::new("a", 0.0, 0.0, "A");
        assert!(
            !node_selectable(&visible, false),
            "the global switch applies without a node override"
        );
        assert!(node_selectable(&visible, true));
        assert!(node_deletable(&visible), "a node deletes by default");

        visible.selectable = Some(true);
        assert!(
            node_selectable(&visible, false),
            "an explicit per-node opt-in beats a false view switch",
        );
        visible.deletable = Some(false);
        visible.hidden = true;

        assert!(
            !node_selectable(&visible, true),
            "a hidden node is not selectable"
        );
        assert!(!node_deletable(&visible), "the per-node delete gate wins");
    }

    #[test]
    fn edge_flags_resolve_over_the_view_switches() {
        let mut edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        assert!(edge_deletable(&edge, None));
        assert!(!edge_reconnectable(&edge, false));
        assert_eq!(edge_hit_width(&edge, 20.0), 20.0);

        edge.selectable = Some(true);
        edge.focusable = Some(true);
        assert!(edge_focusable(&edge, false));
        edge.selectable = Some(false);
        edge.focusable = Some(false);
        edge.deletable = Some(false);
        edge.reconnectable = Some(false);
        edge.interaction_width = Some(31.0);
        edge.hidden = true;

        assert!(!edge_deletable(&edge, None));
        assert!(!edge_reconnectable(&edge, true));
        assert_eq!(edge_hit_width(&edge, 20.0), 31.0);
    }

    #[test]
    fn gate_open_needs_a_visible_item_and_the_winning_switch() {
        assert!(
            !gate_open(true, Some(true), true),
            "a hidden item is never gated in, even with both switches on",
        );
        assert!(!gate_open(true, Some(false), true));
        assert!(
            !gate_open(true, None, true),
            "a hidden item stays out when the global switch alone would let it in",
        );
        assert!(!gate_open(true, None, false));

        assert!(
            gate_open(false, Some(true), false),
            "a per-item opt-in beats a global switch that is off",
        );
        assert!(
            !gate_open(false, Some(false), true),
            "a per-item opt-out beats a global switch that is on",
        );
        assert!(gate_open(false, None, true));
        assert!(!gate_open(false, None, false));
    }

    #[test]
    fn usable_width_falls_back_unless_the_value_is_finite_and_non_negative() {
        assert_eq!(usable_width(None, 20.0), 20.0);
        assert_eq!(
            usable_width(Some(-1.0), 20.0),
            20.0,
            "a negative width falls back to the global width",
        );
        assert_eq!(
            usable_width(Some(f64::NAN), 20.0),
            20.0,
            "a NaN width falls back to the global width",
        );
        assert_eq!(
            usable_width(Some(f64::INFINITY), 20.0),
            20.0,
            "an infinite width falls back to the global width",
        );
        assert_eq!(
            usable_width(Some(0.0), 20.0),
            0.0,
            "a zero width is usable and stays zero",
        );
        assert_eq!(usable_width(Some(-0.0), 20.0), 0.0);
        assert_eq!(usable_width(Some(31.0), 20.0), 31.0);
    }

    #[test]
    fn accessible_labels_prefer_a_non_empty_override() {
        assert_eq!(
            accessible_label(Some("Spoken"), "edge e".to_owned()),
            "Spoken",
        );
        assert_eq!(
            accessible_label(Some(""), "edge e".to_owned()),
            "edge e",
            "an empty override falls back to the template",
        );
        assert_eq!(accessible_label(None, "edge e".to_owned()), "edge e");
    }

    #[test]
    fn accessible_roles_map_the_supported_names() {
        for (name, expected) in [
            ("group", AccessibilityRole::Group),
            ("list", AccessibilityRole::List),
            ("listitem", AccessibilityRole::List),
            ("region", AccessibilityRole::Region),
            ("button", AccessibilityRole::Button),
            ("splitter", AccessibilityRole::Splitter),
        ] {
            assert_eq!(
                accessible_role(Some(name), AccessibilityRole::Group),
                expected,
                "role {name} maps to its platform role",
            );
        }

        assert_eq!(
            accessible_role(Some(" Splitter "), AccessibilityRole::Group),
            AccessibilityRole::Splitter,
            "the role name is trimmed and matched case-insensitively",
        );
        assert_eq!(
            accessible_role(Some("widget"), AccessibilityRole::Group),
            AccessibilityRole::Group,
            "an unknown role keeps the built-in role",
        );
    }

    #[test]
    fn hidden_endpoints_hide_an_edge() {
        let mut source = NodeRender::new("a", 0.0, 0.0, "A");
        let target = NodeRender::new("b", 100.0, 0.0, "B");
        let edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };

        assert!(!edge_hidden(&edge, &source, &target));
        source.hidden = true;
        assert!(edge_hidden(&edge, &source, &target));
    }

    #[test]
    fn edge_labels_fall_back_to_the_payload() {
        use nsh_core::JsonValue;

        let data = json_object(&[("label", JsonValue::from("from data"))]);

        let mut edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            data,
            ..EdgeRender::default()
        };
        assert_eq!(edge_label(&edge).as_deref(), Some("from data"));

        edge.label = Some("explicit".to_owned());
        assert_eq!(edge_label(&edge).as_deref(), Some("explicit"));
    }

    #[test]
    fn controller_labels_come_from_the_data_then_the_id() {
        let data = r#"{"label":"From data"}"#
            .parse::<JsonValue>()
            .expect("the test JSON must parse");
        let node = ControllerNode {
            id: "a".into(),
            x: 0.0,
            y: 0.0,
            width: None,
            height: None,
            selected: false,
            label: None,
            draggable: None,
            kind: None,
            data,
            ..Default::default()
        };
        assert_eq!(render_controller_node(&node).label, "From data");

        let node = ControllerNode {
            data: JsonValue::Null,
            ..node
        };
        assert_eq!(render_controller_node(&node).label, "a");

        let node = ControllerNode {
            data: r#"{"label":""}"#.parse::<JsonValue>().expect("the test JSON must parse"),
            ..node
        };
        assert_eq!(
            render_controller_node(&node).label,
            "a",
            "an empty data label falls back to the id",
        );
    }
}
