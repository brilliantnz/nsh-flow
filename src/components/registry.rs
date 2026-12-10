//! The registration list shared by component registries.

/// Adds `spec` as the newest registration; lookups take the last match, so a
/// later registration wins.
pub(crate) fn register<T: Clone>(registered: &mut Vec<T>, spec: &T) {
    registered.push(spec.clone());
}

/// Removes `spec`'s registration, leaving any other registration in place.
pub(crate) fn unregister<T: PartialEq>(registered: &mut Vec<T>, spec: &T) {
    if let Some(index) = registered.iter().position(|entry| entry == spec) {
        registered.remove(index);
    }
}
