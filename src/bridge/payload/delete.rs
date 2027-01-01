//! Delete payloads: the veto set, the guard decision and the guard itself.

use std::rc::Rc;

use nsh_core::element::{Arg, JsHost, JsIn, JsOwned, JsValue, PropError, TsTypes};
use nsh_core::prelude::*;

use super::render::{EdgeRender, NodeRender};

/// The elements a delete would remove, offered to the veto guard.
///
/// It names the selected nodes, the selected edges, and every edge touching a
/// selected node (the controller removes those with their node).
#[derive(Debug, Clone, PartialEq, JsObject)]
#[non_exhaustive]
pub struct DeleteSet {
    /// The nodes that would be removed, in graph order.
    #[prop(ts = "NodeRender[]")]
    pub nodes: Vec<NodeRender>,

    /// The edges that would be removed, in graph order.
    #[prop(ts = "EdgeRender[]")]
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

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::JsonValue;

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
}
