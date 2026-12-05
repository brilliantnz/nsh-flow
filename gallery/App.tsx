import { mount, signal, Text, View } from 'nsh';
import { Button } from 'nsh/base';
import { Window } from 'nsh/desktop';
import { FlowView, type FlowEdgeRender, type FlowNodeRender, type Viewport } from 'nsh-flow';

// The graph belongs to the app; FlowView draws it and reports viewport
// changes. The fallback node box is 150 × 56 flow points.
const initialNodes: FlowNodeRender[] = [
  { id: 'a', x: 60, y: 80, label: 'Intake', selected: false },
  { id: 'b', x: 300, y: 200, label: 'Review', selected: true },
  { id: 'c', x: 560, y: 100, label: 'Publish', selected: false },
  { id: 'd', x: 300, y: 400, label: 'Archive', selected: false },
];

const initialEdges: FlowEdgeRender[] = [
  { id: 'a-b', source: 'a', target: 'b' },
  { id: 'b-c', source: 'b', target: 'c' },
  { id: 'b-d', source: 'b', target: 'd' },
];

const IDENTITY: Viewport = { x: 0, y: 0, zoom: 1 };
const MIN_ZOOM = 0.5;
const MAX_ZOOM = 2;

// The center of the first node's fallback box: zoom buttons keep it in place.
const FOCUS = { x: 135, y: 108 };

function zoomAround(
  viewport: Viewport,
  focus: { x: number; y: number },
  targetZoom: number,
): Viewport {
  const zoom = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, targetZoom));
  const ratio = zoom / viewport.zoom;

  return {
    x: focus.x - (focus.x - viewport.x) * ratio,
    y: focus.y - (focus.y - viewport.y) * ratio,
    zoom,
  };
}

function readout(viewport: Viewport): string {
  return `x ${viewport.x.toFixed(0)} · y ${viewport.y.toFixed(0)} · zoom ${viewport.zoom.toFixed(2)}`;
}

function App() {
  const nodes = signal(initialNodes);
  const edges = signal(initialEdges);
  const viewport = signal<Viewport>(IDENTITY);

  const zoomTo = (zoom: number) => viewport.set(zoomAround(viewport(), FOCUS, zoom));
  const panBy = (x: number, y: number) => {
    viewport.update((current) => ({ ...current, x: current.x + x, y: current.y + y }));
  };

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
          onPress={() => zoomTo(0.5)}
        >
          <Text class="text-secondary-foreground text-sm">Zoom out</Text>
        </Button>
        <Button
          testID="zoom-in"
          class="rounded-(--radius) border border-border bg-secondary px-3 py-1.5 transition-transform duration-150 hover:bg-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring active:scale-[0.97] active:opacity-90 motion-reduce:transition-none motion-reduce:active:scale-100"
          onPress={() => zoomTo(2)}
        >
          <Text class="text-secondary-foreground text-sm">Zoom in</Text>
        </Button>
        <Button
          testID="pan"
          class="rounded-(--radius) border border-border bg-secondary px-3 py-1.5 transition-transform duration-150 hover:bg-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring active:scale-[0.97] active:opacity-90 motion-reduce:transition-none motion-reduce:active:scale-100"
          onPress={() => panBy(40, 20)}
        >
          <Text class="text-secondary-foreground text-sm">Pan +40/+20</Text>
        </Button>
        <Button
          testID="reset-view"
          class="rounded-(--radius) border border-border bg-primary px-3 py-1.5 transition-transform duration-150 hover:opacity-90 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring active:scale-[0.97] active:opacity-90 motion-reduce:transition-none motion-reduce:active:scale-100"
          onPress={() => viewport.set(IDENTITY)}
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
