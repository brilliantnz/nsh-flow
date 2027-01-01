//! Resize boxes, guards, handlers, and the control names TSX uses.

use std::rc::Rc;

use nsh_core::element::{Arg, JsHost, JsIn, JsOwned, JsValue, PropError, TsTypes};
use nsh_core::prelude::*;

use super::js::{Point, Rect};
pub use crate::core::resize::{ResizeDirection, ResizePosition};

use super::payload::NodeRender;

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
    #[prop(ts = "number[]")]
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
    #[prop(ts = "NodeRender[]")]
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
