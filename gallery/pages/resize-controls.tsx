import { Text, View } from 'nsh';
import {
  controlCommit,
  controlEnd,
  controlReject,
  controlStart,
  controlVisible,
  formatControlGuard,
  sizes,
  toggleControlReject,
  toggleControlVisible,
} from '../state';
import { actionButton, readout } from '../ui';
import { Page, Section } from '../ui/layout';

export function ResizeControlsPage() {
  return (
    <Page
      title="Resize controls"
      description="Single-control registrations: corner handles on node b and side lines on node d, with direction limits, a guard and the resize lifecycle readouts."
    >
      <Section
        title="Controls"
        description="The guard vetoes the bottom-right handle while it says reject; the bottom line hides through isVisible. Both are buttons here, so the canvas follows the readout."
      >
        <View class="flex-row flex-wrap items-center gap-2">
          {actionButton({
            testID: 'control-guard',
            onPress: toggleControlReject,
            children: <Text class="text-secondary-foreground text-sm">{formatControlGuard()}</Text>,
          })}
          {actionButton({
            testID: 'control-visible',
            onPress: toggleControlVisible,
            children: (
              <Text class="text-secondary-foreground text-sm">
                Line: {controlVisible() ? 'shown' : 'hidden'}
              </Text>
            ),
          })}
        </View>
        {readout('sizes', () => sizes())}
        {readout(
          'control-readout',
          () => `${controlStart()} · ${controlCommit()} · ${controlEnd()}`,
        )}
      </Section>
    </Page>
  );
}
