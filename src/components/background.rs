//! `FlowBackground`: the canvas grid behind every edge and node.

use nsh_base::theme;
use nsh_core::element::{AnimatedValue, Painter, Points, Radians};
use nsh_core::prelude::*;

use crate::bridge::Point;
use crate::components::flow_view::FlowViewScope;
use crate::core::viewport::{FlowPoint, FlowRect};

/// The pattern a [`FlowBackground`] paints.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum BackgroundVariant {
    /// Round dots at each grid point.
    #[default]
    Dots,

    /// One line along each axis.
    Lines,

    /// A small cross at each grid point.
    Cross,
}

/// The props of [`FlowBackground`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct FlowBackgroundProps {
    /// The pattern (default: dots).
    #[prop(default)]
    pub variant: Prop<BackgroundVariant>,

    /// Flow points between pattern origins (default: 24; at least 4).
    pub gap: Prop<Option<f64>>,

    /// The pattern's size in flow points: dot diameter, line width, or cross
    /// arm (default: 1.5; positive).
    pub size: Prop<Option<f64>>,

    /// The pattern's flow-space shift (default: none).
    pub offset: Prop<Option<Point>>,
}

/// What the canvas paints behind the graph, registered by a mounted
/// [`FlowBackground`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BackgroundSpec {
    /// The pattern.
    pub variant: BackgroundVariant,

    /// Flow points between origins.
    pub gap: f64,

    /// The pattern's size in flow points.
    pub size: f64,

    /// The pattern's flow-space shift.
    pub offset: FlowPoint,
}

impl BackgroundSpec {
    /// The spec a component's props ask for, with invalid values replaced by
    /// the defaults.
    #[must_use]
    pub(crate) fn resolve(
        variant: BackgroundVariant,
        gap: Option<f64>,
        size: Option<f64>,
        offset: Option<Point>,
    ) -> Self {
        let gap = match gap {
            Some(gap) if gap.is_finite() && gap > 0.0 => gap.max(MIN_GAP),
            _ => DEFAULT_GAP,
        };
        let size = size
            .filter(|size| size.is_finite() && *size > 0.0)
            .unwrap_or(DEFAULT_SIZE);
        let offset = offset.map_or_else(FlowPoint::default, |offset| {
            if offset.x.is_finite() && offset.y.is_finite() {
                FlowPoint {
                    x: offset.x,
                    y: offset.y,
                }
            } else {
                FlowPoint::default()
            }
        });

        Self {
            variant,
            gap,
            size,
            offset,
        }
    }
}

/// The smallest flow gap the canvas draws; below it the pattern is so dense
/// that it reads as a fill and the loops grow without bound.
const MIN_GAP: f64 = 4.0;

/// The reference's default gap, in flow points.
const DEFAULT_GAP: f64 = 24.0;

/// The reference's default pattern size, in flow points.
const DEFAULT_SIZE: f64 = 1.5;

/// How much extra flow area the pattern covers beyond the visible rectangle,
/// in multiples of the viewport size on each side: a gesture moves the painted
/// pattern natively, and the padding keeps its edge out of view until the
/// gesture commits and the canvas repaints.
const PATTERN_OVERSCAN: f64 = 2.0;

/// The canvas grid as a child of [`FlowView`](crate::FlowView).
///
/// It registers its pattern with the canvas it is inside and draws nothing
/// itself: the canvas paints the pattern behind the edges, following the
/// viewport natively. A mounted background replaces any other; removing it
/// leaves the canvas without a pattern.
#[component]
pub fn FlowBackground(props: FlowBackgroundProps) -> impl IntoElement {
    let scope = use_context::<FlowViewScope>();
    let Some(scope) = scope else {
        return view().into_element();
    };

    let target = scope.background;
    let variant = props.variant;
    let gap = props.gap;
    let size = props.size;
    let offset = props.offset;

    effect(move || {
        let spec = BackgroundSpec::resolve(variant.get(), gap.get(), size.get(), offset.get());
        target.set(Some(spec));
    });

    cleanup(move || target.set(None));

    view()
        .size(px(0.0))
        .pointer_events(PointerEvents::None)
        .accessibility_elements_hidden(true)
        .into_element()
}

/// Paints the grid in flow coordinates on `painter`, over `visible` (the
/// committed visible flow rectangle, padded by [`PATTERN_OVERSCAN`]).
///
/// The pattern is drawn as scene content, so the painted translation and
/// zoom move it without a per-frame callback.
pub(crate) fn paint_background(
    mut painter: Painter,
    spec: BackgroundSpec,
    pan_x: &AnimatedValue,
    pan_y: &AnimatedValue,
    zoom: &AnimatedValue,
    visible: FlowRect,
    zoom_value: f64,
) -> Painter {
    if !visible.x.is_finite()
        || !visible.y.is_finite()
        || !visible.width.is_finite()
        || !visible.height.is_finite()
        || visible.width <= 0.0
        || visible.height <= 0.0
        || !zoom_value.is_finite()
        || zoom_value <= 0.0
    {
        return painter;
    }

    let overscan_x = visible.width * PATTERN_OVERSCAN;
    let overscan_y = visible.height * PATTERN_OVERSCAN;
    let left = visible.x - overscan_x + spec.offset.x;
    let top = visible.y - overscan_y + spec.offset.y;
    let right = visible.x + visible.width + overscan_x + spec.offset.x;
    let bottom = visible.y + visible.height + overscan_y + spec.offset.y;

    // A dense request on a large surface is coarsened instead of dropped: the
    // grid stays visible at a spacing the canvas can paint in one frame.
    let mut spacing = spec.gap;
    let mut marks = mark_count(left, top, right, bottom, spacing);
    while marks > MAX_MARKS {
        spacing *= 1.5;
        marks = mark_count(left, top, right, bottom, spacing);
    }

    if !marks.is_finite() {
        return painter;
    }

    // The canvas paints packed colors, not the adaptive pair.
    let ink = if dark() {
        theme().border.dark
    } else {
        theme().border.light
    };

    // Sizes are flow points, but a mark never shrinks below a point on
    // screen: the zoom converts the floor back to flow points.
    let screen_min = 1.0 / zoom_value;
    let line = spec.size.max(screen_min);

    painter = painter
        .translate(pan_x, pan_y)
        .scale(zoom, zoom)
        .stroke_color(ink)
        .fill_color(ink)
        .line_width(points(line.min(2.0)));

    match spec.variant {
        BackgroundVariant::Dots => {
            let radius = points((spec.size / 2.0).max(screen_min / 2.0));
            let mut y = top;
            while y <= bottom {
                let mut x = left;
                while x <= right {
                    painter = painter.begin_path().arc(
                        points(x),
                        points(y),
                        radius,
                        Radians(0.0),
                        Radians(std::f32::consts::TAU),
                    );
                    painter = painter.fill();
                    x += spacing;
                }
                y += spacing;
            }
        }
        BackgroundVariant::Lines => {
            let mut x = left;
            while x <= right {
                painter = painter
                    .begin_path()
                    .move_to(points(x), points(top))
                    .line_to(points(x), points(bottom))
                    .stroke();
                x += spacing;
            }

            let mut y = top;
            while y <= bottom {
                painter = painter
                    .begin_path()
                    .move_to(points(left), points(y))
                    .line_to(points(right), points(y))
                    .stroke();
                y += spacing;
            }
        }
        BackgroundVariant::Cross => {
            let arm = (spec.size.max(1.0) / 2.0).max(screen_min / 2.0);
            let mut y = top;
            while y <= bottom {
                let mut x = left;
                while x <= right {
                    painter = painter
                        .begin_path()
                        .move_to(points(x - arm), points(y))
                        .line_to(points(x + arm), points(y))
                        .move_to(points(x), points(y - arm))
                        .line_to(points(x), points(y + arm))
                        .stroke();
                    x += spacing;
                }
                y += spacing;
            }
        }
    }

    painter
}

/// The most pattern marks one frame may draw. The worst default frame
/// (0.5 zoom, 900 × 600, gap 24, overscan) is well under this; a denser one
/// is coarsened until it fits.
const MAX_MARKS: f64 = 262_144.0;

/// The number of marks a grid with `spacing` fills the rectangle with.
fn mark_count(left: f64, top: f64, right: f64, bottom: f64, spacing: f64) -> f64 {
    if !spacing.is_finite() || spacing <= 0.0 {
        return f64::INFINITY;
    }

    let columns = ((right - left) / spacing).ceil();
    let rows = ((bottom - top) / spacing).ceil();

    if columns.is_finite() && rows.is_finite() {
        columns * rows
    } else {
        f64::INFINITY
    }
}

/// The renderer's canvas coordinates are `f32`.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "canvas coordinates are f32 points"
)]
fn points(value: f64) -> Points {
    Points(value as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_values_fall_back_to_the_defaults() {
        let spec = BackgroundSpec::resolve(
            BackgroundVariant::Lines,
            Some(f64::NAN),
            Some(-1.0),
            Some(Point {
                x: f64::INFINITY,
                y: 3.0,
            }),
        );

        assert_eq!(spec.gap, DEFAULT_GAP);
        assert_eq!(spec.size, DEFAULT_SIZE);
        assert_eq!(spec.offset, FlowPoint::default());
        assert_eq!(spec.variant, BackgroundVariant::Lines);
    }

    #[test]
    fn a_tiny_gap_grows_to_the_minimum() {
        let spec = BackgroundSpec::resolve(BackgroundVariant::Dots, Some(1.0), Some(2.0), None);

        assert_eq!(spec.gap, MIN_GAP);
        assert_eq!(spec.size, 2.0);
    }
}
