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
