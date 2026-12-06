import { mount, setTheme, signal, Text, token, View, type Theme } from 'nsh';
import { Button } from 'nsh/base';
import { Window } from 'nsh/desktop';
import {
  NshFlowAttribution,
  NshFlowEdgeLabelRenderer,
  NshFlowEdgeText,
  NshFlowEdgeToolbar,
  NshFlowBackground,
  Controller,
  NshFlowControls,
  Geometry,
  NshFlowView,
  NshFlowHandle,
  NshFlowMiniMap,
  NshFlowNodeResizer,
  NshFlowNodeToolbar,
  NshFlowPanel,
  NshFlowViewportPortal,
  type ConnectionRule,
  type ControllerEdge,
  type ControllerNode,
  type BackgroundVariant,
  type Connection,
  type Viewport,
} from 'nsh-flow';

// The controller owns the graph; NshFlowView draws it, mirrors its changes and
// writes drags back. Two nodes start selected so a drag of one moves both;
// the last node is pinned in place so a drag on it falls through to the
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

// Strict pairing, at most two connections per from handle, no cycles.
const CONNECTION_RULE: ConnectionRule = {
  mode: 'strict',
  maxConnections: 2,
  allowCycles: false,
};

const IDENTITY: Viewport = { x: 0, y: 0, zoom: 1 };

// The theme switch proves every surface reads the app's theme: a different
// radius, primary, border, and muted surface at once. The default is nsh's
// neutral theme (no `nsh.json` `"theme"`); `setTheme(null)` restores it.
const SAMPLE_THEME: Theme = {
  cssVars: {
    theme: { radius: '0.25rem' },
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
const MIN_ZOOM = 0.5;
const MAX_ZOOM = 2;

// The flow-space rectangle every dragged node box stays inside. It is roomy
// for the demo's normal drags and reachable by the extent test.
const EXTENT = { x: 0, y: 0, width: 760, height: 360 };

// The grid a committed drag rounds to.
const GRID = { x: 20, y: 20 };

// The controller owns the graph for the life of the module.
const flow = new Controller({
  initialNodes,
  initialEdges,
  minZoom: MIN_ZOOM,
  maxZoom: MAX_ZOOM,
});

// The stops are kept for the module's life; a listener must outlive App's
// single run so it can keep mirroring the controller's state.
const subscriptions: (() => void)[] = [];

function readout(viewport: Viewport): string {
  return `x ${viewport.x.toFixed(0)} · y ${viewport.y.toFixed(0)} · zoom ${viewport.zoom.toFixed(2)}`;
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

// Edges as `id sourceHandle>targetHandle` pairs; `*` marks a selected edge.
// The two showcase-only edges stay out of this line so it keeps its original
// height; their routes show in the absolute `edge-kinds` readout instead.
const READOUT_EDGES = new Set(['e-f', 'f-e']);
const READOUT_NODES = new Set(['a', 'b', 'c', 'd']);

function edgesText(edges: ControllerEdge[]): string {
  return edges
    .filter((edge) => !READOUT_EDGES.has(edge.id))
    .map(
      (edge) =>
        `${edge.id} ${edge.source}:${edge.sourceHandle ?? '-'}>${edge.target}:${edge.targetHandle ?? '-'}${edge.selected ? '*' : ''}`,
    )
    .join(' · ');
}

// Every edge's route and markers, so tests see the paint configuration.
function edgeKindsText(edges: ControllerEdge[]): string {
  return edges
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

function connectionText(connection: Connection): string {
  return `${connection.source}:${connection.sourceHandle ?? '-'} → ${connection.target}:${connection.targetHandle ?? '-'}`;
}

function App() {
  const viewport = signal<Viewport>(flow.getViewport());
  const positions = signal(positionsText(flow.getNodes()));
  const sizes = signal(sizesText(flow.getNodes()));
  const lastResize = signal('none');
  const edges = signal(edgesText(flow.getEdges()));
  const edgeKinds = signal(edgeKindsText(flow.getEdges()));
  const lastConnection = signal('none');
  const lastEnd = signal('none');
  const lastStart = signal('none');
  const lastDelete = signal('none');
  const lastEvent = signal('event -');
  const recordEvent = (line: string) => lastEvent.update((current) => `${current} · ${line}`);
  const grid = signal<BackgroundVariant>('dots');
  const themeName = signal<'default' | 'sample'>('default');

  subscriptions.push(flow.onViewportChange((next) => viewport.set(next)));
  subscriptions.push(
    flow.onNodesChange((nodes) => {
      positions.set(positionsText(nodes));
      sizes.set(sizesText(nodes));
    }),
  );
  subscriptions.push(
    flow.onEdgesChange((next) => {
      edges.set(edgesText(next));
      edgeKinds.set(edgeKindsText(next));
    }),
  );

  return (
    <View style={{ flex: 1 }} class="bg-background">
      <View class="gap-1 px-4 pt-4">
        <Text class="text-foreground text-lg font-semibold">Flow canvas</Text>
        <Text testID="viewport-readout" class="text-muted-foreground text-sm">
          {readout(viewport())}
        </Text>
        <Text testID="positions" class="text-muted-foreground text-sm">
          {positions()}
        </Text>
        <Text testID="sizes" class="text-muted-foreground text-sm">
          {sizes()}
        </Text>
        <Text testID="edges" class="text-muted-foreground text-sm">
          {edges()}
        </Text>
        <Text testID="connection" class="text-muted-foreground text-sm">
          connection: {lastConnection()} · end: {lastEnd()} · start: {lastStart()}
        </Text>
        <Text testID="deleted" class="text-muted-foreground text-sm">
          deleted: {lastDelete()}
        </Text>
        <View class="flex-row flex-wrap items-center gap-4">
          <Text testID="resize-readout" class="text-muted-foreground text-sm">
            resize: {lastResize()}
          </Text>
          <Text testID="theme-readout" class="text-muted-foreground text-sm">
            theme: {themeName()} · radius {token('radius')} · primary {token('primary')}
          </Text>
        </View>
      </View>

      <View class="flex-row flex-wrap items-center gap-2 px-4 py-3">
        <Button
          testID="zoom-out"
          class="rounded-(--radius) border border-border bg-secondary px-3 py-1.5 transition-transform duration-150 hover:bg-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring active:scale-[0.97] active:opacity-90 motion-reduce:transition-none motion-reduce:active:scale-100"
          onPress={() => flow.zoomOut()}
        >
          <Text class="text-secondary-foreground text-sm">Zoom out</Text>
        </Button>
        <Button
          testID="zoom-in"
          class="rounded-(--radius) border border-border bg-secondary px-3 py-1.5 transition-transform duration-150 hover:bg-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring active:scale-[0.97] active:opacity-90 motion-reduce:transition-none motion-reduce:active:scale-100"
          onPress={() => flow.zoomIn()}
        >
          <Text class="text-secondary-foreground text-sm">Zoom in</Text>
        </Button>
        <Button
          testID="fit-view"
          class="rounded-(--radius) border border-border bg-secondary px-3 py-1.5 transition-transform duration-150 hover:bg-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring active:scale-[0.97] active:opacity-90 motion-reduce:transition-none motion-reduce:active:scale-100"
          onPress={() => flow.fitView()}
        >
          <Text class="text-secondary-foreground text-sm">Fit</Text>
        </Button>
        <Button
          testID="pan"
          class="rounded-(--radius) border border-border bg-secondary px-3 py-1.5 transition-transform duration-150 hover:bg-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring active:scale-[0.97] active:opacity-90 motion-reduce:transition-none motion-reduce:active:scale-100"
          onPress={() =>
            flow.setViewport({
              x: viewport().x + 40,
              y: viewport().y + 20,
              zoom: viewport().zoom,
            })
          }
        >
          <Text class="text-secondary-foreground text-sm">Pan +40/+20</Text>
        </Button>
        <Button
          testID="reset-view"
          class="rounded-(--radius) border border-border bg-primary px-3 py-1.5 transition-transform duration-150 hover:opacity-90 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring active:scale-[0.97] active:opacity-90 motion-reduce:transition-none motion-reduce:active:scale-100"
          onPress={() => flow.setViewport(IDENTITY)}
        >
          <Text class="text-primary-foreground text-sm">Reset</Text>
        </Button>
        <Button
          testID="grid"
          class="rounded-(--radius) border border-border bg-secondary px-3 py-1.5 text-secondary-foreground text-sm transition-transform duration-150 hover:bg-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring active:scale-[0.97] active:opacity-90 motion-reduce:transition-none motion-reduce:active:scale-100"
          onPress={() =>
            grid.update((current) =>
              current === 'dots' ? 'lines' : current === 'lines' ? 'cross' : 'dots',
            )
          }
        >
          <Text class="text-secondary-foreground text-sm">Grid: {grid()}</Text>
        </Button>
        <Button
          testID="theme"
          class="rounded-(--radius) border border-border bg-secondary px-3 py-1.5 text-secondary-foreground text-sm transition-transform duration-150 hover:bg-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring active:scale-[0.97] active:opacity-90 motion-reduce:transition-none motion-reduce:active:scale-100"
          onPress={() => {
            if (themeName() === 'default') {
              setTheme(SAMPLE_THEME);
              themeName.set('sample');
            } else {
              setTheme(null);
              themeName.set('default');
            }
          }}
        >
          <Text class="text-secondary-foreground text-sm">Theme: {themeName()}</Text>
        </Button>
        <View
          testID="theme-swatch"
          class="h-6 w-6 rounded-(--radius) border border-border bg-card"
        />
      </View>

      <NshFlowView
        controller={flow}
        snapToGrid={true}
        snapGrid={GRID}
        nodeExtent={EXTENT}
        connectionRule={CONNECTION_RULE}
        connectOnClick={true}
        defaultEdgeOptions={{ kind: 'bezier' }}
        defaultMarkerColor="#2563eb"
        connectionLineStyle={{ color: '#2563eb', width: 3, dashed: true }}
        renderNode={(node) => (
          <View class="h-full flex-row items-center justify-between gap-1">
            {node.id === 'a' ? (
              <NshFlowNodeResizer nodeId="a" minWidth={100} minHeight={40} />
            ) : node.id === 'c' ? (
              <NshFlowNodeResizer nodeId="c" minWidth={100} minHeight={40} keepAspectRatio />
            ) : null}
            <NshFlowHandle node={node.id} kind="target" position="left" id="in" />
            <View class="flex-1 flex-col items-center justify-center gap-0.5">
              <Text class="text-card-foreground text-sm font-medium">{node.label}</Text>
              <Text class="text-muted-foreground text-xs">{node.id}</Text>
            </View>
            <NshFlowHandle node={node.id} kind="source" position="right" id="out" />
          </View>
        )}
        onInit={(event) => {
          recordEvent(`init ${event.viewport.zoom.toFixed(2)}`);
        }}
        onNodesChange={(changes) => {
          recordEvent(`nchanges ${changes.length}`);
        }}
        onEdgesChange={(changes) => {
          recordEvent(`echanges ${changes.length}`);
        }}
        onNodeClick={(event) => {
          recordEvent(`node click ${event.node.id}`);
        }}
        onEdgeClick={(event) => {
          recordEvent(`edge click ${event.edge.id}`);
        }}
        onNodeContextMenu={(event) => {
          recordEvent(`node context ${event.node.id}`);
        }}
        onEdgeContextMenu={(event) => {
          recordEvent(`edge context ${event.edge.id}`);
        }}
        onPaneScroll={(event) => {
          recordEvent(`scroll ${Math.round(event.delta.y)}`);
        }}
        onNodesDelete={(event) => {
          recordEvent(`nodes delete ${event.nodes.length}`);
        }}
        onEdgesDelete={(event) => {
          recordEvent(`edges delete ${event.edges.length}`);
        }}
        onConnectStart={(event) => {
          lastStart.set(`${event.node}:${event.handle ?? '-'} ${event.kind}`);
        }}
        onConnect={(event) => {
          lastConnection.set(connectionText(event.connection));
          flow.setEdges(
            Geometry.addEdgeWithDefaults(event.connection, flow.getEdges(), {
              kind: 'bezier',
            }),
          );
        }}
        onConnectEnd={(event) => {
          lastEnd.set(
            `${event.connection ? connectionText(event.connection) : 'none'} @ ${event.position.x.toFixed(0)},${event.position.y.toFixed(0)}`,
          );
        }}
        onReconnect={(event) => {
          flow.reconnectEdge(event.oldEdge.id, event.connection, { shouldReplaceId: true });
        }}
        attribution={false}
        selectionOnDrag
        // The accessible strings come from the app: the canvas landmark's name
        // is localized while the node names keep the default template.
        ariaLabelConfig={{ flow: 'Zone de flux' }}
        beforeDelete={(set) => !set.nodes.some((node) => node.id === 'a')}
        onNodeResize={(event) => {
          lastResize.set(
            `${event.node.id} ${Math.round(event.params.width)}x${Math.round(event.params.height)}`,
          );
        }}
        onDelete={(event) => {
          lastDelete.set(
            [...event.nodes.map((node) => node.id), ...event.edges.map((edge) => edge.id)].join(
              ',',
            ) || 'none',
          );
        }}
      >
        <NshFlowBackground variant={grid()} gap={24} size={1.5} />
        <NshFlowControls position="topRight" />
        <NshFlowMiniMap position="bottomRight" />
        <NshFlowAttribution position="bottomLeft" />
        <NshFlowPanel position="topLeft">
          <Text class="text-popover-foreground text-sm">Canvas overlay</Text>
        </NshFlowPanel>
        <NshFlowNodeToolbar position="top">
          <Text class="text-popover-foreground text-xs">Node actions</Text>
        </NshFlowNodeToolbar>
        <NshFlowEdgeToolbar position="top">
          <Text class="text-popover-foreground text-xs">Edge actions</Text>
        </NshFlowEdgeToolbar>
        <NshFlowEdgeText x={375} y={280} label="Edge text" />
        <NshFlowEdgeLabelRenderer>
          <View style={{ position: 'absolute', left: 430, top: 250 }}>
            <Text class="text-muted-foreground text-xs">Edge label</Text>
          </View>
        </NshFlowEdgeLabelRenderer>
        <NshFlowViewportPortal>
          <View style={{ position: 'absolute', left: 600, top: 260 }}>
            <Text class="text-muted-foreground text-xs">Portal badge</Text>
          </View>
        </NshFlowViewportPortal>
      </NshFlowView>
      <Text
        testID="event-readout"
        class="text-muted-foreground text-xs pointer-events-none"
        style={{ position: 'absolute', left: 8, bottom: 48 }}
      >
        {lastEvent()}
      </Text>
      <Text
        testID="edge-kinds"
        class="text-muted-foreground text-xs pointer-events-none"
        style={{ position: 'absolute', left: 8, bottom: 32 }}
      >
        {edgeKinds()}
      </Text>
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
