//! Input gates and key modifiers for the flow canvas.
//!
//! The canvas runs a gesture only when both the scope lock and the app's prop
//! allow it; the modifiers below resolve the multi-selection and
//! box-selection keys over the platform defaults.

use crate::bridge::KeySpec;
use nsh_core::keymap::Modifiers;
use nsh_core::platform::Os;
use nsh_core::prelude::os;

/// The key that turns a background drag into a box selection by default.
pub(super) const DEFAULT_SELECTION_KEY: &str = "Shift";

/// Whether both switches are on: the scope's lock state and the app's prop.
pub(super) fn input_gate(scope_enabled: bool, prop_enabled: bool) -> bool {
    scope_enabled && prop_enabled
}

/// Whether `modifiers` holds the modifier named by `code`.
///
/// One name per modifier, in the spellings the platforms and the reference
/// use: `Meta`/`Cmd`/`Command`, `Control`/`Ctrl`, `Shift`, `Alt`/`Option`.
/// Any other name matches nothing.
pub(super) fn modifier_matches(modifiers: Modifiers, code: &str) -> bool {
    let code = code.trim();

    if code.eq_ignore_ascii_case("meta")
        || code.eq_ignore_ascii_case("cmd")
        || code.eq_ignore_ascii_case("command")
        || code.eq_ignore_ascii_case("super")
    {
        return modifiers.cmd;
    }

    if code.eq_ignore_ascii_case("control") || code.eq_ignore_ascii_case("ctrl") {
        return modifiers.ctrl;
    }

    if code.eq_ignore_ascii_case("shift") {
        return modifiers.shift;
    }

    if code.eq_ignore_ascii_case("alt")
        || code.eq_ignore_ascii_case("option")
        || code.eq_ignore_ascii_case("opt")
    {
        return modifiers.alt;
    }

    false
}

/// Whether any alternative in `spec` matches the press's modifiers.
pub(super) fn spec_matches(modifiers: Modifiers, spec: &KeySpec) -> bool {
    spec.codes()
        .iter()
        .any(|code| !code.is_empty() && modifier_matches(modifiers, code))
}

/// Whether the press's modifiers ask for a multi selection.
///
/// `None` keeps the platform default (Meta on Apple platforms, Control
/// elsewhere); an empty list turns multi selection off.
pub(super) fn multi_modifier(modifiers: Modifiers, spec: Option<&KeySpec>) -> bool {
    match spec {
        Some(spec) if spec.is_empty() => false,
        Some(spec) => spec_matches(modifiers, spec),
        None => {
            if os() == Os::MacOs {
                modifiers.cmd
            } else {
                modifiers.ctrl
            }
        }
    }
}

/// Whether the press's modifiers hold the box-selection key.
pub(super) fn selection_modifier(modifiers: Modifiers, spec: Option<&KeySpec>) -> bool {
    spec.is_some_and(|spec| spec_matches(modifiers, spec))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_needs_both_the_scope_and_the_prop() {
        assert!(input_gate(true, true));
        assert!(!input_gate(false, true));
        assert!(!input_gate(true, false));
        assert!(!input_gate(false, false));
    }
}
