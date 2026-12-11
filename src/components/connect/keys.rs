//! Handle-mapping helpers behind the connection context.
//!
//! Registry keys, kind tags, side conversions, and the measured box of a
//! handle on its node's side, shared by `NshFlowView` and `NshFlowHandle`.

use crate::core::edges::FlowPosition;
use crate::core::hit::HandleKind;
use crate::core::viewport::Rect;

/// The diameter of a handle dot in flow points.
pub(crate) const HANDLE_DOT: f64 = 8.0;

/// The diameter of a ring-variant handle dot in flow points: the outer
/// diameter, the same visual footprint as the dot by design but
/// independently tunable.
pub(crate) const HANDLE_RING: f64 = 8.0;

/// How far a handle dot's hit area extends past the painted dot on every
/// side, in flow points, when neither the handle's `hit_slop` prop nor
/// the `nshf-handle-hit-slop` token sets it.
pub(crate) const DEFAULT_HANDLE_HIT_SLOP: f64 = 10.0;

/// The press tolerance around an accepted handle, in flow points: a pane
/// press within it of a handle's box counts as landing on that handle, so
/// it does not cancel an armed click-connection.
pub(crate) const HANDLE_CONNECTION_SLOP: f64 = 19.0;

/// The registry key of a handle.
pub(crate) fn handle_key(node: &str, kind: HandleKind, id: Option<&str>) -> String {
    format!(
        "{node}\u{1f}{}\u{1f}{}",
        kind_tag(kind),
        id.unwrap_or_default()
    )
}

/// A stable text form of the handle kind.
pub(crate) fn kind_tag(kind: HandleKind) -> &'static str {
    match kind {
        HandleKind::Source => "source",
        HandleKind::Target => "target",
    }
}

/// The box of a handle anchored at its node's side, moved `offset` flow points
/// along that side from the midpoint.
///
/// `requested_size` is the handle's diameter for its variant: the dot- or
/// ring-size token resolved by the caller. An unusable size keeps
/// [`HANDLE_DOT`] (the same built-in value as [`HANDLE_RING`]), so
/// registration can never stamp a degenerate box.
pub(crate) fn handle_rect(
    bounds: Rect,
    side: FlowPosition,
    offset: f64,
    requested_size: f64,
) -> Rect {
    let extent = if requested_size.is_finite() && requested_size > 0.0 {
        requested_size
    } else {
        HANDLE_DOT
    };
    let half = extent * 0.5;
    let offset = if offset.is_finite() { offset } else { 0.0 };

    let midpoint = bounds.side_midpoint(side);
    let (x, y) = match side {
        FlowPosition::Left | FlowPosition::Right => (midpoint.x, midpoint.y + offset),
        FlowPosition::Top | FlowPosition::Bottom => (midpoint.x + offset, midpoint.y),
    };

    Rect {
        x: x - half,
        y: y - half,
        width: extent,
        height: extent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_rect_moves_along_its_side_from_the_midpoint() {
        let bounds = Rect {
            x: 10.0,
            y: 20.0,
            width: 150.0,
            height: 56.0,
        };

        assert_eq!(
            handle_rect(bounds, FlowPosition::Right, 20.0, HANDLE_DOT),
            Rect {
                x: 156.0,
                y: 64.0,
                width: HANDLE_DOT,
                height: HANDLE_DOT,
            },
            "a right handle offset 20 sits 20 points down from the midpoint",
        );
        assert_eq!(
            handle_rect(bounds, FlowPosition::Left, -10.0, HANDLE_DOT),
            Rect {
                x: 6.0,
                y: 34.0,
                width: HANDLE_DOT,
                height: HANDLE_DOT,
            },
            "a negative offset moves a left handle up",
        );
        assert_eq!(
            handle_rect(bounds, FlowPosition::Bottom, 30.0, HANDLE_DOT),
            Rect {
                x: 111.0,
                y: 72.0,
                width: HANDLE_DOT,
                height: HANDLE_DOT,
            },
            "a bottom handle offset moves right",
        );
    }

    #[test]
    fn handle_rect_takes_the_callers_size_and_keeps_the_default_when_unusable() {
        let bounds = Rect {
            x: 10.0,
            y: 20.0,
            width: 150.0,
            height: 56.0,
        };

        assert_eq!(
            handle_rect(bounds, FlowPosition::Right, 0.0, 10.0),
            Rect {
                x: 155.0,
                y: 43.0,
                width: 10.0,
                height: 10.0,
            },
            "a 10-point dot centers on the side midpoint",
        );
        for size in [0.0, -4.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                handle_rect(bounds, FlowPosition::Right, 0.0, size).width,
                HANDLE_DOT,
                "size {size} keeps the default dot"
            );
        }
    }
}
