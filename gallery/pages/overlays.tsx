import { Text, View } from 'nsh';
import {
  formatViewport,
  grid,
  minimapEdges,
  minimapInverse,
  minimapPress,
  toggleGrid,
  toggleMinimapEdges,
  toggleMinimapInverse,
  viewport,
} from '../state';
import { actionButton, readout, textAction } from '../ui';
import { Page, Section } from '../ui/layout';

export function OverlaysPage() {
  return (
    <Page
      title="Overlays"
      description="The grid, minimap, panel, toolbars, edge labels, and viewport portal drawn over one canvas. Drag a node to watch the minimap follow the live box before the commit."
    >
      <Section
        title="Grid"
        description="Cycle the background pattern; the minimap and the readout share the same viewport."
      >
        <View class="flex-row flex-wrap items-center gap-3">
          {actionButton({
            testID: 'grid',
            onPress: toggleGrid,
            children: <Text class="text-secondary-foreground text-sm">Grid: {grid()}</Text>,
          })}
          {readout('viewport-readout', () => formatViewport(viewport()))}
        </View>
      </Section>
      <Section
        title="Minimap"
        description="Edge lines, inverse pan, the offset margin and the node a press reports. Press or drag the picture and the readouts answer."
      >
        <View class="flex-row flex-wrap items-center gap-3">
          {textAction({
            testID: 'overlay-minimap-edges',
            label: 'Minimap edges',
            onPress: toggleMinimapEdges,
          })}
          {textAction({
            testID: 'overlay-minimap-inverse',
            label: 'Inverse pan',
            onPress: toggleMinimapInverse,
          })}
          {readout(
            'overlay-minimap-options',
            () =>
              `minimap edges ${minimapEdges() ? 'on' : 'off'} · inverse ${minimapInverse() ? 'on' : 'off'} · offset 6`,
          )}
          {readout('overlay-minimap-press', () => minimapPress())}
        </View>
      </Section>
    </Page>
  );
}
