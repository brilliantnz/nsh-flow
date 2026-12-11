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

/// A hovered node's border; falls back through [`NODE_BORDER`] to the
/// `border` role, so hovering changes nothing until a theme sets it.
pub(crate) const NODE_BORDER_HOVER: &str = "nshf-node-border-hover";

/// A selected node's border.
pub(crate) const NODE_BORDER_SELECTED: &str = "nshf-node-border-selected";

/// A group node's fill.
pub(crate) const NODE_GROUP_BACKGROUND: &str = "nshf-node-group-background";

/// A group node's border.
pub(crate) const NODE_GROUP_BORDER: &str = "nshf-node-group-border";

/// The halo around a selected node.
pub(crate) const NODE_HALO: &str = "nshf-node-halo";

/// The halo's width, in flow points.
pub(crate) const HALO_WIDTH: &str = "nshf-halo-width";

/// An edge's stroke. Unset, the built-in default is the
/// `muted-foreground` role dimmed by
/// [`EDGE_DEFAULT_OPACITY`](crate::components::flow_view::EDGE_DEFAULT_OPACITY);
/// a set token wins verbatim (see [`edge_stroke`]).
pub(crate) const EDGE_STROKE: &str = "nshf-edge-stroke";

/// A selected edge's stroke.
pub(crate) const EDGE_STROKE_SELECTED: &str = "nshf-edge-stroke-selected";

/// An edge's stroke width, in flow points.
pub(crate) const EDGE_WIDTH: &str = "nshf-edge-width";

/// An edge label's text ink.
pub(crate) const EDGE_LABEL_COLOR: &str = "nshf-edge-label-color";

/// An edge label's background box fill.
pub(crate) const EDGE_LABEL_BACKGROUND: &str = "nshf-edge-label-background";

/// The in-progress connection line's stroke.
pub(crate) const CONNECTION_STROKE: &str = "nshf-connection-stroke";

/// The in-progress connection line's stroke width, in flow points.
pub(crate) const CONNECTION_WIDTH: &str = "nshf-connection-width";

/// A handle's fill.
pub(crate) const HANDLE_FILL: &str = "nshf-handle-fill";

/// A handle's border.
pub(crate) const HANDLE_BORDER: &str = "nshf-handle-border";

/// A handle dot's diameter, in flow points.
pub(crate) const HANDLE_SIZE: &str = "nshf-handle-size";

/// A ring-variant handle's diameter, in flow points.
pub(crate) const HANDLE_RING_SIZE: &str = "nshf-handle-ring-size";

/// A handle dot's hit slop: how far its hit area extends past the
/// painted dot, in flow points. May be zero (the dot itself only). The
/// fallback value lives with the dot geometry as
/// `DEFAULT_HANDLE_HIT_SLOP` in `connect/keys.rs`.
pub(crate) const HANDLE_HIT_SLOP: &str = "nshf-handle-hit-slop";

/// The selection box's fill.
pub(crate) const SELECTION_FILL: &str = "nshf-selection-fill";

/// The selection box's stroke.
pub(crate) const SELECTION_STROKE: &str = "nshf-selection-stroke";

/// The selection fill's opacity, as a fraction (clamped to at most 1).
pub(crate) const SELECTION_FILL_OPACITY: &str = "nshf-selection-fill-opacity";

/// The background pattern's ink.
pub(crate) const BACKGROUND_PATTERN: &str = "nshf-background-pattern";

/// The dot pattern's ink; falls back through [`BACKGROUND_PATTERN`].
pub(crate) const BACKGROUND_DOTS: &str = "nshf-background-dots";

/// The line pattern's ink; falls back through [`BACKGROUND_PATTERN`].
pub(crate) const BACKGROUND_LINES: &str = "nshf-background-lines";

/// The cross pattern's ink; falls back through [`BACKGROUND_PATTERN`].
pub(crate) const BACKGROUND_CROSS: &str = "nshf-background-cross";

/// A control button's background.
pub(crate) const CONTROLS_BUTTON_BACKGROUND: &str = "nshf-controls-button-background";

/// A hovered control button's background.
pub(crate) const CONTROLS_BUTTON_BACKGROUND_HOVER: &str = "nshf-controls-button-background-hover";

/// A control button's icon ink.
pub(crate) const CONTROLS_BUTTON_COLOR: &str = "nshf-controls-button-color";

/// A control button's border; the border appears only when this token is set.
pub(crate) const CONTROLS_BUTTON_BORDER: &str = "nshf-controls-button-border";

/// A resize handle's edge and a resize line's stroke.
pub(crate) const RESIZE_BACKGROUND: &str = "nshf-resize-background";

/// A resize handle's fill.
pub(crate) const RESIZE_HANDLE_BACKGROUND: &str = "nshf-resize-handle-background";

/// A resize handle's side, in flow points.
pub(crate) const RESIZE_HANDLE_SIZE: &str = "nshf-resize-handle-size";

/// A resize handle's corner radius, in flow points; may be zero.
pub(crate) const RESIZE_HANDLE_RADIUS: &str = "nshf-resize-handle-radius";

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

/// A node's stroke in the minimap; absent means no stroke.
pub(crate) const MINIMAP_NODE_STROKE: &str = "nshf-minimap-node-stroke";

/// A node's stroke width in the minimap, in picture points.
pub(crate) const MINIMAP_NODE_STROKE_WIDTH: &str = "nshf-minimap-node-stroke-width";

/// The minimap's mask.
pub(crate) const MINIMAP_MASK: &str = "nshf-minimap-mask";

/// The minimap picture's background.
pub(crate) const MINIMAP_BACKGROUND: &str = "nshf-minimap-background";

/// The minimap viewport rectangle's stroke.
pub(crate) const MINIMAP_MASK_STROKE: &str = "nshf-minimap-mask-stroke";

/// The minimap viewport rectangle's stroke width, in picture points.
pub(crate) const MINIMAP_MASK_STROKE_WIDTH: &str = "nshf-minimap-mask-stroke-width";

/// The attribution mark's background; a padded box draws only when set. A
/// token set in only one appearance still pads the mark in both (the
/// visibility gate reads either appearance; there is no per-appearance
/// padding binding).
pub(crate) const ATTRIBUTION_BACKGROUND: &str = "nshf-attribution-background";

/// The attribution mark's text size, in points.
pub(crate) const ATTRIBUTION_TEXT_SIZE: &str = "nshf-attribution-text-size";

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

/// The first set token of `names`, else the role `fallback` picks.
///
/// A surface with a specific token and a general one (a hover border over the
/// plain border, a pattern variant over the pattern) reads through here, so
/// an unset specific token keeps the general look.
pub(crate) fn chain_color(
    names: &[&str],
    fallback: impl FnOnce() -> AdaptiveColor,
) -> AdaptiveColor {
    chain_color_with(&theme(), names, fallback)
}

/// [`chain_color`] against one theme.
pub(crate) fn chain_color_with(
    theme: &Theme,
    names: &[&str],
    fallback: impl FnOnce() -> AdaptiveColor,
) -> AdaptiveColor {
    for name in names {
        if let Some(ink) = theme.color(name) {
            return ink;
        }
    }

    fallback()
}

/// The ink named `name`, or `None` when the theme does not set it.
pub(crate) fn color_opt(name: &str) -> Option<AdaptiveColor> {
    color_opt_with(&theme(), name)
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
    theme.color(EDGE_STROKE).unwrap_or_else(|| {
        theme
            .muted_foreground
            .opacity(crate::components::flow_view::EDGE_DEFAULT_OPACITY)
    })
}

/// The in-progress connection stroke against the app's theme: the
/// `nshf-connection-stroke` token verbatim when set, else the
/// `muted-foreground` role at full opacity.
pub(crate) fn connection_stroke() -> AdaptiveColor {
    connection_stroke_with(&theme())
}

/// [`connection_stroke`] against one theme.
pub(crate) fn connection_stroke_with(theme: &Theme) -> AdaptiveColor {
    theme
        .color(CONNECTION_STROKE)
        .unwrap_or(theme.muted_foreground)
}

/// The ring-variant handle's idle stroke: the `nshf-handle-fill` token
/// verbatim when set, else the `muted-foreground` role dimmed by
/// [`EDGE_DEFAULT_OPACITY`](crate::components::flow_view::EDGE_DEFAULT_OPACITY).
pub(crate) fn handle_ring_stroke() -> AdaptiveColor {
    handle_ring_stroke_with(&theme())
}

/// [`handle_ring_stroke`] against one theme.
pub(crate) fn handle_ring_stroke_with(theme: &Theme) -> AdaptiveColor {
    theme.color(HANDLE_FILL).unwrap_or_else(|| {
        theme
            .muted_foreground
            .opacity(crate::components::flow_view::EDGE_DEFAULT_OPACITY)
    })
}

/// Whether a zero from the theme is a value or a mistake. Zero is kept for
/// padding (dense nodes), fill opacity (fill off, ring kept), radii
/// (square corners) and a handle's hit slop (the dot itself only);
/// widths, gaps and sizes stay positive by design, so a
/// malformed theme cannot make a stroke or a gap disappear — set the
/// corresponding component prop to 0 to hide that stroke deliberately.
fn may_be_zero(name: &str) -> bool {
    matches!(
        name,
        CHROME_RADIUS
            | RESIZE_HANDLE_RADIUS
            | CHROME_PADDING
            | SELECTION_FILL_OPACITY
            | HANDLE_HIT_SLOP
    )
}

/// Whether `ink` paints in at least one appearance. Gated surfaces (the
/// controls border, the attribution box) share this one notion, so a
/// transparent token behaves exactly like an unset one everywhere.
pub(crate) fn paints(ink: AdaptiveColor) -> bool {
    !ink.light.is_transparent() || !ink.dark.is_transparent()
}

/// The number named `name`, else `default`.
pub(crate) fn number(name: &str, default: f64) -> f64 {
    number_with(&theme(), name, default)
}

/// [`number`] against one theme. A non-finite value, or a non-positive
/// one outside [`may_be_zero`]'s set, falls back to `default`.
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

/// [`number_opt`] against one theme, under the same zero policy as
/// [`number_with`].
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

    #[test]
    fn a_chain_reads_the_first_set_token_then_the_role() {
        let themed = theme_of(
            r#"{
                "cssVars": {
                    "light": {
                        "nshf-background-pattern": "red",
                        "nshf-background-dots": "green",
                        "nshf-node-border": "blue",
                        "nshf-node-border-hover": "yellow"
                    }
                }
            }"#,
        );
        let role = || AdaptiveColor::TRANSPARENT;

        assert_eq!(
            chain_color_with(&themed, &[BACKGROUND_DOTS, BACKGROUND_PATTERN], role),
            color_with(&themed, BACKGROUND_DOTS, role),
            "the variant token wins over the general pattern token"
        );
        assert_eq!(
            chain_color_with(&themed, &[BACKGROUND_LINES, BACKGROUND_PATTERN], role),
            color_with(&themed, BACKGROUND_PATTERN, role),
            "an unset variant token falls through to the general pattern token"
        );
        assert_eq!(
            chain_color_with(&themed, &[NODE_BORDER_HOVER, NODE_BORDER], role),
            color_with(&themed, NODE_BORDER_HOVER, role),
            "a set hover token wins over the plain border token"
        );
        assert_eq!(
            chain_color_with(&themed, &[EDGE_LABEL_COLOR, "nshf-unset"], role),
            AdaptiveColor::TRANSPARENT,
            "no set token in the chain keeps the role"
        );
        assert_eq!(
            color_opt_with(&themed, BACKGROUND_PATTERN),
            Some(color_with(&themed, BACKGROUND_PATTERN, role)),
            "a set token is an option with its ink"
        );
        assert_eq!(
            color_opt_with(&themed, BACKGROUND_CROSS),
            None,
            "an unset token has no option"
        );
    }

    #[test]
    fn zero_valued_tokens_follow_the_named_policy() {
        let themed = theme_of(
            r#"{
                "cssVars": {
                    "theme": {
                        "nshf-chrome-padding": "0px",
                        "nshf-selection-fill-opacity": "0px",
                        "nshf-resize-handle-radius": "0px",
                        "nshf-handle-hit-slop": "0px",
                        "nshf-edge-width": "0px"
                    }
                }
            }"#,
        );

        assert_eq!(
            number_with(&themed, CHROME_PADDING, 10.0),
            0.0,
            "zero padding stands (dense nodes)"
        );
        assert_eq!(
            number_with(&themed, SELECTION_FILL_OPACITY, 0.12),
            0.0,
            "zero opacity stands (fill off, ring kept)"
        );
        assert_eq!(
            number_with(&themed, RESIZE_HANDLE_RADIUS, 2.0),
            0.0,
            "zero radius stands (square corners)"
        );
        assert_eq!(
            number_with(&themed, HANDLE_HIT_SLOP, 10.0),
            0.0,
            "zero hit slop stands (the dot itself only)"
        );
        assert_eq!(
            number_with(&themed, EDGE_WIDTH, 1.0),
            1.0,
            "a zero width falls back: widths stay positive"
        );
        assert_eq!(
            number_opt_with(&themed, HANDLE_HIT_SLOP),
            Some(0.0),
            "the optional reader agrees on a kept zero"
        );
        assert_eq!(
            number_opt_with(&themed, CHROME_PADDING),
            Some(0.0),
            "the optional reader agrees on a kept zero"
        );
        assert_eq!(
            number_opt_with(&themed, EDGE_WIDTH),
            None,
            "the optional reader agrees on a rejected zero"
        );
    }

    #[test]
    fn paints_reads_either_appearance() {
        use nsh_core::element::{Color as Ink, Hsla};

        let red = Hsla::from(Ink::parse("red").expect("a named color parses"));
        let clear = Hsla::from(Ink::TRANSPARENT);

        assert!(
            !paints(AdaptiveColor::TRANSPARENT),
            "transparent in both appearances paints nothing"
        );
        assert!(
            paints(AdaptiveColor {
                light: red,
                dark: clear,
            }),
            "a painting light ink paints"
        );
        assert!(
            paints(AdaptiveColor {
                light: clear,
                dark: red,
            }),
            "a painting dark ink paints"
        );
        assert!(
            paints(AdaptiveColor::from(red)),
            "a painting ink in both appearances paints"
        );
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
    fn the_connection_stroke_is_muted_foreground_unless_the_token_is_set() {
        use nsh_core::element::{Color as Ink, Hsla};

        let ink = |name: &str| Hsla::from(Ink::parse(name).expect("a named color parses"));

        // No `nshf-connection-stroke`: the fallback is the
        // `muted-foreground` role at full opacity in each appearance.
        let plain = theme_of(
            r#"{
                "cssVars": {
                    "light": { "muted-foreground": "red" },
                    "dark": { "muted-foreground": "blue" }
                }
            }"#,
        );

        assert_eq!(
            color_opt_with(&plain, CONNECTION_STROKE),
            None,
            "the premise: the token is unset"
        );
        assert_eq!(
            connection_stroke_with(&plain),
            AdaptiveColor {
                light: ink("red"),
                dark: ink("blue"),
            },
            "an unset token keeps the muted-foreground role at full opacity in both appearances"
        );

        // A set token wins verbatim in both appearances.
        let themed = theme_of(
            r#"{
                "cssVars": {
                    "light": {
                        "muted-foreground": "red",
                        "nshf-connection-stroke": "green"
                    },
                    "dark": {
                        "muted-foreground": "blue",
                        "nshf-connection-stroke": "yellow"
                    }
                }
            }"#,
        );

        assert_eq!(
            connection_stroke_with(&themed),
            AdaptiveColor {
                light: ink("green"),
                dark: ink("yellow"),
            },
            "a set token wins in both appearances"
        );
    }

    #[test]
    fn the_handle_ring_stroke_is_dimmed_muted_foreground_unless_the_fill_token_is_set() {
        use nsh_core::element::{Color as Ink, Hsla};

        use crate::components::flow_view::EDGE_DEFAULT_OPACITY;

        let ink = |name: &str| Hsla::from(Ink::parse(name).expect("a named color parses"));

        // No `nshf-handle-fill`: the ring's idle stroke is the
        // `muted-foreground` role dimmed by `EDGE_DEFAULT_OPACITY` in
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
            color_opt_with(&plain, HANDLE_FILL),
            None,
            "the premise: the token is unset"
        );
        assert_eq!(
            handle_ring_stroke_with(&plain),
            AdaptiveColor {
                light: ink("red").opacity(EDGE_DEFAULT_OPACITY),
                dark: ink("blue").opacity(EDGE_DEFAULT_OPACITY),
            },
            "an unset token dims the muted-foreground role in both appearances"
        );
        assert_ne!(
            handle_ring_stroke_with(&plain),
            color_with(&plain, HANDLE_FILL, || plain.primary),
            "an unset token keeps the ring's idle stroke dimmer than the dot's idle fill"
        );

        // A set fill token wins verbatim, at full opacity, over the
        // dimmed role.
        let themed = theme_of(
            r#"{
                "cssVars": {
                    "light": {
                        "muted-foreground": "red",
                        "nshf-handle-fill": "green"
                    },
                    "dark": {
                        "muted-foreground": "blue",
                        "nshf-handle-fill": "yellow"
                    }
                }
            }"#,
        );

        assert_eq!(
            handle_ring_stroke_with(&themed),
            AdaptiveColor {
                light: ink("green"),
                dark: ink("yellow"),
            },
            "a set token is the stroke verbatim, undimmed"
        );
    }
}
