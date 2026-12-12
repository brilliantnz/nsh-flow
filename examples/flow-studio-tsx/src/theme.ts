// The app's visual language: compact neutral surfaces, one accent, and the
// nsh-flow surface overrides. Every color lives here; screens use tokens.
//
// Token coverage (the library defines 51 `nshf-*` tokens in
// `src/components/tokens.rs`): the studio base sets all 34 color tokens in
// both appearances, and the blueprint and ember presets override all 34 in
// both appearances, so no preset silently inherits another palette's ink.
// The 14 number tokens in BASE_THEME are shared by every preset — geometry
// is identical across themes (themes are lighting conditions); only the
// inks change. Intentionally unset, everywhere: `nshf-handle-size` and
// `nshf-handle-ring-size` (the library-owned 8-point dot and ring) and
// `nshf-handle-hit-slop` (the library's generous 10 points). The cross
// pattern keeps the library's own 4-point arm; `nshf-grid-size` governs
// dots and lines. `neutral` below sets no color token at all; it only
// shares the chrome geometry tokens so node padding and text size do
// not jump when switching presets.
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

// Shared geometry for studio, blueprint and ember. Radius, edge width and
// grid gap are re-set at runtime by the compact tuning in `applyTheme`;
// the rest are this app's compact choices over the library defaults
// (chrome padding 6 over 10, chrome text 11 over 12, halo 2 over 4,
// attribution text 10 over 12). Connection width matches the base edge
// width. Values equal to a library default are set anyway, so the layer
// reads as a deliberate whole rather than a list of exceptions.
const BASE_THEME: Record<string, string> = {
  radius: '0.375rem',
  'nshf-edge-width': '1.5px',
  'nshf-grid-gap': '20px',
  'nshf-grid-size': '3px',
  'nshf-chrome-padding': '6px',
  'nshf-chrome-radius': '0.375rem',
  'nshf-chrome-text-size': '11px',
  'nshf-halo-width': '2px',
  'nshf-connection-width': '1.5px',
  'nshf-selection-fill-opacity': '0.12',
  'nshf-resize-handle-size': '8px',
  'nshf-resize-handle-radius': '2px',
  'nshf-minimap-node-stroke-width': '1px',
  'nshf-minimap-mask-stroke-width': '1.5px',
  'nshf-attribution-text-size': '10px',
};

// Studio is the default preset: quiet zinc surfaces, one indigo accent.
// Flow inks follow a fixed ladder per appearance — pattern quietest, then
// the idle edge and marker (one ink, so arrowheads match their lines),
// then hover, selection and the in-progress connection at the accent.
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
  'nshf-node-foreground': '#18181b',
  'nshf-node-border': '#d4d4d8',
  'nshf-node-border-hover': '#a1a1aa',
  'nshf-node-border-selected': '#4f46e5',
  'nshf-node-group-background': '#efeff1',
  'nshf-node-group-border': '#d4d4d8',
  'nshf-node-halo': '#6366f1',
  'nshf-edge-stroke': '#a1a1aa',
  'nshf-edge-stroke-selected': '#4f46e5',
  'nshf-edge-label-color': '#27272a',
  'nshf-edge-label-background': '#ffffff',
  'nshf-connection-stroke': '#4f46e5',
  'nshf-handle-fill': '#4f46e5',
  'nshf-handle-border': '#ffffff',
  'nshf-selection-fill': '#4f46e5',
  'nshf-selection-stroke': '#6366f1',
  'nshf-background-pattern': '#d4d4d8',
  'nshf-background-dots': '#d4d4d8',
  'nshf-background-lines': '#d4d4d8',
  'nshf-background-cross': '#d4d4d8',
  'nshf-controls-button-background': '#ffffff',
  'nshf-controls-button-background-hover': '#efeff1',
  'nshf-controls-button-color': '#18181b',
  'nshf-controls-button-border': '#d4d4d8',
  'nshf-resize-background': '#4f46e5',
  'nshf-resize-handle-background': '#ffffff',
  'nshf-minimap-background': '#ffffff',
  'nshf-minimap-node': '#a1a1aa',
  'nshf-minimap-node-stroke': '#71717a',
  'nshf-minimap-mask': '#f6f6f7',
  'nshf-minimap-mask-stroke': '#4f46e5',
  'nshf-attribution-background': '#ffffff',
  'nshf-marker': '#a1a1aa',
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
  'nshf-node-foreground': '#ececf1',
  'nshf-node-border': '#34343e',
  'nshf-node-border-hover': '#8b8b96',
  'nshf-node-border-selected': '#818cf8',
  'nshf-node-group-background': '#17171c',
  'nshf-node-group-border': '#34343e',
  'nshf-node-halo': '#818cf8',
  'nshf-edge-stroke': '#8b8b96',
  'nshf-edge-stroke-selected': '#818cf8',
  'nshf-edge-label-color': '#ececf1',
  'nshf-edge-label-background': '#17171c',
  'nshf-connection-stroke': '#818cf8',
  'nshf-handle-fill': '#818cf8',
  'nshf-handle-border': '#17171c',
  'nshf-selection-fill': '#818cf8',
  'nshf-selection-stroke': '#818cf8',
  'nshf-background-pattern': '#2c2c34',
  'nshf-background-dots': '#2c2c34',
  'nshf-background-lines': '#2c2c34',
  'nshf-background-cross': '#2c2c34',
  'nshf-controls-button-background': '#17171c',
  'nshf-controls-button-background-hover': '#232329',
  'nshf-controls-button-color': '#ececf1',
  'nshf-controls-button-border': '#3a3a44',
  'nshf-resize-background': '#818cf8',
  'nshf-resize-handle-background': '#17171c',
  'nshf-minimap-background': '#1c1c22',
  'nshf-minimap-node': '#8b8b96',
  'nshf-minimap-node-stroke': '#9b9ba6',
  'nshf-minimap-mask': '#121216',
  'nshf-minimap-mask-stroke': '#818cf8',
  'nshf-attribution-background': '#1c1c22',
  'nshf-marker': '#8b8b96',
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

// Blueprint is a drafting sheet: sky inks on near-white (light) or deep
// blue (dark). Every role and flow ink is re-set in the preset's own hues;
// nothing zinc survives from the studio base. Destructive red and the
// shared success/warning roles stay semantic across presets.
const PRESETS: Record<Exclude<ThemeName, 'neutral'>, Theme> = {
  studio: makeTheme({}),
  blueprint: makeTheme({
    light: {
      background: '#f7fafc',
      foreground: '#082f49',
      card: '#ffffff',
      'card-foreground': '#082f49',
      popover: '#ffffff',
      'popover-foreground': '#082f49',
      primary: '#0284c7',
      'primary-foreground': '#ffffff',
      ring: '#0ea5e9',
      secondary: '#e0f2fe',
      'secondary-foreground': '#0c4a6e',
      muted: '#e0f2fe',
      'muted-foreground': '#0369a1',
      accent: '#bae6fd',
      'accent-foreground': '#082f49',
      destructive: '#dc2626',
      border: '#bae6fd',
      input: '#7dd3fc',
      'nshf-node-background': '#ffffff',
      'nshf-node-foreground': '#082f49',
      'nshf-node-border': '#7dd3fc',
      'nshf-node-border-hover': '#38bdf8',
      'nshf-node-border-selected': '#0284c7',
      'nshf-node-group-background': '#e0f2fe',
      'nshf-node-group-border': '#7dd3fc',
      'nshf-node-halo': '#0ea5e9',
      'nshf-edge-stroke': '#0ea5e9',
      'nshf-edge-stroke-selected': '#0284c7',
      'nshf-edge-label-color': '#0c4a6e',
      'nshf-edge-label-background': '#ffffff',
      'nshf-connection-stroke': '#0284c7',
      'nshf-handle-fill': '#0284c7',
      'nshf-handle-border': '#ffffff',
      'nshf-selection-fill': '#0284c7',
      'nshf-selection-stroke': '#0ea5e9',
      'nshf-background-pattern': '#bae6fd',
      'nshf-background-dots': '#bae6fd',
      'nshf-background-lines': '#bae6fd',
      'nshf-background-cross': '#bae6fd',
      'nshf-controls-button-background': '#ffffff',
      'nshf-controls-button-background-hover': '#e0f2fe',
      'nshf-controls-button-color': '#082f49',
      'nshf-controls-button-border': '#7dd3fc',
      'nshf-resize-background': '#0284c7',
      'nshf-resize-handle-background': '#ffffff',
      'nshf-minimap-background': '#ffffff',
      'nshf-minimap-node': '#38bdf8',
      'nshf-minimap-node-stroke': '#0369a1',
      'nshf-minimap-mask': '#f7fafc',
      'nshf-minimap-mask-stroke': '#0284c7',
      'nshf-attribution-background': '#ffffff',
      'nshf-marker': '#0ea5e9',
    },
    dark: {
      background: '#0b1220',
      foreground: '#e0f2fe',
      card: '#0f1b2d',
      'card-foreground': '#e0f2fe',
      popover: '#132238',
      'popover-foreground': '#e0f2fe',
      primary: '#38bdf8',
      'primary-foreground': '#0b1220',
      ring: '#7dd3fc',
      secondary: '#132238',
      'secondary-foreground': '#e0f2fe',
      muted: '#132238',
      'muted-foreground': '#7dd3fc',
      accent: '#1e3a5f',
      'accent-foreground': '#f0f9ff',
      destructive: '#f87171',
      border: '#164e63',
      input: '#1e4b63',
      'nshf-node-background': '#0f1b2d',
      'nshf-node-foreground': '#e0f2fe',
      'nshf-node-border': '#0e7490',
      'nshf-node-border-hover': '#0284c7',
      'nshf-node-border-selected': '#38bdf8',
      'nshf-node-group-background': '#0b1220',
      'nshf-node-group-border': '#164e63',
      'nshf-node-halo': '#7dd3fc',
      'nshf-edge-stroke': '#0ea5e9',
      'nshf-edge-stroke-selected': '#38bdf8',
      'nshf-edge-label-color': '#e0f2fe',
      'nshf-edge-label-background': '#0f1b2d',
      'nshf-connection-stroke': '#38bdf8',
      'nshf-handle-fill': '#38bdf8',
      'nshf-handle-border': '#0f1b2d',
      'nshf-selection-fill': '#38bdf8',
      'nshf-selection-stroke': '#7dd3fc',
      'nshf-background-pattern': '#164e63',
      'nshf-background-dots': '#164e63',
      'nshf-background-lines': '#164e63',
      'nshf-background-cross': '#164e63',
      'nshf-controls-button-background': '#0f1b2d',
      'nshf-controls-button-background-hover': '#132238',
      'nshf-controls-button-color': '#e0f2fe',
      'nshf-controls-button-border': '#1e4b63',
      'nshf-resize-background': '#38bdf8',
      'nshf-resize-handle-background': '#0f1b2d',
      'nshf-minimap-background': '#132238',
      'nshf-minimap-node': '#38bdf8',
      'nshf-minimap-node-stroke': '#7dd3fc',
      'nshf-minimap-mask': '#0b1220',
      'nshf-minimap-mask-stroke': '#38bdf8',
      'nshf-attribution-background': '#132238',
      'nshf-marker': '#0ea5e9',
    },
  }),
  ember: makeTheme({
    light: {
      background: '#faf8f6',
      foreground: '#431407',
      card: '#ffffff',
      'card-foreground': '#431407',
      popover: '#ffffff',
      'popover-foreground': '#431407',
      primary: '#ea580c',
      'primary-foreground': '#ffffff',
      ring: '#f97316',
      secondary: '#f5ede6',
      'secondary-foreground': '#431407',
      muted: '#f5ede6',
      'muted-foreground': '#9a5b32',
      accent: '#fbe4d5',
      'accent-foreground': '#431407',
      destructive: '#dc2626',
      border: '#e7e0da',
      input: '#fdba74',
      'nshf-node-background': '#ffffff',
      'nshf-node-foreground': '#431407',
      'nshf-node-border': '#fdba74',
      'nshf-node-border-hover': '#fb923c',
      'nshf-node-border-selected': '#ea580c',
      'nshf-node-group-background': '#f5ede6',
      'nshf-node-group-border': '#fdba74',
      'nshf-node-halo': '#f97316',
      'nshf-edge-stroke': '#fb923c',
      'nshf-edge-stroke-selected': '#ea580c',
      'nshf-edge-label-color': '#431407',
      'nshf-edge-label-background': '#ffffff',
      'nshf-connection-stroke': '#ea580c',
      'nshf-handle-fill': '#ea580c',
      'nshf-handle-border': '#ffffff',
      'nshf-selection-fill': '#ea580c',
      'nshf-selection-stroke': '#f97316',
      'nshf-background-pattern': '#e7e0da',
      'nshf-background-dots': '#e7e0da',
      'nshf-background-lines': '#e7e0da',
      'nshf-background-cross': '#e7e0da',
      'nshf-controls-button-background': '#ffffff',
      'nshf-controls-button-background-hover': '#f5ede6',
      'nshf-controls-button-color': '#431407',
      'nshf-controls-button-border': '#fdba74',
      'nshf-resize-background': '#ea580c',
      'nshf-resize-handle-background': '#ffffff',
      'nshf-minimap-background': '#ffffff',
      'nshf-minimap-node': '#fb923c',
      'nshf-minimap-node-stroke': '#9a5b32',
      'nshf-minimap-mask': '#faf8f6',
      'nshf-minimap-mask-stroke': '#ea580c',
      'nshf-attribution-background': '#ffffff',
      'nshf-marker': '#fb923c',
    },
    dark: {
      background: '#161210',
      foreground: '#ffedd5',
      card: '#1d1714',
      'card-foreground': '#ffedd5',
      popover: '#241c18',
      'popover-foreground': '#ffedd5',
      primary: '#fb923c',
      'primary-foreground': '#161210',
      ring: '#fdba74',
      secondary: '#241c18',
      'secondary-foreground': '#ffedd5',
      muted: '#241c18',
      'muted-foreground': '#fdba74',
      accent: '#33261e',
      'accent-foreground': '#fff7ed',
      destructive: '#f87171',
      border: '#3a2f28',
      input: '#4a3a30',
      'nshf-node-background': '#1d1714',
      'nshf-node-foreground': '#ffedd5',
      'nshf-node-border': '#7c2d12',
      'nshf-node-border-hover': '#ea580c',
      'nshf-node-border-selected': '#fb923c',
      'nshf-node-group-background': '#161210',
      'nshf-node-group-border': '#3a2f28',
      'nshf-node-halo': '#fdba74',
      'nshf-edge-stroke': '#ea580c',
      'nshf-edge-stroke-selected': '#fb923c',
      'nshf-edge-label-color': '#ffedd5',
      'nshf-edge-label-background': '#1d1714',
      'nshf-connection-stroke': '#fb923c',
      'nshf-handle-fill': '#fb923c',
      'nshf-handle-border': '#1d1714',
      'nshf-selection-fill': '#fb923c',
      'nshf-selection-stroke': '#fdba74',
      'nshf-background-pattern': '#3a2f28',
      'nshf-background-dots': '#3a2f28',
      'nshf-background-lines': '#3a2f28',
      'nshf-background-cross': '#3a2f28',
      'nshf-controls-button-background': '#1d1714',
      'nshf-controls-button-background-hover': '#241c18',
      'nshf-controls-button-color': '#ffedd5',
      'nshf-controls-button-border': '#4a3a30',
      'nshf-resize-background': '#fb923c',
      'nshf-resize-handle-background': '#1d1714',
      'nshf-minimap-background': '#241c18',
      'nshf-minimap-node': '#fb923c',
      'nshf-minimap-node-stroke': '#fdba74',
      'nshf-minimap-mask': '#161210',
      'nshf-minimap-mask-stroke': '#fb923c',
      'nshf-attribution-background': '#241c18',
      'nshf-marker': '#ea580c',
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

/**
 * Applies a preset. `studio` is the default preset of this app and takes
 * compact tuning like blueprint and ember. `neutral` overrides no library
 * color: it is the NSH built-in theme and compact tuning does not apply
 * there. It does share the chrome geometry tokens (padding, text size,
 * halo) so switching presets never repads the nodes, and it adds the
 * success/warning roles (this app's own; the built-in theme defines
 * neither) so its badges and swatches resolve.
 */
export function applyTheme(name: ThemeName, tuning: ThemeTuning): void {
  if (name === 'neutral') {
    setTheme({
      cssVars: {
        theme: {
          'nshf-chrome-padding': BASE_THEME['nshf-chrome-padding'],
          'nshf-chrome-text-size': BASE_THEME['nshf-chrome-text-size'],
          'nshf-halo-width': BASE_THEME['nshf-halo-width'],
        },
        light: { success: '#16a34a', warning: '#d97706' },
        dark: { success: '#4ade80', warning: '#fbbf24' },
      },
    });
    return;
  }

  const tune = tuningVars(tuning);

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
