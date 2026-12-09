// The paint-order canvas: the z-index mode cycle with the built-in kinds.

import { View, mount, signal } from 'nsh';
import { Window } from 'nsh/desktop';
import { Controller, type ZIndexMode } from 'nsh-flow';
import { FlowCanvas, createEdges, createNodes, createSink, readout, textAction } from './shared';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);
const zIndexMode = signal<ZIndexMode>('basic');
const kindReadout = signal('kinds: none');

function ZIndexFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      <View class="flex-row flex-wrap items-center gap-2">
        {textAction({
          testID: 'zindex-cycle',
          label: 'Cycle mode',
          onPress: () => {
            const modes: ZIndexMode[] = ['basic', 'auto', 'manual'];
            zIndexMode.update((current) => modes[(modes.indexOf(current) + 1) % modes.length]);
          },
        })}
        {textAction({
          testID: 'kind-add',
          label: 'Add kinds',
          onPress: () => {
            flow.addNodes([
              {
                id: 'kind-in',
                x: 620,
                y: 20,
                width: 120,
                height: 48,
                selected: false,
                label: 'Input node',
                kind: 'input',
                data: { label: 'Input node' },
              },
              {
                id: 'kind-out',
                x: 620,
                y: 170,
                width: 120,
                height: 48,
                selected: false,
                label: 'Output node',
                kind: 'output',
                data: { label: 'Output node' },
              },
              {
                id: 'kind-group',
                x: 560,
                y: 300,
                width: 180,
                height: 56,
                selected: false,
                label: 'Group node',
                kind: 'group',
                data: { label: 'Group node' },
              },
            ]);
            kindReadout.set('kinds: input, output, group');
          },
        })}
      </View>
      {readout('zindex-readout', () => `mode ${zIndexMode()} · ${kindReadout()}`)}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas flow={flow} sink={sink} zIndexMode={zIndexMode()} />
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <ZIndexFixture />
  </Window>
));
