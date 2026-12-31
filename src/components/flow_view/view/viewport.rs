//! The viewport state the canvas layers, gestures and overlays share.
//!
//! The committed viewport, the live values and the gesture offsets used to
//! live in [`CoreState`](super::CoreState) and
//! [`GestureState`](super::gestures::GestureState). They are grouped here by
//! role so the mid-gesture picture, culling, the reported moves and the
//! auto-pan totals all read the same handles. Every field is a handle copy:
//! cloning the state shares the underlying values.

use nsh_core::element::{LinkedSignal, linked_signal};
use nsh_core::platform::Os;
use nsh_core::prelude::*;

use crate::bridge::Viewport as PropViewport;
use crate::components::geom::px;
use crate::core::viewport::{Point, Viewport, ZoomRange};

use super::super::viewport_ops::clamp_viewport;

/// Which writer owns the pinch display on a platform.
///
/// The binding in `render` and the cancel-path resync gate both read this,
/// so they cannot drift apart: one classifier is the single source of truth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PinchPlatform {
    /// Trackpads with per-step Rust events; no native zoom binding, so the
    /// source can never overshoot and a cancel resync would only duplicate
    /// the committed `ViewportChange`.
    RustSteps,

    /// An invisible sink binding; the Rust steps own the display, so the
    /// source can never overshoot either.
    Sink,

    /// The native binding writes the real zoom source, which overshoots the
    /// limits mid-gesture; a cancel resyncs it back to the committed
    /// viewport.
    NativeVisual,
}

/// Classifies the pinch writer for `os`.
///
/// Every current [`Os`] variant is listed explicitly, so a future variant
/// breaks the build until it is placed deliberately. `None` (outside an
/// engine, as in a model unit test) maps to [`PinchPlatform::NativeVisual`]:
/// no pinch events can arrive there, and it matches the binding default arm.
pub(super) fn pinch_platform(os: Option<Os>) -> PinchPlatform {
    match os {
        Some(Os::MacOs | Os::Linux) => PinchPlatform::RustSteps,
        Some(Os::Web) => PinchPlatform::Sink,
        // No engine runs here (unit tests): no pinch events can arrive.
        Some(Os::Ios | Os::Android | Os::Windows) | None => PinchPlatform::NativeVisual,
    }
}

/// The viewport a cancelled pinch closes at: the committed viewport,
/// resynced through `apply` only where the native binding owns the zoom
/// source and can overshoot it. Elsewhere the source already equals the
/// committed viewport, and resyncing would only duplicate the change
/// event.
pub(super) fn pinch_cancel_viewport(
    current: Viewport,
    apply: impl FnOnce(Viewport) -> Viewport,
) -> Viewport {
    if pinch_platform(try_os()) == PinchPlatform::NativeVisual {
        apply(current)
    } else {
        current
    }
}

/// The viewport handles the canvas, its gestures and its overlays share.
///
/// Built once in setup order from the initial viewport; builders take
/// `&ViewportState` and clone the handles they capture.
#[derive(Clone, Copy)]
pub(super) struct ViewportState {
    /// The committed viewport the layers settle on.
    ///
    /// Without a controller it follows the `viewport` prop, clamped to the
    /// mount-time zoom limits. A prop that turns `None` keeps the current
    /// viewport instead of resetting it. Gestures, fits and the controller
    /// write local values that hold until the prop changes again.
    pub(super) viewport: LinkedSignal<Viewport>,

    /// The last committed viewport, kept so a `viewport` prop that turns
    /// `None` keeps the current viewport.
    pub(super) committed: Stored<Viewport>,

    /// The viewport a running pan has reached but not committed; `None` at
    /// rest. The picture, culling and the reported moves read it, so a drag
    /// updates them before the commit.
    pub(super) live_viewport: Signal<Option<Viewport>>,

    /// The live translation and zoom the layers bind to.
    pub(super) pan_x: AnimatedValue,
    /// The live vertical translation the layers bind to.
    pub(super) pan_y: AnimatedValue,
    /// The live zoom the layers bind to.
    ///
    /// This is the source handle: gestures, `apply_layers` (both
    /// `apply_visuals` and the prop mirror) and the native pinch binding
    /// write it on touch platforms. The painted
    /// layers bind [`ViewportState::zoom_display`] instead, so a native
    /// overshoot past the zoom limits never shows.
    pub(super) zoom: AnimatedValue,

    /// The displayed zoom: `zoom` clamped to the mount-time zoom limits.
    ///
    /// Every painted scale binds this node, never [`ViewportState::zoom`].
    /// On Rust-driven platforms the source is already clamped, so the two
    /// agree; on native-visual platforms the source can overshoot the
    /// limits mid-gesture while the display holds at them. The node is a
    /// static clamp, a pure function of the source, so resyncing the source
    /// at gesture end does not itself move the picture; reversing past a
    /// limit still holds the display until the source re-enters the range.
    /// The bounds are frozen at build, like the `zoom_on_pinch` binding
    /// itself: a later limit-prop change does not rebuild the clamp.
    pub(super) zoom_display: AnimatedNode,

    /// The web pinch sink: the native pinch binding's target on web, so the
    /// gesture writes nowhere visible.
    ///
    /// Safari touchpad pinches and Chrome touch pinches need a bound pinch
    /// node to route their end events, but the Rust steps own the display.
    /// The sink absorbs the native factor invisibly; it is never displayed.
    pub(super) pinch_sink: AnimatedValue,

    /// The root's pan gesture offset, live while the platform runs a
    /// background gesture.
    ///
    /// This is the platform's scratch: the native pan writes here while one
    /// runs, and a box also uses it (the touch marquee reads it as its free
    /// corner). Nothing paints from it directly; the follow loop mirrors it
    /// into [`ViewportState::gesture_offset_x`] while a pan owns the drag.
    pub(super) gesture_x: AnimatedValue,
    /// The root's vertical pan gesture offset: the platform's scratch, as
    /// above.
    pub(super) gesture_y: AnimatedValue,
    /// The live pan translation the layers follow: a Rust mirror of the
    /// platform's gesture offset, written only while [`Gesture::Pan`](super::gestures::Gesture::Pan)
    /// owns the drag.
    ///
    /// A box, a switched-off pan, or a locked canvas leaves this at rest,
    /// so no raw native offset leaks into the picture for a frame while a
    /// gate value would still be travelling to the platform.
    pub(super) gesture_offset_x: AnimatedValue,
    /// The live vertical pan translation the layers follow, as above.
    pub(super) gesture_offset_y: AnimatedValue,

    /// The gesture's auto-pan offset, corrected while the pointer rests in
    /// the canvas edge band.
    pub(super) auto_x: AnimatedValue,
    /// The gesture's vertical auto-pan offset.
    pub(super) auto_y: AnimatedValue,
    /// The accumulated auto-pan a finished gesture folds in, which the
    /// marquee and its selection preview also read: one signal, so the
    /// tick and the fold always read the identical value.
    pub(super) auto_shift: Signal<Point>,
}

impl ViewportState {
    /// Creates the viewport handles for the viewport the canvas shows first.
    ///
    /// The display clamp is built from `limits` once, like the `zoom_on_pinch`
    /// binding: zoom-limit props are frozen at mount (step clamp, display
    /// clamp, and pinch binding all read mount-time values); changing
    /// `min_zoom`/`max_zoom` requires a remount.
    pub(super) fn init(
        initial: Viewport,
        limits: &ZoomRange,
        viewport_prop: Prop<Option<PropViewport>>,
        controlled: bool,
    ) -> Self {
        let limits = *limits;
        let committed = stored(initial);
        let viewport = linked_signal(move || {
            if controlled {
                return initial;
            }

            match viewport_prop.get() {
                Some(next) => {
                    let next = clamp_viewport(next.into(), &limits);
                    committed.replace(next);
                    next
                }
                None => committed.with(|current| *current),
            }
        });
        let live_viewport = signal(Option::<Viewport>::None);

        let pan_x = animated_value(px(initial.x));
        let pan_y = animated_value(px(initial.y));
        let zoom = animated_value(px(initial.zoom));
        // A static clamp, not a stateful `diff_clamp`: the display is a pure
        // function of the source, so a gesture-end resync of the source does
        // not itself move the picture, and a reverse past a limit holds at
        // the limit until the source re-enters the range. `interpolate`
        // clamps extrapolation on both sides by default, which is exactly
        // the clamp the display needs.
        let (min_zoom, max_zoom) = (px(limits.min_zoom()), px(limits.max_zoom()));
        let zoom_display = zoom.interpolate(&[min_zoom, max_zoom], &[min_zoom, max_zoom]);
        let pinch_sink = animated_value(px(1.0));
        let gesture_x = animated_value(0.0);
        let gesture_y = animated_value(0.0);
        let gesture_offset_x = animated_value(0.0);
        let gesture_offset_y = animated_value(0.0);

        let auto_x = animated_value(0.0);
        let auto_y = animated_value(0.0);
        let auto_shift = signal(Point::default());

        Self {
            viewport,
            committed,
            live_viewport,
            pan_x,
            pan_y,
            zoom,
            zoom_display,
            pinch_sink,
            gesture_x,
            gesture_y,
            gesture_offset_x,
            gesture_offset_y,
            auto_x,
            auto_y,
            auto_shift,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinch_platform_places_every_os() {
        assert_eq!(
            pinch_platform(Some(Os::MacOs)),
            PinchPlatform::RustSteps,
            "macOS trackpads drive the Rust steps with no native binding"
        );
        assert_eq!(
            pinch_platform(Some(Os::Linux)),
            PinchPlatform::RustSteps,
            "Linux binds nothing; the Rust steps own the display"
        );
        assert_eq!(
            pinch_platform(Some(Os::Web)),
            PinchPlatform::Sink,
            "web binds an invisible sink while the Rust steps own the display"
        );
        assert_eq!(
            pinch_platform(Some(Os::Ios)),
            PinchPlatform::NativeVisual,
            "touch platforms bind the real zoom for the live visual"
        );
        assert_eq!(
            pinch_platform(Some(Os::Android)),
            PinchPlatform::NativeVisual,
            "touch platforms bind the real zoom for the live visual"
        );
        assert_eq!(
            pinch_platform(Some(Os::Windows)),
            PinchPlatform::NativeVisual,
            "remaining platforms bind the real zoom for the live visual"
        );
        assert_eq!(
            pinch_platform(None),
            PinchPlatform::NativeVisual,
            "outside an engine the default arm binds the real zoom"
        );
    }
}
