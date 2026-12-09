// The uncontrolled page: the prop payloads and local viewport the
// standalone no-controller app uses. The canvas keeps its controller, as the
// shared gallery canvas always did; the gestures feed the local viewport
// signal through onViewportChange, and the real no-controller canvas is the
// separate UncontrolledApp entry.

import { Text, View, mount, signal } from 'nsh';
import { Window } from 'nsh/desktop';
import { Controller, type Viewport } from 'nsh-flow';
import {
  FlowCanvas,
  IDENTITY,
  UNCONTROLLED_EDGES,
  UNCONTROLLED_NODES,
  createEdges,
  createNodes,
  formatViewport,
  readout,
  textAction,
} from './shared';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const uncontrolledViewport = signal<Viewport>(IDENTITY);

function UncontrolledPageFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      <View class="flex-row flex-wrap items-center gap-2">
        <View class="rounded-(--radius) border border-border bg-card px-3 py-2">
          <Text class="text-card-foreground text-sm">{UNCONTROLLED_NODES[0].label}</Text>
        </View>
        <View class="rounded-(--radius) border border-border bg-card px-3 py-2">
          <Text class="text-card-foreground text-sm">{UNCONTROLLED_NODES[1].label}</Text>
        </View>
        <View class="rounded-(--radius) border border-border bg-card px-3 py-2">
          <Text class="text-muted-foreground text-sm">{UNCONTROLLED_EDGES[0].label}</Text>
        </View>
      </View>
      <View class="flex-row flex-wrap items-center gap-2">
        {textAction({
          testID: 'uncontrolled-pan',
          label: 'Pan +40/+20',
          onPress: () =>
            uncontrolledViewport.update((current) => ({
              x: current.x + 40,
              y: current.y + 20,
              zoom: current.zoom,
            })),
        })}
        {textAction({
          testID: 'uncontrolled-zoom',
          label: 'Toggle zoom',
          onPress: () =>
            uncontrolledViewport.update((current) => ({
              ...current,
              zoom: current.zoom === 1 ? 1.2 : 1,
            })),
        })}
        {textAction({
          testID: 'uncontrolled-reset',
          label: 'Reset',
          primary: true,
          onPress: () => uncontrolledViewport.set(IDENTITY),
        })}
      </View>
      {readout('uncontrolled-viewport', () => formatViewport(uncontrolledViewport()))}
      {readout(
        'uncontrolled-items',
        () => `${UNCONTROLLED_NODES.length} nodes · ${UNCONTROLLED_EDGES.length} edge`,
      )}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas flow={flow} onViewport={(next) => uncontrolledViewport.set(next)} />
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <UncontrolledPageFixture />
  </Window>
));
