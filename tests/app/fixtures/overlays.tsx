// The overlays canvas: grid, minimap, panel, toolbars, edge texts, and both
// flow-space portals over one canvas.

import { Text, View, mount, signal } from 'nsh';
import { Window } from 'nsh/desktop';
import {
  Controller,
  NshFlowAttribution,
  NshFlowBackground,
  NshFlowEdgeLabelRenderer,
  NshFlowEdgeText,
  NshFlowEdgeToolbar,
  NshFlowMiniMap,
  NshFlowNodeToolbar,
  NshFlowPanel,
  NshFlowViewportPortal,
  type BackgroundVariant,
} from 'nsh-flow';
import {
  FlowCanvas,
  createEdges,
  createNodes,
  createSink,
  formatViewport,
  actionButton,
  readout,
  textAction,
} from './shared';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);
const grid = signal<BackgroundVariant>('dots');
const minimapEdges = signal(false);
const minimapInverse = signal(false);
const minimapPress = signal('minimap press none');

function toggleGrid(): void {
  grid.update((current) => (current === 'dots' ? 'lines' : current === 'lines' ? 'cross' : 'dots'));
}

function OverlaysFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      <View class="flex-row flex-wrap items-center gap-3">
        {actionButton({
          testID: 'grid',
          onPress: toggleGrid,
          children: <Text class="text-secondary-foreground text-sm">Grid: {grid()}</Text>,
        })}
        {readout('viewport-readout', () => formatViewport(sink.viewport()))}
      </View>
      <View class="flex-row flex-wrap items-center gap-3">
        {textAction({
          testID: 'overlay-minimap-edges',
          label: 'Minimap edges',
          onPress: () => minimapEdges.update((current) => !current),
        })}
        {textAction({
          testID: 'overlay-minimap-inverse',
          label: 'Inverse pan',
          onPress: () => minimapInverse.update((current) => !current),
        })}
        {readout(
          'overlay-minimap-options',
          () =>
            `minimap edges ${minimapEdges() ? 'on' : 'off'} · inverse ${minimapInverse() ? 'on' : 'off'} · offset 6`,
        )}
        {readout('overlay-minimap-press', () => minimapPress())}
      </View>
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas flow={flow} sink={sink}>
          <NshFlowBackground variant={grid()} />
          <NshFlowMiniMap
            showEdges={minimapEdges()}
            inversePan={minimapInverse()}
            offsetScale={6}
            onNodePress={(node) => minimapPress.set(`minimap press ${node.id}`)}
          />
          <NshFlowAttribution position="bottomLeft" />
          <NshFlowPanel>
            <Text class="text-popover-foreground text-sm">Canvas overlay</Text>
          </NshFlowPanel>
          <NshFlowNodeToolbar>
            <Text class="text-popover-foreground text-xs">Node actions</Text>
          </NshFlowNodeToolbar>
          <NshFlowEdgeToolbar>
            <Text class="text-popover-foreground text-xs">Edge actions</Text>
          </NshFlowEdgeToolbar>
          <NshFlowEdgeText x={375} y={280} label="Edge text" />
          <NshFlowEdgeLabelRenderer>
            <View style={{ position: 'absolute', left: 430, top: 250 }}>
              <Text class="text-muted-foreground text-xs">Edge label</Text>
            </View>
          </NshFlowEdgeLabelRenderer>
          <NshFlowViewportPortal>
            <View style={{ position: 'absolute', left: 600, top: 260 }}>
              <Text class="text-muted-foreground text-xs">Portal badge</Text>
            </View>
          </NshFlowViewportPortal>
        </FlowCanvas>
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <OverlaysFixture />
  </Window>
));
