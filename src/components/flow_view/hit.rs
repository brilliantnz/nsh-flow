//! Hit testing for the flow canvas.
//!
//! The topmost visible node containing a flow point, and the nearest painted
//! edge within its interaction width.

use super::payload::{edge_hit_width, gate_open};
use super::placement::{EdgeVisibilitySet, PlacedNodes, RoutedEdge};
use super::{EdgeHit, EdgeRender, distance_to_edge};
use crate::core::viewport::{Point, Rect};

/// The topmost visible node, if any, at `flow`: its payload with its box.
pub(super) fn node_at_flow_point(
    placed: &PlacedNodes,
    flow: Point,
) -> Option<super::placement::PlacedNode<'_>> {
    placed.iter().rev().find(|entry| {
        if entry.payload.hidden {
            return false;
        }

        let rect = entry.rect;
        rect.contains_point(flow)
    })
}

/// Which gates an edge hit applies.
#[derive(Debug, Clone, Copy)]
pub(super) enum EdgeHitGate {
    /// A press or context menu: the per-edge selectable flag over the
    /// global switch.
    Press { global_selectable: bool },
    /// A hover: no selectable gate; hidden edges, hidden endpoint nodes
    /// and missing endpoints are skipped.
    Hover,
}

/// `bounds` grown by `allowed` on every side.
///
/// A point exactly `allowed` from a bounds edge lies on the expanded edge,
/// and [`Rect::contains_point`] admits edge points, so such a point still
/// reaches the distance measure.
fn expanded_bounds(bounds: Rect, allowed: f64) -> Rect {
    Rect {
        x: bounds.x - allowed,
        y: bounds.y - allowed,
        width: bounds.width + 2.0 * allowed,
        height: bounds.height + 2.0 * allowed,
    }
}

/// The id of the painted edge nearest `point`, within `width`.
///
/// Hit testing reads the shared routed generation and visibility
/// classifications (callers read both memos untracked): a hit lands on
/// the painted line even mid-drag. Hits follow the painted line: an
/// edge the classification culls never hits, with no dragged-set bypass
/// (a drag owns the pointer, so no hit can arrive while one runs).
///
/// An edge whose route-time bounds, grown by its interaction width, do
/// not contain `point` is skipped before its distance is measured: the
/// measured route lies inside the bounds, so such a point is farther
/// than the width from every point of the route. The distance measure
/// itself re-routes and re-samples the edge, so this gate saves that
/// whole route-and-sample for every rejected edge.
pub(super) fn edge_at_flow_point(
    edges: &[EdgeRender],
    routed: &[Option<RoutedEdge>],
    visibility: &EdgeVisibilitySet,
    point: Point,
    width: f64,
    gate: EdgeHitGate,
) -> Option<String> {
    let mut nearest: Option<(&str, f64)> = None;

    for (index, edge) in edges.iter().enumerate() {
        let Some(routed_edge) = routed.get(index).and_then(Option::as_ref) else {
            continue;
        };
        let resolved = &routed_edge.resolved;
        let selectable = match gate {
            EdgeHitGate::Press { global_selectable } => {
                gate_open(edge.hidden, resolved.selectable, global_selectable)
            }
            EdgeHitGate::Hover => !edge.hidden,
        };

        if !selectable {
            continue;
        }

        // An unpainted edge cannot be hovered or pressed: the stored
        // classification carries the hidden and culling verdicts,
        // exactly as in paint, with no dragged-set bypass.
        let Some(entry) = visibility.edges.get(index) else {
            continue;
        };

        if !entry.shown(edge, None) {
            continue;
        }

        let allowed = edge_hit_width(edge, width);

        // Reject by the expanded route bounds before measuring: a point
        // outside them is farther than `allowed` from every route point.
        // The finite guards keep degenerate widths and bounds on the
        // distance path below, whose comparisons decide those cases
        // exactly as before. A huge finite `allowed` can also overflow
        // the expanded rectangle to non-finite extents (its containment
        // test then degenerates); those fall through to the measure too.
        let expanded = expanded_bounds(routed_edge.bounds, allowed);

        if allowed.is_finite()
            && allowed >= 0.0
            && routed_edge.bounds.is_finite()
            && expanded.is_finite()
            && !expanded.contains_point(point)
        {
            #[cfg(feature = "stats")]
            crate::stats::record_edge_hit_bounds_rejection();

            continue;
        }

        #[cfg(feature = "stats")]
        crate::stats::record_edge_hit_distance_check();

        let distance = distance_to_edge(
            point,
            EdgeHit {
                id: edge.id.as_str(),
                source: routed_edge.source,
                target: routed_edge.target,
                kind: resolved.kind,
                options: resolved.path_options,
            },
        );

        if distance > allowed {
            continue;
        }

        if nearest.is_none_or(|(_, best)| distance < best) {
            nearest = Some((edge.id.as_str(), distance));
        }
    }

    nearest.map(|(id, _)| id.to_owned())
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::bridge::NodeRender;
    use crate::components::flow_view::placement::place_nodes;

    #[test]
    fn an_edge_hit_follows_the_painted_visibility_rule() {
        use crate::core::viewport::Rect;

        let sized = |id: &str, x: f64, label: &str| NodeRender {
            width: Some(150.0),
            height: Some(56.0),
            ..NodeRender::new(id, x, 0.0, label)
        };
        let nodes = vec![
            sized("a", 0.0, "A"),
            sized("b", 200.0, "B"),
            sized("c", 2000.0, "C"),
        ];
        let placed = place_nodes(Rc::new(nodes), Point::default());
        let registry = crate::components::connect::HandleRegistry::default();
        let edge = |id: &str, source: &str, target: &str| EdgeRender {
            id: id.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            ..EdgeRender::default()
        };
        // e1 runs a -> b; e2 runs a -> c, sharing the horizontal route
        // from a's right handle along y = 28.
        let edges = vec![edge("e1", "a", "b"), edge("e2", "a", "c")];
        // Covers a and b, not c.
        let ab_visible = Rect {
            x: 0.0,
            y: 0.0,
            width: 360.0,
            height: 100.0,
        };

        let hit = |point: Point, visible: Option<crate::core::viewport::Rect>| {
            use crate::components::flow_view::placement::{derive_edge_visibility, route_edge};

            let routed: Vec<Option<RoutedEdge>> = edges
                .iter()
                .map(|edge| {
                    route_edge(
                        edge,
                        &placed,
                        &registry,
                        None,
                        crate::core::hit::ConnectionMode::Strict,
                    )
                })
                .collect();
            let visibility = derive_edge_visibility(&placed, &edges, visible);

            edge_at_flow_point(
                &edges,
                &routed,
                &visibility,
                point,
                10.0,
                EdgeHitGate::Hover,
            )
        };

        assert_eq!(
            hit(Point { x: 175.0, y: 28.0 }, Some(ab_visible)).as_deref(),
            Some("e1"),
            "an edge between two visible endpoints hits on its route",
        );
        assert_eq!(
            hit(Point { x: 300.0, y: 28.0 }, Some(ab_visible)).as_deref(),
            Some("e2"),
            "an edge to a culled endpoint still hits on its in-rect segment, like the paint",
        );
        assert_eq!(
            hit(
                Point { x: 175.0, y: 28.0 },
                Some(Rect {
                    x: 5000.0,
                    y: 5000.0,
                    width: 100.0,
                    height: 100.0,
                }),
            ),
            None,
            "an edge whose union box lies outside the visible rect does not hit",
        );
        assert_eq!(
            hit(Point { x: 1000.0, y: 28.0 }, None).as_deref(),
            Some("e2"),
            "with culling off the same edge hits anywhere along its route",
        );
        assert_eq!(
            hit(
                Point { x: 175.0, y: 28.0 },
                Some(Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 0.0,
                    height: 0.0,
                }),
            ),
            None,
            "a zero-area visible rect hits nothing",
        );
    }

    /// A fixed-seed generator for the parity points: deterministic, no crates.
    struct Lcg(u64);

    impl Lcg {
        fn unit(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005);
            self.0 = self.0.wrapping_add(1_442_695_040_888_963_407);

            let high = u32::try_from(self.0 >> 32).unwrap_or(u32::MAX);

            f64::from(high) / 4_294_967_296.0
        }
    }

    /// The multi-edge graph the parity and counter tests hit-test over:
    /// every route kind, a hidden edge, a hidden endpoint node, selectable
    /// gates both ways, a per-edge interaction width, and a fully culled
    /// pair far outside the visible rectangle.
    fn hit_parity_fixture() -> (Vec<EdgeRender>, Vec<Option<RoutedEdge>>, EdgeVisibilitySet) {
        use crate::bridge::EdgeKind;
        use crate::components::flow_view::placement::{derive_edge_visibility, route_edge};
        use crate::core::hit::ConnectionMode;

        let sized = |id: &str, x: f64, y: f64, label: &str| NodeRender {
            width: Some(150.0),
            height: Some(56.0),
            ..NodeRender::new(id, x, y, label)
        };
        let mut hidden_node = sized("h", 0.0, 600.0, "H");
        hidden_node.hidden = true;

        let nodes = vec![
            sized("a", 0.0, 0.0, "A"),
            sized("b", 200.0, 0.0, "B"),
            sized("g", 600.0, 0.0, "G"),
            sized("d", 0.0, 300.0, "D"),
            sized("e", 400.0, 300.0, "E"),
            hidden_node,
            sized("far1", 2000.0, 0.0, "F1"),
            sized("far2", 2400.0, 0.0, "F2"),
        ];
        let placed = place_nodes(Rc::new(nodes), Point::default());
        let registry = crate::components::connect::HandleRegistry::default();
        let edge = |id: &str, source: &str, target: &str, kind: EdgeKind| EdgeRender {
            id: id.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            kind: Some(kind),
            ..EdgeRender::default()
        };

        let mut edges = vec![
            edge("straight", "a", "b", EdgeKind::Straight),
            edge("bezier", "a", "e", EdgeKind::Bezier),
            edge("step", "d", "e", EdgeKind::Step),
            edge("smooth", "b", "e", EdgeKind::SmoothStep),
            edge("simple", "d", "b", EdgeKind::SimpleBezier),
            edge("explicit", "b", "g", EdgeKind::Straight),
            edge("unselectable", "b", "g", EdgeKind::Bezier),
            edge("hidden-edge", "a", "b", EdgeKind::Bezier),
            edge("hidden-node", "a", "h", EdgeKind::Bezier),
            edge("culled", "far1", "far2", EdgeKind::Straight),
            edge("long", "a", "far1", EdgeKind::Bezier),
        ];
        edges[2].interaction_width = Some(25.0);
        edges[5].selectable = Some(true);
        edges[6].selectable = Some(false);
        edges[7].hidden = true;

        let routed: Vec<Option<RoutedEdge>> = edges
            .iter()
            .map(|edge| route_edge(edge, &placed, &registry, None, ConnectionMode::Strict))
            .collect();
        // Covers a, b, g, d and e, not the far pair: the culled edge's
        // union box lies wholly outside, so it never shows.
        let visible = Rect {
            x: -100.0,
            y: -100.0,
            width: 1000.0,
            height: 800.0,
        };
        let visibility = derive_edge_visibility(&placed, &edges, Some(visible));

        (edges, routed, visibility)
    }

    /// The unfiltered reference: the same selectable, visibility and
    /// width gates as [`edge_at_flow_point`], but every surviving edge
    /// is measured with `distance_to_edge` and none is bounds-rejected.
    fn brute_force_hit(
        edges: &[EdgeRender],
        routed: &[Option<RoutedEdge>],
        visibility: &EdgeVisibilitySet,
        point: Point,
        width: f64,
        gate: EdgeHitGate,
    ) -> Option<String> {
        let mut nearest: Option<(&str, f64)> = None;

        for (index, edge) in edges.iter().enumerate() {
            let Some(routed_edge) = routed.get(index).and_then(Option::as_ref) else {
                continue;
            };
            let resolved = &routed_edge.resolved;
            let selectable = match gate {
                EdgeHitGate::Press { global_selectable } => {
                    gate_open(edge.hidden, resolved.selectable, global_selectable)
                }
                EdgeHitGate::Hover => !edge.hidden,
            };

            if !selectable {
                continue;
            }

            let Some(entry) = visibility.edges.get(index) else {
                continue;
            };

            if !entry.shown(edge, None) {
                continue;
            }

            let distance = distance_to_edge(
                point,
                EdgeHit {
                    id: edge.id.as_str(),
                    source: routed_edge.source,
                    target: routed_edge.target,
                    kind: resolved.kind,
                    options: resolved.path_options,
                },
            );

            if distance > edge_hit_width(edge, width) {
                continue;
            }

            if nearest.is_none_or(|(_, best)| distance < best) {
                nearest = Some((edge.id.as_str(), distance));
            }
        }

        nearest.map(|(id, _)| id.to_owned())
    }

    #[test]
    fn bounds_rejection_matches_the_unfiltered_distance_measure() {
        let (edges, routed, visibility) = hit_parity_fixture();

        let mut points = Vec::new();
        let mut lcg = Lcg(0x2545_F491_4F6C_DD1D);
        for _ in 0..400 {
            points.push(Point {
                x: -200.0 + 3000.0 * lcg.unit(),
                y: -200.0 + 1100.0 * lcg.unit(),
            });
        }

        // Exactly on the sampled routes and at their ends.
        for index in [0usize, 1, 2, 3, 4, 9] {
            let routed_edge = routed[index].as_ref().expect("the fixture edges all route");
            let sampled = crate::core::edges::routed_path(
                routed_edge.resolved.kind,
                routed_edge.source,
                routed_edge.target,
                routed_edge.resolved.path_options,
            );
            points.push(sampled.points[0]);
            points.push(sampled.points[sampled.points.len() / 2]);
            points.push(sampled.points[sampled.points.len() - 1]);
        }

        // Exactly at the allowed distance: 10 either side of the straight
        // route at y = 28, and 25 (the step edge's own width) either side
        // of its horizontal route at y = 328.
        points.push(Point { x: 175.0, y: 38.0 });
        points.push(Point { x: 175.0, y: 18.0 });
        points.push(Point { x: 275.0, y: 353.0 });
        points.push(Point { x: 275.0, y: 303.0 });

        let gates = [
            EdgeHitGate::Press {
                global_selectable: true,
            },
            EdgeHitGate::Press {
                global_selectable: false,
            },
            EdgeHitGate::Hover,
        ];

        for point in &points {
            for width in [0.0, 10.0, 25.0] {
                for gate in gates {
                    let got = edge_at_flow_point(&edges, &routed, &visibility, *point, width, gate);
                    let want = brute_force_hit(&edges, &routed, &visibility, *point, width, gate);

                    assert_eq!(
                        got, want,
                        "point {point:?} at width {width} through {gate:?} must match the unfiltered measure",
                    );
                }
            }
        }
    }

    #[test]
    fn a_huge_interaction_width_still_hits_through_the_bounds_gate() {
        let (mut edges, routed, visibility) = hit_parity_fixture();

        // Wide enough that expanding the straight route's bounds by it
        // overflows the rectangle extents to infinity.
        edges[0].interaction_width = Some(f64::MAX / 2.0);

        let point = Point { x: 175.0, y: 28.0 };

        for gate in [
            EdgeHitGate::Press {
                global_selectable: true,
            },
            EdgeHitGate::Hover,
        ] {
            let got = edge_at_flow_point(&edges, &routed, &visibility, point, 10.0, gate);
            let want = brute_force_hit(&edges, &routed, &visibility, point, 10.0, gate);

            assert_eq!(
                got.as_deref(),
                Some("straight"),
                "a point on the route still hits through {gate:?} at an overflowing width",
            );
            assert_eq!(
                got, want,
                "the overflowing width must match the unfiltered measure through {gate:?}",
            );
        }
    }

    #[cfg(feature = "stats")]
    #[test]
    fn bounds_rejections_and_distance_checks_advance() {
        let (edges, routed, visibility) = hit_parity_fixture();

        let _guard = crate::stats::test_guard();

        crate::stats::reset();
        let before = crate::stats::snapshot();

        let far = edge_at_flow_point(
            &edges,
            &routed,
            &visibility,
            Point {
                x: 10_000.0,
                y: 10_000.0,
            },
            10.0,
            EdgeHitGate::Hover,
        );
        assert_eq!(far, None, "a far point hits nothing");

        let after_far = crate::stats::snapshot();
        assert!(
            after_far.edge_hit_bounds_rejections > before.edge_hit_bounds_rejections,
            "far points are rejected by the bounds gate: before {before:?} after {after_far:?}",
        );

        let near = edge_at_flow_point(
            &edges,
            &routed,
            &visibility,
            Point { x: 175.0, y: 28.0 },
            10.0,
            EdgeHitGate::Hover,
        );
        assert_eq!(
            near.as_deref(),
            Some("straight"),
            "a point on the straight route hits it",
        );

        let after_near = crate::stats::snapshot();
        assert!(
            after_near.edge_hit_distance_checks > after_far.edge_hit_distance_checks,
            "a near point reaches the distance measure: far {after_far:?} near {after_near:?}",
        );
    }
}
