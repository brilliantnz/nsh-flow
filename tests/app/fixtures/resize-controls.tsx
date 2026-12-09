// The resize-controls canvas: single-control registrations with the guard,
// visibility and lifecycle readouts.

import { Text, View, mount, signal, token } from 'nsh';
import { Window } from 'nsh/desktop';
import { Controller, NshFlowNodeResizeControl } from 'nsh-flow';
import {
  FlowCanvas,
  createEdges,
  createNodes,
  createSink,
  readout,
  actionButton,
  type CanvasSink,
} from './shared';
import type { NodeResizeEvent } from 'nsh-flow';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink: CanvasSink = createSink(flow);
const controlVisible = signal(true);
const controlReject = signal(false);
const controlStart = signal('start none');
const controlCommit = signal('commit none');
const controlEnd = signal('end none');

function resizeEventText(prefix: string, event: NodeResizeEvent): string {
  return `${prefix} ${event.node.id} ${Math.round(event.params.width)}x${Math.round(event.params.height)}`;
}

function ResizeControlsFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      <View class="flex-row flex-wrap items-center gap-2">
        {actionButton({
          testID: 'control-guard',
          onPress: () => controlReject.update((current) => !current),
          children: (
            <Text class="text-secondary-foreground text-sm">
              {controlReject() ? 'guard: reject' : 'guard: allow'}
            </Text>
          ),
        })}
        {actionButton({
          testID: 'control-visible',
          onPress: () => controlVisible.update((current) => !current),
          children: (
            <Text class="text-secondary-foreground text-sm">
              Line: {controlVisible() ? 'shown' : 'hidden'}
            </Text>
          ),
        })}
      </View>
      {readout('sizes', () => sink.sizes())}
      {readout('control-readout', () => `${controlStart()} · ${controlCommit()} · ${controlEnd()}`)}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas flow={flow} sink={sink}>
          <NshFlowNodeResizeControl
            nodeId="b"
            position="topLeft"
            variant="handle"
            minWidth={80}
            minHeight={40}
            autoScale={false}
            color={token('primary')}
            onResizeStart={(event) => controlStart.set(resizeEventText('start', event))}
            onResize={(event) => controlCommit.set(resizeEventText('commit', event))}
            onResizeEnd={(event) => controlEnd.set(resizeEventText('end', event))}
          />
          <NshFlowNodeResizeControl
            nodeId="b"
            position="topRight"
            variant="handle"
            resizeDirection="horizontal"
          />
          <NshFlowNodeResizeControl
            nodeId="b"
            position="bottomLeft"
            variant="handle"
            maxWidth={200}
            maxHeight={100}
          />
          <NshFlowNodeResizeControl
            nodeId="b"
            position="bottomRight"
            variant="handle"
            minWidth={120}
            maxWidth={200}
            minHeight={40}
            maxHeight={100}
            resizeDirection="horizontal"
            shouldResize={() => !controlReject()}
            onResizeStart={(event) => controlStart.set(resizeEventText('start', event))}
            onResize={(event) => controlCommit.set(resizeEventText('commit', event))}
            onResizeEnd={(event) => controlEnd.set(resizeEventText('end', event))}
          />
          <NshFlowNodeResizeControl
            nodeId="d"
            position="top"
            variant="line"
            resizeDirection="vertical"
          />
          <NshFlowNodeResizeControl
            nodeId="d"
            position="right"
            variant="line"
            maxWidth={220}
            resizeDirection="horizontal"
            color={token('primary')}
            onResizeStart={(event) => controlStart.set(resizeEventText('start', event))}
            onResize={(event) => controlCommit.set(resizeEventText('commit', event))}
            onResizeEnd={(event) => controlEnd.set(resizeEventText('end', event))}
          />
          <NshFlowNodeResizeControl
            nodeId="d"
            position="bottom"
            variant="line"
            isVisible={controlVisible()}
          />
          <NshFlowNodeResizeControl nodeId="d" position="left" variant="line" maxHeight={140} />
        </FlowCanvas>
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <ResizeControlsFixture />
  </Window>
));
