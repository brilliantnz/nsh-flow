// The handles canvas: the variant source/target markup with its
// configuration and event readouts.

import { mount, View } from 'nsh';
import { Window } from 'nsh/desktop';
import { Controller } from 'nsh-flow';
import {
  FlowCanvas,
  createEdges,
  createNodes,
  createSink,
  readout,
  renderHandlesNode,
} from './shared';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);

function HandlesFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      {readout(
        'handle-config',
        () =>
          'a source: left -12 · top 16 (no drop) · bottom 0 · right 0 (max 1) · b target: left (no start) · b source: right (off)',
      )}
      {readout(
        'handle-events',
        () => `connection: ${sink.lastConnection()} · start: ${sink.lastStart()}`,
      )}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas flow={flow} sink={sink} renderNode={renderHandlesNode} />
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <HandlesFixture />
  </Window>
));
