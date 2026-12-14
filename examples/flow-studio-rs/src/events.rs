//! The wiretap: a bounded, newest-first log of every canvas event the studio
//! subscribes to, with a category filter and a pause switch.
//!
//! The log itself lives in the store (`state.rs`, beside the signals it
//! mirrors); this module is its vocabulary and its recording functions,
//! mirroring the TSX `events.ts` split.

/// One recorded wiretap event category.
#[allow(
    dead_code,
    reason = "the TSX EventCategory vocabulary includes Gesture; no studio event records it"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum EventCategory {
    /// A node event.
    Node,
    /// An edge event.
    Edge,
    /// A connection event.
    Connect,
    /// A viewport event.
    Viewport,
    /// A selection event.
    Selection,
    /// A delete event.
    Delete,
    /// A resize event.
    Resize,
    /// A gesture-lifecycle event (in the TSX category type; no studio event uses it).
    Gesture,
    /// A run-simulator event.
    Run,
    /// An app (studio) event.
    App,
    /// A system event.
    System,
}

impl EventCategory {
    /// The category's name, as the wiretap row shows it.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            EventCategory::Node => "node",
            EventCategory::Edge => "edge",
            EventCategory::Connect => "connect",
            EventCategory::Viewport => "viewport",
            EventCategory::Selection => "selection",
            EventCategory::Delete => "delete",
            EventCategory::Resize => "resize",
            EventCategory::Gesture => "gesture",
            EventCategory::Run => "run",
            EventCategory::App => "app",
            EventCategory::System => "system",
        }
    }
}

/// The wiretap's category filter: every category, or one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum WireFilter {
    /// Show every category.
    All,
    /// Show one category.
    Category(EventCategory),
}

/// The filter options, in display order, with their chip labels.
pub(crate) const EVENT_CATEGORIES: &[(WireFilter, &str)] = &[
    (WireFilter::All, "All"),
    (WireFilter::Category(EventCategory::Node), "Node"),
    (WireFilter::Category(EventCategory::Edge), "Edge"),
    (WireFilter::Category(EventCategory::Connect), "Connect"),
    (WireFilter::Category(EventCategory::Viewport), "Viewport"),
    (WireFilter::Category(EventCategory::Selection), "Select"),
    (WireFilter::Category(EventCategory::Delete), "Delete"),
    (WireFilter::Category(EventCategory::Resize), "Resize"),
    (WireFilter::Category(EventCategory::Run), "Run"),
    (WireFilter::Category(EventCategory::App), "App"),
    (WireFilter::Category(EventCategory::System), "System"),
];

/// One recorded event, newest first in the log.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WireEvent {
    /// Its sequence number (keeps counting across clears).
    pub(crate) seq: u64,
    /// What kind of event it was.
    pub(crate) category: EventCategory,
    /// The event's name.
    pub(crate) name: String,
    /// Its detail, when it carries one.
    pub(crate) detail: String,
}

/// The log's bound: older events fall off the back.
const MAX_EVENTS: usize = 240;

/// Records one event unless the wiretap is paused.
pub(crate) fn record_event(category: EventCategory, name: &str, detail: &str) {
    let store = crate::state::store();

    if store.wire_paused.get() {
        return;
    }

    let seq = store.next_wire_seq();
    let event = WireEvent {
        seq,
        category,
        name: name.to_owned(),
        detail: detail.to_owned(),
    };

    store.wire_entries.update(|entries| {
        entries.insert(0, event);
        entries.truncate(MAX_EVENTS);
    });
}

/// Empties the log; the sequence keeps counting.
pub(crate) fn clear_events() {
    crate::state::store().wire_entries.set(Vec::new());
}

/// Pauses or resumes recording.
pub(crate) fn toggle_wire_pause() {
    crate::state::store()
        .wire_paused
        .update(|paused| *paused = !*paused);
}

/// Shows or folds the event list.
pub(crate) fn toggle_wire_collapsed() {
    crate::state::store()
        .wire_collapsed
        .update(|collapsed| *collapsed = !*collapsed);
}

/// The events the current filter shows, newest first.
pub(crate) fn visible_events() -> Vec<WireEvent> {
    let store = crate::state::store();
    let filter = store.wire_filter.get();

    store.wire_entries.with(|entries| match filter {
        WireFilter::All => entries.clone(),
        WireFilter::Category(category) => entries
            .iter()
            .filter(|event| event.category == category)
            .cloned()
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_have_the_wiretap_names() {
        assert_eq!(EventCategory::Viewport.as_str(), "viewport");
        assert_eq!(EVENT_CATEGORIES.len(), 11);
        assert_eq!(EVENT_CATEGORIES[0], (WireFilter::All, "All"));
    }
}
