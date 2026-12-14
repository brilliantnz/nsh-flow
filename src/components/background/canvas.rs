//! The canvas fallback grid: the painted mark field behind the graph.
//!
//! `paint_background` records the pattern as scene content under the
//! live transform. `CachedGrid` retains one recording and replays it
//! while the live rectangle stays inside its field under the same baked
//! key (see `grid_frame_key`).

use nsh_core::element::{AnimatedNode, Painter, Radians};
use nsh_core::prelude::*;

use super::{BackgroundSpec, BackgroundVariant, resolved_pattern_ink, variant_thickness};
use crate::components::flow_view::paint::{TransformOrder, live_transform};
use crate::components::geom::{bounds_of, points};
use crate::core::viewport::Rect;

/// How much extra flow area the pattern covers beyond the visible rectangle,
/// in multiples of the viewport size on each side: a gesture moves the painted
/// pattern natively through the painter's animated transform, and the padding
/// keeps its edge out of view while the live rectangle stays inside the
/// recorded field; past the field the canvas re-records, recentered on the
/// live rectangle. Half a viewport per side lets a pan travel that far before
/// a re-record, and keeps the painted area at four viewports instead of
/// twenty-five.
const PATTERN_OVERSCAN: f64 = 0.5;

/// The smallest dot diameter kept on screen, in screen points: a dot never
/// shrinks below this however far the view zooms out. Paired location: the
/// `floor_size = 2.5` literal in `GRID_SOURCE`
/// (`src/components/background/shader.rs`), which floors the shader's dot
/// size the same way.
const DOT_FLOOR_SCREEN_POINTS: f64 = 2.5;

/// The smallest cross arm kept on screen, in screen points: below this a
/// cross stops reading as a plus and collapses toward a dot. Paired
/// location: the `max(half, 2.0)` literal in `GRID_SOURCE`
/// (`src/components/background/shader.rs`).
const CROSS_ARM_FLOOR_SCREEN_POINTS: f64 = 2.0;

/// The smallest mark extent kept on screen, in screen points: one screen
/// point. Floors the line thickness and the cross arm's inner half-arm
/// term in flow space. Paired location: the base `floor_size = 1.0`
/// literal in `GRID_SOURCE` (`src/components/background/shader.rs`).
const MIN_SCREEN_EXTENT: f64 = 1.0;

/// Paints the grid in flow coordinates on `painter`, over `visible` (the
/// visible flow rectangle, padded by [`PATTERN_OVERSCAN`]).
///
/// `pan_x` / `pan_y` are the total pan expressions the canvas follows: the
/// committed pan plus the auto-pan and gesture terms, as animated nodes, so
/// the painted translation and zoom move the pattern without a per-frame
/// callback — the same composition the edge canvases and the shader grid
/// carry. `zoom_value` is the zoom the recorded mark sizes and spacing fit
/// are computed at: the committed zoom in every current path — at rest and
/// during a pan, whose live viewport carries the pan-base zoom (geometry
/// follows the live pan rectangle; the fit zoom does not move with it).
/// Steps that write the committed viewport per tick or step (wheel,
/// per-step pinch) refresh the fits per tick/step; a platform-driven
/// pinch zoom moves the recording through the zoom slot and refreshes
/// the fits when the gesture settles.
#[expect(
    clippy::too_many_lines,
    reason = "one paint pass over the visible pattern is the clearest form"
)]
pub(crate) fn paint_background(
    mut painter: Painter,
    spec: BackgroundSpec,
    pan_x: &AnimatedNode,
    pan_y: &AnimatedNode,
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
    let field = overscanned_field(visible);
    let left = field.x;
    let top = field.y;
    let right = field.x + field.width;
    let bottom = field.y + field.height;

    if !field.is_finite() || !right.is_finite() || !bottom.is_finite() {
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
    let Some(line_width) = baked_line_width(spec.variant(), spec.size(), zoom_value) else {
        return painter;
    };
    // The flow extent a mark is baked at: a dot keeps two and a half screen
    // points of diameter and a cross arm keeps two screen points, so both
    // stay legible when the view zooms out (see `floor_extent`).
    let Some(extent) = floor_extent(spec.variant(), spec.size(), zoom_value) else {
        return painter;
    };

    // Scale first, then the pan over the zoom, as in `live_transform`. The
    // pan nodes already carry the committed pan plus the auto-pan and
    // gesture terms, so the platform moves this recording with the gesture
    // without replaying the closure. `zoom` is the display zoom, clamped
    // to the mount-time zoom limits, which are always strictly positive,
    // so the divisor is always positive.
    painter = live_transform(painter, pan_x, pan_y, zoom, TransformOrder::ScaleFirst);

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
        .line_width(points(line_width));

    match spec.variant() {
        BackgroundVariant::Dots => {
            let radius_value = extent;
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
            let arm = extent;

            // One path holds every cross's two arms and one stroke paints them.
            // The arms end flat (the default butt cap): the cross is a flat
            // plus whose tip sits exactly at `arm`, matching the shader's
            // box-distance arms — no rounded cap bulging past the arm.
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

/// The flow rectangle the pattern covers for `visible`: the visible
/// rectangle padded by [`PATTERN_OVERSCAN`] on every side.
pub(crate) fn overscanned_field(visible: Rect) -> Rect {
    let overscan_x = visible.width * PATTERN_OVERSCAN;
    let overscan_y = visible.height * PATTERN_OVERSCAN;

    Rect {
        x: visible.x - overscan_x,
        y: visible.y - overscan_y,
        width: visible.width + overscan_x * 2.0,
        height: visible.height + overscan_y * 2.0,
    }
}

/// The flow extent one mark is baked at for `variant`: the dot radius, the
/// cross arm, or the line's floor extent, each floored in screen points at
/// `zoom` (a dot keeps 2.5 screen points, a cross arm 2, a line 1). This
/// is exactly the extent `paint_background` records, but it is only half
/// of a mark's baked size: the stroke width ([`baked_line_width`]) is the
/// other half. Together, equal extents and equal line widths mean
/// identical baked sizes — above the zoom where the flow sizes bind,
/// both are zoom-independent; below, both track the zoom exactly.
/// For `Lines` the painter never reads the extent (the stroke width is
/// its baked size); the line extent exists only as part of the frame
/// key, where a spurious difference can only cost an extra re-record.
/// `None` when `size` or `zoom` is unusable.
pub(crate) fn floor_extent(variant: BackgroundVariant, size: f64, zoom: f64) -> Option<f64> {
    if !size.is_finite() || !zoom.is_finite() || zoom <= 0.0 {
        return None;
    }

    Some(match variant {
        BackgroundVariant::Dots => (size / 2.0).max((DOT_FLOOR_SCREEN_POINTS / 2.0) / zoom),
        BackgroundVariant::Lines => variant_thickness(variant, size).max(MIN_SCREEN_EXTENT / zoom),
        BackgroundVariant::Cross => ((size.max(1.0) / 2.0).max((MIN_SCREEN_EXTENT / 2.0) / zoom))
            .max(CROSS_ARM_FLOOR_SCREEN_POINTS / zoom),
    })
}

/// The stroke width one frame is baked at for `variant`, in flow points:
/// the per-variant thickness (a line draws one point thinner than a dot,
/// a cross's arms stay thin) floored at one screen point, exactly as
/// `paint_background` records it and as the shader floors it in screen
/// space (`floor_size` in the WGSL). The floor is applied last, in
/// screen points converted back to flow points: at a zoom below 0.5 the
/// baked width therefore exceeds the two-flow-point thickness cap, so
/// the mark still paints a full screen point wide instead of the
/// subpixel hairline a flow-space clamp would leave. Equality of two
/// widths means the recorded stroke is identical. `None` when `size` or
/// `zoom` is unusable, matching the cases where the painter draws
/// nothing.
pub(crate) fn baked_line_width(variant: BackgroundVariant, size: f64, zoom: f64) -> Option<f64> {
    if !size.is_finite() || !zoom.is_finite() || zoom <= 0.0 {
        return None;
    }

    Some(variant_thickness(variant, size).max(MIN_SCREEN_EXTENT / zoom))
}

/// Whether the recorded `field` still covers the whole `visible` rectangle,
/// edges included. Marks are absolute flow points, so a field that
/// contains the live rectangle paints every mark the live rectangle
/// shows; the pattern's phase does not depend on the field's origin.
pub(crate) fn field_contains(field: Rect, visible: Rect) -> bool {
    let field_right = field.x + field.width;
    let field_bottom = field.y + field.height;
    let visible_right = visible.x + visible.width;
    let visible_bottom = visible.y + visible.height;

    field.is_finite()
        && visible.is_finite()
        && field_right.is_finite()
        && field_bottom.is_finite()
        && visible_right.is_finite()
        && visible_bottom.is_finite()
        && field.x <= visible.x
        && field.y <= visible.y
        && visible_right <= field_right
        && visible_bottom <= field_bottom
}

/// What a recorded grid frame was baked for: its ink, its fitted spacing,
/// its mark extent, and its baked stroke width. A replay whose key
/// differs in any field would paint different marks, so the canvas
/// re-records instead of reusing. The key is conservative: `extent` is
/// unused by `Lines` and `line_width` by `Dots`, so a zoom step may
/// re-record once more than strictly needed rather than risk a stale
/// replay.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GridFrameKey {
    ink: Hsla,
    spacing: f64,
    extent: f64,
    line_width: f64,
}

/// The key of the frame `visible` at `zoom_value` needs, or `None` when
/// there is no frame to record (an unusable rectangle, zoom, or spacing),
/// matching the cases where `paint_background` draws nothing.
pub(crate) fn grid_frame_key(
    spec: BackgroundSpec,
    visible: Rect,
    zoom_value: f64,
) -> Option<GridFrameKey> {
    if !visible.is_finite()
        || visible.width <= 0.0
        || visible.height <= 0.0
        || !zoom_value.is_finite()
        || zoom_value <= 0.0
    {
        return None;
    }

    let field = overscanned_field(visible);

    if !field.is_finite()
        || !(field.x + field.width).is_finite()
        || !(field.y + field.height).is_finite()
    {
        return None;
    }

    let spacing = fitted_spacing(
        field.x,
        field.y,
        field.x + field.width,
        field.y + field.height,
        spec.gap(),
        zoom_value,
        spec.variant(),
    )?;
    let extent = floor_extent(spec.variant(), spec.size(), zoom_value)?;
    let line_width = baked_line_width(spec.variant(), spec.size(), zoom_value)?;

    Some(GridFrameKey {
        ink: resolved_pattern_ink(spec.color(), spec.variant()),
        spacing,
        extent,
        line_width,
    })
}

/// A recorded grid frame, retained and replayed while it still covers
/// the live rectangle.
///
/// The painter offers no replay-without-clone: a retained frame is
/// reused by cloning its recorded `Painter`, whose animated slots keep
/// following the live transform. Cloning was measured cheaper than
/// rebuilding the per-mark paths (the dense worst frame records in about
/// a millisecond and clones in about a third of that), and a hit is the
/// common case mid-pan: pan frames at a constant zoom replay until the
/// live rectangle leaves the recorded field. The key is exact — spacing,
/// mark extent and line width must match bit for bit — so a zoom whose
/// screen floors bind re-records rather than replaying stale sizes,
/// while a zoom above every floor replays because the baked sizes there
/// do not depend on the zoom. The canvas stores one frame beside its
/// layer; a miss records fresh and replaces it.
#[derive(Debug, Clone)]
pub(crate) struct CachedGrid {
    spec: BackgroundSpec,
    key: GridFrameKey,
    field: Rect,
    recorded: Painter,
}

impl CachedGrid {
    /// The retained frame for `visible` painted under `key`.
    pub(crate) fn new(
        spec: BackgroundSpec,
        key: GridFrameKey,
        visible: Rect,
        painter: Painter,
    ) -> Self {
        Self {
            spec,
            key,
            field: overscanned_field(visible),
            recorded: painter,
        }
    }

    /// Whether this frame paints exactly what `spec` at `key` needs over
    /// `visible`: same spec and baked key, and the recorded field still
    /// contains the live rectangle.
    pub(crate) fn hits(&self, spec: BackgroundSpec, key: GridFrameKey, visible: Rect) -> bool {
        self.spec == spec && self.key == key && field_contains(self.field, visible)
    }

    /// The recorded frame, ready to replay.
    pub(crate) fn recorded(&self) -> Painter {
        self.recorded.clone()
    }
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

    use super::super::{BackgroundSpec, DEFAULT_GAP, GridTokens};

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
    fn an_axis_count_is_capped() {
        let marks = axis_marks(0.0, 1.0e9, 1.0);

        assert!(f64::from(marks) <= MAX_MARKS);
    }

    #[test]
    fn overscanned_field_pads_half_a_viewport_per_side() {
        let visible = Rect {
            x: 100.0,
            y: -50.0,
            width: 900.0,
            height: 600.0,
        };

        assert_eq!(
            overscanned_field(visible),
            Rect {
                x: 100.0 - 450.0,
                y: -50.0 - 300.0,
                width: 1800.0,
                height: 1200.0,
            },
            "the recorded field is the visible rectangle plus half a viewport per side",
        );
    }

    #[test]
    fn field_contains_holds_at_its_edges_and_fails_beyond_them() {
        let field_rect = Rect {
            x: -450.0,
            y: -300.0,
            width: 1800.0,
            height: 1200.0,
        };
        let inside = Rect {
            x: -450.0,
            y: -300.0,
            width: 1800.0,
            height: 1200.0,
        };
        let past_right = Rect {
            x: -449.0,
            y: -300.0,
            width: 1800.0,
            height: 1200.0,
        };
        let past_top = Rect {
            x: -450.0,
            y: -301.0,
            width: 1800.0,
            height: 1200.0,
        };

        assert!(
            field_contains(field_rect, inside),
            "the field contains itself"
        );
        assert!(
            !field_contains(field_rect, past_right),
            "one point past the right edge leaves the field",
        );
        assert!(
            !field_contains(field_rect, past_top),
            "one point past the top edge leaves the field",
        );
        assert!(
            !field_contains(
                field_rect,
                Rect {
                    x: f64::NAN,
                    ..inside
                },
            ),
            "a non-finite rectangle is never contained",
        );
        assert!(
            !field_contains(
                Rect {
                    x: 1.7e308,
                    y: 0.0,
                    width: 2.0e307,
                    height: 10.0,
                },
                inside,
            ),
            "a field whose far edge overflows to infinity contains nothing",
        );
    }

    #[test]
    fn floor_extent_binds_only_below_its_zoom_threshold() {
        // Dots size 3: radius 1.5 flow points, or the 2.5-screen-point
        // diameter floor (1.25 flow points at zoom 1) when that is larger.
        assert_eq!(
            floor_extent(BackgroundVariant::Dots, 3.0, 1.0),
            Some(1.5),
            "at zoom 1 the flow size binds",
        );
        assert_eq!(
            floor_extent(BackgroundVariant::Dots, 3.0, 2.0),
            Some(1.5),
            "above the floor the extent does not depend on the zoom",
        );
        assert_eq!(
            floor_extent(BackgroundVariant::Dots, 3.0, 0.25),
            Some(5.0),
            "zoomed out the screen floor binds: 1.25 / 0.25",
        );

        // Lines size 3: thickness 2, floored at one screen point.
        assert_eq!(floor_extent(BackgroundVariant::Lines, 3.0, 1.0), Some(2.0));
        assert_eq!(floor_extent(BackgroundVariant::Lines, 3.0, 0.25), Some(4.0));

        // Crosses size 4: arm 2, floored at two screen points.
        assert_eq!(floor_extent(BackgroundVariant::Cross, 4.0, 1.0), Some(2.0));
        assert_eq!(floor_extent(BackgroundVariant::Cross, 4.0, 2.0), Some(2.0));
        assert_eq!(floor_extent(BackgroundVariant::Cross, 4.0, 0.5), Some(4.0));
    }

    #[test]
    fn shader_cross_arm_matches_the_canvas_arm() {
        // The shader floors its box arm at max(arm, half, two screen
        // points); the canvas butt-capped arm ends at its extent. The
        // two must agree at every size/zoom, or the same cross would
        // render at different lengths per path.
        for size in [0.5, 1.0, 2.0, 4.0, 10.0, 64.0] {
            for zoom in [0.1, 0.25, 0.5, 1.0, 2.0, 8.0, 16.0] {
                let arm = floor_extent(BackgroundVariant::Cross, size, zoom)
                    .expect("usable size and zoom have an extent");
                let half = baked_line_width(BackgroundVariant::Cross, size, zoom)
                    .expect("usable size and zoom have a width")
                    / 2.0;
                let shader_arm = arm.max(half).max(2.0 / zoom);

                assert_eq!(
                    shader_arm, arm,
                    "shader arm must equal canvas arm at size {size}, zoom {zoom}",
                );
            }
        }
    }

    #[test]
    fn floor_extent_rejects_unusable_inputs() {
        for zoom in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                floor_extent(BackgroundVariant::Dots, 3.0, zoom),
                None,
                "zoom {zoom} has no extent",
            );
        }

        assert_eq!(floor_extent(BackgroundVariant::Dots, f64::NAN, 1.0), None);
    }

    #[test]
    fn grid_frame_key_is_stable_above_the_floors_and_tracks_them_below() {
        // An explicit ink, so the key never reads the ambient theme.
        let resolved = BackgroundSpec::resolve(
            BackgroundVariant::Dots,
            None,
            None,
            None,
            Some("red"),
            None,
            GridTokens::default(),
        );
        // The rectangle a 900x600 screen shows at each zoom, as
        // `visible_flow_rect` produces it for a pan at the origin.
        let screen_at = |zoom: f64| Rect {
            x: 0.0,
            y: 0.0,
            width: 900.0 / zoom,
            height: 600.0 / zoom,
        };

        let at_one = grid_frame_key(resolved, screen_at(1.0), 1.0).expect("zoom 1 records a frame");
        let at_two = grid_frame_key(resolved, screen_at(2.0), 2.0).expect("zoom 2 records a frame");
        let zoomed_out =
            grid_frame_key(resolved, screen_at(0.25), 0.25).expect("zoom 0.25 records a frame");

        assert_eq!(
            at_one, at_two,
            "above every floor the baked frame is zoom-independent, so it replays",
        );
        assert_ne!(
            at_one, zoomed_out,
            "below the floors the spacing and extent change, so the frame re-records",
        );
        assert_eq!(
            grid_frame_key(
                resolved,
                Rect {
                    width: 0.0,
                    ..screen_at(1.0)
                },
                1.0,
            ),
            None,
            "an empty rectangle records no frame",
        );
        assert_eq!(
            grid_frame_key(resolved, screen_at(1.0), 0.0),
            None,
            "an unusable zoom records no frame",
        );

        // The stroke width is part of the key: a thin line's baked width
        // is floored by the zoom, so its key tracks the zoom below the
        // floor even where the painted width clamps at two points.
        let thin_line = BackgroundSpec::resolve(
            BackgroundVariant::Lines,
            None,
            Some(2.0),
            None,
            Some("red"),
            None,
            GridTokens::default(),
        );
        let line_at_one =
            grid_frame_key(thin_line, screen_at(1.0), 1.0).expect("zoom 1 records a frame");
        let line_zoomed_out =
            grid_frame_key(thin_line, screen_at(0.25), 0.25).expect("zoom 0.25 records a frame");

        assert_eq!(
            line_at_one.line_width, 1.0,
            "the thin line paints one point wide"
        );
        assert_eq!(
            line_zoomed_out.line_width, 4.0,
            "the screen floor widens it to one screen point (four flow points at zoom 0.25), as the shader floors it",
        );
        assert_ne!(
            line_at_one, line_zoomed_out,
            "a changed baked width re-records",
        );
    }

    #[test]
    fn grid_frame_key_rejects_a_field_that_overflows() {
        let resolved = BackgroundSpec::resolve(
            BackgroundVariant::Dots,
            None,
            None,
            None,
            Some("red"),
            None,
            GridTokens::default(),
        );

        // The field's own fields stay finite at this scale, but its far
        // edge does not: recording it would paint past the canvas's
        // coordinates, so there is no key (and the painter draws nothing).
        let overflowing = Rect {
            x: 1.7e308,
            y: 0.0,
            width: 2.0e307,
            height: 600.0,
        };

        assert_eq!(
            grid_frame_key(resolved, overflowing, 1.0),
            None,
            "a field whose far edge overflows records no frame",
        );
    }

    #[test]
    fn a_recorded_field_follows_a_pan_until_the_live_rect_leaves_it() {
        let resolved = BackgroundSpec::resolve(
            BackgroundVariant::Dots,
            None,
            None,
            None,
            Some("red"),
            None,
            GridTokens::default(),
        );
        let visible = Rect {
            x: 0.0,
            y: 0.0,
            width: 900.0,
            height: 600.0,
        };
        let key = grid_frame_key(resolved, visible, 1.0).expect("the committed frame records");
        let retained = CachedGrid::new(resolved, key, visible, Painter::new());

        // A live rectangle panned partway across the drag: still inside
        // the recorded field (half a viewport of overscan per side), so
        // the retained frame replays and follows the gesture natively.
        let mid_drag = Rect {
            x: 400.0,
            y: -250.0,
            ..visible
        };
        assert!(
            retained.hits(resolved, key, mid_drag),
            "a pan inside the field replays the recorded frame",
        );

        // Exactly at the field edge the live rectangle is still covered;
        // one point past it the canvas must re-record, recentered live.
        let at_edge = Rect {
            x: 450.0,
            y: -300.0,
            ..visible
        };
        let past_edge = Rect {
            x: 451.0,
            y: -300.0,
            ..visible
        };
        assert!(retained.hits(resolved, key, at_edge), "the edge is covered");
        assert!(
            !retained.hits(resolved, key, past_edge),
            "past the field the frame re-records on the live rectangle",
        );

        // A different baked key or spec never replays, even inside.
        let zoomed_out_key =
            grid_frame_key(resolved, visible, 0.25).expect("the zoomed-out frame records");
        assert!(
            !retained.hits(resolved, zoomed_out_key, mid_drag),
            "a different spacing/extent/line-width key re-records",
        );

        let other_spec = BackgroundSpec::resolve(
            BackgroundVariant::Dots,
            Some(20.0),
            None,
            None,
            Some("red"),
            None,
            GridTokens::default(),
        );
        assert!(
            !retained.hits(other_spec, key, mid_drag),
            "a different spec re-records",
        );
    }
}
