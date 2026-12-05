import { mount, signal, Text, View } from 'nsh';
import { Button } from 'nsh/base';
import { Window } from 'nsh/desktop';
import {
  FlowController,
  FlowView,
  type ControllerEdge,
  type ControllerNode,
  type FlowEdgeRender,
  type FlowNodeRender,
  type Viewport,
} from 'nsh-flow';

// The graph belongs to the app's controller; FlowView draws the render
// payloads the app maps from it. The fallback node box is 150 × 56 flow
// points, so the demo nodes state that size explicitly and a fit has real
// bounds to use.
const NODE_WIDTH = 150;
const NODE_HEIGHT = 56;

const initialNodes: ControllerNode[] = [
  {
    id: 'a',
    x: 60,
    y: 80,
    width: NODE_WIDTH,
    height: NODE_HEIGHT,
    selected: false,
    label: 'Intake',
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
    data: { label: 'Publish' },
  },
  {
    id: 'd',
    x: 300,
    y: 400,
    width: NODE_WIDTH,
    height: NODE_HEIGHT,
    selected: false,
    label: 'Archive',
    data: { label: 'Archive' },
  },
];

const initialEdges: ControllerEdge[] = [
  { id: 'a-b', source: 'a', target: 'b', selected: false, data: null },
  { id: 'b-c', source: 'b', target: 'c', selected: false, data: null },
  { id: 'b-d', source: 'b', target: 'd', selected: false, data: null },
];

const IDENTITY: Viewport = { x: 0, y: 0, zoom: 1 };
const MIN_ZOOM = 0.5;
const MAX_ZOOM = 2;

// The controller owns the graph for the life of the module.
const flow = new FlowController({
  initialNodes,
  initialEdges,
  minZoom: MIN_ZOOM,
  maxZoom: MAX_ZOOM,
});

// Until FlowView reports its layout to the controller, the demo assumes a
// 1200 × 700 view so the center-anchored zoom and fit calls have a size.
flow.setViewSize(1200, 700);

// The stops are kept for the module's life; the listener must outlive App's
// single run so it can keep mirroring the controller's viewport.
const subscriptions: (() => void)[] = [];

function nodeLabel(node: ControllerNode): string {
  if (node.label !== null && node.label !== undefined) return node.label;

  const data = node.data;
  if (data !== null && typeof data === 'object' && 'label' in data) {
    const label = (data as { label?: unknown }).label;
    if (label !== null && label !== undefined) return String(label);
  }

  return node.id;
}

function renderNode(node: ControllerNode): FlowNodeRender {
  return {
    id: node.id,
    x: node.x,
    y: node.y,
    width: node.width,
    height: node.height,
    selected: node.selected,
    label: nodeLabel(node),
  };
}

function renderEdge(edge: ControllerEdge): FlowEdgeRender {
  return { id: edge.id, source: edge.source, target: edge.target };
}

function readout(viewport: Viewport): string {
  return `x ${viewport.x.toFixed(0)} · y ${viewport.y.toFixed(0)} · zoom ${viewport.zoom.toFixed(2)}`;
}

function App() {
  // FlowView is not wired to the controller in this demo: its render payloads
  // and viewport come from signals, and the controller's listener mirrors the
  // viewport into the one the canvas draws.
  const nodes = signal(flow.getNodes().map(renderNode));
  const edges = signal(flow.getEdges().map(renderEdge));
  const viewport = signal<Viewport>(flow.getViewport());

  subscriptions.push(flow.onViewportChange((next) => viewport.set(next)));

  return (
    <View style={{ flex: 1 }} class="bg-background">
      <View class="gap-1 px-4 pt-4">
        <Text class="text-foreground text-lg font-semibold">Flow canvas</Text>
        <Text testID="viewport-readout" class="text-muted-foreground text-sm">
          {readout(viewport())}
        </Text>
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
      </View>

      <FlowView
        nodes={nodes()}
        edges={edges()}
        viewport={viewport()}
        fitView={true}
        onViewportChange={({ viewport: next }) => viewport.set(next)}
        renderNode={(node) => (
          <View class="h-full flex-col justify-center gap-1">
            <Text class="text-card-foreground text-sm font-medium">{node.label}</Text>
            <Text class="text-muted-foreground text-xs">{node.id}</Text>
          </View>
        )}
      >
        <View class="absolute bottom-4 right-4 rounded-(--radius) border border-border bg-popover px-3 py-2">
          <Text class="text-popover-foreground text-sm">Canvas overlay</Text>
        </View>
      </FlowView>
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
