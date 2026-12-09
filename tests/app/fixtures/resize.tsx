// The resize canvas: the corner handles on nodes a and c with the size and
// resize readouts, and the built-in controls for the lock test.

import { mount, View } from 'nsh';
import { Window } from 'nsh/desktop';
import { Controller, NshFlowControls } from 'nsh-flow';
import {
  FlowCanvas,
  createEdges,
  createNodes,
  createSink,
  readout,
  renderResizeNode,
} from './shared';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);

function ResizeFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      {readout('sizes', () => sink.sizes())}
      {readout('resize-readout', () => `resize: ${sink.lastResize()}`)}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas flow={flow} sink={sink} renderNode={renderResizeNode}>
          <NshFlowControls position="topRight" />
        </FlowCanvas>
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <ResizeFixture />
  </Window>
));
