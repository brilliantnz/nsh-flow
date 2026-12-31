//! The selection box marquee: committing a settled box and clearing it.

use std::collections::BTreeSet;

use nsh_core::prelude::*;

use crate::bridge::PaneEvent;
use crate::core::select::{SelectionMode as CoreSelectionMode, nodes_in_box, rect_from_points};
use crate::core::viewport::Point;

use super::super::super::NshFlowViewEvent;
use super::super::super::emit::deferred_scope;
use super::super::super::selection::{
    Selection, apply_selection, box_selection, render_core_nodes,
};
use super::super::State;
use super::lifecycle::Gesture;
use super::pan::rest_pan_values;

/// Commits a running selection box as its normal end does.
///
/// Clears the box, reports its `SelectionEnd`, and writes the coverage of
/// the rect from its start to `end`. A box selects nodes only, so the commit
/// clears the edge half and an edge selection always clears — the same
/// commit [`super::pan::pan_end`] performs. Callers settle on this path; the
/// cancelled and locked paths keep their own restore logic in [`super::pan::pan_end`].
pub(super) fn commit_settled_box(
    state: &State,
    start: Point,
    base: &Selection,
    multi: bool,
    end: Point,
) {
    batch(|| clear_box(state));

    deferred_scope(
        state.core.cx,
        NshFlowViewEvent::SelectionEnd(PaneEvent {
            position: end.into(),
        }),
    );

    let rect = rect_from_points(start, end);
    let core = render_core_nodes(
        &state.core.placed.get_untracked(),
        state.core.elements_selectable.get_untracked(),
    );
    let mode: CoreSelectionMode = state.core.selection_mode.get_untracked().into();
    let covered: BTreeSet<String> = nodes_in_box(&core, rect, Point::default(), mode)
        .into_iter()
        .map(|node| node.id.clone())
        .collect();
    let next_nodes = box_selection(&base.nodes, covered, multi);

    apply_selection(
        state.core.controller.as_ref(),
        state.core.nodes,
        state.core.edges,
        state.core.selection,
        &Selection {
            nodes: next_nodes,
            edges: BTreeSet::new(),
        },
    );
}

/// Clears a running box to idle and returns its gesture values to rest.
///
/// Only a box is cleared: a pan shares the same gesture signal, and the
/// locked pan end still reports its own `MoveEnd` after this runs.
pub(super) fn clear_box(state: &State) {
    if matches!(state.gestures.gesture.get_untracked(), Gesture::Box { .. }) {
        state.gestures.gesture.set(Gesture::Idle);
    }

    rest_pan_values(state);
}
