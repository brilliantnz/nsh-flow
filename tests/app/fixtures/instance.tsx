// The controller page: the representative queries and mutations with the
// result and viewport readouts.

import { View, mount, signal } from 'nsh';
import { Window } from 'nsh/desktop';
import { Controller } from 'nsh-flow';
import {
  FlowCanvas,
  createEdges,
  createNodes,
  createSink,
  formatViewport,
  readout,
  textAction,
} from './shared';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);
const instanceResult = signal('ready');

function InstanceFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      <View class="flex-row flex-wrap items-center gap-2">
        {textAction({
          testID: 'int-get-nodes',
          label: 'getNodes',
          onPress: () =>
            instanceResult.set(
              `nodes ${flow
                .getNodes()
                .map((node) => node.id)
                .join(',')}`,
            ),
        })}
        {textAction({
          testID: 'int-get-node',
          label: 'getNode',
          onPress: () => {
            const node = flow.getNode('c');
            instanceResult.set(
              node
                ? `node ${node.id} at ${Math.round(node.x)},${Math.round(node.y)}`
                : 'node c: none',
            );
          },
        })}
        {textAction({
          testID: 'int-edge-id',
          label: 'edgeId',
          onPress: () =>
            instanceResult.set(
              `edge id ${flow.edgeId({ source: 'a', sourceHandle: 'out', target: 'b', targetHandle: 'in' })}`,
            ),
        })}
        {textAction({
          testID: 'int-nodes-bounds',
          label: 'getNodesBounds',
          onPress: () => {
            const bounds = flow.getNodesBounds();
            instanceResult.set(
              `bounds ${Math.round(bounds.x)},${Math.round(bounds.y)} ${Math.round(bounds.width)}x${Math.round(bounds.height)}`,
            );
          },
        })}
        {textAction({
          testID: 'int-update-node-data',
          label: 'updateNodeData',
          onPress: () => {
            flow.updateNodeData('a', { phase: 'updated' });
            instanceResult.set(`data a ${JSON.stringify(flow.getNode('a')?.data ?? null)}`);
          },
        })}
        {textAction({
          testID: 'int-snapshot',
          label: 'toSnapshot',
          onPress: () => {
            const snapshot = flow.toSnapshot();
            instanceResult.set(
              `snapshot ${snapshot.nodes.length} nodes ${snapshot.edges.length} edges`,
            );
          },
        })}
        {textAction({
          testID: 'int-zoom-to',
          label: 'zoomTo',
          onPress: () => {
            flow.zoomTo(1.2);
            instanceResult.set(`zoom ${flow.getZoom().toFixed(2)}`);
          },
        })}
      </View>
      {readout('instance-readout', () => instanceResult())}
      {readout('viewport-readout', () => formatViewport(sink.viewport()))}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas flow={flow} sink={sink} />
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <InstanceFixture />
  </Window>
));
