//! The node vocabulary: one spec per kind drives the palette, node content,
//! handles and inspector readouts.
//!
//! A node's studio payload rides in its JSON `data` (the library's own
//! `kind` slot stays free for registry demos, as in the TSX studio):
//! [`StudioNodeData`] is that payload's typed form, with hand-written
//! encode/decode over `nsh_core::JsonValue` (which is `serde_json::Value`;
//! the example needs no extra JSON dependency for it).

use nsh_core::JsonValue;
use nsh_flow::{ControllerNode, HandleSide, NodeRender};

use crate::ui::icon::IconName;

/// A studio node kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum NodeKind {
    /// Starts a run.
    Trigger,
    /// Drops non-matching items.
    Filter,
    /// Maps the payload.
    Transform,
    /// Routes yes / no.
    Branch,
    /// Joins two paths.
    Merge,
    /// Calls a service.
    Action,
    /// A resizable subflow.
    Group,
    /// The `NshFlowNodeType` registry demo kind.
    Badge,
    /// Four-sided anchors.
    Hub,
}

impl NodeKind {
    /// The kind's name in data payloads and readouts.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            NodeKind::Trigger => "trigger",
            NodeKind::Filter => "filter",
            NodeKind::Transform => "transform",
            NodeKind::Branch => "branch",
            NodeKind::Merge => "merge",
            NodeKind::Action => "action",
            NodeKind::Group => "group",
            NodeKind::Badge => "badge",
            NodeKind::Hub => "hub",
        }
    }

    /// The kind named `name`, when there is one.
    pub(crate) fn from_name(name: &str) -> Option<NodeKind> {
        Some(match name {
            "trigger" => NodeKind::Trigger,
            "filter" => NodeKind::Filter,
            "transform" => NodeKind::Transform,
            "branch" => NodeKind::Branch,
            "merge" => NodeKind::Merge,
            "action" => NodeKind::Action,
            "group" => NodeKind::Group,
            "badge" => NodeKind::Badge,
            "hub" => NodeKind::Hub,
            _ => return None,
        })
    }
}

/// One kind's palette and node-card facts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct KindSpec {
    /// The kind it describes.
    pub(crate) kind: NodeKind,
    /// The palette and card label.
    pub(crate) label: &'static str,
    /// What the kind does, shown when a node has no note of its own.
    pub(crate) hint: &'static str,
    /// The kind's glyph.
    pub(crate) icon: IconName,
    /// Its palette group.
    pub(crate) group: &'static str,
    /// The width a placed node of this kind starts with.
    pub(crate) width: f64,
    /// The height a placed node of this kind always starts with.
    pub(crate) height: f64,
}

/// Every kind the palette offers, in display order.
pub(crate) const NODE_KINDS: &[KindSpec] = &[
    KindSpec {
        kind: NodeKind::Trigger,
        label: "Trigger",
        hint: "Starts a run",
        icon: IconName::Zap,
        group: "Sources",
        width: 136.0,
        height: 44.0,
    },
    KindSpec {
        kind: NodeKind::Filter,
        label: "Filter",
        hint: "Drops non-matching items",
        icon: IconName::Filter,
        group: "Process",
        width: 140.0,
        height: 44.0,
    },
    KindSpec {
        kind: NodeKind::Transform,
        label: "Transform",
        hint: "Maps the payload",
        icon: IconName::SlidersHorizontal,
        group: "Process",
        width: 140.0,
        height: 44.0,
    },
    KindSpec {
        kind: NodeKind::Branch,
        label: "Branch",
        hint: "Routes yes / no",
        icon: IconName::GitBranch,
        group: "Logic",
        width: 144.0,
        height: 52.0,
    },
    KindSpec {
        kind: NodeKind::Merge,
        label: "Merge",
        hint: "Joins two paths",
        icon: IconName::GitMerge,
        group: "Logic",
        width: 144.0,
        height: 52.0,
    },
    KindSpec {
        kind: NodeKind::Action,
        label: "Action",
        hint: "Calls a service",
        icon: IconName::Send,
        group: "Actions",
        width: 140.0,
        height: 44.0,
    },
    // Four-sided anchor demo: targets on top and left, sources on right and
    // bottom (see node-views' hub handles).
    KindSpec {
        kind: NodeKind::Hub,
        label: "Hub",
        hint: "Four-sided anchors",
        icon: IconName::Waypoints,
        group: "Logic",
        width: 160.0,
        height: 52.0,
    },
    KindSpec {
        kind: NodeKind::Group,
        label: "Group",
        hint: "A resizable subflow",
        icon: IconName::Boxes,
        group: "Layout",
        width: 260.0,
        height: 140.0,
    },
    // The registry demo kind: node-views renders it as a centered label pill
    // with no icon tile or note line, so it reads differently from the
    // workflow nodes inside the same library frame.
    KindSpec {
        kind: NodeKind::Badge,
        label: "Registry",
        hint: "NshFlowNodeType demo",
        icon: IconName::Sparkles,
        group: "Layout",
        width: 140.0,
        height: 44.0,
    },
];

/// Palette groups, in display order.
pub(crate) const PALETTE_GROUPS: &[&str] = &["Sources", "Process", "Logic", "Actions", "Layout"];

/// The spec of a kind.
pub(crate) fn kind_spec(kind: NodeKind) -> &'static KindSpec {
    NODE_KINDS
        .iter()
        .find(|spec| spec.kind == kind)
        .unwrap_or_else(|| {
            NODE_KINDS
                .iter()
                .find(|spec| spec.kind == NodeKind::Action)
                .expect("the action spec is always present")
        })
}

/// The app's node payload: the studio kind rides in `data`, so the library's
/// own `kind` slot stays free for registry demos. Every field is optional;
/// an absent field encodes nothing.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct StudioNodeData {
    /// The node's studio kind.
    pub(crate) studio_kind: Option<NodeKind>,
    /// The node's own note line.
    pub(crate) note: Option<String>,
    /// Whether a run is marking this node right now.
    pub(crate) running: Option<bool>,
    /// How many runs have marked this node.
    pub(crate) runs: Option<f64>,
    /// Per-node handle hit slop override; absent uses the token/default.
    pub(crate) hit_slop: Option<f64>,
    // Handle sides may also ride in data; the inspector's primary write is
    // the node's top-level source/target position payload fields, which the
    // resolvers below read first.
    /// The source handle's side, when the node names one in its data.
    pub(crate) source_position: Option<HandleSide>,
    /// The target handle's side, when the node names one in its data.
    pub(crate) target_position: Option<HandleSide>,
}

/// The `HandleSide` named by a JSON string, when there is one.
fn side_from_json(value: Option<&JsonValue>) -> Option<HandleSide> {
    match value.and_then(JsonValue::as_str) {
        Some("left") => Some(HandleSide::Left),
        Some("right") => Some(HandleSide::Right),
        Some("top") => Some(HandleSide::Top),
        Some("bottom") => Some(HandleSide::Bottom),
        _ => None,
    }
}

/// A handle side as its JSON string.
fn side_to_json(side: HandleSide) -> JsonValue {
    JsonValue::from(match side {
        HandleSide::Left => "left",
        HandleSide::Right => "right",
        HandleSide::Bottom => "bottom",
        _ => "top",
    })
}

impl StudioNodeData {
    /// The payload in `data` (a non-object payload reads as empty, as the
    /// TSX casts did).
    pub(crate) fn decode(data: &JsonValue) -> StudioNodeData {
        StudioNodeData {
            studio_kind: data
                .get("studioKind")
                .and_then(JsonValue::as_str)
                .and_then(NodeKind::from_name),
            note: data
                .get("note")
                .and_then(JsonValue::as_str)
                .map(str::to_owned),
            running: data.get("running").and_then(JsonValue::as_bool),
            runs: data.get("runs").and_then(JsonValue::as_f64),
            hit_slop: data.get("hitSlop").and_then(JsonValue::as_f64),
            source_position: side_from_json(data.get("sourcePosition")),
            target_position: side_from_json(data.get("targetPosition")),
        }
    }

    /// This payload as a JSON object, with only the fields it carries.
    /// (`serde_json`'s map type is not nameable from this crate, so the
    /// object is built through `JsonValue::Object`'s inferred map, as the
    /// library's own payload helpers do.)
    pub(crate) fn encode(&self) -> JsonValue {
        let mut value = JsonValue::Object(Default::default());

        if let Some(object) = value.as_object_mut() {
            if let Some(kind) = self.studio_kind {
                object.insert("studioKind".to_owned(), JsonValue::from(kind.as_str()));
            }
            if let Some(note) = &self.note {
                object.insert("note".to_owned(), JsonValue::from(note.as_str()));
            }
            if let Some(running) = self.running {
                object.insert("running".to_owned(), JsonValue::from(running));
            }
            if let Some(runs) = self.runs {
                object.insert("runs".to_owned(), serde_json_number(runs));
            }
            if let Some(hit_slop) = self.hit_slop {
                object.insert("hitSlop".to_owned(), serde_json_number(hit_slop));
            }
            if let Some(side) = self.source_position {
                object.insert("sourcePosition".to_owned(), side_to_json(side));
            }
            if let Some(side) = self.target_position {
                object.insert("targetPosition".to_owned(), side_to_json(side));
            }
        }

        value
    }

    /// One key of this payload as the JSON a data merge writes: the
    /// value's JSON, or `null` when it is cleared (`None` here means the
    /// caller clears the key, which a merge writes as a null the decoder
    /// reads back as absent).
    pub(crate) fn patch_value(key: &str, value: &JsonValue) -> JsonValue {
        let mut object = JsonValue::Object(Default::default());

        if let Some(map) = object.as_object_mut() {
            map.insert(key.to_owned(), value.clone());
        }

        object
    }
}

/// A finite `f64` as a JSON number, or `null` when it is not finite (JSON
/// has no NaN; the TSX writes would have produced one, which the bridge
/// then also cannot carry).
fn serde_json_number(value: f64) -> JsonValue {
    JsonValue::from(value).take_if_finite()
}

/// Keeps a JSON number only when it is finite.
trait FiniteJson {
    /// This value, or `null` when it is a non-finite number.
    fn take_if_finite(self) -> JsonValue;
}

impl FiniteJson for JsonValue {
    fn take_if_finite(self) -> JsonValue {
        if self.as_f64().is_some_and(|number| !number.is_finite()) {
            JsonValue::Null
        } else {
            self
        }
    }
}

/// The handle side a source handle uses when a node names none.
pub(crate) const DEFAULT_SOURCE_SIDE: HandleSide = HandleSide::Right;

/// The handle side a target handle uses when a node names none.
pub(crate) const DEFAULT_TARGET_SIDE: HandleSide = HandleSide::Left;

/// A node's source-handle side: its top-level payload field first, then the
/// same key in its data, else the catalog default.
pub(crate) fn source_side_of(node: &ControllerNode) -> HandleSide {
    if let Some(side) = node.source_position {
        return side;
    }

    StudioNodeData::decode(&node.data)
        .source_position
        .unwrap_or(DEFAULT_SOURCE_SIDE)
}

/// A node's target-handle side: its top-level payload field first, then the
/// same key in its data, else the catalog default.
pub(crate) fn target_side_of(node: &ControllerNode) -> HandleSide {
    if let Some(side) = node.target_position {
        return side;
    }

    StudioNodeData::decode(&node.data)
        .target_position
        .unwrap_or(DEFAULT_TARGET_SIDE)
}

/// A node's studio kind: its data first, then the library kind, else action.
pub(crate) fn node_kind(node: &ControllerNode) -> NodeKind {
    StudioNodeData::decode(&node.data)
        .studio_kind
        .or_else(|| node.kind.as_deref().and_then(NodeKind::from_name))
        .unwrap_or(NodeKind::Action)
}

/// A render payload's studio kind, by the same rule.
pub(crate) fn node_kind_of_render(node: &NodeRender) -> NodeKind {
    StudioNodeData::decode(&node.data)
        .studio_kind
        .or_else(|| node.kind.as_deref().and_then(NodeKind::from_name))
        .unwrap_or(NodeKind::Action)
}

/// A controller node with the studio's common fields set and every other
/// payload field at its empty value. (`ControllerNode` has no `Default`
/// outside the library's own tests, so the studio writes this once.)
#[allow(
    clippy::too_many_arguments,
    reason = "mirrors the TSX node object fields"
)]
pub(crate) fn controller_node(
    id: impl Into<String>,
    x: f64,
    y: f64,
    width: Option<f64>,
    height: Option<f64>,
    label: impl Into<String>,
    selected: bool,
    data: JsonValue,
) -> ControllerNode {
    ControllerNode {
        id: id.into(),
        x,
        y,
        width,
        height,
        selected,
        label: Some(label.into()),
        draggable: None,
        kind: None,
        data,
        hidden: false,
        connectable: None,
        selectable: None,
        deletable: None,
        focusable: None,
        dragging: false,
        resizing: false,
        z_index: None,
        source_position: None,
        target_position: None,
        aria_label: None,
        aria_role: None,
        parent_id: None,
        extent: None,
        expand_parent: false,
        origin: None,
        initial_width: None,
        initial_height: None,
    }
}

/// How an edge is routed, in the inspector's route select.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum EdgeRoute {
    /// A cubic Bézier curve.
    Bezier,
    /// A straight line.
    Straight,
    /// Right-angled segments with square corners.
    Step,
    /// Right-angled segments with rounded corners.
    SmoothStep,
    /// Midpoint-axis Bézier controls.
    SimpleBezier,
}

impl EdgeRoute {
    /// The route's name in data and readouts.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            EdgeRoute::Bezier => "bezier",
            EdgeRoute::Straight => "straight",
            EdgeRoute::Step => "step",
            EdgeRoute::SmoothStep => "smoothStep",
            EdgeRoute::SimpleBezier => "simpleBezier",
        }
    }

    /// The route named `name` (the library's kind, or a runner-up default).
    pub(crate) fn from_name(name: &str) -> Option<EdgeRoute> {
        Some(match name {
            "bezier" => EdgeRoute::Bezier,
            "straight" => EdgeRoute::Straight,
            "step" => EdgeRoute::Step,
            "smoothStep" => EdgeRoute::SmoothStep,
            "simpleBezier" => EdgeRoute::SimpleBezier,
            _ => return None,
        })
    }

    /// The library route kind this choice asks for.
    pub(crate) const fn edge_kind(self) -> nsh_flow::EdgeKind {
        match self {
            EdgeRoute::Bezier => nsh_flow::EdgeKind::Bezier,
            EdgeRoute::Straight => nsh_flow::EdgeKind::Straight,
            EdgeRoute::Step => nsh_flow::EdgeKind::Step,
            EdgeRoute::SmoothStep => nsh_flow::EdgeKind::SmoothStep,
            EdgeRoute::SimpleBezier => nsh_flow::EdgeKind::SimpleBezier,
        }
    }

    /// The route choice naming a library route kind.
    pub(crate) const fn from_edge_kind(kind: nsh_flow::EdgeKind) -> EdgeRoute {
        match kind {
            nsh_flow::EdgeKind::Bezier => EdgeRoute::Bezier,
            nsh_flow::EdgeKind::Straight => EdgeRoute::Straight,
            nsh_flow::EdgeKind::Step => EdgeRoute::Step,
            nsh_flow::EdgeKind::SmoothStep => EdgeRoute::SmoothStep,
            nsh_flow::EdgeKind::SimpleBezier => EdgeRoute::SimpleBezier,
            _ => EdgeRoute::Bezier,
        }
    }
}

/// The route options, in display order.
pub(crate) const EDGE_ROUTE_OPTIONS: &[(EdgeRoute, &str)] = &[
    (EdgeRoute::Bezier, "Bezier"),
    (EdgeRoute::Straight, "Straight"),
    (EdgeRoute::Step, "Step"),
    (EdgeRoute::SmoothStep, "Smooth step"),
    (EdgeRoute::SimpleBezier, "Simple bezier"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_payload_round_trips_through_json() {
        let payload = StudioNodeData {
            studio_kind: Some(NodeKind::Branch),
            note: Some("team = core?".to_owned()),
            running: Some(true),
            runs: Some(2.0),
            hit_slop: Some(14.0),
            source_position: Some(HandleSide::Bottom),
            target_position: Some(HandleSide::Top),
        };

        assert_eq!(StudioNodeData::decode(&payload.encode()), payload);
    }

    #[test]
    fn absent_and_null_fields_decode_as_absent() {
        assert_eq!(
            StudioNodeData::decode(&JsonValue::Null),
            StudioNodeData::default()
        );
        let cleared =
            StudioNodeData::decode(&StudioNodeData::patch_value("hitSlop", &JsonValue::Null));
        assert_eq!(cleared.hit_slop, None);
    }

    #[test]
    fn kinds_resolve_data_first_then_library_kind_then_action() {
        let mut node = controller_node("x", 0.0, 0.0, None, None, "", false, JsonValue::Null);
        node.kind = Some("trigger".to_owned());
        assert_eq!(node_kind(&node), NodeKind::Trigger);

        node.data = StudioNodeData {
            studio_kind: Some(NodeKind::Badge),
            ..Default::default()
        }
        .encode();
        assert_eq!(node_kind(&node), NodeKind::Badge);

        node.kind = Some("not-a-studio-kind".to_owned());
        node.data = JsonValue::Null;
        assert_eq!(node_kind(&node), NodeKind::Action);
    }

    #[test]
    fn handle_sides_prefer_the_payload_field_then_data_then_default() {
        let mut node = controller_node("x", 0.0, 0.0, None, None, "", false, JsonValue::Null);
        assert_eq!(source_side_of(&node), HandleSide::Right);
        assert_eq!(target_side_of(&node), HandleSide::Left);

        node.data = StudioNodeData {
            source_position: Some(HandleSide::Bottom),
            target_position: Some(HandleSide::Top),
            ..Default::default()
        }
        .encode();
        assert_eq!(source_side_of(&node), HandleSide::Bottom);
        assert_eq!(target_side_of(&node), HandleSide::Top);

        node.source_position = Some(HandleSide::Left);
        node.target_position = Some(HandleSide::Right);
        assert_eq!(source_side_of(&node), HandleSide::Left);
        assert_eq!(target_side_of(&node), HandleSide::Right);
    }
}
