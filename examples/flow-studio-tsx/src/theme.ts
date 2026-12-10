// The app's visual language: compact neutral surfaces, one accent, and the
// nsh-flow surface overrides. Every color lives here; screens use tokens.
import { setTheme, type Theme } from 'nsh';

export type ThemeName = 'studio' | 'blueprint' | 'ember' | 'neutral';

export const THEME_OPTIONS: { value: ThemeName; label: string }[] = [
  { value: 'studio', label: 'Studio' },
  { value: 'blueprint', label: 'Blueprint' },
  { value: 'ember', label: 'Ember' },
  { value: 'neutral', label: 'Neutral' },
];

interface ThemeParts {
  theme?: Record<string, string>;
  light?: Record<string, string>;
  dark?: Record<string, string>;
}

const BASE_THEME: Record<string, string> = {
  radius: '0.375rem',
  'nshf-edge-width': '1.5px',
  'nshf-grid-gap': '20px',
  'nshf-grid-size': '3px',
  'nshf-chrome-padding': '6px',
  'nshf-chrome-radius': '0.375rem',
  'nshf-chrome-text-size': '11px',
};

const BASE_LIGHT: Record<string, string> = {
  background: '#f6f6f7',
  foreground: '#18181b',
  card: '#ffffff',
  'card-foreground': '#18181b',
  popover: '#ffffff',
  'popover-foreground': '#18181b',
  primary: '#4f46e5',
  'primary-foreground': '#ffffff',
  secondary: '#efeff1',
  'secondary-foreground': '#27272a',
  muted: '#efeff1',
  'muted-foreground': '#71717a',
  accent: '#e7e7ea',
  'accent-foreground': '#18181b',
  destructive: '#dc2626',
  success: '#16a34a',
  warning: '#d97706',
  border: '#e4e4e7',
  input: '#d4d4d8',
  ring: '#6366f1',
  'nshf-node-background': '#ffffff',
  'nshf-node-border': '#d4d4d8',
  'nshf-edge-stroke': '#a1a1aa',
  'nshf-marker': '#a1a1aa',
  'nshf-handle-fill': '#4f46e5',
  'nshf-handle-border': '#ffffff',
  'nshf-selection-fill': '#4f46e5',
  'nshf-selection-stroke': '#6366f1',
  'nshf-background-pattern': '#d4d4d8',
  'nshf-minimap-node': '#a1a1aa',
};

const BASE_DARK: Record<string, string> = {
  background: '#121216',
  foreground: '#ececf1',
  card: '#17171c',
  'card-foreground': '#ececf1',
  popover: '#1c1c22',
  'popover-foreground': '#ececf1',
  primary: '#818cf8',
  'primary-foreground': '#121216',
  secondary: '#232329',
  'secondary-foreground': '#ececf1',
  muted: '#232329',
  'muted-foreground': '#9b9ba6',
  accent: '#2a2a32',
  'accent-foreground': '#f4f4f5',
  destructive: '#f87171',
  success: '#4ade80',
  warning: '#fbbf24',
  border: '#2c2c34',
  input: '#3a3a44',
  ring: '#818cf8',
  'nshf-node-background': '#1b1b22',
  'nshf-node-border': '#34343e',
  'nshf-edge-stroke': '#8b8b96',
  'nshf-marker': '#8b8b96',
  'nshf-handle-fill': '#818cf8',
  'nshf-handle-border': '#17171c',
  'nshf-selection-fill': '#818cf8',
  'nshf-selection-stroke': '#818cf8',
  'nshf-background-pattern': '#2c2c34',
  'nshf-minimap-node': '#8b8b96',
};

function makeTheme(parts: ThemeParts): Theme {
  return {
    cssVars: {
      theme: { ...BASE_THEME, ...parts.theme },
      light: { ...BASE_LIGHT, ...parts.light },
      dark: { ...BASE_DARK, ...parts.dark },
    },
  };
}

const PRESETS: Record<Exclude<ThemeName, 'neutral'>, Theme> = {
  studio: makeTheme({}),
  blueprint: makeTheme({
    light: {
      background: '#f7fafc',
      card: '#ffffff',
      primary: '#0284c7',
      ring: '#0ea5e9',
      secondary: '#e0f2fe',
      muted: '#e0f2fe',
      'muted-foreground': '#0369a1',
      accent: '#bae6fd',
      border: '#bae6fd',
      input: '#7dd3fc',
      'nshf-node-border': '#7dd3fc',
      'nshf-handle-fill': '#0284c7',
      'nshf-selection-fill': '#0284c7',
      'nshf-selection-stroke': '#0ea5e9',
      'nshf-background-pattern': '#bae6fd',
    },
    dark: {
      background: '#0b1220',
      card: '#0f1b2d',
      popover: '#132238',
      primary: '#38bdf8',
      'primary-foreground': '#0b1220',
      ring: '#7dd3fc',
      secondary: '#132238',
      muted: '#132238',
      'muted-foreground': '#7dd3fc',
      accent: '#1e3a5f',
      border: '#164e63',
      input: '#1e4b63',
      'nshf-node-background': '#0f1b2d',
      'nshf-node-border': '#0e7490',
      'nshf-handle-fill': '#38bdf8',
      'nshf-handle-border': '#0f1b2d',
      'nshf-selection-fill': '#38bdf8',
      'nshf-selection-stroke': '#7dd3fc',
      'nshf-background-pattern': '#164e63',
      'nshf-minimap-node': '#38bdf8',
    },
  }),
  ember: makeTheme({
    light: {
      background: '#faf8f6',
      card: '#ffffff',
      primary: '#ea580c',
      ring: '#f97316',
      secondary: '#f5ede6',
      muted: '#f5ede6',
      'muted-foreground': '#9a5b32',
      accent: '#fbe4d5',
      border: '#e7e0da',
      input: '#fdba74',
      'nshf-node-border': '#fdba74',
      'nshf-handle-fill': '#ea580c',
      'nshf-selection-fill': '#ea580c',
      'nshf-selection-stroke': '#f97316',
      'nshf-background-pattern': '#e7e0da',
    },
    dark: {
      background: '#161210',
      card: '#1d1714',
      popover: '#241c18',
      primary: '#fb923c',
      'primary-foreground': '#161210',
      ring: '#fdba74',
      secondary: '#241c18',
      muted: '#241c18',
      'muted-foreground': '#fdba74',
      accent: '#33261e',
      border: '#3a2f28',
      input: '#4a3a30',
      'nshf-node-background': '#1d1714',
      'nshf-node-border': '#7c2d12',
      'nshf-handle-fill': '#fb923c',
      'nshf-handle-border': '#1d1714',
      'nshf-selection-fill': '#fb923c',
      'nshf-selection-stroke': '#fdba74',
      'nshf-background-pattern': '#3a2f28',
      'nshf-minimap-node': '#fb923c',
    },
  }),
};

export interface ThemeTuning {
  radius: string;
  edgeWidth: string;
  gridGap: string;
}

/** The compact-tuning overrides, mirrored into every appearance bucket. */
function tuningVars(tuning: ThemeTuning): Record<string, string> {
  return {
    radius: tuning.radius,
    'nshf-edge-width': tuning.edgeWidth,
    'nshf-grid-gap': tuning.gridGap,
    'nshf-chrome-radius': tuning.radius,
  };
}

/** Applies a preset, with the Theme Lab's compact tuning on top. */
export function applyTheme(name: ThemeName, tuning: ThemeTuning): void {
  const tune = tuningVars(tuning);

  if (name === 'neutral') {
    // NSH's built-in neutral palette, plus the success/warning roles the
    // app's badges and swatches name (the built-in theme has neither).
    setTheme({
      cssVars: {
        theme: { ...tune },
        light: { ...tune, success: '#16a34a', warning: '#d97706' },
        dark: { ...tune, success: '#4ade80', warning: '#fbbf24' },
      },
    });
    return;
  }

  const preset = PRESETS[name];
  const vars = preset.cssVars;

  if (!vars) {
    setTheme(preset);
    return;
  }

  setTheme({
    cssVars: {
      theme: { ...vars.theme, ...tune },
      light: { ...vars.light, ...tune },
      dark: { ...vars.dark, ...tune },
    },
  });
}
