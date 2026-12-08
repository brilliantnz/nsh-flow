//! Handle-mapping helpers behind the connection context.
//!
//! Registry keys, kind tags, side conversions, and the measured box of a
//! handle on its node's side, shared by `NshFlowView` and `NshFlowHandle`.

use crate::bridge::{HandleSide, HandleType};
use crate::core::edges::FlowPosition;
use crate::core::hit::HandleKind;
use crate::core::viewport::Rect;

/// The diameter of a handle dot in flow points.
pub(crate) const HANDLE_DOT: f64 = 6.0;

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

/// The core handle kind of a bridge [`HandleType`].
pub(crate) fn core_kind(kind: HandleType) -> HandleKind {
    match kind {
        HandleType::Source => HandleKind::Source,
        HandleType::Target => HandleKind::Target,
    }
}

/// The bridge handle kind of a core [`HandleKind`].
pub(crate) fn bridge_kind(kind: HandleKind) -> HandleType {
    match kind {
        HandleKind::Source => HandleType::Source,
        HandleKind::Target => HandleType::Target,
    }
}

/// The core node side of a bridge [`HandleSide`].
pub(crate) fn core_side(side: HandleSide) -> FlowPosition {
    match side {
        HandleSide::Left => FlowPosition::Left,
        HandleSide::Right => FlowPosition::Right,
        HandleSide::Top => FlowPosition::Top,
        HandleSide::Bottom => FlowPosition::Bottom,
    }
}

/// The box of a handle anchored at its node's side, moved `offset` flow points
/// along that side from the midpoint.
pub(crate) fn handle_rect(bounds: Rect, side: FlowPosition, offset: f64) -> Rect {
    let half = HANDLE_DOT * 0.5;
    let offset = if offset.is_finite() { offset } else { 0.0 };
    let (x, y) = match side {
        FlowPosition::Left => (bounds.x, bounds.y + bounds.height * 0.5 + offset),
        FlowPosition::Right => (
            bounds.x + bounds.width,
            bounds.y + bounds.height * 0.5 + offset,
        ),
        FlowPosition::Top => (bounds.x + bounds.width * 0.5 + offset, bounds.y),
        FlowPosition::Bottom => (
            bounds.x + bounds.width * 0.5 + offset,
            bounds.y + bounds.height,
        ),
    };

    Rect {
        x: x - half,
        y: y - half,
        width: HANDLE_DOT,
        height: HANDLE_DOT,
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
            handle_rect(bounds, FlowPosition::Right, 20.0),
            Rect {
                x: 157.0,
                y: 65.0,
                width: HANDLE_DOT,
                height: HANDLE_DOT,
            },
            "a right handle offset 20 sits 20 points down from the midpoint",
        );
        assert_eq!(
            handle_rect(bounds, FlowPosition::Left, -10.0),
            Rect {
                x: 7.0,
                y: 35.0,
                width: HANDLE_DOT,
                height: HANDLE_DOT,
            },
            "a negative offset moves a left handle up",
        );
        assert_eq!(
            handle_rect(bounds, FlowPosition::Bottom, 30.0),
            Rect {
                x: 112.0,
                y: 73.0,
                width: HANDLE_DOT,
                height: HANDLE_DOT,
            },
            "a bottom handle offset moves right",
        );
    }
}
