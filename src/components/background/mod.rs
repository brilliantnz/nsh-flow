//! `NshFlowBackground`: the canvas grid behind every edge and node.
//!
//! The shared pattern spec, the thickness rule both paint paths share,
//! and the component's registration live here. The two paint paths are
//! submodules: [`canvas`] and [`shader`] (the painted fallback and the
//! WGSL grid).

pub(crate) mod canvas;
pub(crate) mod shader;

use nsh_base::theme;
use nsh_core::element::Color as Ink;
use nsh_core::prelude::*;

use super::registry::{register, unregister};

use crate::bridge::Point;
use crate::components::flow_view::NshFlowViewScope;
use crate::components::tokens;
use crate::core::viewport::Point as CorePoint;

/// The pattern a [`NshFlowBackground`] paints.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum BackgroundVariant {
    /// Round dots at each grid point.
    #[default]
    Dots,

    /// One line along each axis.
    Lines,

    /// A small cross at each grid point.
    Cross,
}

/// The props of [`NshFlowBackground`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct NshFlowBackgroundProps {
    /// The pattern (default: dots).
    #[prop(default)]
    pub variant: Prop<BackgroundVariant>,

    /// Flow points between pattern origins (default: 24; at least 4).
    pub gap: Prop<Option<f64>>,

    /// The pattern's size in flow points: dot diameter, line width, or cross
    /// arm (default: 3, or 4 for crosses; positive, at most 64).
    pub size: Prop<Option<f64>>,

    /// The pattern's flow-space shift (default: none).
    pub offset: Prop<Option<Point>>,

    /// The pattern's ink, as a CSS color; the `border` role when unset.
    pub color: Prop<Option<String>>,

    /// The fill behind the pattern, as a CSS color; none when unset.
    pub bg_color: Prop<Option<String>>,
}

/// The grid defaults a theme's tokens set, used when a prop is absent.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct GridTokens {
    /// The pattern gap, in flow points.
    pub(crate) gap: Option<f64>,

    /// The pattern mark size, in flow points.
    pub(crate) size: Option<f64>,
}

/// What the canvas paints behind the graph, registered by a mounted
/// [`NshFlowBackground`].
///
/// Only [`BackgroundSpec::resolve`] builds one, so the values the painter
/// reads are always usable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BackgroundSpec {
    /// The pattern.
    variant: BackgroundVariant,

    /// Flow points between origins.
    gap: f64,

    /// The pattern's size in flow points.
    size: f64,

    /// The pattern's flow-space shift.
    offset: CorePoint,

    /// The pattern's ink, when the app names one.
    color: Option<Ink>,

    /// The fill behind the pattern, when the app names one.
    bg: Option<Ink>,
}

impl BackgroundSpec {
    /// The spec a component's props ask for, with invalid values replaced by
    /// the defaults.
    #[must_use]
    pub(crate) fn resolve(
        variant: BackgroundVariant,
        gap: Option<f64>,
        size: Option<f64>,
        offset: Option<CorePoint>,
        color: Option<&str>,
        bg: Option<&str>,
        tokens: GridTokens,
    ) -> Self {
        let default_gap = tokens
            .gap
            .filter(|gap| gap.is_finite() && *gap > 0.0)
            .unwrap_or(DEFAULT_GAP);
        let gap = match gap {
            Some(gap) if gap.is_finite() && gap > 0.0 => gap.max(MIN_GAP),
            _ => default_gap,
        };
        // `nshf-grid-size` is the dot/line size; a cross keeps its own arm
        // default, because a size meant for a one-point dot collapses its
        // arms into a dot. An explicit `size` prop still wins for every
        // variant.
        let token_size = tokens.size.filter(|size| size.is_finite() && *size > 0.0);
        let default_size = match variant {
            BackgroundVariant::Cross => DEFAULT_CROSS_SIZE,
            _ => token_size.unwrap_or(DEFAULT_SIZE),
        };
        let size = size
            .filter(|size| size.is_finite() && *size > 0.0)
            .map_or(default_size, |size| size.min(MAX_SIZE));
        let offset = offset.map_or_else(CorePoint::default, |offset| {
            if offset.x.is_finite() && offset.y.is_finite() {
                CorePoint {
                    x: offset.x,
                    y: offset.y,
                }
            } else {
                CorePoint::default()
            }
        });
        let color = color.and_then(Ink::parse);
        let bg = bg.and_then(Ink::parse);

        Self {
            variant,
            gap,
            size,
            offset,
            color,
            bg,
        }
    }

    /// The pattern.
    pub(crate) fn variant(self) -> BackgroundVariant {
        self.variant
    }

    /// Flow points between origins.
    pub(crate) fn gap(self) -> f64 {
        self.gap
    }

    /// The pattern's size in flow points.
    pub(crate) fn size(self) -> f64 {
        self.size
    }

    /// The pattern's flow-space shift.
    pub(crate) fn offset(self) -> CorePoint {
        self.offset
    }

    /// The pattern's ink, when the app names one.
    pub(crate) fn color(self) -> Option<Ink> {
        self.color
    }

    /// The fill behind the pattern, when the app names one.
    pub(crate) fn bg(self) -> Option<Ink> {
        self.bg
    }
}

/// The smallest flow gap the canvas draws; below it the pattern is so dense
/// that it reads as a fill and the loops grow without bound.
const MIN_GAP: f64 = 4.0;

/// The default gap, in flow points.
const DEFAULT_GAP: f64 = 24.0;

/// The reference's default pattern size, in flow points: the dot diameter and
/// the line thickness.
const DEFAULT_SIZE: f64 = 3.0;

/// The reference's default cross arm, in flow points.
const DEFAULT_CROSS_SIZE: f64 = 4.0;

/// The largest pattern size a request may set, in flow points: beyond it a
/// mark is larger than any node and its radius overflows the canvas's
/// coordinates.
const MAX_SIZE: f64 = 64.0;

/// The token a variant's ink reads first.
fn variant_token(variant: BackgroundVariant) -> &'static str {
    match variant {
        BackgroundVariant::Dots => tokens::BACKGROUND_DOTS,
        BackgroundVariant::Lines => tokens::BACKGROUND_LINES,
        BackgroundVariant::Cross => tokens::BACKGROUND_CROSS,
    }
}

/// The pattern's ink both paint paths share: the `color` prop when the app
/// names one, else the variant's token, else the general pattern token, else
/// the `border` role. An unparseable `color` prop behaves exactly like an
/// absent one (the tokens still apply).
pub(crate) fn resolved_pattern_ink(prop_ink: Option<Ink>, variant: BackgroundVariant) -> Hsla {
    match prop_ink {
        Some(ink) => Hsla::from(ink),
        None => color(tokens::chain_color(
            &[variant_token(variant), tokens::BACKGROUND_PATTERN],
            || theme().border,
        )),
    }
}

/// The per-variant thickness in flow points: the single thickness rule
/// both paint paths share. A dot is as wide as its diameter, a line draws
/// one point thinner than a dot (never thinner than one flow point, never
/// thicker than two) so a grid reads lighter than the dots, and a cross's
/// arms stay thin. The shader path's `GridPattern::thickness` delegates
/// here; the canvas path floors the result at one screen point in
/// [`canvas::baked_line_width`], the same screen-space floor the shader applies.
pub(crate) fn variant_thickness(variant: BackgroundVariant, size: f64) -> f64 {
    match variant {
        BackgroundVariant::Dots => size,
        BackgroundVariant::Lines => (size - 1.0).clamp(1.0, 2.0),
        BackgroundVariant::Cross => size.min(2.0),
    }
}

/// The canvas grid as a child of [`NshFlowView`](crate::NshFlowView).
///
/// It registers its pattern with the canvas it is inside and draws nothing
/// itself: the canvas paints the pattern behind the edges, following the
/// viewport natively. The most recently registered background wins, and a
/// background that unmounts takes only its own registration with it.
#[component]
pub fn NshFlowBackground(props: NshFlowBackgroundProps) -> impl IntoElement {
    let scope = use_context::<NshFlowViewScope>();
    let Some(scope) = scope else {
        return view().into_element();
    };

    let target = scope.background;
    let variant = props.variant;
    let gap = props.gap;
    let size = props.size;
    let offset = props.offset;
    let color = props.color;
    let bg = props.bg_color;

    effect(move || {
        let spec = BackgroundSpec::resolve(
            variant.get(),
            gap.get(),
            size.get(),
            offset.get().map(Into::into),
            color.get().as_deref(),
            bg.get().as_deref(),
            GridTokens {
                gap: tokens::number_opt(tokens::GRID_GAP),
                size: tokens::number_opt(tokens::GRID_SIZE),
            },
        );
        // A lifecycle step, not a computation: deliberately untracked so the
        // debug effect-write diagnostic does not report it (nsh-core treats
        // untracked writes as deliberate steps, as a resource's load). The
        // update itself does not subscribe to the list either way.
        untracked(|| target.update(|registered| register(registered, &spec)));

        // The registration belongs to this effect: a prop change or an unmount
        // takes it back, and a sibling's registration stays untouched.
        cleanup(move || {
            target.update(|registered| unregister(registered, &spec));
        });
    });

    view()
        .size(px(0.0))
        .pointer_events(PointerEvents::None)
        .accessibility_elements_hidden(true)
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(
        variant: BackgroundVariant,
        gap: Option<f64>,
        size: Option<f64>,
        offset: Option<Point>,
    ) -> BackgroundSpec {
        BackgroundSpec::resolve(
            variant,
            gap,
            size,
            offset.map(Into::into),
            None,
            None,
            GridTokens::default(),
        )
    }

    #[test]
    fn crosses_default_to_their_own_size() {
        let dots = spec(BackgroundVariant::Dots, None, None, None);
        let crosses = spec(BackgroundVariant::Cross, None, None, None);

        assert_eq!(dots.size(), DEFAULT_SIZE);
        assert_eq!(crosses.size(), DEFAULT_CROSS_SIZE);
        assert_eq!(
            spec(BackgroundVariant::Cross, None, Some(2.0), None).size(),
            2.0,
            "an explicit size still wins"
        );
    }

    #[test]
    fn a_grid_token_does_not_collapse_a_cross() {
        let tokens = GridTokens {
            gap: None,
            size: Some(1.0),
        };
        let dots = BackgroundSpec::resolve(
            BackgroundVariant::Dots,
            None,
            None,
            None,
            None,
            None,
            tokens,
        );
        let cross = BackgroundSpec::resolve(
            BackgroundVariant::Cross,
            None,
            None,
            None,
            None,
            None,
            tokens,
        );

        assert_eq!(dots.size(), 1.0, "a token sets the dot size");
        assert_eq!(
            cross.size(),
            DEFAULT_CROSS_SIZE,
            "a dot-sized token must not collapse the cross arms",
        );
    }

    #[test]
    fn colors_are_parsed_and_bad_ones_fall_back() {
        let named = BackgroundSpec::resolve(
            BackgroundVariant::Dots,
            None,
            None,
            None,
            Some("red"),
            Some("black"),
            GridTokens::default(),
        );
        assert!(named.color().is_some(), "a named color is read");
        assert!(named.bg().is_some(), "a CSS color is read");

        let bad = BackgroundSpec::resolve(
            BackgroundVariant::Dots,
            None,
            None,
            None,
            Some("not a color"),
            Some(""),
            GridTokens::default(),
        );
        assert_eq!(bad.color(), None, "an unreadable ink keeps the role");
        assert_eq!(bad.bg(), None, "an unreadable fill keeps the background");
    }

    #[test]
    fn invalid_values_fall_back_to_the_defaults() {
        let resolved = spec(
            BackgroundVariant::Lines,
            Some(f64::NAN),
            Some(-1.0),
            Some(Point {
                x: f64::INFINITY,
                y: 3.0,
            }),
        );

        assert_eq!(resolved.gap(), DEFAULT_GAP);
        assert_eq!(resolved.size(), DEFAULT_SIZE);
        assert_eq!(resolved.offset(), CorePoint::default());
        assert_eq!(resolved.variant(), BackgroundVariant::Lines);
    }

    #[test]
    fn a_tiny_gap_grows_to_the_minimum() {
        let resolved = spec(BackgroundVariant::Dots, Some(1.0), Some(2.0), None);

        assert_eq!(resolved.gap(), MIN_GAP);
        assert_eq!(resolved.size(), 2.0);
    }

    #[test]
    fn an_oversized_pattern_is_capped() {
        let resolved = spec(BackgroundVariant::Dots, None, Some(1.0e308), None);

        assert_eq!(resolved.size(), MAX_SIZE, "the radius must stay finite");
    }

    #[test]
    fn a_second_background_survives_the_first_ones_removal() {
        let dots = spec(BackgroundVariant::Dots, None, None, None);
        let lines = spec(BackgroundVariant::Lines, None, None, None);
        let mut registered = Vec::new();

        register(&mut registered, &dots);
        register(&mut registered, &lines);
        assert_eq!(registered.last().copied(), Some(lines), "the newest wins");

        unregister(&mut registered, &dots);
        assert_eq!(
            registered.last().copied(),
            Some(lines),
            "removing a background must not clear a sibling's registration",
        );

        unregister(&mut registered, &lines);
        assert_eq!(registered.len(), 0);
    }

    #[test]
    fn each_variant_reads_its_own_pattern_token() {
        assert_eq!(
            variant_token(BackgroundVariant::Dots),
            tokens::BACKGROUND_DOTS
        );
        assert_eq!(
            variant_token(BackgroundVariant::Lines),
            tokens::BACKGROUND_LINES
        );
        assert_eq!(
            variant_token(BackgroundVariant::Cross),
            tokens::BACKGROUND_CROSS
        );
    }

    #[test]
    fn variant_thickness_clamps_each_variant_at_its_bounds() {
        // Lines draw one point thinner than a dot, clamped to one or two
        // flow points: at/below size 2 the lower bound binds, at size 3
        // and above the upper bound does.
        assert_eq!(variant_thickness(BackgroundVariant::Lines, 0.5), 1.0);
        assert_eq!(variant_thickness(BackgroundVariant::Lines, 2.0), 1.0);
        assert_eq!(variant_thickness(BackgroundVariant::Lines, 2.5), 1.5);
        assert_eq!(variant_thickness(BackgroundVariant::Lines, 3.0), 2.0);
        assert_eq!(variant_thickness(BackgroundVariant::Lines, 10.0), 2.0);

        // Cross arms stay thin: capped at two flow points, uncapped below.
        assert_eq!(variant_thickness(BackgroundVariant::Cross, 1.0), 1.0);
        assert_eq!(variant_thickness(BackgroundVariant::Cross, 10.0), 2.0);

        // Dots pass their size through as the diameter.
        assert_eq!(variant_thickness(BackgroundVariant::Dots, 3.0), 3.0);
    }
}
