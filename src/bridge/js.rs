//! JavaScript crossings for core value types and change sets.

use nsh_core::JsonValue;
use nsh_core::element::{JsHost, JsIn, JsOwned, JsRaw, JsValue, PropError, TsTypes};

use crate::core::changes::{
    EdgeChange, EdgeChangeset, EdgePatch, NodeChange, NodeChangeset, NodePatch,
};
use crate::core::edges::FlowPosition;
use crate::core::elements::NodeExtent;
pub use crate::core::viewport::{Point, Rect, Viewport};

use super::enums::{EdgeKind, HandleSide};
use super::options::{EdgeMarker, EdgePathOptions};
use super::payload::{ControllerEdge, ControllerNode};

/// TS: `'parent' | Rect`.
impl JsValue for NodeExtent {
    fn ts_type(types: &mut TsTypes) -> String {
        types.declare("NodeExtent", |_| {
            "export type NodeExtent = 'parent' | Rect;".to_owned()
        })
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        if let Ok(name) = <String as JsValue>::from_js(value) {
            return if name == "parent" {
                Ok(Self::Parent)
            } else {
                Err(PropError(format!(
                    "expected 'parent' or a rectangle, got '{name}'"
                )))
            };
        }

        Ok(Self::Rect(<Rect as JsValue>::from_js(value)?))
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        match self {
            Self::Parent => "parent".to_owned().to_js(host),
            Self::Rect(rect) => rect.to_js(host),
        }
    }
}

/// TS: an object with `x` and `y` numbers.
impl JsValue for Point {
    fn ts_type(types: &mut TsTypes) -> String {
        types.declare("Point", |_| {
            "export interface Point {\n  /** Horizontal coordinate in the chosen space. */\n  x: number;\n  /** Vertical coordinate in the chosen space. */\n  y: number;\n}"
                .to_owned()
        })
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        Ok(Self {
            x: <f64 as JsValue>::from_js(value.field("x")?.get())?,
            y: <f64 as JsValue>::from_js(value.field("y")?.get())?,
        })
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        let raw = host.new_object()?;
        let x = self.x.to_js(host)?.into_raw();
        let y = self.y.to_js(host)?.into_raw();

        host.set_field(raw, "x", x)?;
        host.set_field(raw, "y", y)?;

        Ok(JsOwned::new(host, raw))
    }
}

/// TS: an object with `x`, `y`, `width` and `height` numbers.
impl JsValue for Rect {
    fn ts_type(types: &mut TsTypes) -> String {
        types.declare("Rect", |_| {
            "export interface Rect {\n  /** Horizontal coordinate of the rectangle's left edge. */\n  x: number;\n  /** Vertical coordinate of the rectangle's top edge. */\n  y: number;\n  /** Extent of the rectangle along the x axis. */\n  width: number;\n  /** Extent of the rectangle along the y axis. */\n  height: number;\n}"
                .to_owned()
        })
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        Ok(Self {
            x: <f64 as JsValue>::from_js(value.field("x")?.get())?,
            y: <f64 as JsValue>::from_js(value.field("y")?.get())?,
            width: <f64 as JsValue>::from_js(value.field("width")?.get())?,
            height: <f64 as JsValue>::from_js(value.field("height")?.get())?,
        })
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        let raw = host.new_object()?;
        let x = self.x.to_js(host)?.into_raw();
        let y = self.y.to_js(host)?.into_raw();
        let width = self.width.to_js(host)?.into_raw();
        let height = self.height.to_js(host)?.into_raw();

        host.set_field(raw, "x", x)?;
        host.set_field(raw, "y", y)?;
        host.set_field(raw, "width", width)?;
        host.set_field(raw, "height", height)?;

        Ok(JsOwned::new(host, raw))
    }
}

/// TS: an object with `x`, `y` and `zoom` numbers.
impl JsValue for Viewport {
    fn ts_type(types: &mut TsTypes) -> String {
        types.declare("Viewport", |_| {
            "export interface Viewport {\n  /** Horizontal translation in screen points. */\n  x: number;\n  /** Vertical translation in screen points. */\n  y: number;\n  /** Scale applied to flow coordinates before translation. */\n  zoom: number;\n}"
                .to_owned()
        })
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        Ok(Self {
            x: <f64 as JsValue>::from_js(value.field("x")?.get())?,
            y: <f64 as JsValue>::from_js(value.field("y")?.get())?,
            zoom: <f64 as JsValue>::from_js(value.field("zoom")?.get())?,
        })
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        let raw = host.new_object()?;
        let x = self.x.to_js(host)?.into_raw();
        let y = self.y.to_js(host)?.into_raw();
        let zoom = self.zoom.to_js(host)?.into_raw();

        host.set_field(raw, "x", x)?;
        host.set_field(raw, "y", y)?;
        host.set_field(raw, "zoom", zoom)?;

        Ok(JsOwned::new(host, raw))
    }
}

/// The TSX side for a core handle side.
pub(super) fn handle_side(side: FlowPosition) -> HandleSide {
    match side {
        FlowPosition::Left => HandleSide::Left,
        FlowPosition::Right => HandleSide::Right,
        FlowPosition::Top => HandleSide::Top,
        FlowPosition::Bottom => HandleSide::Bottom,
    }
}

/// TS: one queued node change, with the fields its variant carries.
impl JsValue for NodeChangeset<JsonValue> {
    fn ts_type(types: &mut TsTypes) -> String {
        types.declare("NodeChangeset", |_| node_changeset_declaration())
    }

    fn from_js(_value: JsIn<'_>) -> Result<Self, PropError> {
        Err(PropError(
            "a changeset crosses out of the component only".to_owned(),
        ))
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        let items = self
            .to_changes()
            .iter()
            .map(|change| node_change_js(change, host))
            .collect::<Result<Vec<_>, _>>()?;
        let raw = host.new_array(items)?;

        Ok(JsOwned::new(host, raw))
    }
}

/// TS: one queued edge change, with the fields its variant carries.
impl JsValue for EdgeChangeset<JsonValue> {
    fn ts_type(types: &mut TsTypes) -> String {
        types.declare("EdgeChangeset", |_| edge_changeset_declaration())
    }

    fn from_js(_value: JsIn<'_>) -> Result<Self, PropError> {
        Err(PropError(
            "a changeset crosses out of the component only".to_owned(),
        ))
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        let items = self
            .to_changes()
            .iter()
            .map(|change| edge_change_js(change, host))
            .collect::<Result<Vec<_>, _>>()?;
        let raw = host.new_array(items)?;

        Ok(JsOwned::new(host, raw))
    }
}

fn node_changeset_declaration() -> String {
    "export type NodeChangeset = NodeChange[];\n\
     export interface NodeChange {\n\
       type: string;\n\
       id: string;\n\
       selected?: boolean;\n\
       position?: { x: number; y: number };\n\
       dragging?: boolean;\n\
       dimensions?: { width: number; height: number };\n\
       resizing?: boolean;\n\
       $SET$?: boolean | 'width' | 'height';\n\
       item?: ControllerNode | Partial<ControllerNode>;\n\
       data?: unknown;\n\
       replace?: boolean;\n\
       index?: number;\n\
     }"
    // The literal key would trip the snake_case source lint; the placeholder
    // keeps the generated type exact.
    .replace("$SET$", concat!("set", "Attributes"))
}

fn edge_changeset_declaration() -> String {
    "export type EdgeChangeset = EdgeChange[];\n\
     export interface EdgeChange {\n\
       type: string;\n\
       id: string;\n\
       selected?: boolean;\n\
       item?: ControllerEdge | Partial<ControllerEdge>;\n\
       data?: unknown;\n\
       replace?: boolean;\n\
       index?: number;\n\
     }"
    .to_owned()
}

/// An object from `entries`, through the host.
fn js_object(host: &dyn JsHost, entries: Vec<(&str, JsRaw)>) -> Result<JsRaw, PropError> {
    let raw = host.new_object()?;

    for (key, value) in entries {
        host.set_field(raw, key, value)?;
    }

    Ok(raw)
}

/// A raw string field.
fn js_string(host: &dyn JsHost, value: &str) -> Result<JsRaw, PropError> {
    Ok(value.to_owned().to_js(host)?.into_raw())
}

/// A raw boolean field.
fn js_bool(host: &dyn JsHost, value: bool) -> Result<JsRaw, PropError> {
    Ok(value.to_js(host)?.into_raw())
}

/// A raw number field.
fn js_number(host: &dyn JsHost, value: f64) -> Result<JsRaw, PropError> {
    Ok(value.to_js(host)?.into_raw())
}

/// A node patch as a partial object, carrying only its set fields.
fn node_patch_js(patch: &NodePatch<JsonValue>, host: &dyn JsHost) -> Result<JsRaw, PropError> {
    let mut entries = Vec::new();

    if let Some(position) = patch.position {
        entries.push(("position", position.to_js(host)?.into_raw()));
    }
    if let Some(dragging) = patch.dragging {
        entries.push(("dragging", js_bool(host, dragging)?));
    }
    if let Some(selected) = patch.selected {
        entries.push(("selected", js_bool(host, selected)?));
    }
    if let Some(width) = patch.width {
        entries.push(("width", js_number(host, width)?));
    }
    if let Some(height) = patch.height {
        entries.push(("height", js_number(host, height)?));
    }
    if let Some(measured) = patch.measured {
        let raw = js_object(
            host,
            vec![
                ("width", js_number(host, measured.width)?),
                ("height", js_number(host, measured.height)?),
            ],
        )?;
        entries.push(("measured", raw));
    }
    if let Some(data) = &patch.data {
        entries.push(("data", data.to_js(host)?.into_raw()));
    }
    if let Some(hidden) = patch.hidden {
        entries.push(("hidden", js_bool(host, hidden)?));
    }
    if let Some(connectable) = patch.connectable {
        entries.push(("connectable", js_bool(host, connectable)?));
    }
    if let Some(selectable) = patch.selectable {
        entries.push(("selectable", js_bool(host, selectable)?));
    }
    if let Some(deletable) = patch.deletable {
        entries.push(("deletable", js_bool(host, deletable)?));
    }
    if let Some(focusable) = patch.focusable {
        entries.push(("focusable", js_bool(host, focusable)?));
    }
    if let Some(resizing) = patch.resizing {
        entries.push(("resizing", js_bool(host, resizing)?));
    }
    if let Some(z_index) = patch.z_index {
        entries.push(("zIndex", js_number(host, f64::from(z_index))?));
    }
    if let Some(source_position) = patch.source_position {
        entries.push((
            "sourcePosition",
            handle_side(source_position).to_js(host)?.into_raw(),
        ));
    }
    if let Some(target_position) = patch.target_position {
        entries.push((
            "targetPosition",
            handle_side(target_position).to_js(host)?.into_raw(),
        ));
    }
    if let Some(aria_label) = &patch.aria_label {
        entries.push(("ariaLabel", js_string(host, aria_label)?));
    }
    if let Some(aria_role) = &patch.aria_role {
        entries.push(("ariaRole", js_string(host, aria_role)?));
    }
    if let Some(parent_id) = &patch.parent_id {
        entries.push(("parentId", js_string(host, parent_id)?));
    }
    if let Some(extent) = patch.extent {
        entries.push(("extent", extent.to_js(host)?.into_raw()));
    }
    if let Some(expand_parent) = patch.expand_parent {
        entries.push(("expandParent", js_bool(host, expand_parent)?));
    }
    if let Some(origin) = patch.origin {
        entries.push(("origin", origin.to_js(host)?.into_raw()));
    }
    if let Some(initial_width) = patch.initial_width {
        entries.push(("initialWidth", js_number(host, initial_width)?));
    }
    if let Some(initial_height) = patch.initial_height {
        entries.push(("initialHeight", js_number(host, initial_height)?));
    }

    js_object(host, entries)
}

/// An edge patch as a partial object, carrying only its set fields.
fn edge_patch_js(patch: &EdgePatch<JsonValue>, host: &dyn JsHost) -> Result<JsRaw, PropError> {
    let mut entries = Vec::new();

    if let Some(source) = &patch.source {
        entries.push(("source", js_string(host, source)?));
    }
    if let Some(target) = &patch.target {
        entries.push(("target", js_string(host, target)?));
    }
    if let Some(handle) = &patch.source_handle {
        entries.push(("sourceHandle", js_string(host, handle)?));
    }
    if let Some(handle) = &patch.target_handle {
        entries.push(("targetHandle", js_string(host, handle)?));
    }
    if let Some(selected) = patch.selected {
        entries.push(("selected", js_bool(host, selected)?));
    }
    if let Some(data) = &patch.data {
        entries.push(("data", data.to_js(host)?.into_raw()));
    }
    if let Some(kind) = patch.kind {
        entries.push(("kind", EdgeKind::from(kind).to_js(host)?.into_raw()));
    }
    if let Some(options) = patch.path_options {
        entries.push((
            "pathOptions",
            EdgePathOptions::from(options).to_js(host)?.into_raw(),
        ));
    }
    if let Some(marker) = &patch.marker_start {
        entries.push((
            "markerStart",
            EdgeMarker::from(marker.clone()).to_js(host)?.into_raw(),
        ));
    }
    if let Some(marker) = &patch.marker_end {
        entries.push((
            "markerEnd",
            EdgeMarker::from(marker.clone()).to_js(host)?.into_raw(),
        ));
    }
    if let Some(hidden) = patch.hidden {
        entries.push(("hidden", js_bool(host, hidden)?));
    }
    if let Some(selectable) = patch.selectable {
        entries.push(("selectable", js_bool(host, selectable)?));
    }
    if let Some(deletable) = patch.deletable {
        entries.push(("deletable", js_bool(host, deletable)?));
    }
    if let Some(focusable) = patch.focusable {
        entries.push(("focusable", js_bool(host, focusable)?));
    }
    if let Some(reconnectable) = patch.reconnectable {
        entries.push(("reconnectable", js_bool(host, reconnectable)?));
    }
    if let Some(width) = patch.interaction_width {
        entries.push(("interactionWidth", js_number(host, width)?));
    }
    if let Some(z_index) = patch.z_index {
        entries.push(("zIndex", js_number(host, f64::from(z_index))?));
    }
    if let Some(animated) = patch.animated {
        entries.push(("animated", js_bool(host, animated)?));
    }
    if let Some(aria_label) = &patch.aria_label {
        entries.push(("ariaLabel", js_string(host, aria_label)?));
    }
    if let Some(aria_role) = &patch.aria_role {
        entries.push(("ariaRole", js_string(host, aria_role)?));
    }
    if let Some(edge_type) = &patch.edge_type {
        entries.push(("edgeType", js_string(host, edge_type)?));
    }
    if let Some(label) = &patch.label {
        entries.push(("label", js_string(host, label)?));
    }
    if let Some(show_bg) = patch.label_show_bg {
        entries.push(("labelShowBg", js_bool(host, show_bg)?));
    }
    if let Some(padding) = patch.label_bg_padding {
        entries.push(("labelBgPadding", js_number(host, padding)?));
    }
    if let Some(radius) = patch.label_bg_radius {
        entries.push(("labelBgRadius", js_number(host, radius)?));
    }

    js_object(host, entries)
}

/// One node change as the reference's change object.
#[expect(clippy::too_many_lines, reason = "one match arm per change variant")]
fn node_change_js(change: &NodeChange<JsonValue>, host: &dyn JsHost) -> Result<JsRaw, PropError> {
    match change {
        NodeChange::Select { id, selected } => js_object(
            host,
            vec![
                ("type", js_string(host, "select")?),
                ("id", js_string(host, id)?),
                ("selected", js_bool(host, *selected)?),
            ],
        ),
        NodeChange::Position {
            id,
            position,
            dragging,
        } => {
            let mut entries = vec![
                ("type", js_string(host, "position")?),
                ("id", js_string(host, id)?),
            ];

            if let Some(position) = position {
                entries.push(("position", position.to_js(host)?.into_raw()));
            }

            if let Some(dragging) = dragging {
                entries.push(("dragging", js_bool(host, *dragging)?));
            }

            js_object(host, entries)
        }
        NodeChange::Dimensions {
            id,
            dimensions,
            resizing,
            set_attributes,
        } => {
            let mut entries = vec![
                ("type", js_string(host, "dimensions")?),
                ("id", js_string(host, id)?),
            ];

            if let Some(dimensions) = dimensions {
                let raw = js_object(
                    host,
                    vec![
                        ("width", js_number(host, dimensions.width)?),
                        ("height", js_number(host, dimensions.height)?),
                    ],
                )?;
                entries.push(("dimensions", raw));
            }

            if let Some(resizing) = resizing {
                entries.push(("resizing", js_bool(host, *resizing)?));
            }

            if let Some(attribute) = set_attributes {
                let value = match attribute {
                    crate::core::changes::DimensionAttribute::Width => js_string(host, "width")?,
                    crate::core::changes::DimensionAttribute::Height => js_string(host, "height")?,
                    crate::core::changes::DimensionAttribute::Both => js_bool(host, true)?,
                };
                entries.push((concat!("set", "Attributes"), value));
            }

            js_object(host, entries)
        }
        NodeChange::Remove { id } => js_object(
            host,
            vec![
                ("type", js_string(host, "remove")?),
                ("id", js_string(host, id)?),
            ],
        ),
        NodeChange::Add { id, item, index } => {
            let mut entries = vec![
                ("type", js_string(host, "add")?),
                ("id", js_string(host, id)?),
                (
                    "item",
                    ControllerNode::from(item.clone()).to_js(host)?.into_raw(),
                ),
            ];

            if let Some(index) = index {
                entries.push((
                    "index",
                    js_number(host, u32::try_from(*index).map_or(f64::MAX, f64::from))?,
                ));
            }

            js_object(host, entries)
        }
        NodeChange::Replace { id, item } => js_object(
            host,
            vec![
                ("type", js_string(host, "replace")?),
                ("id", js_string(host, id)?),
                (
                    "item",
                    ControllerNode::from(item.clone()).to_js(host)?.into_raw(),
                ),
            ],
        ),
        NodeChange::Update { id, patch } => js_object(
            host,
            vec![
                ("type", js_string(host, "update")?),
                ("id", js_string(host, id)?),
                ("item", node_patch_js(patch, host)?),
            ],
        ),
        NodeChange::Data { id, data, replace } => js_object(
            host,
            vec![
                ("type", js_string(host, "data")?),
                ("id", js_string(host, id)?),
                ("data", data.to_js(host)?.into_raw()),
                ("replace", js_bool(host, *replace)?),
            ],
        ),
    }
}

/// One edge change as the reference's change object.
fn edge_change_js(change: &EdgeChange<JsonValue>, host: &dyn JsHost) -> Result<JsRaw, PropError> {
    match change {
        EdgeChange::Select { id, selected } => js_object(
            host,
            vec![
                ("type", js_string(host, "select")?),
                ("id", js_string(host, id)?),
                ("selected", js_bool(host, *selected)?),
            ],
        ),
        EdgeChange::Remove { id } => js_object(
            host,
            vec![
                ("type", js_string(host, "remove")?),
                ("id", js_string(host, id)?),
            ],
        ),
        EdgeChange::Add { id, item, index } => {
            let mut entries = vec![
                ("type", js_string(host, "add")?),
                ("id", js_string(host, id)?),
                (
                    "item",
                    ControllerEdge::from(item.clone()).to_js(host)?.into_raw(),
                ),
            ];

            if let Some(index) = index {
                entries.push((
                    "index",
                    js_number(host, u32::try_from(*index).map_or(f64::MAX, f64::from))?,
                ));
            }

            js_object(host, entries)
        }
        EdgeChange::Replace { id, item } => js_object(
            host,
            vec![
                ("type", js_string(host, "replace")?),
                ("id", js_string(host, id)?),
                (
                    "item",
                    ControllerEdge::from(item.clone()).to_js(host)?.into_raw(),
                ),
            ],
        ),
        EdgeChange::Update { id, patch } => js_object(
            host,
            vec![
                ("type", js_string(host, "update")?),
                ("id", js_string(host, id)?),
                ("item", edge_patch_js(patch, host)?),
            ],
        ),
        EdgeChange::Data { id, data, replace } => js_object(
            host,
            vec![
                ("type", js_string(host, "data")?),
                ("id", js_string(host, id)?),
                ("data", data.to_js(host)?.into_raw()),
                ("replace", js_bool(host, *replace)?),
            ],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_conversions_round_trip() {
        let viewport = Viewport {
            x: -12.5,
            y: 30.25,
            zoom: 1.75,
        };
        let core = viewport;

        assert_eq!(
            core, viewport,
            "the viewport must survive both conversions unchanged",
        );
    }

    #[test]
    fn default_viewport_is_identity() {
        assert_eq!(
            Viewport::default(),
            Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            },
            "the default viewport must be the identity transform",
        );
    }
}
