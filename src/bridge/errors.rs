//! Diagnostics and control callbacks.

use std::rc::Rc;

use nsh_core::element::{Arg, JsHost, JsIn, JsOwned, JsValue, PropError, TsTypes};
use nsh_core::prelude::*;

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
