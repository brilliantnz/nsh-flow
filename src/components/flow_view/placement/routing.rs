//! Edge routing and once-only diagnostics for the flow canvas.
//!
//! Endpoint resolution, per-edge route defaults, built-in kind names and
//! the guards that report each case once.

use super::super::{
    BTreeSet, ConnectionMode, DefaultEdgeOptions, EdgeEndpoint, EdgeMarker, EdgeRender,
    ErrorHandler, ErrorHandlerInner, FlowError, HandleKind, HandleRegistry, Ink, PathKind,
    PathOptions, RoutedPath, Stored, routed_path_only_with_bounds,
};

use super::{PlacedNodes, edge_endpoint};
use crate::core::edges::round_coord;
use crate::core::viewport::{Point, Rect};

/// Both endpoints of an edge, resolved through the handle registry.
pub(crate) fn edge_endpoints(
    edge: &EdgeRender,
    placed: &PlacedNodes,
    registry: &HandleRegistry,
    connection_mode: ConnectionMode,
) -> Option<(EdgeEndpoint, EdgeEndpoint)> {
    let source = edge_endpoint(
        &edge.source,
        HandleKind::Source,
        edge.source_handle.as_deref(),
        placed,
        registry,
        connection_mode,
    )?;
    let target = edge_endpoint(
        &edge.target,
        HandleKind::Target,
        edge.target_handle.as_deref(),
        placed,
        registry,
        connection_mode,
    )?;

    Some((source, target))
}

/// One edge's route and markers after the view defaults are applied.
///
/// The winning markers are owned clones, not borrows, so a routed edge
/// can live in the shared routed-edge memo (`Rc<Vec<Option<RoutedEdge>>>`)
/// beyond the borrow of the edge list it resolved from. A marker's color
/// parses once into `marker_start_ink` / `marker_end_ink` here, so paint
/// never re-parses a marker color per replay. A marker without a color
/// (or with an unparsable one) keeps `None` and paint falls through to
/// the view default and then the fallback ink, exactly as before.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResolvedEdgeOptions {
    pub(crate) kind: PathKind,
    pub(crate) path_options: PathOptions,
    pub(crate) marker_start: Option<EdgeMarker>,
    pub(crate) marker_end: Option<EdgeMarker>,
    pub(crate) marker_start_ink: Option<Ink>,
    pub(crate) marker_end_ink: Option<Ink>,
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

    // The route options are plain copies (`Point` included), so the winning
    // set converts by reference without cloning the edge's own.
    let path_options = edge
        .path_options
        .as_ref()
        .or_else(|| defaults.and_then(|defaults| defaults.path_options.as_ref()))
        .map_or_default(PathOptions::from);

    let marker_start = edge
        .marker_start
        .as_ref()
        .or_else(|| defaults.and_then(|defaults| defaults.marker_start.as_ref()));
    let marker_end = edge
        .marker_end
        .as_ref()
        .or_else(|| defaults.and_then(|defaults| defaults.marker_end.as_ref()));

    ResolvedEdgeOptions {
        kind,
        path_options,
        marker_start_ink: marker_start
            .and_then(|marker| marker.color.as_deref())
            .and_then(Ink::parse),
        marker_end_ink: marker_end
            .and_then(|marker| marker.color.as_deref())
            .and_then(Ink::parse),
        marker_start: marker_start.cloned(),
        marker_end: marker_end.cloned(),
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

/// One edge routed for a consumer: the path-only route, the options it
/// resolved once, and the endpoints it anchored on.
///
/// Owned end to end (no borrows into the edge list), so the shared
/// routed-edge memo can hold a generation of these behind one `Rc`. The
/// endpoints ride along because the sampled polyline's first and last
/// points are exactly them for every kind, so paint marker tips read the
/// endpoints instead of a sampling polyline this route never builds.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RoutedEdge {
    /// The id of the edge this route belongs to, so a consumer holding
    /// a generation from a different read can key its entry by id
    /// instead of trusting index alignment across separate reads.
    pub(crate) id: String,

    /// The path-only route: SVG string, tangents and label data, with no
    /// sampled `points`.
    pub(crate) path: RoutedPath,

    /// The edge's options after the view defaults, resolved once and
    /// shared by the routing and the caller's paint decisions.
    pub(crate) resolved: ResolvedEdgeOptions,

    /// The resolved source endpoint.
    pub(crate) source: EdgeEndpoint,

    /// The resolved target endpoint.
    pub(crate) target: EdgeEndpoint,

    /// The route-time bounds of the painted path, in flow coordinates.
    ///
    /// For the curved kinds this is the control-point hull, grown by a
    /// few ulps for the sampling arithmetic: a superset of the curve,
    /// because every cubic point is a convex combination of the source,
    /// both controls and the target. For the straight kind it is
    /// the endpoints' rectangle, and for the orthogonal kinds it is the
    /// exact rectangle over every route point (rounded-corner arcs lie
    /// inside it by a convexity argument: each arc is a convex combination
    /// of its tangent points and its corner, all route points). The stored
    /// rectangle rounds those candidate coordinates to a tenth, the
    /// painted coordinates the hit distance measures, so a point on the
    /// painted path at a zero interaction width is never bounds-rejected.
    /// Hit testing expands this rectangle by an edge's interaction width and
    /// skips the distance measure for points outside it.
    pub(crate) bounds: Rect,
}

impl RoutedEdge {
    /// The label anchor of the path-only route.
    pub(crate) fn label_anchor(&self) -> Point {
        Point {
            x: self.path.path.label_x,
            y: self.path.path.label_y,
        }
    }
}

/// `bounds` rounded to the painted coordinates: each rectangle corner at a
/// tenth of a flow unit, through the same `round_coord` the path strings
/// use.
///
/// Rounding is monotonic, so rounding the exact rectangle's corners gives
/// the hull of the rounded candidate points (endpoints, controls or route
/// points). The curved hulls arrive padded by a few ulps; rounding a
/// padded corner can only widen the rectangle past the rounded hull, never
/// cut inside it, so the rounded bounds always contain the rounded hit
/// polyline the distance measure samples.
fn rounded_bounds(bounds: Rect) -> Rect {
    Rect::from_points(
        Point {
            x: round_coord(bounds.x),
            y: round_coord(bounds.y),
        },
        Point {
            x: round_coord(bounds.x + bounds.width),
            y: round_coord(bounds.y + bounds.height),
        },
    )
}

/// The routed edge of an edge, or `None` when an endpoint node is missing
/// or no eligible handle anchors one of its ends.
pub(crate) fn route_edge(
    edge: &EdgeRender,
    placed: &PlacedNodes,
    registry: &HandleRegistry,
    defaults: Option<&DefaultEdgeOptions>,
    connection_mode: ConnectionMode,
) -> Option<RoutedEdge> {
    let (source, target) = edge_endpoints(edge, placed, registry, connection_mode)?;
    let resolved = resolved_edge_options(edge, defaults);
    let (path, bounds) =
        routed_path_only_with_bounds(resolved.kind, source, target, resolved.path_options);

    Some(RoutedEdge {
        id: edge.id.clone(),
        path,
        resolved,
        source,
        target,
        bounds: rounded_bounds(bounds),
    })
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

    /// Registers one handle on `node` at `side` of `bounds`, moved `offset`
    /// points along that side, for the anchor-resolution tests.
    fn register_handle(
        registry: &HandleRegistry,
        node: &str,
        kind: HandleKind,
        id: Option<&str>,
        bounds: Rect,
        side: FlowPosition,
        offset: f64,
    ) {
        use crate::components::connect::{RegisteredEntry, handle_rect, kind_tag};

        registry.insert(
            format!(
                "{node}\u{1f}{}\u{1f}{}",
                kind_tag(kind),
                id.unwrap_or_default()
            ),
            RegisteredEntry {
                handle: RegisteredHandle {
                    node_id: node.to_owned(),
                    id: id.map(str::to_owned),
                    kind,
                    position: side,
                    rect: handle_rect(bounds, side, offset, crate::components::connect::HANDLE_DOT),
                },
                node_bounds: bounds,
                rule: None,
                connectable: true,
                connectable_start: true,
                connectable_end: true,
            },
        );
    }

    /// The two-node graph the anchor-resolution tests route over.
    fn placed_pair() -> super::super::PlacedNodes {
        let nodes = vec![
            NodeRender::new("a", 0.0, 0.0, "A"),
            NodeRender::new("b", 200.0, 0.0, "B"),
        ];

        super::super::place_nodes(std::rc::Rc::new(nodes), Point::default())
    }

    /// An `a` → `b` edge naming the given handles.
    fn pair_edge(source_handle: Option<&str>, target_handle: Option<&str>) -> EdgeRender {
        EdgeRender {
            id: "e".to_owned(),
            source: "a".to_owned(),
            source_handle: source_handle.map(str::to_owned),
            target: "b".to_owned(),
            target_handle: target_handle.map(str::to_owned),
            ..EdgeRender::default()
        }
    }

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
                    rect: handle_rect(
                        bounds,
                        FlowPosition::Right,
                        20.0,
                        crate::components::connect::HANDLE_DOT,
                    ),
                },
                node_bounds: bounds,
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

        let (source, target) = edge_endpoints(&edge, &placed, &registry, ConnectionMode::Strict)
            .expect("both nodes exist");

        assert_eq!(
            source,
            EdgeEndpoint {
                point: Point { x: 154.0, y: 48.0 },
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
    fn an_unregistered_handle_on_a_handle_less_node_falls_back_to_the_source_midpoint() {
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

        let (source, _) = edge_endpoints(&edge, &placed, &registry, ConnectionMode::Strict)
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

        let (source, target) = edge_endpoints(&edge, &placed, &registry, ConnectionMode::Strict)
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
    #[expect(
        clippy::too_many_lines,
        reason = "one scenario table pins every resolution cell of the defaults chain"
    )]
    fn edge_defaults_fill_and_per_edge_values_win() {
        let defaults = DefaultEdgeOptions {
            kind: Some(EdgeKind::Step),
            path_options: Some(crate::bridge::EdgePathOptions {
                curvature: Some(0.5),
                border_radius: Some(8.0),
                offset: Some(30.0),
                step_position: Some(0.25),
                center: Some(crate::bridge::Point { x: 7.0, y: 9.0 }),
            }),
            marker_start: Some(EdgeMarker {
                kind: MarkerType::Arrow,
                color: Some("red".to_owned()),
                ..EdgeMarker::default()
            }),
            marker_end: Some(EdgeMarker {
                kind: MarkerType::ArrowClosed,
                color: Some("red".to_owned()),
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
            filled.path_options,
            PathOptions {
                curvature: Some(0.5),
                border_radius: Some(8.0),
                offset: Some(30.0),
                step_position: Some(0.25),
                center: Some(Point { x: 7.0, y: 9.0 }),
            },
            "the filled resolution converts every defaults path-options field",
        );
        assert_eq!(
            filled.marker_start.map(|marker| marker.kind),
            Some(MarkerType::Arrow),
        );
        assert_eq!(
            filled.marker_start_ink,
            Ink::parse("red"),
            "the winning marker's color parses once during resolution",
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
            overridden.path_options,
            PathOptions {
                offset: Some(5.0),
                ..PathOptions::default()
            },
            "a per-edge path-options set wins whole, never merged field by field",
        );
        assert_eq!(
            overridden.marker_start.map(|marker| marker.kind),
            Some(MarkerType::ArrowClosed),
            "a per-edge marker wins over the default",
        );
        assert_eq!(
            overridden.marker_start_ink, None,
            "a per-edge marker without a color keeps no parsed ink",
        );
        assert_eq!(
            overridden.marker_end.map(|marker| marker.kind),
            Some(MarkerType::ArrowClosed),
            "an unset per-edge marker takes the default",
        );
        assert_eq!(
            overridden.marker_end_ink,
            Ink::parse("red"),
            "an unset per-edge marker takes the default's parsed ink",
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
        assert_eq!(no_defaults.marker_start_ink, None);
    }

    #[test]
    fn both_ends_resolve_at_their_registered_handles() {
        let registry = HandleRegistry::default();
        let bounds_a = Rect {
            x: 0.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };
        let bounds_b = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };

        register_handle(
            &registry,
            "a",
            HandleKind::Source,
            Some("out"),
            bounds_a,
            FlowPosition::Right,
            20.0,
        );
        register_handle(
            &registry,
            "b",
            HandleKind::Target,
            Some("in"),
            bounds_b,
            FlowPosition::Left,
            -10.0,
        );

        let placed = placed_pair();
        let edge = pair_edge(Some("out"), Some("in"));

        for mode in [ConnectionMode::Strict, ConnectionMode::Loose] {
            let (source, target) =
                edge_endpoints(&edge, &placed, &registry, mode).expect("both named handles exist");

            assert_eq!(
                source,
                EdgeEndpoint {
                    point: Point { x: 154.0, y: 48.0 },
                    side: FlowPosition::Right,
                },
                "the source end anchors at its source handle in {mode:?} mode",
            );
            assert_eq!(
                target,
                EdgeEndpoint {
                    point: Point { x: 196.0, y: 18.0 },
                    side: FlowPosition::Left,
                },
                "the target end anchors at its target handle in {mode:?} mode",
            );
        }
    }

    #[test]
    fn a_source_handle_naming_a_target_handle_resolves_nowhere() {
        let registry = HandleRegistry::default();
        let bounds_a = Rect {
            x: 0.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };

        register_handle(
            &registry,
            "a",
            HandleKind::Target,
            Some("in"),
            bounds_a,
            FlowPosition::Left,
            0.0,
        );
        register_handle(
            &registry,
            "a",
            HandleKind::Target,
            None,
            bounds_a,
            FlowPosition::Top,
            0.0,
        );

        let placed = placed_pair();

        for mode in [ConnectionMode::Strict, ConnectionMode::Loose] {
            let named = pair_edge(Some("in"), None);

            assert!(
                edge_endpoints(&named, &placed, &registry, mode).is_none(),
                "a source end naming a target handle resolves nowhere in {mode:?} mode",
            );

            let id_less = pair_edge(None, None);

            assert!(
                edge_endpoints(&id_less, &placed, &registry, mode).is_none(),
                "an id-less source end on a target-only node resolves nowhere in {mode:?} mode",
            );
        }
    }

    #[test]
    fn a_target_handle_naming_a_source_handle_is_strict_nowhere_and_loose_there() {
        let registry = HandleRegistry::default();
        let bounds_b = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };

        register_handle(
            &registry,
            "b",
            HandleKind::Source,
            Some("out"),
            bounds_b,
            FlowPosition::Right,
            20.0,
        );

        let placed = placed_pair();
        let edge = pair_edge(None, Some("out"));

        assert!(
            edge_endpoints(&edge, &placed, &registry, ConnectionMode::Strict).is_none(),
            "strict mode never anchors a target end on a source handle",
        );

        let (_, target) = edge_endpoints(&edge, &placed, &registry, ConnectionMode::Loose)
            .expect("loose mode anchors the target end on the named source handle");

        assert_eq!(
            target,
            EdgeEndpoint {
                point: Point { x: 354.0, y: 48.0 },
                side: FlowPosition::Right,
            },
            "loose mode anchors at the source handle itself, not the midpoint",
        );
    }

    #[test]
    fn an_id_less_target_on_a_source_only_node_follows_the_same_rule() {
        let registry = HandleRegistry::default();
        let bounds_b = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };

        register_handle(
            &registry,
            "b",
            HandleKind::Source,
            None,
            bounds_b,
            FlowPosition::Bottom,
            10.0,
        );

        let placed = placed_pair();
        let edge = pair_edge(None, None);

        assert!(
            edge_endpoints(&edge, &placed, &registry, ConnectionMode::Strict).is_none(),
            "strict mode never anchors an id-less target end on a source handle",
        );

        let (_, target) = edge_endpoints(&edge, &placed, &registry, ConnectionMode::Loose)
            .expect("loose mode anchors the id-less target end on the source handle");

        assert_eq!(
            target,
            EdgeEndpoint {
                point: Point { x: 285.0, y: 60.0 },
                side: FlowPosition::Bottom,
            },
            "loose mode anchors at the id-less source handle itself",
        );
    }

    #[test]
    fn a_falsy_handle_id_anchors_on_the_first_registered_eligible_handle() {
        let registry = HandleRegistry::default();
        let bounds_a = Rect {
            x: 0.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };
        let bounds_b = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };

        // Registration order is "out" then "in", then the later handles. The
        // target side discriminates: key order alone would take "aaa"
        // before "in", registration order takes "in".
        register_handle(
            &registry,
            "a",
            HandleKind::Source,
            Some("out"),
            bounds_a,
            FlowPosition::Right,
            20.0,
        );
        register_handle(
            &registry,
            "b",
            HandleKind::Target,
            Some("in"),
            bounds_b,
            FlowPosition::Left,
            -10.0,
        );
        register_handle(
            &registry,
            "a",
            HandleKind::Source,
            Some("zzz"),
            bounds_a,
            FlowPosition::Bottom,
            10.0,
        );
        register_handle(
            &registry,
            "b",
            HandleKind::Target,
            Some("aaa"),
            bounds_b,
            FlowPosition::Top,
            0.0,
        );

        let placed = placed_pair();
        let expected_source = EdgeEndpoint {
            point: Point { x: 154.0, y: 48.0 },
            side: FlowPosition::Right,
        };
        let expected_target = EdgeEndpoint {
            point: Point { x: 196.0, y: 18.0 },
            side: FlowPosition::Left,
        };

        for (source_handle, target_handle) in [(None, None), (Some(""), Some(""))] {
            let edge = pair_edge(source_handle, target_handle);

            for mode in [ConnectionMode::Strict, ConnectionMode::Loose] {
                let (source, target) = edge_endpoints(&edge, &placed, &registry, mode)
                    .expect("a falsy id anchors on the first eligible handle");

                assert_eq!(
                    source, expected_source,
                    "a falsy source id anchors on the first registered source handle in {mode:?} mode, not the midpoint",
                );
                assert_eq!(
                    target, expected_target,
                    "a falsy target id anchors on the first registered target handle in {mode:?} mode, not the midpoint",
                );
            }
        }
    }

    #[test]
    fn a_falsy_id_takes_the_first_registered_handle_not_a_later_id_less_one() {
        let registry = HandleRegistry::default();
        let bounds_a = Rect {
            x: 0.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };
        let bounds_b = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };

        // The named handle registers first on each node, the id-less one
        // later: a falsy edge anchors on the named first handle, never on
        // an exact id-less match.
        register_handle(
            &registry,
            "a",
            HandleKind::Source,
            Some("out"),
            bounds_a,
            FlowPosition::Right,
            20.0,
        );
        register_handle(
            &registry,
            "a",
            HandleKind::Source,
            None,
            bounds_a,
            FlowPosition::Bottom,
            10.0,
        );
        register_handle(
            &registry,
            "b",
            HandleKind::Target,
            Some("in"),
            bounds_b,
            FlowPosition::Left,
            -10.0,
        );
        register_handle(
            &registry,
            "b",
            HandleKind::Target,
            None,
            bounds_b,
            FlowPosition::Top,
            0.0,
        );

        let placed = placed_pair();
        let expected_source = EdgeEndpoint {
            point: Point { x: 154.0, y: 48.0 },
            side: FlowPosition::Right,
        };
        let expected_target = EdgeEndpoint {
            point: Point { x: 196.0, y: 18.0 },
            side: FlowPosition::Left,
        };

        for (source_handle, target_handle) in [(None, None), (Some(""), Some(""))] {
            let edge = pair_edge(source_handle, target_handle);

            for mode in [ConnectionMode::Strict, ConnectionMode::Loose] {
                let (source, target) = edge_endpoints(&edge, &placed, &registry, mode)
                    .expect("a falsy id anchors on the first registered handle");

                assert_eq!(
                    source, expected_source,
                    "a falsy source id anchors on the first registered (named) source handle in {mode:?} mode",
                );
                assert_eq!(
                    target, expected_target,
                    "a falsy target id anchors on the first registered (named) target handle in {mode:?} mode",
                );
            }
        }
    }

    #[test]
    fn a_loose_named_target_colliding_with_a_source_id_anchors_on_the_target() {
        let registry = HandleRegistry::default();
        let bounds_b = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };

        // The source handle registers first, but the eligible lookup tries
        // the target kind before the source kind in loose mode.
        register_handle(
            &registry,
            "b",
            HandleKind::Source,
            Some("x"),
            bounds_b,
            FlowPosition::Bottom,
            10.0,
        );
        register_handle(
            &registry,
            "b",
            HandleKind::Target,
            Some("x"),
            bounds_b,
            FlowPosition::Left,
            -10.0,
        );

        let placed = placed_pair();
        let edge = pair_edge(None, Some("x"));

        for mode in [ConnectionMode::Strict, ConnectionMode::Loose] {
            let (_, target) = edge_endpoints(&edge, &placed, &registry, mode)
                .expect("the named target handle exists");

            assert_eq!(
                target,
                EdgeEndpoint {
                    point: Point { x: 196.0, y: 18.0 },
                    side: FlowPosition::Left,
                },
                "the target end anchors on the target handle sharing the id in {mode:?} mode",
            );
        }
    }

    #[test]
    fn a_falsy_loose_target_orders_by_kind_not_registration() {
        let registry = HandleRegistry::default();
        let bounds_b = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };

        // The source handle registers first on the target node; a falsy
        // loose target still takes the target-kind handle first.
        register_handle(
            &registry,
            "b",
            HandleKind::Source,
            Some("out"),
            bounds_b,
            FlowPosition::Right,
            20.0,
        );
        register_handle(
            &registry,
            "b",
            HandleKind::Target,
            Some("in"),
            bounds_b,
            FlowPosition::Left,
            -10.0,
        );

        let placed = placed_pair();

        for (source_handle, target_handle) in [(None, None), (Some(""), Some(""))] {
            let edge = pair_edge(source_handle, target_handle);
            let (_, target) = edge_endpoints(&edge, &placed, &registry, ConnectionMode::Loose)
                .expect("a falsy loose target anchors on an eligible handle");

            assert_eq!(
                target,
                EdgeEndpoint {
                    point: Point { x: 196.0, y: 18.0 },
                    side: FlowPosition::Left,
                },
                "a falsy loose target takes the target handle before the earlier-registered source handle",
            );
        }
    }

    #[test]
    fn an_unknown_handle_id_on_a_handled_node_resolves_nowhere() {
        let registry = HandleRegistry::default();
        let bounds_a = Rect {
            x: 0.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };
        let bounds_b = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };

        register_handle(
            &registry,
            "a",
            HandleKind::Source,
            Some("out"),
            bounds_a,
            FlowPosition::Right,
            20.0,
        );
        register_handle(
            &registry,
            "b",
            HandleKind::Target,
            Some("in"),
            bounds_b,
            FlowPosition::Left,
            0.0,
        );

        let placed = placed_pair();

        for mode in [ConnectionMode::Strict, ConnectionMode::Loose] {
            let bad_source = pair_edge(Some("nope"), Some("in"));

            assert!(
                edge_endpoints(&bad_source, &placed, &registry, mode).is_none(),
                "an unknown source handle id resolves nowhere in {mode:?} mode",
            );

            let bad_target = pair_edge(Some("out"), Some("nope"));

            assert!(
                edge_endpoints(&bad_target, &placed, &registry, mode).is_none(),
                "an unknown target handle id resolves nowhere in {mode:?} mode",
            );
        }
    }

    #[test]
    fn a_culled_top_target_anchors_at_its_top_handle_not_the_left_midpoint() {
        use crate::components::connect::handle_key;

        let registry = HandleRegistry::default();
        let bounds_b = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };

        register_handle(
            &registry,
            "b",
            HandleKind::Target,
            Some("in"),
            bounds_b,
            FlowPosition::Top,
            0.0,
        );
        // The node culls: its handle unmounts and retires.
        registry.retire(&handle_key("b", HandleKind::Target, Some("in")));

        let placed = placed_pair();
        let edge = pair_edge(None, Some("in"));
        let (_, target) = edge_endpoints(&edge, &placed, &registry, ConnectionMode::Strict)
            .expect("a culled node still anchors its edge at the retired handle");

        assert_eq!(
            target,
            EdgeEndpoint {
                point: Point { x: 275.0, y: -4.0 },
                side: FlowPosition::Top,
            },
            "the culled top target anchors at its top handle (the dot's outer edge, as live), not the left-midpoint fallback",
        );
    }

    #[test]
    fn a_culled_endpoint_follows_the_node_when_it_moves_and_resizes() {
        use crate::components::connect::handle_key;

        let registry = HandleRegistry::default();
        let measured_bounds = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };

        register_handle(
            &registry,
            "b",
            HandleKind::Target,
            Some("in"),
            measured_bounds,
            FlowPosition::Top,
            10.0,
        );
        registry.retire(&handle_key("b", HandleKind::Target, Some("in")));

        // Node b moved to (300, 100) at 200x80 while culled.
        let mut moved_b = NodeRender::new("b", 300.0, 100.0, "B");
        moved_b.width = Some(200.0);
        moved_b.height = Some(80.0);
        let nodes = vec![NodeRender::new("a", 0.0, 0.0, "A"), moved_b];
        let placed = super::super::place_nodes(std::rc::Rc::new(nodes), Point::default());
        let edge = pair_edge(None, Some("in"));
        let (_, target) = edge_endpoints(&edge, &placed, &registry, ConnectionMode::Strict)
            .expect("the moved culled node still anchors its edge");

        assert_eq!(
            target,
            EdgeEndpoint {
                point: Point { x: 410.0, y: 96.0 },
                side: FlowPosition::Top,
            },
            "the dead anchor follows the current rect with its measured offset preserved",
        );
    }

    #[test]
    fn a_live_handle_blocks_the_dead_fallback_for_a_wrong_id() {
        use crate::components::connect::handle_key;

        let registry = HandleRegistry::default();
        let bounds_b = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };

        register_handle(
            &registry,
            "b",
            HandleKind::Target,
            Some("in"),
            bounds_b,
            FlowPosition::Top,
            0.0,
        );
        register_handle(
            &registry,
            "b",
            HandleKind::Target,
            Some("gone"),
            bounds_b,
            FlowPosition::Left,
            0.0,
        );
        registry.retire(&handle_key("b", HandleKind::Target, Some("gone")));

        let placed = placed_pair();
        let edge = pair_edge(None, Some("gone"));

        assert!(
            edge_endpoints(&edge, &placed, &registry, ConnectionMode::Strict).is_none(),
            "a live handle on the node means a wrong id resolves nowhere, dead entry notwithstanding",
        );
    }

    #[test]
    fn a_deleted_node_never_resurrects_through_its_tombstone() {
        use crate::components::connect::handle_key;

        let registry = HandleRegistry::default();
        let bounds_b = Rect {
            x: 200.0,
            y: 0.0,
            width: 150.0,
            height: 56.0,
        };

        register_handle(
            &registry,
            "b",
            HandleKind::Target,
            Some("in"),
            bounds_b,
            FlowPosition::Top,
            0.0,
        );
        registry.retire(&handle_key("b", HandleKind::Target, Some("in")));

        let nodes = vec![NodeRender::new("a", 0.0, 0.0, "A")];
        let placed = super::super::place_nodes(std::rc::Rc::new(nodes), Point::default());
        let edge = pair_edge(None, Some("in"));

        assert!(
            edge_endpoints(&edge, &placed, &registry, ConnectionMode::Strict).is_none(),
            "a node missing from the graph resolves no endpoint, tombstone or not",
        );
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
