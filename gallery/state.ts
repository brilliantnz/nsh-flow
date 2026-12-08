import { platform, setTheme, signal, type Theme } from 'nsh';
import {
  Controller,
  type BackgroundVariant,
  type Connection,
  type ConnectionLineKind,
  type ConnectionMode,
  type ConnectionRule,
  type ControllerEdge,
  type ControllerEdgePatch,
  type ControllerNode,
  type ControllerNodePatch,
  type EdgeRender,
  type NodeRender,
  type NodeResizeEvent,
  type PanOnScrollMode,
  type Rect,
  type SelectionMode,
  type ToolbarAlign,
  type ToolbarPosition,
  type Viewport,
  type ZIndexMode,
} from 'nsh-flow';

// The controller owns the graph; NshFlowView draws it, mirrors its changes and
// writes drags back. Two nodes start selected so a drag of one moves both;
// the last nodes are pinned in place so a drag on them falls through to the
// canvas pan. The fallback node box is 150 × 56 flow points, so the demo
// states that size explicitly.
const NODE_WIDTH = 150;
const NODE_HEIGHT = 56;

const initialNodes: ControllerNode[] = [
  {
    id: 'a',
    x: 60,
    y: 80,
    width: NODE_WIDTH,
    height: NODE_HEIGHT,
    selected: true,
    label: 'Intake',
    draggable: null,
    data: { label: 'Intake' },
  },
  {
    id: 'b',
    x: 300,
    y: 200,
    width: NODE_WIDTH,
    height: NODE_HEIGHT,
    selected: true,
    label: 'Review',
    draggable: null,
    data: { label: 'Review' },
  },
  {
    id: 'c',
    x: 560,
    y: 100,
    width: NODE_WIDTH,
    height: NODE_HEIGHT,
    selected: false,
    label: 'Publish',
    draggable: null,
    data: { label: 'Publish' },
  },
  {
    id: 'd',
    x: 300,
    y: 300,
    width: NODE_WIDTH,
    height: NODE_HEIGHT,
    selected: false,
    label: 'Archive',
    draggable: false,
    data: { label: 'Archive' },
  },
  {
    id: 'e',
    x: 40,
    y: 300,
    width: NODE_WIDTH,
    height: NODE_HEIGHT,
    selected: false,
    label: 'Route A',
    draggable: false,
    data: { label: 'Route A' },
  },
  {
    id: 'f',
    x: 40,
    y: 180,
    width: NODE_WIDTH,
    height: NODE_HEIGHT,
    selected: false,
    label: 'Route B',
    draggable: false,
    data: { label: 'Route B' },
  },
];

// Every edge names the handles its ends use. `a-b` starts selected, so its
// reconnect endpoints are visible: dragging one rewrites the edge and
// regenerates its id.
const initialEdges: ControllerEdge[] = [
  {
    id: 'a-b',
    source: 'a',
    sourceHandle: 'out',
    target: 'b',
    targetHandle: 'in',
    selected: true,
    kind: 'bezier',
    markerStart: { kind: 'arrow' },
    markerEnd: { kind: 'arrowClosed', color: '#dc2626' },
    data: null,
  },
  {
    id: 'b-c',
    source: 'b',
    sourceHandle: 'out',
    target: 'c',
    targetHandle: 'in',
    selected: false,
    kind: 'straight',
    label: 'Approved',
    data: null,
  },
  {
    id: 'b-d',
    source: 'b',
    sourceHandle: 'out',
    target: 'd',
    targetHandle: 'in',
    selected: false,
    kind: 'step',
    pathOptions: { offset: 24 },
    data: null,
  },
  {
    id: 'e-f',
    source: 'e',
    sourceHandle: 'out',
    target: 'f',
    targetHandle: 'in',
    selected: false,
    kind: 'smoothStep',
    pathOptions: { borderRadius: 10, offset: 24, stepPosition: 0.3 },
    animated: true,
    data: null,
  },
  {
    id: 'f-e',
    source: 'f',
    sourceHandle: 'out',
    target: 'e',
    targetHandle: 'in',
    selected: false,
    kind: 'simpleBezier',
    data: null,
  },
];

// At most two connections per from handle. Pairing, cycles and node kinds
// keep their library defaults; the edge-options page adds the mode it toggles.
export const CONNECTION_RULE: ConnectionRule = {
  maxConnections: 2,
};

export const IDENTITY: Viewport = { x: 0, y: 0, zoom: 1 };

// The theme switch proves every surface reads the app's theme: a different
// radius, primary, border, and muted surface at once. The default is nsh's
// neutral theme (no `nsh.json` `"theme"`); `setTheme(null)` restores it.
const SAMPLE_THEME: Theme = {
  cssVars: {
    theme: { radius: '0.25rem', 'nshf-edge-width': '3px', 'nshf-chrome-padding': '14px' },
    light: {
      background: '#f8fafc',
      foreground: '#0f172a',
      card: '#eff6ff',
      'card-foreground': '#0f172a',
      popover: '#ffffff',
      'popover-foreground': '#0f172a',
      primary: '#2563eb',
      'primary-foreground': '#ffffff',
      secondary: '#dbeafe',
      'secondary-foreground': '#0f172a',
      muted: '#dbeafe',
      'muted-foreground': '#1d4ed8',
      accent: '#dbeafe',
      'accent-foreground': '#0f172a',
      destructive: '#dc2626',
      border: '#93c5fd',
      input: '#bfdbfe',
      ring: '#2563eb',
      'nshf-node-background': '#fde68a',
      'nshf-node-border': '#b45309',
    },
    dark: {
      background: '#0b1120',
      foreground: '#e2e8f0',
      card: '#172554',
      'card-foreground': '#e2e8f0',
      popover: '#0f172a',
      'popover-foreground': '#e2e8f0',
      primary: '#60a5fa',
      'primary-foreground': '#0f172a',
      'nshf-node-background': '#78350f',
      secondary: '#1e3a8a',
      'secondary-foreground': '#e2e8f0',
      muted: '#1e3a8a',
      'muted-foreground': '#bfdbfe',
      accent: '#1e3a8a',
      'accent-foreground': '#e2e8f0',
      destructive: '#f87171',
      border: '#1e40af',
      input: '#1e3a8a',
      ring: '#60a5fa',
    },
  },
};
// The flow-space rectangle every dragged node box stays inside. It is roomy
// for the demo's normal drags and reachable by the extent test.
export const EXTENT = { x: 0, y: 0, width: 760, height: 360 };

// The grid a committed drag rounds to.
export const GRID = { x: 20, y: 20 };

// Edges as `id sourceHandle>targetHandle` pairs; `*` marks a selected edge.
// The showcase-only and on-demand demo edges stay out of this line so it keeps
// its original height; their routes show in the absolute `edge-kinds` readout.
export const REGISTRY_EDGE_ID = 'gallery-edge-demo';
export const OPTION_EDGE_ID = 'option-edge';
export const FLAG_EDGE_ID = 'flag-edge';
const READOUT_EDGES = new Set(['e-f', 'f-e', REGISTRY_EDGE_ID, OPTION_EDGE_ID, FLAG_EDGE_ID]);
const READOUT_NODES = new Set(['a', 'b', 'c', 'd']);

// The controller owns the graph for the life of the module.
export const flow = new Controller({
  initialNodes,
  initialEdges,
});

// The readouts live above the views so switching sections keeps them current.
export const viewport = signal<Viewport>(flow.getViewport());
export const positions = signal(positionsText(flow.getNodes()));
export const sizes = signal(sizesText(flow.getNodes()));
export const edges = signal(edgesText(flow.getEdges()));
export const edgeKinds = signal(edgeKindsText(flow.getEdges()));
export const lastEvent = signal('event -');
export const lastConnection = signal('none');
export const lastEnd = signal('none');
export const lastStart = signal('none');
export const lastDelete = signal('none');
export const lastResize = signal('none');
export const grid = signal<BackgroundVariant>('dots');
export const themeName = signal<'default' | 'sample'>('default');

// Panels page: the toolbar values cycle through every position and align.
export const NODE_TOOLBAR_NODE = 'a';
export const NODE_TOOLBAR_GROUP = ['a', 'b'];
export const EDGE_TOOLBAR_EDGE = 'a-b';
export const TOOLBAR_POSITIONS: ToolbarPosition[] = ['top', 'right', 'bottom', 'left'];
export const TOOLBAR_ALIGNS: ToolbarAlign[] = ['start', 'center', 'end'];
export const nodeToolbarPosition = signal<ToolbarPosition>('top');
export const nodeToolbarAlign = signal<ToolbarAlign>('center');
export const edgeToolbarPosition = signal<ToolbarPosition>('top');
export const edgeToolbarAlign = signal<ToolbarAlign>('center');

// Panels page: the minimap extras and the node its press reports.
export const minimapEdges = signal(false);
export const minimapInverse = signal(false);
export const minimapPress = signal('minimap press none');

export function toggleMinimapEdges(): void {
  minimapEdges.update((current) => !current);
}

export function toggleMinimapInverse(): void {
  minimapInverse.update((current) => !current);
}

export function recordMinimapPress(node: { id: string }): void {
  minimapPress.set(`minimap press ${node.id}`);
}

// Resize-controls page: the guard, visibility and the lifecycle readouts.
export const controlVisible = signal(true);
export const controlReject = signal(false);
export const controlStart = signal('start none');
export const controlCommit = signal('commit none');
export const controlEnd = signal('end none');

// Panels page: the controls callbacks and the custom control button.
export const controlEvents = signal('controls: none');
export const customPresses = signal(0);

export function recordControlZoom(): void {
  controlEvents.set(`controls: zoom ${flow.getZoom().toFixed(2)}`);
}

export function recordControlFit(): void {
  controlEvents.set('controls: fit');
}

export function recordControlInteractive(interactive: string): void {
  controlEvents.set(`controls: interactive ${interactive}`);
}

export function recordCustomPress(): void {
  customPresses.update((count) => count + 1);
}

// Registries page: the on-demand custom items.
export const REGISTRY_NODE_ID = 'g1';
export const registryReadout = signal('custom nodes: none · custom edges: none');

// Z-index page: the paint-order mode and the built-in node kinds.
export const Z_INDEX_MODES: ZIndexMode[] = ['basic', 'auto', 'manual'];
export const zIndexMode = signal<ZIndexMode>('basic');
export const kindReadout = signal('kinds: none');

export function cycleZIndexMode(): void {
  const at = Z_INDEX_MODES.indexOf(zIndexMode());
  zIndexMode.set(Z_INDEX_MODES[(at + 1) % Z_INDEX_MODES.length]);
}

export function addKindNodes(): void {
  flow.addNodes([
    {
      id: 'kind-in',
      x: 620,
      y: 20,
      width: 120,
      height: 48,
      selected: false,
      label: 'Input node',
      kind: 'input',
      data: { label: 'Input node' },
    },
    {
      id: 'kind-out',
      x: 620,
      y: 170,
      width: 120,
      height: 48,
      selected: false,
      label: 'Output node',
      kind: 'output',
      data: { label: 'Output node' },
    },
    {
      id: 'kind-group',
      x: 560,
      y: 300,
      width: 180,
      height: 56,
      selected: false,
      label: 'Group node',
      kind: 'group',
      data: { label: 'Group node' },
    },
  ]);

  kindReadout.set('kinds: input, output, group');
}

// Sub-flows page: a group added on demand and the child's placed box.
export const SUBFLOW_GROUP_ID = 'sg';
export const SUBFLOW_CHILD_ID = 'sg1';
export const subflowReadout = signal('subflow: none');

// Edge-options page: the live view options and the demo edge's flags.
export const CONNECTION_LINE_KINDS: ConnectionLineKind[] = [
  'bezier',
  'straight',
  'step',
  'smoothStep',
  'simpleBezier',
];
export const OPTION_CONNECTION_RADIUS = 28;
export const OPTION_RECONNECT_RADIUS = 14;
export const OPTION_LINE_CONTAINER_CLASS = 'opacity-80';
export const connectionLineKind = signal<ConnectionLineKind>('bezier');
export const connectionMode = signal<ConnectionMode>('strict');
export const edgesReconnectable = signal(true);
export const optionEdgeReadout = signal('demo edge: none');

// Flags page: the on-demand demo node and edge.
export const FLAG_NODE_ID = 'flag-node';
export const flagNodeReadout = signal('demo node: none');
export const flagEdgeReadout = signal('demo edge: none');

// The stops are kept for the module's life; a listener must outlive a single
// view so it can keep mirroring the controller's state while other views show.
const subscriptions: (() => void)[] = [];

subscriptions.push(flow.onViewportChange((next) => viewport.set(next)));
subscriptions.push(
  flow.onNodesChange((nodes) => {
    positions.set(positionsText(nodes));
    sizes.set(sizesText(nodes));
    refreshRegistryReadout();
    refreshFlagNodeReadout();
    refreshFlagEdgeReadout();
  }),
);
subscriptions.push(
  flow.onEdgesChange((next) => {
    edges.set(edgesText(next));
    edgeKinds.set(edgeKindsText(next));
    refreshRegistryReadout();
    refreshOptionEdgeReadout();
    refreshFlagEdgeReadout();
  }),
);

// The readouts that describe a whole page start with the graph they see.
refreshRegistryReadout();
refreshOptionEdgeReadout();
refreshFlagNodeReadout();
refreshFlagEdgeReadout();

// Rounds a viewport offset for the readout and folds negative zero into zero:
// a zoom round trip can land a hair below zero, which would print as "-0".
function viewportOffset(value: number): number {
  const rounded = Math.round(value);

  return rounded === 0 ? 0 : rounded;
}

export function formatViewport(value: Viewport): string {
  return `x ${viewportOffset(value.x)} · y ${viewportOffset(value.y)} · zoom ${value.zoom.toFixed(2)}`;
}

// The positions readout, with `*` marking a selected node. Tests read flow
// geometry from it: an identity viewport makes a screen delta equal a flow
// delta.
function positionsText(nodes: ControllerNode[]): string {
  return nodes
    .filter((node) => READOUT_NODES.has(node.id))
    .map(
      (node) => `${node.id} ${Math.round(node.x)},${Math.round(node.y)}${node.selected ? '*' : ''}`,
    )
    .join(' · ');
}

// The sizes readout: each node's explicit box, so a resize is visible.
function sizesText(nodes: ControllerNode[]): string {
  return nodes
    .filter((node) => READOUT_NODES.has(node.id))
    .map(
      (node) =>
        `${node.id} ${Math.round(node.width ?? NODE_WIDTH)}x${Math.round(node.height ?? NODE_HEIGHT)}`,
    )
    .join(' · ');
}

function edgesText(current: ControllerEdge[]): string {
  return current
    .filter((edge) => !READOUT_EDGES.has(edge.id))
    .map(
      (edge) =>
        `${edge.id} ${edge.source}:${edge.sourceHandle ?? '-'}>${edge.target}:${edge.targetHandle ?? '-'}${edge.selected ? '*' : ''}`,
    )
    .join(' · ');
}

// Every edge's route and markers, so tests see the paint configuration.
function edgeKindsText(current: ControllerEdge[]): string {
  return current
    .map((edge) => {
      const markers = [
        edge.markerStart
          ? `start ${edge.markerStart.kind}${edge.markerStart.color ? ` ${edge.markerStart.color}` : ''}`
          : '',
        edge.markerEnd
          ? `end ${edge.markerEnd.kind}${edge.markerEnd.color ? ` ${edge.markerEnd.color}` : ''}`
          : '',
      ]
        .filter(Boolean)
        .join(' ');

      const label = edge.label ? ` label ${edge.label}` : '';
      const animated = edge.animated ? ' animated' : '';

      return `${edge.id} ${edge.kind ?? 'default'}${label}${animated}${markers ? ` ${markers}` : ''}`;
    })
    .join(' · ');
}

export function formatConnection(connection: Connection): string {
  return `${connection.source}:${connection.sourceHandle ?? '-'} → ${connection.target}:${connection.targetHandle ?? '-'}`;
}

export function recordEvent(line: string): void {
  lastEvent.update((current) => `${current} · ${line}`);
}

export function panViewport(): void {
  const current = viewport();

  flow.setViewport({ x: current.x + 40, y: current.y + 20, zoom: current.zoom });
}

export function resetViewport(): void {
  flow.setViewport(IDENTITY);
}

export function toggleGrid(): void {
  grid.update((current) => (current === 'dots' ? 'lines' : current === 'lines' ? 'cross' : 'dots'));
}

export function toggleTheme(): void {
  if (themeName() === 'default') {
    setTheme(SAMPLE_THEME);
    themeName.set('sample');
  } else {
    setTheme(null);
    themeName.set('default');
  }
}

// The next value in a fixed list, wrapping at the end.
function nextIn<T>(values: readonly T[], current: T): T {
  const index = values.indexOf(current);

  return values[(index + 1) % values.length];
}

export function cycleNodeToolbarPosition(): void {
  nodeToolbarPosition.update((current) => nextIn(TOOLBAR_POSITIONS, current));
}

export function cycleNodeToolbarAlign(): void {
  nodeToolbarAlign.update((current) => nextIn(TOOLBAR_ALIGNS, current));
}

export function cycleEdgeToolbarPosition(): void {
  edgeToolbarPosition.update((current) => nextIn(TOOLBAR_POSITIONS, current));
}

export function cycleEdgeToolbarAlign(): void {
  edgeToolbarAlign.update((current) => nextIn(TOOLBAR_ALIGNS, current));
}

export function formatToolbar(
  prefix: string,
  position: ToolbarPosition,
  align: ToolbarAlign,
): string {
  return `${prefix}: ${position} ${align}`;
}

// Resize-controls page.
export function toggleControlVisible(): void {
  controlVisible.update((current) => !current);
}

export function toggleControlReject(): void {
  controlReject.update((current) => !current);
}

function resizeEventText(prefix: string, event: NodeResizeEvent): string {
  return `${prefix} ${event.node.id} ${Math.round(event.params.width)}x${Math.round(event.params.height)}`;
}

export function recordControlStart(event: NodeResizeEvent): void {
  controlStart.set(resizeEventText('start', event));
}

export function recordControlCommit(event: NodeResizeEvent): void {
  controlCommit.set(resizeEventText('commit', event));
}

export function recordControlEnd(event: NodeResizeEvent): void {
  controlEnd.set(resizeEventText('end', event));
}

export function formatControlGuard(): string {
  return controlReject() ? 'guard: reject' : 'guard: allow';
}

// Registries page.
function refreshRegistryReadout(): void {
  const nodes = flow
    .getNodes()
    .filter((node) => node.kind === 'gallery-node')
    .map((node) => node.id);
  const edges = flow
    .getEdges()
    .filter((edge) => edge.edgeType === 'gallery-edge')
    .map((edge) => edge.id);

  registryReadout.set(
    `custom nodes: ${nodes.join(', ') || 'none'} · custom edges: ${edges.join(', ') || 'none'}`,
  );
}

export function addRegistryNode(): void {
  flow.addNodes([
    {
      id: REGISTRY_NODE_ID,
      x: 640,
      y: 240,
      width: NODE_WIDTH,
      height: NODE_HEIGHT,
      selected: false,
      label: 'Gallery node',
      kind: 'gallery-node',
      data: { label: 'Gallery node' },
    },
  ]);
  refreshRegistryReadout();
}

export function addSubflowNodes(): void {
  flow.addNodes([
    {
      id: SUBFLOW_GROUP_ID,
      x: 620,
      y: 320,
      width: 320,
      height: 200,
      selected: false,
      label: 'Group',
      data: { label: 'Group' },
    },
    {
      id: SUBFLOW_CHILD_ID,
      x: 30,
      y: 30,
      width: 160,
      height: 56,
      selected: false,
      label: 'Child',
      parentId: SUBFLOW_GROUP_ID,
      extent: 'parent',
      data: { label: 'Child' },
    },
  ]);

  // `measure` resolves the parent chain, so the child reports its flow box.
  const box = flow.measure([SUBFLOW_CHILD_ID])[0];
  subflowReadout.set(
    box
      ? `child box ${Math.round(box.x)},${Math.round(box.y)} ${Math.round(box.width)}x${Math.round(box.height)}`
      : 'child box none',
  );
}

export function addRegistryEdge(): void {
  flow.addEdges([
    {
      id: REGISTRY_EDGE_ID,
      source: REGISTRY_NODE_ID,
      sourceHandle: 'out',
      target: 'c',
      targetHandle: 'in',
      selected: false,
      kind: 'straight',
      edgeType: 'gallery-edge',
      data: null,
    },
  ]);
  refreshRegistryReadout();
}

// Edge-options page.
function booleanText(value: boolean): string {
  return value ? 'on' : 'off';
}

function refreshOptionEdgeReadout(): void {
  const edge = flow.getEdge(OPTION_EDGE_ID);
  const line = `line ${connectionLineKind()}`;
  const mode = `mode ${connectionMode()}`;
  const reconnect = `reconnect ${booleanText(edgesReconnectable())}`;

  if (!edge) {
    optionEdgeReadout.set(`${line} · ${mode} · ${reconnect} · demo edge: none`);

    return;
  }

  const path = edge.pathOptions;
  const marker = edge.markerEnd;
  const center = path?.center ? `${Math.round(path.center.x)},${Math.round(path.center.y)}` : '-';
  const markerSize = marker ? `${marker.width ?? 12.5}x${marker.height ?? 12.5}` : '-';

  optionEdgeReadout.set(
    [
      line,
      mode,
      reconnect,
      `edge ${edge.id}`,
      `selectable ${booleanText(edge.selectable ?? true)}`,
      `deletable ${booleanText(edge.deletable ?? true)}`,
      `focusable ${booleanText(edge.focusable ?? true)}`,
      `reconnectable ${booleanText(edge.reconnectable ?? true)}`,
      `hidden ${booleanText(edge.hidden ?? false)}`,
      `animated ${booleanText(edge.animated ?? false)}`,
      `labelBg ${booleanText(edge.labelShowBg ?? true)}`,
      `padding ${edge.labelBgPadding ?? 4}`,
      `radius ${edge.labelBgRadius ?? 2}`,
      `interaction ${edge.interactionWidth ?? 20}`,
      `z ${edge.zIndex ?? 0}`,
      `aria ${edge.ariaLabel ?? '-'}`,
      `role ${edge.ariaRole ?? '-'}`,
      `type ${edge.edgeType ?? '-'}`,
      `curvature ${path?.curvature ?? 0.25}`,
      `center ${center}`,
      `marker ${marker ? `${marker.kind} ${markerSize}` : '-'}`,
    ].join(' · '),
  );
}

export function cycleConnectionLineKind(): void {
  connectionLineKind.update((current) => nextIn(CONNECTION_LINE_KINDS, current));
  refreshOptionEdgeReadout();
}

export function toggleConnectionMode(): void {
  connectionMode.update((current) => (current === 'strict' ? 'loose' : 'strict'));
  refreshOptionEdgeReadout();
}

export function toggleEdgesReconnectable(): void {
  edgesReconnectable.update((current) => !current);
  refreshOptionEdgeReadout();
}

export function addOptionEdge(): void {
  flow.addEdges([
    {
      id: OPTION_EDGE_ID,
      source: 'a',
      sourceHandle: 'out',
      target: 'd',
      targetHandle: 'in',
      selected: false,
      kind: 'bezier',
      label: 'Option edge',
      pathOptions: { curvature: 0.4, center: { x: 400, y: 220 } },
      markerEnd: { kind: 'arrowClosed', width: 20, height: 14 },
      edgeType: 'gallery-edge',
      data: { note: 'option demo' },
      labelShowBg: true,
      labelBgPadding: 6,
      labelBgRadius: 4,
      interactionWidth: 24,
      zIndex: 1,
      ariaLabel: 'Option demo edge',
      ariaRole: 'listitem',
    },
  ]);
  refreshOptionEdgeReadout();
}

type OptionEdgeFlag =
  | 'selectable'
  | 'deletable'
  | 'focusable'
  | 'reconnectable'
  | 'hidden'
  | 'animated'
  | 'labelShowBg';

const OPTION_EDGE_FLAG_DEFAULTS: Record<OptionEdgeFlag, boolean> = {
  selectable: true,
  deletable: true,
  focusable: true,
  reconnectable: true,
  hidden: false,
  animated: false,
  labelShowBg: true,
};

function optionEdgeFlagPatch(flag: OptionEdgeFlag, value: boolean): ControllerEdgePatch {
  switch (flag) {
    case 'selectable':
      return { selectable: value };
    case 'deletable':
      return { deletable: value };
    case 'focusable':
      return { focusable: value };
    case 'reconnectable':
      return { reconnectable: value };
    case 'hidden':
      return { hidden: value };
    case 'animated':
      return { animated: value };
    case 'labelShowBg':
      return { labelShowBg: value };
  }
}

export function toggleOptionEdgeFlag(flag: OptionEdgeFlag): void {
  const edge = flow.getEdge(OPTION_EDGE_ID);

  if (!edge) {
    return;
  }

  const current = edge[flag] ?? OPTION_EDGE_FLAG_DEFAULTS[flag];
  flow.updateEdge(OPTION_EDGE_ID, optionEdgeFlagPatch(flag, !current));
  refreshOptionEdgeReadout();
}

export function cycleOptionEdgePadding(): void {
  const edge = flow.getEdge(OPTION_EDGE_ID);

  if (!edge) {
    return;
  }

  flow.updateEdge(OPTION_EDGE_ID, { labelBgPadding: (edge.labelBgPadding ?? 4) === 6 ? 2 : 6 });
  refreshOptionEdgeReadout();
}

export function cycleOptionEdgeRadius(): void {
  const edge = flow.getEdge(OPTION_EDGE_ID);

  if (!edge) {
    return;
  }

  flow.updateEdge(OPTION_EDGE_ID, { labelBgRadius: (edge.labelBgRadius ?? 2) === 4 ? 2 : 4 });
  refreshOptionEdgeReadout();
}

export function cycleOptionEdgeInteractionWidth(): void {
  const edge = flow.getEdge(OPTION_EDGE_ID);

  if (!edge) {
    return;
  }

  flow.updateEdge(OPTION_EDGE_ID, {
    interactionWidth: (edge.interactionWidth ?? 20) === 24 ? 8 : 24,
  });
  refreshOptionEdgeReadout();
}

export function cycleOptionEdgeZIndex(): void {
  const edge = flow.getEdge(OPTION_EDGE_ID);

  if (!edge) {
    return;
  }

  flow.updateEdge(OPTION_EDGE_ID, { zIndex: (edge.zIndex ?? 0) === 1 ? 0 : 1 });
  refreshOptionEdgeReadout();
}

export function cycleOptionEdgeMetadata(): void {
  const edge = flow.getEdge(OPTION_EDGE_ID);

  if (!edge) {
    return;
  }

  const named = edge.ariaLabel !== null && edge.ariaLabel !== undefined;
  flow.updateEdge(
    OPTION_EDGE_ID,
    named
      ? { ariaLabel: null, ariaRole: null, edgeType: null }
      : { ariaLabel: 'Option demo edge', ariaRole: 'listitem', edgeType: 'gallery-edge' },
  );
  refreshOptionEdgeReadout();
}

// Flags page: the demo node and edge carry the flags the readouts name.
export function addFlagDemo(): void {
  flow.addNodes([
    {
      id: FLAG_NODE_ID,
      x: 640,
      y: 80,
      width: NODE_WIDTH,
      height: NODE_HEIGHT,
      selected: false,
      label: 'Flag node',
      kind: 'flag-kind',
      zIndex: 2,
      sourcePosition: 'right',
      targetPosition: 'left',
      ariaLabel: 'Flag demo node',
      ariaRole: 'group',
      data: { role: 'demo' },
    },
  ]);
  flow.addEdges([
    {
      id: FLAG_EDGE_ID,
      source: FLAG_NODE_ID,
      sourceHandle: 'out',
      target: 'c',
      targetHandle: 'in',
      selected: false,
      kind: 'straight',
      label: 'Flag edge',
      data: { weight: 3 },
      interactionWidth: 18,
      zIndex: 2,
      animated: true,
      labelShowBg: true,
      labelBgPadding: 6,
      labelBgRadius: 4,
      ariaLabel: 'Flag demo edge',
      ariaRole: 'listitem',
      edgeType: 'flag-edge',
    },
  ]);
  refreshFlagNodeReadout();
  refreshFlagEdgeReadout();
}

function refreshFlagNodeReadout(): void {
  const node = flow.getNode(FLAG_NODE_ID);

  if (!node) {
    flagNodeReadout.set('demo node: none');

    return;
  }

  flagNodeReadout.set(
    [
      `node ${node.id}`,
      `at ${Math.round(node.x)},${Math.round(node.y)}`,
      `kind ${node.kind ?? '-'}`,
      `hidden ${booleanText(node.hidden ?? false)}`,
      `connectable ${booleanText(node.connectable ?? true)}`,
      `selectable ${booleanText(node.selectable ?? true)}`,
      `focusable ${booleanText(node.focusable ?? true)}`,
      `draggable ${booleanText(node.draggable ?? true)}`,
      `z ${node.zIndex ?? 0}`,
      `source ${node.sourcePosition ?? '-'}`,
      `target ${node.targetPosition ?? '-'}`,
      `aria ${node.ariaLabel ?? '-'}`,
      `role ${node.ariaRole ?? '-'}`,
      `data ${JSON.stringify(node.data ?? null)}`,
    ].join(' · '),
  );
}

function refreshFlagEdgeReadout(): void {
  const edge = flow.getEdge(FLAG_EDGE_ID);

  if (!edge) {
    flagEdgeReadout.set('demo edge: none');

    return;
  }

  flagEdgeReadout.set(
    [
      `edge ${edge.id}`,
      `hidden ${booleanText(edge.hidden ?? false)}`,
      `selectable ${booleanText(edge.selectable ?? true)}`,
      `deletable ${booleanText(edge.deletable ?? true)}`,
      `focusable ${booleanText(edge.focusable ?? true)}`,
      `reconnectable ${booleanText(edge.reconnectable ?? true)}`,
      `animated ${booleanText(edge.animated ?? false)}`,
      `labelBg ${booleanText(edge.labelShowBg ?? true)}`,
      `padding ${edge.labelBgPadding ?? 4}`,
      `radius ${edge.labelBgRadius ?? 2}`,
      `interaction ${edge.interactionWidth ?? 20}`,
      `z ${edge.zIndex ?? 0}`,
      `aria ${edge.ariaLabel ?? '-'}`,
      `role ${edge.ariaRole ?? '-'}`,
      `type ${edge.edgeType ?? '-'}`,
      `data ${JSON.stringify(edge.data ?? null)}`,
    ].join(' · '),
  );
}

type FlagNodeToggle = 'hidden' | 'connectable' | 'selectable' | 'focusable' | 'draggable';

const FLAG_NODE_DEFAULTS: Record<FlagNodeToggle, boolean> = {
  hidden: false,
  connectable: true,
  selectable: true,
  focusable: true,
  draggable: true,
};

function flagNodePatch(flag: FlagNodeToggle, value: boolean): ControllerNodePatch {
  switch (flag) {
    case 'hidden':
      return { hidden: value };
    case 'connectable':
      return { connectable: value };
    case 'selectable':
      return { selectable: value };
    case 'focusable':
      return { focusable: value };
    case 'draggable':
      return { draggable: value };
  }
}

export function toggleFlagNode(flag: FlagNodeToggle): void {
  const node = flow.getNode(FLAG_NODE_ID);

  if (!node) {
    return;
  }

  const current = node[flag] ?? FLAG_NODE_DEFAULTS[flag];
  flow.updateNode(FLAG_NODE_ID, flagNodePatch(flag, !current));
  refreshFlagNodeReadout();
}

type FlagEdgeToggle =
  | 'hidden'
  | 'selectable'
  | 'deletable'
  | 'focusable'
  | 'reconnectable'
  | 'animated'
  | 'labelShowBg';

const FLAG_EDGE_DEFAULTS: Record<FlagEdgeToggle, boolean> = {
  hidden: false,
  selectable: true,
  deletable: true,
  focusable: true,
  reconnectable: true,
  animated: false,
  labelShowBg: true,
};

function flagEdgePatch(flag: FlagEdgeToggle, value: boolean): ControllerEdgePatch {
  switch (flag) {
    case 'hidden':
      return { hidden: value };
    case 'selectable':
      return { selectable: value };
    case 'deletable':
      return { deletable: value };
    case 'focusable':
      return { focusable: value };
    case 'reconnectable':
      return { reconnectable: value };
    case 'animated':
      return { animated: value };
    case 'labelShowBg':
      return { labelShowBg: value };
  }
}

export function toggleFlagEdge(flag: FlagEdgeToggle): void {
  const edge = flow.getEdge(FLAG_EDGE_ID);

  if (!edge) {
    return;
  }

  const current = edge[flag] ?? FLAG_EDGE_DEFAULTS[flag];
  flow.updateEdge(FLAG_EDGE_ID, flagEdgePatch(flag, !current));
  refreshFlagEdgeReadout();
}

// Viewport-options page: the view props whose values the page cycles.
export const panOnScroll = signal(false);
export const panOnScrollMode = signal<PanOnScrollMode>('free');
export const panOnScrollSpeed = signal(1);
export const zoomOnScroll = signal(true);
export const zoomOnPinch = signal(true);
export const zoomOnDoubleClick = signal(true);
export const viewInteractive = signal(true);
export const panOnDrag = signal(true);
export const translateExtentEnabled = signal(false);
export const onlyRenderVisible = signal(false);
export const animateViewport = signal(true);
export const viewMinZoom = signal(0.5);
export const viewMaxZoom = signal(2);
// The corner form of the reference's `CoordinateExtent`.
export const VIEW_TRANSLATE_EXTENT: [[number, number], [number, number]] = [
  [0, 0],
  [600, 300],
];

export function togglePanOnScroll(): void {
  panOnScroll.update((current) => !current);
}

export function cyclePanOnScrollMode(): void {
  panOnScrollMode.update((current) =>
    nextIn<PanOnScrollMode>(['free', 'vertical', 'horizontal'], current),
  );
}

export function cyclePanOnScrollSpeed(): void {
  panOnScrollSpeed.update((current) => (current === 1 ? 2 : 1));
}

export function toggleZoomOnScroll(): void {
  zoomOnScroll.update((current) => !current);
}

export function toggleZoomOnPinch(): void {
  zoomOnPinch.update((current) => !current);
}

export function toggleZoomOnDoubleClick(): void {
  zoomOnDoubleClick.update((current) => !current);
}

export function toggleViewInteractive(): void {
  viewInteractive.update((current) => !current);
}

export function togglePanOnDrag(): void {
  panOnDrag.update((current) => !current);
}

export function toggleTranslateExtent(): void {
  translateExtentEnabled.update((current) => !current);
}

export function toggleOnlyRenderVisible(): void {
  onlyRenderVisible.update((current) => !current);
}

export function toggleAnimateViewport(): void {
  animateViewport.update((current) => !current);
}

export function cycleViewMinZoom(): void {
  viewMinZoom.update((current) => (current === 0.5 ? 0.75 : 0.5));
}

export function cycleViewMaxZoom(): void {
  viewMaxZoom.update((current) => (current === 2 ? 1.5 : 2));
}

function stateText(value: boolean): string {
  return value ? 'on' : 'off';
}

export function formatViewportOptions(): string {
  return [
    `panOnScroll ${stateText(panOnScroll())}`,
    `mode ${panOnScrollMode()}`,
    `speed ${panOnScrollSpeed()}`,
    `zoomOnScroll ${stateText(zoomOnScroll())}`,
    `zoomOnPinch ${stateText(zoomOnPinch())}`,
    `zoomOnDoubleClick ${stateText(zoomOnDoubleClick())}`,
    `interactive ${stateText(viewInteractive())}`,
    `panOnDrag ${stateText(panOnDrag())}`,
    `translateExtent ${translateExtentEnabled() ? '600x300' : 'none'}`,
    `onlyRenderVisible ${stateText(onlyRenderVisible())}`,
    `animateViewport ${stateText(animateViewport())}`,
    `minZoom ${viewMinZoom()} · maxZoom ${viewMaxZoom()}`,
  ].join(' · ');
}

// Interaction page: the press, keyboard and auto-pan gates.
export const nodesDraggable = signal(true);
export const nodesConnectable = signal(true);
export const selectNodesOnDrag = signal(true);
export const selectionMode = signal<SelectionMode>('partial');
export const selectionKey = signal<string | null>('Shift');
export const multiSelectionKey = signal<string | null>(
  platform.os === 'macos' || platform.os === 'ios' ? 'Meta' : 'Control',
);
export const zoomActivationKey = signal<string | null>(null);
export const panActivationKey = signal<string | null>(null);
export const nodesFocusable = signal(true);
export const edgesFocusable = signal(true);
export const disableKeyboardA11y = signal(false);
export const autoPanOnNodeFocus = signal(true);
export const deleteKey = signal<string | null>('Backspace');
export const elementsSelectable = signal(true);
export const elevateNodesOnSelect = signal(true);
export const elevateEdgesOnSelect = signal(true);
export const edgeInteractionWidth = signal<number | null>(20);
export const liveTracking = signal(true);
export const autoPanOnNodeDrag = signal(true);
export const autoPanOnConnect = signal(true);
export const autoPanOnSelection = signal(true);
export const autoPanSpeed = signal<number | null>(15);

export function toggleNodesDraggable(): void {
  nodesDraggable.update((current) => !current);
}

export function toggleNodesConnectable(): void {
  nodesConnectable.update((current) => !current);
}

export function toggleSelectNodesOnDrag(): void {
  selectNodesOnDrag.update((current) => !current);
}

export function cycleSelectionMode(): void {
  selectionMode.update((current) => (current === 'partial' ? 'full' : 'partial'));
}

export function toggleSelectionKey(): void {
  selectionKey.update((current) => (current === null ? 'Shift' : null));
}

export function toggleMultiSelectionKey(): void {
  multiSelectionKey.update((current) =>
    current === null
      ? platform.os === 'macos' || platform.os === 'ios'
        ? 'Meta'
        : 'Control'
      : null,
  );
}

export function toggleZoomActivationKey(): void {
  zoomActivationKey.update((current) => (current === null ? 'Control' : null));
}

export function togglePanActivationKey(): void {
  panActivationKey.update((current) => (current === null ? 'Space' : null));
}

export function toggleNodesFocusable(): void {
  nodesFocusable.update((current) => !current);
}

export function toggleEdgesFocusable(): void {
  edgesFocusable.update((current) => !current);
}

export function toggleDisableKeyboardA11y(): void {
  disableKeyboardA11y.update((current) => !current);
}

export function toggleAutoPanOnNodeFocus(): void {
  autoPanOnNodeFocus.update((current) => !current);
}

export function cycleDeleteKey(): void {
  deleteKey.update((current) =>
    current === 'Backspace' ? 'Delete' : current === 'Delete' ? null : 'Backspace',
  );
}

export function toggleElementsSelectable(): void {
  elementsSelectable.update((current) => !current);
}

export function toggleElevateNodesOnSelect(): void {
  elevateNodesOnSelect.update((current) => !current);
}

export function toggleElevateEdgesOnSelect(): void {
  elevateEdgesOnSelect.update((current) => !current);
}

export function cycleEdgeInteractionWidth(): void {
  edgeInteractionWidth.update((current) => (current === 20 ? 8 : 20));
}

export function toggleLiveTracking(): void {
  liveTracking.update((current) => !current);
}

export function toggleAutoPanOnNodeDrag(): void {
  autoPanOnNodeDrag.update((current) => !current);
}

export function toggleAutoPanOnConnect(): void {
  autoPanOnConnect.update((current) => !current);
}

export function toggleAutoPanOnSelection(): void {
  autoPanOnSelection.update((current) => !current);
}

export function cycleAutoPanSpeed(): void {
  autoPanSpeed.update((current) => (current === 15 ? 8 : 15));
}

function keyText(value: string | null): string {
  return value ?? 'off';
}

export function formatInteractionOptions(): string {
  return [
    `nodesDraggable ${stateText(nodesDraggable())}`,
    `nodesConnectable ${stateText(nodesConnectable())}`,
    `selectNodesOnDrag ${stateText(selectNodesOnDrag())}`,
    `selectionMode ${selectionMode()}`,
    `selectionKey ${keyText(selectionKey())}`,
    `multiSelectionKey ${keyText(multiSelectionKey())}`,
    `zoomActivationKey ${keyText(zoomActivationKey())}`,
    `panActivationKey ${keyText(panActivationKey())}`,
    `nodesFocusable ${stateText(nodesFocusable())}`,
    `edgesFocusable ${stateText(edgesFocusable())}`,
    `disableKeyboardA11y ${stateText(disableKeyboardA11y())}`,
    `autoPanOnNodeFocus ${stateText(autoPanOnNodeFocus())}`,
    `deleteKey ${keyText(deleteKey())}`,
    `elementsSelectable ${stateText(elementsSelectable())}`,
    `elevateNodes ${stateText(elevateNodesOnSelect())}`,
    `elevateEdges ${stateText(elevateEdgesOnSelect())}`,
    `edgeInteractionWidth ${edgeInteractionWidth() ?? 'default'}`,
    `liveTracking ${stateText(liveTracking())}`,
    `autoPanOnNodeDrag ${stateText(autoPanOnNodeDrag())}`,
    `autoPanOnConnect ${stateText(autoPanOnConnect())}`,
    `autoPanOnSelection ${stateText(autoPanOnSelection())}`,
    `autoPanSpeed ${autoPanSpeed() ?? 'default'}`,
  ].join(' · ');
}

// Controller page: the result of the last method the page ran.
export const instanceResult = signal('ready');

function instanceIds(nodes: ControllerNode[]): string {
  return nodes.map((node) => node.id).join(',');
}

export function instanceGetNodes(): void {
  instanceResult.set(`nodes ${instanceIds(flow.getNodes())}`);
}

export function instanceGetNode(): void {
  const node = flow.getNode('c');
  instanceResult.set(
    node ? `node ${node.id} at ${Math.round(node.x)},${Math.round(node.y)}` : 'node c: none',
  );
}

export function instanceGetNodeConnections(): void {
  const edges = flow.getNodeConnections('b', 'source').map((connection) => connection.edgeId);
  instanceResult.set(`connections ${edges.join(',')}`);
}

export function instanceGetIntersectingNodes(): void {
  const nodes = flow.getIntersectingNodes('d').map((node) => node.id);
  instanceResult.set(`intersecting d: ${nodes.join(',') || 'none'}`);
}

export function instanceGetIntersectingNodesIn(): void {
  const nodes = flow
    .getIntersectingNodesIn({ x: 0, y: 0, width: 500, height: 400 })
    .map((node) => node.id);
  instanceResult.set(`in rect: ${nodes.join(',')}`);
}

export function instanceIsNodeIntersecting(): void {
  instanceResult.set(
    `is c intersecting: ${flow.isNodeIntersecting('c', { x: 500, y: 0, width: 300, height: 200 })}`,
  );
}

export function instanceMeasure(): void {
  const ids = ['a', 'b', 'c'];
  const boxes = flow
    .measure(ids)
    .map((rect, index) => `${ids[index]} ${Math.round(rect.width)}x${Math.round(rect.height)}`);
  instanceResult.set(`measure ${boxes.join(' · ')}`);
}

export function instanceGetEdges(): void {
  instanceResult.set(
    `edges ${flow
      .getEdges()
      .map((edge) => edge.id)
      .join(',')}`,
  );
}

export function instanceGetEdge(): void {
  const edge = flow.getEdge('b-c');
  instanceResult.set(
    edge
      ? `edge ${edge.id} ${edge.source}:${edge.sourceHandle ?? '-'}>${edge.target}:${edge.targetHandle ?? '-'}`
      : 'edge b-c: none',
  );
}

export function instanceUpdateNode(): void {
  flow.updateNode('c', { y: 140 });
  const node = flow.getNode('c');
  instanceResult.set(node ? `node c ${Math.round(node.x)},${Math.round(node.y)}` : 'node c: none');
}

export function instanceUpdateNodeData(): void {
  flow.updateNodeData('a', { phase: 'updated' });
  instanceResult.set(`data a ${JSON.stringify(flow.getNode('a')?.data ?? null)}`);
}

export function instanceUpdateEdge(): void {
  flow.updateEdge('b-c', { label: 'Approved twice' });
  instanceResult.set(`edge b-c label ${flow.getEdge('b-c')?.label ?? '-'}`);
}

export function instanceUpdateEdgeData(): void {
  flow.updateEdgeData('b-c', { weight: 2 });
  instanceResult.set(`data b-c ${JSON.stringify(flow.getEdge('b-c')?.data ?? null)}`);
}

export function instanceDeleteElements(): void {
  const deletion = flow.deleteElements(['c'], []);
  const ids = [
    ...deletion.deletedNodes.map((node) => node.id),
    ...deletion.deletedEdges.map((edge) => edge.id),
  ];
  instanceResult.set(`deleted ${ids.join(',') || 'none'}`);
}

export function instanceEdgeId(): void {
  instanceResult.set(
    `edge id ${flow.edgeId({ source: 'a', sourceHandle: 'out', target: 'b', targetHandle: 'in' })}`,
  );
}

export function instanceToSnapshot(): void {
  const snapshot = flow.toSnapshot();
  instanceResult.set(`snapshot ${snapshot.nodes.length} nodes ${snapshot.edges.length} edges`);
}

export function instanceGetZoom(): void {
  instanceResult.set(`zoom ${flow.getZoom().toFixed(2)}`);
}

export function instanceZoomTo(): void {
  flow.zoomTo(1.2);
  instanceResult.set(`zoom ${flow.getZoom().toFixed(2)}`);
}

export function instanceSetCenter(): void {
  flow.setCenter(400, 200);
  const next = flow.getViewport();
  instanceResult.set(
    `center ${Math.round(next.x)},${Math.round(next.y)} zoom ${next.zoom.toFixed(2)}`,
  );
}

export function instanceFitBounds(): void {
  flow.fitBounds({ x: 0, y: 0, width: 800, height: 600 });
  instanceResult.set(`fit bounds zoom ${flow.getZoom().toFixed(2)}`);
}

export function instanceGetNodesBounds(): void {
  const bounds = flow.getNodesBounds();
  instanceResult.set(
    `bounds ${Math.round(bounds.x)},${Math.round(bounds.y)} ${Math.round(bounds.width)}x${Math.round(bounds.height)}`,
  );
}

export function instanceSetViewSize(): void {
  flow.setViewSize(1200, 700);
  instanceResult.set(`view size 1200x700 initialized ${flow.viewportInitialized()}`);
}

export function instanceViewportInitialized(): void {
  instanceResult.set(`initialized ${flow.viewportInitialized()}`);
}

// Uncontrolled page: the payloads and local viewport the view reads when no
// controller is given.
export const UNCONTROLLED_NODES: NodeRender[] = [
  {
    id: 'u1',
    x: 100,
    y: 140,
    width: NODE_WIDTH,
    height: NODE_HEIGHT,
    label: 'Free A',
    selected: false,
    data: null,
  },
  {
    id: 'u2',
    x: 380,
    y: 240,
    width: NODE_WIDTH,
    height: NODE_HEIGHT,
    label: 'Free B',
    selected: false,
    data: null,
  },
];

export const UNCONTROLLED_EDGES: EdgeRender[] = [
  {
    id: 'u1-u2',
    source: 'u1',
    sourceHandle: 'out',
    target: 'u2',
    targetHandle: 'in',
    selected: false,
    kind: 'bezier',
    label: 'Free edge',
  },
];

export const uncontrolledViewport = signal<Viewport>(IDENTITY);

export function panUncontrolledViewport(): void {
  uncontrolledViewport.update((current) => ({
    x: current.x + 40,
    y: current.y + 20,
    zoom: current.zoom,
  }));
}

export function zoomUncontrolledViewport(): void {
  uncontrolledViewport.update((current) => ({
    ...current,
    zoom: current.zoom === 1 ? 1.2 : 1,
  }));
}

export function resetUncontrolledViewport(): void {
  uncontrolledViewport.set(IDENTITY);
}
