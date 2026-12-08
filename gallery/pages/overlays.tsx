import { Text, View } from 'nsh';
import { formatViewport, grid, toggleGrid, viewport } from '../state';
import { actionButton, readout } from '../ui';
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
    </Page>
  );
}
