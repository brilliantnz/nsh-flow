//! Viewport and edge golden checks (Phase 0 baseline).
//!
//! Fixed-value companions to the property suites: they pin reference numbers
//! through the crate's public root API only (plus the public `core::hit`
//! module) with `approx` asserts. The proptest suites live in
//! `tests/prop_viewport.rs`, `tests/prop_edges.rs`, `tests/prop_hit.rs`, and
//! `tests/prop_grid_math.rs`.

use approx::abs_diff_eq;
use nsh_flow::core::hit::creates_cycle;
use nsh_flow::core::viewport::{Point, Rect, Viewport};
use nsh_flow::{
    DEFAULT_CURVATURE, EdgeEndpoint, FlowPosition, Size, constrain_viewport, distance_to_bezier,
};

/// The handle sides the golden endpoints cycle through.
const SIDES: [FlowPosition; 4] = [
    FlowPosition::Left,
    FlowPosition::Right,
    FlowPosition::Top,
    FlowPosition::Bottom,
];

/// Builds an endpoint from coordinates and a side index.
fn endpoint(x: f64, y: f64, side: usize) -> EdgeEndpoint {
    EdgeEndpoint {
        point: Point { x, y },
        side: SIDES[side % SIDES.len()],
    }
}

#[test]
fn viewport_goldens_hold_with_approx() {
    let viewport = Viewport {
        x: 40.0,
        y: -10.0,
        zoom: 0.5,
    };
    let flow = Point {
        x: 123.5,
        y: -47.25,
    };

    let back = viewport.screen_to_flow(viewport.flow_to_screen(flow));
    assert!(
        abs_diff_eq!(back.x, flow.x, epsilon = 1e-9),
        "roundtrip x must match: got {}, want {}",
        back.x,
        flow.x
    );
    assert!(
        abs_diff_eq!(back.y, flow.y, epsilon = 1e-9),
        "roundtrip y must match: got {}, want {}",
        back.y,
        flow.y
    );

    let constrained = constrain_viewport(
        Viewport {
            x: 500.0,
            y: 0.0,
            zoom: 1.0,
        },
        Size {
            width: 800.0,
            height: 600.0,
        },
        Some(Rect {
            x: -200.0,
            y: -200.0,
            width: 1400.0,
            height: 1000.0,
        }),
    );
    assert!(
        abs_diff_eq!(constrained.x, 200.0, epsilon = 1e-9),
        "a view past the left edge must clamp to 200: got {}",
        constrained.x
    );
}

#[test]
fn cycle_and_bezier_goldens_hold() {
    assert!(
        creates_cycle(&[("a", "b"), ("b", "c")], "c", "a"),
        "a back edge must close the chain into a cycle"
    );
    assert!(
        !creates_cycle(&[("a", "b"), ("b", "c")], "a", "b"),
        "an edge already in the chain must not create a cycle"
    );

    let source = endpoint(0.0, 20.0, 1);
    let target = endpoint(150.0, 100.0, 0);
    let distance = distance_to_bezier(source.point, source, target, DEFAULT_CURVATURE, 48);
    assert!(
        distance < 1e-6,
        "a zero-length probe at the source must measure ~0: got {distance}"
    );
}
