//! Edge routing and once-only diagnostics for the flow canvas.
//!
//! Endpoint resolution, per-edge route defaults, built-in kind names and
//! the guards that report each case once.

use super::super::{
    BTreeSet, DefaultEdgeOptions, EdgeEndpoint, EdgeMarker, EdgeRender, ErrorHandler,
    ErrorHandlerInner, FlowError, HandleKind, HandleRegistry, PathKind, PathOptions, RoutedPath,
    Stored, routed_path,
};

use super::{NodeIndex, NodeOffsets, edge_endpoint};

/// Both endpoints of an edge, resolved through the handle registry.
pub(crate) fn edge_endpoints(
    edge: &EdgeRender,
    index: &NodeIndex<'_>,
    registry: &HandleRegistry,
    offsets: Option<NodeOffsets<'_>>,
) -> Option<(EdgeEndpoint, EdgeEndpoint)> {
    let source = edge_endpoint(
        &edge.source,
        HandleKind::Source,
        edge.source_handle.as_deref(),
        index,
        registry,
        offsets,
    )?;
    let target = edge_endpoint(
        &edge.target,
        HandleKind::Target,
        edge.target_handle.as_deref(),
        index,
        registry,
        offsets,
    )?;

    Some((source, target))
}

/// One edge's route and markers after the view defaults are applied.
pub(crate) struct ResolvedEdgeOptions {
    pub(crate) kind: PathKind,
    pub(crate) path_options: PathOptions,
    pub(crate) marker_start: Option<EdgeMarker>,
    pub(crate) marker_end: Option<EdgeMarker>,
    pub(crate) animated: bool,
    pub(crate) selectable: Option<bool>,
    pub(crate) deletable: Option<bool>,
}

/// Resolves an edge's per-edge values over the view defaults over the
/// built-in route.
pub(crate) fn resolved_edge_options(
    edge: &EdgeRender,
    defaults: Option<&DefaultEdgeOptions>,
) -> ResolvedEdgeOptions {
    let kind = edge
        .kind
        .or_else(|| defaults.and_then(|defaults| defaults.kind))
        .map_or(PathKind::Bezier, PathKind::from);

    let path_options = edge
        .path_options
        .clone()
        .or_else(|| defaults.and_then(|defaults| defaults.path_options.clone()))
        .map_or_default(PathOptions::from);

    ResolvedEdgeOptions {
        kind,
        path_options,
        marker_start: edge
            .marker_start
            .clone()
            .or_else(|| defaults.and_then(|defaults| defaults.marker_start.clone())),
        marker_end: edge
            .marker_end
            .clone()
            .or_else(|| defaults.and_then(|defaults| defaults.marker_end.clone())),
        animated: edge.animated
            || defaults
                .and_then(|defaults| defaults.animated)
                .unwrap_or(false),
        selectable: edge
            .selectable
            .or_else(|| defaults.and_then(|defaults| defaults.selectable)),
        deletable: edge
            .deletable
            .or_else(|| defaults.and_then(|defaults| defaults.deletable)),
    }
}

/// The routed path of an edge, or `None` when an endpoint node is missing.
pub(crate) fn route_edge(
    edge: &EdgeRender,
    index: &NodeIndex<'_>,
    registry: &HandleRegistry,
    defaults: Option<&DefaultEdgeOptions>,
    offsets: Option<NodeOffsets<'_>>,
) -> Option<RoutedPath> {
    let (source, target) = edge_endpoints(edge, index, registry, offsets)?;
    let resolved = resolved_edge_options(edge, defaults);

    Some(routed_path(
        resolved.kind,
        source,
        target,
        resolved.path_options,
    ))
}

/// Whether `kind` names a built-in node kind (the fallback box is the
/// renderer, so it is never an unknown type).
pub(crate) fn built_in_kind_name(kind: &str) -> bool {
    matches!(kind, "default" | "input" | "output" | "group")
}

/// Whether `name` is a built-in edge content name, which the reference never
/// reports as missing. Both the reference's keys and this crate's edge kinds
/// are accepted.
pub(crate) fn built_in_edge_type_name(name: &str) -> bool {
    matches!(
        name,
        "default"
            | "straight"
            | "step"
            | "smoothstep"
            | "smoothStep"
            | "simplebezier"
            | "simpleBezier"
    )
}

/// Marks `key` as reported; true the first time, false afterwards.
pub(super) fn mark_once(seen: &mut BTreeSet<String>, key: &str) -> bool {
    seen.insert(key.to_owned())
}

/// Reports one diagnostic unless the same case and kind was already reported.
pub(crate) fn report_once(
    reported: Stored<BTreeSet<String>>,
    handler: &ErrorHandler,
    key: &str,
    error: FlowError,
) {
    if !reported.with(|seen| mark_once(seen, key)) {
        return;
    }

    match handler.inner() {
        ErrorHandlerInner::Js(callback) => callback.post(error),
        ErrorHandlerInner::Native(call) => call(&error),
    }
}

/// The node kinds the built-in fallback box draws.
///
/// A kind with a registered renderer never reaches this: the registration
/// draws the node instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BuiltInKind {
    /// A labelled box with a source and a target handle.
    Default,

    /// A labelled box with only a source handle.
    Input,

    /// A labelled box with only a target handle.
    Output,

    /// A transparent container with no handles.
    Group,
}

impl BuiltInKind {
    /// The built-in kind a payload kind names; an unknown kind is `Default`.
    pub(crate) fn of(kind: Option<&str>) -> Self {
        match kind {
            Some("input") => Self::Input,
            Some("output") => Self::Output,
            Some("group") => Self::Group,
            _ => Self::Default,
        }
    }

    /// Whether the box draws a source handle on its right edge.
    pub(crate) fn has_source(self) -> bool {
        matches!(self, Self::Default | Self::Input)
    }

    /// Whether the box draws a target handle on its left edge.
    pub(crate) fn has_target(self) -> bool {
        matches!(self, Self::Default | Self::Output)
    }
}

#[cfg(test)]
mod tests {
    use super::super::NodeRender;
    use super::*;
    use crate::bridge::EdgeKind;
    use crate::bridge::MarkerType;
    use crate::core::edges::FlowPosition;
    use crate::core::hit::RegisteredHandle;
    use crate::core::viewport::{Point, Rect};

    #[test]
    fn edge_endpoints_use_registered_handles_with_offsets() {
        use crate::components::connect::{RegisteredEntry, handle_rect};

        let registry = HandleRegistry::default();
        let bounds = Rect {
            x: 0.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };

        registry.insert(
            "a\u{1f}source\u{1f}out".to_owned(),
            RegisteredEntry {
                handle: RegisteredHandle {
                    node_id: "a".to_owned(),
                    id: Some("out".to_owned()),
                    kind: HandleKind::Source,
                    position: FlowPosition::Right,
                    rect: handle_rect(bounds, FlowPosition::Right, 20.0),
                },
                rule: None,
                connectable: true,
                connectable_start: true,
                connectable_end: true,
            },
        );

        let nodes = vec![
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 200.0, 0.0, "B"),
        ];
        let placed = super::super::place_nodes(std::rc::Rc::new(nodes), Point::default());
        let edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            source_handle: Some("out".to_owned()),
            target: "b".to_owned(),
            target_handle: None,
            ..EdgeRender::default()
        };

        let (source, target) = edge_endpoints(&edge, &NodeIndex::new(&placed), &registry, None)
            .expect("both nodes exist");

        assert_eq!(
            source,
            EdgeEndpoint {
                point: Point { x: 150.0, y: 48.0 },
                side: FlowPosition::Right,
            },
            "the source endpoint uses the registered handle's offset anchor",
        );
        assert_eq!(
            target,
            EdgeEndpoint {
                point: Point { x: 200.0, y: 28.0 },
                side: FlowPosition::Left,
            },
            "a missing target handle falls back to the left midpoint",
        );
    }

    #[test]
    fn an_unregistered_handle_falls_back_to_the_source_midpoint() {
        let registry = HandleRegistry::default();
        let nodes = vec![
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 200.0, 0.0, "B"),
        ];
        let placed = super::super::place_nodes(std::rc::Rc::new(nodes), Point::default());
        let edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            source_handle: Some("missing".to_owned()),
            target: "b".to_owned(),
            target_handle: None,
            ..EdgeRender::default()
        };

        let (source, _) = edge_endpoints(&edge, &NodeIndex::new(&placed), &registry, None)
            .expect("both nodes exist");

        assert_eq!(
            source.point,
            Point { x: 150.0, y: 28.0 },
            "an unregistered handle id falls back to the source midpoint",
        );
    }

    #[test]
    fn declared_node_sides_choose_the_fallback_endpoints() {
        use crate::bridge::HandleSide;

        let registry = HandleRegistry::default();
        let mut source_node = NodeRender::new("a", 0.0, 0.0, "A");
        source_node.source_position = Some(HandleSide::Top);
        let mut target_node = NodeRender::new("b", 200.0, 0.0, "B");
        target_node.target_position = Some(HandleSide::Bottom);

        let nodes = vec![source_node, target_node];
        let placed = super::super::place_nodes(std::rc::Rc::new(nodes), Point::default());
        let edge = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };

        let (source, target) = edge_endpoints(&edge, &NodeIndex::new(&placed), &registry, None)
            .expect("both nodes exist");

        assert_eq!(
            source.side,
            FlowPosition::Top,
            "the node's source_position is the fallback side",
        );
        assert_eq!(
            source.point,
            Point { x: 75.0, y: 0.0 },
            "the top fallback uses the top midpoint",
        );
        assert_eq!(target.side, FlowPosition::Bottom);
        assert_eq!(
            target.point,
            Point { x: 275.0, y: 56.0 },
            "the bottom fallback uses the bottom midpoint",
        );
    }

    #[test]
    fn edge_defaults_fill_and_per_edge_values_win() {
        let defaults = DefaultEdgeOptions {
            kind: Some(EdgeKind::Step),
            path_options: Some(crate::bridge::EdgePathOptions {
                offset: Some(30.0),
                ..crate::bridge::EdgePathOptions::default()
            }),
            marker_start: Some(EdgeMarker {
                kind: MarkerType::Arrow,
                ..EdgeMarker::default()
            }),
            marker_end: Some(EdgeMarker {
                kind: MarkerType::ArrowClosed,
                ..EdgeMarker::default()
            }),
            animated: Some(true),
            selectable: Some(false),
            deletable: Some(true),
        };

        let bare = EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            target: "b".to_owned(),
            ..EdgeRender::default()
        };
        let filled = resolved_edge_options(&bare, Some(&defaults));
        assert_eq!(filled.kind, PathKind::Step);
        assert_eq!(filled.path_options.offset, Some(30.0));
        assert_eq!(
            filled.marker_start.as_ref().map(|marker| marker.kind),
            Some(MarkerType::Arrow),
        );
        assert!(filled.animated, "the default animation fills an unset edge");
        assert_eq!(filled.selectable, Some(false));
        assert_eq!(filled.deletable, Some(true));

        let explicit = EdgeRender {
            kind: Some(EdgeKind::Straight),
            path_options: Some(crate::bridge::EdgePathOptions {
                offset: Some(5.0),
                ..crate::bridge::EdgePathOptions::default()
            }),
            marker_start: Some(EdgeMarker {
                kind: MarkerType::ArrowClosed,
                ..EdgeMarker::default()
            }),
            selectable: Some(true),
            deletable: Some(false),
            ..bare.clone()
        };
        let overridden = resolved_edge_options(&explicit, Some(&defaults));
        assert_eq!(overridden.kind, PathKind::Straight);
        assert_eq!(overridden.path_options.offset, Some(5.0));
        assert_eq!(
            overridden.marker_start.as_ref().map(|marker| marker.kind),
            Some(MarkerType::ArrowClosed),
            "a per-edge marker wins over the default",
        );
        assert_eq!(
            overridden.marker_end.as_ref().map(|marker| marker.kind),
            Some(MarkerType::ArrowClosed),
            "an unset per-edge marker takes the default",
        );
        assert_eq!(
            overridden.selectable,
            Some(true),
            "a per-edge selectable gate wins over the default",
        );
        assert_eq!(
            overridden.deletable,
            Some(false),
            "a per-edge deletable gate wins over the default",
        );

        let no_defaults = resolved_edge_options(&bare, None);
        assert_eq!(no_defaults.kind, PathKind::Bezier);
        assert_eq!(no_defaults.path_options, PathOptions::default());
        assert!(no_defaults.marker_start.is_none());
    }

    #[test]
    fn a_diagnostic_key_is_marked_once() {
        let mut seen = BTreeSet::<String>::new();

        assert!(mark_once(&mut seen, "node:card"), "the first report lands");
        assert!(!mark_once(&mut seen, "node:card"), "the second does not");
        assert!(!mark_once(&mut seen, "node:card"), "nor the third");
        assert!(mark_once(&mut seen, "node:note"), "a new key reports");
    }
}
