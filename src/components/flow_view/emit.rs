//! Deferred event emission for the flow canvas.
//!
//! A gesture emits through these helpers so the host delivers the event as
//! its own event instead of coalescing it with the batch's last event.

use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::{Owner, Scope, set_timeout};

use super::NshFlowViewEvent;

/// Emits `event` after the current input batch, so the host delivers it as
/// its own event instead of coalescing it with the batch's last event.
pub(super) fn deferred(emit: &Rc<dyn Fn(NshFlowViewEvent)>, event: NshFlowViewEvent) {
    let emit = Rc::clone(emit);
    Owner::detached().run(move || {
        set_timeout(Duration::ZERO, move || emit(event));
    });
}

/// [`deferred`] for a component scope.
pub(super) fn deferred_scope(scope: Scope<NshFlowViewEvent>, event: NshFlowViewEvent) {
    deferred_scope_seq(scope, vec![event]);
}

/// Emits `events` in order after the current input batch, under a detached
/// owner so disposal of the emitting view cannot drop them.
pub(super) fn deferred_scope_seq(scope: Scope<NshFlowViewEvent>, events: Vec<NshFlowViewEvent>) {
    Owner::detached().run(move || {
        set_timeout(Duration::ZERO, move || {
            for event in events {
                scope.emit(event);
            }
        });
    });
}

/// [`deferred`] for an ordered sequence of events.
pub(super) fn deferred_seq(emit: &Rc<dyn Fn(NshFlowViewEvent)>, events: Vec<NshFlowViewEvent>) {
    let emit = Rc::clone(emit);
    Owner::detached().run(move || {
        set_timeout(Duration::ZERO, move || {
            for event in events {
                emit(event);
            }
        });
    });
}
