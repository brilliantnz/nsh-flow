// The run simulator: walks the graph from its roots (or one node), marks the
// active node and its outgoing edges, and can play automatically or step.
import { signal } from 'nsh';
import type { ControllerEdge } from 'nsh-flow';
import { nodeKind } from './catalog';
import { recordEvent } from './events';
import { flow, nodeById } from './state';

export type RunStatus = 'idle' | 'running' | 'done';
export type RunMode = 'auto' | 'step';

export const runStatus = signal<RunStatus>('idle');
export const runMode = signal<RunMode>('auto');
export const runOrder = signal<string[]>([]);
export const runStep = signal(0);
export const runCurrent = signal<string | null>(null);
export const runSpeed = signal(380);

let timer: number | null = null;
// Bumped whenever a run begins or stops, so a timer scheduled by an older
// run can tell it is stale and stand down instead of advancing the new
// run (the clearTimeout/cancel path alone has a fire-then-clear race).
let runGeneration = 0;
let originalAnimated = new Map<string, boolean>();

function clearTimer(): void {
  if (timer !== null) {
    clearTimeout(timer);
    timer = null;
  }
}

/** The slice of an edge the run walk needs: its id to animate it, its target to traverse it. */
interface RunEdge {
  id: string;
  target: string;
}

/**
 * The run plan: the graph's adjacency, built once when a run begins.
 *
 * Purpose: `computeOrder` walks it to find the run order, and `advance`
 * walks it to animate each node's outgoing edges. Building it once, from a
 * single `flow.getEdges()` call, avoids rescanning every edge for each
 * visited node and each step — O(V × E) filters plus a fresh array per
 * lookup — and the BFS below uses an index cursor instead of
 * `queue.shift()`, which would re-index the queue on every removal.
 *
 * Caveat: the plan is a snapshot, like `originalAnimated`; edges added or
 * removed mid-run are not picked up until the next run. Animating a removed
 * edge is harmless: `updateEdge` on an unknown id changes nothing.
 */
interface RunGraph {
  outgoing: Map<string, RunEdge[]>;
  incoming: Map<string, number>;
}

function emptyRunGraph(): RunGraph {
  return { outgoing: new Map(), incoming: new Map() };
}

function buildRunGraph(edges: ControllerEdge[]): RunGraph {
  const graph = emptyRunGraph();

  edges.forEach((edge) => {
    let outgoing = graph.outgoing.get(edge.source);

    if (!outgoing) {
      outgoing = [];
      graph.outgoing.set(edge.source, outgoing);
    }

    outgoing.push({ id: edge.id, target: edge.target });
    graph.incoming.set(edge.target, (graph.incoming.get(edge.target) ?? 0) + 1);
  });

  return graph;
}

// The current run's plan. Plain module state, not a signal: no binding reads
// it, and `begin` replaces it together with `runOrder`.
let runGraph: RunGraph = emptyRunGraph();

function computeOrder(from: string | undefined, graph: RunGraph): string[] {
  const all = flow.getNodes().filter((node) => nodeKind(node) !== 'group');
  const known = new Set(all.map((node) => node.id));

  const roots =
    from && known.has(from)
      ? [from]
      : all.filter((node) => (graph.incoming.get(node.id) ?? 0) === 0).map((node) => node.id);
  const queue = [...roots];
  const seen = new Set<string>();
  const order: string[] = [];

  for (let cursor = 0; cursor < queue.length; cursor++) {
    const id = queue[cursor];

    if (seen.has(id) || !known.has(id)) continue;

    seen.add(id);
    order.push(id);
    (graph.outgoing.get(id) ?? []).forEach((edge) => {
      if (!seen.has(edge.target)) queue.push(edge.target);
    });
  }

  // Cyclic or disconnected nodes still get a turn, in graph order.
  all.forEach((node) => {
    if (!seen.has(node.id)) order.push(node.id);
  });

  return order;
}

function begin(from?: string): boolean {
  if (runStatus() === 'running') stopRun(false);

  runGeneration++;

  const edges = flow.getEdges();
  const graph = buildRunGraph(edges);
  const order = computeOrder(from, graph);

  if (order.length === 0) return false;

  originalAnimated = new Map(edges.map((edge) => [edge.id, Boolean(edge.animated)]));
  runGraph = graph;
  runOrder.set(order);
  runStep.set(0);
  runCurrent.set(null);
  runStatus.set('running');
  recordEvent('run', 'run start', `${order.length} steps${from ? ` from ${from}` : ''}`);

  return true;
}

function restoreAnimated(): void {
  originalAnimated.forEach((animated, id) => {
    const edge = flow.getEdge(id);

    if (edge && Boolean(edge.animated) !== animated) {
      flow.updateEdge(id, { animated });
    }
  });
  originalAnimated = new Map();
}

function advance(): void {
  clearTimer();

  const order = runOrder();
  const step = runStep();

  if (step >= order.length) {
    finish();
    return;
  }

  const previous = runCurrent();

  if (previous) flow.updateNodeData(previous, { running: false });

  const id = order[step];
  const data = (flow.getNode(id)?.data ?? {}) as { runs?: number };

  runCurrent.set(id);
  runStep.set(step + 1);
  flow.updateNodeData(id, { running: true, runs: (data.runs ?? 0) + 1 });
  (runGraph.outgoing.get(id) ?? []).forEach((edge) => flow.updateEdge(edge.id, { animated: true }));
  recordEvent('run', 'step', `${step + 1}/${order.length} ${id}`);

  if (runMode() === 'auto') {
    const generation = runGeneration;

    timer = setTimeout(() => {
      if (generation !== runGeneration) return;

      timer = null;
      advance();
    }, runSpeed());
  }
}

function finish(): void {
  const current = runCurrent();

  if (current) flow.updateNodeData(current, { running: false });

  restoreAnimated();
  runGraph = emptyRunGraph();
  runStatus.set('done');
  runCurrent.set(null);
  recordEvent('run', 'run done', `${runOrder().length} steps`);
}

/** Starts an automatic run, from `from` or the graph's roots. */
export function startRun(from?: string): void {
  if (!begin(from)) return;

  runMode.set('auto');
  advance();
}

/** Advances one step, starting a stepped run when none is active. */
export function stepRun(from?: string): void {
  if (runStatus() !== 'running') {
    if (!begin(from)) return;
  } else {
    clearTimer();
    runGeneration++;
  }

  runMode.set('step');
  advance();
}

/** Stops the run and restores the edges it animated. */
export function stopRun(record = true): void {
  clearTimer();
  runGeneration++;

  const current = runCurrent();

  if (current) flow.updateNodeData(current, { running: false });

  restoreAnimated();
  runGraph = emptyRunGraph();
  runStatus.set('idle');
  runCurrent.set(null);
  runStep.set(0);
  runOrder.set([]);

  if (record) recordEvent('run', 'run stop', '');
}
