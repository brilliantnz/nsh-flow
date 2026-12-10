// The edges canvas with the connection readouts: every route kind, both
// marker kinds, labels, handles, connection rules, click-to-connect, and
// reconnection.

import { View } from 'nsh';
import { Controller } from 'nsh-flow';
import {
  FlowCanvas,
  createEdges,
  createNodes,
  createSink,
  mountFixtureEntry,
  readout,
} from './shared';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);

export function EdgesFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      {readout('edges', () => sink.edges())}
      {readout('edge-kinds', () => sink.edgeKinds())}
      {readout(
        'connection',
        () =>
          `connection: ${sink.lastConnection()} · end: ${sink.lastEnd()} · start: ${sink.lastStart()}`,
      )}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas flow={flow} sink={sink} />
      </View>
    </View>
  );
}

mountFixtureEntry(() => <EdgesFixture />);
