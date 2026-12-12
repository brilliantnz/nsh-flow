//! The gesture, drag and connection state of the flow view.
//!
//! This module owns the values the gestures share: the root pan offset, the
//! selection box, the keyboard focus, the auto-pan loop, the node drag set
//! and the connection hub. It also resolves a finished gesture: the root pan
//! end and the node drag end both fold the auto-pan offset into the committed
//! viewport here.

mod drag;
mod lifecycle;
mod live;
mod pan;
mod selection;
mod state;

pub(super) use drag::{follow_drag, node_drag_end};
pub(super) use lifecycle::{
    Gesture, MovePairing, arm_suppression, collapse_quiet_right_pan, pairing,
    settle_running_gesture, update_right_pan,
};
pub(crate) use live::LiveDrag;
pub(super) use live::{LiveSource, follow_pan, live_touch_handler};
pub(super) use pan::{RightPan, pan_end, rest_pan_values, settle_pan_at_leave};
pub(super) use state::{GestureState, clear_auto_pan_live};
