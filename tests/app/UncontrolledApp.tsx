// The standalone no-controller demo: one canvas mounted with no controller.
// `defaultNodes` / `defaultEdges` seed the canvas's own lists once, and the
// viewport prop plus `onViewportChange` keep the buttons and the gesture
// reports in step.
import { View, mount, signal } from 'nsh';
import { Window } from 'nsh/desktop';
import { NshFlowView, type Viewport } from 'nsh-flow';
import {
  IDENTITY,
  UNCONTROLLED_EDGES,
  UNCONTROLLED_NODES,
  formatViewport,
  readout,
  textAction,
} from './fixtures/shared';

const uncontrolledViewport = signal<Viewport>(IDENTITY);

function UncontrolledApp() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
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
        <NshFlowView
          defaultNodes={UNCONTROLLED_NODES}
          defaultEdges={UNCONTROLLED_EDGES}
          viewport={uncontrolledViewport()}
          onViewportChange={(event) => uncontrolledViewport.set(event.viewport)}
          ariaLabelConfig={{ flow: 'Zone de flux' }}
          attributionPosition="topLeft"
          testID="flow"
          class="flex-1 min-h-0"
        />
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <UncontrolledApp />
  </Window>
));
