// The theme canvas: the sample-theme switch with the swatch and readout.

import { Text, View, mount, setTheme, signal, token, type Theme } from 'nsh';
import { Window } from 'nsh/desktop';
import { Controller } from 'nsh-flow';
import { FlowCanvas, createEdges, createNodes, createSink, actionButton, readout } from './shared';

const SAMPLE_THEME: Theme = {
  cssVars: {
    theme: { radius: '0.25rem', 'nshf-edge-width': '3px', 'nshf-chrome-padding': '14px' },
    light: {
      background: '#f8fafc',
      foreground: '#0f172a',
      card: '#eff6ff',
      'card-foreground': '#0f172a',
      popover: '#ffffff',
      'popover-foreground': '#0f172a',
      primary: '#2563eb',
      'primary-foreground': '#ffffff',
      secondary: '#dbeafe',
      'secondary-foreground': '#0f172a',
      muted: '#dbeafe',
      'muted-foreground': '#1d4ed8',
      accent: '#dbeafe',
      'accent-foreground': '#0f172a',
      destructive: '#dc2626',
      border: '#93c5fd',
      input: '#bfdbfe',
      ring: '#2563eb',
      'nshf-node-background': '#fde68a',
      'nshf-node-border': '#b45309',
    },
    dark: {
      background: '#0b1120',
      foreground: '#e2e8f0',
      card: '#172554',
      'card-foreground': '#e2e8f0',
      popover: '#0f172a',
      'popover-foreground': '#e2e8f0',
      primary: '#60a5fa',
      'primary-foreground': '#0f172a',
      'nshf-node-background': '#78350f',
      secondary: '#1e3a8a',
      'secondary-foreground': '#e2e8f0',
      muted: '#1e3a8a',
      'muted-foreground': '#bfdbfe',
      accent: '#1e3a8a',
      'accent-foreground': '#e2e8f0',
      destructive: '#f87171',
      border: '#1e40af',
      input: '#1e3a8a',
      ring: '#60a5fa',
    },
  },
};

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);
const themeName = signal<'default' | 'sample'>('default');

function ThemeFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      <View class="flex-row flex-wrap items-center gap-3">
        {actionButton({
          testID: 'theme',
          onPress: () => {
            if (themeName() === 'default') {
              setTheme(SAMPLE_THEME);
              themeName.set('sample');
            } else {
              setTheme(null);
              themeName.set('default');
            }
          },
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
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas flow={flow} sink={sink} />
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <ThemeFixture />
  </Window>
));
