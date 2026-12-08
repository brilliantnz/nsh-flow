//! Focus helpers for the flow canvas.
//!
//! Whether a focus event belongs to the pointer press that preceded it.

use super::Stored;

/// Whether a focus event belongs to the pointer press that preceded it.
///
/// A press focuses its node or edge so the keyboard and the pointer agree on
/// what is current, but the press reports through the selection change: it
/// neither announces the focus nor moves the viewport. The press records
/// itself in `pending`; the focus event consumes the record, which also
/// clears a stale one when the press raised no focus event because the
/// element already had it.
pub(super) fn pointer_focused(pending: Stored<Option<String>>, id: &str) -> bool {
    pending.with(|slot| slot.take().is_some_and(|recorded| recorded == id))
}
