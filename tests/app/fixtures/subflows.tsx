// The sub-flows canvas: a group added on demand with the child's placed box.

import { View, mount, signal } from 'nsh';
import { Window } from 'nsh/desktop';
import { Controller } from 'nsh-flow';
import { FlowCanvas, createEdges, createNodes, createSink, readout, textAction } from './shared';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);
const subflowReadout = signal('subflow: none');

function SubflowsFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      <View class="flex-row flex-wrap items-center gap-2">
        {textAction({
          testID: 'subflow-add',
          label: 'Add group',
          onPress: () => {
            flow.addNodes([
              {
                id: 'sg',
                x: 620,
                y: 320,
                width: 320,
                height: 200,
                selected: false,
                label: 'Group',
                data: { label: 'Group' },
              },
              {
                id: 'sg1',
                x: 30,
                y: 30,
                width: 160,
                height: 56,
                selected: false,
                label: 'Child',
                parentId: 'sg',
                extent: 'parent',
                data: { label: 'Child' },
              },
            ]);

            // `measure` resolves the parent chain, so the child reports its flow box.
            const box = flow.measure(['sg1'])[0];
            subflowReadout.set(
              box
                ? `child box ${Math.round(box.x)},${Math.round(box.y)} ${Math.round(box.width)}x${Math.round(box.height)}`
                : 'child box none',
            );
          },
        })}
      </View>
      {readout('subflow-readout', () => subflowReadout())}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas flow={flow} sink={sink} />
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <SubflowsFixture />
  </Window>
));
