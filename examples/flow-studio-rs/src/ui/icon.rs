//! The app's one icon component: every glyph is a Lucide icon from
//! `nsh-icon-lucide` (the same crate family, and the same Lucide set, the
//! TSX studio draws through `nsh-icon`), at the compact size scale, in the
//! text color around it (tint the surrounding view, as the TSX studio
//! tints its icons with a text class). Only the glyphs named here link
//! into the binary.

use nsh_core::element::Svg;
use nsh_core::prelude::*;
use nsh_icon_lucide::{Icon, Lucide, icon as lucide_icon};

/// One Lucide glyph the studio uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum IconName {
    /// Lucide `zap`.
    Zap,
    /// Lucide `funnel` (the TSX studio's `Filter` import; the crate's
    /// `Filter` name is its deprecated alias for this glyph).
    Filter,
    /// Lucide `sliders-horizontal`.
    SlidersHorizontal,
    /// Lucide `git-branch`.
    GitBranch,
    /// Lucide `git-merge`.
    GitMerge,
    /// Lucide `send`.
    Send,
    /// Lucide `waypoints`.
    Waypoints,
    /// Lucide `boxes`.
    Boxes,
    /// Lucide `sparkles`.
    Sparkles,
    /// Lucide `corner-down-right`.
    CornerDownRight,
    /// Lucide `maximize-2`.
    Maximize2,
    /// Lucide `moon`.
    Moon,
    /// Lucide `palette`.
    Palette,
    /// Lucide `play`.
    Play,
    /// Lucide `rotate-ccw`.
    RotateCcw,
    /// Lucide `save`.
    Save,
    /// Lucide `square`.
    Square,
    /// Lucide `sun`.
    Sun,
    /// Lucide `workflow`.
    Workflow,
    /// Lucide `chevron-down`.
    ChevronDown,
    /// Lucide `loader-circle`.
    LoaderCircle,
    /// Lucide `chevron-right`.
    ChevronRight,
    /// Lucide `pause`.
    Pause,
    /// Lucide `trash` (the TSX studio's `Trash2` import).
    Trash2,
    /// Lucide `arrow-right-left`.
    ArrowRightLeft,
    /// Lucide `copy`.
    Copy,
    /// Lucide `grid-3x3`.
    Grid3x3,
    /// Lucide `route`.
    Route,
    /// Lucide `search`.
    Search,
}

impl IconName {
    /// The `nsh-icon-lucide` glyph behind this name.
    pub(crate) const fn glyph(self) -> Icon {
        match self {
            IconName::Zap => Lucide::Zap,
            IconName::Filter => Lucide::Funnel,
            IconName::SlidersHorizontal => Lucide::SlidersHorizontal,
            IconName::GitBranch => Lucide::GitBranch,
            IconName::GitMerge => Lucide::GitMerge,
            IconName::Send => Lucide::Send,
            IconName::Waypoints => Lucide::Waypoints,
            IconName::Boxes => Lucide::Boxes,
            IconName::Sparkles => Lucide::Sparkles,
            IconName::CornerDownRight => Lucide::CornerDownRight,
            IconName::Maximize2 => Lucide::Maximize2,
            IconName::Moon => Lucide::Moon,
            IconName::Palette => Lucide::Palette,
            IconName::Play => Lucide::Play,
            IconName::RotateCcw => Lucide::RotateCcw,
            IconName::Save => Lucide::Save,
            IconName::Square => Lucide::Square,
            IconName::Sun => Lucide::Sun,
            IconName::Workflow => Lucide::Workflow,
            IconName::ChevronDown => Lucide::ChevronDown,
            IconName::LoaderCircle => Lucide::LoaderCircle,
            IconName::ChevronRight => Lucide::ChevronRight,
            IconName::Pause => Lucide::Pause,
            IconName::Trash2 => Lucide::Trash,
            IconName::ArrowRightLeft => Lucide::ArrowRightLeft,
            IconName::Copy => Lucide::Copy,
            IconName::Grid3x3 => Lucide::Grid3x3,
            IconName::Route => Lucide::Route,
            IconName::Search => Lucide::Search,
        }
    }
}

/// A decorative glyph at `size` points, in the text color around it,
/// hidden from screen readers: the control beside it carries the name.
pub(crate) fn icon(glyph: IconName, size: f64) -> Svg {
    lucide_icon(glyph.glyph())
        .size(px(size as f32))
        .flex_shrink_0()
        .accessibility_elements_hidden(true)
}
