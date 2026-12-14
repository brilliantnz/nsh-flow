//! The run simulator: walks the graph from its roots (or one node), marks the
//! active node and its outgoing edges, and can play automatically or step.
//!
//! The TSX timers (`setTimeout`/`clearTimeout`) become one owned task in the
//! store: `advance` schedules the next step as a `spawn` that sleeps on
//! `timer(..)`, and stopping cancels that handle. The walk itself is the
//! TSX BFS over a plan built once per run.
//!
//! The scheduled task spawns under a **detached** owner, not the current
//! one: its first caller is the Run button's press handler, and `begin`
//! flips the topbar to its Running branch before scheduling, which
//! disposes the pressed idle-state button's owner — a task bound to that
//! owner is cancelled before its first timer fires, stranding the run at
//! step 1. Under `Owner::detached()` the task lives until the store's
//! stored handle cancels it (stop/step/begin), which becomes the sole
//! cancellation authority; the generation counter covers the race where
//! the timer fired before that cancel landed. The firing task takes its
//! own handle out of the store (without cancelling) before advancing, so
//! `advance`'s `clear_timer` never cancels the task that is running it.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

use nsh_core::JsonValue;
use nsh_core::prelude::*;
use nsh_flow::ControllerEdge;

use crate::catalog::{StudioNodeData, node_kind};
use crate::events::{EventCategory, record_event};

/// Whether a run is idle, playing, or finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunStatus {
    /// No run is active.
    Idle,
    /// A run is in progress.
    Running,
    /// The last run finished its walk.
    Done,
}

/// Whether steps arrive on the timer or by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunMode {
    /// The timer advances the run.
    Auto,
    /// Each press advances one step.
    Step,
}

/// The slice of an edge the run walk needs.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RunEdge {
    /// The edge's id, to animate it.
    pub(crate) id: String,
    /// Its target node, to traverse it.
    pub(crate) target: String,
}

/// The run plan: the graph's adjacency, built once when a run begins.
///
/// `compute_order` walks it to find the run order, and `advance` walks it
/// to animate each node's outgoing edges. Building it once, from a single
/// edge read, avoids rescanning every edge for each visited node and each
/// step. Caveat: the plan is a snapshot, like the saved `animated` flags;
/// edges added or removed mid-run are not picked up until the next run.
/// Animating a removed edge is harmless: the controller write on an
/// unknown id changes nothing.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RunGraph {
    /// Outgoing edges per source node, in graph order.
    pub(crate) outgoing: HashMap<String, Vec<RunEdge>>,
    /// How many edges enter each node.
    pub(crate) incoming: HashMap<String, usize>,
}

/// Builds the run plan from one edge list.
fn build_run_graph(edges: &[ControllerEdge]) -> RunGraph {
    let mut graph = RunGraph::default();

    for edge in edges {
        graph
            .outgoing
            .entry(edge.source.clone())
            .or_default()
            .push(RunEdge {
                id: edge.id.clone(),
                target: edge.target.clone(),
            });
        *graph.incoming.entry(edge.target.clone()).or_default() += 1;
    }

    graph
}

/// The BFS order from `from` (or every root); cyclic and disconnected
/// nodes still get a turn, in graph order, at the back.
fn compute_order(from: Option<&str>, graph: &RunGraph) -> Vec<String> {
    let store = crate::state::store();
    let all: Vec<String> = store
        .nodes
        .get()
        .iter()
        .filter(|node| node_kind(node) != crate::catalog::NodeKind::Group)
        .map(|node| node.id.clone())
        .collect();
    let known: HashSet<&str> = all.iter().map(String::as_str).collect();

    let roots: Vec<String> = match from.filter(|id| known.contains(id)) {
        Some(id) => vec![id.to_owned()],
        None => all
            .iter()
            .filter(|id| graph.incoming.get(id.as_str()).copied().unwrap_or(0) == 0)
            .cloned()
            .collect(),
    };

    let mut queue: VecDeque<String> = roots.into_iter().collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut order: Vec<String> = Vec::new();

    while let Some(id) = queue.pop_front() {
        if seen.contains(&id) || !known.contains(id.as_str()) {
            continue;
        }

        seen.insert(id.clone());
        order.push(id.clone());

        if let Some(outgoing) = graph.outgoing.get(&id) {
            for edge in outgoing {
                if !seen.contains(&edge.target) {
                    queue.push_back(edge.target.clone());
                }
            }
        }
    }

    for id in &all {
        if !seen.contains(id) {
            order.push(id.clone());
        }
    }

    order
}

/// Cancels the scheduled next step, if one is pending.
fn clear_timer() {
    let store = crate::state::store();
    let pending = store.run_task.with(|task| task.take());

    if let Some(task) = pending {
        task.cancel();
    }
}

/// Bumps the run generation, invalidating any step a previous run
/// scheduled (the guard `schedule_step` checks after its sleep, for the
/// race where the timer fired before the cancel landed).
fn bump_generation() {
    crate::state::store()
        .run_generation
        .with(|generation| *generation += 1);
}

/// Schedules the next automatic step after the run speed.
fn schedule_step() {
    let store = crate::state::store();
    let speed = Duration::from_millis(store.run_speed.get_untracked());
    let generation = store.run_generation.with(|generation| *generation);
    // Detached owner: see the module docs. The stored handle below (and
    // the generation bump in stop/step/begin) is the cancellation
    // authority, never this task's spawning context.
    let task = Owner::detached().run(|| {
        spawn(async move {
            timer(speed).await;

            if crate::state::store()
                .run_generation
                .with(|current| *current)
                == generation
            {
                // Take our own handle out (dropping it, not cancelling):
                // advance() begins with clear_timer(), which must not
                // cancel the task that is currently executing it.
                let _own_handle = crate::state::store().run_task.with(|task| task.take());
                advance();
            }
        })
    });

    let previous = store.run_task.replace(Some(task));

    if let Some(task) = previous {
        task.cancel();
    }
}

/// Starts a run (stopping any live one first); false when the graph has
/// no node to walk.
fn begin(from: Option<&str>) -> bool {
    if crate::state::store().run_status.get_untracked() == RunStatus::Running {
        stop_run(false);
    }

    bump_generation();

    let store = crate::state::store();
    let edges = store.get_edges();
    let graph = build_run_graph(&edges);
    let order = compute_order(from, &graph);

    if order.is_empty() {
        return false;
    }

    store.run_original_animated.replace(
        edges
            .iter()
            .map(|edge| (edge.id.clone(), edge.animated))
            .collect::<HashMap<_, _>>(),
    );
    store.run_graph.replace(graph);
    store.run_order.set(order.clone());
    store.run_step.set(0);
    store.run_current.set(None);
    store.run_status.set(RunStatus::Running);
    record_event(
        EventCategory::Run,
        "run start",
        &match from {
            Some(from) => format!("{} steps from {from}", order.len()),
            None => format!("{} steps", order.len()),
        },
    );

    true
}

/// Restores every edge's `animated` flag to what it was before the run.
fn restore_animated() {
    let store = crate::state::store();
    let original = store.run_original_animated.replace(HashMap::new());

    let mut updates = Vec::new();

    for (id, animated) in &original {
        if let Some(edge) = store.get_edge(id)
            && edge.animated != *animated
        {
            updates.push((id.clone(), *animated));
        }
    }

    for (id, animated) in updates {
        let patch = nsh_flow::ControllerEdgePatch {
            animated: animated.into(),
            ..Default::default()
        };
        store.update_edge_field(&id, patch);
    }
}

/// Marks the next node in the walk, or finishes when the walk is spent.
fn advance() {
    clear_timer();

    let store = crate::state::store();
    let order = store.run_order.get_untracked();
    let step = store.run_step.get_untracked();

    if step as usize >= order.len() {
        finish();
        return;
    }

    if let Some(previous) = store.run_current.get_untracked() {
        store.update_node_data(&previous, "running", &JsonValue::from(false));
    }

    let id = order[step as usize].clone();
    let runs = store.get_node(&id).map_or(0.0, |node| {
        StudioNodeData::decode(&node.data).runs.unwrap_or(0.0)
    });

    store.run_current.set(Some(id.clone()));
    store.run_step.set(step + 1);
    store.update_node_data_multi(
        &id,
        &[
            ("running", JsonValue::from(true)),
            ("runs", JsonValue::from(runs + 1.0)),
        ],
    );

    let outgoing = store
        .run_graph
        .with(|graph| graph.outgoing.get(&id).cloned().unwrap_or_default());

    for edge in outgoing {
        let patch = nsh_flow::ControllerEdgePatch {
            animated: true.into(),
            ..Default::default()
        };
        store.update_edge_field(&edge.id, patch);
    }

    record_event(
        EventCategory::Run,
        "step",
        &format!("{}/{} {id}", step + 1, order.len()),
    );

    if store.run_mode.get_untracked() == RunMode::Auto {
        schedule_step();
    }
}

/// Ends the walk: clears the mark and restores the edges.
fn finish() {
    let store = crate::state::store();

    if let Some(current) = store.run_current.get_untracked() {
        store.update_node_data(&current, "running", &JsonValue::from(false));
    }

    restore_animated();
    store.run_graph.replace(RunGraph::default());
    store.run_status.set(RunStatus::Done);
    store.run_current.set(None);
    record_event(
        EventCategory::Run,
        "run done",
        &format!("{} steps", store.run_order.get_untracked().len()),
    );
}

/// Starts an automatic run, from `from` or the graph's roots.
pub(crate) fn start_run(from: Option<&str>) {
    if !begin(from) {
        return;
    }

    crate::state::store().run_mode.set(RunMode::Auto);
    advance();
}

/// Advances one step, starting a stepped run when none is active.
pub(crate) fn step_run(from: Option<&str>) {
    let store = crate::state::store();

    if store.run_status.get_untracked() != RunStatus::Running {
        if !begin(from) {
            return;
        }
    } else {
        clear_timer();
        bump_generation();
    }

    store.run_mode.set(RunMode::Step);
    advance();
}

/// Stops the run and restores the edges it animated.
pub(crate) fn stop_run(record: bool) {
    clear_timer();
    bump_generation();

    let store = crate::state::store();

    if let Some(current) = store.run_current.get_untracked() {
        store.update_node_data(&current, "running", &JsonValue::from(false));
    }

    restore_animated();
    store.run_graph.replace(RunGraph::default());
    store.run_status.set(RunStatus::Idle);
    store.run_current.set(None);
    store.run_step.set(0);
    store.run_order.set(Vec::new());

    if record {
        record_event(EventCategory::Run, "run stop", "");
    }
}
