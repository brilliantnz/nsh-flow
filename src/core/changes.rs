//! Batched changes for nodes and edges, plus legacy flat-slice helpers.
//!
//! A changeset keeps changes grouped by element id. Applying one produces a
//! new element list and leaves the input list untouched.

mod changeset;
mod edge;
mod node;

pub use edge::*;
pub use node::*;

use changeset::Structural;

/// What a dimensions change writes back onto the node's own size fields.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimensionAttribute {
    /// Write only the explicit width.
    Width,

    /// Write only the explicit height.
    Height,

    /// Write both the explicit width and height.
    Both,
}

/// One field of a partial update: keep it, set it, or clear it.
///
/// A bridge decodes an absent property as [`Keep`](Self::Keep), `null` as
/// [`Clear`](Self::Clear), and any other value as [`Set`](Self::Set). The
/// element decides what clearing writes: the empty value of the field (`None`
/// where the field is optional, `false` for flags, the default for specs).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchField<T> {
    /// No write: keep the current value.
    Keep,

    /// Write this value.
    Set(T),

    /// Write the field's empty value.
    Clear,
}

// The derive would require `T: Default`; `Keep` needs nothing from `T`.
#[expect(
    clippy::derivable_impls,
    reason = "the derive would require `T: Default`"
)]
impl<T> Default for PatchField<T> {
    fn default() -> Self {
        Self::Keep
    }
}

impl<T> PatchField<T> {
    /// Whether this field carries no write.
    #[must_use]
    pub fn is_keep(&self) -> bool {
        matches!(self, Self::Keep)
    }

    /// The value to write, when this field sets one.
    #[must_use]
    pub fn value(&self) -> Option<&T> {
        match self {
            Self::Set(value) => Some(value),
            Self::Keep | Self::Clear => None,
        }
    }

    /// Applies `map` to a set value, keeping `Keep` and `Clear`.
    pub(crate) fn map<U>(self, map: impl FnOnce(T) -> U) -> PatchField<U> {
        match self {
            Self::Keep => PatchField::Keep,
            Self::Set(value) => PatchField::Set(map(value)),
            Self::Clear => PatchField::Clear,
        }
    }
}

impl<T: Clone> PatchField<T> {
    /// Writes onto an optional element field: `Set` writes `Some(value)`,
    /// `Clear` writes `None`, and `Keep` writes nothing.
    pub(crate) fn write_optional(&self, target: &mut Option<T>) {
        match self {
            Self::Keep => {}
            Self::Set(value) => *target = Some(value.clone()),
            Self::Clear => *target = None,
        }
    }

    /// Writes onto a required element field: `Set` writes the value, `Clear`
    /// writes `empty`, and `Keep` writes nothing.
    pub(crate) fn write_required(&self, target: &mut T, empty: T) {
        match self {
            Self::Keep => {}
            Self::Set(value) => *target = value.clone(),
            Self::Clear => *target = empty,
        }
    }
}

impl<T> From<T> for PatchField<T> {
    fn from(value: T) -> Self {
        Self::Set(value)
    }
}

impl<T> From<Option<T>> for PatchField<T> {
    /// `Some(value)` sets; `None` keeps. Use [`PatchField::Clear`] to clear.
    fn from(value: Option<T>) -> Self {
        match value {
            Some(value) => Self::Set(value),
            None => Self::Keep,
        }
    }
}

/// One queued change, looked up by the element it belongs to.
trait ElementChange: Clone {
    type Element: Clone;

    fn element_id(&self) -> &str;

    fn element_of_id(element: &Self::Element) -> &str;

    fn added_item(&self) -> Option<&Self::Element>;

    fn structural(&self) -> Structural<Self::Element>;

    /// The insertion index an add requests, when it has one.
    fn add_index(&self) -> Option<usize> {
        None
    }

    fn merge_into(&self, element: &mut Self::Element);
}
