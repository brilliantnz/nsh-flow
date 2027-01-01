//! Controller construction: the initial graph, keystrokes, and accessible names.

use nsh_core::element::{JsHost, JsIn, JsOwned, JsValue, PropError, TsTypes};
use nsh_core::prelude::*;

use super::js::{Point, Viewport};

use super::enums::Extent;
use super::payload::{ControllerEdge, ControllerNode};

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

/// How generated edge ids encode a connection's parts.
///
/// This replaces the former `edge_id_separator` flag: `false` maps to
/// [`EdgeIdFormat::Legacy`], `true` maps to [`EdgeIdFormat::Injective`],
/// except that the injective form now also backslash-escapes `\`, `[`, `]`
/// and `>` inside each part, so ids containing those characters differ from
/// the old unescaped separator form.
///
/// The default escaped format is injective: distinct connections always get
/// distinct ids. The legacy format keeps the reference's plain concatenation,
/// which can collide when a part contains a delimiter.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum EdgeIdFormat {
    /// Escaped bracket form:
    /// `nshf-edge__{source}[{sourceHandle}]->{target}[{targetHandle}]`, with
    /// `\`, `[`, `]` and `>` backslash-escaped inside every part.
    #[default]
    Injective,

    /// The reference's concatenation:
    /// `nshf-edge__{source}{sourceHandle}-{target}{targetHandle}`.
    Legacy,
}

/// Constructor config: the initial graph plus viewport and zoom limits.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct ControllerConfig {
    /// Nodes the controller starts with; empty when absent.
    #[prop(default)]
    #[prop(ts = "ControllerNode[]")]
    pub initial_nodes: Vec<ControllerNode>,

    /// Edges the controller starts with; empty when absent.
    #[prop(default)]
    #[prop(ts = "ControllerEdge[]")]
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

    /// How generated edge ids encode their parts (default:
    /// [`EdgeIdFormat::Injective`]).
    ///
    /// The injective format escapes its delimiters, so distinct connections
    /// never share an id. The legacy format keeps the reference's plain
    /// concatenation for compatibility.
    #[prop(default)]
    pub edge_id_format: EdgeIdFormat,
}
