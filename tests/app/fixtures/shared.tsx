// What every fixture reuses: the demo graph, the readout formats, the small
// press/readout helpers, the node renderers, and one canvas with the view
// props every route shared. Per-fixture signals live in the fixture files.

import { Text, View, mount, signal, type JSX, type Signal } from 'nsh';
import { Button } from 'nsh/base';
import { Window } from 'nsh/desktop';
import {
  Geometry,
  NshFlowHandle,
  NshFlowNodeResizer,
  NshFlowView,
  type Connection,
  type Controller,
  type ControllerEdge,
  type ControllerNode,
  type EdgeRender,
  type NodeRender,
  type NodeResizeEvent,
  type NshFlowViewProps,
  type Viewport,
} from 'nsh-flow';

// The fallback node box: 150 x 56 flow points.
export const NODE_WIDTH = 150;
export const NODE_HEIGHT = 56;

// The flow-space rectangle every dragged node box stays inside.
export const EXTENT = { x: 0, y: 0, width: 760, height: 360 };

// The grid a committed drag rounds to.
export const GRID = { x: 20, y: 20 };

// At most two connections per from handle; the edge-options fixture adds the
// pairing mode it toggles.
export const CONNECTION_RULE = { maxConnections: 2 };

export const IDENTITY: Viewport = { x: 0, y: 0, zoom: 1 };

// The prop payloads the standalone no-controller app and the uncontrolled
// page show: two nodes and the edge between them.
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
    // The built-in node box registers id-less handles, so the edge leaves
    // both handle ids unset and anchors on the first eligible handle.
    sourceHandle: null,
    target: 'u2',
    targetHandle: null,
    selected: false,
    kind: 'bezier',
    label: 'Free edge',
  },
];

// Mounts a fixture as a standalone entry, unless the browsable shell set
// the embedded flag (fixtures/embed.ts, imported first by the shell): an
// embedded fixture renders inside the shell and never mounts its own root.
export function mountFixtureEntry(app: () => JSX.Element): void {
  if ((globalThis as { __nshFlowFixtureEmbedded?: boolean }).__nshFlowFixtureEmbedded) return;

  mount(() => <Window id="main">{app()}</Window>);
}

// Two nodes start selected so a drag of one moves both; the last nodes are
// pinned in place so a drag on them falls through to the canvas pan.
export function createNodes(): ControllerNode[] {
  return [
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
}

// Every edge names the handles its ends use. `a-b` starts selected, so its
// reconnect endpoints are visible: dragging one rewrites the edge and
// regenerates its id.
export function createEdges(): ControllerEdge[] {
  return [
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
}

// Edges as `id sourceHandle>targetHandle` pairs; `*` marks a selected edge.
// The showcase-only and on-demand demo edges stay out of this line; their
// routes show in the absolute `edge-kinds` readout.
const READOUT_EDGES = new Set(['e-f', 'f-e']);
const READOUT_NODES = new Set(['a', 'b', 'c', 'd']);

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
// geometry from it: an identity viewport makes a screen delta a flow delta.
export function positionsText(nodes: ControllerNode[]): string {
  return nodes
    .filter((node) => READOUT_NODES.has(node.id))
    .map(
      (node) => `${node.id} ${Math.round(node.x)},${Math.round(node.y)}${node.selected ? '*' : ''}`,
    )
    .join(' · ');
}

// The sizes readout: each node's explicit box, so a resize is visible.
export function sizesText(nodes: ControllerNode[]): string {
  return nodes
    .filter((node) => READOUT_NODES.has(node.id))
    .map(
      (node) =>
        `${node.id} ${Math.round(node.width ?? NODE_WIDTH)}x${Math.round(node.height ?? NODE_HEIGHT)}`,
    )
    .join(' · ');
}

export function edgesText(current: ControllerEdge[]): string {
  return current
    .filter((edge) => !READOUT_EDGES.has(edge.id))
    .map(
      (edge) =>
        `${edge.id} ${edge.source}:${edge.sourceHandle ?? '-'}>${edge.target}:${edge.targetHandle ?? '-'}${edge.selected ? '*' : ''}`,
    )
    .join(' · ');
}

// Every edge's route and markers, so tests see the paint configuration.
export function edgeKindsText(current: ControllerEdge[]): string {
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

export function formatToolbar(prefix: string, position: string, align: string): string {
  return `${prefix}: ${position} ${align}`;
}

// The transition list names every property the press states animate: the
// scale and the opacity. `transition-transform` alone would leave the
// `active:opacity-90` wash to switch instantly (#5187).
const BUTTON_CLASS =
  'rounded-(--radius) border px-3 py-1.5 transition-[transform,opacity] duration-150 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring active:scale-[0.97] active:opacity-90 motion-reduce:transition-none motion-reduce:active:scale-100';

// A readout line. `value` runs inside the text binding, so every signal it
// reads updates the line in place.
export function readout(testID: string, value: () => string) {
  return (
    <Text testID={testID} class="text-muted-foreground text-sm">
      {value()}
    </Text>
  );
}

// A secondary or primary action button with the harness's press feedback.
export function textAction(opts: {
  testID: string;
  label: string;
  primary?: boolean;
  onPress: () => void;
}) {
  return actionButton({
    testID: opts.testID,
    primary: opts.primary,
    onPress: opts.onPress,
    children: (
      <Text
        class={
          opts.primary ? 'text-primary-foreground text-sm' : 'text-secondary-foreground text-sm'
        }
      >
        {opts.label}
      </Text>
    ),
  });
}

// An action button whose content the caller builds, for a label that changes.
export function actionButton(opts: {
  testID: string;
  primary?: boolean;
  onPress: () => void;
  children: JSX.Element;
}) {
  return (
    <Button
      testID={opts.testID}
      onPress={opts.onPress}
      class={`${BUTTON_CLASS} ${
        opts.primary
          ? 'border-primary bg-primary hover:opacity-90'
          : 'border-border bg-secondary hover:bg-muted'
      }`}
    >
      {opts.children}
    </Button>
  );
}

// The node box's label and the note under it.
function nodeLabel(node: NodeRender, note: string) {
  return (
    <View class="flex-1 flex-col items-center justify-center gap-0.5">
      <Text class="text-card-foreground text-sm font-medium">{node.label}</Text>
      <Text class="text-muted-foreground text-xs">{note}</Text>
    </View>
  );
}

// The ordinary node box: a target handle, the label, a source handle.
// Handles draw their own dot on the node border, out of flow; the row
// only lays out the label between them.
export function renderBasicNode(node: NodeRender) {
  return (
    <View
      testID={`node-${node.id}`}
      class="relative h-full flex-row items-center justify-between gap-1"
    >
      <NshFlowHandle node={node.id} kind="target" position="left" id="in" />
      {nodeLabel(node, node.id)}
      <NshFlowHandle node={node.id} position="right" id="out" />
    </View>
  );
}

// Four sides, offsets and per-handle gates on node a; a target that cannot
// start and a source that cannot connect on node b; the ordinary box for the
// other nodes.
export function renderHandlesNode(node: NodeRender) {
  if (node.id === 'a') {
    return (
      <View class="relative h-full">
        <View class="h-full flex-col items-center justify-between">
          <NshFlowHandle node="a" position="top" id="h-top" offset={16} connectableEnd={false} />
          <View class="w-full flex-1 flex-row items-center justify-between">
            <NshFlowHandle node="a" position="left" id="h-left" offset={-12} />
            {nodeLabel(node, 'a · four sides')}
            <NshFlowHandle node="a" position="right" id="h-right" rule={{ maxConnections: 1 }} />
          </View>
          <NshFlowHandle node="a" position="bottom" id="h-bottom" offset={-16} />
        </View>
      </View>
    );
  }

  if (node.id === 'b') {
    return (
      <View class="relative h-full">
        <View class="h-full flex-row items-center justify-between gap-1">
          <NshFlowHandle
            node="b"
            kind="target"
            position="left"
            id="h-target"
            connectableStart={false}
          />
          {nodeLabel(node, 'b · receive only')}
          <NshFlowHandle node="b" position="right" id="h-off" connectable={false} />
        </View>
      </View>
    );
  }

  return (
    <View class="relative h-full">
      <View class="h-full flex-row items-center justify-between gap-1">
        <NshFlowHandle node={node.id} kind="target" position="left" id="in" />
        {nodeLabel(node, node.id)}
        <NshFlowHandle node={node.id} position="right" id="out" />
      </View>
    </View>
  );
}

// The ordinary box with the corner resizers: node a clamps at its minimum,
// node c keeps its aspect ratio. The spec resize handlers ride along when
// the fixture wires them (the view-level trio is gone; the resizer spec is
// the one resize channel, now including per-frame previews).
export function renderResizeNode(
  node: NodeRender,
  handlers?: {
    onResizeStart?: (event: NodeResizeEvent) => void;
    onResize?: (event: NodeResizeEvent) => void;
    onResizeEnd?: (event: NodeResizeEvent) => void;
  },
) {
  return (
    <View testID={`node-${node.id}`} class="relative h-full">
      <View class="h-full flex-row items-center justify-between gap-1">
        {node.id === 'a' ? (
          <NshFlowNodeResizer
            nodeId="a"
            minWidth={100}
            minHeight={40}
            onResizeStart={handlers?.onResizeStart}
            onResize={handlers?.onResize}
            onResizeEnd={handlers?.onResizeEnd}
          />
        ) : node.id === 'c' ? (
          <NshFlowNodeResizer
            nodeId="c"
            minWidth={100}
            minHeight={40}
            keepAspectRatio
            onResizeStart={handlers?.onResizeStart}
            onResize={handlers?.onResize}
            onResizeEnd={handlers?.onResizeEnd}
          />
        ) : null}
        <NshFlowHandle node={node.id} kind="target" position="left" id="in" />
        {nodeLabel(node, node.id)}
        <NshFlowHandle node={node.id} position="right" id="out" />
      </View>
    </View>
  );
}

// The readouts one canvas mirrors from its controller. The stops stay on the
// sink for the module's life; a listener outlives a single view so the
// readouts keep following the controller.
export interface CanvasSink {
  viewport: Signal<Viewport>;
  positions: Signal<string>;
  sizes: Signal<string>;
  edges: Signal<string>;
  edgeKinds: Signal<string>;
  lastConnection: Signal<string>;
  lastEnd: Signal<string>;
  lastStart: Signal<string>;
  lastDelete: Signal<string>;
  lastResize: Signal<string>;
  stops: (() => void)[];
}

export function createSink(flow: Controller): CanvasSink {
  const sink: CanvasSink = {
    viewport: signal<Viewport>(flow.getViewport()),
    positions: signal(positionsText(flow.getNodes())),
    sizes: signal(sizesText(flow.getNodes())),
    edges: signal(edgesText(flow.getEdges())),
    edgeKinds: signal(edgeKindsText(flow.getEdges())),
    lastConnection: signal('none'),
    lastEnd: signal('none'),
    lastStart: signal('none'),
    lastDelete: signal('none'),
    lastResize: signal('none'),
    stops: [],
  };

  sink.stops.push(flow.onViewportChange((next) => sink.viewport.set(next)));
  sink.stops.push(
    flow.onNodesChange((nodes) => {
      sink.positions.set(positionsText(nodes));
      sink.sizes.set(sizesText(nodes));
    }),
  );
  sink.stops.push(
    flow.onEdgesChange((next) => {
      sink.edges.set(edgesText(next));
      sink.edgeKinds.set(edgeKindsText(next));
    }),
  );

  return sink;
}

// The guard refuses anything carrying node a.
function refuseNodeA(set: { nodes: { id: string }[] }): boolean {
  return !set.nodes.some((node) => node.id === 'a');
}

// The handlers every fixture's canvas shares: the connection bookkeeping,
// the delete guard and report, and the resize report.
function baseHandlers(
  flow: Controller,
  sink: CanvasSink | null,
  record: ((line: string) => void) | null,
  onViewport: ((value: Viewport) => void) | null,
): Partial<NshFlowViewProps> {
  return {
    beforeDelete: refuseNodeA,
    onDelete: (event) => {
      sink?.lastDelete.set(
        [...event.nodes.map((node) => node.id), ...event.edges.map((edge) => edge.id)].join(',') ||
          'none',
      );
    },
    onConnectStart: (event) => {
      sink?.lastStart.set(`${event.node}:${event.handle ?? '-'} ${event.kind}`);
      record?.(`connect start ${event.node}:${event.handle ?? '-'} ${event.kind}`);
    },
    onConnect: (event) => {
      sink?.lastConnection.set(formatConnection(event.connection));
      record?.(`connect ${formatConnection(event.connection)}`);
      flow.setEdges(
        Geometry.addEdgeWithDefaults(event.connection, flow.getEdges(), { kind: 'bezier' }),
      );
    },
    onConnectEnd: (event) => {
      sink?.lastEnd.set(
        `${event.connection ? formatConnection(event.connection) : 'none'} @ ${event.position.x.toFixed(0)},${event.position.y.toFixed(0)}`,
      );
      record?.(`connect end ${event.connection ? formatConnection(event.connection) : 'none'}`);
    },
    onReconnect: (event) => {
      flow.reconnectEdge(event.oldEdge.id, event.connection, { shouldReplaceId: true });
    },
    onViewportChange: onViewport
      ? (event) => {
          onViewport(event.viewport);
        }
      : undefined,
  };
}

// Every NshFlowView callback the events fixture logs, on top of the shared
// connection bookkeeping. Each appends its line; the log keeps the most
// recent event last.
function logHandlers(
  flow: Controller,
  sink: CanvasSink | null,
  record: (line: string) => void,
  onViewport: ((value: Viewport) => void) | null,
): Partial<NshFlowViewProps> {
  return {
    ...baseHandlers(flow, sink, record, null),
    onInit: (event) => {
      record(`init ${event.viewport.zoom.toFixed(2)}`);
    },
    onError: (error) => {
      record(`error ${error.id}`);
    },
    onNodesChange: (changes) => {
      record(`nchanges ${changes.length}`);
    },
    onEdgesChange: (changes) => {
      record(`echanges ${changes.length}`);
    },
    onNodeClick: (event) => {
      record(`node click ${event.node.id}`);
    },
    onEdgeClick: (event) => {
      record(`edge click ${event.edge.id}`);
    },
    onNodeContextMenu: (event) => {
      record(`node context ${event.node.id}`);
    },
    onEdgeContextMenu: (event) => {
      record(`edge context ${event.edge.id}`);
    },
    onAuxClick: (event) => {
      const target = event.node
        ? `node:${event.node.id}`
        : event.edge
          ? `edge:${event.edge.id}`
          : 'pane';
      record(
        `aux ${event.button} ${target} ${Math.round(event.position.x)},${Math.round(event.position.y)}`,
      );
    },
    onPaneScroll: (event) => {
      record(`scroll ${Math.round(event.delta.y)}`);
    },
    onNodesDelete: (event) => {
      record(`nodes delete ${event.nodes.length}`);
    },
    onEdgesDelete: (event) => {
      record(`edges delete ${event.edges.length}`);
    },
    onViewportChange: (event) => {
      onViewport?.(event.viewport);
      record(`viewport ${formatViewport(event.viewport)}`);
    },
    onMoveStart: () => {
      record('move start');
    },
    onMove: () => {
      record('move');
    },
    onMoveEnd: () => {
      record('move end');
    },
    onPanePress: (event) => {
      record(`pane press ${Math.round(event.position.x)},${Math.round(event.position.y)}`);
    },
    onPaneContextMenu: (event) => {
      record(`pane context ${Math.round(event.position.x)},${Math.round(event.position.y)}`);
    },
    onNodeDoubleClick: (event) => {
      record(`node double ${event.node.id}`);
    },
    onEdgeDoubleClick: (event) => {
      record(`edge double ${event.edge.id}`);
    },
    onNodeMouseEnter: (event) => {
      record(`node enter ${event.node.id}`);
    },
    onNodeMouseLeave: (event) => {
      record(`node leave ${event.node.id}`);
    },
    onNodeMouseMove: (event) => {
      record(`node move ${event.node.id}`);
    },
    onEdgeMouseEnter: (event) => {
      record(`edge enter ${event.edge.id}`);
    },
    onEdgeMouseLeave: (event) => {
      record(`edge leave ${event.edge.id}`);
    },
    onEdgeMouseMove: (event) => {
      record(`edge move ${event.edge.id}`);
    },
    onPaneMouseEnter: (event) => {
      record(`pane enter ${Math.round(event.position.x)},${Math.round(event.position.y)}`);
    },
    onPaneMouseLeave: (event) => {
      record(`pane leave ${Math.round(event.position.x)},${Math.round(event.position.y)}`);
    },
    onPaneMouseMove: (event) => {
      record(`pane move ${Math.round(event.position.x)},${Math.round(event.position.y)}`);
    },
    onSelectionStart: () => {
      record('selection start');
    },
    onSelectionEnd: () => {
      record('selection end');
    },
    onSelectionDragStart: (event) => {
      record(`selection drag start ${event.nodes.length}`);
    },
    onSelectionDrag: (event) => {
      record(`selection drag ${event.nodes.length}`);
    },
    onSelectionDragStop: (event) => {
      record(`selection drag stop ${event.nodes.length}`);
    },
    onSelectionContextMenu: (event) => {
      record(`selection context ${event.nodes.length}`);
    },
    onNodeDragStart: (event) => {
      record(`node drag start ${event.node.id}`);
    },
    onNodeDragStop: (event) => {
      record(`node drag stop ${event.node.id}`);
    },
    onReconnectStart: (event) => {
      record(`reconnect start ${event.edge.id} ${event.side}`);
    },
    onReconnectEnd: (event) => {
      record(`reconnect end ${event.edge.id}`);
    },
    onClickConnectStart: (event) => {
      record(`click connect start ${event.node}:${event.handle ?? '-'}`);
    },
    onClickConnectEnd: (event) => {
      record(`click connect end ${event.connection ? formatConnection(event.connection) : 'none'}`);
    },
    onSelectionChange: (event) => {
      record(`selection change ${event.nodes.length}/${event.edges.length}`);
    },
  };
}

// The view props that vary per fixture. Each is an explicit FlowCanvas prop
// so the fixture reads its signal inline in JSX and the canvas follows every
// commit; an object built in the component body would be a snapshot.
type LiveViewProps = Pick<
  NshFlowViewProps,
  | 'minZoom'
  | 'maxZoom'
  | 'panOnScroll'
  | 'panOnScrollMode'
  | 'panOnScrollSpeed'
  | 'zoomOnScroll'
  | 'zoomOnPinch'
  | 'zoomOnDoubleClick'
  | 'interactive'
  | 'panOnDrag'
  | 'translateExtent'
  | 'onlyRenderVisibleElements'
  | 'animateViewport'
  | 'fitViewOptions'
  | 'nodesDraggable'
  | 'nodesConnectable'
  | 'selectNodesOnDrag'
  | 'selectionMode'
  | 'selectionKeyCode'
  | 'multiSelectionKeyCode'
  | 'zoomActivationKeyCode'
  | 'panActivationKeyCode'
  | 'nodesFocusable'
  | 'edgesFocusable'
  | 'disableKeyboardA11y'
  | 'autoPanOnNodeFocus'
  | 'deleteKeyCode'
  | 'elementsSelectable'
  | 'elevateNodesOnSelect'
  | 'elevateEdgesOnSelect'
  | 'edgeInteractionWidth'
  | 'liveTracking'
  | 'autoPanOnNodeDrag'
  | 'autoPanOnConnect'
  | 'autoPanOnSelection'
  | 'autoPanSpeed'
  | 'connectionRule'
  | 'connectionLineKind'
  | 'connectionRadius'
  | 'reconnectRadius'
  | 'connectionLineContainerClass'
  | 'edgesReconnectable'
  | 'zIndexMode'
  | 'labelCollision'
>;
// One canvas for one fixture: the shared view props (snap, extent, the
// default connection rule, markers, the accessible name, the guard and the
// connection bookkeeping) with the fixture's renderer, live view props and
// overlay children. `log` adds the full event log; `onViewport` hears every
// viewport commit.
export function FlowCanvas(
  props: {
    flow: Controller;
    sink?: CanvasSink | null;
    renderNode?: (node: NodeRender) => JSX.Element;
    log?: (line: string) => void;
    onViewport?: (value: Viewport) => void;
    children?: JSX.Element;
  } & Partial<LiveViewProps>,
) {
  const core = props.log
    ? logHandlers(props.flow, props.sink ?? null, props.log, props.onViewport ?? null)
    : baseHandlers(props.flow, props.sink ?? null, null, props.onViewport ?? null);

  return (
    <NshFlowView
      controller={props.flow}
      snapToGrid
      snapGrid={GRID}
      nodeExtent={EXTENT}
      connectionRule={props.connectionRule ?? CONNECTION_RULE}
      connectOnClick
      defaultMarkerColor="#2563eb"
      connectionLineStyle={{ color: '#2563eb', width: 3, dashed: true }}
      ariaLabelConfig={{ flow: 'Zone de flux' }}
      attribution={false}
      selectionOnDrag
      testID="flow"
      class="flex-1 min-h-0"
      renderNode={props.renderNode ?? renderBasicNode}
      minZoom={props.minZoom}
      maxZoom={props.maxZoom}
      panOnScroll={props.panOnScroll}
      panOnScrollMode={props.panOnScrollMode}
      panOnScrollSpeed={props.panOnScrollSpeed}
      zoomOnScroll={props.zoomOnScroll}
      zoomOnPinch={props.zoomOnPinch}
      zoomOnDoubleClick={props.zoomOnDoubleClick}
      interactive={props.interactive}
      panOnDrag={props.panOnDrag}
      translateExtent={props.translateExtent}
      onlyRenderVisibleElements={props.onlyRenderVisibleElements}
      animateViewport={props.animateViewport}
      fitViewOptions={props.fitViewOptions}
      nodesDraggable={props.nodesDraggable}
      nodesConnectable={props.nodesConnectable}
      selectNodesOnDrag={props.selectNodesOnDrag}
      selectionMode={props.selectionMode}
      selectionKeyCode={props.selectionKeyCode}
      multiSelectionKeyCode={props.multiSelectionKeyCode}
      zoomActivationKeyCode={props.zoomActivationKeyCode}
      panActivationKeyCode={props.panActivationKeyCode}
      nodesFocusable={props.nodesFocusable}
      edgesFocusable={props.edgesFocusable}
      disableKeyboardA11y={props.disableKeyboardA11y}
      autoPanOnNodeFocus={props.autoPanOnNodeFocus}
      deleteKeyCode={props.deleteKeyCode}
      elementsSelectable={props.elementsSelectable}
      elevateNodesOnSelect={props.elevateNodesOnSelect}
      elevateEdgesOnSelect={props.elevateEdgesOnSelect}
      edgeInteractionWidth={props.edgeInteractionWidth}
      labelCollision={props.labelCollision}
      liveTracking={props.liveTracking}
      autoPanOnNodeDrag={props.autoPanOnNodeDrag}
      autoPanOnConnect={props.autoPanOnConnect}
      autoPanOnSelection={props.autoPanOnSelection}
      autoPanSpeed={props.autoPanSpeed}
      connectionLineKind={props.connectionLineKind}
      connectionRadius={props.connectionRadius}
      reconnectRadius={props.reconnectRadius}
      connectionLineContainerClass={props.connectionLineContainerClass}
      edgesReconnectable={props.edgesReconnectable}
      zIndexMode={props.zIndexMode}
      {...core}
    >
      {props.children}
    </NshFlowView>
  );
}
