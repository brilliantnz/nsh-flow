//! The control boxes of a node resize.
//!
//! Handles, side lines, and test ids placed on a node box, plus the small
//! predicates and helpers the resize math and the canvas layer share.

use crate::bridge::{ResizeControlVariant, ResizePosition};
use crate::core::viewport::{Point, Rect};

use super::ResizeControlSpec;

/// The side of a corner handle, in flow points, when no token overrides it.
pub(crate) const DEFAULT_HANDLE_SIZE: f64 = 8.0;

/// The thickness of a side line, in flow points.
const LINE_WIDTH: f64 = 1.5;

/// The flow rectangle a control occupies on the node's box.
///
/// `handle_size` is the token-resolved handle side; a line ignores it and
/// keeps [`LINE_WIDTH`].
pub(crate) fn control_rect(bounds: Rect, control: ResizeControlSpec, handle_size: f64) -> Rect {
    match control.variant {
        ResizeControlVariant::Handle => handle_rect(bounds, control.position, handle_size),
        ResizeControlVariant::Line => line_rect(bounds, control.position),
    }
}

/// A handle's box: a square of `size`, centered on its corner or side.
///
/// An unusable size keeps [`DEFAULT_HANDLE_SIZE`].
fn handle_rect(bounds: Rect, position: ResizePosition, size: f64) -> Rect {
    let size = if size.is_finite() && size > 0.0 {
        size
    } else {
        DEFAULT_HANDLE_SIZE
    };
    let center = match position {
        ResizePosition::TopLeft => Point {
            x: bounds.x,
            y: bounds.y,
        },
        ResizePosition::TopRight => Point {
            x: bounds.x + bounds.width,
            y: bounds.y,
        },
        ResizePosition::BottomLeft => Point {
            x: bounds.x,
            y: bounds.y + bounds.height,
        },
        ResizePosition::BottomRight => Point {
            x: bounds.x + bounds.width,
            y: bounds.y + bounds.height,
        },
        ResizePosition::Top => Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y,
        },
        ResizePosition::Right => Point {
            x: bounds.x + bounds.width,
            y: bounds.y + bounds.height / 2.0,
        },
        ResizePosition::Bottom => Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y + bounds.height,
        },
        ResizePosition::Left => Point {
            x: bounds.x,
            y: bounds.y + bounds.height / 2.0,
        },
    };

    Rect {
        x: center.x - size / 2.0,
        y: center.y - size / 2.0,
        width: size,
        height: size,
    }
}

/// A line's box: `LINE_WIDTH` thick, flush with its side and spanning it.
fn line_rect(bounds: Rect, position: ResizePosition) -> Rect {
    let half = LINE_WIDTH / 2.0;

    match position {
        ResizePosition::Top => Rect {
            x: bounds.x,
            y: bounds.y - half,
            width: bounds.width,
            height: LINE_WIDTH,
        },
        ResizePosition::Right => Rect {
            x: bounds.x + bounds.width - half,
            y: bounds.y,
            width: LINE_WIDTH,
            height: bounds.height,
        },
        ResizePosition::Bottom => Rect {
            x: bounds.x,
            y: bounds.y + bounds.height - half,
            width: bounds.width,
            height: LINE_WIDTH,
        },
        ResizePosition::Left => Rect {
            x: bounds.x - half,
            y: bounds.y,
            width: LINE_WIDTH,
            height: bounds.height,
        },
        // A corner line would cover two sides; the control draws the side its
        // line is named for, matching the default position of a line.
        ResizePosition::TopLeft | ResizePosition::BottomLeft => {
            line_rect(bounds, ResizePosition::Left)
        }
        ResizePosition::TopRight | ResizePosition::BottomRight => {
            line_rect(bounds, ResizePosition::Right)
        }
    }
}

/// A control's test id: its node, variant and position.
pub(crate) fn control_test_id(node: &str, control: ResizeControlSpec) -> String {
    let variant = match control.variant {
        ResizeControlVariant::Handle => "handle",
        ResizeControlVariant::Line => "line",
    };

    let position = match control.position {
        ResizePosition::TopLeft => "top-left",
        ResizePosition::TopRight => "top-right",
        ResizePosition::BottomLeft => "bottom-left",
        ResizePosition::BottomRight => "bottom-right",
        ResizePosition::Top => "top",
        ResizePosition::Right => "right",
        ResizePosition::Bottom => "bottom",
        ResizePosition::Left => "left",
    };

    format!("resize-{node}-{variant}-{position}")
}

/// Whether a control drags the box's left edge.
pub(crate) fn moves_left(position: ResizePosition) -> bool {
    matches!(
        position,
        ResizePosition::Left | ResizePosition::TopLeft | ResizePosition::BottomLeft
    )
}

/// Whether a control drags the box's right edge.
pub(crate) fn moves_right(position: ResizePosition) -> bool {
    matches!(
        position,
        ResizePosition::Right | ResizePosition::TopRight | ResizePosition::BottomRight
    )
}

/// Whether a control drags the box's top edge.
pub(crate) fn moves_top(position: ResizePosition) -> bool {
    matches!(
        position,
        ResizePosition::Top | ResizePosition::TopLeft | ResizePosition::TopRight
    )
}

/// Whether a control drags the box's bottom edge.
pub(crate) fn moves_bottom(position: ResizePosition) -> bool {
    matches!(
        position,
        ResizePosition::Bottom | ResizePosition::BottomLeft | ResizePosition::BottomRight
    )
}

/// Whether a node box is finite with a non-negative size.
pub(crate) fn usable_box(bounds: Rect) -> bool {
    bounds.x.is_finite()
        && bounds.y.is_finite()
        && bounds.width.is_finite()
        && bounds.height.is_finite()
        && bounds.width >= 0.0
        && bounds.height >= 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds() -> Rect {
        Rect {
            x: 100.0,
            y: 50.0,
            width: 200.0,
            height: 80.0,
        }
    }

    #[test]
    fn a_handle_takes_the_callers_size_centered_on_its_corner() {
        let control = ResizeControlSpec {
            position: ResizePosition::BottomRight,
            variant: ResizeControlVariant::Handle,
            direction: None,
        };

        assert_eq!(
            control_rect(bounds(), control, DEFAULT_HANDLE_SIZE),
            Rect {
                x: 296.0,
                y: 126.0,
                width: DEFAULT_HANDLE_SIZE,
                height: DEFAULT_HANDLE_SIZE,
            },
            "the default handle is 8 points square on the corner"
        );
        assert_eq!(
            control_rect(bounds(), control, 12.0),
            Rect {
                x: 294.0,
                y: 124.0,
                width: 12.0,
                height: 12.0,
            },
            "a token-sized handle stays centered on the corner"
        );
        assert_eq!(
            control_rect(bounds(), control, f64::NAN),
            control_rect(bounds(), control, DEFAULT_HANDLE_SIZE),
            "an unusable size keeps the default"
        );
    }

    #[test]
    fn a_line_ignores_the_handle_size() {
        let control = ResizeControlSpec {
            position: ResizePosition::Right,
            variant: ResizeControlVariant::Line,
            direction: None,
        };

        assert_eq!(
            control_rect(bounds(), control, 99.0),
            control_rect(bounds(), control, DEFAULT_HANDLE_SIZE),
            "a line keeps its own width whatever the handle size"
        );
    }
}
