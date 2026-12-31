//! Value-level goldens for the Rust -> TSX bridge payloads.
//!
//! Each fixture under `tests/goldens/bridge/` is the value-level payload
//! shape produced by the bridge's `JsValue` implementations, checked with
//! `to_json` and read back with `from_json`: keys, values and `null`s match
//! what TSX receives. Property order and JS-only values (undefined,
//! non-finite numbers) are outside this harness.
//!
//! A fixture changes only with an intentional payload change, in the same
//! commit as the change. Regenerate them after such a change with
//! `NSH_FLOW_BLESS=1 cargo test --test bridge_goldens` and review the diff.

use std::fmt::Debug;
use std::fs;
use std::path::{Path, PathBuf};

use nsh_core::JsonValue;
use nsh_core::element::{JsValue, from_json, to_json};
use nsh_flow::{
    ControllerEdge, ControllerNode, EdgeKind, EdgeMarker, EdgePathOptions, EdgeRender, HandleSide,
    MarkerType, NodeExtent, NodeRender, Point, Rect, Viewport,
};
use serde_json::json;

/// The directory holding the committed fixtures.
fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/goldens/bridge")
}

/// Asserts `value` against its golden fixture, outbound and inbound.
///
/// The outbound check compares `to_json(value)` with the fixture; the inbound
/// check reads `actual` back with `from_json::<T>` and compares it with
/// `value`, so bless mode cannot skip it. A mismatch prints both pretty JSON
/// documents, so an intentional payload change shows up as a reviewable
/// fixture diff.
fn assert_golden<T>(fixture: &str, value: &T)
where
    T: JsValue + PartialEq + Debug,
{
    let path = golden_dir().join(fixture);

    let actual = to_json(value)
        .unwrap_or_else(|error| panic!("{fixture}: the payload must convert to JSON: {error}"));

    let round_trip: T = from_json(&actual)
        .unwrap_or_else(|error| panic!("{fixture}: the payload must read back: {error}"));
    assert_eq!(
        &round_trip, value,
        "{fixture}: the payload must read back to the value it was written from",
    );

    if std::env::var("NSH_FLOW_BLESS").is_ok_and(|value| value == "1") {
        let text = format!(
            "{}\n",
            serde_json::to_string_pretty(&actual).expect("a JSON value prints")
        );
        fs::write(&path, text)
            .unwrap_or_else(|error| panic!("{}: writing the fixture: {error}", path.display()));

        return;
    }

    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: reading the fixture: {error}", path.display()));
    let golden: JsonValue = serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("{}: parsing the fixture: {error}", path.display()));

    assert_eq!(
        actual,
        golden,
        "{fixture}: the Rust -> TSX payload changed; update the fixture only for an intentional change in the same commit\n--- actual\n{}\n--- golden\n{}",
        serde_json::to_string_pretty(&actual).expect("a JSON value prints"),
        serde_json::to_string_pretty(&golden).expect("a JSON value prints"),
    );
}

/// The node render payloads: a parent group, a fully populated child, and a
/// bare node whose fields all keep their defaults.
fn node_renders() -> Vec<NodeRender> {
    vec![
        NodeRender {
            id: "group".to_owned(),
            x: -40.0,
            y: 12.5,
            width: Some(320.0),
            height: Some(240.0),
            label: "Group".to_owned(),
            selected: false,
            draggable: Some(false),
            kind: Some("group".to_owned()),
            data: json!({ "role": "container" }),
            hidden: false,
            connectable: Some(false),
            selectable: Some(true),
            deletable: Some(false),
            focusable: Some(true),
            dragging: false,
            resizing: false,
            z_index: Some(0),
            source_position: Some(HandleSide::Left),
            target_position: Some(HandleSide::Top),
            aria_label: Some("Group node".to_owned()),
            aria_role: Some("group".to_owned()),
            parent_id: None,
            extent: Some(NodeExtent::Rect(
                Rect {
                    x: -100.0,
                    y: -100.0,
                    width: 800.0,
                    height: 600.0,
                }
                .into(),
            )),
            expand_parent: false,
            origin: Some(Point { x: 0.0, y: 0.0 }),
            initial_width: Some(300.0),
            initial_height: Some(200.0),
        },
        NodeRender {
            id: "child".to_owned(),
            x: 24.0,
            y: -8.5,
            width: Some(180.0),
            height: Some(72.5),
            label: "Child".to_owned(),
            selected: true,
            draggable: Some(true),
            kind: Some("input".to_owned()),
            data: json!({
                "caption": "Child data",
                "count": 2,
                "nested": { "flag": true },
            }),
            hidden: true,
            connectable: Some(true),
            selectable: Some(false),
            deletable: Some(true),
            focusable: Some(false),
            dragging: true,
            resizing: true,
            z_index: Some(7),
            source_position: Some(HandleSide::Right),
            target_position: Some(HandleSide::Bottom),
            aria_label: Some("Child node".to_owned()),
            aria_role: Some("region".to_owned()),
            parent_id: Some("group".to_owned()),
            extent: Some(NodeExtent::Parent),
            expand_parent: true,
            origin: Some(Point { x: 0.5, y: 0.5 }),
            initial_width: Some(160.0),
            initial_height: Some(60.0),
        },
        NodeRender {
            ..NodeRender::new("bare", 0.0, 0.0, "")
        },
    ]
}

/// The edge render payloads: a fully populated edge, a hidden edge carrying
/// the other marker shape, a bare edge, and an edge with `kind: null`.
fn edge_renders() -> Vec<EdgeRender> {
    vec![
        EdgeRender {
            id: "styled".to_owned(),
            source: "group".to_owned(),
            source_handle: Some("out".to_owned()),
            target: "child".to_owned(),
            target_handle: Some("in".to_owned()),
            selected: true,
            kind: Some(EdgeKind::SmoothStep),
            path_options: Some(EdgePathOptions {
                curvature: Some(0.3),
                border_radius: Some(8.0),
                offset: Some(24.0),
                step_position: Some(0.4),
                center: Some(Point { x: 120.0, y: 80.0 }),
            }),
            marker_start: Some(EdgeMarker {
                kind: MarkerType::ArrowClosed,
                color: Some("currentColor".to_owned()),
                width: Some(16.0),
                height: Some(16.0),
                stroke_width: Some(1.5),
            }),
            marker_end: Some(EdgeMarker {
                kind: MarkerType::Arrow,
                color: None,
                width: None,
                height: None,
                stroke_width: None,
            }),
            data: json!({ "weight": 2, "tags": ["a", "b"] }),
            label: Some("styled edge".to_owned()),
            label_show_bg: Some(true),
            label_bg_padding: Some(4.0),
            label_bg_radius: Some(3.0),
            hidden: false,
            selectable: Some(true),
            deletable: Some(false),
            focusable: Some(true),
            reconnectable: Some(false),
            interaction_width: Some(24.0),
            z_index: Some(3),
            animated: true,
            aria_label: Some("Styled edge".to_owned()),
            aria_role: Some("region".to_owned()),
            edge_type: Some("custom".to_owned()),
        },
        EdgeRender {
            id: "stepped".to_owned(),
            source: "child".to_owned(),
            source_handle: None,
            target: "bare".to_owned(),
            target_handle: None,
            selected: false,
            kind: Some(EdgeKind::Step),
            path_options: Some(EdgePathOptions {
                curvature: None,
                border_radius: None,
                offset: Some(12.0),
                step_position: None,
                center: None,
            }),
            marker_start: None,
            marker_end: Some(EdgeMarker {
                kind: MarkerType::ArrowClosed,
                color: Some("currentColor".to_owned()),
                width: Some(20.0),
                height: Some(20.0),
                stroke_width: Some(1.0),
            }),
            data: JsonValue::Null,
            label: None,
            label_show_bg: None,
            label_bg_padding: None,
            label_bg_radius: None,
            hidden: true,
            selectable: None,
            deletable: None,
            focusable: None,
            reconnectable: None,
            interaction_width: None,
            z_index: None,
            animated: false,
            aria_label: None,
            aria_role: None,
            edge_type: None,
        },
        EdgeRender {
            id: "bare".to_owned(),
            kind: Some(EdgeKind::Straight),
            ..EdgeRender::default()
        },
        EdgeRender {
            id: "kindless".to_owned(),
            kind: None,
            ..EdgeRender::default()
        },
    ]
}

/// The controller node payloads: a fully populated node, a node carrying a
/// rect extent, and a bare node with `extent: null` and every optional field
/// absent.
fn controller_nodes() -> Vec<ControllerNode> {
    vec![
        ControllerNode {
            id: "alpha".to_owned(),
            x: 12.5,
            y: -8.0,
            width: Some(180.0),
            height: Some(72.5),
            selected: true,
            label: Some("Alpha".to_owned()),
            draggable: Some(true),
            kind: Some("input".to_owned()),
            data: json!({ "caption": "Alpha data", "count": 2 }),
            hidden: false,
            connectable: Some(true),
            selectable: Some(false),
            deletable: Some(true),
            focusable: Some(true),
            dragging: false,
            resizing: false,
            z_index: Some(5),
            source_position: Some(HandleSide::Right),
            target_position: Some(HandleSide::Bottom),
            aria_label: Some("Alpha node".to_owned()),
            aria_role: Some("region".to_owned()),
            parent_id: Some("group".to_owned()),
            extent: Some(NodeExtent::Parent),
            expand_parent: true,
            origin: Some(Point { x: 0.5, y: 0.5 }),
            initial_width: Some(160.0),
            initial_height: Some(60.0),
        },
        ControllerNode {
            id: "beta".to_owned(),
            x: 0.0,
            y: 0.0,
            width: None,
            height: None,
            selected: false,
            label: None,
            draggable: None,
            kind: None,
            data: JsonValue::Null,
            hidden: true,
            connectable: None,
            selectable: None,
            deletable: None,
            focusable: None,
            dragging: true,
            resizing: true,
            z_index: None,
            source_position: None,
            target_position: None,
            aria_label: None,
            aria_role: None,
            parent_id: None,
            extent: Some(NodeExtent::Rect(
                Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 400.0,
                    height: 300.0,
                }
                .into(),
            )),
            expand_parent: false,
            origin: None,
            initial_width: None,
            initial_height: None,
        },
        ControllerNode {
            id: "gamma".to_owned(),
            x: 0.0,
            y: 0.0,
            width: None,
            height: None,
            selected: false,
            label: None,
            draggable: None,
            kind: None,
            data: JsonValue::Null,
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
        },
    ]
}

/// The controller edge payloads: a fully populated edge, a mostly default
/// edge with a different route, and an edge with `kind: null`.
fn controller_edges() -> Vec<ControllerEdge> {
    vec![
        ControllerEdge {
            id: "e-bezier".to_owned(),
            source: "alpha".to_owned(),
            target: "beta".to_owned(),
            source_handle: Some("out".to_owned()),
            target_handle: Some("in".to_owned()),
            selected: true,
            kind: Some(EdgeKind::Bezier),
            path_options: Some(EdgePathOptions {
                curvature: Some(0.25),
                border_radius: None,
                offset: None,
                step_position: None,
                center: None,
            }),
            marker_start: Some(EdgeMarker {
                kind: MarkerType::Arrow,
                color: Some("currentColor".to_owned()),
                width: Some(20.0),
                height: Some(20.0),
                stroke_width: Some(1.0),
            }),
            marker_end: Some(EdgeMarker {
                kind: MarkerType::ArrowClosed,
                color: None,
                width: None,
                height: None,
                stroke_width: None,
            }),
            data: json!({ "kind": "primary" }),
            label: Some("bezier edge".to_owned()),
            label_show_bg: Some(false),
            label_bg_padding: Some(6.0),
            label_bg_radius: Some(2.0),
            hidden: false,
            selectable: Some(false),
            deletable: Some(true),
            focusable: Some(false),
            reconnectable: Some(true),
            interaction_width: Some(20.0),
            z_index: Some(-1),
            animated: false,
            aria_label: Some("Bezier edge".to_owned()),
            aria_role: Some("button".to_owned()),
            edge_type: Some("default".to_owned()),
        },
        ControllerEdge {
            id: "e-simple".to_owned(),
            source: "beta".to_owned(),
            target: "alpha".to_owned(),
            kind: Some(EdgeKind::SimpleBezier),
            ..ControllerEdge::default()
        },
        ControllerEdge {
            id: "e-kindless".to_owned(),
            kind: None,
            ..ControllerEdge::default()
        },
    ]
}

#[test]
fn node_render_payload_matches_the_golden() {
    assert_golden("node_render.json", &node_renders());
}

#[test]
fn edge_render_payload_matches_the_golden() {
    assert_golden("edge_render.json", &edge_renders());
}

#[test]
fn viewport_payload_matches_the_golden() {
    assert_golden(
        "viewport.json",
        &Viewport {
            x: -12.5,
            y: 30.25,
            zoom: 1.75,
        },
    );
}

#[test]
fn controller_node_payload_matches_the_golden() {
    assert_golden("controller_node.json", &controller_nodes());
}

#[test]
fn controller_edge_payload_matches_the_golden() {
    assert_golden("controller_edge.json", &controller_edges());
}
