//! `NshFlowNodeType` and `NshFlowEdgeType`: per-kind renderers.
//!
//! A registry is one child component per kind: it registers its renderer with
//! the canvas it is inside and draws nothing itself. The newest registration
//! for a kind wins, and a component that unmounts takes only its own
//! registration with it.

use nsh_core::prelude::*;

use super::registry::{register, unregister};

use crate::bridge::{EdgeRender, NodeRender};
use crate::components::flow_view::NshFlowViewScope;

/// The props of [`NshFlowNodeType`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct NshFlowNodeTypeProps {
    /// The node `kind` this renderer draws. Required.
    pub kind: Prop<String>,

    /// The node's content, rendered for nodes of `kind`. Required.
    pub render: Prop<Option<Renderer<NodeRender>>>,
}

/// The props of [`NshFlowEdgeType`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct NshFlowEdgeTypeProps {
    /// The edge `kind` this renderer draws. Required.
    pub kind: Prop<String>,

    /// The edge's content, rendered for edges of `kind`. Required.
    pub render: Prop<Option<Renderer<EdgeRender>>>,
}

/// One registered node kind.
#[derive(Clone)]
pub(crate) struct NodeTypeSpec {
    /// The kind the renderer draws.
    pub(crate) kind: String,

    /// The renderer for that kind.
    pub(crate) renderer: Renderer<NodeRender>,
}

impl PartialEq for NodeTypeSpec {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.renderer == other.renderer
    }
}

/// One registered edge kind.
#[derive(Clone)]
pub(crate) struct EdgeTypeSpec {
    /// The kind the renderer draws.
    pub(crate) kind: String,

    /// The renderer for that kind.
    pub(crate) renderer: Renderer<EdgeRender>,
}

impl PartialEq for EdgeTypeSpec {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.renderer == other.renderer
    }
}

/// Registers a renderer for one node kind with the enclosing
/// [`NshFlowView`](crate::NshFlowView).
///
/// The canvas looks the node's `kind` up here before its `render_node` prop
/// and the built-in box: the newest registration for a kind wins, and a kind
/// nobody registered falls through.
#[component]
pub fn NshFlowNodeType(props: NshFlowNodeTypeProps) -> impl IntoElement {
    let scope = use_context::<NshFlowViewScope>();
    let Some(scope) = scope else {
        return view().into_element();
    };

    let target = scope.node_types;
    let kind = props.kind;
    let render = props.render;

    effect(move || {
        let Some(renderer) = render.get() else {
            return;
        };
        let spec = NodeTypeSpec {
            kind: kind.get(),
            renderer,
        };
        // A lifecycle step, not a computation: deliberately untracked so the
        // debug effect-write diagnostic does not report it (nsh-core treats
        // untracked writes as deliberate steps, as a resource's load). The
        // update itself does not subscribe to the list either way.
        untracked(|| target.update(|registered| register(registered, &spec)));

        // The registration belongs to this effect: a prop change or an
        // unmount takes it back, and a sibling's stays untouched.
        cleanup(move || {
            target.update(|registered| unregister(registered, &spec));
        });
    });

    view()
        .size(px(0.0))
        .pointer_events(PointerEvents::None)
        .accessibility_elements_hidden(true)
        .into_element()
}

/// Registers a renderer for one edge kind with the enclosing
/// [`NshFlowView`](crate::NshFlowView).
///
/// The renderer draws the edge's content; the path, kind and markers still
/// come from the edge data. It is placed at the edge's label point.
#[component]
pub fn NshFlowEdgeType(props: NshFlowEdgeTypeProps) -> impl IntoElement {
    let scope = use_context::<NshFlowViewScope>();
    let Some(scope) = scope else {
        return view().into_element();
    };

    let target = scope.edge_types;
    let kind = props.kind;
    let render = props.render;

    effect(move || {
        let Some(renderer) = render.get() else {
            return;
        };
        let spec = EdgeTypeSpec {
            kind: kind.get(),
            renderer,
        };
        // A lifecycle step, not a computation: deliberately untracked so the
        // debug effect-write diagnostic does not report it (nsh-core treats
        // untracked writes as deliberate steps, as a resource's load). The
        // update itself does not subscribe to the list either way.
        untracked(|| target.update(|registered| register(registered, &spec)));

        cleanup(move || {
            target.update(|registered| unregister(registered, &spec));
        });
    });

    view()
        .size(px(0.0))
        .pointer_events(PointerEvents::None)
        .accessibility_elements_hidden(true)
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A renderer whose identity the test can rely on.
    fn node_renderer(label: &'static str) -> Renderer<NodeRender> {
        Renderer::new(move |node: &NodeRender| text(format!("{label} {}", node.id)))
    }

    #[test]
    fn a_newer_registration_wins_and_an_unmount_restores_the_older() {
        let mut registered: Vec<NodeTypeSpec> = Vec::new();
        let older = NodeTypeSpec {
            kind: "card".to_owned(),
            renderer: node_renderer("older"),
        };
        let newer = NodeTypeSpec {
            kind: "card".to_owned(),
            renderer: node_renderer("newer"),
        };

        register(&mut registered, &older);
        register(&mut registered, &newer);

        let found = registered
            .iter()
            .rev()
            .find(|entry| entry.kind == "card")
            .map(|entry| entry.renderer.clone());
        assert_eq!(found, Some(newer.renderer.clone()), "the newest wins");

        unregister(&mut registered, &newer);
        let found = registered
            .iter()
            .rev()
            .find(|entry| entry.kind == "card")
            .map(|entry| entry.renderer.clone());
        assert_eq!(
            found,
            Some(older.renderer.clone()),
            "the older registration returns",
        );
    }

    #[test]
    fn unmounting_one_kind_leaves_the_others() {
        let mut registered: Vec<NodeTypeSpec> = Vec::new();
        let card = NodeTypeSpec {
            kind: "card".to_owned(),
            renderer: node_renderer("card"),
        };
        let note = NodeTypeSpec {
            kind: "note".to_owned(),
            renderer: node_renderer("note"),
        };

        register(&mut registered, &card);
        register(&mut registered, &note);
        unregister(&mut registered, &card);

        assert_eq!(registered.len(), 1);
        assert_eq!(registered[0].kind, "note");
    }
}
