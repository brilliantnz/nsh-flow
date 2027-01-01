//! Selection-math micro-benchmarks (Phase 0 baseline).
//!
//! Covers the `core::select` helpers through the crate's public root API
//! only: `rect_from_points`, `node_fully_inside`, `nodes_in_box` in both
//! modes at 100 / 500 / 2k nodes, plus the edge-distance helpers
//! (`distance_to_bezier` over the 48-sample path, `distance_to_edge`, and
//! `closest_edge`) split out of `benches/hit.rs`, which keeps the
//! handle-registry, cycle, and intersection benches. Fixtures mirror
//! `benches/hit.rs` so the two binaries bench the same geometry.

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use nsh_flow::core::select::SelectionMode;
use nsh_flow::core::viewport::{Point, Rect};
use nsh_flow::{
    DEFAULT_CURVATURE, EdgeEndpoint, EdgeHit, FlowPosition, Node, PathKind, PathOptions, Size,
    bezier_control_points, closest_edge, distance_to_bezier, distance_to_edge, node_fully_inside,
    nodes_in_box, rect_from_points, simple_bezier_control_points,
};

#[path = "common.rs"]
mod common;

/// The node scales the plan asks every selection bench to cover.
const SCALES: [usize; 3] = [100, 500, 2000];

/// The pointer query every distance bench measures.
fn query() -> Point {
    Point { x: 450.0, y: 305.0 }
}

/// A fixed right-to-left bezier pair whose midpoint is near the query.
fn bezier_pair() -> (EdgeEndpoint, EdgeEndpoint) {
    (
        EdgeEndpoint {
            point: Point { x: 0.0, y: 20.0 },
            side: FlowPosition::Right,
        },
        EdgeEndpoint {
            point: Point { x: 900.0, y: 600.0 },
            side: FlowPosition::Left,
        },
    )
}

/// Builds `count` deterministic nodes with measured sizes.
fn nodes(count: usize) -> Vec<Node<()>> {
    let mut built = Vec::with_capacity(count);

    for index in 0..count {
        let (x, y) = common::scene_point(index);

        built.push(Node {
            id: format!("n{index}"),
            position: Point { x, y },
            measured: Some(Size {
                width: 150.0,
                height: 56.0,
            }),
            ..Default::default()
        });
    }

    built
}

/// Builds `count` deterministic straight edges chaining the node ids.
fn select_edges(ids: &[String]) -> Vec<EdgeHit<'_>> {
    ids.windows(2)
        .map(|pair| {
            let source_index = pair[0]
                .strip_prefix('n')
                .expect("node ids keep their numeric suffix")
                .parse::<u32>()
                .expect("node ids keep their numeric suffix");
            let target_index = pair[1]
                .strip_prefix('n')
                .expect("node ids keep their numeric suffix")
                .parse::<u32>()
                .expect("node ids keep their numeric suffix");
            let side = if source_index % 2 == 0 {
                FlowPosition::Right
            } else {
                FlowPosition::Bottom
            };

            EdgeHit {
                id: &pair[0],
                source: EdgeEndpoint {
                    point: Point {
                        x: f64::from(source_index % 900),
                        y: f64::from(source_index % 600),
                    },
                    side,
                },
                target: EdgeEndpoint {
                    point: Point {
                        x: f64::from(target_index % 900),
                        y: f64::from(target_index % 600),
                    },
                    side: FlowPosition::Left,
                },
                kind: PathKind::Straight,
                options: PathOptions::default(),
            }
        })
        .collect()
}

/// Normalizes drag corners and tests containment, sinking the results.
fn rect_ops(criterion: &mut Criterion) {
    let corners = [
        (Point { x: 10.0, y: 20.0 }, Point { x: 110.0, y: 80.0 }),
        (Point { x: 110.0, y: 80.0 }, Point { x: 10.0, y: 20.0 }),
        (
            Point {
                x: -400.0,
                y: 900.0,
            },
            Point {
                x: 1300.0,
                y: -50.0,
            },
        ),
    ];
    let outer = Rect {
        x: 0.0,
        y: 0.0,
        width: 900.0,
        height: 600.0,
    };

    criterion.bench_function("select/rect_from_points", |bench| {
        bench.iter(|| {
            let mut sink = 0.0;

            for (first, second) in corners {
                let rect = rect_from_points(black_box(first), black_box(second));
                sink += rect.x + rect.y + rect.width + rect.height;
            }

            black_box(sink);
        });
    });

    criterion.bench_function("select/node_fully_inside", |bench| {
        bench.iter(|| {
            let mut hits = 0;

            for (first, second) in corners {
                let inner = rect_from_points(first, second);

                if node_fully_inside(black_box(outer), black_box(inner)) {
                    hits += 1;
                }
            }

            black_box(hits);
        });
    });
}

/// The nodes a selection box covers, per mode and scale.
fn boxed(criterion: &mut Criterion) {
    const MODES: [SelectionMode; 2] = [SelectionMode::Partial, SelectionMode::Full];
    let rect = Rect {
        x: 100.0,
        y: 100.0,
        width: 500.0,
        height: 400.0,
    };

    for mode in MODES {
        for scale in SCALES {
            let built = nodes(scale);
            let id = BenchmarkId::new("select/nodes_in_box", format!("{mode:?}/{scale}"));

            criterion.bench_with_input(id, &scale, |bench, _| {
                bench.iter(|| {
                    black_box(nodes_in_box(
                        black_box(&built),
                        black_box(rect),
                        black_box(Point::default()),
                        black_box(mode),
                    ));
                });
            });
        }
    }
}

/// The distance from the query to the 48-sample bezier the canvas paints.
fn bezier_distance(criterion: &mut Criterion) {
    let (source, target) = bezier_pair();
    let point = query();

    criterion.bench_function("select/distance_to_bezier_48", |bench| {
        bench.iter(|| {
            black_box(distance_to_bezier(
                black_box(point),
                black_box(source),
                black_box(target),
                black_box(DEFAULT_CURVATURE),
                black_box(48),
            ));
        });
    });
}

/// The distance from the query to one painted edge per route kind.
fn edge_distance(criterion: &mut Criterion) {
    const KINDS: [PathKind; 3] = [PathKind::Bezier, PathKind::Straight, PathKind::SmoothStep];

    for kind in KINDS {
        let (source, target) = bezier_pair();
        let edge = EdgeHit {
            id: "e0",
            source,
            target,
            kind,
            options: PathOptions::default(),
        };

        criterion.bench_with_input(
            BenchmarkId::new("select/distance_to_edge", format!("{kind:?}")),
            &kind,
            |bench, _| {
                bench.iter(|| {
                    black_box(distance_to_edge(black_box(query()), black_box(edge)));
                });
            },
        );
    }
}

/// The nearest painted edge within the interaction width, per scale.
fn closest(criterion: &mut Criterion) {
    for scale in SCALES {
        let built = nodes(scale);
        let ids: Vec<String> = built.iter().map(|node| node.id.clone()).collect();
        let edges = select_edges(&ids);

        criterion.bench_with_input(
            BenchmarkId::new("select/closest_edge", scale),
            &scale,
            |bench, _| {
                bench.iter(|| {
                    black_box(closest_edge(
                        black_box(query()),
                        black_box(edges.iter().copied()),
                        black_box(20.0),
                    ));
                });
            },
        );
    }
}

/// The route bounds the mirror filter uses for one edge.
///
/// `Bezier` and `SimpleBezier` use the same public control-point helpers
/// the production routing uses (each cubic lies in the convex hull of its
/// endpoints and controls); `Straight` uses its two endpoints exactly.
fn mirror_bounds(edge: &EdgeHit<'_>) -> Rect {
    let union_point = |bounds: Rect, point: Point| bounds.union(Rect::from_points(point, point));
    let mut bounds = Rect::from_points(edge.source.point, edge.source.point);

    match edge.kind {
        PathKind::Bezier => {
            let curvature = edge.options.curvature.unwrap_or(DEFAULT_CURVATURE);
            let (source_control, target_control) =
                bezier_control_points(edge.source, edge.target, curvature);
            bounds = union_point(bounds, source_control);
            bounds = union_point(bounds, target_control);
        }
        PathKind::SimpleBezier => {
            let (source_control, target_control) =
                simple_bezier_control_points(edge.source, edge.target);
            bounds = union_point(bounds, source_control);
            bounds = union_point(bounds, target_control);
        }
        _ => {}
    }

    union_point(bounds, edge.target.point)
}

/// Brute-force distance measurement versus bounds pre-filtering at 2k
/// edges.
///
/// The component hit path's bounds gate cannot be benched from here:
/// `edge_at_flow_point` and the routed generation are crate-private, so
/// this mirror reproduces the filter over the public API. `brute` calls
/// `distance_to_edge` for every edge; `hull` first rejects by the bounds
/// from [`mirror_bounds`] expanded by the interaction width. Half the
/// query points sit far below the scene, so roughly half the work is
/// far-miss rejection, as in the timing probe this mirrors. Production
/// curved bounds also carry a 32-ulp sampling padding this mirror
/// deliberately omits; the timing impact is nil, and the mirror is
/// microscopically more selective.
///
/// `Step` and `SmoothStep` are excluded: their production bounds are the
/// union of the private route builder's points, which the public control
/// helpers cannot reproduce, and an endpoints-only box is not a superset
/// for orthogonal routes in general (a same-side route bulges past its
/// endpoints).
#[expect(
    clippy::too_many_lines,
    reason = "one fixture builds both mirror arms over the same edges and points"
)]
fn edge_hit_filter(criterion: &mut Criterion) {
    const WIDTH: f64 = 20.0;
    const KINDS: [PathKind; 3] = [PathKind::Bezier, PathKind::SimpleBezier, PathKind::Straight];
    const SIDES: [(FlowPosition, FlowPosition); 4] = [
        (FlowPosition::Right, FlowPosition::Left),
        (FlowPosition::Bottom, FlowPosition::Top),
        (FlowPosition::Left, FlowPosition::Right),
        (FlowPosition::Top, FlowPosition::Bottom),
    ];

    let mut ids = Vec::with_capacity(2000);
    let mut edges = Vec::with_capacity(2000);
    let mut bounds = Vec::with_capacity(2000);

    for index in 0..2000usize {
        ids.push(format!("e{index}"));
    }

    for index in 0..2000usize {
        let (source_x, source_y) = common::scene_point(index);
        let (target_x, target_y) = common::scene_point(index * 37 + 11);
        let (source_side, target_side) = SIDES[index % SIDES.len()];

        edges.push(EdgeHit {
            id: &ids[index],
            source: EdgeEndpoint {
                point: Point {
                    x: source_x,
                    y: source_y,
                },
                side: source_side,
            },
            target: EdgeEndpoint {
                point: Point {
                    x: target_x,
                    y: target_y,
                },
                side: target_side,
            },
            kind: KINDS[index % KINDS.len()],
            options: PathOptions::default(),
        });
        bounds.push(mirror_bounds(&edges[index]));
    }

    let mut points = Vec::with_capacity(200);
    for index in 0..200usize {
        let (x, y) = common::scene_point(index * 53 + 7);
        let far = index % 2 == 1;

        points.push(Point {
            x,
            y: if far { y + 10_000.0 } else { y },
        });
    }

    criterion.bench_with_input(
        BenchmarkId::new("select/edge_hit_filter", "brute"),
        &points,
        |bench, points| {
            bench.iter(|| {
                let mut hits = 0usize;

                for point in points {
                    if closest_edge(
                        black_box(*point),
                        black_box(edges.iter().copied()),
                        black_box(WIDTH),
                    )
                    .is_some()
                    {
                        hits += 1;
                    }
                }

                black_box(hits);
            });
        },
    );

    criterion.bench_with_input(
        BenchmarkId::new("select/edge_hit_filter", "hull"),
        &points,
        |bench, points| {
            bench.iter(|| {
                let mut hits = 0usize;

                for point in points {
                    let point = black_box(*point);
                    let mut nearest: Option<(&str, f64)> = None;

                    for (edge, edge_bounds) in edges.iter().zip(bounds.iter()) {
                        let expanded = Rect {
                            x: edge_bounds.x - WIDTH,
                            y: edge_bounds.y - WIDTH,
                            width: edge_bounds.width + 2.0 * WIDTH,
                            height: edge_bounds.height + 2.0 * WIDTH,
                        };

                        if !expanded.contains_point(point) {
                            continue;
                        }

                        let distance = distance_to_edge(point, *edge);

                        if distance > WIDTH {
                            continue;
                        }

                        if nearest.is_none_or(|(_, best)| distance < best) {
                            nearest = Some((edge.id, distance));
                        }
                    }

                    if nearest.is_some() {
                        hits += 1;
                    }
                }

                black_box(hits);
            });
        },
    );
}

criterion_group!(
    select,
    rect_ops,
    boxed,
    bezier_distance,
    edge_distance,
    closest,
    edge_hit_filter
);
criterion_main!(select);
