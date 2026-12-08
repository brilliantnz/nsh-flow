// The run simulator: walks the graph from its roots (or one node), marks the
// active node and its outgoing edges, and can play automatically or step.
import { computed, signal } from 'nsh';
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

/** The node the simulation is standing on, for the flow-space overlay. */
export const runCurrentNode = computed(() => nodeById(runCurrent()));

let timer: number | null = null;
let originalAnimated = new Map<string, boolean>();

function clearTimer(): void {
  if (timer !== null) {
    clearTimeout(timer);
    timer = null;
  }
}

function computeOrder(from?: string): string[] {
  const all = flow.getNodes().filter((node) => nodeKind(node) !== 'group');
  const known = new Set(all.map((node) => node.id));
  const incoming = new Map<string, number>(all.map((node) => [node.id, 0]));

  flow.getEdges().forEach((edge) => {
    if (incoming.has(edge.target)) {
      incoming.set(edge.target, (incoming.get(edge.target) ?? 0) + 1);
    }
  });

  const roots =
    from && known.has(from)
      ? [from]
      : all.filter((node) => (incoming.get(node.id) ?? 0) === 0).map((node) => node.id);
  const queue = [...roots];
  const seen = new Set<string>();
  const order: string[] = [];

  while (queue.length > 0) {
    const id = queue.shift() as string;

    if (seen.has(id) || !known.has(id)) continue;

    seen.add(id);
    order.push(id);
    flow
      .getEdges()
      .filter((edge) => edge.source === id)
      .forEach((edge) => {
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

  const order = computeOrder(from);

  if (order.length === 0) return false;

  originalAnimated = new Map(flow.getEdges().map((edge) => [edge.id, Boolean(edge.animated)]));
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
  flow
    .getEdges()
    .filter((edge) => edge.source === id)
    .forEach((edge) => flow.updateEdge(edge.id, { animated: true }));
  recordEvent('run', 'step', `${step + 1}/${order.length} ${id}`);

  if (runMode() === 'auto') {
    timer = setTimeout(() => {
      timer = null;
      advance();
    }, runSpeed());
  }
}

function finish(): void {
  const current = runCurrent();

  if (current) flow.updateNodeData(current, { running: false });

  restoreAnimated();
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
  }

  runMode.set('step');
  advance();
}

/** Stops the run and restores the edges it animated. */
export function stopRun(record = true): void {
  clearTimer();

  const current = runCurrent();

  if (current) flow.updateNodeData(current, { running: false });

  restoreAnimated();
  runStatus.set('idle');
  runCurrent.set(null);
  runStep.set(0);
  runOrder.set([]);

  if (record) recordEvent('run', 'run stop', '');
}
