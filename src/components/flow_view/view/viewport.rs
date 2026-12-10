//! The viewport state the canvas layers, gestures and overlays share.
//!
//! The committed viewport, the live values and the gesture offsets used to
//! live in [`CoreState`](super::CoreState) and
//! [`GestureState`](super::gestures::GestureState). They are grouped here by
//! role so the mid-gesture picture, culling, the reported moves and the
//! auto-pan totals all read the same handles. Every field is a handle copy:
//! cloning the state shares the underlying values.

use nsh_core::prelude::*;

use crate::components::geom::px;
use crate::core::viewport::{Point, Viewport};

/// The viewport handles the canvas, its gestures and its overlays share.
///
/// Built once in setup order from the initial viewport; builders take
/// `&ViewportState` and clone the handles they capture.
#[derive(Clone, Copy)]
pub(super) struct ViewportState {
    /// The committed viewport the layers settle on.
    pub(super) viewport: Signal<Viewport>,

    /// The viewport a running pan has reached but not committed; `None` at
    /// rest. The picture, culling and the reported moves read it, so a drag
    /// updates them before the commit.
    pub(super) live_viewport: Signal<Option<Viewport>>,

    /// The live translation and zoom the layers bind to.
    pub(super) pan_x: AnimatedValue,
    /// The live vertical translation the layers bind to.
    pub(super) pan_y: AnimatedValue,
    /// The live zoom the layers bind to.
    pub(super) zoom: AnimatedValue,

    /// The viewport a pinch started from.
    pub(super) pinch_start: Signal<Viewport>,
    /// The root's pan gesture offset, live while a background pan runs.
    pub(super) gesture_x: AnimatedValue,
    /// The root's vertical pan gesture offset.
    pub(super) gesture_y: AnimatedValue,
    /// Gates the root offset: 1 for a pan, 0 for a selection box.
    pub(super) gesture_gate: AnimatedValue,
    /// The gated root offset both layers follow.
    pub(super) gesture_offset_x: AnimatedNode,
    /// The gated vertical root offset both layers follow.
    pub(super) gesture_offset_y: AnimatedNode,

    /// The gesture's auto-pan offset, corrected while the pointer rests in
    /// the canvas edge band.
    pub(super) auto_x: AnimatedValue,
    /// The gesture's vertical auto-pan offset.
    pub(super) auto_y: AnimatedValue,
    /// The accumulated auto-pan a finished gesture folds in: a memo of
    /// `auto_shift`, so the tick and the fold read the identical value
    /// without a second write.
    pub(super) auto_total: Memo<Point>,
    /// The same accumulated auto-pan as a signal, so the marquee and its
    /// selection preview read the identical value.
    pub(super) auto_shift: Signal<Point>,
}

impl ViewportState {
    /// Creates the viewport handles for the viewport the canvas shows first.
    pub(super) fn init(initial: Viewport) -> Self {
        let viewport = signal(initial);
        let live_viewport = signal(Option::<Viewport>::None);

        let pan_x = animated_value(px(initial.x));
        let pan_y = animated_value(px(initial.y));
        let zoom = animated_value(px(initial.zoom));
        let pinch_start = signal(initial);

        let gesture_x = animated_value(0.0);
        let gesture_y = animated_value(0.0);
        let gesture_gate = animated_value(1.0);
        let gesture_offset_x = gesture_x.mul(&gesture_gate);
        let gesture_offset_y = gesture_y.mul(&gesture_gate);

        let auto_x = animated_value(0.0);
        let auto_y = animated_value(0.0);
        let auto_shift = signal(Point::default());
        let auto_total = computed(move || auto_shift.get());

        Self {
            viewport,
            live_viewport,
            pan_x,
            pan_y,
            zoom,
            pinch_start,
            gesture_x,
            gesture_y,
            gesture_gate,
            gesture_offset_x,
            gesture_offset_y,
            auto_x,
            auto_y,
            auto_total,
            auto_shift,
        }
    }
}
