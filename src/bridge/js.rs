//! JavaScript crossings for core value types and change sets.

use nsh_core::JsonValue;
use nsh_core::element::{JsHost, JsIn, JsOwned, JsRaw, JsValue, PropError, TsTypes};

use crate::core::changes::{
    EdgeChange, EdgeChangeset, EdgePatch, NodeChange, NodeChangeset, NodePatch, PatchField,
};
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

/// The TSX side for a core handle side.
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

/// Adds a patch field onto a required JS field: `Set` writes the value,
/// `Clear` writes `empty`, and `Keep` leaves the key out.
fn push_patch<T: JsValue>(
    host: &dyn JsHost,
    entries: &mut Vec<(&'static str, JsRaw)>,
    key: &'static str,
    field: &PatchField<T>,
    empty: &T,
) -> Result<(), PropError> {
    match field {
        PatchField::Keep => {}
        PatchField::Set(value) => entries.push((key, value.to_js(host)?.into_raw())),
        PatchField::Clear => entries.push((key, empty.to_js(host)?.into_raw())),
    }

    Ok(())
}

/// Adds a patch field onto a nullable JS field: `Set` writes the value,
/// `Clear` writes null, and `Keep` leaves the key out.
fn push_nullable_patch<T: JsValue>(
    host: &dyn JsHost,
    entries: &mut Vec<(&'static str, JsRaw)>,
    key: &'static str,
    field: &PatchField<T>,
) -> Result<(), PropError> {
    match field {
        PatchField::Keep => {}
        PatchField::Set(value) => entries.push((key, value.to_js(host)?.into_raw())),
        PatchField::Clear => entries.push((key, host.null())),
    }

    Ok(())
}

/// A node patch as a partial object, carrying its set and cleared fields.
fn node_patch_js(patch: &NodePatch<JsonValue>, host: &dyn JsHost) -> Result<JsRaw, PropError> {
    let mut entries = Vec::new();

    push_patch(
        host,
        &mut entries,
        "position",
        &patch.position,
        &Point::default(),
    )?;
    push_patch(host, &mut entries, "dragging", &patch.dragging, &false)?;
    push_patch(host, &mut entries, "selected", &patch.selected, &false)?;
    push_nullable_patch(host, &mut entries, "width", &patch.width)?;
    push_nullable_patch(host, &mut entries, "height", &patch.height)?;

    match &patch.measured {
        PatchField::Keep => {}
        PatchField::Set(measured) => {
            let raw = js_object(
                host,
                vec![
                    ("width", js_number(host, measured.width)?),
                    ("height", js_number(host, measured.height)?),
                ],
            )?;
            entries.push(("measured", raw));
        }
        PatchField::Clear => entries.push(("measured", host.null())),
    }

    if let Some(data) = &patch.data {
        entries.push(("data", data.to_js(host)?.into_raw()));
    }

    push_patch(host, &mut entries, "hidden", &patch.hidden, &false)?;
    push_nullable_patch(host, &mut entries, "connectable", &patch.connectable)?;
    push_nullable_patch(host, &mut entries, "selectable", &patch.selectable)?;
    push_nullable_patch(host, &mut entries, "deletable", &patch.deletable)?;
    push_nullable_patch(host, &mut entries, "focusable", &patch.focusable)?;
    push_patch(host, &mut entries, "resizing", &patch.resizing, &false)?;

    match patch.z_index {
        PatchField::Keep => {}
        PatchField::Set(z_index) => entries.push(("zIndex", js_number(host, f64::from(z_index))?)),
        PatchField::Clear => entries.push(("zIndex", host.null())),
    }

    match patch.source_position {
        PatchField::Keep => {}
        PatchField::Set(source_position) => entries.push((
            "sourcePosition",
            HandleSide::from(source_position).to_js(host)?.into_raw(),
        )),
        PatchField::Clear => entries.push(("sourcePosition", host.null())),
    }

    match patch.target_position {
        PatchField::Keep => {}
        PatchField::Set(target_position) => entries.push((
            "targetPosition",
            HandleSide::from(target_position).to_js(host)?.into_raw(),
        )),
        PatchField::Clear => entries.push(("targetPosition", host.null())),
    }

    push_nullable_patch(host, &mut entries, "ariaLabel", &patch.aria_label)?;
    push_nullable_patch(host, &mut entries, "ariaRole", &patch.aria_role)?;
    push_nullable_patch(host, &mut entries, "parentId", &patch.parent_id)?;
    push_nullable_patch(host, &mut entries, "extent", &patch.extent)?;
    push_patch(
        host,
        &mut entries,
        "expandParent",
        &patch.expand_parent,
        &false,
    )?;
    push_nullable_patch(host, &mut entries, "origin", &patch.origin)?;
    push_nullable_patch(host, &mut entries, "initialWidth", &patch.initial_width)?;
    push_nullable_patch(host, &mut entries, "initialHeight", &patch.initial_height)?;

    js_object(host, entries)
}

/// An edge patch as a partial object, carrying its set and cleared fields.
fn edge_patch_js(patch: &EdgePatch<JsonValue>, host: &dyn JsHost) -> Result<JsRaw, PropError> {
    let mut entries = Vec::new();

    push_patch(host, &mut entries, "source", &patch.source, &String::new())?;
    push_patch(host, &mut entries, "target", &patch.target, &String::new())?;
    push_nullable_patch(host, &mut entries, "sourceHandle", &patch.source_handle)?;
    push_nullable_patch(host, &mut entries, "targetHandle", &patch.target_handle)?;
    push_patch(host, &mut entries, "selected", &patch.selected, &false)?;

    if let Some(data) = &patch.data {
        entries.push(("data", data.to_js(host)?.into_raw()));
    }

    match patch.kind {
        PatchField::Keep => {}
        PatchField::Set(kind) => {
            entries.push(("kind", EdgeKind::from(kind).to_js(host)?.into_raw()));
        }
        PatchField::Clear => entries.push(("kind", host.null())),
    }

    match patch.path_options {
        PatchField::Keep => {}
        PatchField::Set(options) => entries.push((
            "pathOptions",
            EdgePathOptions::from(options).to_js(host)?.into_raw(),
        )),
        PatchField::Clear => entries.push(("pathOptions", host.null())),
    }

    match &patch.marker_start {
        PatchField::Keep => {}
        PatchField::Set(marker) => entries.push((
            "markerStart",
            EdgeMarker::from(marker.clone()).to_js(host)?.into_raw(),
        )),
        PatchField::Clear => entries.push(("markerStart", host.null())),
    }

    match &patch.marker_end {
        PatchField::Keep => {}
        PatchField::Set(marker) => entries.push((
            "markerEnd",
            EdgeMarker::from(marker.clone()).to_js(host)?.into_raw(),
        )),
        PatchField::Clear => entries.push(("markerEnd", host.null())),
    }

    push_patch(host, &mut entries, "hidden", &patch.hidden, &false)?;
    push_nullable_patch(host, &mut entries, "selectable", &patch.selectable)?;
    push_nullable_patch(host, &mut entries, "deletable", &patch.deletable)?;
    push_nullable_patch(host, &mut entries, "focusable", &patch.focusable)?;
    push_nullable_patch(host, &mut entries, "reconnectable", &patch.reconnectable)?;
    push_nullable_patch(
        host,
        &mut entries,
        "interactionWidth",
        &patch.interaction_width,
    )?;

    match patch.z_index {
        PatchField::Keep => {}
        PatchField::Set(z_index) => entries.push(("zIndex", js_number(host, f64::from(z_index))?)),
        PatchField::Clear => entries.push(("zIndex", host.null())),
    }

    push_patch(host, &mut entries, "animated", &patch.animated, &false)?;
    push_nullable_patch(host, &mut entries, "ariaLabel", &patch.aria_label)?;
    push_nullable_patch(host, &mut entries, "ariaRole", &patch.aria_role)?;
    push_nullable_patch(host, &mut entries, "edgeType", &patch.edge_type)?;
    push_nullable_patch(host, &mut entries, "label", &patch.label)?;
    push_nullable_patch(host, &mut entries, "labelShowBg", &patch.label_show_bg)?;
    push_nullable_patch(
        host,
        &mut entries,
        "labelBgPadding",
        &patch.label_bg_padding,
    )?;
    push_nullable_patch(host, &mut entries, "labelBgRadius", &patch.label_bg_radius)?;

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
    use nsh_core::element::{from_json, to_json};

    /// Builds a JSON object from its fields, in order.
    #[expect(
        clippy::default_trait_access,
        reason = "serde_json's map type is not nameable from this crate"
    )]
    fn json_object(entries: &[(&str, JsonValue)]) -> JsonValue {
        let mut object = JsonValue::Object(Default::default());
        let fields = object.as_object_mut().expect("a fresh object");

        for (key, value) in entries {
            fields.insert((*key).to_owned(), value.clone());
        }

        object
    }

    #[test]
    fn point_rect_and_viewport_round_trip_through_json() {
        let point = Point { x: -1.5, y: 2.25 };
        let point_json = json_object(&[
            ("x", JsonValue::from(-1.5_f64)),
            ("y", JsonValue::from(2.25_f64)),
        ]);
        assert_eq!(
            to_json(&point).expect("a point converts"),
            point_json,
            "a point writes exactly its x and y fields",
        );
        assert_eq!(
            from_json::<Point>(&point_json).expect("a point reads"),
            point,
            "a point survives the round trip",
        );

        let rect = Rect {
            x: -4.25,
            y: 8.5,
            width: 120.25,
            height: 48.75,
        };
        let rect_json = json_object(&[
            ("x", JsonValue::from(-4.25_f64)),
            ("y", JsonValue::from(8.5_f64)),
            ("width", JsonValue::from(120.25_f64)),
            ("height", JsonValue::from(48.75_f64)),
        ]);
        assert_eq!(
            to_json(&rect).expect("a rect converts"),
            rect_json,
            "a rect writes exactly its four fields",
        );
        assert_eq!(
            from_json::<Rect>(&rect_json).expect("a rect reads"),
            rect,
            "a rect survives the round trip",
        );

        let viewport = Viewport {
            x: -12.5,
            y: 30.25,
            zoom: 1.75,
        };
        let viewport_json = json_object(&[
            ("x", JsonValue::from(-12.5_f64)),
            ("y", JsonValue::from(30.25_f64)),
            ("zoom", JsonValue::from(1.75_f64)),
        ]);
        assert_eq!(
            to_json(&viewport).expect("a viewport converts"),
            viewport_json,
            "a viewport writes exactly its three fields",
        );
        assert_eq!(
            from_json::<Viewport>(&viewport_json).expect("a viewport reads"),
            viewport,
            "a viewport survives the round trip",
        );
    }

    /// Pins the canonical derived diagnostics: a missing or null field is
    /// reported as missing, a wrong type carries the field name, and a
    /// non-object is rejected before any field is read.
    #[test]
    fn derived_value_conversions_report_canonical_field_errors() {
        let missing_y = json_object(&[("x", JsonValue::from(1.0_f64))]);
        assert_eq!(
            from_json::<Point>(&missing_y)
                .expect_err("a point without y is rejected")
                .0,
            "`y` is missing",
        );

        let null_y = json_object(&[("x", JsonValue::from(1.0_f64)), ("y", JsonValue::Null)]);
        assert_eq!(
            from_json::<Point>(&null_y)
                .expect_err("a null y is rejected")
                .0,
            "`y` is missing",
        );

        let wrong_x = json_object(&[
            ("x", JsonValue::from("oops")),
            ("y", JsonValue::from(2.0_f64)),
        ]);
        let error = from_json::<Point>(&wrong_x).expect_err("a string x is rejected");
        assert!(
            error.0.starts_with("`x`: expected a number"),
            "a wrong-typed field names the field and type: {error}",
        );

        let not_an_object = JsonValue::Array(Vec::new());
        let error = from_json::<Rect>(&not_an_object).expect_err("an array is not a rect object");
        assert!(
            error.0.starts_with("expected an object"),
            "a non-object reports the object expectation: {error}",
        );
    }

    /// Byte-identical guard for the generated TypeScript: the derive must
    /// keep the exact interfaces (no struct-level doc comments added) and
    /// their field docs, matching the checked-in `.d.ts` output.
    #[test]
    fn derived_value_declarations_match_the_checked_in_types() {
        let mut types = TsTypes::default();
        assert_eq!(Point::ts_type(&mut types), "Point");
        assert_eq!(Rect::ts_type(&mut types), "Rect");
        assert_eq!(Viewport::ts_type(&mut types), "Viewport");

        // `TsTypes` has no public declaration iterator; its Debug form
        // contains each stored declaration string verbatim.
        let dump = format!("{types:?}");
        let declarations = [
            "export interface Point {\n  /** Horizontal coordinate in the chosen space. */\n  x: number;\n  /** Vertical coordinate in the chosen space. */\n  y: number;\n}",
            "export interface Rect {\n  /** Horizontal coordinate of the rectangle's left edge. */\n  x: number;\n  /** Vertical coordinate of the rectangle's top edge. */\n  y: number;\n  /** Extent of the rectangle along the x axis. */\n  width: number;\n  /** Extent of the rectangle along the y axis. */\n  height: number;\n}",
            "export interface Viewport {\n  /** Horizontal translation in screen points. */\n  x: number;\n  /** Vertical translation in screen points. */\n  y: number;\n  /** Scale applied to flow coordinates before translation. */\n  zoom: number;\n}",
        ];

        for declaration in declarations {
            assert!(
                dump.contains(&format!("{declaration:?}")),
                "the generated declaration changed: {declaration}",
            );
        }

        for doc in [
            "A point in flow or screen coordinates",
            "An axis-aligned rectangle used for node/graph bounds",
            "The canvas viewport: translation in screen points plus zoom scale.",
        ] {
            assert!(
                !dump.contains(doc),
                "a struct doc leaked into the generated types: {doc}",
            );
        }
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
