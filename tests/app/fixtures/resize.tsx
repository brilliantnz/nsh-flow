// The resize canvas: the corner handles on nodes a and c with the size and
// resize readouts, and the built-in controls for the lock test.

import { View } from 'nsh';
import { Controller, NshFlowControls } from 'nsh-flow';
import {
  FlowCanvas,
  createEdges,
  createNodes,
  createSink,
  mountFixtureEntry,
  readout,
  renderResizeNode,
} from './shared';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);

export function ResizeFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      {readout('sizes', () => sink.sizes())}
      {readout('resize-readout', () => `resize: ${sink.lastResize()}`)}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas
          flow={flow}
          sink={sink}
          renderNode={(node) =>
            renderResizeNode(node, {
              onResize: (event) =>
                sink.lastResize.set(
                  `${event.node.id} ${Math.round(event.params.width)}x${Math.round(event.params.height)}`,
                ),
            })
          }
        >
          <NshFlowControls position="topRight" />
        </FlowCanvas>
      </View>
    </View>
  );
}

mountFixtureEntry(() => <ResizeFixture />);
