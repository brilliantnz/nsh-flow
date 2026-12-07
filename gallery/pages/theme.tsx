import { Text, View, token } from 'nsh';
import { themeName, toggleTheme } from '../state';
import { actionButton, readout } from '../ui';
import { Page, Section } from '../ui/layout';

export function ThemePage() {
  return (
    <Page
      title="Theme"
      description="Switch to the sample theme and watch every surface follow its radius, primary, border, and card tokens."
    >
      <Section
        title="Theme"
        description="The swatch uses the card token; the node box is painted by the library from the same token."
      >
        <View class="flex-row flex-wrap items-center gap-3">
          {actionButton({
            testID: 'theme',
            onPress: toggleTheme,
            children: <Text class="text-secondary-foreground text-sm">Theme: {themeName()}</Text>,
          })}
          <View
            testID="theme-swatch"
            class="h-6 w-6 rounded-(--radius) border border-border bg-card"
          />
        </View>
        {readout(
          'theme-readout',
          () => `theme: ${themeName()} · radius ${token('radius')} · primary ${token('primary')}`,
        )}
      </Section>
    </Page>
  );
}
