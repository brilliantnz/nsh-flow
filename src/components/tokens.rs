//! The optional `nshf-*` token layer over the app's theme roles.
//!
//! Every surface reads its ink through one of these helpers: a theme may set
//! an `nshf-*` key to restyle just this library, and a theme that sets none
//! keeps the role look. Colors fall back to a role per surface and numbers to
//! the reference's default.

use nsh_base::{Theme, theme};
use nsh_core::element::AdaptiveColor;

/// A node's fill.
pub(crate) const NODE_BACKGROUND: &str = "nshf-node-background";

/// Text on a node.
pub(crate) const NODE_FOREGROUND: &str = "nshf-node-foreground";

/// A node's border.
pub(crate) const NODE_BORDER: &str = "nshf-node-border";

/// A selected node's border.
pub(crate) const NODE_BORDER_SELECTED: &str = "nshf-node-border-selected";

/// The halo around a selected node.
pub(crate) const NODE_HALO: &str = "nshf-node-halo";

/// An edge's stroke. Unset, the built-in default is the
/// `muted-foreground` role dimmed by
/// [`EDGE_DEFAULT_OPACITY`](crate::components::flow_view::EDGE_DEFAULT_OPACITY);
/// a set token wins verbatim (see [`edge_stroke`]).
pub(crate) const EDGE_STROKE: &str = "nshf-edge-stroke";

/// A selected edge's stroke.
pub(crate) const EDGE_STROKE_SELECTED: &str = "nshf-edge-stroke-selected";

/// An edge's stroke width, in flow points.
pub(crate) const EDGE_WIDTH: &str = "nshf-edge-width";
/// A handle dot's hit slop: how far its hit area extends past the
/// painted dot, in flow points. May be zero (the dot itself only). The
/// fallback value lives with the dot geometry as
/// `DEFAULT_HANDLE_HIT_SLOP` in `connect/keys.rs`.
pub(crate) const HANDLE_HIT_SLOP: &str = "nshf-handle-hit-slop";

/// A handle's fill.
pub(crate) const HANDLE_FILL: &str = "nshf-handle-fill";

/// A handle's border.
pub(crate) const HANDLE_BORDER: &str = "nshf-handle-border";
/// A handle dot's diameter, in flow points.
pub(crate) const HANDLE_SIZE: &str = "nshf-handle-size";

/// The selection box's fill.
pub(crate) const SELECTION_FILL: &str = "nshf-selection-fill";

/// The selection box's stroke.
pub(crate) const SELECTION_STROKE: &str = "nshf-selection-stroke";

/// The background pattern's ink.
pub(crate) const BACKGROUND_PATTERN: &str = "nshf-background-pattern";

/// The background pattern's gap, in flow points.
pub(crate) const GRID_GAP: &str = "nshf-grid-gap";

/// The background pattern's mark size, in flow points.
pub(crate) const GRID_SIZE: &str = "nshf-grid-size";

/// The default marker ink. Unset, markers fall back to the
/// `muted-foreground` role at full opacity — brighter than the dimmed
/// default edge stroke — unless the view's `defaultMarkerColor` prop
/// names an ink.
pub(crate) const MARKER: &str = "nshf-marker";

/// A node's fill in the minimap.
pub(crate) const MINIMAP_NODE: &str = "nshf-minimap-node";

/// The minimap's mask.
pub(crate) const MINIMAP_MASK: &str = "nshf-minimap-mask";

/// The built-in node's padding and the chrome's, in flow points.
pub(crate) const CHROME_PADDING: &str = "nshf-chrome-padding";

/// The built-in node's corner radius, in points.
pub(crate) const CHROME_RADIUS: &str = "nshf-chrome-radius";

/// The built-in node's text size, in points.
pub(crate) const CHROME_TEXT_SIZE: &str = "nshf-chrome-text-size";

/// The halo width around a selected node, in flow points.
pub(crate) const DEFAULT_HALO_WIDTH: f64 = 4.0;

/// The ink named `name`, else the role `fallback` picks.
pub(crate) fn color(name: &str, fallback: impl FnOnce() -> AdaptiveColor) -> AdaptiveColor {
    color_with(&theme(), name, fallback)
}

/// [`color`] against one theme.
pub(crate) fn color_with(
    theme: &Theme,
    name: &str,
    fallback: impl FnOnce() -> AdaptiveColor,
) -> AdaptiveColor {
    theme.color(name).unwrap_or_else(fallback)
}

/// [`color_opt`] against one theme.
pub(crate) fn color_opt_with(theme: &Theme, name: &str) -> Option<AdaptiveColor> {
    theme.color(name)
}

/// The default edge stroke against the app's theme: the `nshf-edge-stroke`
/// token verbatim when set, else the `muted-foreground` role dimmed by
/// [`EDGE_DEFAULT_OPACITY`](crate::components::flow_view::EDGE_DEFAULT_OPACITY),
/// so an unselected edge sits quieter than its marker and far quieter
/// than a selected, hovered or focused edge.
pub(crate) fn edge_stroke() -> AdaptiveColor {
    edge_stroke_with(&theme())
}

/// [`edge_stroke`] against one theme.
pub(crate) fn edge_stroke_with(theme: &Theme) -> AdaptiveColor {
    color_opt_with(theme, EDGE_STROKE).unwrap_or_else(|| {
        theme
            .muted_foreground
            .opacity(crate::components::flow_view::EDGE_DEFAULT_OPACITY)
    })
}

/// Whether a zero from the theme is a value or a mistake. Zero is kept
/// for a handle's hit slop (the dot itself only) here; wider surfaces
/// join this set as their tokens land.
fn may_be_zero(name: &str) -> bool {
    matches!(name, HANDLE_HIT_SLOP)
}

/// The number named `name`, else `default`.
///
/// A non-finite or non-positive theme value falls back too, so a malformed
/// theme cannot make a stroke, padding or text size invalid. A radius token
/// may be zero (square corners).
pub(crate) fn number(name: &str, default: f64) -> f64 {
    let value = number_with(&theme(), name, default);

    if value.is_finite() && (value > 0.0 || (name == CHROME_RADIUS && value >= 0.0)) {
        value
    } else {
        default
    }
}

/// [`number`] against one theme, without the positivity check.
pub(crate) fn number_with(theme: &Theme, name: &str, default: f64) -> f64 {
    let value = theme.number(name).map_or(default, f64::from);

    if value.is_finite() && (value > 0.0 || (may_be_zero(name) && value >= 0.0)) {
        value
    } else {
        default
    }
}

/// The number named `name`, or `None` when the theme does not set it or sets
/// an unusable value.
pub(crate) fn number_opt(name: &str) -> Option<f64> {
    number_opt_with(&theme(), name)
}

/// [`number_opt`] against one theme.
pub(crate) fn number_opt_with(theme: &Theme, name: &str) -> Option<f64> {
    theme
        .number(name)
        .map(f64::from)
        .filter(|value| value.is_finite() && (*value > 0.0 || (may_be_zero(name) && *value >= 0.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme_of(json: &str) -> Theme {
        Theme::from_json_lenient(json)
            .expect("the test theme parses")
            .0
    }

    #[test]
    fn the_default_edge_stroke_dims_muted_foreground_unless_the_token_is_set() {
        use nsh_core::element::{Color as Ink, Hsla};

        use crate::components::flow_view::EDGE_DEFAULT_OPACITY;

        let ink = |name: &str| Hsla::from(Ink::parse(name).expect("a named color parses"));

        // No `nshf-edge-stroke`: the built-in default is the
        // `muted-foreground` role dimmed to `EDGE_DEFAULT_OPACITY`, in
        // each appearance's own value.
        let plain = theme_of(
            r#"{
                "cssVars": {
                    "light": { "muted-foreground": "red" },
                    "dark": { "muted-foreground": "blue" }
                }
            }"#,
        );

        assert_eq!(
            color_opt_with(&plain, EDGE_STROKE),
            None,
            "the premise: the token is unset"
        );
        assert_eq!(
            edge_stroke_with(&plain),
            AdaptiveColor {
                light: ink("red").opacity(EDGE_DEFAULT_OPACITY),
                dark: ink("blue").opacity(EDGE_DEFAULT_OPACITY),
            },
            "an unset token dims the muted-foreground role in both appearances"
        );

        // A set token wins verbatim, at full opacity, over the dimmed role.
        let themed = theme_of(
            r#"{
                "cssVars": {
                    "light": {
                        "muted-foreground": "red",
                        "nshf-edge-stroke": "green"
                    },
                    "dark": {
                        "muted-foreground": "blue",
                        "nshf-edge-stroke": "yellow"
                    }
                }
            }"#,
        );

        assert_eq!(
            edge_stroke_with(&themed),
            AdaptiveColor {
                light: ink("green"),
                dark: ink("yellow"),
            },
            "a set token is the stroke verbatim, undimmed"
        );
    }

    #[test]
    fn a_zero_hit_slop_token_stands() {
        let themed = theme_of(
            r#"{
                "cssVars": {
                    "theme": { "nshf-handle-hit-slop": "0px" }
                }
            }"#,
        );

        assert_eq!(
            number_with(&themed, HANDLE_HIT_SLOP, 10.0),
            0.0,
            "zero hit slop stands (the dot itself only)"
        );
        assert_eq!(
            number_opt_with(&themed, HANDLE_HIT_SLOP),
            Some(0.0),
            "the optional reader agrees on a kept zero"
        );
    }

    #[test]
    fn a_token_restyles_and_a_role_is_the_fallback() {
        let themed = theme_of(
            r#"{
                "cssVars": {
                    "theme": { "nshf-edge-width": "3px" },
                    "light": { "nshf-node-background": "red" }
                }
            }"#,
        );

        assert_ne!(
            color_with(&themed, NODE_BACKGROUND, || AdaptiveColor::TRANSPARENT),
            AdaptiveColor::TRANSPARENT,
            "the token replaces the role"
        );
        assert_eq!(
            color_with(&themed, EDGE_STROKE, || AdaptiveColor::TRANSPARENT),
            AdaptiveColor::TRANSPARENT,
            "an unset token keeps the role"
        );
        assert!(
            (number_with(&themed, EDGE_WIDTH, 1.0) - 3.0).abs() < 1e-6,
            "a numeric token is read"
        );
        assert!(
            (number_with(&themed, GRID_GAP, 20.0) - 20.0).abs() < 1e-6,
            "an unset number keeps its default"
        );
        assert_eq!(
            number_opt_with(&themed, GRID_GAP),
            None,
            "an unset number has no option"
        );
        assert_eq!(
            number_opt_with(&themed, EDGE_WIDTH),
            Some(3.0),
            "a set number is an option"
        );
    }
}
