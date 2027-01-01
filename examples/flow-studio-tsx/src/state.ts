// The studio's store: one Controller owns the graph, plain signals mirror it
// for the UI, and every mutation goes through a function here.
import { computed, signal, windowSize } from 'nsh';
import {
  Controller,
  Geometry,
  type BackgroundVariant,
  type ConnectEndEvent,
  type ConnectStartEvent,
  type Connection,
  type ConnectionMode,
  type ControllerEdge,
  type ControllerNode,
  type DeleteDecision,
  type DeleteSet,
  type EdgeKind,
  type EdgeMarker,
  type EdgeRender,
  type HandleSide,
  type LabelCollision,
  type MarkerType,
  type NodeRender,
  type PanelPosition,
  type PanOnScrollMode,
  type NodeDragEvent,
  type Point,
  type ReconnectEvent,
  type Rect,
  type SelectionMode,
  type Snapshot,
  type Viewport,
  type ZIndexMode,
} from 'nsh-flow';
import {
  kindSpec,
  nodeKind,
  NODE_KINDS,
  type EdgeRoute,
  type NodeKind,
  type StudioNodeData,
} from './catalog';
import { recordEvent, wireCollapsed } from './events';
import { SEED_EDGES, SEED_NODES } from './seed';
import { applyTheme, type ThemeName } from './theme';

export const flow = new Controller({
  minZoom: 0.2,
  maxZoom: 2.5,
});

// The document loads after the canvas mounts, so the kind registries exist
// before the first node of that kind is painted.
export function loadSeed(): void {
  const seedNodes = (JSON.parse(JSON.stringify(SEED_NODES)) as ControllerNode[]).map((node) => {
    if (nodeKind(node) === 'group') return node;

    const data = (node.data ?? {}) as StudioNodeData;

    return { ...node, width: fittedNodeWidth(node.label ?? '', data.note ?? '') };
  });

  flow.setNodes(seedNodes);
  flow.setEdges(JSON.parse(JSON.stringify(SEED_EDGES)) as ControllerEdge[]);
  recordEvent('app', 'load document', `${SEED_NODES.length} nodes · ${SEED_EDGES.length} edges`);
}

// Mirrors of the controller. Listeners fire after a batch, never per frame.
export const nodes = signal<ControllerNode[]>(flow.getNodes());
export const edges = signal<ControllerEdge[]>(flow.getEdges());
// Written at commit cadence by the controller listener below and at
// live cadence by the canvas onMove handler; nothing else writes it.
export const viewport = signal<Viewport>(flow.getViewport());
export const canvasSize = signal({ width: 0, height: 0 });

flow.onNodesChange((next) => nodes.set(next));
flow.onEdgesChange((next) => edges.set(next));
flow.onViewportChange((next) => viewport.set(next));

// Selection, read from the mirror so every source agrees.
export const selectedNodes = computed(() => nodes().filter((node) => node.selected));
export const selectedEdges = computed(() => edges().filter((edge) => edge.selected));
export const selectedNode = computed(() => selectedNodes()[0] ?? null);
export const selectedEdge = computed(() => selectedEdges()[0] ?? null);
export const selectedGroupId = computed(() => {
  const node = selectedNode();

  return node && nodeKind(node) === 'group' ? node.id : null;
});

export const selectionText = computed(() => {
  const nodeCount = selectedNodes().length;
  const edgeCount = selectedEdges().length;

  if (nodeCount === 0 && edgeCount === 0) return 'nothing selected';
  return `${nodeCount} node${nodeCount === 1 ? '' : 's'} · ${edgeCount} edge${edgeCount === 1 ? '' : 's'}`;
});

// Graph counts only: the viewport deliberately stays out of this
// computed, so a per-frame viewport write never rescans the graph.
// Viewport readouts read the `viewport` signal directly.
export const stats = computed(() => {
  const nodeList = nodes();
  const edgeList = edges();

  return {
    nodes: nodeList.length,
    edges: edgeList.length,
    groups: nodeList.filter((node) => nodeKind(node) === 'group').length,
    selected: selectedNodes().length + selectedEdges().length,
  };
});

/** One node from the mirror, or null. */
export function nodeById(id: string | null | undefined): ControllerNode | null {
  if (!id) return null;

  return nodes().find((node) => node.id === id) ?? null;
}

/** The node a running drag last reported, so the inspector tracks the gesture. */
export const liveDrag = signal<{ id: string; x: number; y: number } | null>(null);

/** Mirrors a live drag report without touching the node list. */
export function noteNodeDrag(event: NodeDragEvent): void {
  liveDrag.set({ id: event.node.id, x: event.node.x, y: event.node.y });
  recordVerbose(
    'node',
    'drag',
    `${event.node.id} ${Math.round(event.node.x)},${Math.round(event.node.y)}`,
  );
}

/** One edge from the mirror, or null. */
export function edgeById(id: string | null | undefined): ControllerEdge | null {
  if (!id) return null;

  return edges().find((edge) => edge.id === id) ?? null;
}

/** The edges touching one node. */
export function connectionsOf(id: string): ControllerEdge[] {
  return edges().filter((edge) => edge.source === id || edge.target === id);
}

export function formatViewport(value: Viewport): string {
  const offset = (raw: number) => {
    const rounded = Math.round(raw);

    return rounded === 0 ? 0 : rounded;
  };

  return `x ${offset(value.x)} · y ${offset(value.y)} · ${value.zoom.toFixed(2)}×`;
}

// The window frame is restored after the first layout, so the fit that runs on
// init can measure a smaller canvas than the one the app finally gets. Until
// the user moves the view, a canvas resize refits the graph, so it opens
// centered on the space it actually has instead of sticking to a corner.
// This is an app-level override: the canvas's fitView only frames the seed
// once when it arrives, so the restored window frame is handled here.
let viewportPristine = true;
let settleFitTimers: number[] = [];

/** Stops the startup refit: the user owns the viewport from here on. */
export function noteViewportGesture(): void {
  viewportPristine = false;

  for (const timer of settleFitTimers) clearTimeout(timer);
  settleFitTimers = [];
}

/** Refits once the platform has delivered the new layout to the controller. */
function scheduleSettleFit(): void {
  for (const timer of settleFitTimers) clearTimeout(timer);

  // One settle fit, re-armed by every pristine resize. The controller learns
  // the new view size on its next paint and the window frame is restored
  // after the first layout, so fitting once 320ms after the last resize
  // frames the graph in the space the app finally has.
  settleFitTimers = [
    setTimeout(() => {
      if (viewportPristine) fitGraph();
    }, 320),
  ];
}

export function setCanvasSize(width: number, height: number): void {
  const previous = canvasSize();

  canvasSize.set({ width, height });

  if (!viewportPristine || width <= 0 || height <= 0) return;
  if (previous.width === width && previous.height === height) return;

  scheduleSettleFit();
}

// A node's box follows its content: the library has no DOM measurement pass,
// so the app estimates the text lines and writes an explicit width. The
// per-character estimates match the studio chrome text sizes (11px label,
// 11px muted note); the chrome allowance is the icon tile (20), its gap (6)
// and the frame padding on both sides (12). Overlong text truncates in the
// card instead of stretching the box without bound.
const NODE_MIN_WIDTH = 132;
const NODE_MAX_WIDTH = 420;
const NODE_LABEL_CHAR_WIDTH = 7.0;
const NODE_NOTE_CHAR_WIDTH = 7.8;
// Icon tile (20) + gaps (12) + frame padding (12) + the running
// spinner's slot (14), so a running node never truncates its note.
const NODE_CHROME_WIDTH = 58;

/** The width a node's label and note lines need, within the bounds. */
export function fittedNodeWidth(label: string, note: string): number {
  const text = Math.max(label.length * NODE_LABEL_CHAR_WIDTH, note.length * NODE_NOTE_CHAR_WIDTH);

  return Math.min(NODE_MAX_WIDTH, Math.max(NODE_MIN_WIDTH, Math.round(text + NODE_CHROME_WIDTH)));
}

/** Rewrites one node's width from its current label and note. */
export function fitNodeWidth(id: string): void {
  const node = flow.getNode(id);

  if (!node || nodeKind(node) === 'group') return;

  const data = (node.data ?? {}) as StudioNodeData;
  const width = fittedNodeWidth(node.label ?? '', data.note ?? '');

  if (node.width !== width) flow.updateNode(id, { width });
}

// The flow point at the middle of the canvas, where palette presses place a
// node when no pointer position is known. The wrapper's layout size wins; the
// window arithmetic is the fallback before the first layout report.
export const PALETTE_WIDTH = 184;
export const INSPECTOR_WIDTH = 252;
export const TOPBAR_HEIGHT = 36;
export const WIRETAP_HEIGHT = 116;

// The one fit padding for the mount fit and `fitGraph`. The seed graph spans
// roughly x 40-1200 by y 100-610, so at the studio's canvas (about 924px wide
// at the default 1360px window) the fit is width-constrained and 8% per side
// leaves breathing room without shrinking the graph much.
export const FIT_PADDING = 0.08;

function effectiveCanvasSize(): { width: number; height: number } {
  const measured = canvasSize();

  if (measured.width > 0 && measured.height > 0) return measured;

  const window = windowSize();

  return {
    width: Math.max(0, window.width - PALETTE_WIDTH - INSPECTOR_WIDTH),
    height: Math.max(0, window.height - TOPBAR_HEIGHT - WIRETAP_HEIGHT),
  };
}

function canvasCenter(): Point {
  const size = effectiveCanvasSize();

  if (size.width <= 0 || size.height <= 0) return { x: 520, y: 320 };

  return Geometry.screenToFlow(viewport(), size.width / 2, size.height / 2);
}

let nextNodeId = 20;

function newNodeId(kind: NodeKind): string {
  return `${kind}-${nextNodeId++}`;
}

/** Clears every selected node and edge. */
export function deselectAll(): void {
  const currentNodes = flow.getNodes();

  if (currentNodes.some((node) => node.selected)) {
    flow.setNodes(
      currentNodes.map((node) => (node.selected ? { ...node, selected: false } : node)),
    );
  }

  const currentEdges = flow.getEdges();

  if (currentEdges.some((edge) => edge.selected)) {
    flow.setEdges(
      currentEdges.map((edge) => (edge.selected ? { ...edge, selected: false } : edge)),
    );
  }
}

/** Selects one node, clearing everything else. */
export function selectNodeById(id: string): void {
  deselectAll();
  flow.updateNode(id, { selected: true });
}

/** Selects one edge, clearing everything else. */
export function selectEdgeById(id: string): void {
  deselectAll();
  flow.updateEdge(id, { selected: true });
}

/**
 * Selects one edge from the data, clearing every other selection.
 *
 * The data-driven path to an edge the canvas does not paint (and so cannot
 * be clicked), so it can still be inspected, reversed or deleted.
 */
export function selectEdge(id: string): void {
  const currentNodes = flow.getNodes();

  if (currentNodes.some((node) => node.selected)) {
    flow.setNodes(
      currentNodes.map((node) => (node.selected ? { ...node, selected: false } : node)),
    );
  }

  flow.setEdges(flow.getEdges().map((edge) => ({ ...edge, selected: edge.id === id })));
}

/** Adds a node of `kind`, centered on `at` or the canvas center. */
export function addNode(kind: NodeKind, at?: Point): string {
  const spec = kindSpec(kind);
  const center = at ?? canvasCenter();
  const id = newNodeId(kind);
  const width = kind === 'group' ? spec.width : fittedNodeWidth(spec.label, spec.hint);
  const node: ControllerNode = {
    id,
    x: Math.round(center.x - width / 2),
    y: Math.round(center.y - spec.height / 2),
    width,
    height: spec.height,
    selected: true,
    label: spec.label,
    kind: kind === 'badge' ? 'badge' : null,
    data: { studioKind: kind, note: spec.hint },
  };

  deselectAll();
  flow.addNodes([node]);
  recordEvent('app', 'add node', `${kind} ${id}`);

  return id;
}

/** Adds a node centered on a flow point and selects it. */
export function addNodeAt(kind: NodeKind, point: Point): string {
  return addNode(kind, point);
}

/** A node's flow-space box, with every parent offset resolved. */
function absoluteBox(node: ControllerNode): Rect {
  let x = node.x;
  let y = node.y;
  let parentId = node.parentId;
  const seen = new Set<string>();

  while (parentId && !seen.has(parentId)) {
    seen.add(parentId);

    const parent = nodeById(parentId);

    if (!parent) break;

    x += parent.x;
    y += parent.y;
    parentId = parent.parentId;
  }

  return { x, y, width: node.width ?? 150, height: node.height ?? 56 };
}

/**
 * Adds the node a connection dropped on empty canvas creates.
 *
 * The drop point is the new edge's connection point, so the new node's target
 * (a `source` origin) or source (a `target` origin) handle lands exactly on
 * the pointer instead of the node center. A drop from a node inside a
 * sub-flow parents the new node to the same container, so it belongs to that
 * sub-flow and the container grows to hold it.
 */
export function addConnectedNode(
  kind: NodeKind,
  at: Point,
  origin: 'source' | 'target',
  parentId: string | null,
): string {
  const spec = kindSpec(kind);
  const width = fittedNodeWidth(spec.label, spec.hint);
  const height = spec.height;
  // A source drag lands on the new node's target (left), a target drag on its
  // source (right); both are at the side's midpoint.
  const x = origin === 'source' ? at.x : at.x - width;
  const y = at.y - height / 2;
  const parent = parentId ? nodeById(parentId) : null;
  const parentBox = parent ? absoluteBox(parent) : null;
  const id = newNodeId(kind);
  const node: ControllerNode = {
    id,
    x: Math.round(x - (parentBox?.x ?? 0)),
    y: Math.round(y - (parentBox?.y ?? 0)),
    width,
    height,
    selected: true,
    label: spec.label,
    kind: kind === 'badge' ? 'badge' : null,
    parentId: parent ? parentId : null,
    expandParent: Boolean(parent),
    data: { studioKind: kind, note: spec.hint },
  };

  deselectAll();
  flow.addNodes([node]);
  recordEvent('app', 'add node', `${kind} ${id}`);

  return id;
}

export interface PaletteDrag {
  kind: NodeKind;
  start: Point;
  point: Point;
  moved: boolean;
}

/** The palette item being dragged onto the canvas, if any. */
export const paletteDrag = signal<PaletteDrag | null>(null);

/** The canvas's frame in root (window) points, from the fixed studio layout. */
export function canvasPageRect(): Rect {
  const window = windowSize();
  const width = window.width > 0 ? window.width : 1360;
  const height = window.height > 0 ? window.height : 860;
  const wiretap = wireCollapsed() ? 28 : WIRETAP_HEIGHT;

  return {
    x: PALETTE_WIDTH,
    y: TOPBAR_HEIGHT,
    width: Math.max(0, width - PALETTE_WIDTH - INSPECTOR_WIDTH),
    height: Math.max(0, height - TOPBAR_HEIGHT - wiretap),
  };
}

/** Starts a palette drag; the first pointer move supplies its real point. */
export function startPaletteDrag(kind: NodeKind, start: Point): void {
  paletteDrag.set({ kind, start, point: start, moved: false });
  recordEvent('app', 'palette drag', kind);
}

/** Follows the pointer, marking the drag as moved past the press slop. */
export function movePaletteDrag(point: Point): void {
  paletteDrag.update((drag) => {
    if (!drag) return drag;

    const moved =
      drag.moved || Math.abs(point.x - drag.start.x) > 4 || Math.abs(point.y - drag.start.y) > 4;

    return { ...drag, point, moved };
  });
}

let suppressPalettePress = false;

/** Ends a palette drag: a drop on the canvas places there, a plain press
 * places at the canvas center, and a drag outside cancels. */
export function dropPaletteDrag(point: Point): void {
  const drag = paletteDrag();

  paletteDrag.set(null);

  if (!drag) return;

  // The row's own press may still arrive after this release.
  suppressPalettePress = true;
  setTimeout(() => {
    suppressPalettePress = false;
  }, 300);

  const rect = canvasPageRect();
  const inside =
    point.x >= rect.x &&
    point.x <= rect.x + rect.width &&
    point.y >= rect.y &&
    point.y <= rect.y + rect.height;

  if (inside) {
    const flowPoint = Geometry.screenToFlow(viewport(), point.x - rect.x, point.y - rect.y);

    addNode(drag.kind, flowPoint);
    recordEvent(
      'app',
      'drop node',
      `${drag.kind} @ ${Math.round(flowPoint.x)},${Math.round(flowPoint.y)}`,
    );
    return;
  }

  if (!drag.moved) addNode(drag.kind);
}

/** Whether the row's press is the tail of a palette drag. */
export function palettePressSuppressed(): boolean {
  return suppressPalettePress;
}

/** Ends the drag at its last tracked point, when the row got the release. */
export function finishPaletteDragHere(): void {
  const drag = paletteDrag();

  if (drag) dropPaletteDrag(drag.point);
}

/** Drops the drag without placing anything. */
export function cancelPaletteDrag(): void {
  paletteDrag.set(null);
}

/**
 * Removes the selected nodes and edges through the controller, through
 * the same guard the keyboard path uses: non-deletable items stay, a
 * deleted group's descendants go with it, and the protected start node
 * vetoes the whole delete (as `decideDelete` does for Backspace).
 */
export function deleteSelected(): void {
  const included = new Set(
    selectedNodes()
      .filter((node) => node.deletable ?? true)
      .map((node) => node.id),
  );

  let grew = true;

  while (grew) {
    grew = false;
    for (const node of nodes()) {
      if (node.parentId && included.has(node.parentId) && !included.has(node.id)) {
        included.add(node.id);
        grew = true;
      }
    }
  }

  if (included.size === 0 && selectedEdges().length === 0) return;

  if (startIsProtected(included)) {
    recordEvent('app', 'delete blocked', 'start protected');
    return;
  }

  const nodeIds = nodes()
    .filter((node) => included.has(node.id))
    .map((node) => node.id);
  const edgeIds = selectedEdges()
    .filter((edge) => edge.deletable ?? true)
    .map((edge) => edge.id);

  flow.deleteElements(nodeIds, edgeIds);
  recordEvent('app', 'delete selection', `${nodeIds.length} nodes · ${edgeIds.length} edges`);
}

/** Copies the selected nodes (and edges between them) a little to the side. */
export function duplicateSelected(): void {
  const selected = selectedNodes();

  if (selected.length === 0) return;

  const idMap = new Map<string, string>();

  selected.forEach((node) => idMap.set(node.id, newNodeId(nodeKind(node))));

  const copies: ControllerNode[] = selected.map((node) => ({
    ...node,
    id: idMap.get(node.id) as string,
    x: node.x + 28,
    y: node.y + 28,
    selected: true,
    parentId: node.parentId && idMap.has(node.parentId) ? idMap.get(node.parentId) : node.parentId,
  }));
  const edgeCopies: ControllerEdge[] = edges()
    .filter((edge) => idMap.has(edge.source) && idMap.has(edge.target))
    .map((edge, index) => ({
      ...edge,
      id: `${edge.id}-copy-${nextNodeId++}-${index}`,
      source: idMap.get(edge.source) as string,
      target: idMap.get(edge.target) as string,
      selected: false,
    }));

  deselectAll();
  flow.addNodes(copies);

  if (edgeCopies.length > 0) flow.addEdges(edgeCopies);

  recordEvent('app', 'duplicate', `${copies.length} nodes · ${edgeCopies.length} edges`);
}

/** Wraps the selected top-level nodes in a resizable group. */
export function groupSelected(): void {
  const candidates = selectedNodes().filter((node) => nodeKind(node) !== 'group' && !node.parentId);
  const ids = candidates.map((node) => node.id);

  if (ids.length === 0) return;

  const boxes = flow.measure(ids);

  if (boxes.length === 0) return;

  const padding = 24;
  const left = Math.min(...boxes.map((box) => box.x)) - padding;
  const top = Math.min(...boxes.map((box) => box.y)) - padding - 8;
  const right = Math.max(...boxes.map((box) => box.x + box.width)) + padding;
  const bottom = Math.max(...boxes.map((box) => box.y + box.height)) + padding;
  const groupId = newNodeId('group');
  const group: ControllerNode = {
    id: groupId,
    x: left,
    y: top,
    width: Math.max(160, right - left),
    height: Math.max(96, bottom - top),
    selected: true,
    label: 'Group',
    data: { studioKind: 'group', note: `${ids.length} nodes` },
  };

  deselectAll();
  flow.addNodes([group]);

  ids.forEach((id) => {
    const node = flow.getNode(id);

    if (!node) return;

    flow.updateNode(id, {
      parentId: groupId,
      extent: 'parent',
      expandParent: true,
      x: node.x - left,
      y: node.y - top,
    });
  });

  recordEvent('app', 'group selection', `${ids.length} nodes in ${groupId}`);
}

/** Releases the selected group's children back to the flow. */
export function ungroupSelected(): void {
  const group = selectedNode();

  if (!group || nodeKind(group) !== 'group') return;

  const children = flow.getNodes().filter((node) => node.parentId === group.id);
  const next = flow
    .getNodes()
    .filter((node) => node.id !== group.id)
    .map((node) => {
      const child = children.some((candidate) => candidate.id === node.id);

      return child
        ? { ...node, parentId: null, extent: null, x: node.x + group.x, y: node.y + group.y }
        : node;
    });

  flow.setNodes(next);
  recordEvent('app', 'ungroup', `${group.id} · ${children.length} children`);
}

/** Adds the connection as an edge with the studio's defaults. */
export function connectEdge(connection: Connection): void {
  flow.setEdges(
    Geometry.addEdgeWithDefaults(connection, flow.getEdges(), {
      kind: 'bezier',
      markerEnd: { kind: 'arrowClosed' },
    }),
  );
  recordEvent('connect', 'connect', `${connection.source} → ${connection.target}`);
}

let connectStart: ConnectStartEvent | null = null;

/** Remembers where a connection drag began, for a drop on empty canvas. */
export function noteConnectStart(event: ConnectStartEvent): void {
  connectStart = event;
  recordEvent('connect', 'connect start', `${event.node}:${event.handle ?? '-'} ${event.kind}`);
}

function pointInNode(point: Point, node: ControllerNode): boolean {
  const box = absoluteBox(node);

  return (
    point.x >= box.x &&
    point.x <= box.x + box.width &&
    point.y >= box.y &&
    point.y <= box.y + box.height
  );
}

/** Ends a connection drag: a drop on empty canvas creates and connects a node. */
export function finishConnect(event: ConnectEndEvent): void {
  const origin = connectStart;

  connectStart = null;
  recordEvent(
    'connect',
    'connect end',
    event.connection
      ? `${event.connection.source} → ${event.connection.target}`
      : `none @ ${Math.round(event.position.x)},${Math.round(event.position.y)}`,
  );

  if (event.connection || !origin) return;

  const landedOnNode = nodes().some(
    (node) =>
      node.id !== origin.node && nodeKind(node) !== 'group' && pointInNode(event.position, node),
  );

  if (landedOnNode) return;

  const kind: NodeKind = origin.kind === 'source' ? 'action' : 'trigger';
  const parentId = nodeById(origin.node)?.parentId ?? null;
  const id = addConnectedNode(kind, event.position, origin.kind, parentId);
  const connection: Connection =
    origin.kind === 'source'
      ? {
          source: origin.node,
          sourceHandle: origin.handle ?? null,
          target: id,
          targetHandle: 'in',
        }
      : {
          source: id,
          sourceHandle: 'out',
          target: origin.node,
          targetHandle: origin.handle ?? null,
        };

  flow.setEdges(
    Geometry.addEdgeWithDefaults(connection, flow.getEdges(), {
      kind: 'bezier',
      markerEnd: { kind: 'arrowClosed' },
    }),
  );
  recordEvent('connect', 'auto node', `${kind} ${id}`);
}

/** Rewrites a reconnected edge through the controller's id format. */
export function reconnectEdge(event: ReconnectEvent): void {
  const changed = flow.reconnectEdge(event.oldEdge.id, event.connection, {
    shouldReplaceId: true,
  });

  recordEvent('connect', 'reconnect', changed ? event.connection.target : 'unchanged');
}

/** Writes a full node replacement for fields a patch cannot clear. */
export function replaceNode(id: string, changes: Partial<ControllerNode>): void {
  flow.setNodes(flow.getNodes().map((node) => (node.id === id ? { ...node, ...changes } : node)));
}

/** Writes a full edge replacement for fields a patch cannot clear. */
export function replaceEdge(id: string, changes: Partial<ControllerEdge>): void {
  flow.setEdges(flow.getEdges().map((edge) => (edge.id === id ? { ...edge, ...changes } : edge)));
}

export type HandlePositionKind = 'source' | 'target';

/**
 * The handle side a node's views draw, from `sourcePosition`/`targetPosition`
 * in its data (falling back to the node's own field, then the catalog
 * defaults: source right, target left).
 */
export function nodeHandlePosition(
  node: ControllerNode | null | undefined,
  kind: HandlePositionKind,
): HandleSide {
  const fallback: HandleSide = kind === 'source' ? 'right' : 'left';

  if (!node) return fallback;

  const data = (node.data ?? {}) as {
    sourcePosition?: HandleSide | null;
    targetPosition?: HandleSide | null;
  };
  const written =
    kind === 'source'
      ? (data.sourcePosition ?? node.sourcePosition)
      : (data.targetPosition ?? node.targetPosition);

  return written ?? fallback;
}

/**
 * Writes a handle side into the node's data through a full replacement, so a
 * duplicated node (which copies the data wholesale) keeps the position.
 */
export function setNodeHandlePosition(
  id: string,
  kind: HandlePositionKind,
  value: HandleSide,
): void {
  const node = flow.getNode(id);

  if (!node) return;

  const data = {
    ...((node.data ?? {}) as Record<string, unknown>),
    [kind === 'source' ? 'sourcePosition' : 'targetPosition']: value,
  };

  replaceNode(id, { data });
}

/** Reverses an edge's endpoints, clearing its handles. */
export function reverseEdge(id: string): void {
  const edge = flow.getEdge(id);

  if (!edge) return;

  // Handles are not swapped: the old target handle names a target-kind
  // handle, which the library will not resolve on the new source end (and
  // vice versa), so the reversed edge would not render. Null anchors each
  // end on its first eligible handle instead.
  const oldSource = nodeById(edge.source);

  if (oldSource && nodeKind(oldSource) === 'trigger' && connectionMode() === 'strict') {
    recordEvent('app', 'reverse edge unavailable', id);
    return;
  }

  flow.updateEdge(id, {
    source: edge.target,
    target: edge.source,
    sourceHandle: null,
    targetHandle: null,
  });
  recordEvent('app', 'reverse edge', id);
}

const MARKER_ORDER: MarkerType[] = ['arrow', 'arrowClosed'];

/** Moves a marker between arrow and closed arrow, or adds one. */
export function cycleMarker(id: string, end: 'start' | 'end'): void {
  const edge = flow.getEdge(id);

  if (!edge) return;

  const currentMarker = end === 'start' ? edge.markerStart : edge.markerEnd;
  const current = currentMarker?.kind;
  const next = current
    ? MARKER_ORDER[(MARKER_ORDER.indexOf(current) + 1) % MARKER_ORDER.length]
    : 'arrowClosed';
  const marker: EdgeMarker = { ...(currentMarker ?? {}), kind: next };

  flow.updateEdge(id, end === 'start' ? { markerStart: marker } : { markerEnd: marker });
}

/** Removes both markers, which a patch cannot clear. */
export function clearMarkers(id: string): void {
  replaceEdge(id, { markerStart: null, markerEnd: null });
}

export type MarkerEnd = 'start' | 'end';
export type MarkerDimension = 'width' | 'height' | 'strokeWidth';

/**
 * Writes one marker dimension through a full replacement, keeping the
 * marker's kind and other dimensions. A `null` value restores the unset
 * field the library defaults; editing a dimension with no marker adds a
 * closed-arrow marker with that dimension, like `cycleMarker` adds one.
 */
export function setMarkerDimension(
  id: string,
  end: MarkerEnd,
  field: MarkerDimension,
  value: number | null,
): void {
  const edge = flow.getEdge(id);

  if (!edge) return;

  const current = end === 'start' ? edge.markerStart : edge.markerEnd;

  if (!current && value === null) return;

  const marker: EdgeMarker = { ...(current ?? { kind: 'arrowClosed' as const }) };

  marker[field] = value;
  replaceEdge(id, end === 'start' ? { markerStart: marker } : { markerEnd: marker });
}

/**
 * Writes one marker's color through a full replacement, keeping its kind
 * and dimensions. An empty value restores the unset (token/default) ink;
 * coloring a markerless edge adds a closed-arrow marker, like the
 * dimension setters do.
 */
export function setMarkerColor(id: string, end: MarkerEnd, value: string | null): void {
  const edge = flow.getEdge(id);

  if (!edge) return;

  const current = end === 'start' ? edge.markerStart : edge.markerEnd;
  const color = value?.trim() ? value.trim() : null;

  if (!current && color === null) return;

  const marker: EdgeMarker = { ...(current ?? { kind: 'arrowClosed' as const }) };

  marker.color = color;
  replaceEdge(id, end === 'start' ? { markerStart: marker } : { markerEnd: marker });
}

/**
 * Writes one axis of the route's center override through a full
 * replacement. Clearing either axis clears the whole center (the
 * override needs both coordinates or neither); setting one axis keeps
 * the other's current value, defaulting it to 0.
 */
export function setEdgeCenterAxis(id: string, axis: 'x' | 'y', value: number | null): void {
  const edge = flow.getEdge(id);

  if (!edge) return;

  const options = { ...(edge.pathOptions ?? {}) };
  const center = edge.pathOptions?.center ?? null;

  if (value === null) {
    replaceEdge(id, { pathOptions: { ...options, center: null } });
    return;
  }

  replaceEdge(id, {
    pathOptions: {
      ...options,
      center: {
        x: axis === 'x' ? value : (center?.x ?? 0),
        y: axis === 'y' ? value : (center?.y ?? 0),
      },
    },
  });
}

// Canvas options the Canvas tab controls. Values that can only be read at
// mount are shown as fixed readouts instead of fake toggles.
export const interactive = signal(true);
export const nodesDraggable = signal(true);
export const nodesConnectable = signal(true);
export const elementsSelectable = signal(true);
export const snapEnabled = signal(true);
export const extentEnabled = signal(true);
export const culling = signal(false);
export const panOnDrag = signal(true);
export const panOnScroll = signal(false);
export const dashFrameRate = signal(30);
/**
 * Built-in edge labels avoid each other and node boxes only when this is set:
 * `hide` moves a colliding label along its route or drops it, `dodge` also
 * offsets it beside the route. Off keeps the reference midpoint look and skips
 * the collision pass, so the default graph pays nothing for it.
 */
export const labelCollision = signal<LabelCollision | null>(null);
export const zoomOnScroll = signal(true);
export const zoomOnDoubleClick = signal(true);
export const selectionOnDrag = signal(false);
export const selectionMode = signal<SelectionMode>('partial');
export const zIndexMode = signal<ZIndexMode>('auto');
export const connectionMode = signal<ConnectionMode>('strict');
export const connectOnClick = signal(true);
export const edgesReconnectable = signal(true);
export const liveTracking = signal(true);
export const autoPanOnNodeDrag = signal(true);
export const autoPanOnConnect = signal(true);
export const autoPanOnSelection = signal(true);
export const elevateNodes = signal(true);
export const elevateEdges = signal(true);
export const gridVariant = signal<BackgroundVariant>('dots');
export const connectionLineKind = signal<EdgeKind>('bezier');
export const showMinimapEdges = signal(true);
export const protectStart = signal(true);
export const verboseEvents = signal(false);
export const showZoomButtons = signal(true);
export const showFitButton = signal(true);
export const showInteractiveButton = signal(true);
export const connectionRadius = signal(20);
export const reconnectRadius = signal(10);
export const allowCycles = signal(false);
export const maxConnections = signal(3);
export const customConnectionLine = signal(false);
export const showResizeControls = signal(false);
export const minimapInversePan = signal(false);
export const minimapZoomStep = signal(0.1);
export const statusPanelPosition = signal<PanelPosition>('topLeft');
export const translateExtentOn = signal(false);
export const panOnScrollMode = signal<PanOnScrollMode>('free');
export const deleteKeyCode = signal('');
export const selectionKeyCode = signal('');
export const multiSelectionKeyCode = signal('');
export const demoViewport = signal<Viewport>({ x: 0, y: 0, zoom: 1 });

/** The flow-space rectangle dragged nodes stay inside. */
export const NODE_EXTENT: Rect = { x: -200, y: -200, width: 1800, height: 1400 };

/** Whether the protected start node is among `ids` and the toggle is on. */
function startIsProtected(ids: Iterable<string>): boolean {
  return protectStart() && [...ids].includes('start');
}

/** The canvas's delete guard: allows everything unless the start node is protected. */
export function decideDelete(set: DeleteSet): DeleteDecision {
  return !startIsProtected(set.nodes.map((node) => node.id));
}

/** Records a high-frequency event only when the Canvas tab asks for it. */
export function recordVerbose(
  category: Parameters<typeof recordEvent>[0],
  name: string,
  detail = '',
): void {
  if (verboseEvents()) recordEvent(category, name, detail);
}

// Save and restore through the controller's snapshot, kept in memory.
let savedSnapshot: Snapshot | null = null;
export const snapshotText = signal('none saved');

/** Captures the graph and viewport, and summarizes them. */
export function captureSnapshot(): void {
  savedSnapshot = flow.toSnapshot();
  snapshotText.set(
    `${savedSnapshot.nodes.length} nodes · ${savedSnapshot.edges.length} edges · ${savedSnapshot.viewport.zoom.toFixed(2)}×`,
  );
  recordEvent('app', 'snapshot', snapshotText());
}

/** Restores the last captured snapshot. */
export function restoreSnapshot(): void {
  if (!savedSnapshot) return;

  flow.setNodes(savedSnapshot.nodes);
  flow.setEdges(savedSnapshot.edges);
  flow.setViewport(savedSnapshot.viewport);
  recordEvent('app', 'restore snapshot', snapshotText());
}

/** Fits the graph into the view. */
export function fitGraph(): void {
  flow.fitView({ padding: FIT_PADDING, maxZoom: 1.2 });
}

/** Reloads the seed graph and fits it. */
export function resetGraph(): void {
  loadSeed();
  fitGraph();
  recordEvent('app', 'reset graph', 'seed restored');
}

/** Updates one node field through the controller's patch. */
export function updateNodeField(id: string, field: Parameters<typeof flow.updateNode>[1]): void {
  flow.updateNode(id, field);
}

/** Updates one edge field through the controller's patch. */
export function updateEdgeField(id: string, field: Parameters<typeof flow.updateEdge>[1]): void {
  flow.updateEdge(id, field);
}

/** Merges one key into a node's data payload. */
export function updateNodeData(id: string, key: string, value: unknown): void {
  flow.updateNodeData(id, { [key]: value });
}

// Theme Lab values. `studio` is this app's default theme; `neutral` is
// the NSH built-in with no library overrides, and tuning applies to
// studio, blueprint and ember only.
export const themeName = signal<ThemeName>('studio');
export const themeRadius = signal('0.375rem');
export const themeEdgeWidth = signal('1.5px');
export const themeGridGap = signal('24px');

export function chooseTheme(name: ThemeName): void {
  themeName.set(name);
  applyTheme(name, {
    radius: themeRadius(),
    edgeWidth: themeEdgeWidth(),
    gridGap: themeGridGap(),
  });
  recordEvent('app', 'theme', name);
}

export function tuneTheme(part: 'radius' | 'edge' | 'gap', value: string): void {
  if (part === 'radius') themeRadius.set(value);
  if (part === 'edge') themeEdgeWidth.set(value);
  if (part === 'gap') themeGridGap.set(value);
  applyTheme(themeName(), {
    radius: themeRadius(),
    edgeWidth: themeEdgeWidth(),
    gridGap: themeGridGap(),
  });
}

applyTheme(themeName(), {
  radius: themeRadius(),
  edgeWidth: themeEdgeWidth(),
  gridGap: themeGridGap(),
});

// The Inspector's tab. The Demos tab is the capability map.
export type InspectorTab = 'inspect' | 'canvas' | 'theme' | 'demos';
export const inspectorTab = signal<InspectorTab>('inspect');

/** Formats a node's box for a readout. */
export function formatNodeBox(node: NodeRender): string {
  const width = Math.round(node.width ?? 150);
  const height = Math.round(node.height ?? 56);

  return `${Math.round(node.x)},${Math.round(node.y)} · ${width}×${height}`;
}

/** Formats an edge's endpoints. */
export function formatEdge(edge: EdgeRender): string {
  const source = `${edge.source}:${edge.sourceHandle ?? '-'}`;
  const target = `${edge.target}:${edge.targetHandle ?? '-'}`;

  return `${source} → ${target}`;
}

/** How many edges leave one handle. */
export function outgoingCount(nodeId: string, handle: string | null): number {
  return edges().filter((edge) => edge.source === nodeId && (edge.sourceHandle ?? null) === handle)
    .length;
}

/**
 * Adds two nodes joined by four labelled straight edges and turns on Hide
 * collision, so the Canvas tab can compare Off, Hide and Dodge: all four
 * labels share one midpoint, Hide spreads three along the route and drops the
 * rest, and Dodge also offsets the extras beside it. Kept in the Demos tab so
 * the seeded workflow graph stays clean.
 */
export function addCrowdedLabels(): void {
  const at = canvasCenter();
  const bottom = flow
    .getNodes()
    .reduce((max, node) => Math.max(max, node.y + (node.height ?? 56)), 0);
  const leftId = newNodeId('action');
  const rightId = newNodeId('action');
  const y = Math.round(bottom + 120);
  const node = (id: string, x: number, label: string): ControllerNode => ({
    id,
    x: Math.round(x),
    y,
    width: 150,
    height: 44,
    selected: false,
    label,
    draggable: null,
    data: { studioKind: 'action', note: 'crowded label demo' },
  });
  const edges: ControllerEdge[] = ['priority', 'primary', 'fallback', 'overflow'].map(
    (label, index) => ({
      id: `${leftId}-${rightId}-${index + 1}`,
      source: leftId,
      sourceHandle: null,
      target: rightId,
      targetHandle: null,
      selected: false,
      kind: 'straight' as const,
      label,
      data: null,
    }),
  );

  deselectAll();
  flow.addNodes([node(leftId, at.x - 330, 'Source'), node(rightId, at.x + 330, 'Target')]);
  flow.addEdges(edges);
  labelCollision.set('hide');
  fitGraph();
  recordEvent('app', 'crowded labels', '4 labels');
}

/** Adds a demo edge with the registered `wire` edge type. */
export function addWireEdge(): void {
  const before = flow.getEdges();
  const after = Geometry.addEdgeWithDefaults(
    { source: 'branch', sourceHandle: 'yes', target: 'done', targetHandle: 'in' },
    before,
    { kind: 'bezier' },
  );

  if (after.length === before.length) {
    recordEvent('app', 'wire edge', 'already exists');
    return;
  }

  const added = after[after.length - 1];

  flow.setEdges(
    after.map((edge) =>
      edge.id === added.id ? { ...edge, edgeType: 'wire', label: 'wire tag' } : edge,
    ),
  );
  recordEvent('app', 'wire edge', added.id);
}

/** The route kinds, for the inspector's select. */
export type RouteChoice = EdgeRoute;
export type EdgeKindChoice = EdgeKind;

/** The flow point at the canvas center, as text. */
export const canvasCenterText = computed(() => {
  const size = effectiveCanvasSize();

  if (size.width <= 0 || size.height <= 0) return 'not laid out';

  const point = Geometry.screenToFlow(viewport(), size.width / 2, size.height / 2);

  return `${Math.round(point.x)}, ${Math.round(point.y)}`;
});

// Readouts for the Controller and Geometry probes in the inspector.
export const probeText = signal('ready');

/** Runs one read-only Controller or Geometry probe and shows its result. */
export function probeController(
  kind: 'bounds' | 'measure' | 'connections' | 'viewport' | 'geometry',
): void {
  if (kind === 'bounds') {
    const box = flow.getNodesBounds();

    probeText.set(
      `nodes bounds ${Math.round(box.x)},${Math.round(box.y)} ${Math.round(box.width)}×${Math.round(box.height)}`,
    );
    return;
  }

  if (kind === 'measure') {
    const id = selectedNode()?.id;

    if (!id) {
      probeText.set('measure: select a node first');
      return;
    }

    const box = flow.measure([id])[0];

    probeText.set(
      box
        ? `measure ${id} ${Math.round(box.x)},${Math.round(box.y)} ${Math.round(box.width)}×${Math.round(box.height)}`
        : `measure ${id}: none`,
    );
    return;
  }

  if (kind === 'connections') {
    const id = selectedNode()?.id ?? 'branch';
    const links = flow.getNodeConnections(id).map((connection) => connection.edgeId);

    probeText.set(`connections ${id}: ${links.join(',') || 'none'}`);
    return;
  }

  if (kind === 'viewport') {
    probeText.set(
      `viewport initialized ${flow.viewportInitialized()} · ${formatViewport(flow.getViewport())}`,
    );
    return;
  }

  const size = effectiveCanvasSize();
  const point = Geometry.screenToFlow(viewport(), size.width / 2, size.height / 2);

  probeText.set(`screenToFlow center → ${Math.round(point.x)},${Math.round(point.y)}`);
}

/** Spreads the five edge routes across the graph. */
export function spreadEdgeRoutes(): void {
  const order: EdgeRoute[] = ['bezier', 'straight', 'step', 'smoothStep', 'simpleBezier'];

  flow.setEdges(
    flow.getEdges().map((edge, index) => ({ ...edge, kind: order[index % order.length] })),
  );
  recordEvent('app', 'spread routes', 'all five');
}

/** Adds a group with one child inside its extent, centered on the canvas. */
export function seedSubflow(): void {
  const at = canvasCenter();
  const groupId = newNodeId('group');
  const childId = newNodeId('action');

  deselectAll();
  flow.addNodes([
    {
      id: groupId,
      x: Math.round(at.x - 130),
      y: Math.round(at.y - 70),
      width: 260,
      height: 140,
      selected: true,
      label: 'New group',
      data: { studioKind: 'group', note: 'subflow container' },
    },
  ]);
  flow.addNodes([
    {
      id: childId,
      x: 24,
      y: 40,
      width: fittedNodeWidth('Inside', 'child node'),
      height: 44,
      selected: false,
      label: 'Inside',
      parentId: groupId,
      extent: 'parent',
      expandParent: true,
      data: { studioKind: 'action', note: 'child node' },
    },
  ]);
  recordEvent('app', 'add subflow', `${groupId} + ${childId}`);
}

/** Places one node of every palette kind around the canvas center. */
export function addAllKinds(): void {
  const at = canvasCenter();
  const kinds = NODE_KINDS.filter((spec) => spec.kind !== 'group');

  kinds.forEach((spec, index) => {
    addNode(spec.kind, {
      x: at.x + ((index % 3) - 1) * 190,
      y: at.y + (Math.floor(index / 3) - 0.5) * 120,
    });
  });
  recordEvent('app', 'add kinds', `${kinds.length} kinds`);
}

/** Writes one path option, keeping the edge's other options. */
export function setEdgePathOption(
  id: string,
  key: 'curvature' | 'offset' | 'borderRadius' | 'stepPosition',
  value: number,
): void {
  const edge = flow.getEdge(id);

  if (!edge) return;

  flow.updateEdge(id, { pathOptions: { ...(edge.pathOptions ?? {}), [key]: value } });
}
