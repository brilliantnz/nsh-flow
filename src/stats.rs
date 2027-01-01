//! Render counters for tests and benchmarks.
//!
//! This module is test and benchmark instrumentation, not a stable public
//! API: it is `#[doc(hidden)]`, it exists only when the `stats` cargo
//! feature is enabled, and it is absent from the default build. With the
//! feature off, the module and every counter increment are compiled out
//! entirely, so a default release build pays no counter cost and gains no
//! new public surface.
//!
//! The counters are process-global atomics updated with relaxed ordering
//! from the paint closures. They are statistics, not synchronization: a
//! `snapshot` reads each counter separately, and `reset` stores zero
//! into each counter separately, so a paint running concurrently with
//! either call may be partly visible. Callers that need exact counts
//! reset first and then drive painting from one thread while no other
//! paint runs, as the benchmarks do. In-crate tests run in parallel, so
//! they assert snapshot deltas with `>=` instead of exact equality.
//!
//! Counter semantics:
//!
//! - `edges_painted` counts painted edges, once per edge whose path is
//!   stroked in `paint_edge_set`. A focused edge re-strokes the same path
//!   to draw its focus ring; that second stroke is not another painted
//!   edge, so the ring never double-counts.
//! - `edges_culled` counts only the edges that entered `paint_edge_set`
//!   for one layer and were then skipped at one of its three exits: no
//!   visibility entry, not shown, or no routed path. Edges partitioned
//!   to the other layer never enter the loop, and the paint closure runs
//!   once per layer (below and above the nodes), so this is a per-layer
//!   pass count rather than a count of distinct culled edges: an edge
//!   culled in its own layer's pass counts once for that pass, and an
//!   edge in the other layer's pass counts in that pass instead.
//! - `edges_lod_elided` counts edges skipped by the edge paint pass's
//!   sub-pixel width elision (an unhighlighted, unmarked edge whose screen
//!   stroke width is below the threshold; a drag-incident edge stays).
//!   Elision filters before ordering and before the loop's culling exits,
//!   so an elided edge counts here and not as culled; like `edges_culled`
//!   it is a per-layer pass count (both layer canvases replay on a flip).
//!   With the LOD off (zoomed in) nothing is elided.
//! - `edge_path_chars` sums the routed SVG path string length over the
//!   painted edges, at the same site as `edges_painted` and likewise
//!   once per painted edge (the focus ring reuses the same path string
//!   but adds no characters).
//! - `edge_hit_bounds_rejections` counts component-path edge candidates
//!   rejected by the routed-bounds gate (the point fell outside the routed
//!   bounds expanded by the edge's interaction width) after the spatial
//!   index narrows the candidate set, before any distance is measured.
//! - `edge_hit_distance_checks` counts component-path edge distance
//!   measurements (a lazy cached sampled polyline or `distance_to_edge`):
//!   edges that passed the selectable, visibility and bounds gates and so
//!   had their distance measured. Public `distance_to_edge` /
//!   `closest_edge` calls never count here.
//! - `move_events` counts `Move` reports the gesture pairing emitted. It
//!   stays still when the host registered no handler for the component's
//!   events: the pairing captured that absence once at gesture start and
//!   skips the payload. `MoveStart`/`MoveEnd` are not counted; they emit
//!   either way.
//! - `node_drag_events` counts per-frame `NodeDrag` reports, and
//!   `selection_drag_events` the `SelectionDrag` reports that ride the same
//!   follow frame. Both stay still with no host handler, for the same
//!   captured presence; the one-off start/stop events are not counted.
//! - `minimap_draw_calls` counts fill and stroke operations issued by
//!   the minimap paint, one per batched path: the background fill, one
//!   stroke for every drawn edge line together (when any line draws),
//!   one fill for every painted node together, one stroke for every
//!   node together when a node stroke is present, one fill for the
//!   four mask bands, and the viewport stroke. A full frame with edge
//!   lines and a node stroke therefore counts 6 operations, however
//!   many lines and nodes it draws; without either, that term drops
//!   out. A frame that returns early (no graph bounds, no projection,
//!   or a degenerate visible rect) counts only the operations already
//!   issued.
//!
//! Later performance work reuses these counters as its instrument: a
//! change that paints or hit-tests less work should move them, and the
//! minimap's per-ink batching is what `minimap_draw_calls` now counts
//! (one operation per path, not per geometry item).

use std::sync::atomic::{AtomicU64, Ordering};

/// Edges stroked by the edge paint pass.
static EDGES_PAINTED: AtomicU64 = AtomicU64::new(0);

/// Edges skipped by the edge paint pass after entering it for a layer.
static EDGES_CULLED: AtomicU64 = AtomicU64::new(0);

/// Edges skipped by the sub-pixel width elision.
static EDGES_LOD_ELIDED: AtomicU64 = AtomicU64::new(0);

/// Total routed SVG path characters over the painted edges.
static EDGE_PATH_CHARS: AtomicU64 = AtomicU64::new(0);

/// Fill and stroke operations issued by the minimap paint.
static MINIMAP_DRAW_CALLS: AtomicU64 = AtomicU64::new(0);

/// Component-path edge hits skipped by the routed-bounds gate.
static EDGE_HIT_BOUNDS_REJECTIONS: AtomicU64 = AtomicU64::new(0);

/// Component-path calls that measured a distance to an edge.
static EDGE_HIT_DISTANCE_CHECKS: AtomicU64 = AtomicU64::new(0);

/// `Move` reports the gesture pairing emitted.
static MOVE_EVENTS: AtomicU64 = AtomicU64::new(0);

/// Per-frame `NodeDrag` reports the drag follow emitted.
static NODE_DRAG_EVENTS: AtomicU64 = AtomicU64::new(0);

/// Per-frame `SelectionDrag` reports the drag follow emitted.
static SELECTION_DRAG_EVENTS: AtomicU64 = AtomicU64::new(0);

/// A point-in-time copy of the render counters.
///
/// Each field is read from its own atomic, so values painted
/// concurrently with the read may split across fields; see the module
/// docs for the exact counting semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct Snapshot {
    /// Edges whose path was stroked, once per painted edge.
    pub edges_painted: u64,

    /// Edges skipped inside the paint pass for their layer.
    pub edges_culled: u64,

    /// Edges skipped by the sub-pixel width elision.
    pub edges_lod_elided: u64,

    /// Routed SVG path characters summed over the painted edges.
    pub edge_path_chars: u64,

    /// Fill and stroke operations issued by the minimap paint.
    pub minimap_draw_calls: u64,

    /// Component-path edge hits skipped by the routed-bounds gate.
    pub edge_hit_bounds_rejections: u64,

    /// Component-path calls that measured a distance to an edge.
    pub edge_hit_distance_checks: u64,

    /// `Move` reports the gesture pairing emitted.
    pub move_events: u64,

    /// Per-frame `NodeDrag` reports the drag follow emitted.
    pub node_drag_events: u64,

    /// Per-frame `SelectionDrag` reports the drag follow emitted.
    pub selection_drag_events: u64,
}

/// Reads every counter once, in field order.
#[must_use]
pub fn snapshot() -> Snapshot {
    Snapshot {
        edges_painted: EDGES_PAINTED.load(Ordering::Relaxed),
        edges_culled: EDGES_CULLED.load(Ordering::Relaxed),
        edges_lod_elided: EDGES_LOD_ELIDED.load(Ordering::Relaxed),
        edge_path_chars: EDGE_PATH_CHARS.load(Ordering::Relaxed),
        minimap_draw_calls: MINIMAP_DRAW_CALLS.load(Ordering::Relaxed),
        edge_hit_bounds_rejections: EDGE_HIT_BOUNDS_REJECTIONS.load(Ordering::Relaxed),
        edge_hit_distance_checks: EDGE_HIT_DISTANCE_CHECKS.load(Ordering::Relaxed),
        move_events: MOVE_EVENTS.load(Ordering::Relaxed),
        node_drag_events: NODE_DRAG_EVENTS.load(Ordering::Relaxed),
        selection_drag_events: SELECTION_DRAG_EVENTS.load(Ordering::Relaxed),
    }
}

/// Zeroes every counter.
///
/// Each store is independent: painting that runs concurrently with the
/// reset may increment a counter after its store, so a following
/// [`snapshot`] can already be non-zero.
pub fn reset() {
    EDGES_PAINTED.store(0, Ordering::Relaxed);
    EDGES_CULLED.store(0, Ordering::Relaxed);
    EDGES_LOD_ELIDED.store(0, Ordering::Relaxed);
    EDGE_PATH_CHARS.store(0, Ordering::Relaxed);
    MINIMAP_DRAW_CALLS.store(0, Ordering::Relaxed);
    EDGE_HIT_BOUNDS_REJECTIONS.store(0, Ordering::Relaxed);
    EDGE_HIT_DISTANCE_CHECKS.store(0, Ordering::Relaxed);
    MOVE_EVENTS.store(0, Ordering::Relaxed);
    NODE_DRAG_EVENTS.store(0, Ordering::Relaxed);
    SELECTION_DRAG_EVENTS.store(0, Ordering::Relaxed);
}

/// Counts one painted edge and its routed path characters.
///
/// The character count converts to `u64` with a `u64::MAX` fallback
/// for a length that cannot occur in practice; the painted-edge count
/// still advances by one.
#[inline]
pub(crate) fn record_edge_painted(path_chars: usize) {
    EDGES_PAINTED.fetch_add(1, Ordering::Relaxed);

    let chars = u64::try_from(path_chars).unwrap_or(u64::MAX);
    EDGE_PATH_CHARS.fetch_add(chars, Ordering::Relaxed);
}

/// Counts one edge skipped inside the paint pass for its layer.
#[inline]
pub(crate) fn record_edge_culled() {
    EDGES_CULLED.fetch_add(1, Ordering::Relaxed);
}

/// Counts one edge elided by the sub-pixel width LOD.
pub(crate) fn record_edge_lod_elided() {
    EDGES_LOD_ELIDED.fetch_add(1, Ordering::Relaxed);
}

/// Counts `count` minimap fill or stroke operations.
#[inline]
pub(crate) fn record_minimap_draw_calls(count: u64) {
    MINIMAP_DRAW_CALLS.fetch_add(count, Ordering::Relaxed);
}

/// Counts one component-path edge hit skipped by the routed-bounds gate.
#[inline]
pub(crate) fn record_edge_hit_bounds_rejection() {
    EDGE_HIT_BOUNDS_REJECTIONS.fetch_add(1, Ordering::Relaxed);
}

/// Counts one component-path distance measure against an edge.
#[inline]
pub(crate) fn record_edge_hit_distance_check() {
    EDGE_HIT_DISTANCE_CHECKS.fetch_add(1, Ordering::Relaxed);
}

/// Counts one `Move` report the gesture pairing emitted.
#[inline]
pub(crate) fn record_move_event() {
    MOVE_EVENTS.fetch_add(1, Ordering::Relaxed);
}

/// Counts one per-frame `NodeDrag` report.
#[inline]
pub(crate) fn record_node_drag_event() {
    NODE_DRAG_EVENTS.fetch_add(1, Ordering::Relaxed);
}

/// Counts one per-frame `SelectionDrag` report.
#[inline]
pub(crate) fn record_selection_drag_event() {
    SELECTION_DRAG_EVENTS.fetch_add(1, Ordering::Relaxed);
}

/// Serializes the in-crate tests that read or reset the counters.
///
/// Tests holding this guard exclude each other, so no test resets the
/// counters inside another counter-sensitive test's snapshot window.
/// Painting tests that never reset can still run in parallel; they only
/// add counts, which is why those tests assert deltas with `>=`.
#[cfg(test)]
pub(crate) fn test_guard() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    LOCK.lock().expect("the stats test lock is not poisoned")
}

#[cfg(test)]
mod tests {
    use super::{
        record_edge_culled, record_edge_hit_bounds_rejection, record_edge_hit_distance_check,
        record_edge_painted, record_minimap_draw_calls, reset, snapshot, test_guard,
    };

    #[test]
    fn snapshot_reset_and_helpers_move_the_counters() {
        // One serialized sequence: the guard keeps this test's own resets
        // and increments from racing the paint counter test. Painting
        // tests run in parallel and only ever add counts, so the
        // assertions below are deltas with `>=` (and a reset drop against
        // a seeded value far larger than any concurrent paint can add in
        // the window) instead of exact equality.
        let _guard = test_guard();

        reset();
        record_minimap_draw_calls(1_000);

        let seeded = snapshot();
        assert!(
            seeded.minimap_draw_calls >= 1_000,
            "seeding 1000 minimap calls after a reset is visible: {seeded:?}",
        );

        reset();

        let cleared = snapshot();
        assert!(
            cleared.minimap_draw_calls < seeded.minimap_draw_calls,
            "reset drops the seeded count: cleared {cleared:?} seeded {seeded:?}",
        );

        let before = snapshot();

        record_edge_painted(11);
        record_edge_painted(0);
        record_edge_culled();
        record_minimap_draw_calls(3);
        record_edge_hit_bounds_rejection();
        record_edge_hit_distance_check();
        record_edge_hit_distance_check();

        let after = snapshot();
        assert!(
            after.edges_painted >= before.edges_painted + 2,
            "two painted edges advance the counter: before {before:?} after {after:?}",
        );
        assert!(
            after.edge_path_chars >= before.edge_path_chars + 11,
            "path characters sum the routed lengths (11 + 0): before {before:?} after {after:?}",
        );
        assert!(
            after.edges_culled > before.edges_culled,
            "one culled edge advances the counter: before {before:?} after {after:?}",
        );
        assert!(
            after.minimap_draw_calls >= before.minimap_draw_calls + 3,
            "three minimap calls advance the counter: before {before:?} after {after:?}",
        );
        assert!(
            after.edge_hit_bounds_rejections > before.edge_hit_bounds_rejections,
            "one bounds rejection advances the counter: before {before:?} after {after:?}",
        );
        assert!(
            after.edge_hit_distance_checks > before.edge_hit_distance_checks + 1,
            "two distance checks advance the counter by two: before {before:?} after {after:?}",
        );
    }
}
