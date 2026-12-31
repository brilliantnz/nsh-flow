//! Edge path construction: bezier, straight, and orthogonal routes.
//!
//! Paths are built in flow coordinates, following the reference implementation
//! of the edge path helpers. All geometry is computed with `f64`.

use super::viewport::Point;

mod bezier;
mod markers;
mod smoothstep;
mod step;
mod straight;

pub use crate::core::viewport::FlowPosition;
pub use bezier::*;
pub use markers::*;
pub use smoothstep::*;
pub use step::routed_path;
pub(crate) use step::routed_path_only_with_bounds;
pub use straight::*;

/// One end of an edge: a handle point in flow coordinates plus the side it sits on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeEndpoint {
    /// `Handle` position in flow coordinates.
    pub point: Point,

    /// Side of the node that the handle is attached to.
    pub side: FlowPosition,
}

/// An edge path ready to render, with label placement data.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgePath {
    /// SVG path string (`d` attribute shape: M/C/L/Q commands), with each
    /// coordinate rounded to a tenth of a flow unit.
    ///
    /// The label and offset fields below stay exact; the hit measures do
    /// not read them and round with the string instead (see `round_coord`).
    pub path: String,

    /// X position of the path's midpoint, for edge labels.
    pub label_x: f64,

    /// Y position of the path's midpoint, for edge labels.
    pub label_y: f64,

    /// Horizontal distance from the source handle to the label position.
    pub offset_x: f64,

    /// Vertical distance from the source handle to the label position.
    pub offset_y: f64,
}

/// Knobs for the smoothstep path, with the reference defaults.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SmoothStepOptions {
    /// Corner rounding in points. Reference default: 5.
    pub border_radius: f64,

    /// How far the path leaves the handle before turning. Reference default: 20.
    pub offset: f64,

    /// Where the bend happens along the route: 0 at the source, 1 at the target. Reference default: 0.5.
    pub step_position: f64,

    /// Overrides the derived bend center when set.
    pub center: Option<Point>,
}

impl Default for SmoothStepOptions {
    fn default() -> Self {
        Self {
            border_radius: 5.0,
            offset: 20.0,
            step_position: 0.5,
            center: None,
        }
    }
}

/// The route an edge paints.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PathKind {
    /// A cubic Bézier curve whose control offsets scale with curvature.
    #[default]
    Bezier,

    /// A straight line between the endpoints.
    Straight,

    /// Right-angled segments with square corners.
    Step,

    /// Right-angled segments with rounded corners.
    SmoothStep,

    /// A cubic Bézier whose controls are the midpoint of each handle's axis.
    SimpleBezier,
}

/// Knobs for a routed edge, with the reference defaults when a field is unset.
///
/// Each option only applies to the kinds that use it: `curvature` to bezier,
/// `border_radius` to smoothstep, `offset` to step and smoothstep,
/// `step_position` to smoothstep, and `center` to the orthogonal kinds.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PathOptions {
    /// Bézier curvature; [`DEFAULT_CURVATURE`] when unset.
    pub curvature: Option<f64>,

    /// Smoothstep corner radius; 5 when unset.
    pub border_radius: Option<f64>,

    /// How far an orthogonal route leaves a handle; 20 when unset.
    pub offset: Option<f64>,

    /// Where a smoothstep bends; 0.5 when unset.
    pub step_position: Option<f64>,

    /// Overrides the derived bend center when both coordinates are present.
    pub center: Option<Point>,
}

/// The arrow shape a marker draws.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MarkerKind {
    /// An open two-arm arrow.
    #[default]
    Arrow,

    /// A closed, filled triangle.
    ArrowClosed,
}

/// A marker attached to one end of an edge.
///
/// `width` and `height` are the marker viewport size in stroke-width
/// units (20 when unset): the drawn arrow is a quarter as long as the
/// viewport is wide. A zero or negative size draws nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkerSpec {
    /// The arrow shape.
    pub kind: MarkerKind,

    /// The marker's ink, overriding the canvas default when set.
    pub color: Option<String>,

    /// The marker viewport width in stroke-width units, 20 when unset.
    pub width: Option<f64>,

    /// The marker viewport height in stroke-width units, 20 when unset.
    pub height: Option<f64>,

    /// The marker outline stroke width in marker units, 1 when unset.
    pub stroke_width: Option<f64>,
}

/// A painted edge: the path string, its sampling polyline, and its end
/// tangents.
///
/// `points` is the polyline the canvas approximates (the arc-sampled route
/// for `SmoothStep`, the sharp route for `Step` and `Straight`, a sample of
/// the curve for the curved kinds), so a hit test measures the same line the
/// view draws. `source_tangent` points away
/// from the path at the source (a source marker points back along it), and
/// `target_tangent` points along the path at the target.
///
/// A route built for paint, labels, focus stops or custom content skips the
/// sampling polyline (`points` stays empty in the crate-internal path-only
/// variant): its path string, tangents and label data are identical to the
/// sampled route, and its first and last sampled points would be exactly
/// the endpoints, so marker tips read the endpoints directly.
#[derive(Debug, Clone, PartialEq)]
pub struct RoutedPath {
    /// The SVG-style path string and label data.
    pub path: EdgePath,

    /// The polyline the path approximates.
    pub points: Vec<Point>,

    /// The outward marker direction at the source end.
    pub source_tangent: Point,

    /// The marker direction at the target end.
    pub target_tangent: Point,
}

/// How many straight segments approximate a curved edge.
pub(crate) const CURVE_SAMPLES: usize = 48;

/// Curvature of the bezier edge. Reference default: 0.25.
pub const DEFAULT_CURVATURE: f64 = 0.25;

/// Rounds one path-string coordinate to a tenth of a flow unit, with exact
/// halves rounded away from zero (`f64::round`).
///
/// The formatted path strings round, and the hit geometry rounds with them:
/// the distance measures in `core::select` sample the painted (rounded)
/// endpoints and control points, and the routed edge bounds are rounded to
/// the same coordinates, so bounds rejection and distance always measure
/// the line the canvas draws. Tangents, label/offset coordinates and marker
/// triangles stay exact, because label and marker placement read them. The
/// drift rounding introduces is at most 0.05 flow units per coordinate,
/// well under a pixel at the supported zooms.
pub(crate) fn round_coord(value: f64) -> f64 {
    let scaled = value * 10.0;

    // A magnitude too large to scale stays as it is: rounding it would turn
    // a finite coordinate into infinity.
    if !scaled.is_finite() {
        return value;
    }

    let rounded = scaled.round() / 10.0;

    // A small negative rounds to -0.0, which formats as "-0"; normalize it
    // so a path never spells a negative zero.
    if rounded == 0.0 { 0.0 } else { rounded }
}

/// Coordinate axis addressed by a direction or an offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    X,
    Y,
}

impl Axis {
    /// Reads the coordinate of `point` on this axis.
    fn of(self, point: Point) -> f64 {
        match self {
            Self::X => point.x,
            Self::Y => point.y,
        }
    }

    /// Writes `value` into the coordinate of `point` on this axis.
    fn set(self, point: &mut Point, value: f64) {
        match self {
            Self::X => point.x = value,
            Self::Y => point.y = value,
        }
    }

    /// Returns the axis perpendicular to this one.
    fn opposite(self) -> Self {
        match self {
            Self::X => Self::Y,
            Self::Y => Self::X,
        }
    }
}

/// Unit direction in which a handle leaves its node.
fn handle_direction(position: FlowPosition) -> Point {
    match position {
        FlowPosition::Left => Point { x: -1.0, y: 0.0 },
        FlowPosition::Right => Point { x: 1.0, y: 0.0 },
        FlowPosition::Top => Point { x: 0.0, y: -1.0 },
        FlowPosition::Bottom => Point { x: 0.0, y: 1.0 },
    }
}

/// Reports whether `b` lies on the straight segment between `a` and `c`.
#[expect(
    clippy::float_cmp,
    reason = "the reference compares coordinates exactly; a tolerance would drop route points"
)]
fn is_between(a: Point, b: Point, c: Point) -> bool {
    (a.x == b.x && b.x == c.x && (b.y - a.y) * (c.y - b.y) >= 0.0)
        || (a.y == b.y && b.y == c.y && (b.x - a.x) * (c.x - b.x) >= 0.0)
}

/// Midpoint of a straight segment, with its distances from the source handle.
fn edge_center(source: Point, target: Point) -> (f64, f64, f64, f64) {
    let x_offset = (target.x - source.x).abs() / 2.0;
    let center_x = if target.x < source.x {
        target.x + x_offset
    } else {
        target.x - x_offset
    };

    let y_offset = (target.y - source.y).abs() / 2.0;
    let center_y = if target.y < source.y {
        target.y + y_offset
    } else {
        target.y - y_offset
    };

    (center_x, center_y, x_offset, y_offset)
}

/// Point on the cubic Bézier curve at parameter `t`, where 0 is the source
/// and 1 is the target.
#[must_use]
pub(crate) fn cubic_point(
    source: Point,
    source_control: Point,
    target_control: Point,
    target: Point,
    t: f64,
) -> Point {
    let inverse = 1.0 - t;
    let source_weight = inverse * inverse * inverse;
    let source_control_weight = 3.0 * inverse * inverse * t;
    let target_control_weight = 3.0 * inverse * t * t;
    let target_weight = t * t * t;

    Point {
        x: source.x * source_weight
            + source_control.x * source_control_weight
            + target_control.x * target_control_weight
            + target.x * target_weight,
        y: source.y * source_weight
            + source_control.y * source_control_weight
            + target_control.y * target_control_weight
            + target.y * target_weight,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn assert_close(got: f64, want: f64, context: &str) {
        assert!(
            (got - want).abs() < 1e-9,
            "{context}: got {got}, want {want}",
        );
    }

    pub(super) fn assert_golden(
        edge: &EdgePath,
        path: &str,
        label: (f64, f64),
        offset: (f64, f64),
        context: &str,
    ) {
        assert_eq!(edge.path, path, "{context}: got {}", edge.path);
        assert_close(edge.label_x, label.0, &format!("{context}: label x"));
        assert_close(edge.label_y, label.1, &format!("{context}: label y"));
        assert_close(edge.offset_x, offset.0, &format!("{context}: offset x"));
        assert_close(edge.offset_y, offset.1, &format!("{context}: offset y"));
    }

    #[test]
    fn round_coord_rounds_to_a_tenth_and_normalizes_zero() {
        assert_eq!(round_coord(12.34), 12.3, "a tenth rounds down");
        assert_eq!(round_coord(12.36), 12.4, "a tenth rounds up");
        assert_eq!(round_coord(3.0), 3.0, "an exact value is unchanged");

        let zero = round_coord(-0.04);
        assert_eq!(zero, 0.0, "a small negative rounds to zero");
        assert!(
            zero.is_sign_positive(),
            "the rounded zero is +0, so a path never spells -0",
        );

        assert_eq!(
            round_coord(f64::MAX),
            f64::MAX,
            "a value too large to scale stays finite instead of rounding to infinity",
        );
    }

    #[test]
    fn every_kind_formats_path_coordinates_to_a_tenth() {
        let source = EdgeEndpoint {
            point: Point { x: 10.04, y: 20.06 },
            side: FlowPosition::Right,
        };
        let target = EdgeEndpoint {
            point: Point {
                x: 130.37,
                y: 88.11,
            },
            side: FlowPosition::Left,
        };

        for kind in [
            PathKind::Bezier,
            PathKind::SimpleBezier,
            PathKind::Straight,
            PathKind::Step,
            PathKind::SmoothStep,
        ] {
            let path = routed_path(kind, source, target, PathOptions::default())
                .path
                .path;

            for token in path.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')) {
                if token.is_empty() {
                    continue;
                }

                let fraction = token.split_once('.').map_or("", |(_, fraction)| fraction);

                assert!(
                    fraction.len() <= 1,
                    "{kind:?}: coordinate {token} keeps more than a tenth in {path}",
                );
                assert_ne!(token, "-0", "{kind:?}: a path never spells -0 in {path}");
            }
        }
    }

    #[test]
    fn path_strings_round_while_label_data_stays_exact() {
        let edge = straight_path(Point { x: 10.04, y: 20.06 }, Point { x: 30.24, y: 40.0 });

        assert_eq!(
            edge.path, "M 10,20.1L 30.2,40",
            "the path string rounds its coordinates to a tenth",
        );
        assert_close(edge.label_x, 20.14, "the label x stays exact");
        assert_close(edge.label_y, 30.03, "the label y stays exact");
    }

    #[test]
    fn defaults_match_reference() {
        let options = SmoothStepOptions::default();

        assert_close(options.border_radius, 5.0, "reference border radius");
        assert_close(options.offset, 20.0, "reference handle offset");
        assert_close(options.step_position, 0.5, "reference step position");
        assert_eq!(
            options.center, None,
            "the reference center is unset by default"
        );
        assert_close(DEFAULT_CURVATURE, 0.25, "reference bezier curvature");
    }

    #[test]
    fn cubic_point_endpoints_and_midpoint() {
        let source = Point { x: 0.0, y: 0.0 };
        let source_control = Point { x: 0.0, y: 100.0 };
        let target_control = Point { x: 100.0, y: 100.0 };
        let target = Point { x: 100.0, y: 0.0 };

        let start = cubic_point(source, source_control, target_control, target, 0.0);
        assert_close(start.x, source.x, "cubic point at t = 0 x");
        assert_close(start.y, source.y, "cubic point at t = 0 y");

        let end = cubic_point(source, source_control, target_control, target, 1.0);
        assert_close(end.x, target.x, "cubic point at t = 1 x");
        assert_close(end.y, target.y, "cubic point at t = 1 y");

        // At t = 0.5 the Bernstein weights are 1/8, 3/8, 3/8, and 1/8, so
        // x is 0 * 1/8 + 0 * 3/8 + 100 * 3/8 + 100 * 1/8 = 50 and
        // y is 0 * 1/8 + 100 * 3/8 + 100 * 3/8 + 0 * 1/8 = 75.
        let middle = cubic_point(source, source_control, target_control, target, 0.5);
        assert_close(middle.x, 50.0, "cubic point at t = 0.5 x");
        assert_close(middle.y, 75.0, "cubic point at t = 0.5 y");
    }
}
