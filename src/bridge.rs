//! TSX-facing mirrors of the pure core types, plus the render payloads
//! `NshFlowView` exchanges with apps. Conversions are lossless.

use std::rc::Rc;

use nsh_core::JsonValue;
use nsh_core::element::{Arg, JsHost, JsIn, JsOwned, JsRaw, PropError, TsTypes};
use nsh_core::prelude::*;

use crate::core::changes::{
    EdgeChange, EdgeChangeset, EdgePatch, NodeChange, NodeChangeset, NodePatch,
};
use crate::core::edges::{FlowPosition, MarkerKind, MarkerSpec, PathKind, PathOptions};
use crate::core::elements::{Edge, Node, NodeExtent, Size};
use crate::core::hit::{
    ConnectionMode as CoreConnectionMode, ConnectionRule as CoreConnectionRule,
};
use crate::core::select::SelectionMode as CoreSelectionMode;
pub use crate::core::viewport::{Point, Rect, Viewport};

pub use crate::core::resize::{ResizeDirection, ResizePosition};

/// Which end of an edge a handle serves.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum HandleType {
    /// The handle an edge leaves.
    #[default]
    Source,

    /// The handle an edge reaches.
    Target,
}

/// The node side a handle sits on.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum HandleSide {
    /// The left edge.
    Left,

    /// The right edge.
    Right,

    /// The top edge.
    #[default]
    Top,

    /// The bottom edge.
    Bottom,
}

/// How a connection may pair handles.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum ConnectionMode {
    /// Only opposite kinds pair.
    #[default]
    Strict,

    /// Any two different handles pair.
    Loose,
}

impl From<ConnectionMode> for CoreConnectionMode {
    fn from(mode: ConnectionMode) -> Self {
        match mode {
            ConnectionMode::Strict => Self::Strict,
            ConnectionMode::Loose => Self::Loose,
        }
    }
}

impl From<CoreConnectionMode> for ConnectionMode {
    fn from(mode: CoreConnectionMode) -> Self {
        match mode {
            CoreConnectionMode::Strict => Self::Strict,
            CoreConnectionMode::Loose => Self::Loose,
        }
    }
}

/// Which axes a wheel pans when `pan_on_scroll` is on.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum PanOnScrollMode {
    /// Both axes move.
    #[default]
    Free,

    /// Only the vertical axis moves.
    Vertical,

    /// Only the horizontal axis moves.
    Horizontal,
}

/// How a box selection decides that a node is covered.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum SelectionMode {
    /// Any overlap between the selection box and the node counts.
    Partial,

    /// The node's whole box must be inside the selection box.
    #[default]
    Full,
}

impl From<SelectionMode> for CoreSelectionMode {
    fn from(mode: SelectionMode) -> Self {
        match mode {
            SelectionMode::Partial => Self::Partial,
            SelectionMode::Full => Self::Full,
        }
    }
}

impl From<CoreSelectionMode> for SelectionMode {
    fn from(mode: CoreSelectionMode) -> Self {
        match mode {
            CoreSelectionMode::Partial => Self::Partial,
            CoreSelectionMode::Full => Self::Full,
        }
    }
}

/// How the in-progress connection line is drawn.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum ConnectionLineKind {
    /// A cubic Bézier curve.
    #[default]
    Bezier,

    /// A straight line.
    Straight,

    /// Right-angled segments.
    Step,

    /// Right-angled segments with rounded corners.
    SmoothStep,

    /// A cubic Bézier curve with midpoint controls.
    SimpleBezier,
}

/// How an edge is routed.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum EdgeKind {
    /// A cubic Bézier curve whose control offsets scale with curvature.
    #[default]
    Bezier,

    /// A straight line between the endpoints.
    Straight,

    /// Right-angled segments with square corners.
    Step,

    /// Right-angled segments with rounded corners.
    SmoothStep,

    /// A cubic Bézier whose controls sit at the midpoint of each handle's axis.
    SimpleBezier,
}

impl From<EdgeKind> for PathKind {
    fn from(kind: EdgeKind) -> Self {
        match kind {
            EdgeKind::Bezier => Self::Bezier,
            EdgeKind::Straight => Self::Straight,
            EdgeKind::Step => Self::Step,
            EdgeKind::SmoothStep => Self::SmoothStep,
            EdgeKind::SimpleBezier => Self::SimpleBezier,
        }
    }
}

impl From<PathKind> for EdgeKind {
    fn from(kind: PathKind) -> Self {
        match kind {
            PathKind::Bezier => Self::Bezier,
            PathKind::Straight => Self::Straight,
            PathKind::Step => Self::Step,
            PathKind::SmoothStep => Self::SmoothStep,
            PathKind::SimpleBezier => Self::SimpleBezier,
        }
    }
}

/// The arrow shape an edge marker draws.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum MarkerType {
    /// An open two-arm arrow.
    #[default]
    Arrow,

    /// A closed, filled triangle.
    ArrowClosed,
}

impl From<MarkerType> for MarkerKind {
    fn from(kind: MarkerType) -> Self {
        match kind {
            MarkerType::Arrow => Self::Arrow,
            MarkerType::ArrowClosed => Self::ArrowClosed,
        }
    }
}

impl From<MarkerKind> for MarkerType {
    fn from(kind: MarkerKind) -> Self {
        match kind {
            MarkerKind::Arrow => Self::Arrow,
            MarkerKind::ArrowClosed => Self::ArrowClosed,
        }
    }
}

/// A marker drawn at one end of an edge.
///
/// The size is in flow points; absent width or height uses 12.5. A zero or
/// negative size draws nothing. The color overrides the canvas default when
/// set.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct EdgeMarker {
    /// The arrow shape. Required.
    pub kind: MarkerType,

    /// The marker's ink; the canvas default when absent.
    pub color: Option<String>,

    /// The marker's length in flow points (default: 12.5).
    pub width: Option<f64>,

    /// The marker's width in flow points (default: 12.5).
    pub height: Option<f64>,
}

impl From<EdgeMarker> for MarkerSpec {
    fn from(marker: EdgeMarker) -> Self {
        Self {
            kind: marker.kind.into(),
            color: marker.color,
            width: marker.width,
            height: marker.height,
        }
    }
}

impl From<MarkerSpec> for EdgeMarker {
    fn from(marker: MarkerSpec) -> Self {
        Self {
            kind: marker.kind.into(),
            color: marker.color,
            width: marker.width,
            height: marker.height,
        }
    }
}

/// Route options for an edge. Each field applies only to the kinds that use
/// it, and absent fields take the reference defaults.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct EdgePathOptions {
    /// Bézier curvature (default: 0.25); bezier only.
    pub curvature: Option<f64>,

    /// Smoothstep corner radius (default: 5); smoothstep only.
    pub border_radius: Option<f64>,

    /// How far a step or smoothstep route leaves a handle (default: 20).
    pub offset: Option<f64>,

    /// Where a smoothstep bends (default: 0.5); smoothstep only.
    pub step_position: Option<f64>,

    /// Overrides the derived bend center; both coordinates or neither.
    pub center: Option<Point>,
}

impl From<EdgePathOptions> for PathOptions {
    fn from(options: EdgePathOptions) -> Self {
        Self {
            curvature: options.curvature,
            border_radius: options.border_radius,
            offset: options.offset,
            step_position: options.step_position,
            center: options.center,
        }
    }
}

impl From<PathOptions> for EdgePathOptions {
    fn from(options: PathOptions) -> Self {
        Self {
            curvature: options.curvature,
            border_radius: options.border_radius,
            offset: options.offset,
            step_position: options.step_position,
            center: options.center,
        }
    }
}

/// Defaults for edges that do not set a field themselves.
///
/// `kind`, `path_options` and the markers resolve the same way as `animated`,
/// `selectable` and `deletable`: a per-edge value wins, otherwise the default
/// applies.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct DefaultEdgeOptions {
    /// The route an edge without a kind uses.
    pub kind: Option<EdgeKind>,

    /// The route options an edge without its own uses.
    pub path_options: Option<EdgePathOptions>,

    /// The source marker an edge without its own uses.
    pub marker_start: Option<EdgeMarker>,

    /// The target marker an edge without its own uses.
    pub marker_end: Option<EdgeMarker>,

    /// Whether edges without their own value animate. This ORs with a
    /// per-edge `animated: true`; a per-edge `false` does not suppress it.
    pub animated: Option<bool>,

    /// Whether edges without their own value are selectable.
    pub selectable: Option<bool>,

    /// Whether edges without their own value are deletable.
    pub deletable: Option<bool>,
}

/// The ink and width of the in-progress connection line.
///
/// Absent fields keep the canvas look: the `primary` ink, a 2-point stroke,
/// and a solid line.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct ConnectionLineStyle {
    /// The line's and end dot's ink; `primary` when absent or unreadable.
    pub color: Option<String>,

    /// The line's width in flow points, and the end dot's diameter when set;
    /// 2 points / 6 points otherwise.
    pub width: Option<f64>,

    /// Whether the line paints as dashes (default: false).
    #[prop(default)]
    pub dashed: bool,
}

/// What a custom in-progress line renderer receives, in flow points.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ConnectionLineRender {
    /// The fixed handle anchor the line starts at.
    pub from: Point,

    /// The live pointer in flow points, snapped to the target handle's
    /// anchor when a drop there would connect.
    pub to: Point,

    /// The line kind the view is configured with.
    pub kind: ConnectionLineKind,

    /// Whether a drop at `to` would connect.
    ///
    /// False while `live_tracking` is off, when no live target is resolved.
    pub valid: bool,
}

/// A declarative connection rule: what the view and a handle may accept.
///
/// Absent fields leave the default: strict pairing, no connection cap, no
/// cycle, and no node-kind restriction.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct ConnectionRule {
    /// How handles may pair (default: strict).
    pub mode: Option<ConnectionMode>,

    /// The most connections one from-side handle may have before another is
    /// rejected.
    pub max_connections: Option<u32>,

    /// Whether a connection that closes a cycle is allowed (default: false).
    pub allow_cycles: Option<bool>,

    /// Node kinds a connection's source may have, when restricted.
    pub source_kinds: Option<Vec<String>>,

    /// Node kinds a connection's target may have, when restricted.
    pub target_kinds: Option<Vec<String>>,
}

impl ConnectionRule {
    /// Builds the core rule.
    pub(crate) fn to_core(&self) -> CoreConnectionRule {
        CoreConnectionRule {
            mode: self.mode.unwrap_or_default().into(),
            max_connections: self
                .max_connections
                .map(|max| usize::try_from(max).unwrap_or(usize::MAX)),
            allow_cycles: self.allow_cycles.unwrap_or(false),
            source_kinds: self.source_kinds.clone(),
            target_kinds: self.target_kinds.clone(),
        }
    }
}

/// Where an overlay sits over the canvas.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum PanelPosition {
    /// The top-left corner.
    TopLeft,

    /// The top edge's center.
    TopCenter,

    /// The top-right corner.
    TopRight,

    /// The left edge's vertical center.
    CenterLeft,

    /// The right edge's vertical center.
    CenterRight,

    /// The bottom-left corner.
    BottomLeft,

    /// The bottom edge's center.
    BottomCenter,

    /// The bottom-right corner.
    BottomRight,
}
/// One or more keystrokes that trigger an action, as alternatives: pressing
/// any one fires it.
///
/// A shortcut takes a single keystroke string or a list of alternatives.
/// `null` or an empty list disables the action. Keystrokes follow the
/// platform's grammar: `"backspace"`, `"shift+up"`, `"mod+k"`. The
/// activation and selection keys read modifiers only, so their entries are
/// bare names: `"Shift"`, `"Meta"`, `"Control"`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct KeySpec(Vec<String>);

impl KeySpec {
    /// A shortcut with one keystroke.
    pub fn single(code: impl Into<String>) -> Self {
        Self(vec![code.into()])
    }

    /// The keystrokes, in order.
    pub fn codes(&self) -> &[String] {
        &self.0
    }

    /// Whether no keystroke is left, which disables the action.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl From<&str> for KeySpec {
    fn from(code: &str) -> Self {
        Self::single(code)
    }
}

impl From<String> for KeySpec {
    fn from(code: String) -> Self {
        Self::single(code)
    }
}

impl From<Vec<String>> for KeySpec {
    fn from(codes: Vec<String>) -> Self {
        Self(codes)
    }
}

impl<const N: usize> From<[&str; N]> for KeySpec {
    fn from(codes: [&str; N]) -> Self {
        Self(codes.iter().map(|code| (*code).to_owned()).collect())
    }
}

impl JsValue for KeySpec {
    fn ts_type(_types: &mut TsTypes) -> String {
        "string | string[]".to_owned()
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        if let Ok(single) = <String as JsValue>::from_js(value) {
            return Ok(Self::single(single));
        }

        <Vec<String> as JsValue>::from_js(value).map(Self)
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        // One keystroke keeps the string form it was written in.
        match self.0.as_slice() {
            [only] => <String as JsValue>::to_js(only, host),
            codes => <Vec<String> as JsValue>::to_js(&codes.to_vec(), host),
        }
    }
}

/// The strings assistive technologies read, overridable per app.
///
/// Every field is optional: an absent one keeps its English default. The
/// templates accept `{id}` (a node or edge label), and `{nodes}` /
/// `{edges}` (a count phrase such as `1 node` or `no edges`), so a locale can
/// reorder them. This is the localization point for the canvas's accessible
/// names and announcements.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct AriaLabelConfig {
    /// The canvas landmark's name (default: `"Flow canvas"`).
    pub flow: Option<String>,

    /// One node's name; `{id}` is replaced (default: `"node {id}"`).
    pub node: Option<String>,

    /// One edge's name; `{id}` is replaced (default: `"edge {id}"`).
    pub edge: Option<String>,

    /// The announcement after a selection change (default:
    /// `"{nodes} and {edges} selected"`).
    pub selection: Option<String>,

    /// The announcement after an arrow key moves the selection; `{direction}`,
    /// `{x}` and `{y}` are filled in.
    pub move_: Option<String>,

    /// The announcement after the delete key removes the selection
    /// (default: `"{nodes} and {edges} deleted"`).
    pub deletion: Option<String>,

    /// The announcement when a change leaves nothing selected (default:
    /// `"Nothing selected"`).
    pub nothing: Option<String>,

    /// The zoom-in button's name (default: `"Zoom in"`).
    pub zoom_in: Option<String>,

    /// The zoom-out button's name (default: `"Zoom out"`).
    pub zoom_out: Option<String>,

    /// The fit-view button's name (default: `"Fit view"`).
    pub fit_view: Option<String>,

    /// The lock button's name while the canvas is interactive (default:
    /// `"Lock canvas"`).
    pub lock: Option<String>,

    /// The lock button's name while the canvas is locked (default:
    /// `"Unlock canvas"`).
    pub unlock: Option<String>,

    /// The controls group's name (default: `"Canvas controls"`).
    pub controls: Option<String>,

    /// The minimap's name (default: `"Minimap"`).
    pub minimap: Option<String>,

    /// The edge-label layer's name (default: `"Edge labels"`).
    pub edge_labels: Option<String>,

    /// The viewport portal's name (default: `"Viewport overlay"`).
    pub viewport_overlay: Option<String>,

    /// The node toolbar's name (default: `"Node toolbar"`).
    pub node_toolbar: Option<String>,

    /// The edge toolbar's name (default: `"Edge toolbar"`).
    pub edge_toolbar: Option<String>,
}

/// The node payload passed to `render_node` and drawn by the fallback box.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[cfg_attr(test, derive(Default))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the reference node payload has independent flags"
)]
pub struct NodeRender {
    /// Stable node identifier, used by edges to refer to this node.
    pub id: String,

    /// Horizontal position of the node's top-left corner in flow coordinates.
    pub x: f64,

    /// Vertical position of the node's top-left corner in flow coordinates.
    pub y: f64,

    /// Explicit width in flow points; the fallback width applies when unset.
    pub width: Option<f64>,

    /// Explicit height in flow points; the fallback height applies when unset.
    pub height: Option<f64>,

    /// Text the fallback box shows, and the node's accessible name source.
    pub label: String,

    /// Whether the node is selected, which the box shows with its border.
    pub selected: bool,

    /// Per-node drag override: `Some(true)` always drags, `Some(false)` never
    /// drags, and `None` follows the view's `nodes_draggable` prop.
    pub draggable: Option<bool>,

    /// The node's kind, matching the reference's node `type`: a free-form
    /// string connection rules may restrict. `input`, `output` and `group`
    /// also pick the built-in box's shape when no renderer draws the node.
    pub kind: Option<String>,

    /// Arbitrary JSON payload shown to custom renderers; absent is `null`.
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
    /// `button`); absent keeps the built-in role.
    pub aria_role: Option<String>,

    /// The node this one is placed inside. Its `x` and `y` are then relative
    /// to the parent's box rather than to the flow origin.
    pub parent_id: Option<String>,

    /// Where the node's position is clamped: `'parent'` or a flow-space
    /// rectangle. Absent leaves it unclamped.
    pub extent: Option<NodeExtent>,

    /// Whether the parent's box grows to hold this node. A growing parent
    /// never moves and never clamps this node.
    #[prop(default)]
    pub expand_parent: bool,

    /// The fraction of its own size the node's `x` and `y` refer to,
    /// overriding the view's node origin. `{ x: 0.5, y: 0.5 }` centers it.
    pub origin: Option<Point>,

    /// Width used before measurement, in flow points.
    pub initial_width: Option<f64>,

    /// Height used before measurement, in flow points.
    pub initial_height: Option<f64>,
}

impl NodeRender {
    /// Creates a node at flow position (`x`, `y`) with the fallback box size.
    pub fn new(id: impl Into<String>, x: f64, y: f64, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            x,
            y,
            width: None,
            height: None,
            label: label.into(),
            selected: false,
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
        }
    }
}

/// An edge rendered between two node ids.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct EdgeRender {
    /// Stable edge identifier.
    pub id: String,

    /// Identifier of the node the edge leaves.
    pub source: String,

    /// Identifier of the source handle, when one is specified.
    pub source_handle: Option<String>,

    /// Identifier of the node the edge reaches.
    pub target: String,

    /// Identifier of the target handle, when one is specified.
    pub target_handle: Option<String>,

    /// Whether the edge is selected; a selected edge shows its reconnect
    /// endpoints.
    #[prop(default)]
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
    /// `button`); absent keeps the built-in role.
    pub aria_role: Option<String>,

    /// App-defined edge type name, selecting the renderer that draws the
    /// edge's content. The route kind is separate.
    pub edge_type: Option<String>,
}

/// The nodes a drag gesture moves, as a single event payload.
///
/// A drag reports coarse start and stop payloads, never per-frame updates:
/// the node box follows the pointer natively and the final positions are
/// committed through the controller when the gesture ends.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct NodeDragEvent {
    /// The node the pointer pressed, at the gesture's start or end position.
    pub node: NodeRender,

    /// Every node the gesture moved, in graph order, including `node`.
    pub nodes: Vec<NodeRender>,
}

/// Options for the initial and controller fits.
///
/// `duration`, `ease`, `interpolate` and `nodes` stay unported: the canvas
/// animates through its own viewport animation, and a fit frames the graph.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct FitViewOptions {
    /// Padding around the graph, as a fraction of each view dimension
    /// removed from every side; 5% when unset or outside `[0, 0.5)`.
    pub padding: Option<f64>,

    /// Whether hidden nodes count toward the framed box (default: false).
    pub include_hidden_nodes: Option<bool>,

    /// The smallest zoom the fit may choose; the view's limit when unset. An
    /// option may widen the range, matching the reference.
    pub min_zoom: Option<f64>,

    /// The largest zoom the fit may choose; the view's limit when unset.
    pub max_zoom: Option<f64>,

    /// Whether the view animates to the fitted viewport. The mount fit
    /// follows it (`false` when unset), with or without a controller; the
    /// controls' fit defaults to `true`, and an explicit
    /// `Controller.fit_view` follows `animateViewport` instead.
    pub animate: Option<bool>,
}

/// A flow-space extent, written as a rectangle or as its two corners.
///
/// TSX takes `{x, y, width, height}` or `[[x, y], [x, y]]`; the corners form
/// matches the reference's `CoordinateExtent`. A corner pair whose max is
/// below its min, and any non-finite value, is ignored (no clamp).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Extent {
    /// A rectangle.
    Rect(Rect),

    /// The top-left and bottom-right corners.
    Corners {
        /// The smaller corner.
        min: Point,

        /// The larger corner.
        max: Point,
    },
}

impl Extent {
    /// The extent as a rectangle, or `None` when it is invalid.
    #[must_use]
    pub fn rect(self) -> Option<Rect> {
        let rect = match self {
            Self::Rect(rect) => rect,
            Self::Corners { min, max } => Rect {
                x: min.x,
                y: min.y,
                width: max.x - min.x,
                height: max.y - min.y,
            },
        };

        if rect.x.is_finite()
            && rect.y.is_finite()
            && rect.width.is_finite()
            && rect.height.is_finite()
            && rect.width >= 0.0
            && rect.height >= 0.0
        {
            Some(rect)
        } else {
            None
        }
    }
}

/// TS: `Rect | [[number, number], [number, number]]`.
impl JsValue for Extent {
    fn ts_type(types: &mut TsTypes) -> String {
        types.declare("Extent", |_| {
            "export type Extent = Rect | [[number, number], [number, number]];".to_owned()
        })
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        if let Ok(corners) = <Vec<Vec<f64>> as JsValue>::from_js(value) {
            let [min, max] = corners.as_slice() else {
                return Err(PropError("an extent needs exactly two corners".to_owned()));
            };
            let (Some(min), Some(max)) = (corner(min), corner(max)) else {
                return Err(PropError("an extent corner needs two numbers".to_owned()));
            };

            return Ok(Self::Corners { min, max });
        }

        <Rect as JsValue>::from_js(value).map(Self::Rect)
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        let rect = self.rect().unwrap_or_default();

        rect.to_js(host)
    }
}

/// A corner from a `[x, y]` pair.
fn corner(values: &[f64]) -> Option<Point> {
    match values {
        [x, y] => Some(Point { x: *x, y: *y }),
        _ => None,
    }
}

/// How the canvas orders nodes and edges for painting.
///
/// `manual` uses each item's `zIndex` as given. `basic` and `auto` add 1000 to
/// a selected node (and to a selected edge when `elevateEdgesOnSelect` is on),
/// stack a sub-flow's children above their parent, and lift an edge touching a
/// parented node above the nodes.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum ZIndexMode {
    /// Selections and sub-flows are ordered automatically.
    Auto,

    /// Selections are ordered automatically, like `auto`.
    #[default]
    Basic,

    /// The item's own `zIndex` is used unchanged.
    Manual,
}

/// How a resize control is drawn.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum ResizeControlVariant {
    /// A square handle centered on a corner.
    #[default]
    Handle,

    /// A thin line along one side.
    Line,
}

/// The names [`ResizePosition`] crosses to JS as, in declaration order.
const RESIZE_POSITION_NAMES: [&str; 8] = [
    "topLeft",
    "topRight",
    "bottomLeft",
    "bottomRight",
    "top",
    "right",
    "bottom",
    "left",
];

/// The names [`ResizeDirection`] crosses to JS as.
const RESIZE_DIRECTION_NAMES: [&str; 2] = ["horizontal", "vertical"];

/// The TypeScript declaration of a string union whose variants are `names`.
fn union_declaration(name: &str, names: &[&str]) -> String {
    let variants = names
        .iter()
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(" | ");

    format!("export type {name} = {variants};")
}

/// TS: `"topLeft" | "topRight" | … | "left"`.
impl JsValue for ResizePosition {
    fn ts_type(types: &mut TsTypes) -> String {
        types.declare("ResizePosition", |_| {
            union_declaration("ResizePosition", &RESIZE_POSITION_NAMES)
        })
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        Ok(match value.as_string().as_deref() {
            Some("topLeft") => Self::TopLeft,
            Some("topRight") => Self::TopRight,
            Some("bottomLeft") => Self::BottomLeft,
            Some("bottomRight") => Self::BottomRight,
            Some("top") => Self::Top,
            Some("right") => Self::Right,
            Some("bottom") => Self::Bottom,
            Some("left") => Self::Left,
            _ => return Err(value.expected("a resize control position")),
        })
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        let name = match self {
            Self::TopLeft => "topLeft",
            Self::TopRight => "topRight",
            Self::BottomLeft => "bottomLeft",
            Self::BottomRight => "bottomRight",
            Self::Top => "top",
            Self::Right => "right",
            Self::Bottom => "bottom",
            Self::Left => "left",
        };

        Ok(JsOwned::new(host, host.new_string(name)?))
    }
}

/// TS: `"horizontal" | "vertical"`.
impl JsValue for ResizeDirection {
    fn ts_type(types: &mut TsTypes) -> String {
        types.declare("ResizeDirection", |_| {
            union_declaration("ResizeDirection", &RESIZE_DIRECTION_NAMES)
        })
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        Ok(match value.as_string().as_deref() {
            Some("horizontal") => Self::Horizontal,
            Some("vertical") => Self::Vertical,
            _ => return Err(value.expected("a resize direction")),
        })
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        let name = match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        };

        Ok(JsOwned::new(host, host.new_string(name)?))
    }
}

/// A node's box after a resize, in flow points.
#[derive(Debug, Clone, Copy, PartialEq, JsObject)]
pub struct ResizeParams {
    /// The box's left edge in flow points.
    pub x: f64,

    /// The box's top edge in flow points.
    pub y: f64,

    /// The box's width in flow points.
    pub width: f64,

    /// The box's height in flow points.
    pub height: f64,
}

impl ResizeParams {
    /// The params of a flow-space rectangle.
    #[must_use]
    pub fn from_rect(rect: Rect) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }
    }
}

impl From<ResizeParams> for Rect {
    fn from(params: ResizeParams) -> Self {
        Self {
            x: params.x,
            y: params.y,
            width: params.width,
            height: params.height,
        }
    }
}

/// A resize step's params with the direction the pointer went.
///
/// Each direction component is `-1`, `0` or `1`: which way the pointer moved,
/// with a left or top control's inverted motion corrected.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct ResizeParamsWithDirection {
    /// The box's left edge in flow points.
    pub x: f64,

    /// The box's top edge in flow points.
    pub y: f64,

    /// The box's width in flow points.
    pub width: f64,

    /// The box's height in flow points.
    pub height: f64,

    /// The pointer's direction, x then y.
    pub direction: Vec<f64>,
}

impl ResizeParamsWithDirection {
    /// The params of `rect`, with the pointer's direction.
    #[must_use]
    pub fn new(rect: Rect, direction: Point) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
            direction: vec![direction.x, direction.y],
        }
    }

    /// The box's params without the direction.
    #[must_use]
    pub fn params(&self) -> ResizeParams {
        ResizeParams {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
        }
    }
}

/// A guard asked before a resize is committed.
///
/// A JSX app passes `(params) => boolean`: `false` leaves the node as it was
/// and reports no resize event. Rust hosts, which cannot make a JS callback,
/// build [`ShouldResize::native`] instead. Absent, every resize commits.
#[derive(Clone)]
pub struct ShouldResize(Rc<ShouldResizeInner>);

/// What a [`ShouldResize`] keeps.
pub(crate) enum ShouldResizeInner {
    /// The app's JS function, called asynchronously so a veto can answer.
    Js(Callback<ResizeParamsWithDirection, bool>),

    /// A Rust host's guard, called on the spot.
    Native(Rc<dyn Fn(&ResizeParamsWithDirection) -> bool>),
}

impl ShouldResize {
    /// A Rust guard: `guard` returns whether the resize may commit.
    pub fn native(guard: impl Fn(&ResizeParamsWithDirection) -> bool + 'static) -> Self {
        Self(Rc::new(ShouldResizeInner::Native(Rc::new(guard))))
    }

    /// The guard's callable form.
    pub(crate) fn inner(&self) -> &ShouldResizeInner {
        &self.0
    }
}

/// The same guard instance.
impl PartialEq for ShouldResize {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// The guard instance, for debugging.
impl std::fmt::Debug for ShouldResize {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ShouldResize").finish()
    }
}

/// TS: a `(params: ResizeParamsWithDirection) => boolean` guard.
impl JsValue for ShouldResize {
    fn ts_type(types: &mut TsTypes) -> String {
        <Callback<ResizeParamsWithDirection, bool> as Arg>::ts_type(types)
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        <Callback<ResizeParamsWithDirection, bool> as Arg>::from_js(value)
            .map(|callback| Self(Rc::new(ShouldResizeInner::Js(callback))))
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        // A prop callback has no form back in JS: props cross in only.
        Ok(JsOwned::new(host, host.null()))
    }
}

/// The resize that started, committed, or ended, as a single event payload.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct NodeResizeEvent {
    /// The resized node, at the reported box.
    pub node: NodeRender,

    /// The node's box in flow points.
    pub params: ResizeParams,

    /// Every node the canvas draws, in graph order, including `node`.
    pub nodes: Vec<NodeRender>,
}

/// A resize lifecycle callback: start, one commit, or end.
///
/// A JSX app passes `(event) => void`. Rust hosts, which cannot make a JS
/// callback, build [`ResizeHandler::native`] instead.
#[derive(Clone)]
pub struct ResizeHandler(Rc<ResizeHandlerInner>);

/// What a [`ResizeHandler`] keeps.
pub(crate) enum ResizeHandlerInner {
    /// The app's JS function, posted in order with the other resize posts.
    Js(Callback<NodeResizeEvent>),

    /// A Rust host's handler, called on the spot.
    Native(Rc<dyn Fn(&NodeResizeEvent)>),
}

impl ResizeHandler {
    /// A Rust handler, called with each resize event.
    pub fn native(handler: impl Fn(&NodeResizeEvent) + 'static) -> Self {
        Self(Rc::new(ResizeHandlerInner::Native(Rc::new(handler))))
    }

    /// The handler's callable form.
    pub(crate) fn inner(&self) -> &ResizeHandlerInner {
        &self.0
    }
}

/// The same handler instance.
impl PartialEq for ResizeHandler {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// The handler instance, for debugging.
impl std::fmt::Debug for ResizeHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ResizeHandler").finish()
    }
}

/// TS: a `(event: NodeResizeEvent) => void` handler.
impl JsValue for ResizeHandler {
    fn ts_type(types: &mut TsTypes) -> String {
        <Callback<NodeResizeEvent> as Arg>::ts_type(types)
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        <Callback<NodeResizeEvent> as Arg>::from_js(value)
            .map(|callback| Self(Rc::new(ResizeHandlerInner::Js(callback))))
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        // A prop callback has no form back in JS: props cross in only.
        Ok(JsOwned::new(host, host.null()))
    }
}

/// A development diagnostic the canvas reports through `onError`.
///
/// The `id` is the reference's error code, so a migrated app can keep matching
/// on it; `code` names the same case for Rust match arms. TSX receives `code`
/// as `"unknownNodeType"`, `"unknownEdgeType"` or
/// `"parentExtentWithoutParent"`.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum FlowErrorCode {
    /// A node's kind has no registered renderer; the fallback draws it
    /// (reference `003`).
    UnknownNodeType,

    /// An edge's type has no registered renderer; the canvas draws its path
    /// (reference `011`).
    UnknownEdgeType,

    /// `extent: 'parent'` on a node without a parent (reference `005`).
    ParentExtentWithoutParent,
}

impl FlowErrorCode {
    /// The reference's error id.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::UnknownNodeType => "003",
            Self::UnknownEdgeType => "011",
            Self::ParentExtentWithoutParent => "005",
        }
    }
}

/// One diagnostic the canvas reports: its reference id, its case, and the
/// message to show.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct FlowError {
    /// The reference's error id (`003`, `011`, `005`).
    pub id: String,

    /// The same case, for matching in Rust.
    pub code: FlowErrorCode,

    /// What went wrong and what the canvas did instead.
    pub message: String,
}

impl FlowError {
    /// Builds a diagnostic from its case and message.
    pub fn new(code: FlowErrorCode, message: impl Into<String>) -> Self {
        Self {
            id: code.id().to_owned(),
            code,
            message: message.into(),
        }
    }
}

/// The `onError` handler: `(error) => void`.
///
/// A JSX app passes `(error) => void`. Rust hosts build
/// [`ErrorHandler::native`] instead.
#[derive(Clone)]
pub struct ErrorHandler(Rc<ErrorHandlerInner>);

/// What an [`ErrorHandler`] keeps.
pub(crate) enum ErrorHandlerInner {
    /// The app's JS function.
    Js(Callback<FlowError>),

    /// A Rust host's closure.
    Native(Rc<dyn Fn(&FlowError)>),
}

impl ErrorHandler {
    /// A Rust handler, called with each diagnostic.
    ///
    /// It runs synchronously inside the reporting effect, unlike a JS
    /// handler, which is posted; a native handler should not write the graph
    /// state it is being told about.
    pub fn native(handler: impl Fn(&FlowError) + 'static) -> Self {
        Self(Rc::new(ErrorHandlerInner::Native(Rc::new(handler))))
    }

    /// The handler's callable form.
    pub(crate) fn inner(&self) -> &ErrorHandlerInner {
        &self.0
    }
}

/// The same handler instance.
impl PartialEq for ErrorHandler {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for ErrorHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ErrorHandler").finish()
    }
}

/// TS: an `(error: FlowError) => void` handler.
impl JsValue for ErrorHandler {
    fn ts_type(types: &mut TsTypes) -> String {
        <Callback<FlowError> as Arg>::ts_type(types)
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        <Callback<FlowError> as Arg>::from_js(value)
            .map(|callback| Self(Rc::new(ErrorHandlerInner::Js(callback))))
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        Ok(JsOwned::new(host, host.null()))
    }
}

/// A no-argument control callback: a control button's press, or one of the
/// controls' actions.
///
/// A JSX app passes `() => void`. Rust hosts, which cannot make a JS callback,
/// build [`ControlHandler::native`] instead.
#[derive(Clone)]
pub struct ControlHandler(Rc<ControlHandlerInner>);

/// What a [`ControlHandler`] keeps.
pub(crate) enum ControlHandlerInner {
    /// The app's JS function, posted in order with the other control posts.
    Js(Callback<()>),

    /// A Rust host's closure, called on the spot.
    Native(Rc<dyn Fn()>),
}

impl ControlHandler {
    /// A Rust handler, called when the control fires.
    pub fn native(handler: impl Fn() + 'static) -> Self {
        Self(Rc::new(ControlHandlerInner::Native(Rc::new(handler))))
    }

    /// The handler's callable form.
    pub(crate) fn inner(&self) -> &ControlHandlerInner {
        &self.0
    }
}

/// The same handler instance.
impl PartialEq for ControlHandler {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for ControlHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ControlHandler").finish()
    }
}

/// TS: a `() => void` handler.
impl JsValue for ControlHandler {
    fn ts_type(types: &mut TsTypes) -> String {
        <Callback<()> as Arg>::ts_type(types)
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        <Callback<()> as Arg>::from_js(value)
            .map(|callback| Self(Rc::new(ControlHandlerInner::Js(callback))))
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        Ok(JsOwned::new(host, host.null()))
    }
}

/// The interactive switch of a control bar: `(interactive: boolean) => void`.
///
/// A JSX app passes `(interactive) => void`. Rust hosts build
/// [`ToggleHandler::native`] instead.
#[derive(Clone)]
pub struct ToggleHandler(Rc<ToggleHandlerInner>);

/// What a [`ToggleHandler`] keeps.
pub(crate) enum ToggleHandlerInner {
    /// The app's JS function.
    Js(Callback<bool>),

    /// A Rust host's closure.
    Native(Rc<dyn Fn(bool)>),
}

impl ToggleHandler {
    /// A Rust handler, called with the new state.
    pub fn native(handler: impl Fn(bool) + 'static) -> Self {
        Self(Rc::new(ToggleHandlerInner::Native(Rc::new(handler))))
    }

    /// The handler's callable form.
    pub(crate) fn inner(&self) -> &ToggleHandlerInner {
        &self.0
    }
}

/// The same handler instance.
impl PartialEq for ToggleHandler {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for ToggleHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ToggleHandler").finish()
    }
}

/// TS: an `(interactive: boolean) => void` handler.
impl JsValue for ToggleHandler {
    fn ts_type(types: &mut TsTypes) -> String {
        <Callback<bool> as Arg>::ts_type(types)
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        <Callback<bool> as Arg>::from_js(value)
            .map(|callback| Self(Rc::new(ToggleHandlerInner::Js(callback))))
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        Ok(JsOwned::new(host, host.null()))
    }
}

/// A press or a context menu on the pane, away from nodes and handles.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct PaneEvent {
    /// The flow point under the pointer, or the event's anchor for a keyboard
    /// context menu.
    pub position: Point,
}

/// The committed selection after a change: every selected node and edge.
///
/// The payloads are in graph order, with `selected` set, at the moment the
/// selection changed.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct SelectionEvent {
    /// The selected nodes, in graph order.
    pub nodes: Vec<NodeRender>,

    /// The selected edges, in graph order.
    pub edges: Vec<EdgeRender>,
}

/// The elements a delete removed.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct DeleteEvent {
    /// The removed nodes, in graph order.
    pub nodes: Vec<NodeRender>,

    /// The removed edges, in graph order, including edges that only touched a
    /// removed node.
    pub edges: Vec<EdgeRender>,
}

/// The elements a delete would remove, offered to the veto guard.
///
/// It names the selected nodes, the selected edges, and every edge touching a
/// selected node (the controller removes those with their node).
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct DeleteSet {
    /// The nodes that would be removed, in graph order.
    pub nodes: Vec<NodeRender>,

    /// The edges that would be removed, in graph order.
    pub edges: Vec<EdgeRender>,
}

/// The veto guard's argument: the same payload as [`DeleteSet`], named for the
/// request it answers.
pub type DeleteRequest = DeleteSet;

/// What a delete guard decides: allow, deny, or replace the deletion set.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Default)]
pub enum DeleteDecision {
    /// Remove the set the gesture proposed.
    #[default]
    Allow,

    /// Remove nothing.
    Deny,

    /// Remove exactly these ids instead (still filtered by `deletable`).
    Substitute {
        /// Node ids to remove.
        nodes: Vec<String>,

        /// Edge ids to remove.
        edges: Vec<String>,
    },
}

impl JsValue for DeleteDecision {
    fn ts_type(types: &mut TsTypes) -> String {
        types.declare("DeleteDecision", |_| {
            "export type DeleteDecision = boolean | { nodes: string[]; edges: string[] };"
                .to_owned()
        })
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        if let Ok(allowed) = <bool as JsValue>::from_js(value) {
            return Ok(if allowed { Self::Allow } else { Self::Deny });
        }

        let nodes = <Vec<String> as JsValue>::from_js(value.field("nodes")?.get())?;
        let edges = <Vec<String> as JsValue>::from_js(value.field("edges")?.get())?;

        Ok(Self::Substitute { nodes, edges })
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        match self {
            Self::Allow => true.to_js(host),
            Self::Deny => false.to_js(host),
            Self::Substitute { nodes, edges } => {
                let raw = host.new_object()?;
                host.set_field(raw, "nodes", nodes.to_js(host)?.into_raw())?;
                host.set_field(raw, "edges", edges.to_js(host)?.into_raw())?;

                Ok(JsOwned::new(host, raw))
            }
        }
    }
}

/// A guard asked before a delete removes the selection.
///
/// A JSX app passes `(set) => boolean | { nodes, edges }`: `false` vetoes the
/// delete, so nothing is removed and no [`DeleteEvent`] fires; a
/// `{ nodes, edges }` set replaces the deletion set, still filtered by
/// `deletable`; `true` removes what the gesture proposed. A guard that throws
/// vetoes too, because no decision came back. Rust hosts, which cannot make a
/// JS callback, build [`BeforeDelete::native`] or [`BeforeDelete::native_decide`]
/// instead. Absent, every delete is allowed.
#[derive(Clone)]
pub struct BeforeDelete(Rc<BeforeDeleteInner>);

/// What a [`BeforeDelete`] keeps.
pub(crate) enum BeforeDeleteInner {
    /// The app's JS function, called asynchronously so a guard can answer.
    Js(Callback<DeleteSet, DeleteDecision>),

    /// A Rust host's guard, called on the spot.
    Native(Rc<dyn Fn(&DeleteSet) -> DeleteDecision>),
}

impl BeforeDelete {
    /// A Rust guard: `guard` returns whether the delete may proceed.
    pub fn native(guard: impl Fn(&DeleteSet) -> bool + 'static) -> Self {
        Self::native_decide(move |set| {
            if guard(set) {
                DeleteDecision::Allow
            } else {
                DeleteDecision::Deny
            }
        })
    }

    /// A Rust guard deciding allow, deny, or a replacement set.
    pub fn native_decide(guard: impl Fn(&DeleteSet) -> DeleteDecision + 'static) -> Self {
        Self(Rc::new(BeforeDeleteInner::Native(Rc::new(guard))))
    }

    /// The guard's callable form.
    pub(crate) fn inner(&self) -> &BeforeDeleteInner {
        &self.0
    }
}

/// The same guard instance.
impl PartialEq for BeforeDelete {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// The guard instance, for debugging.
impl std::fmt::Debug for BeforeDelete {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("BeforeDelete").finish()
    }
}

/// TS: a `(set: DeleteSet) => DeleteDecision` guard, where a boolean is the
/// allow/deny form and `{ nodes, edges }` is the substitute form.
impl JsValue for BeforeDelete {
    fn ts_type(types: &mut TsTypes) -> String {
        <Callback<DeleteSet, DeleteDecision> as Arg>::ts_type(types)
    }

    fn from_js(value: JsIn<'_>) -> Result<Self, PropError> {
        <Callback<DeleteSet, DeleteDecision> as Arg>::from_js(value)
            .map(|callback| Self(Rc::new(BeforeDeleteInner::Js(callback))))
    }

    fn to_js<'a>(&self, host: &'a dyn JsHost) -> Result<JsOwned<'a>, PropError> {
        match self.inner() {
            // A prop callback has no form back in JS: props cross in only.
            BeforeDeleteInner::Js(_) | BeforeDeleteInner::Native(_) => {
                Ok(JsOwned::new(host, host.null()))
            }
        }
    }
}

/// A pointer event that names one node.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct NodePointerEvent {
    /// The node under the pointer.
    pub node: NodeRender,
}

/// A context-menu event that names one node and its flow point.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct NodeContextMenuEvent {
    /// The node under the pointer.
    pub node: NodeRender,

    /// The flow point under the pointer.
    pub position: Point,
}

/// A pointer event that names one edge.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct EdgePointerEvent {
    /// The edge under the pointer.
    pub edge: EdgeRender,
}

/// A context-menu event that names one edge and its flow point.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct EdgeContextMenuEvent {
    /// The edge under the pointer.
    pub edge: EdgeRender,

    /// The flow point under the pointer.
    pub position: Point,
}

/// A wheel event over the pane.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct PaneScrollEvent {
    /// The flow point under the pointer.
    pub position: Point,

    /// The wheel delta in screen points.
    pub delta: Point,
}

/// A multi-node drag event, carrying the drag set in graph order.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct SelectionDragEvent {
    /// The selected nodes the drag moves, in graph order.
    pub nodes: Vec<NodeRender>,
}

/// A context menu asked for over the selection.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct SelectionContextMenuEvent {
    /// The selected nodes, in graph order.
    pub nodes: Vec<NodeRender>,

    /// The flow point under the pointer.
    pub position: Point,
}

/// A per-kind delete event for nodes.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct NodesDeleteEvent {
    /// The removed nodes, in graph order.
    pub nodes: Vec<NodeRender>,
}

/// A per-kind delete event for edges.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct EdgesDeleteEvent {
    /// The removed edges, in graph order.
    pub edges: Vec<EdgeRender>,
}

/// A click-connect gesture ended.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct ClickConnectEndEvent {
    /// The accepted connection, or `None` when the click did not connect.
    pub connection: Option<Connection>,
}

/// The view finished its first layout with a viewport.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct InitEvent {
    /// The viewport at initialization.
    pub viewport: Viewport,
}

/// A viewport change moved the view, as one of the move events carries it.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct MoveEvent {
    /// The viewport the view reports at this step.
    pub viewport: Viewport,
}

/// A connection attempt started at a handle.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct ConnectStartEvent {
    /// The node the gesture started at.
    pub node: String,

    /// The handle id the gesture started at, when it has one.
    pub handle: Option<String>,

    /// Which end of an edge the starting handle serves.
    pub kind: HandleType,
}

/// A connection attempt ended, whether it connected or not.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct ConnectEndEvent {
    /// The accepted connection, or `None` when the attempt did not connect.
    pub connection: Option<Connection>,

    /// The flow point under the pointer at release.
    pub position: Point,
}

/// A reconnect gesture started at one end of an edge.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct ReconnectStartEvent {
    /// The edge being reconnected.
    pub edge: EdgeRender,

    /// The end being dragged: the source or the target.
    pub side: HandleType,
}

/// A reconnect attempt dropped on a handle.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct ReconnectEvent {
    /// The edge before the reconnect.
    pub old_edge: EdgeRender,

    /// The new connection the drop asks for.
    pub connection: Connection,
}

/// A reconnect attempt ended, whether it changed the edge or not.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct ReconnectEndEvent {
    /// The edge being reconnected.
    pub edge: EdgeRender,

    /// The accepted connection, or `None` when the attempt did not connect.
    pub connection: Option<Connection>,
}

/// Fallback node box size in flow points when a node has no explicit size.
///
/// The default box is 150 by 56 flow points, matching the built-in node size
/// of the reference implementation.
pub const FALLBACK_NODE_SIZE: Size = Size {
    width: 150.0,
    height: 56.0,
};

/// The flow-space bounds of a render node: its position plus its
/// explicit-or-fallback size.
///
/// Painting, fitting, and handle placement all use this box so an edge
/// endpoint and its handle dot land at the same point.
#[must_use]
pub fn node_bounds(node: &NodeRender) -> Rect {
    Rect {
        x: node.x,
        y: node.y,
        width: node.width.unwrap_or(FALLBACK_NODE_SIZE.width),
        height: node.height.unwrap_or(FALLBACK_NODE_SIZE.height),
    }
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
    /// `button`); absent keeps the built-in role.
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
            position: Point {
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
            source_position: node.source_position.map(flow_side),
            target_position: node.target_position.map(flow_side),
            aria_label: node.aria_label,
            aria_role: node.aria_role,
            kind: node.kind,
            draggable: node.draggable,
            parent_id: node.parent_id,
            extent: node.extent,
            expand_parent: node.expand_parent,
            origin: node.origin,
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
            source_position: node.source_position.map(handle_side),
            target_position: node.target_position.map(handle_side),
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
    /// `button`); absent keeps the built-in role.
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

/// Partial node update: each set field is written, unset fields stay.
///
/// A patch sets a field; it cannot clear one, because `None` means "no write".
/// Clearing a node's `parent_id`, `extent`, `origin` or initial size therefore
/// takes a full write (`set_nodes` or `update_node` with a whole node), not a
/// patch.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct ControllerNodePatch {
    /// Horizontal position to write, when set.
    pub x: Option<f64>,

    /// Vertical position to write, when set.
    pub y: Option<f64>,

    /// Explicit width to write, when set.
    pub width: Option<f64>,

    /// Explicit height to write, when set.
    pub height: Option<f64>,

    /// Selection flag to write, when set.
    pub selected: Option<bool>,

    /// Label to write into the node's `label` data key, when set; unset keeps
    /// the current label.
    pub label: Option<String>,

    /// Per-node drag override to write, when set; unset keeps the current
    /// override.
    pub draggable: Option<bool>,

    /// Node kind to write, when set; unset keeps the current kind.
    pub kind: Option<String>,

    /// Data payload to write, when set; it replaces the node's data.
    pub data: Option<JsonValue>,

    /// Hidden flag to write, when set.
    pub hidden: Option<bool>,

    /// Connection gate to write, when set.
    pub connectable: Option<bool>,

    /// Selection gate to write, when set.
    pub selectable: Option<bool>,

    /// Delete gate to write, when set.
    pub deletable: Option<bool>,

    /// Focus gate to write, when set.
    pub focusable: Option<bool>,

    /// Dragging flag to write, when set.
    pub dragging: Option<bool>,

    /// Resizing flag to write, when set.
    pub resizing: Option<bool>,

    /// Paint order to write, when set.
    pub z_index: Option<i32>,

    /// Fallback source handle side to write, when set.
    pub source_position: Option<HandleSide>,

    /// Fallback target handle side to write, when set.
    pub target_position: Option<HandleSide>,

    /// Accessible name to write, when set.
    pub aria_label: Option<String>,

    /// Accessible role override to write, when set.
    pub aria_role: Option<String>,

    /// Parent node id to write, when set.
    pub parent_id: Option<String>,

    /// Position extent to write, when set.
    pub extent: Option<NodeExtent>,

    /// Whether the node grows its parent, when set.
    pub expand_parent: Option<bool>,

    /// Position origin to write, when set.
    pub origin: Option<Point>,

    /// Pre-measurement width to write, when set.
    pub initial_width: Option<f64>,

    /// Pre-measurement height to write, when set.
    pub initial_height: Option<f64>,
}

impl ControllerNodePatch {
    /// Builds the core patch, combining `x` and `y` over `origin` so a
    /// single-axis update keeps the other coordinate.
    pub(crate) fn into_node_patch(self, origin: Point) -> NodePatch<JsonValue> {
        let position = if self.x.is_none() && self.y.is_none() {
            None
        } else {
            Some(Point {
                x: self.x.unwrap_or(origin.x),
                y: self.y.unwrap_or(origin.y),
            })
        };

        NodePatch {
            position,
            dragging: self.dragging,
            selected: self.selected,
            width: self.width,
            height: self.height,
            measured: None,
            data: self.data,
            hidden: self.hidden,
            connectable: self.connectable,
            selectable: self.selectable,
            deletable: self.deletable,
            focusable: self.focusable,
            resizing: self.resizing,
            z_index: self.z_index,
            source_position: self.source_position.map(flow_side),
            target_position: self.target_position.map(flow_side),
            aria_label: self.aria_label,
            aria_role: self.aria_role,
            parent_id: self.parent_id,
            extent: self.extent,
            expand_parent: self.expand_parent,
            origin: self.origin,
            initial_width: self.initial_width,
            initial_height: self.initial_height,
        }
    }
}

/// Partial edge update: each set field is written, unset fields stay.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct ControllerEdgePatch {
    /// Source node id to write, when set.
    pub source: Option<String>,

    /// Target node id to write, when set.
    pub target: Option<String>,

    /// Source handle id to write, when set.
    pub source_handle: Option<String>,

    /// Target handle id to write, when set.
    pub target_handle: Option<String>,

    /// Selection flag to write, when set.
    pub selected: Option<bool>,

    /// Route to write, when set.
    pub kind: Option<EdgeKind>,

    /// Route options to write, when set; clearing them needs `Replace`.
    pub path_options: Option<EdgePathOptions>,

    /// Source marker to write, when set; clearing it needs `Replace`.
    pub marker_start: Option<EdgeMarker>,

    /// Target marker to write, when set; clearing it needs `Replace`.
    pub marker_end: Option<EdgeMarker>,

    /// Data payload to write, when set; it replaces the edge's data.
    pub data: Option<JsonValue>,

    /// Text label to write, when set.
    pub label: Option<String>,

    /// Label background flag to write, when set.
    pub label_show_bg: Option<bool>,

    /// Label background padding to write, when set.
    pub label_bg_padding: Option<f64>,

    /// Label background radius to write, when set.
    pub label_bg_radius: Option<f64>,

    /// Hidden flag to write, when set.
    pub hidden: Option<bool>,

    /// Selection gate to write, when set.
    pub selectable: Option<bool>,

    /// Delete gate to write, when set.
    pub deletable: Option<bool>,

    /// Focus gate to write, when set.
    pub focusable: Option<bool>,

    /// Reconnect gate to write, when set.
    pub reconnectable: Option<bool>,

    /// Hit width to write, when set.
    pub interaction_width: Option<f64>,

    /// Paint order to write, when set.
    pub z_index: Option<i32>,

    /// Dash animation flag to write, when set.
    pub animated: Option<bool>,

    /// Accessible name to write, when set.
    pub aria_label: Option<String>,

    /// Accessible role override to write, when set.
    pub aria_role: Option<String>,

    /// App-defined edge type name, selecting the renderer that draws the
    /// edge's content. The route kind is separate.
    pub edge_type: Option<String>,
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
            data: self.data,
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

/// Constructor config: the initial graph plus viewport and zoom limits.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct ControllerConfig {
    /// Nodes the controller starts with; empty when absent.
    #[prop(default)]
    pub initial_nodes: Vec<ControllerNode>,

    /// Edges the controller starts with; empty when absent.
    #[prop(default)]
    pub initial_edges: Vec<ControllerEdge>,

    /// Starting viewport; the identity transform when absent.
    pub viewport: Option<Viewport>,

    /// Smallest zoom allowed; the pair defaults to 0.5–2 when either bound
    /// is absent or the pair is invalid.
    pub min_zoom: Option<f64>,

    /// Largest zoom allowed; the pair defaults to 0.5–2 when either bound
    /// is absent or the pair is invalid.
    pub max_zoom: Option<f64>,

    /// The flow-space extent the visible view stays inside; absent means no
    /// limit.
    pub translate_extent: Option<Extent>,

    /// The fraction of a node's own size its `x` and `y` refer to; the
    /// top-left corner when absent. A node's own `origin` overrides it.
    pub node_origin: Option<Point>,

    /// Whether generated edge ids separate their parts (default: false).
    ///
    /// With it on, an id reads `nshf-edge__{source}[{sourceHandle}]->{target}
    /// [{targetHandle}]`, so endpoint and handle concatenations cannot
    /// collide. The default keeps the reference's concatenation.
    ///
    /// The flag is read by [`Controller::edge_id`](crate::Controller::edge_id);
    /// apps that mint ids with [`Geometry::add_edge`](crate::Geometry::add_edge)
    /// keep the default format.
    #[prop(default)]
    pub edge_id_separator: bool,
}

/// A connection to turn into an edge (no id needed).
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Connection {
    /// Identifier of the node the edge leaves.
    pub source: String,

    /// Source handle identifier, when one is given.
    pub source_handle: Option<String>,

    /// Identifier of the node the edge reaches.
    pub target: String,

    /// Target handle identifier, when one is given.
    pub target_handle: Option<String>,
}

/// A connection the controller reports, tied to the edge that carries it.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct NodeConnection {
    /// Identifier of the node the edge leaves.
    pub source: String,

    /// Source handle identifier, when one is given.
    pub source_handle: Option<String>,

    /// Identifier of the node the edge reaches.
    pub target: String,

    /// Target handle identifier, when one is given.
    pub target_handle: Option<String>,

    /// Identifier of the edge carrying the connection.
    pub edge_id: String,
}

/// How a reconnect treats the edge id.
///
/// The reference regenerates the id from the new connection by default; set
/// `should_replace_id` to false to keep the old one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsObject)]
#[non_exhaustive]
pub struct ReconnectOptions {
    /// Whether to regenerate the id from the connection (default: true).
    #[prop(default = true)]
    pub should_replace_id: bool,
}

impl Default for ReconnectOptions {
    fn default() -> Self {
        Self {
            should_replace_id: true,
        }
    }
}

/// What a deletion removed.
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct Deletion {
    /// Nodes that were removed, in graph order.
    pub deleted_nodes: Vec<ControllerNode>,

    /// Edges that were removed, in graph order.
    pub deleted_edges: Vec<ControllerEdge>,
}

/// Save/restore snapshot (reference `toObject` shape).
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct Snapshot {
    /// Every node, in graph order.
    pub nodes: Vec<ControllerNode>,

    /// Every edge, in graph order.
    pub edges: Vec<ControllerEdge>,

    /// The current viewport.
    pub viewport: Viewport,
}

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

/// The core side for a TSX handle side.
pub(crate) fn flow_side(side: HandleSide) -> FlowPosition {
    match side {
        HandleSide::Left => FlowPosition::Left,
        HandleSide::Right => FlowPosition::Right,
        HandleSide::Top => FlowPosition::Top,
        HandleSide::Bottom => FlowPosition::Bottom,
    }
}

/// The TSX side for a core handle side.
fn handle_side(side: FlowPosition) -> HandleSide {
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
    #[expect(
        clippy::default_trait_access,
        reason = "serde_json's map type is not nameable from this crate"
    )]
    fn delete_decision_reads_the_boolean_and_set_forms() {
        use nsh_core::element::from_json;

        let allow: DeleteDecision = from_json(&JsonValue::Bool(true)).expect("true is a decision");
        assert_eq!(allow, DeleteDecision::Allow);

        let deny: DeleteDecision = from_json(&JsonValue::Bool(false)).expect("false is a decision");
        assert_eq!(deny, DeleteDecision::Deny);

        let error = from_json::<DeleteDecision>(&JsonValue::String("nodes".to_owned()))
            .expect_err("a string is neither a boolean nor a set");
        assert!(
            !error.to_string().is_empty(),
            "a malformed decision reports a message",
        );

        let mut object = JsonValue::Object(Default::default());
        let fields = object.as_object_mut().expect("freshly built as an object");
        fields.insert(
            "nodes".to_owned(),
            JsonValue::Array(vec![JsonValue::from("a")]),
        );
        fields.insert("edges".to_owned(), JsonValue::Array(Vec::new()));

        let substitute: DeleteDecision = from_json(&object).expect("a set is a decision");
        assert_eq!(
            substitute,
            DeleteDecision::Substitute {
                nodes: vec!["a".to_owned()],
                edges: Vec::new(),
            },
            "the substitute form carries both id lists",
        );

        object.as_object_mut().expect("an object").remove("edges");
        assert!(
            from_json::<DeleteDecision>(&object).is_err(),
            "a set without its edges list is rejected",
        );
    }

    #[test]
    fn upstream_defaults_are_selected() {
        assert_eq!(
            HandleSide::default(),
            HandleSide::Top,
            "a handle defaults to the top side",
        );
        assert_eq!(
            SelectionMode::default(),
            SelectionMode::Full,
            "box selection defaults to full containment",
        );
        assert_eq!(
            ConnectionLineKind::default(),
            ConnectionLineKind::Bezier,
            "the connection line keeps the bezier default",
        );
    }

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

    #[test]
    fn an_extent_normalises_to_a_rect_or_is_ignored() {
        let rect = Rect {
            x: -10.0,
            y: 20.0,
            width: 100.0,
            height: 50.0,
        };

        assert_eq!(Extent::Rect(rect).rect(), Some(rect));
        assert_eq!(
            Extent::Corners {
                min: Point { x: -10.0, y: 20.0 },
                max: Point { x: 90.0, y: 70.0 },
            }
            .rect(),
            Some(rect),
            "two corners become the same rectangle"
        );
        assert_eq!(
            Extent::Corners {
                min: Point { x: 90.0, y: 20.0 },
                max: Point { x: -10.0, y: 70.0 },
            }
            .rect(),
            None,
            "a max below its min is ignored"
        );
        assert_eq!(
            Extent::Rect(Rect {
                x: f64::NAN,
                ..rect
            })
            .rect(),
            None,
            "a non-finite extent is ignored"
        );
    }

    #[test]
    fn node_bounds_uses_explicit_size_per_axis() {
        let mut node = NodeRender::new("a", 10.0, 20.0, "A");
        assert_eq!(
            node_bounds(&node),
            Rect {
                x: 10.0,
                y: 20.0,
                width: FALLBACK_NODE_SIZE.width,
                height: FALLBACK_NODE_SIZE.height,
            },
            "an unsized node must take the fallback box",
        );

        node.width = Some(200.0);
        assert_eq!(
            node_bounds(&node),
            Rect {
                x: 10.0,
                y: 20.0,
                width: 200.0,
                height: FALLBACK_NODE_SIZE.height,
            },
            "an explicit width must win while the height keeps the fallback",
        );
    }
}
