//! Focus helpers for the flow canvas.
//!
//! Whether a focus event belongs to the pointer press that preceded it, and
//! how keyboard focus follows the focused node or edge.

use std::rc::Rc;

use nsh_core::element::LinkedSignal;
use nsh_core::prelude::Signal;

use super::Stored;
use super::visible_flow_rect;
use crate::core::viewport::{Rect, Viewport, ZoomRange};

/// Whether a focus event belongs to the pointer press that preceded it.
///
/// A press focuses its node or edge so the keyboard and the pointer agree on
/// what is current, but the press reports through the selection change: it
/// neither announces the focus nor moves the viewport. The press records
/// itself in `pending`; the incoming focus event consumes the record and
/// matches it by id, which also drops a stale record when the press raised no
/// focus event because the element already had it.
pub(super) fn pointer_focused(pending: Stored<Option<String>>, id: &str) -> bool {
    pending.with(|slot| slot.take().is_some_and(|recorded| recorded == id))
}

/// Clears a pointer-focus record left on the stop that just blurred.
///
/// Moving focus between two stops fires the old stop's blur before the new
/// stop's focus: the blur must not take the record meant for the incoming
/// stop, so it clears only a record naming itself (a press on an already
/// focused stop leaves nothing for a later focus to consume).
pub(super) fn clear_pointer_focus(pending: Stored<Option<String>>, id: &str) {
    pending.with(|slot| {
        if slot.as_deref() == Some(id) {
            *slot = None;
        }
    });
}

/// Centers the viewport on `bounds` when it does not lie fully inside the
/// visible flow rectangle: keyboard focus follows a focused node, or the
/// zero-size midpoint bounds of a focused edge, as `autoPanOnNodeFocus` does.
pub(super) fn follow_focus(
    bounds: Rect,
    viewport: LinkedSignal<Viewport>,
    size: Signal<(f64, f64)>,
    limits: ZoomRange,
    apply: &Rc<dyn Fn(Viewport) -> Viewport>,
) {
    let current = viewport.get_untracked();
    let (width, height) = size.get_untracked();
    let visible = visible_flow_rect(current, (width, height));

    let inside = bounds.x >= visible.x
        && bounds.y >= visible.y
        && bounds.x + bounds.width <= visible.x + visible.width
        && bounds.y + bounds.height <= visible.y + visible.height;

    if inside {
        return;
    }

    let target = Viewport::centered_on(bounds.center(), current.zoom, width, height, &limits);
    apply(target);
}
