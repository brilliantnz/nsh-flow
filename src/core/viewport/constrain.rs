//! Viewport constraining: keep the visible view inside a translate extent.
//!
//! This mirrors d3-zoom's default constrain: the visible view cannot leave
//! the extents, and an extent smaller than the view is centered inside it.

use super::{Rect, Viewport, is_positive_finite};
use crate::core::elements::Size;

/// Keeps `viewport` inside `translate_extent` (flow coordinates), the way
/// d3-zoom's default constrain does: the visible view cannot leave the
/// extents.
///
/// `view_size` is the canvas size in screen points. A missing extent, a view
/// that is not positive, a zoom that is not positive and finite, or a
/// non-finite viewport or extent leaves `viewport` unchanged.
///
/// When the visible view is narrower than the extent, it is centered inside
/// it; otherwise it is clamped against the nearest edge. The zoom is never
/// changed.
#[must_use]
#[expect(
    clippy::manual_midpoint,
    reason = "the reference computes (a + b) / 2; f64::midpoint can round differently"
)]
pub fn constrain_viewport(
    viewport: Viewport,
    view_size: Size,
    translate_extent: Option<Rect>,
) -> Viewport {
    let Some(extent) = translate_extent else {
        return viewport;
    };

    if !is_positive_finite(view_size.width) || !is_positive_finite(view_size.height) {
        return viewport;
    }

    if !viewport.x.is_finite() || !viewport.y.is_finite() {
        return viewport;
    }

    if !is_positive_finite(viewport.zoom) {
        return viewport;
    }

    if ![extent.x, extent.y, extent.width, extent.height]
        .iter()
        .all(|value| value.is_finite())
    {
        return viewport;
    }

    let zoom = viewport.zoom;

    // The translation each axis must add so the visible flow rectangle stays
    // inside the extent; `dx1 > dx0` means the view is narrower than the
    // extent, so the two edges can meet in the middle.
    let dx0 = (0.0 - viewport.x) / zoom - extent.x;
    let dx1 = (view_size.width - viewport.x) / zoom - (extent.x + extent.width);
    let dy0 = (0.0 - viewport.y) / zoom - extent.y;
    let dy1 = (view_size.height - viewport.y) / zoom - (extent.y + extent.height);

    let tx = if dx1 > dx0 {
        (dx0 + dx1) / 2.0
    } else {
        clamp_translation(dx0, dx1)
    };
    let ty = if dy1 > dy0 {
        (dy0 + dy1) / 2.0
    } else {
        clamp_translation(dy0, dy1)
    };

    Viewport {
        x: viewport.x + tx * zoom,
        y: viewport.y + ty * zoom,
        zoom,
    }
}

/// d3-zoom's `Math.min(0, low) || Math.max(0, high)`: the low bound unless it
/// is zero (or would be, as `-0` is), in which case the high bound.
fn clamp_translation(low: f64, high: f64) -> f64 {
    let low = 0.0_f64.min(low);

    if low == 0.0 { 0.0_f64.max(high) } else { low }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixtures below were derived by running d3-zoom's default
    /// `constrain` on the same inputs.
    fn assert_viewport_close(got: Viewport, want: Viewport, context: &str) {
        assert!(
            (got.x - want.x).abs() < 1e-9
                && (got.y - want.y).abs() < 1e-9
                && (got.zoom - want.zoom).abs() < 1e-9,
            "{context}: got ({}, {}, {}), want ({}, {}, {})",
            got.x,
            got.y,
            got.zoom,
            want.x,
            want.y,
            want.zoom,
        );
    }

    fn view_size(width: f64, height: f64) -> Size {
        Size { width, height }
    }

    fn extent(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn constrain_viewport_leaves_an_inside_view_unchanged() {
        let viewport = Viewport {
            x: 100.0,
            y: 50.0,
            zoom: 1.0,
        };
        let got = constrain_viewport(
            viewport,
            view_size(800.0, 600.0),
            Some(extent(-200.0, -200.0, 1400.0, 1000.0)),
        );

        assert_viewport_close(got, viewport, "a view inside the extent must not move");
    }

    #[test]
    fn constrain_viewport_clamps_each_side_at_unit_zoom() {
        let te = extent(-200.0, -200.0, 1400.0, 1000.0);

        let past_left = constrain_viewport(
            Viewport {
                x: 500.0,
                y: 0.0,
                zoom: 1.0,
            },
            view_size(800.0, 600.0),
            Some(te),
        );
        assert_viewport_close(
            past_left,
            Viewport {
                x: 200.0,
                y: 0.0,
                zoom: 1.0,
            },
            "a view panned far past the left edge must clamp its left edge to the extent",
        );

        let past_right = constrain_viewport(
            Viewport {
                x: -1500.0,
                y: 0.0,
                zoom: 1.0,
            },
            view_size(800.0, 600.0),
            Some(te),
        );
        assert_viewport_close(
            past_right,
            Viewport {
                x: -400.0,
                y: 0.0,
                zoom: 1.0,
            },
            "a view panned far past the right edge must clamp its right edge to the extent",
        );

        let past_top = constrain_viewport(
            Viewport {
                x: 0.0,
                y: 500.0,
                zoom: 1.0,
            },
            view_size(800.0, 600.0),
            Some(te),
        );
        assert_viewport_close(
            past_top,
            Viewport {
                x: 0.0,
                y: 200.0,
                zoom: 1.0,
            },
            "a view panned far past the top edge must clamp its top edge to the extent",
        );

        let past_bottom = constrain_viewport(
            Viewport {
                x: 0.0,
                y: -1500.0,
                zoom: 1.0,
            },
            view_size(800.0, 600.0),
            Some(te),
        );
        assert_viewport_close(
            past_bottom,
            Viewport {
                x: 0.0,
                y: -200.0,
                zoom: 1.0,
            },
            "a view panned far past the bottom edge must clamp its bottom edge to the extent",
        );
    }

    #[test]
    fn constrain_viewport_clamps_at_zoom_two() {
        let got = constrain_viewport(
            Viewport {
                x: 1000.0,
                y: 800.0,
                zoom: 2.0,
            },
            view_size(800.0, 600.0),
            Some(extent(-200.0, -200.0, 1400.0, 1000.0)),
        );

        assert_viewport_close(
            got,
            Viewport {
                x: 400.0,
                y: 400.0,
                zoom: 2.0,
            },
            "the translation added must scale by the zoom",
        );
    }

    #[test]
    fn constrain_viewport_centers_an_extent_smaller_than_the_view() {
        let got = constrain_viewport(
            Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            },
            view_size(800.0, 600.0),
            Some(extent(100.0, 100.0, 200.0, 100.0)),
        );

        assert_viewport_close(
            got,
            Viewport {
                x: 200.0,
                y: 150.0,
                zoom: 1.0,
            },
            "an extent smaller than the view must be centered in it",
        );
    }

    #[test]
    fn constrain_viewport_returns_unchanged_without_a_usable_extent_or_view() {
        let viewport = Viewport {
            x: 5000.0,
            y: -5000.0,
            zoom: 1.5,
        };
        let te = Some(extent(-200.0, -200.0, 1400.0, 1000.0));

        assert_eq!(
            constrain_viewport(viewport, view_size(800.0, 600.0), None),
            viewport,
            "a missing extent must leave the viewport unchanged",
        );
        assert_eq!(
            constrain_viewport(viewport, view_size(0.0, 600.0), te),
            viewport,
            "a zero view width must leave the viewport unchanged",
        );
        assert_eq!(
            constrain_viewport(viewport, view_size(800.0, -1.0), te),
            viewport,
            "a negative view height must leave the viewport unchanged",
        );

        let nan_zoom = Viewport {
            x: 0.0,
            y: 0.0,
            zoom: f64::NAN,
        };
        let unchanged = constrain_viewport(nan_zoom, view_size(800.0, 600.0), te);
        assert!(
            unchanged.zoom.is_nan() && unchanged.x == 0.0 && unchanged.y == 0.0,
            "a NaN zoom must leave the viewport unchanged; got {unchanged:?}",
        );

        let nan_extent = Some(extent(f64::NAN, 0.0, 10.0, 10.0));
        assert_eq!(
            constrain_viewport(viewport, view_size(800.0, 600.0), nan_extent),
            viewport,
            "a NaN extent must leave the viewport unchanged",
        );
    }
}
