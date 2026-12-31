//! Source-level guard that `src/core/` stays pure.
//!
//! The core holds pure geometry and data rules. It must not mention the UI
//! framework or its TSX wire layer, and it must not reach outside its own
//! module tree: the bridge crosses into the core with plain values and owns
//! every framework conversion itself. The scan runs over the sources so a new
//! import or mention fails here before it reaches review.

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Words that tie the core to a UI framework or its TSX wire layer.
const FRAMEWORK_WORDS: [&str; 2] = ["nsh", "tsx"];

/// Framework element tokens the core must not mention: the bridge's JS
/// element traits, errors and TypeScript declarations belong to the adapter.
const FRAMEWORK_TOKENS: [&str; 4] = ["JsObject", "JsValue", "PropError", "TsTypes"];

/// Crate roots a core import may name besides its own modules: the standard
/// library and the one hash crate the pure collections use.
const ALLOWED_CRATES: [&str; 6] = ["std", "core", "crate", "super", "self", "rustc_hash"];

/// External crates the core's tests may use in addition to [`ALLOWED_CRATES`].
const TEST_CRATES: [&str; 1] = ["proptest"];

/// Every Rust file under `dir`, recursively.
fn rust_files(dir: &Path, output: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("the core directory is readable") {
        let path = entry.expect("a directory entry is readable").path();

        if path.is_dir() {
            rust_files(&path, output);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            output.push(path);
        }
    }
}

/// The module names declared inside `src/core/`, usable as local roots.
fn core_modules(dir: &Path, modules: &mut BTreeSet<String>) {
    for entry in fs::read_dir(dir).expect("the core directory is readable") {
        let path = entry.expect("a directory entry is readable").path();
        let name = path.file_stem().and_then(|stem| stem.to_str());
        let Some(name) = name else { continue };

        if path.is_dir() {
            modules.insert(name.to_owned());
            core_modules(&path, modules);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            modules.insert(name.to_owned());
        }
    }
}

/// Strips a leading visibility prefix (`pub`, `pub(crate)`, `pub(super)`,
/// `pub(in path)`) from a statement.
fn strip_visibility(statement: &str) -> &str {
    let trimmed = statement.trim_start();
    let Some(rest) = trimmed.strip_prefix("pub") else {
        return trimmed;
    };
    let Some(first) = rest.chars().next() else {
        return trimmed;
    };
    if !(first == '(' || first.is_whitespace()) {
        return trimmed;
    }

    let after = rest.trim_start();
    if let Some(group) = after.strip_prefix('(') {
        let Some(close) = group.find(')') else {
            return trimmed;
        };
        return group[close + 1..].trim_start();
    }

    after
}

/// The first path segment of a `use` statement, ignoring visibility and a
/// leading `::`.
fn use_root(statement: &str) -> Option<&str> {
    let rest = strip_visibility(statement)
        .strip_prefix("use ")?
        .trim_start();
    let rest = rest.strip_prefix("::").unwrap_or(rest);

    rest.split([':', ' ', ';', '{']).next()
}

/// Whether `line` holds a `crate::` path whose first segment is not `core`.
///
/// Doc links and inline expressions count as much as imports: a core source
/// must not name any crate path outside its own module tree.
fn names_crate_path_outside_core(line: &str) -> bool {
    for (index, _) in line.match_indices("crate::") {
        let preceded_by_identifier = line[..index]
            .chars()
            .next_back()
            .is_some_and(|ch| ch.is_alphanumeric() || ch == '_');
        if preceded_by_identifier {
            continue;
        }

        let tail = &line[index + "crate::".len()..];
        let segment = tail
            .split(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
            .next()
            .unwrap_or("");

        if segment != "core" {
            return true;
        }
    }

    false
}

/// Scans one core source and returns every purity problem it finds.
fn scan_source(relative: &str, text: &str, modules: &BTreeSet<String>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut awaiting_test_module = false;
    let mut in_test_module = false;
    let mut test_depth = 0_i64;

    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        let trimmed = line.trim();

        if trimmed.starts_with("#[cfg(test)]") {
            if trimmed.contains("mod ") {
                in_test_module = true;
                test_depth = 0;
            } else {
                awaiting_test_module = true;
            }
        } else if awaiting_test_module
            && !trimmed.is_empty()
            && !trimmed.starts_with("//")
            && !trimmed.starts_with('#')
        {
            awaiting_test_module = false;
            if trimmed.contains("mod ") {
                in_test_module = true;
                test_depth = 0;
            }
        }

        if in_test_module {
            test_depth += i64::try_from(line.matches('{').count())
                .expect("a line holds fewer braces than i64");
            test_depth -= i64::try_from(line.matches('}').count())
                .expect("a line holds fewer braces than i64");
        }

        let lower = line.to_lowercase();
        for word in FRAMEWORK_WORDS {
            if lower.contains(word) {
                problems.push(format!(
                    "{relative}:{number}: framework mention `{word}` in `{trimmed}`"
                ));
            }
        }

        for token in FRAMEWORK_TOKENS {
            if line.contains(token) {
                problems.push(format!(
                    "{relative}:{number}: framework token `{token}` in `{trimmed}`"
                ));
            }
        }

        if let Some(import_root) = use_root(trimmed) {
            let allowed = ALLOWED_CRATES.contains(&import_root)
                || modules.contains(import_root)
                || (in_test_module && TEST_CRATES.contains(&import_root));
            if !allowed {
                problems.push(format!(
                    "{relative}:{number}: import outside the core allowance: `{trimmed}`"
                ));
            }
        }

        if names_crate_path_outside_core(line) {
            problems.push(format!(
                "{relative}:{number}: path outside `crate::core`: `{trimmed}`"
            ));
        }

        if in_test_module && test_depth <= 0 {
            in_test_module = false;
        }
    }

    problems
}

#[test]
fn core_sources_are_framework_free() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let core = root.join("src").join("core");
    let mut files = Vec::new();
    rust_files(&core, &mut files);
    assert!(!files.is_empty(), "the core sources must be found");

    let mut modules = BTreeSet::new();
    core_modules(&core, &mut modules);

    let mut problems = Vec::new();

    for path in &files {
        let relative = path
            .strip_prefix(root)
            .unwrap_or(path)
            .display()
            .to_string();
        let text = fs::read_to_string(path).expect("a core source is readable");
        problems.extend(scan_source(&relative, &text, &modules));
    }

    assert!(
        problems.is_empty(),
        "src/core must stay framework-free:\n{}",
        problems.join("\n"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modules() -> BTreeSet<String> {
        ["changeset", "edge", "viewport"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    fn scan(text: &str) -> Vec<String> {
        scan_source("src/core/x.rs", text, &modules())
    }

    /// Asserts that the scanner reports at least one problem for `text`.
    fn assert_flagged(text: &str) {
        let problems = scan(text);
        assert_ne!(
            problems,
            Vec::<String>::new(),
            "expected a purity problem for:\n{text}",
        );
    }

    /// Asserts that the scanner reports no problem for `text`.
    fn assert_clean(text: &str) {
        let problems = scan(text);
        assert!(
            problems.is_empty(),
            "expected no purity problem for:\n{text}\nfound: {problems:?}",
        );
    }

    #[test]
    fn framework_imports_and_tokens_are_flagged() {
        assert_flagged("use nsh_core::element::JsObject;\n");
        assert_flagged("let value: JsValue;\n");
        assert_flagged("// a tsx mention\n");
    }

    #[test]
    fn crate_paths_outside_core_are_flagged() {
        assert_flagged("use crate::bridge::Point;\n");
        assert_flagged("fn f() {\n    let _ = crate::bridge::Point::default();\n}\n");
        assert_flagged("/// See [`Point`](crate::bridge::Point).\n");
        assert_flagged("use crate::{core::viewport::Point};\n");
    }

    #[test]
    fn core_and_local_imports_are_allowed() {
        assert_clean(
            "\
use crate::core::viewport::Point;
pub use crate::core::viewport::FlowPosition;
pub use edge::*;
use changeset::Structural;
use rustc_hash::FxHashMap;
use std::fmt;
use super::*;
",
        );
    }

    #[test]
    fn proptest_is_allowed_only_inside_test_modules() {
        assert_clean("#[cfg(test)]\nmod tests {\n    use proptest::prelude::*;\n}\n");
        assert_clean(
            "#[cfg(test)]\n\
#[expect(clippy::too_many_lines)]\n\
mod tests {\n\
    use proptest::prelude::*;\n\
}\n",
        );
        assert_flagged("use proptest::prelude::*;\n");
        assert_flagged(
            "#[cfg(test)]\n\
mod tests { use proptest::prelude::*; }\n\
use proptest::prelude::*;\n",
        );
        assert_flagged(
            "#[cfg(test)] mod tests { use proptest::prelude::*; }\n\
use proptest::prelude::*;\n",
        );
    }

    #[test]
    fn cfg_test_helpers_do_not_open_a_test_scope() {
        assert_flagged(
            "#[cfg(test)]\n\
fn helper() {\n\
    use proptest::prelude::*;\n\
}\n",
        );
    }

    #[test]
    fn visibility_prefixes_are_stripped() {
        assert_flagged("pub(super) use nsh_core::element::JsObject;\n");
        assert_clean("pub(in crate::core) use crate::core::viewport::Point;\n");
    }
}
