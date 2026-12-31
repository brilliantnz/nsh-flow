//! Keyboard focus values that follow their element lists.
//!
//! The focused node or edge clears itself when its element leaves the graph,
//! so the view needs no clearing effect. A linked signal re-derives when the
//! element list changes: the requested id is kept in a plain shadow updated
//! alongside the derived value (and rewritten by the derivation), so a removed
//! id stays cleared even if a later list re-adds it.

use std::rc::Rc;

use nsh_core::element::{LinkedSignal, linked_signal};
use nsh_core::prelude::*;

use crate::bridge::{EdgeRender, NodeRender};

/// A focus id that clears itself when its element leaves the graph.
///
/// A linked signal re-derives whenever the element list changes: the focused
/// id stays while the list still holds it and clears once it leaves. The
/// requested id is updated alongside the derived value, so a removed id
/// stays cleared even if a later list re-adds the same id.
#[derive(Clone, Copy)]
pub(in super::super) struct TrackedFocus {
    value: LinkedSignal<Option<String>>,
    requested: Stored<Option<String>>,
    revision: Signal<u64>,
}

impl TrackedFocus {
    /// Builds a focus id linked to `list`'s presence.
    #[expect(
        clippy::rc_buffer,
        reason = "the element list is shared by refcount across the view"
    )]
    pub(super) fn new<L: FocusEntry>(list: Signal<Rc<Vec<L>>>) -> Self {
        let requested: Stored<Option<String>> = stored(None);
        let revision = signal(0_u64);
        let value = linked_signal(move || {
            let list = list.get();
            let next = requested.with(|current| {
                current
                    .as_deref()
                    .filter(|id| list.iter().any(|item| item.focus_id() == *id))
                    .map(str::to_owned)
            });
            requested.replace(next.clone());
            next
        });

        Self {
            value,
            requested,
            revision,
        }
    }

    /// The focused id, subscribing the running computation.
    pub(in super::super) fn get(&self) -> Option<String> {
        self.value.get()
    }

    /// The focused id, without subscribing.
    pub(in super::super) fn get_untracked(&self) -> Option<String> {
        self.value.get_untracked()
    }

    /// Subscribes the running computation to explicit focus writes.
    ///
    /// The lock clear watches the explicit writes (so a focus acquired while
    /// locked reruns it) without reading the linked value, whose derivation
    /// depends on the element lists and would make that effect a list
    /// subscriber too.
    pub(in super::super) fn watch_writes(&self) {
        let _ = self.revision.get();
    }

    /// Focuses `next`, or clears the focus with `None`.
    pub(in super::super) fn set(&self, next: Option<String>) {
        self.requested.replace(next.clone());
        self.value.set(next);
        self.revision.update(|revision| *revision += 1);
    }
}

/// An element the focus can name by id.
pub(super) trait FocusEntry: 'static {
    /// The element's id.
    fn focus_id(&self) -> &str;
}

impl FocusEntry for NodeRender {
    fn focus_id(&self) -> &str {
        &self.id
    }
}

impl FocusEntry for EdgeRender {
    fn focus_id(&self) -> &str {
        &self.id
    }
}

/// Whether the focused element draws its focus ring.
///
/// Derived from the focused ids: no focus clears the ring, and otherwise the
/// last request (keyboard or assistive focus shows it, a pointer press does
/// not) decides.
#[derive(Clone, Copy)]
pub(in super::super) struct TrackedFocusVisible {
    value: LinkedSignal<bool>,
    requested: Stored<bool>,
}

impl TrackedFocusVisible {
    /// Builds the ring visibility linked to the focused ids.
    pub(super) fn new(node: TrackedFocus, edge: TrackedFocus) -> Self {
        let requested = stored(false);
        let value = linked_signal(move || {
            let focused = node.get().is_some() || edge.get().is_some();
            focused && requested.with(|visible| *visible)
        });

        Self { value, requested }
    }

    /// Whether the focus ring shows, subscribing the running computation.
    pub(in super::super) fn get(&self) -> bool {
        self.value.get()
    }

    /// Requests `visible` for the current focus.
    pub(in super::super) fn set(&self, visible: bool) {
        self.requested.replace(visible);
        self.value.set(visible);
    }
}
