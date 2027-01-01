//! Shared choices for the bridge payloads.

use nsh_core::element::{JsHost, JsIn, JsOwned, JsValue, PropError, TsTypes};
use nsh_core::prelude::*;

pub use nsh_core::overlay::Align;

use crate::core::edges::{MarkerKind, PathKind};
use crate::core::hit::{ConnectionMode as CoreConnectionMode, HandleKind};
use crate::core::select::SelectionMode as CoreSelectionMode;
use crate::core::viewport::FlowPosition;

use super::js::{Point, Rect};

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

/// Which non-primary mouse button clicked, as the platform's aux click
/// reports it.
///
/// `Other` covers a platform button beyond the named ones; the click payload
/// carries that button's number in `native_button`.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum AuxClickButton {
    /// The secondary button.
    Right,

    /// The middle button (the wheel).
    Middle,

    /// The back button.
    Back,

    /// The forward button.
    Forward,

    /// A platform button beyond the named ones.
    Other,
}

impl AuxClickButton {
    /// The bridge button for a platform button, and the platform's button
    /// number when it has no name.
    ///
    /// The named buttons report no number; `Other` keeps the platform's.
    #[must_use]
    pub(crate) fn from_native(button: nsh_core::AuxClickButton) -> (Self, Option<u32>) {
        match button {
            nsh_core::AuxClickButton::Right => (Self::Right, None),
            nsh_core::AuxClickButton::Middle => (Self::Middle, None),
            nsh_core::AuxClickButton::Back => (Self::Back, None),
            nsh_core::AuxClickButton::Forward => (Self::Forward, None),
            nsh_core::AuxClickButton::Other(native) => (Self::Other, Some(native)),
        }
    }
}

/// How a handle dot is drawn.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum HandleVariant {
    /// A filled dot with a thin knockout ring.
    #[default]
    Dot,

    /// A ring: the stroke takes the connection-state ink (dimmed while
    /// idle, or the fill token when set), the center takes the
    /// knockout/border ink.
    Ring,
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

impl From<HandleSide> for FlowPosition {
    fn from(side: HandleSide) -> Self {
        match side {
            HandleSide::Left => Self::Left,
            HandleSide::Right => Self::Right,
            HandleSide::Top => Self::Top,
            HandleSide::Bottom => Self::Bottom,
        }
    }
}

impl From<FlowPosition> for HandleSide {
    fn from(side: FlowPosition) -> Self {
        match side {
            FlowPosition::Left => Self::Left,
            FlowPosition::Right => Self::Right,
            FlowPosition::Top => Self::Top,
            FlowPosition::Bottom => Self::Bottom,
        }
    }
}

impl From<HandleType> for HandleKind {
    fn from(kind: HandleType) -> Self {
        match kind {
            HandleType::Source => Self::Source,
            HandleType::Target => Self::Target,
        }
    }
}

impl From<HandleKind> for HandleType {
    fn from(kind: HandleKind) -> Self {
        match kind {
            HandleKind::Source => Self::Source,
            HandleKind::Target => Self::Target,
        }
    }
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
    /// Any overlap between the selection box and the node counts (the default).
    #[default]
    Partial,

    /// The node's whole box must be inside the selection box.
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
///
/// The TSX wire type for `connectionLineKind`, deliberately the same type as
/// [`EdgeKind`] (upstream keeps a separate `ConnectionLineType`): the values
/// and the `bezier` default are unchanged. The generated declarations erase
/// Rust type aliases, so the TSX type name is `EdgeKind`.
pub type ConnectionLineKind = EdgeKind;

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

impl PanelPosition {
    /// The axis alignments this position asks for: (vertical, horizontal).
    ///
    /// `Align::Start` is the top/left edge, `Center` the middle, and `End`
    /// the bottom/right edge.
    #[must_use]
    pub fn aligns(self) -> (Align, Align) {
        match self {
            Self::TopLeft => (Align::Start, Align::Start),
            Self::TopCenter => (Align::Start, Align::Center),
            Self::TopRight => (Align::Start, Align::End),
            Self::CenterLeft => (Align::Center, Align::Start),
            Self::CenterRight => (Align::Center, Align::End),
            Self::BottomLeft => (Align::End, Align::Start),
            Self::BottomCenter => (Align::End, Align::Center),
            Self::BottomRight => (Align::End, Align::End),
        }
    }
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

/// How edge labels avoid overlapping each other and node boxes.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum LabelCollision {
    /// Try the label's route positions and hide it when none is free.
    Hide,

    /// Like [`Self::Hide`], and also try small perpendicular offsets around
    /// the route before hiding the label.
    Dodge,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_position_maps_to_its_two_alignments() {
        assert_eq!(
            PanelPosition::TopLeft.aligns(),
            (Align::Start, Align::Start)
        );
        assert_eq!(PanelPosition::TopRight.aligns(), (Align::Start, Align::End));
        assert_eq!(
            PanelPosition::TopCenter.aligns(),
            (Align::Start, Align::Center)
        );
        assert_eq!(
            PanelPosition::BottomCenter.aligns(),
            (Align::End, Align::Center)
        );
        assert_eq!(
            PanelPosition::CenterLeft.aligns(),
            (Align::Center, Align::Start)
        );
        assert_eq!(
            PanelPosition::CenterRight.aligns(),
            (Align::Center, Align::End)
        );
        assert_eq!(
            PanelPosition::BottomLeft.aligns(),
            (Align::End, Align::Start)
        );
        assert_eq!(
            PanelPosition::BottomRight.aligns(),
            (Align::End, Align::End)
        );
    }

    #[test]
    fn an_aux_button_keeps_its_name_or_native_number() {
        assert_eq!(
            AuxClickButton::from_native(nsh_core::AuxClickButton::Middle),
            (AuxClickButton::Middle, None),
            "a named button reports no platform number",
        );
        assert_eq!(
            AuxClickButton::from_native(nsh_core::AuxClickButton::Other(7)),
            (AuxClickButton::Other, Some(7)),
            "an unnamed button keeps the platform's number",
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
            SelectionMode::Partial,
            "box selection defaults to partial overlap",
        );
        assert_eq!(
            ConnectionLineKind::default(),
            ConnectionLineKind::Bezier,
            "the connection line keeps the bezier default",
        );
        assert_eq!(
            PathKind::from(ConnectionLineKind::default()),
            PathKind::default(),
            "the connection line default routes as bezier",
        );
    }

    #[test]
    fn every_edge_kind_routes_and_round_trips() {
        let kinds = [
            EdgeKind::Bezier,
            EdgeKind::Straight,
            EdgeKind::Step,
            EdgeKind::SmoothStep,
            EdgeKind::SimpleBezier,
        ];

        for kind in kinds {
            assert_eq!(
                EdgeKind::from(PathKind::from(kind)),
                kind,
                "{kind:?} must round-trip through its path kind",
            );
        }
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
}
