import { View } from 'nsh';
import { flow, formatViewport, panViewport, resetViewport, viewport } from '../state';
import { readout, textAction } from '../ui';
import { Page, Section } from '../ui/layout';

export function ViewportPage() {
  return (
    <Page
      title="Viewport"
      description="Zoom out, zoom in, fit, pan, and reset the canvas view through the app's own controls."
    >
      <Section
        title="Controls"
        description="Each button writes the viewport through the controller; the readout follows every commit."
      >
        <View class="flex-row flex-wrap items-center gap-2">
          {textAction({ testID: 'zoom-out', label: 'Zoom out', onPress: () => flow.zoomOut() })}
          {textAction({ testID: 'zoom-in', label: 'Zoom in', onPress: () => flow.zoomIn() })}
          {textAction({ testID: 'fit-view', label: 'Fit', onPress: () => flow.fitView() })}
          {textAction({ testID: 'pan', label: 'Pan +40/+20', onPress: panViewport })}
          {textAction({
            testID: 'reset-view',
            label: 'Reset',
            primary: true,
            onPress: resetViewport,
          })}
        </View>
        {readout('viewport-readout', () => formatViewport(viewport()))}
      </Section>
    </Page>
  );
}
