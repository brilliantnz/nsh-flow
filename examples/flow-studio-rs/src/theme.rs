//! The app's visual language: compact neutral surfaces, one accent, and the
//! `nsh-flow` surface overrides. Every color lives here; screens use tokens.
//!
//! The token tables below are the TSX studio's `theme.ts` data, verbatim:
//! the shared geometry, the studio base inks, and the blueprint and ember
//! overrides (each preset sets every color role it uses in both
//! appearances, so no preset inherits another palette's ink). `theme.json`
//! beside this file carries the studio preset for `nsh.json`'s initial
//! paint; [`apply_theme`] rebuilds any preset (with the compact tuning)
//! from these tables and sets it at runtime.
//!
//! Runtime switching uses the same mechanism TSX's `setTheme` does under
//! the hood: [`nsh_base::Theme::from_json`] reads the `cssVars` JSON over
//! the default theme into design tokens, and
//! [`nsh_core::element::set_tokens`] draws the app with them. Appearance
//! forcing is [`nsh_core::prelude::set_color_scheme`].
//!
//! Intentionally unset, everywhere: `nshf-handle-size` and
//! `nshf-handle-ring-size` (the library-owned 8-point dot and ring) and
//! `nshf-handle-hit-slop` (the library's generous 10 points). The cross
//! pattern keeps the library's own 4-point arm; `nshf-grid-size` governs
//! dots and lines. `neutral` sets no library color at all; it only shares
//! the chrome geometry tokens so node padding and text size do not jump
//! when switching presets.

use nsh_base::Theme;
use nsh_core::prelude::*;

/// A studio preset. `Studio` is the default (and the one `theme.json`
/// paints at launch); `Neutral` is the NSH built-in theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ThemeName {
    /// Quiet zinc surfaces, one indigo accent.
    Studio,
    /// Sky inks on near-white (light) or deep blue (dark).
    Blueprint,
    /// Warm orange on cream (light) or near-black (dark).
    Ember,
    /// The NSH built-in theme, with this app's success/warning roles.
    Neutral,
}

impl ThemeName {
    /// The preset's name, as the TSX segmented control and wiretap say it.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            ThemeName::Studio => "studio",
            ThemeName::Blueprint => "blueprint",
            ThemeName::Ember => "ember",
            ThemeName::Neutral => "neutral",
        }
    }
}

/// The presets in display order, with their labels.
pub(crate) const THEME_OPTIONS: &[(ThemeName, &str)] = &[
    (ThemeName::Studio, "Studio"),
    (ThemeName::Blueprint, "Blueprint"),
    (ThemeName::Ember, "Ember"),
    (ThemeName::Neutral, "Neutral"),
];

/// The compact tuning, re-set at runtime over a preset: corner radius,
/// edge width and grid gap, as CSS lengths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ThemeTuning {
    /// The `--radius` length (also mirrored to `nshf-chrome-radius`).
    pub(crate) radius: String,
    /// The `nshf-edge-width` length.
    pub(crate) edge_width: String,
    /// The `nshf-grid-gap` length.
    pub(crate) grid_gap: String,
}

// Shared geometry for studio, blueprint and ember: radius, edge width and grid gap are re-set at runtime by the compact tuning; the rest are this app's compact choices over the library defaults (chrome padding 6 over 10, chrome text 11 over 12, halo 2 over 4, attribution text 10 over 12). Connection width matches the base edge width. Values equal to a library default are set anyway, so the layer reads as a deliberate whole.
const BASE_THEME: &[(&str, &str)] = &[
    ("radius", "0.375rem"),
    ("nshf-edge-width", "1.5px"),
    ("nshf-grid-gap", "24px"),
    ("nshf-grid-size", "3px"),
    ("nshf-chrome-padding", "6px"),
    ("nshf-chrome-radius", "0.375rem"),
    ("nshf-chrome-text-size", "11px"),
    ("nshf-halo-width", "2px"),
    ("nshf-connection-width", "1.5px"),
    ("nshf-selection-fill-opacity", "0.12"),
    ("nshf-resize-handle-size", "8px"),
    ("nshf-resize-handle-radius", "2px"),
    ("nshf-minimap-node-stroke-width", "1px"),
    ("nshf-minimap-mask-stroke-width", "1.5px"),
    ("nshf-attribution-text-size", "10px"),
];

// Studio is the default preset: quiet zinc surfaces, one indigo accent. Flow inks follow a fixed ladder per appearance — pattern quietest, then the idle edge and marker (one ink, so arrowheads match their lines), then hover, selection and the in-progress connection at the accent.
const BASE_LIGHT: &[(&str, &str)] = &[
    ("background", "#f6f6f7"),
    ("foreground", "#18181b"),
    ("card", "#ffffff"),
    ("card-foreground", "#18181b"),
    ("popover", "#ffffff"),
    ("popover-foreground", "#18181b"),
    ("primary", "#4f46e5"),
    ("primary-foreground", "#ffffff"),
    ("secondary", "#efeff1"),
    ("secondary-foreground", "#27272a"),
    ("muted", "#efeff1"),
    ("muted-foreground", "#71717a"),
    ("accent", "#e7e7ea"),
    ("accent-foreground", "#18181b"),
    ("destructive", "#dc2626"),
    ("success", "#16a34a"),
    ("warning", "#d97706"),
    ("border", "#e4e4e7"),
    ("input", "#d4d4d8"),
    ("ring", "#6366f1"),
    ("nshf-node-background", "#ffffff"),
    ("nshf-node-foreground", "#18181b"),
    ("nshf-node-border", "#d4d4d8"),
    ("nshf-node-border-hover", "#a1a1aa"),
    ("nshf-node-border-selected", "#4f46e5"),
    ("nshf-node-group-background", "#efeff1"),
    ("nshf-node-group-border", "#d4d4d8"),
    ("nshf-node-halo", "#6366f1"),
    ("nshf-edge-stroke", "#a1a1aa"),
    ("nshf-edge-stroke-selected", "#4f46e5"),
    ("nshf-edge-label-color", "#27272a"),
    ("nshf-edge-label-background", "#ffffff"),
    ("nshf-connection-stroke", "#4f46e5"),
    ("nshf-handle-fill", "#4f46e5"),
    ("nshf-handle-border", "#ffffff"),
    ("nshf-selection-fill", "#4f46e5"),
    ("nshf-selection-stroke", "#6366f1"),
    ("nshf-background-pattern", "#d4d4d8"),
    ("nshf-background-dots", "#d4d4d8"),
    ("nshf-background-lines", "#d4d4d8"),
    ("nshf-background-cross", "#d4d4d8"),
    ("nshf-controls-button-background", "#ffffff"),
    ("nshf-controls-button-background-hover", "#efeff1"),
    ("nshf-controls-button-color", "#18181b"),
    ("nshf-controls-button-border", "#d4d4d8"),
    ("nshf-resize-background", "#4f46e5"),
    ("nshf-resize-handle-background", "#ffffff"),
    ("nshf-minimap-background", "#ffffff"),
    ("nshf-minimap-node", "#a1a1aa"),
    ("nshf-minimap-node-stroke", "#71717a"),
    ("nshf-minimap-mask", "#f6f6f7"),
    ("nshf-minimap-mask-stroke", "#4f46e5"),
    ("nshf-attribution-background", "#ffffff"),
    ("nshf-marker", "#a1a1aa"),
];

// The studio preset in dark: the same ladder on near-black surfaces.
const BASE_DARK: &[(&str, &str)] = &[
    ("background", "#121216"),
    ("foreground", "#ececf1"),
    ("card", "#17171c"),
    ("card-foreground", "#ececf1"),
    ("popover", "#1c1c22"),
    ("popover-foreground", "#ececf1"),
    ("primary", "#818cf8"),
    ("primary-foreground", "#121216"),
    ("secondary", "#232329"),
    ("secondary-foreground", "#ececf1"),
    ("muted", "#232329"),
    ("muted-foreground", "#9b9ba6"),
    ("accent", "#2a2a32"),
    ("accent-foreground", "#f4f4f5"),
    ("destructive", "#f87171"),
    ("success", "#4ade80"),
    ("warning", "#fbbf24"),
    ("border", "#2c2c34"),
    ("input", "#3a3a44"),
    ("ring", "#818cf8"),
    ("nshf-node-background", "#1b1b22"),
    ("nshf-node-foreground", "#ececf1"),
    ("nshf-node-border", "#34343e"),
    ("nshf-node-border-hover", "#8b8b96"),
    ("nshf-node-border-selected", "#818cf8"),
    ("nshf-node-group-background", "#17171c"),
    ("nshf-node-group-border", "#34343e"),
    ("nshf-node-halo", "#818cf8"),
    ("nshf-edge-stroke", "#8b8b96"),
    ("nshf-edge-stroke-selected", "#818cf8"),
    ("nshf-edge-label-color", "#ececf1"),
    ("nshf-edge-label-background", "#17171c"),
    ("nshf-connection-stroke", "#818cf8"),
    ("nshf-handle-fill", "#818cf8"),
    ("nshf-handle-border", "#17171c"),
    ("nshf-selection-fill", "#818cf8"),
    ("nshf-selection-stroke", "#818cf8"),
    ("nshf-background-pattern", "#2c2c34"),
    ("nshf-background-dots", "#2c2c34"),
    ("nshf-background-lines", "#2c2c34"),
    ("nshf-background-cross", "#2c2c34"),
    ("nshf-controls-button-background", "#17171c"),
    ("nshf-controls-button-background-hover", "#232329"),
    ("nshf-controls-button-color", "#ececf1"),
    ("nshf-controls-button-border", "#3a3a44"),
    ("nshf-resize-background", "#818cf8"),
    ("nshf-resize-handle-background", "#17171c"),
    ("nshf-minimap-background", "#1c1c22"),
    ("nshf-minimap-node", "#8b8b96"),
    ("nshf-minimap-node-stroke", "#9b9ba6"),
    ("nshf-minimap-mask", "#121216"),
    ("nshf-minimap-mask-stroke", "#818cf8"),
    ("nshf-attribution-background", "#1c1c22"),
    ("nshf-marker", "#8b8b96"),
];

// Blueprint is a drafting sheet: sky inks on near-white. Every role and flow ink is re-set in the preset's own hues; destructive red and the shared success/warning roles stay semantic across presets.
const BLUEPRINT_LIGHT: &[(&str, &str)] = &[
    ("background", "#f7fafc"),
    ("foreground", "#082f49"),
    ("card", "#ffffff"),
    ("card-foreground", "#082f49"),
    ("popover", "#ffffff"),
    ("popover-foreground", "#082f49"),
    ("primary", "#0284c7"),
    ("primary-foreground", "#ffffff"),
    ("ring", "#0ea5e9"),
    ("secondary", "#e0f2fe"),
    ("secondary-foreground", "#0c4a6e"),
    ("muted", "#e0f2fe"),
    ("muted-foreground", "#0369a1"),
    ("accent", "#bae6fd"),
    ("accent-foreground", "#082f49"),
    ("destructive", "#dc2626"),
    ("border", "#bae6fd"),
    ("input", "#7dd3fc"),
    ("nshf-node-background", "#ffffff"),
    ("nshf-node-foreground", "#082f49"),
    ("nshf-node-border", "#7dd3fc"),
    ("nshf-node-border-hover", "#38bdf8"),
    ("nshf-node-border-selected", "#0284c7"),
    ("nshf-node-group-background", "#e0f2fe"),
    ("nshf-node-group-border", "#7dd3fc"),
    ("nshf-node-halo", "#0ea5e9"),
    ("nshf-edge-stroke", "#0ea5e9"),
    ("nshf-edge-stroke-selected", "#0284c7"),
    ("nshf-edge-label-color", "#0c4a6e"),
    ("nshf-edge-label-background", "#ffffff"),
    ("nshf-connection-stroke", "#0284c7"),
    ("nshf-handle-fill", "#0284c7"),
    ("nshf-handle-border", "#ffffff"),
    ("nshf-selection-fill", "#0284c7"),
    ("nshf-selection-stroke", "#0ea5e9"),
    ("nshf-background-pattern", "#bae6fd"),
    ("nshf-background-dots", "#bae6fd"),
    ("nshf-background-lines", "#bae6fd"),
    ("nshf-background-cross", "#bae6fd"),
    ("nshf-controls-button-background", "#ffffff"),
    ("nshf-controls-button-background-hover", "#e0f2fe"),
    ("nshf-controls-button-color", "#082f49"),
    ("nshf-controls-button-border", "#7dd3fc"),
    ("nshf-resize-background", "#0284c7"),
    ("nshf-resize-handle-background", "#ffffff"),
    ("nshf-minimap-background", "#ffffff"),
    ("nshf-minimap-node", "#38bdf8"),
    ("nshf-minimap-node-stroke", "#0369a1"),
    ("nshf-minimap-mask", "#f7fafc"),
    ("nshf-minimap-mask-stroke", "#0284c7"),
    ("nshf-attribution-background", "#ffffff"),
    ("nshf-marker", "#0ea5e9"),
];

// Blueprint in dark: deep blue surfaces under sky inks.
const BLUEPRINT_DARK: &[(&str, &str)] = &[
    ("background", "#0b1220"),
    ("foreground", "#e0f2fe"),
    ("card", "#0f1b2d"),
    ("card-foreground", "#e0f2fe"),
    ("popover", "#132238"),
    ("popover-foreground", "#e0f2fe"),
    ("primary", "#38bdf8"),
    ("primary-foreground", "#0b1220"),
    ("ring", "#7dd3fc"),
    ("secondary", "#132238"),
    ("secondary-foreground", "#e0f2fe"),
    ("muted", "#132238"),
    ("muted-foreground", "#7dd3fc"),
    ("accent", "#1e3a5f"),
    ("accent-foreground", "#f0f9ff"),
    ("destructive", "#f87171"),
    ("border", "#164e63"),
    ("input", "#1e4b63"),
    ("nshf-node-background", "#0f1b2d"),
    ("nshf-node-foreground", "#e0f2fe"),
    ("nshf-node-border", "#0e7490"),
    ("nshf-node-border-hover", "#0284c7"),
    ("nshf-node-border-selected", "#38bdf8"),
    ("nshf-node-group-background", "#0b1220"),
    ("nshf-node-group-border", "#164e63"),
    ("nshf-node-halo", "#7dd3fc"),
    ("nshf-edge-stroke", "#0ea5e9"),
    ("nshf-edge-stroke-selected", "#38bdf8"),
    ("nshf-edge-label-color", "#e0f2fe"),
    ("nshf-edge-label-background", "#0f1b2d"),
    ("nshf-connection-stroke", "#38bdf8"),
    ("nshf-handle-fill", "#38bdf8"),
    ("nshf-handle-border", "#0f1b2d"),
    ("nshf-selection-fill", "#38bdf8"),
    ("nshf-selection-stroke", "#7dd3fc"),
    ("nshf-background-pattern", "#164e63"),
    ("nshf-background-dots", "#164e63"),
    ("nshf-background-lines", "#164e63"),
    ("nshf-background-cross", "#164e63"),
    ("nshf-controls-button-background", "#0f1b2d"),
    ("nshf-controls-button-background-hover", "#132238"),
    ("nshf-controls-button-color", "#e0f2fe"),
    ("nshf-controls-button-border", "#1e4b63"),
    ("nshf-resize-background", "#38bdf8"),
    ("nshf-resize-handle-background", "#0f1b2d"),
    ("nshf-minimap-background", "#132238"),
    ("nshf-minimap-node", "#38bdf8"),
    ("nshf-minimap-node-stroke", "#7dd3fc"),
    ("nshf-minimap-mask", "#0b1220"),
    ("nshf-minimap-mask-stroke", "#38bdf8"),
    ("nshf-attribution-background", "#132238"),
    ("nshf-marker", "#0ea5e9"),
];

// Ember: warm orange inks on cream.
const EMBER_LIGHT: &[(&str, &str)] = &[
    ("background", "#faf8f6"),
    ("foreground", "#431407"),
    ("card", "#ffffff"),
    ("card-foreground", "#431407"),
    ("popover", "#ffffff"),
    ("popover-foreground", "#431407"),
    ("primary", "#ea580c"),
    ("primary-foreground", "#ffffff"),
    ("ring", "#f97316"),
    ("secondary", "#f5ede6"),
    ("secondary-foreground", "#431407"),
    ("muted", "#f5ede6"),
    ("muted-foreground", "#9a5b32"),
    ("accent", "#fbe4d5"),
    ("accent-foreground", "#431407"),
    ("destructive", "#dc2626"),
    ("border", "#e7e0da"),
    ("input", "#fdba74"),
    ("nshf-node-background", "#ffffff"),
    ("nshf-node-foreground", "#431407"),
    ("nshf-node-border", "#fdba74"),
    ("nshf-node-border-hover", "#fb923c"),
    ("nshf-node-border-selected", "#ea580c"),
    ("nshf-node-group-background", "#f5ede6"),
    ("nshf-node-group-border", "#fdba74"),
    ("nshf-node-halo", "#f97316"),
    ("nshf-edge-stroke", "#fb923c"),
    ("nshf-edge-stroke-selected", "#ea580c"),
    ("nshf-edge-label-color", "#431407"),
    ("nshf-edge-label-background", "#ffffff"),
    ("nshf-connection-stroke", "#ea580c"),
    ("nshf-handle-fill", "#ea580c"),
    ("nshf-handle-border", "#ffffff"),
    ("nshf-selection-fill", "#ea580c"),
    ("nshf-selection-stroke", "#f97316"),
    ("nshf-background-pattern", "#e7e0da"),
    ("nshf-background-dots", "#e7e0da"),
    ("nshf-background-lines", "#e7e0da"),
    ("nshf-background-cross", "#e7e0da"),
    ("nshf-controls-button-background", "#ffffff"),
    ("nshf-controls-button-background-hover", "#f5ede6"),
    ("nshf-controls-button-color", "#431407"),
    ("nshf-controls-button-border", "#fdba74"),
    ("nshf-resize-background", "#ea580c"),
    ("nshf-resize-handle-background", "#ffffff"),
    ("nshf-minimap-background", "#ffffff"),
    ("nshf-minimap-node", "#fb923c"),
    ("nshf-minimap-node-stroke", "#9a5b32"),
    ("nshf-minimap-mask", "#faf8f6"),
    ("nshf-minimap-mask-stroke", "#ea580c"),
    ("nshf-attribution-background", "#ffffff"),
    ("nshf-marker", "#fb923c"),
];

// Ember in dark: near-black surfaces under warm inks.
const EMBER_DARK: &[(&str, &str)] = &[
    ("background", "#161210"),
    ("foreground", "#ffedd5"),
    ("card", "#1d1714"),
    ("card-foreground", "#ffedd5"),
    ("popover", "#241c18"),
    ("popover-foreground", "#ffedd5"),
    ("primary", "#fb923c"),
    ("primary-foreground", "#161210"),
    ("ring", "#fdba74"),
    ("secondary", "#241c18"),
    ("secondary-foreground", "#ffedd5"),
    ("muted", "#241c18"),
    ("muted-foreground", "#fdba74"),
    ("accent", "#33261e"),
    ("accent-foreground", "#fff7ed"),
    ("destructive", "#f87171"),
    ("border", "#3a2f28"),
    ("input", "#4a3a30"),
    ("nshf-node-background", "#1d1714"),
    ("nshf-node-foreground", "#ffedd5"),
    ("nshf-node-border", "#7c2d12"),
    ("nshf-node-border-hover", "#ea580c"),
    ("nshf-node-border-selected", "#fb923c"),
    ("nshf-node-group-background", "#161210"),
    ("nshf-node-group-border", "#3a2f28"),
    ("nshf-node-halo", "#fdba74"),
    ("nshf-edge-stroke", "#ea580c"),
    ("nshf-edge-stroke-selected", "#fb923c"),
    ("nshf-edge-label-color", "#ffedd5"),
    ("nshf-edge-label-background", "#1d1714"),
    ("nshf-connection-stroke", "#fb923c"),
    ("nshf-handle-fill", "#fb923c"),
    ("nshf-handle-border", "#1d1714"),
    ("nshf-selection-fill", "#fb923c"),
    ("nshf-selection-stroke", "#fdba74"),
    ("nshf-background-pattern", "#3a2f28"),
    ("nshf-background-dots", "#3a2f28"),
    ("nshf-background-lines", "#3a2f28"),
    ("nshf-background-cross", "#3a2f28"),
    ("nshf-controls-button-background", "#1d1714"),
    ("nshf-controls-button-background-hover", "#241c18"),
    ("nshf-controls-button-color", "#ffedd5"),
    ("nshf-controls-button-border", "#4a3a30"),
    ("nshf-resize-background", "#fb923c"),
    ("nshf-resize-handle-background", "#1d1714"),
    ("nshf-minimap-background", "#241c18"),
    ("nshf-minimap-node", "#fb923c"),
    ("nshf-minimap-node-stroke", "#fdba74"),
    ("nshf-minimap-mask", "#161210"),
    ("nshf-minimap-mask-stroke", "#fb923c"),
    ("nshf-attribution-background", "#241c18"),
    ("nshf-marker", "#ea580c"),
];

/// One appearance's override pairs of a preset.
type PresetOverrides = (
    &'static [(&'static str, &'static str)],
    &'static [(&'static str, &'static str)],
);

/// Applies a preset with `tuning`, at runtime.
///
/// `studio` (the default `theme.json` paints), `blueprint` and `ember`
/// take the compact tuning, mirrored into every appearance bucket.
/// `neutral` overrides no library color: it is the NSH built-in theme
/// (what [`Theme::from_json`] falls back on), tuning does not apply
/// there, and only the shared chrome geometry tokens and this app's
/// success/warning roles ride along, so its badges and swatches resolve.
pub(crate) fn apply_theme(name: ThemeName, tuning: ThemeTuning) {
    let json = theme_json(name, tuning);

    match Theme::from_json(&json) {
        Ok(theme) => set_tokens(theme.into_tokens()),
        Err(error) => log::warn!("theme {name:?} did not apply: {error}"),
    }
}

/// The `cssVars` JSON of a preset under `tuning`, built from the tables
/// below. Token names and values are plain ASCII CSS, so interpolation
/// needs no escaping.
fn theme_json(name: ThemeName, tuning: ThemeTuning) -> String {
    if name == ThemeName::Neutral {
        let geometry = pick(
            BASE_THEME,
            &[
                "nshf-chrome-padding",
                "nshf-chrome-text-size",
                "nshf-halo-width",
            ],
        );
        let light = [("success", "#16a34a"), ("warning", "#d97706")];
        let dark = [("success", "#4ade80"), ("warning", "#fbbf24")];

        return bucketed(&geometry, &light, &dark);
    }

    let tune = [
        ("radius", tuning.radius.as_str()),
        ("nshf-edge-width", tuning.edge_width.as_str()),
        ("nshf-grid-gap", tuning.grid_gap.as_str()),
        ("nshf-chrome-radius", tuning.radius.as_str()),
    ];

    let mut theme = BASE_THEME.to_vec();
    apply_pairs(&mut theme, &tune);

    let (light_overrides, dark_overrides): PresetOverrides = match name {
        ThemeName::Blueprint => (BLUEPRINT_LIGHT, BLUEPRINT_DARK),
        ThemeName::Ember => (EMBER_LIGHT, EMBER_DARK),
        ThemeName::Studio | ThemeName::Neutral => (&[], &[]),
    };

    let mut light = BASE_LIGHT.to_vec();
    apply_pairs(&mut light, light_overrides);
    apply_pairs(&mut light, &tune);

    let mut dark = BASE_DARK.to_vec();
    apply_pairs(&mut dark, dark_overrides);
    apply_pairs(&mut dark, &tune);

    bucketed(&theme, &light, &dark)
}

/// The pairs of `pairs` whose keys are in `keys`, in table order.
fn pick<'a>(pairs: &'a [(&'a str, &'a str)], keys: &[&str]) -> Vec<(&'a str, &'a str)> {
    pairs
        .iter()
        .copied()
        .filter(|(key, _)| keys.contains(key))
        .collect()
}

/// Writes `overrides` over `pairs`: a repeated key replaces its value in
/// place, a new key appends. This is the spread order of the TSX tables.
fn apply_pairs<'a>(pairs: &mut Vec<(&'a str, &'a str)>, overrides: &[(&'a str, &'a str)]) {
    for &(key, value) in overrides {
        if let Some(slot) = pairs.iter_mut().find(|(existing, _)| *existing == key) {
            slot.1 = value;
        } else {
            pairs.push((key, value));
        }
    }
}

/// One `cssVars` document from its three buckets.
fn bucketed(theme: &[(&str, &str)], light: &[(&str, &str)], dark: &[(&str, &str)]) -> String {
    fn bucket(pairs: &[(&str, &str)]) -> String {
        let mut out = String::from("{");
        for (index, (key, value)) in pairs.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(&format!("\"{key}\":\"{value}\""));
        }
        out.push('}');
        out
    }

    format!(
        "{{\"cssVars\":{{\"theme\":{},\"light\":{},\"dark\":{}}}}}",
        bucket(theme),
        bucket(light),
        bucket(dark)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // The token tables are the TSX studio's data, verbatim. These checks
    // pin the shape the runtime relies on: every preset bucket parses
    // over the default theme, the studio inks land where `theme.json`
    // paints them, and the tuning reaches only the presets it applies to.

    #[test]
    fn every_preset_parses_and_sets_its_primary() {
        let tuning = ThemeTuning {
            radius: "0.375rem".to_owned(),
            edge_width: "1.5px".to_owned(),
            grid_gap: "24px".to_owned(),
        };

        for (name, _) in THEME_OPTIONS {
            let theme = Theme::from_json(&theme_json(*name, tuning.clone()))
                .unwrap_or_else(|error| panic!("preset {name:?} parses: {error}"));
            assert!(
                theme.color("primary").is_some(),
                "preset {name:?} sets a primary ink"
            );
            // Neutral is the built-in theme: it sets no library ink at
            // all, and the flow surfaces fall back to their roles.
            if *name != ThemeName::Neutral {
                assert!(
                    theme.color("nshf-edge-stroke").is_some(),
                    "preset {name:?} sets the edge ink"
                );
            }
        }
    }

    #[test]
    fn the_studio_preset_is_the_theme_json_preset() {
        // `theme.json` is the launch paint; the tables rebuild the same
        // preset at runtime. They must not drift apart.
        let shipped = Theme::from_json(include_str!("../theme.json")).expect("theme.json parses");
        let rebuilt = Theme::from_json(&theme_json(
            ThemeName::Studio,
            ThemeTuning {
                radius: "0.375rem".to_owned(),
                edge_width: "1.5px".to_owned(),
                grid_gap: "24px".to_owned(),
            },
        ))
        .expect("the studio preset parses");

        for (key, _) in BASE_LIGHT {
            assert_eq!(shipped.color(key), rebuilt.color(key), "light token {key}");
        }
        for (key, _) in BASE_DARK {
            assert_eq!(shipped.color(key), rebuilt.color(key), "dark token {key}");
        }
        for (key, _) in BASE_THEME {
            assert_eq!(
                shipped.number(key),
                rebuilt.number(key),
                "geometry token {key}"
            );
        }

        // The key sets themselves must match, in both directions: a
        // token added to theme.json but not the tables (or the reverse)
        // must fail here even when every shared value agrees. (Compared
        // on the JSON text, since both Themes also carry the default
        // theme's tokens, which would mask a one-sided extra key.)
        let rebuilt_json = theme_json(
            ThemeName::Studio,
            ThemeTuning {
                radius: "0.375rem".to_owned(),
                edge_width: "1.5px".to_owned(),
                grid_gap: "24px".to_owned(),
            },
        );
        // The runtime rebuild also mirrors the four tuning keys into the
        // light and dark buckets (the TSX `tuningVars` spread); theme.json
        // carries them only in `theme`, where the base values already sit.
        let tuning_keys: std::collections::BTreeSet<String> = [
            "radius",
            "nshf-edge-width",
            "nshf-grid-gap",
            "nshf-chrome-radius",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        assert_eq!(
            bucket_keys(include_str!("../theme.json"), "theme"),
            bucket_keys(&rebuilt_json, "theme"),
            "theme key set"
        );
        for bucket in ["light", "dark"] {
            let mut expected = bucket_keys(include_str!("../theme.json"), bucket);
            expected.extend(tuning_keys.iter().cloned());
            assert_eq!(
                expected,
                bucket_keys(&rebuilt_json, bucket),
                "{bucket} key set"
            );
        }
    }

    /// The top-level keys of one `cssVars` bucket in a theme document.
    fn bucket_keys(document: &str, bucket: &str) -> std::collections::BTreeSet<String> {
        let marker = format!("\"{bucket}\":");
        let marker_at = document.find(&marker).expect("bucket present");
        let start = document[marker_at + marker.len()..]
            .find('{')
            .expect("bucket opens")
            + marker_at
            + marker.len()
            + 1;
        let mut depth = 1_usize;
        let mut keys = std::collections::BTreeSet::new();
        let mut chars = document[start..].char_indices().peekable();

        while let Some((index, ch)) = chars.next() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                '"' if depth == 1 => {
                    let rest = &document[start + index + 1..];
                    let end = rest.find('"').expect("closing quote");
                    if rest[end..].starts_with("\":") {
                        keys.insert(rest[..end].to_owned());
                    }
                    for _ in 0..=end {
                        chars.next();
                    }
                }
                _ => {}
            }
        }

        keys
    }

    #[test]
    fn tuning_reaches_the_studio_buckets_but_not_neutral() {
        let tuning = ThemeTuning {
            radius: "0.625rem".to_owned(),
            edge_width: "3px".to_owned(),
            grid_gap: "12px".to_owned(),
        };
        let studio = Theme::from_json(&theme_json(ThemeName::Studio, tuning.clone()))
            .expect("studio parses");
        assert_eq!(studio.number("radius"), Some(10.0), "0.625rem is 10 points");
        assert_eq!(
            studio.number("nshf-edge-width"),
            Some(3.0),
            "the tuned edge width"
        );
        assert_eq!(
            studio.number("nshf-grid-gap"),
            Some(12.0),
            "the tuned grid gap"
        );

        // Neutral keeps the built-in palette: its success role is the
        // app's own green, and the radius stays the default theme's.
        let neutral =
            Theme::from_json(&theme_json(ThemeName::Neutral, tuning)).expect("neutral parses");
        let studio_default = Theme::default();
        assert_eq!(
            neutral.number("radius"),
            studio_default.number("radius"),
            "neutral takes no tuning"
        );
        assert_eq!(
            neutral.color("success"),
            studio.color("success"),
            "neutral carries the app's success role"
        );
    }
}
