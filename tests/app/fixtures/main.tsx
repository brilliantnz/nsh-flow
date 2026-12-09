// The default canvas with its readouts: node drags, snap, extent, the
// delete guard, the viewport buttons, and the built-in controls.

import { mount, View } from 'nsh';
import { Window } from 'nsh/desktop';
import { Controller, NshFlowControls } from 'nsh-flow';
import {
  FlowCanvas,
  IDENTITY,
  createEdges,
  createNodes,
  createSink,
  formatViewport,
  readout,
  textAction,
} from './shared';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);

function panViewport(): void {
  const current = sink.viewport();

  flow.setViewport({ x: current.x + 40, y: current.y + 20, zoom: current.zoom });
}

function resetViewport(): void {
  flow.setViewport(IDENTITY);
}

function MainFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      <View class="flex-row flex-wrap items-center gap-2">
        {textAction({ testID: 'zoom-out', label: 'Zoom out', onPress: () => flow.zoomOut() })}
        {textAction({ testID: 'zoom-in', label: 'Zoom in', onPress: () => flow.zoomIn() })}
        {textAction({ testID: 'fit-view', label: 'Fit', onPress: () => flow.fitView() })}
        {textAction({ testID: 'pan', label: 'Pan +40/+20', onPress: panViewport })}
        {textAction({
          testID: 'reset-view',
          label: 'Reset',
          primary: true,
          onPress: resetViewport,
        })}
      </View>
      {readout('viewport-readout', () => formatViewport(sink.viewport()))}
      {readout('positions', () => sink.positions())}
      {readout('deleted', () => `deleted: ${sink.lastDelete()}`)}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas flow={flow} sink={sink}>
          <NshFlowControls position="topRight" />
        </FlowCanvas>
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <MainFixture />
  </Window>
));
