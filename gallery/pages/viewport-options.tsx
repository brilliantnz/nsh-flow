import { View } from 'nsh';
import {
  cyclePanOnScrollMode,
  cyclePanOnScrollSpeed,
  cycleViewMaxZoom,
  cycleViewMinZoom,
  formatViewport,
  formatViewportOptions,
  positions,
  toggleAnimateViewport,
  toggleOnlyRenderVisible,
  togglePanOnDrag,
  togglePanOnScroll,
  toggleTranslateExtent,
  toggleViewInteractive,
  toggleZoomOnDoubleClick,
  toggleZoomOnPinch,
  toggleZoomOnScroll,
  viewport,
} from '../state';
import { readout, textAction } from '../ui';
import { Page, Section } from '../ui/layout';

export function ViewportOptionsPage() {
  return (
    <Page
      title="Viewport options"
      description="The scroll, zoom, pointer, extent and visibility switches the view reads live, plus the zoom range it reads once at mount. Values start at their library defaults and only this page changes them."
    >
      <Section
        title="Scroll and pointer"
        description="Each button toggles or cycles one value; the readout under the extent section names all of them. Toggling any of these here is the deliberate demonstration of a non-default value."
      >
        <View class="flex-row flex-wrap items-center gap-2">
          {textAction({
            testID: 'vp-pan-scroll',
            label: 'Pan on scroll',
            onPress: togglePanOnScroll,
          })}
          {textAction({
            testID: 'vp-pan-mode',
            label: 'Scroll mode',
            onPress: cyclePanOnScrollMode,
          })}
          {textAction({
            testID: 'vp-pan-speed',
            label: 'Scroll speed',
            onPress: cyclePanOnScrollSpeed,
          })}
          {textAction({
            testID: 'vp-zoom-scroll',
            label: 'Zoom on scroll',
            onPress: toggleZoomOnScroll,
          })}
          {textAction({
            testID: 'vp-zoom-pinch',
            label: 'Zoom on pinch',
            onPress: toggleZoomOnPinch,
          })}
          {textAction({
            testID: 'vp-zoom-double',
            label: 'Zoom on double press',
            onPress: toggleZoomOnDoubleClick,
          })}
          {textAction({
            testID: 'vp-interactive',
            label: 'Interactive',
            onPress: toggleViewInteractive,
          })}
          {textAction({
            testID: 'vp-pan-drag',
            label: 'Pan on drag',
            onPress: togglePanOnDrag,
          })}
        </View>
        {readout('viewport-readout', () => formatViewport(viewport()))}
        {readout('positions', () => positions())}
      </Section>
      <Section
        title="Extent, visibility and range"
        description="fitView is a mount-only prop: the Viewport page's Fit button calls the controller's fitView instead. minZoom and maxZoom are also read once at mount, so the readout shows the signal while the mounted canvas keeps the range it started with; this is stated instead of pretending the live view changes."
      >
        <View class="flex-row flex-wrap items-center gap-2">
          {textAction({
            testID: 'vp-translate-extent',
            label: 'Translate extent',
            onPress: toggleTranslateExtent,
          })}
          {textAction({
            testID: 'vp-visible-only',
            label: 'Only render visible',
            onPress: toggleOnlyRenderVisible,
          })}
          {textAction({
            testID: 'vp-animate',
            label: 'Animate viewport',
            onPress: toggleAnimateViewport,
          })}
          {textAction({
            testID: 'vp-min-zoom',
            label: 'Min zoom',
            onPress: cycleViewMinZoom,
          })}
          {textAction({
            testID: 'vp-max-zoom',
            label: 'Max zoom',
            onPress: cycleViewMaxZoom,
          })}
        </View>
        {readout('vp-options-readout', () => formatViewportOptions())}
      </Section>
    </Page>
  );
}
