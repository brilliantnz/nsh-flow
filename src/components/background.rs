//! `NshFlowBackground`: the canvas grid behind every edge and node.

/// The grid as a fragment shader.
pub(crate) mod shader;

use nsh_base::theme;
use nsh_core::element::{AnimatedNode, AnimatedValue, Color as Ink, Painter, Radians};
use nsh_core::prelude::*;

use super::registry::{register, unregister};

use crate::components::flow_view::NshFlowViewScope;
use crate::components::flow_view::paint::{TransformOrder, live_transform};
use crate::components::geom::{bounds_of, points};
use crate::components::tokens;
use crate::core::viewport::{Point, Rect};

/// The pattern a [`NshFlowBackground`] paints.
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

/// The props of [`NshFlowBackground`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct NshFlowBackgroundProps {
    /// The pattern (default: dots).
    #[prop(default)]
    pub variant: Prop<BackgroundVariant>,

    /// Flow points between pattern origins (default: 24; at least 4).
    pub gap: Prop<Option<f64>>,

    /// The pattern's size in flow points: dot diameter, line width, or cross
    /// arm (default: 3, or 4 for crosses; positive, at most 64).
    pub size: Prop<Option<f64>>,

    /// The pattern's flow-space shift (default: none).
    pub offset: Prop<Option<Point>>,

    /// The pattern's ink, as a CSS color; the `border` role when unset.
    pub color: Prop<Option<String>>,

    /// The fill behind the pattern, as a CSS color; none when unset.
    pub bg_color: Prop<Option<String>>,
}

/// The grid defaults a theme's tokens set, used when a prop is absent.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct GridTokens {
    /// The pattern gap, in flow points.
    pub(crate) gap: Option<f64>,

    /// The pattern mark size, in flow points.
    pub(crate) size: Option<f64>,
}

/// What the canvas paints behind the graph, registered by a mounted
/// [`NshFlowBackground`].
///
/// Only [`BackgroundSpec::resolve`] builds one, so the values the painter
/// reads are always usable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BackgroundSpec {
    /// The pattern.
    variant: BackgroundVariant,

    /// Flow points between origins.
    gap: f64,

    /// The pattern's size in flow points.
    size: f64,

    /// The pattern's flow-space shift.
    offset: Point,

    /// The pattern's ink, when the app names one.
    color: Option<Ink>,

    /// The fill behind the pattern, when the app names one.
    bg: Option<Ink>,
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
        color: Option<&str>,
        bg: Option<&str>,
        tokens: GridTokens,
    ) -> Self {
        let default_gap = tokens
            .gap
            .filter(|gap| gap.is_finite() && *gap > 0.0)
            .unwrap_or(DEFAULT_GAP);
        let gap = match gap {
            Some(gap) if gap.is_finite() && gap > 0.0 => gap.max(MIN_GAP),
            _ => default_gap,
        };
        // `nshf-grid-size` is the dot/line size; a cross keeps its own arm
        // default, because a size meant for a one-point dot collapses its
        // arms into a dot. An explicit `size` prop still wins for every
        // variant.
        let token_size = tokens.size.filter(|size| size.is_finite() && *size > 0.0);
        let default_size = match variant {
            BackgroundVariant::Cross => DEFAULT_CROSS_SIZE,
            _ => token_size.unwrap_or(DEFAULT_SIZE),
        };
        let size = size
            .filter(|size| size.is_finite() && *size > 0.0)
            .map_or(default_size, |size| size.min(MAX_SIZE));
        let offset = offset.map_or_else(Point::default, |offset| {
            if offset.x.is_finite() && offset.y.is_finite() {
                Point {
                    x: offset.x,
                    y: offset.y,
                }
            } else {
                Point::default()
            }
        });
        let color = color.and_then(Ink::parse);
        let bg = bg.and_then(Ink::parse);

        Self {
            variant,
            gap,
            size,
            offset,
            color,
            bg,
        }
    }

    /// The pattern.
    pub(crate) fn variant(self) -> BackgroundVariant {
        self.variant
    }

    /// Flow points between origins.
    pub(crate) fn gap(self) -> f64 {
        self.gap
    }

    /// The pattern's size in flow points.
    pub(crate) fn size(self) -> f64 {
        self.size
    }

    /// The pattern's flow-space shift.
    pub(crate) fn offset(self) -> Point {
        self.offset
    }

    /// The pattern's ink, when the app names one.
    pub(crate) fn color(self) -> Option<Ink> {
        self.color
    }

    /// The fill behind the pattern, when the app names one.
    pub(crate) fn bg(self) -> Option<Ink> {
        self.bg
    }
}

/// The smallest flow gap the canvas draws; below it the pattern is so dense
/// that it reads as a fill and the loops grow without bound.
const MIN_GAP: f64 = 4.0;

/// The default gap, in flow points.
const DEFAULT_GAP: f64 = 24.0;

/// The reference's default pattern size, in flow points: the dot diameter and
/// the line thickness.
const DEFAULT_SIZE: f64 = 3.0;

/// The reference's default cross arm, in flow points.
const DEFAULT_CROSS_SIZE: f64 = 4.0;

/// The largest pattern size a request may set, in flow points: beyond it a
/// mark is larger than any node and its radius overflows the canvas's
/// coordinates.
const MAX_SIZE: f64 = 64.0;

/// The token a variant's ink reads first.
fn variant_token(variant: BackgroundVariant) -> &'static str {
    match variant {
        BackgroundVariant::Dots => tokens::BACKGROUND_DOTS,
        BackgroundVariant::Lines => tokens::BACKGROUND_LINES,
        BackgroundVariant::Cross => tokens::BACKGROUND_CROSS,
    }
}

/// The pattern's ink both paint paths share: the `color` prop when the app
/// names one, else the variant's token, else the general pattern token, else
/// the `border` role. An unparseable `color` prop behaves exactly like an
/// absent one (the tokens still apply).
pub(crate) fn resolved_pattern_ink(prop_ink: Option<Ink>, variant: BackgroundVariant) -> Hsla {
    match prop_ink {
        Some(ink) => Hsla::from(ink),
        None => color(tokens::chain_color(
            &[variant_token(variant), tokens::BACKGROUND_PATTERN],
            || theme().border,
        )),
    }
}

/// How much extra flow area the pattern covers beyond the visible rectangle,
/// in multiples of the viewport size on each side: a gesture moves the painted
/// pattern natively, and the padding keeps its edge out of view until the
/// gesture commits and the canvas repaints. Half a viewport per side is enough
/// for the commit boundary to land before an edge shows, and keeps the painted
/// area at four viewports instead of twenty-five.
const PATTERN_OVERSCAN: f64 = 0.5;

/// The canvas grid as a child of [`NshFlowView`](crate::NshFlowView).
///
/// It registers its pattern with the canvas it is inside and draws nothing
/// itself: the canvas paints the pattern behind the edges, following the
/// viewport natively. The most recently registered background wins, and a
/// background that unmounts takes only its own registration with it.
#[component]
pub fn NshFlowBackground(props: NshFlowBackgroundProps) -> impl IntoElement {
    let scope = use_context::<NshFlowViewScope>();
    let Some(scope) = scope else {
        return view().into_element();
    };

    let target = scope.background;
    let variant = props.variant;
    let gap = props.gap;
    let size = props.size;
    let offset = props.offset;
    let color = props.color;
    let bg = props.bg_color;

    effect(move || {
        let spec = BackgroundSpec::resolve(
            variant.get(),
            gap.get(),
            size.get(),
            offset.get(),
            color.get().as_deref(),
            bg.get().as_deref(),
            GridTokens {
                gap: tokens::number_opt(tokens::GRID_GAP),
                size: tokens::number_opt(tokens::GRID_SIZE),
            },
        );
        target.update(|registered| register(registered, &spec));

        // The registration belongs to this effect: a prop change or an unmount
        // takes it back, and a sibling's registration stays untouched.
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

/// Paints the grid in flow coordinates on `painter`, over `visible` (the
/// committed visible flow rectangle, padded by [`PATTERN_OVERSCAN`]).
///
/// The pattern is drawn as scene content, so the painted translation and
/// zoom move it without a per-frame callback.
#[expect(
    clippy::too_many_lines,
    reason = "one paint pass over the visible pattern is the clearest form"
)]
pub(crate) fn paint_background(
    mut painter: Painter,
    spec: BackgroundSpec,
    pan_x: &AnimatedValue,
    pan_y: &AnimatedValue,
    zoom: &AnimatedNode,
    visible: Rect,
    zoom_value: f64,
) -> Painter {
    if !visible.is_finite()
        || visible.width <= 0.0
        || visible.height <= 0.0
        || !zoom_value.is_finite()
        || zoom_value <= 0.0
    {
        return painter;
    }

    let ink = resolved_pattern_ink(spec.color(), spec.variant());
    let overscan_x = visible.width * PATTERN_OVERSCAN;
    let overscan_y = visible.height * PATTERN_OVERSCAN;
    let left = visible.x - overscan_x;
    let top = visible.y - overscan_y;
    let right = visible.x + visible.width + overscan_x;
    let bottom = visible.y + visible.height + overscan_y;

    if ![left, top, right, bottom]
        .iter()
        .all(|value| value.is_finite())
    {
        return painter;
    }

    // A dense request on a large surface is coarsened instead of dropped: the
    // grid stays visible at a spacing the canvas can paint in one frame.
    let Some(spacing) = fitted_spacing(
        left,
        top,
        right,
        bottom,
        spec.gap(),
        zoom_value,
        spec.variant(),
    ) else {
        return painter;
    };

    // The offset shifts the pattern's phase inside the window, not the
    // window: a large offset must not move the covered area off the canvas.
    let start_x = first_mark(left, spec.offset().x, spacing);
    let start_y = first_mark(top, spec.offset().y, spacing);
    let columns = axis_marks(start_x, right, spacing);
    let rows = axis_marks(start_y, bottom, spacing);

    // Sizes are flow points, but a mark never shrinks below a point on
    // screen: the zoom converts the floor back to flow points. The thickness
    // follows the shader's model: a line draws one point thinner than a dot,
    // a cross's arms stay thin.
    let screen_min = 1.0 / zoom_value;
    let thickness = match spec.variant() {
        BackgroundVariant::Dots => spec.size(),
        BackgroundVariant::Lines => (spec.size() - 1.0).max(1.0),
        BackgroundVariant::Cross => spec.size().min(2.0),
    };
    let line = thickness.max(screen_min);
    // A cross arm keeps two screen points so it never reads as a dot.
    let arm_floor = 2.0 / zoom_value;
    // A dot keeps two and a half screen points, so it stays legible when the
    // view zooms out.
    let dot_floor = 2.5 / zoom_value;

    // Scale first, then the pan over the zoom, as in `live_transform`:
    // the auto-pan and gesture terms ride the wrapper's bound translation,
    // so the painter carries only the committed pan (`pan_x` / `pan_y`
    // nodes). `zoom` is the display zoom, clamped to the mount-time zoom
    // limits, which are always strictly positive, so the divisor is
    // always positive.
    painter = live_transform(
        painter,
        pan_x.node(),
        pan_y.node(),
        zoom,
        TransformOrder::ScaleFirst,
    );

    // The fill shares the pattern's flow-space transform and covers the same
    // overscanned area, so a gesture never reveals the canvas through it.
    if let Some(bg) = spec.bg() {
        painter = painter
            .fill_color(bg)
            .begin_path()
            .rect(bounds_of(left, top, right - left, bottom - top))
            .fill();
    }

    painter = painter
        .stroke_color(ink)
        .fill_color(ink)
        .line_width(points(line.min(2.0)));

    match spec.variant() {
        BackgroundVariant::Dots => {
            let radius_value = (spec.size() / 2.0).max(dot_floor / 2.0);
            let radius = points(radius_value);

            // One path holds every dot and one fill paints them all: the
            // per-dot begin/fill pair was the frame's dominant cost. Each dot
            // restarts with `move_to` at its own arc start, because an `arc`
            // otherwise joins the previous subpath with a straight line and
            // the fill would cover the connectors' area.
            painter = painter.begin_path();

            for row in 0..=rows {
                let y = start_y + f64::from(row) * spacing;

                for column in 0..=columns {
                    let x = start_x + f64::from(column) * spacing;

                    painter = painter.move_to(points(x + radius_value), points(y)).arc(
                        points(x),
                        points(y),
                        radius,
                        Radians(0.0),
                        Radians(std::f32::consts::TAU),
                    );
                }
            }

            painter = painter.fill();
        }
        BackgroundVariant::Lines => {
            // One path holds every line and one stroke paints them all.
            painter = painter.begin_path();

            for column in 0..=columns {
                let x = start_x + f64::from(column) * spacing;

                painter = painter
                    .move_to(points(x), points(top))
                    .line_to(points(x), points(bottom));
            }

            for row in 0..=rows {
                let y = start_y + f64::from(row) * spacing;

                painter = painter
                    .move_to(points(left), points(y))
                    .line_to(points(right), points(y));
            }

            painter = painter.stroke();
        }
        BackgroundVariant::Cross => {
            let arm = ((spec.size().max(1.0) / 2.0).max(screen_min / 2.0)).max(arm_floor);

            // One path holds every cross's two arms and one stroke paints them.
            painter = painter.begin_path();

            for row in 0..=rows {
                let y = start_y + f64::from(row) * spacing;

                for column in 0..=columns {
                    let x = start_x + f64::from(column) * spacing;

                    painter = painter
                        .move_to(points(x - arm), points(y))
                        .line_to(points(x + arm), points(y))
                        .move_to(points(x), points(y - arm))
                        .line_to(points(x), points(y + arm));
                }
            }

            painter = painter.stroke();
        }
    }

    painter
}

/// The most pattern marks one frame may draw, the backstop for an unusually
/// large surface: a spacing that still overflows it is coarsened further. The
/// worst default frame (0.5 zoom, 900 × 600, gap 24, half-viewport overscan)
/// is well under this.
const MAX_MARKS: f64 = 262_144.0;

/// The smallest gap the pattern keeps on screen, in screen points.
///
/// This floor, not [`MAX_MARKS`], is what normally bounds a frame: doubling to
/// it makes the mark count `(width / floor) * (height / floor)` at every zoom.
/// Eight points is a deliberate trade — twice the fidelity floor of four, with
/// roughly a quarter of the marks per frame (about 22k instead of 135k on a
/// 900 × 600 canvas with the default gap), which is what keeps a zoom tick off
/// the frame budget. Lower it only with a bench showing the frame still fits.
const MIN_SCREEN_GAP: f64 = 8.0;

/// How much one coarsening step grows the spacing. Doubling keeps the coarser
/// origins a subset of the finer grid, so a dense pattern thins in place.
const COARSEN_STEP: f64 = 2.0;

/// How many coarsening steps one frame may take before it drops the pattern.
const MAX_COARSEN: u32 = 32;

/// The spacing the pattern is painted at: `gap`, doubled until one screen step
/// is at least [`MIN_SCREEN_GAP`] and one frame stays within [`MAX_MARKS`].
///
/// Flooring the *screen* gap is what bounds a frame's cost at every zoom: the
/// mark count becomes `(width / screen_gap) * (height / screen_gap)`, so
/// zooming out coarsens the grid instead of growing the loops. `None` when
/// `gap` or `zoom` is unusable or no spacing fits.
fn fitted_spacing(
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    gap: f64,
    zoom: f64,
    variant: BackgroundVariant,
) -> Option<f64> {
    if !gap.is_finite() || gap <= 0.0 || !zoom.is_finite() || zoom <= 0.0 {
        return None;
    }

    let mut spacing = gap;

    for _ in 0..MAX_COARSEN {
        if !spacing.is_finite() {
            return None;
        }

        let screen_gap = spacing * zoom;
        if screen_gap >= MIN_SCREEN_GAP
            && mark_count(left, top, right, bottom, spacing, variant) <= MAX_MARKS
        {
            return Some(spacing);
        }

        spacing *= COARSEN_STEP;
    }

    None
}

/// The number of marks a grid with `spacing` fills the rectangle with.
fn mark_count(
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    spacing: f64,
    variant: BackgroundVariant,
) -> f64 {
    if !spacing.is_finite() || spacing <= 0.0 {
        return f64::INFINITY;
    }

    let columns = ((right - left) / spacing).ceil() + 1.0;
    let rows = ((bottom - top) / spacing).ceil() + 1.0;

    if !columns.is_finite() || !rows.is_finite() {
        return f64::INFINITY;
    }

    match variant {
        BackgroundVariant::Lines => columns + rows,
        BackgroundVariant::Dots | BackgroundVariant::Cross => columns * rows,
    }
}

/// The first pattern origin at or after `start` that keeps `offset`'s phase,
/// so the pattern shifts instead of the window that covers it.
fn first_mark(start: f64, offset: f64, spacing: f64) -> f64 {
    let phase = offset.rem_euclid(spacing);
    if !phase.is_finite() {
        return start;
    }

    let shift = (phase - start).rem_euclid(spacing);
    if shift.is_finite() {
        start + shift
    } else {
        start
    }
}

/// How many steps of `spacing` fit between `start` and `end`, capped so a
/// paint loop cannot run away.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the count is clamped to 0..=MAX_MARKS before the cast"
)]
fn axis_marks(start: f64, end: f64, spacing: f64) -> u32 {
    let steps = ((end - start) / spacing).ceil();
    if !steps.is_finite() || steps < 0.0 {
        return 0;
    }

    steps.min(MAX_MARKS) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(
        variant: BackgroundVariant,
        gap: Option<f64>,
        size: Option<f64>,
        offset: Option<Point>,
    ) -> BackgroundSpec {
        BackgroundSpec::resolve(
            variant,
            gap,
            size,
            offset,
            None,
            None,
            GridTokens::default(),
        )
    }

    #[test]
    fn crosses_default_to_their_own_size() {
        let dots = spec(BackgroundVariant::Dots, None, None, None);
        let crosses = spec(BackgroundVariant::Cross, None, None, None);

        assert_eq!(dots.size(), DEFAULT_SIZE);
        assert_eq!(crosses.size(), DEFAULT_CROSS_SIZE);
        assert_eq!(
            spec(BackgroundVariant::Cross, None, Some(2.0), None).size(),
            2.0,
            "an explicit size still wins"
        );
    }

    #[test]
    fn a_grid_token_does_not_collapse_a_cross() {
        let tokens = GridTokens {
            gap: None,
            size: Some(1.0),
        };
        let dots = BackgroundSpec::resolve(
            BackgroundVariant::Dots,
            None,
            None,
            None,
            None,
            None,
            tokens,
        );
        let cross = BackgroundSpec::resolve(
            BackgroundVariant::Cross,
            None,
            None,
            None,
            None,
            None,
            tokens,
        );

        assert_eq!(dots.size(), 1.0, "a token sets the dot size");
        assert_eq!(
            cross.size(),
            DEFAULT_CROSS_SIZE,
            "a dot-sized token must not collapse the cross arms",
        );
    }

    #[test]
    fn colors_are_parsed_and_bad_ones_fall_back() {
        let named = BackgroundSpec::resolve(
            BackgroundVariant::Dots,
            None,
            None,
            None,
            Some("red"),
            Some("black"),
            GridTokens::default(),
        );
        assert!(named.color().is_some(), "a named color is read");
        assert!(named.bg().is_some(), "a CSS color is read");

        let bad = BackgroundSpec::resolve(
            BackgroundVariant::Dots,
            None,
            None,
            None,
            Some("not a color"),
            Some(""),
            GridTokens::default(),
        );
        assert_eq!(bad.color(), None, "an unreadable ink keeps the role");
        assert_eq!(bad.bg(), None, "an unreadable fill keeps the background");
    }

    #[test]
    fn invalid_values_fall_back_to_the_defaults() {
        let resolved = spec(
            BackgroundVariant::Lines,
            Some(f64::NAN),
            Some(-1.0),
            Some(Point {
                x: f64::INFINITY,
                y: 3.0,
            }),
        );

        assert_eq!(resolved.gap(), DEFAULT_GAP);
        assert_eq!(resolved.size(), DEFAULT_SIZE);
        assert_eq!(resolved.offset(), Point::default());
        assert_eq!(resolved.variant(), BackgroundVariant::Lines);
    }

    #[test]
    fn a_tiny_gap_grows_to_the_minimum() {
        let resolved = spec(BackgroundVariant::Dots, Some(1.0), Some(2.0), None);

        assert_eq!(resolved.gap(), MIN_GAP);
        assert_eq!(resolved.size(), 2.0);
    }

    #[test]
    fn an_oversized_pattern_is_capped() {
        let resolved = spec(BackgroundVariant::Dots, None, Some(1.0e308), None);

        assert_eq!(resolved.size(), MAX_SIZE, "the radius must stay finite");
    }

    #[test]
    fn an_unusable_spacing_has_no_mark_count() {
        for spacing in [0.0, -8.0, f64::NAN, f64::INFINITY] {
            assert!(
                mark_count(
                    -100.0,
                    -100.0,
                    100.0,
                    100.0,
                    spacing,
                    BackgroundVariant::Dots
                )
                .is_infinite(),
                "spacing {spacing} cannot be painted",
            );
        }
    }

    #[test]
    fn a_dense_frame_is_coarsened_until_it_fits() {
        // A 900 × 600 canvas at 0.25 zoom spans 3600 × 2400 flow points, and
        // the half-viewport overscan grows it to 2 × that area on each axis.
        let gap = 4.0;
        let zoom = 0.25;
        let spacing = fitted_spacing(
            -1800.0,
            -1200.0,
            5400.0,
            3600.0,
            gap,
            zoom,
            BackgroundVariant::Dots,
        )
        .expect("a dense frame must still leave a spacing to paint");

        assert!(spacing > gap, "the frame must coarsen");
        assert!(
            spacing * zoom >= MIN_SCREEN_GAP,
            "the coarsened grid must keep a screen gap of at least {MIN_SCREEN_GAP}",
        );
        assert!(
            mark_count(
                -1800.0,
                -1200.0,
                5400.0,
                3600.0,
                spacing,
                BackgroundVariant::Dots
            ) <= MAX_MARKS,
            "the coarsened frame must fit one frame",
        );
    }

    #[test]
    fn a_frame_below_the_screen_floor_is_not_coarsened() {
        // The default gap at 1× already sits above the screen floor.
        let spacing = fitted_spacing(
            -150.0,
            -100.0,
            1050.0,
            700.0,
            DEFAULT_GAP,
            1.0,
            BackgroundVariant::Dots,
        )
        .expect("the default frame leaves a spacing to paint");

        assert_eq!(spacing, DEFAULT_GAP, "a roomy frame keeps the gap");
    }

    #[test]
    fn a_marks_bound_holds_at_every_zoom() {
        // The whole point of flooring the screen gap: the count is constant
        // in the zoom, so zooming out cannot grow the loops.
        let gap = 4.0;
        let width = 900.0;
        let height = 600.0;

        for zoom in [0.1, 0.25, 0.5, 1.0, 2.0, 8.0] {
            let visible_w = width / zoom;
            let visible_h = height / zoom;
            let left = -visible_w * PATTERN_OVERSCAN;
            let top = -visible_h * PATTERN_OVERSCAN;
            let right = visible_w * (1.0 + PATTERN_OVERSCAN);
            let bottom = visible_h * (1.0 + PATTERN_OVERSCAN);
            let spacing =
                fitted_spacing(left, top, right, bottom, gap, zoom, BackgroundVariant::Dots)
                    .expect("every zoom leaves a spacing to paint");
            let columns = ((right - left) / spacing).ceil() + 1.0;
            let rows = ((bottom - top) / spacing).ceil() + 1.0;

            assert!(
                columns * rows <= MAX_MARKS,
                "zoom {zoom} must keep the marks under {MAX_MARKS}, got {}",
                columns * rows,
            );
            // The screen-space bound: a screen step of at least the floor.
            assert!(
                spacing * zoom >= MIN_SCREEN_GAP,
                "zoom {zoom} must keep a screen gap of at least {MIN_SCREEN_GAP}",
            );
        }
    }

    #[test]
    fn an_unusable_gap_drops_the_pattern() {
        let spacing = fitted_spacing(
            -100.0,
            -100.0,
            100.0,
            100.0,
            0.0,
            1.0,
            BackgroundVariant::Dots,
        );

        assert_eq!(spacing, None);
    }

    #[test]
    fn an_unusable_zoom_drops_the_pattern() {
        for zoom in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let spacing = fitted_spacing(
                -100.0,
                -100.0,
                100.0,
                100.0,
                20.0,
                zoom,
                BackgroundVariant::Dots,
            );

            assert_eq!(spacing, None, "zoom {zoom} cannot be painted");
        }
    }

    #[test]
    fn a_large_offset_keeps_the_pattern_inside_the_window() {
        let start = -100.0;
        let spacing = 24.0;
        let first = first_mark(start, 10_000.0, spacing);

        assert!(first >= start && first < start + spacing);
        assert_eq!(
            (10_000.0 - first).rem_euclid(spacing),
            0.0,
            "the first origin must sit on the offset's phase",
        );
    }

    #[test]
    fn a_second_background_survives_the_first_ones_removal() {
        let dots = spec(BackgroundVariant::Dots, None, None, None);
        let lines = spec(BackgroundVariant::Lines, None, None, None);
        let mut registered = Vec::new();

        register(&mut registered, &dots);
        register(&mut registered, &lines);
        assert_eq!(registered.last().copied(), Some(lines), "the newest wins");

        unregister(&mut registered, &dots);
        assert_eq!(
            registered.last().copied(),
            Some(lines),
            "removing a background must not clear a sibling's registration",
        );

        unregister(&mut registered, &lines);
        assert_eq!(registered.len(), 0);
    }

    #[test]
    fn each_variant_reads_its_own_pattern_token() {
        assert_eq!(
            variant_token(BackgroundVariant::Dots),
            tokens::BACKGROUND_DOTS
        );
        assert_eq!(
            variant_token(BackgroundVariant::Lines),
            tokens::BACKGROUND_LINES
        );
        assert_eq!(
            variant_token(BackgroundVariant::Cross),
            tokens::BACKGROUND_CROSS
        );
    }

    #[test]
    fn an_axis_count_is_capped() {
        let marks = axis_marks(0.0, 1.0e9, 1.0);

        assert!(f64::from(marks) <= MAX_MARKS);
    }
}
