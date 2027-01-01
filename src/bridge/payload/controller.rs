//! Controller payloads read and written through the bridge.
//!
//! Author/read node and edge shapes, partial patches, deletion results
//! and save snapshots, with the conversions and label helpers they use.

use nsh_core::JsonValue;
use nsh_core::element::{JsHost, JsIn, JsKind, JsOwned, PropError, TsTypes};
use nsh_core::prelude::*;

use crate::core::changes::{EdgePatch, NodePatch, PatchField};
use crate::core::edges::{FlowPosition, MarkerSpec, PathOptions};
use crate::core::elements::{Edge, Node, NodeExtent};
use crate::core::viewport::Point as CorePoint;

use super::super::enums::{EdgeKind, HandleSide};
use super::super::js::{Point, Viewport};
use super::super::options::{EdgeMarker, EdgePathOptions};
use super::render::{EdgeRender, NodeRender};

/// The text of the `#[doc = "..."]` attributes in `attributes`, as
/// `stringify!` renders them.
fn doc_comment(attributes: &str) -> Option<String> {
    // `stringify!` spaces out the tokens and may render the text as a raw
    // string: `# [doc = r" The value."]`. This reads that one shape: doc text
    // containing a `"]` sequence or an `r#"..."#` literal is not supported.
    let normalized = attributes.replace("# [", "#[");
    let mut parts: Vec<&str> = Vec::new();
    let mut rest = normalized.as_str();

    while let Some(start) = rest.find("#[doc") {
        rest = &rest[start + "#[doc".len()..];
        rest = rest.trim_start();
        let Some(after_equals) = rest.strip_prefix('=') else {
            break;
        };
        rest = after_equals.trim_start();
        rest = rest.strip_prefix('r').unwrap_or(rest);
        let Some(text) = rest.strip_prefix('"') else {
            break;
        };
        let Some(end) = text.find("\"]") else {
            break;
        };
        parts.push(text[..end].trim());
        rest = &text[end + 2..];
    }

    // A multi-line doc comment arrives with its escapes intact.
    (!parts.is_empty()).then(|| {
        parts
            .join(" ")
            .replace("\\n", " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    })
}

/// The core data patch a bridge field asks for.
///
/// `data` is the tri-state exception: `null` is a payload value, so `Clear`
/// writes a `null` payload instead of dropping the write.
fn data_field(field: PatchField<JsonValue>) -> Option<JsonValue> {
    match field {
        PatchField::Keep => None,
        PatchField::Set(data) => Some(data),
        PatchField::Clear => Some(JsonValue::Null),
    }
}

/// A patch field value as the JS object writes it: an absent field is left
/// out instead of being written as `undefined` or `null`.
trait PatchJs {
    /// Whether the value carries no write and must be omitted.
    fn is_absent(&self) -> bool;

    /// The value to write.
    fn to_patch_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError>;
}

impl<T: JsValue> PatchJs for PatchField<T> {
    fn is_absent(&self) -> bool {
        matches!(self, Self::Keep)
    }

    fn to_patch_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        self.to_js(host)
    }
}

impl<T: JsValue> PatchJs for Option<T> {
    fn is_absent(&self) -> bool {
        self.is_none()
    }

    fn to_patch_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        self.to_js(host)
    }
}

/// Reads one object field for its `JsValue`.
///
/// Unlike the `JsObject` derive's `object_field`, this passes `null` through
/// to the field's `from_js`: that is what lets [`PatchField`] tell an absent
/// property (`Keep`) from an explicit `null` (`Clear`).
fn read_patch_field<T: JsValue>(object: JsIn<'_>, key: &str) -> Result<T, PropError> {
    let owned = object.field(key)?;

    T::from_js(owned.get()).map_err(|error| PropError(format!("`{key}`: {error}")))
}

/// Declares a bridge patch object and its JS encoding.
///
/// Each field is written as `field: "jsName" => Type`. All fields are optional
/// in the generated TypeScript. `from_js` reads them through
/// [`read_patch_field`], so a `PatchField` field sees `undefined` (absent) and
/// `null` separately, which the `JsObject` derive cannot express.
macro_rules! patch_object {
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $(
                $(#[$field_meta:meta])*
                $field:ident: $js:literal => $ty:ty
            ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Default)]
        pub struct $name {
            $(
                $(#[$field_meta])*
                pub $field: $ty,
            )*
        }

        impl JsValue for $name {
            fn ts_type(types: &mut TsTypes) -> String {
                if !::nsh_core::element::DECLARATIONS {
                    return String::new();
                }

                types.declare(stringify!($name), |types| {
                    let mut fields: Vec<String> = Vec::new();

                    $(
                        let doc = match doc_comment(stringify!($(#[$field_meta])*)) {
                            Some(doc) => format!("/** {doc} */\n  "),
                            None => String::new(),
                        };
                        fields.push(format!(
                            "  {doc}{}?: {};",
                            $js,
                            <$ty as JsValue>::ts_type(types),
                        ));
                    )*

                    let doc = match doc_comment(stringify!($(#[$meta])*)) {
                        Some(doc) => format!("/** {doc} */\n"),
                        None => String::new(),
                    };

                    format!(
                        "{doc}export interface {} {{\n{}\n}}",
                        stringify!($name),
                        fields.join("\n"),
                    )
                })
            }

            fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
                if value.kind() != JsKind::Object {
                    return Err(value.expected("an object"));
                }

                Ok(Self {
                    $(
                        $field: read_patch_field::<$ty>(value, $js)?,
                    )*
                })
            }

            fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
                let owned = JsOwned::new(host, host.new_object()?);
                let object = owned.get().raw();

                $(
                    if !PatchJs::is_absent(&self.$field) {
                        host.set_field(
                            object,
                            $js,
                            PatchJs::to_patch_js(&self.$field, host)?.into_raw(),
                        )?;
                    }
                )*

                Ok(owned)
            }
        }
    };
}

/// A node as apps author and read it: position, optional explicit size,
/// selection flag, optional label, and arbitrary JSON data.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[cfg_attr(test, derive(Default))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the reference node payload has independent flags"
)]
pub struct ControllerNode {
    /// Stable node identifier, used by edges to refer to this node.
    pub id: String,

    /// Horizontal position of the node's top-left corner in flow coordinates.
    pub x: f64,

    /// Vertical position of the node's top-left corner in flow coordinates.
    pub y: f64,

    /// Explicit width in flow points; the fallback node size applies when unset.
    pub width: Option<f64>,

    /// Explicit height in flow points; the fallback node size applies when unset.
    pub height: Option<f64>,

    /// Whether the node is selected.
    pub selected: bool,

    /// Display label the controller keeps beside the core node's data.
    pub label: Option<String>,

    /// Per-node drag override, kept beside the core node like the label:
    /// `Some(true)` always drags, `Some(false)` never drags, and `None`
    /// follows the view's `nodes_draggable` prop.
    pub draggable: Option<bool>,

    /// The node's kind, matching the reference's node `type`: a free-form
    /// string connection rules may restrict. `input`, `output` and `group`
    /// also pick the built-in box's shape when no renderer draws the node.
    pub kind: Option<String>,

    /// Arbitrary JSON carried with the node; absent is `null`.
    #[prop(default)]
    pub data: JsonValue,

    /// Whether the node is left out of paint, hit testing and focus stops.
    #[prop(default)]
    pub hidden: bool,

    /// Per-node connection gate; absent follows `nodes_connectable`.
    pub connectable: Option<bool>,

    /// Per-node selection gate; absent follows `elements_selectable`.
    pub selectable: Option<bool>,

    /// Whether the delete key removes this node (default: true).
    pub deletable: Option<bool>,

    /// Whether the node is a focus stop; absent follows `nodes_focusable`.
    pub focusable: Option<bool>,

    /// Whether the node is currently being dragged.
    #[prop(default)]
    pub dragging: bool,

    /// Whether a resize gesture is currently changing the node.
    #[prop(default)]
    pub resizing: bool,

    /// Explicit paint order. `manual` mode uses it as given; `basic` and
    /// `auto` add 1000 when the item is selected and elevation is on.
    pub z_index: Option<i32>,

    /// Fallback source handle side for edges that name no handle.
    pub source_position: Option<HandleSide>,

    /// Fallback target handle side for edges that name no handle.
    pub target_position: Option<HandleSide>,

    /// Accessible name override; absent uses the label.
    pub aria_label: Option<String>,

    /// Accessible role override (`group`, `list`, `listitem`, `region`,
    /// `button`, `splitter`); absent keeps the built-in role.
    pub aria_role: Option<String>,

    /// The node this one is placed inside; `x` and `y` are then relative to
    /// the parent's box.
    pub parent_id: Option<String>,

    /// Where the node's position is clamped.
    pub extent: Option<NodeExtent>,

    /// Whether the parent's box grows to hold this node.
    #[prop(default)]
    pub expand_parent: bool,

    /// The fraction of its own size the node's `x` and `y` refer to.
    pub origin: Option<Point>,

    /// Width used before measurement, in flow points.
    pub initial_width: Option<f64>,

    /// Height used before measurement, in flow points.
    pub initial_height: Option<f64>,
}

impl From<ControllerNode> for Node<JsonValue> {
    fn from(node: ControllerNode) -> Self {
        let data = match node.label {
            Some(label) if !label.is_empty() && data_label(&node.data).is_none() => {
                with_data_label(node.data, &label)
            }
            _ => node.data,
        };

        Self {
            id: node.id,
            position: CorePoint {
                x: node.x,
                y: node.y,
            },
            data,
            selected: node.selected,
            dragging: node.dragging,
            resizing: node.resizing,
            measured: None,
            width: node.width,
            height: node.height,
            hidden: node.hidden,
            connectable: node.connectable,
            selectable: node.selectable,
            deletable: node.deletable,
            focusable: node.focusable,
            z_index: node.z_index,
            source_position: node.source_position.map(FlowPosition::from),
            target_position: node.target_position.map(FlowPosition::from),
            aria_label: node.aria_label,
            aria_role: node.aria_role,
            kind: node.kind,
            draggable: node.draggable,
            parent_id: node.parent_id,
            extent: node.extent,
            expand_parent: node.expand_parent,
            origin: node.origin.map(Into::into),
            initial_width: node.initial_width,
            initial_height: node.initial_height,
        }
    }
}

impl From<NodeRender> for ControllerNode {
    fn from(node: NodeRender) -> Self {
        Self {
            id: node.id,
            x: node.x,
            y: node.y,
            width: node.width,
            height: node.height,
            selected: node.selected,
            label: Some(node.label),
            draggable: node.draggable,
            kind: node.kind,
            data: node.data,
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
            aria_label: node.aria_label,
            aria_role: node.aria_role,
            parent_id: node.parent_id,
            extent: node.extent,
            expand_parent: node.expand_parent,
            origin: node.origin,
            initial_width: node.initial_width,
            initial_height: node.initial_height,
        }
    }
}

impl From<&NodeRender> for Node<JsonValue> {
    fn from(node: &NodeRender) -> Self {
        let data = if !node.label.is_empty() && data_label(&node.data).is_none() {
            with_data_label(node.data.clone(), &node.label)
        } else {
            node.data.clone()
        };

        Self {
            id: node.id.clone(),
            position: CorePoint {
                x: node.x,
                y: node.y,
            },
            data,
            selected: node.selected,
            dragging: node.dragging,
            resizing: node.resizing,
            measured: None,
            width: node.width,
            height: node.height,
            hidden: node.hidden,
            connectable: node.connectable,
            selectable: node.selectable,
            deletable: node.deletable,
            focusable: node.focusable,
            z_index: node.z_index,
            source_position: node.source_position.map(FlowPosition::from),
            target_position: node.target_position.map(FlowPosition::from),
            aria_label: node.aria_label.clone(),
            aria_role: node.aria_role.clone(),
            kind: node.kind.clone(),
            draggable: node.draggable,
            parent_id: node.parent_id.clone(),
            extent: node.extent,
            expand_parent: node.expand_parent,
            origin: node.origin.map(Into::into),
            initial_width: node.initial_width,
            initial_height: node.initial_height,
        }
    }
}

impl From<Node<JsonValue>> for ControllerNode {
    fn from(node: Node<JsonValue>) -> Self {
        let label = data_label(&node.data);

        Self {
            id: node.id,
            x: node.position.x,
            y: node.position.y,
            width: node.width,
            height: node.height,
            selected: node.selected,
            label,
            draggable: node.draggable,
            kind: node.kind,
            data: node.data,
            hidden: node.hidden,
            connectable: node.connectable,
            selectable: node.selectable,
            deletable: node.deletable,
            focusable: node.focusable,
            dragging: node.dragging,
            resizing: node.resizing,
            z_index: node.z_index,
            source_position: node.source_position.map(HandleSide::from),
            target_position: node.target_position.map(HandleSide::from),
            aria_label: node.aria_label,
            aria_role: node.aria_role,
            parent_id: node.parent_id,
            extent: node.extent,
            expand_parent: node.expand_parent,
            origin: node.origin.map(Into::into),
            initial_width: node.initial_width,
            initial_height: node.initial_height,
        }
    }
}

/// A node's `data.label` string, when it is non-empty.
pub(crate) fn data_label(data: &JsonValue) -> Option<String> {
    data.get("label")
        .and_then(JsonValue::as_str)
        .filter(|label| !label.is_empty())
        .map(str::to_owned)
}

/// `data` with its `label` key set to `label`.
///
/// A null payload becomes an object; a payload that is not an object keeps
/// its value, because a JSON scalar has no keys to add.
#[expect(
    clippy::default_trait_access,
    reason = "serde_json's map type is not nameable from this crate"
)]
pub(crate) fn with_data_label(data: JsonValue, label: &str) -> JsonValue {
    let mut value = match data {
        JsonValue::Object(object) => JsonValue::Object(object),
        JsonValue::Null => JsonValue::Object(Default::default()),
        other => return other,
    };

    if let Some(object) = value.as_object_mut() {
        object.insert("label".to_owned(), JsonValue::from(label));
    }

    value
}

/// `data` with its `label` key removed.
///
/// Only an object payload has keys; every other payload stays as it is.
pub(crate) fn without_data_label(data: JsonValue) -> JsonValue {
    let JsonValue::Object(mut object) = data else {
        return data;
    };
    object.remove("label");

    JsonValue::Object(object)
}

/// The core side for a TSX handle side.
/// An edge as apps author and read it.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct ControllerEdge {
    /// Stable edge identifier.
    pub id: String,

    /// Identifier of the node the edge leaves.
    pub source: String,

    /// Identifier of the node the edge reaches.
    pub target: String,

    /// Identifier of the source handle, when one is specified.
    pub source_handle: Option<String>,

    /// Identifier of the target handle, when one is specified.
    pub target_handle: Option<String>,

    /// Whether the edge is selected.
    pub selected: bool,

    /// How the edge is routed; absent uses the view's defaults, then bezier.
    pub kind: Option<EdgeKind>,

    /// The route's options; absent uses the view's defaults, then the
    /// reference defaults.
    pub path_options: Option<EdgePathOptions>,

    /// The marker drawn at the source end; absent uses the view's default.
    pub marker_start: Option<EdgeMarker>,

    /// The marker drawn at the target end; absent uses the view's default.
    pub marker_end: Option<EdgeMarker>,

    /// Arbitrary JSON carried with the edge; absent is `null`.
    #[prop(default)]
    pub data: JsonValue,

    /// Text label; absent falls back to `data.label`.
    pub label: Option<String>,

    /// Whether the label paints a background box; absent uses the default.
    pub label_show_bg: Option<bool>,

    /// Label background padding in flow points.
    pub label_bg_padding: Option<f64>,

    /// Label background corner radius in flow points.
    pub label_bg_radius: Option<f64>,

    /// Whether the edge is left out of paint, hit testing and focus stops.
    #[prop(default)]
    pub hidden: bool,

    /// Per-edge selection gate; absent uses the edge defaults, then
    /// `elements_selectable`.
    pub selectable: Option<bool>,

    /// Whether the delete key removes this edge; absent uses the edge
    /// defaults, then true.
    pub deletable: Option<bool>,

    /// Whether the edge is a focus stop; absent uses `edges_focusable`.
    pub focusable: Option<bool>,

    /// Per-edge reconnect gate; absent uses `edges_reconnectable`.
    pub reconnectable: Option<bool>,

    /// Hit width override in flow points; absent uses the view prop.
    pub interaction_width: Option<f64>,

    /// Explicit paint order. `manual` mode uses it as given; `basic` and
    /// `auto` add 1000 when the item is selected and elevation is on.
    pub z_index: Option<i32>,

    /// Whether the stroke marches with dashes. Defaults OR in: a
    /// `default_edge_options.animated = true` animates this edge even when
    /// this is false.
    #[prop(default)]
    pub animated: bool,

    /// Accessible name override; absent uses the label or id.
    pub aria_label: Option<String>,

    /// Accessible role override (`group`, `list`, `listitem`, `region`,
    /// `button`, `splitter`); absent keeps the built-in role.
    pub aria_role: Option<String>,

    /// App-defined edge type name, selecting the renderer that draws the
    /// edge's content. The route kind is separate.
    pub edge_type: Option<String>,
}

impl From<ControllerEdge> for Edge<JsonValue> {
    fn from(edge: ControllerEdge) -> Self {
        Self {
            id: edge.id,
            source: edge.source,
            target: edge.target,
            source_handle: edge.source_handle,
            target_handle: edge.target_handle,
            data: edge.data,
            selected: edge.selected,
            kind: edge.kind.map(Into::into),
            path_options: edge.path_options.map_or_default(PathOptions::from),
            marker_start: edge.marker_start.map(MarkerSpec::from),
            marker_end: edge.marker_end.map(MarkerSpec::from),
            hidden: edge.hidden,
            selectable: edge.selectable,
            deletable: edge.deletable,
            focusable: edge.focusable,
            reconnectable: edge.reconnectable,
            interaction_width: edge.interaction_width,
            z_index: edge.z_index,
            animated: edge.animated,
            aria_label: edge.aria_label,
            aria_role: edge.aria_role,
            edge_type: edge.edge_type,
            label: edge.label,
            label_show_bg: edge.label_show_bg,
            label_bg_padding: edge.label_bg_padding,
            label_bg_radius: edge.label_bg_radius,
        }
    }
}

impl From<EdgeRender> for ControllerEdge {
    fn from(edge: EdgeRender) -> Self {
        Self {
            id: edge.id,
            source: edge.source,
            target: edge.target,
            source_handle: edge.source_handle,
            target_handle: edge.target_handle,
            selected: edge.selected,
            kind: edge.kind,
            path_options: edge.path_options,
            marker_start: edge.marker_start,
            marker_end: edge.marker_end,
            data: edge.data,
            label: edge.label,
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
            aria_label: edge.aria_label,
            aria_role: edge.aria_role,
            edge_type: edge.edge_type,
        }
    }
}

impl From<&EdgeRender> for Edge<JsonValue> {
    fn from(edge: &EdgeRender) -> Self {
        let path_options = edge
            .path_options
            .as_ref()
            .map_or_default(|options| PathOptions {
                curvature: options.curvature,
                border_radius: options.border_radius,
                offset: options.offset,
                step_position: options.step_position,
                center: options.center.map(Into::into),
            });

        let marker_start = edge.marker_start.as_ref().map(|marker| MarkerSpec {
            kind: marker.kind.into(),
            color: marker.color.clone(),
            width: marker.width,
            height: marker.height,
            stroke_width: marker.stroke_width,
        });

        let marker_end = edge.marker_end.as_ref().map(|marker| MarkerSpec {
            kind: marker.kind.into(),
            color: marker.color.clone(),
            width: marker.width,
            height: marker.height,
            stroke_width: marker.stroke_width,
        });

        Self {
            id: edge.id.clone(),
            source: edge.source.clone(),
            target: edge.target.clone(),
            source_handle: edge.source_handle.clone(),
            target_handle: edge.target_handle.clone(),
            data: edge.data.clone(),
            selected: edge.selected,
            kind: edge.kind.map(Into::into),
            path_options,
            marker_start,
            marker_end,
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
            label: edge.label.clone(),
            label_show_bg: edge.label_show_bg,
            label_bg_padding: edge.label_bg_padding,
            label_bg_radius: edge.label_bg_radius,
        }
    }
}

impl From<Edge<JsonValue>> for ControllerEdge {
    fn from(edge: Edge<JsonValue>) -> Self {
        Self {
            id: edge.id,
            source: edge.source,
            target: edge.target,
            source_handle: edge.source_handle,
            target_handle: edge.target_handle,
            selected: edge.selected,
            kind: edge.kind.map(Into::into),
            path_options: if edge.path_options == PathOptions::default() {
                None
            } else {
                Some(EdgePathOptions::from(edge.path_options))
            },
            marker_start: edge.marker_start.map(EdgeMarker::from),
            marker_end: edge.marker_end.map(EdgeMarker::from),
            data: edge.data,
            label: edge.label,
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
            aria_label: edge.aria_label,
            aria_role: edge.aria_role,
            edge_type: edge.edge_type,
        }
    }
}

patch_object! {
    #[doc = "Partial node update: an absent field keeps its value, a value writes it, and `null` clears it.\n\nCleared fields take their empty value: `None` where the field is optional (a parent link, an extent, a size), `false` for flags, `0` for the `x`/`y` position axes, and the default for specs. `data` is the exception: `null` is a payload value, so it writes a `null` payload instead of clearing it."]
    pub struct ControllerNodePatch {
        /// Horizontal position to write, when set; `null` writes 0.
        x: "x" => PatchField<f64>,
        /// Vertical position to write, when set; `null` writes 0.
        y: "y" => PatchField<f64>,
        /// Explicit width to write, when set.
        width: "width" => PatchField<f64>,
        /// Explicit height to write, when set.
        height: "height" => PatchField<f64>,
        /// Selection flag to write, when set.
        selected: "selected" => PatchField<bool>,
        /// Label to write into the node's `label` data key, when set; unset
        /// keeps the current label.
        label: "label" => PatchField<String>,
        /// Per-node drag override to write, when set; unset keeps the current
        /// override.
        draggable: "draggable" => PatchField<bool>,
        /// Node kind to write, when set; unset keeps the current kind.
        kind: "kind" => PatchField<String>,
        /// Data payload to write, when set; it replaces the node's data.
        data: "data" => PatchField<JsonValue>,
        /// Hidden flag to write, when set.
        hidden: "hidden" => PatchField<bool>,
        /// Connection gate to write, when set.
        connectable: "connectable" => PatchField<bool>,
        /// Selection gate to write, when set.
        selectable: "selectable" => PatchField<bool>,
        /// Delete gate to write, when set.
        deletable: "deletable" => PatchField<bool>,
        /// Focus gate to write, when set.
        focusable: "focusable" => PatchField<bool>,
        /// Dragging flag to write, when set.
        dragging: "dragging" => PatchField<bool>,
        /// Resizing flag to write, when set.
        resizing: "resizing" => PatchField<bool>,
        /// Paint order to write, when set.
        z_index: "zIndex" => PatchField<i32>,
        /// Fallback source handle side to write, when set.
        source_position: "sourcePosition" => PatchField<HandleSide>,
        /// Fallback target handle side to write, when set.
        target_position: "targetPosition" => PatchField<HandleSide>,
        /// Accessible name to write, when set.
        aria_label: "ariaLabel" => PatchField<String>,
        /// Accessible role override to write, when set.
        aria_role: "ariaRole" => PatchField<String>,
        /// Parent node id to write, when set.
        parent_id: "parentId" => PatchField<String>,
        /// Position extent to write, when set.
        extent: "extent" => PatchField<NodeExtent>,
        /// Whether the node grows its parent, when set.
        expand_parent: "expandParent" => PatchField<bool>,
        /// Position origin to write, when set.
        origin: "origin" => PatchField<Point>,
        /// Pre-measurement width to write, when set.
        initial_width: "initialWidth" => PatchField<f64>,
        /// Pre-measurement height to write, when set.
        initial_height: "initialHeight" => PatchField<f64>,
    }
}

impl ControllerNodePatch {
    /// Builds the core patch, combining `x` and `y` over `origin` so a
    /// single-axis update keeps the other coordinate. A cleared axis writes
    /// 0 and leaves the other axis alone.
    pub(crate) fn into_node_patch(self, origin: CorePoint) -> NodePatch<JsonValue> {
        let position = if self.x.is_keep() && self.y.is_keep() {
            PatchField::Keep
        } else {
            PatchField::Set(CorePoint {
                x: match self.x {
                    PatchField::Set(value) => value,
                    PatchField::Clear => 0.0,
                    PatchField::Keep => origin.x,
                },
                y: match self.y {
                    PatchField::Set(value) => value,
                    PatchField::Clear => 0.0,
                    PatchField::Keep => origin.y,
                },
            })
        };

        NodePatch {
            position,
            dragging: self.dragging,
            selected: self.selected,
            width: self.width,
            height: self.height,
            measured: PatchField::Keep,
            data: data_field(self.data),
            hidden: self.hidden,
            connectable: self.connectable,
            selectable: self.selectable,
            deletable: self.deletable,
            focusable: self.focusable,
            resizing: self.resizing,
            z_index: self.z_index,
            source_position: self.source_position.map(FlowPosition::from),
            target_position: self.target_position.map(FlowPosition::from),
            aria_label: self.aria_label,
            aria_role: self.aria_role,
            parent_id: self.parent_id,
            extent: self.extent,
            expand_parent: self.expand_parent,
            origin: self.origin.map(Into::into),
            initial_width: self.initial_width,
            initial_height: self.initial_height,
        }
    }
}

patch_object! {
    #[doc = "Partial edge update: an absent field keeps its value, a value writes it, and `null` clears it.\n\nCleared fields take their empty value, as for `ControllerNodePatch`; `data` writes a `null` payload instead of clearing."]
    pub struct ControllerEdgePatch {
        /// Source node id to write, when set.
        source: "source" => PatchField<String>,
        /// Target node id to write, when set.
        target: "target" => PatchField<String>,
        /// Source handle id to write, when set.
        source_handle: "sourceHandle" => PatchField<String>,
        /// Target handle id to write, when set.
        target_handle: "targetHandle" => PatchField<String>,
        /// Selection flag to write, when set.
        selected: "selected" => PatchField<bool>,
        /// Route to write, when set.
        kind: "kind" => PatchField<EdgeKind>,
        /// Route options to write, when set; `null` clears them.
        path_options: "pathOptions" => PatchField<EdgePathOptions>,
        /// Source marker to write, when set; `null` clears it.
        marker_start: "markerStart" => PatchField<EdgeMarker>,
        /// Target marker to write, when set; `null` clears it.
        marker_end: "markerEnd" => PatchField<EdgeMarker>,
        /// Data payload to write, when set; it replaces the edge's data.
        data: "data" => PatchField<JsonValue>,
        /// Text label to write, when set.
        label: "label" => PatchField<String>,
        /// Label background flag to write, when set.
        label_show_bg: "labelShowBg" => PatchField<bool>,
        /// Label background padding to write, when set.
        label_bg_padding: "labelBgPadding" => PatchField<f64>,
        /// Label background radius to write, when set.
        label_bg_radius: "labelBgRadius" => PatchField<f64>,
        /// Hidden flag to write, when set.
        hidden: "hidden" => PatchField<bool>,
        /// Selection gate to write, when set.
        selectable: "selectable" => PatchField<bool>,
        /// Delete gate to write, when set.
        deletable: "deletable" => PatchField<bool>,
        /// Focus gate to write, when set.
        focusable: "focusable" => PatchField<bool>,
        /// Reconnect gate to write, when set.
        reconnectable: "reconnectable" => PatchField<bool>,
        /// Hit width to write, when set.
        interaction_width: "interactionWidth" => PatchField<f64>,
        /// Paint order to write, when set.
        z_index: "zIndex" => PatchField<i32>,
        /// Dash animation flag to write, when set.
        animated: "animated" => PatchField<bool>,
        /// Accessible name to write, when set.
        aria_label: "ariaLabel" => PatchField<String>,
        /// Accessible role override to write, when set.
        aria_role: "ariaRole" => PatchField<String>,
        /// App-defined edge type name, selecting the renderer that draws the
        /// edge's content. The route kind is separate.
        edge_type: "edgeType" => PatchField<String>,
    }
}

impl ControllerEdgePatch {
    /// Builds the core patch from the set fields.
    pub(crate) fn into_edge_patch(self) -> EdgePatch<JsonValue> {
        EdgePatch {
            source: self.source,
            target: self.target,
            source_handle: self.source_handle,
            target_handle: self.target_handle,
            selected: self.selected,
            kind: self.kind.map(Into::into),
            path_options: self.path_options.map(Into::into),
            marker_start: self.marker_start.map(Into::into),
            marker_end: self.marker_end.map(Into::into),
            data: data_field(self.data),
            hidden: self.hidden,
            selectable: self.selectable,
            deletable: self.deletable,
            focusable: self.focusable,
            reconnectable: self.reconnectable,
            interaction_width: self.interaction_width,
            z_index: self.z_index,
            animated: self.animated,
            aria_label: self.aria_label,
            aria_role: self.aria_role,
            edge_type: self.edge_type,
            label: self.label,
            label_show_bg: self.label_show_bg,
            label_bg_padding: self.label_bg_padding,
            label_bg_radius: self.label_bg_radius,
        }
    }
}

/// One node patch with its target id, for a batched `updateNodes` call.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ControllerNodeUpdate {
    /// The node the patch writes.
    pub id: String,

    /// The patch to write onto the node.
    pub patch: ControllerNodePatch,
}

/// One edge patch with its target id, for a batched `updateEdges` call.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ControllerEdgeUpdate {
    /// The edge the patch writes.
    pub id: String,

    /// The patch to write onto the edge.
    pub patch: ControllerEdgePatch,
}

/// A patch field from TSX: absent keeps, `null` clears, a value sets.
///
/// This is the bridge half of [`PatchField`]: the core type stays free of
/// NSH imports, and this impl gives it its JS encoding. A field typed
/// `T | null` is optional in the generated declarations, so an app writes
/// `undefined` (or omits it) to keep, `null` to clear, and a value to set.
impl<T: JsValue> JsValue for PatchField<T> {
    fn ts_type(types: &mut TsTypes) -> String {
        format!("{} | null", T::ts_type(types))
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        match value.kind() {
            JsKind::Undefined => Ok(Self::Keep),
            JsKind::Null => Ok(Self::Clear),
            _ => T::from_js(value).map(Self::Set),
        }
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        match self {
            Self::Keep => Ok(JsOwned::new(host, host.undefined())),
            Self::Clear => Ok(JsOwned::new(host, host.null())),
            Self::Set(value) => value.to_js(host),
        }
    }
}

/// What a deletion removed.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct Deletion {
    /// Nodes that were removed, in graph order.
    #[prop(ts = "ControllerNode[]")]
    pub deleted_nodes: Vec<ControllerNode>,

    /// Edges that were removed, in graph order.
    #[prop(ts = "ControllerEdge[]")]
    pub deleted_edges: Vec<ControllerEdge>,
}

/// Save/restore snapshot (reference `toObject` shape).
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct Snapshot {
    /// Every node, in graph order.
    #[prop(ts = "ControllerNode[]")]
    pub nodes: Vec<ControllerNode>,

    /// Every edge, in graph order.
    #[prop(ts = "ControllerEdge[]")]
    pub edges: Vec<ControllerEdge>,

    /// The current viewport.
    pub viewport: Viewport,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn into_node_patch_clears_axes_to_zero() {
        let origin = CorePoint { x: 10.0, y: 20.0 };

        let patch = ControllerNodePatch {
            x: PatchField::Clear,
            ..ControllerNodePatch::default()
        }
        .into_node_patch(origin);
        assert_eq!(
            patch.position,
            PatchField::Set(CorePoint { x: 0.0, y: 20.0 }),
            "a cleared x writes 0 and keeps y",
        );

        let patch = ControllerNodePatch {
            y: PatchField::Clear,
            ..ControllerNodePatch::default()
        }
        .into_node_patch(origin);
        assert_eq!(
            patch.position,
            PatchField::Set(CorePoint { x: 10.0, y: 0.0 }),
            "a cleared y writes 0 and keeps x",
        );

        let patch = ControllerNodePatch {
            x: PatchField::Clear,
            y: PatchField::Clear,
            ..ControllerNodePatch::default()
        }
        .into_node_patch(origin);
        assert_eq!(
            patch.position,
            PatchField::Set(CorePoint { x: 0.0, y: 0.0 }),
            "both axes cleared write 0",
        );

        let patch = ControllerNodePatch {
            x: 50.0.into(),
            y: PatchField::Clear,
            ..ControllerNodePatch::default()
        }
        .into_node_patch(origin);
        assert_eq!(
            patch.position,
            PatchField::Set(CorePoint { x: 50.0, y: 0.0 }),
            "a set x writes its value while a cleared y writes 0",
        );

        let patch = ControllerNodePatch {
            x: PatchField::Clear,
            y: 60.0.into(),
            ..ControllerNodePatch::default()
        }
        .into_node_patch(origin);
        assert_eq!(
            patch.position,
            PatchField::Set(CorePoint { x: 0.0, y: 60.0 }),
            "a cleared x writes 0 while a set y writes its value",
        );

        let patch = ControllerNodePatch::default().into_node_patch(origin);
        assert_eq!(
            patch.position,
            PatchField::Keep,
            "both axes kept leave the position alone",
        );
    }

    #[test]
    fn doc_comment_reads_stringified_doc_attributes() {
        assert_eq!(
            doc_comment(stringify!(#[doc = " one"] #[doc = " two"])),
            Some("one two".to_owned()),
        );
        assert_eq!(doc_comment(stringify!(#[derive(Debug)])), None);
        assert_eq!(
            doc_comment(stringify!(
                /// The value.
                value
            )),
            Some("The value.".to_owned()),
            "a raw-string doc attribute is read too",
        );
    }
}
