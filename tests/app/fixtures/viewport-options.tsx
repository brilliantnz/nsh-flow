// The viewport-options canvas: the scroll, zoom, pointer, extent and
// visibility switches the view reads live, plus the zoom range it reads once
// at mount.

import { View, mount, signal } from 'nsh';
import { Window } from 'nsh/desktop';
import { Controller, type PanOnScrollMode } from 'nsh-flow';
import {
  FlowCanvas,
  createEdges,
  createNodes,
  createSink,
  formatViewport,
  positionsText,
  readout,
  textAction,
} from './shared';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);
const panOnScroll = signal(false);
const panOnScrollMode = signal<PanOnScrollMode>('free');
const zoomOnScroll = signal(true);
const viewInteractive = signal(true);
const translateExtentEnabled = signal(false);
const animateViewport = signal(true);
const viewMinZoom = signal(0.5);

function stateText(value: boolean): string {
  return value ? 'on' : 'off';
}

function formatViewportOptions(): string {
  return [
    `panOnScroll ${stateText(panOnScroll())}`,
    `mode ${panOnScrollMode()}`,
    `speed 1`,
    `zoomOnScroll ${stateText(zoomOnScroll())}`,
    `zoomOnPinch on`,
    `zoomOnDoubleClick on`,
    `interactive ${stateText(viewInteractive())}`,
    `panOnDrag on`,
    `translateExtent ${translateExtentEnabled() ? '600x300' : 'none'}`,
    `onlyRenderVisible off`,
    `animateViewport ${stateText(animateViewport())}`,
    `minZoom ${viewMinZoom()} · maxZoom 2`,
  ].join(' · ');
}

function ViewportOptionsFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      <View class="flex-row flex-wrap items-center gap-2">
        {textAction({
          testID: 'vp-pan-scroll',
          label: 'Pan on scroll',
          onPress: () => panOnScroll.update((current) => !current),
        })}
        {textAction({
          testID: 'vp-pan-mode',
          label: 'Scroll mode',
          onPress: () =>
            panOnScrollMode.update((current) =>
              current === 'free' ? 'vertical' : current === 'vertical' ? 'horizontal' : 'free',
            ),
        })}
        {textAction({
          testID: 'vp-zoom-scroll',
          label: 'Zoom on scroll',
          onPress: () => zoomOnScroll.update((current) => !current),
        })}
        {textAction({
          testID: 'vp-interactive',
          label: 'Interactive',
          onPress: () => viewInteractive.update((current) => !current),
        })}
        {textAction({
          testID: 'vp-translate-extent',
          label: 'Translate extent',
          onPress: () => translateExtentEnabled.update((current) => !current),
        })}
        {textAction({
          testID: 'vp-animate',
          label: 'Animate viewport',
          onPress: () => animateViewport.update((current) => !current),
        })}
        {textAction({
          testID: 'vp-min-zoom',
          label: 'Min zoom',
          onPress: () => viewMinZoom.update((current) => (current === 0.5 ? 0.75 : 0.5)),
        })}
      </View>
      {readout('viewport-readout', () => formatViewport(sink.viewport()))}
      {readout('positions', () => positionsText(flow.getNodes()))}
      {readout('vp-options-readout', () => formatViewportOptions())}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas
          flow={flow}
          sink={sink}
          minZoom={viewMinZoom()}
          maxZoom={2}
          panOnScroll={panOnScroll()}
          panOnScrollMode={panOnScrollMode()}
          panOnScrollSpeed={1}
          zoomOnScroll={zoomOnScroll()}
          zoomOnPinch={true}
          zoomOnDoubleClick={true}
          interactive={viewInteractive()}
          panOnDrag={true}
          translateExtent={
            translateExtentEnabled()
              ? [
                  [0, 0],
                  [600, 300],
                ]
              : undefined
          }
          onlyRenderVisibleElements={false}
          animateViewport={animateViewport()}
          fitViewOptions={{
            padding: 0.02,
            includeHiddenNodes: false,
            minZoom: 0.5,
            maxZoom: 2,
          }}
        />
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <ViewportOptionsFixture />
  </Window>
));
