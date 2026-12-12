// The panels canvas: every panel position, both toolbars, the horizontal
// controls, the minimap variants, the styled edge texts and both flow-space
// portals.

import { Text, View, signal } from 'nsh';
import {
  Controller,
  NshFlowAttribution,
  NshFlowBackground,
  NshFlowControlButton,
  NshFlowControls,
  NshFlowEdgeLabelRenderer,
  NshFlowEdgeText,
  NshFlowEdgeToolbar,
  NshFlowMiniMap,
  NshFlowNodeToolbar,
  NshFlowPanel,
  NshFlowViewportPortal,
  type Align,
  type ControlOrientation,
  type ToolbarPosition,
} from 'nsh-flow';
import {
  FlowCanvas,
  createEdges,
  createNodes,
  createSink,
  formatToolbar,
  formatViewport,
  mountFixtureEntry,
  readout,
  textAction,
} from './shared';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);
const nodeToolbarPosition = signal<ToolbarPosition>('top');
const nodeToolbarAlign = signal<Align>('center');
const edgeToolbarPosition = signal<ToolbarPosition>('top');
const edgeToolbarAlign = signal<Align>('center');
const controlEvents = signal('controls: none');
const customPresses = signal(0);
const controlsOrientation = signal<ControlOrientation>('horizontal');
const controlsShowZoom = signal(true);

function nextIn<T>(values: readonly T[], current: T): T {
  const index = values.indexOf(current);

  return values[(index + 1) % values.length];
}

export function PanelsFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      {readout('controls-events', () => controlEvents())}
      {readout('custom-presses', () => `custom: ${customPresses()}`)}
      {readout('controls-orientation', () => `orientation: ${controlsOrientation()}`)}
      {readout('controls-show-zoom', () => `show zoom: ${String(controlsShowZoom())}`)}
      <View class="flex-row flex-wrap items-center gap-2">
        {textAction({
          testID: 'panel-node-position',
          label: 'Node position',
          onPress: () =>
            nodeToolbarPosition.update((current) =>
              nextIn(['top', 'right', 'bottom', 'left'] as const, current),
            ),
        })}
        {textAction({
          testID: 'panel-node-align',
          label: 'Node align',
          onPress: () =>
            nodeToolbarAlign.update((current) =>
              nextIn(['start', 'center', 'end'] as const, current),
            ),
        })}
        {textAction({
          testID: 'panel-edge-position',
          label: 'Edge position',
          onPress: () =>
            edgeToolbarPosition.update((current) =>
              nextIn(['top', 'right', 'bottom', 'left'] as const, current),
            ),
        })}
        {textAction({
          testID: 'panel-controls-orientation',
          label: 'Controls orientation',
          onPress: () =>
            controlsOrientation.update((current) =>
              current === 'horizontal' ? 'vertical' : 'horizontal',
            ),
        })}
        {textAction({
          testID: 'panel-show-zoom',
          label: 'Toggle zoom buttons',
          onPress: () => controlsShowZoom.update((current) => !current),
        })}
        {textAction({
          testID: 'panel-edge-align',
          label: 'Edge align',
          onPress: () =>
            edgeToolbarAlign.update((current) =>
              nextIn(['start', 'center', 'end'] as const, current),
            ),
        })}
      </View>
      {readout(
        'panel-toolbar-readout',
        () =>
          `${formatToolbar('node toolbar', nodeToolbarPosition(), nodeToolbarAlign())} · ${formatToolbar('edge toolbar', edgeToolbarPosition(), edgeToolbarAlign())}`,
      )}
      {readout('viewport-readout', () => formatViewport(sink.viewport()))}
      {readout('toolbar-group', () => 'node toolbar group: a,b')}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas flow={flow} sink={sink}>
          <NshFlowBackground offset={{ x: 12, y: 8 }} color="#cbd5e1" bgColor="#f8fafc" />
          <NshFlowPanel position="topLeft">
            <Text class="text-popover-foreground text-xs">Panel topLeft</Text>
          </NshFlowPanel>
          <NshFlowPanel position="topCenter">
            <Text class="text-popover-foreground text-xs">Panel topCenter</Text>
          </NshFlowPanel>
          <NshFlowPanel position="topRight">
            <Text class="text-popover-foreground text-xs">Panel topRight</Text>
          </NshFlowPanel>
          <NshFlowPanel position="centerLeft">
            <Text class="text-popover-foreground text-xs">Panel centerLeft</Text>
          </NshFlowPanel>
          <NshFlowPanel position="centerRight">
            <Text class="text-popover-foreground text-xs">Panel centerRight</Text>
          </NshFlowPanel>
          <NshFlowPanel position="bottomLeft">
            <Text class="text-popover-foreground text-xs">Panel bottomLeft</Text>
          </NshFlowPanel>
          <NshFlowPanel position="bottomCenter">
            <Text class="text-popover-foreground text-xs">Panel bottomCenter</Text>
          </NshFlowPanel>
          <NshFlowPanel position="bottomRight">
            <Text class="text-popover-foreground text-xs">Panel bottomRight</Text>
          </NshFlowPanel>
          <NshFlowMiniMap
            position="bottomCenter"
            width={160}
            height={100}
            padding={16}
            pannable
            zoomable
            ariaLabel="Gallery minimap"
            nodeColor="#0ea5e9"
            nodeStrokeColor="#1e3a8a"
            nodeStrokeWidth={1}
            bgColor="#f8fafc"
            maskColor="#e2e8f0"
            maskStrokeColor="#0284c7"
            maskStrokeWidth={2}
            zoomStep={1.4}
          />
          <NshFlowAttribution label="Custom attribution" />
          <NshFlowNodeToolbar node="a" position={nodeToolbarPosition()} align={nodeToolbarAlign()}>
            <Text class="text-popover-foreground text-xs">
              {formatToolbar('node', nodeToolbarPosition(), nodeToolbarAlign())}
            </Text>
          </NshFlowNodeToolbar>
          <NshFlowNodeToolbar nodes={['a', 'b']} position="bottom">
            <Text class="text-popover-foreground text-xs">Group toolbar a,b</Text>
          </NshFlowNodeToolbar>
          <NshFlowEdgeToolbar
            edge="a-b"
            position={edgeToolbarPosition()}
            align={edgeToolbarAlign()}
          >
            <Text class="text-popover-foreground text-xs">
              {formatToolbar('edge', edgeToolbarPosition(), edgeToolbarAlign())}
            </Text>
          </NshFlowEdgeToolbar>
          <NshFlowControls
            position="topRight"
            orientation={controlsOrientation()}
            showZoom={controlsShowZoom()}
            showFitView
            showInteractive
            onZoomIn={() => controlEvents.set(`controls: zoom ${flow.getZoom().toFixed(2)}`)}
            onZoomOut={() => controlEvents.set(`controls: zoom ${flow.getZoom().toFixed(2)}`)}
            onFitView={() => controlEvents.set('controls: fit')}
            onInteractiveChange={(interactive) =>
              controlEvents.set(`controls: interactive ${String(interactive)}`)
            }
          >
            <NshFlowControlButton
              label="Custom"
              onPress={() => customPresses.update((count) => count + 1)}
            >
              <Text class="text-foreground text-xs">+</Text>
            </NshFlowControlButton>
          </NshFlowControls>
          <NshFlowEdgeText x={340} y={280} label="Bare edge text" showBg={false} />
          <NshFlowEdgeText x={340} y={310} label="Boxed edge text" bgPadding={6} bgRadius={4} />
          <NshFlowEdgeLabelRenderer label="Edge annotations">
            <View style={{ position: 'absolute', left: 430, top: 250 }}>
              <Text class="text-muted-foreground text-xs">Edge label</Text>
            </View>
          </NshFlowEdgeLabelRenderer>
          <NshFlowViewportPortal label="Viewport annotations">
            <View style={{ position: 'absolute', left: 600, top: 260 }}>
              <Text class="text-muted-foreground text-xs">Portal badge</Text>
            </View>
          </NshFlowViewportPortal>
        </FlowCanvas>
      </View>
    </View>
  );
}

mountFixtureEntry(() => <PanelsFixture />);
