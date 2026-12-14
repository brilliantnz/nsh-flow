//! Source-level checks for the crate's public API.
//!
//! The checks read the Rust sources under `src/` (from `CARGO_MANIFEST_DIR`)
//! and scan their text. A runtime registry cannot answer these questions: the
//! `native_module` macro builds the registry at compile time and exposes no
//! list, and several checks (docs, naming, color literals) describe the source
//! rather than the linked API.
//!
//! The API-shape checks (registry, exports, docs, enums, props) ignore
//! `#[cfg(test)]` modules, because a test fixture is not part of the surface.
//! The two source-hygiene checks (naming and color literals) cover every line,
//! comments and string contents aside.
//!
//! A `*Props` field passes the defaults check when it carries
//! `#[prop(default)]` or `#[prop(default = ...)]`, when its type contains
//! `Option<`, or when it is the `Children` slot: the props derive declares
//! `Children` optional and the component sees it empty when the app passes
//! none. Every other field must end its doc comment with a sentence that is
//! exactly "Required" (case-insensitive): a negation ("Not required.") or a
//! different verb ("Requires") does not pass, so the marker cannot appear by
//! accident. Reading the doc comment is the least brittle check: it is the
//! contract a person reads, and it needs no hand-maintained list that drifts
//! from the struct.
//!
//! `tests/api-surface.txt` is the root export surface: the root modules plus
//! every name the root re-exports. Items reachable only through a public
//! submodule path are not listed; the `pub mod` entries are what keeps those
//! paths stable. A builder emitted by `#[component]` has no declaration of its
//! own, so it is recorded as a `fn`. It also pins the `pub` fields of every
//! `JsObject` struct and every `patch_object!` struct
//! (`field <Struct>.<name>: <type>`) and every variant of every public enum
//! (`variant <Enum>.<Variant>`, payload ignored), so a field rename, a field
//! type change, or a variant change fails here instead of passing behind an
//! unchanged item name. While the crate is 0.1.x the list only grows; the
//! reviewed removals are the one exception, listed in `ALIGNMENT_REMOVALS`.
//! Regenerate with `NSH_FLOW_BLESS=1 cargo test --test api`.
//!
//! The snapshot pins the default surface only: a `pub mod` gated on a
//! cargo feature (`#[cfg(feature = ...)]`) is off in the default build,
//! so it is not listed. The source-hygiene checks still scan such a
//! module's public items (docs, naming, color literals).

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// One public declaration the checks care about.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Item {
    /// What kind of item the declaration is.
    kind: ItemKind,

    /// The declared name.
    name: String,

    /// The zero-based line index of the declaration.
    line: usize,
}

/// The kind of a public declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ItemKind {
    /// A `#[component] pub fn`.
    Component,

    /// A `pub const`.
    Const,

    /// A `pub enum`.
    Enum,

    /// A `pub fn`, including methods and `pub const fn`.
    Fn,

    /// A `pub mod`.
    Mod,

    /// A `pub static`.
    Static,

    /// A `pub struct`.
    Struct,

    /// A `pub trait`.
    Trait,

    /// A `pub type`.
    Type,

    /// A `pub union`.
    Union,
}

impl ItemKind {
    /// The stable label the surface snapshot uses.
    fn label(self) -> &'static str {
        match self {
            Self::Component => "component",
            Self::Const => "const",
            Self::Enum => "enum",
            Self::Fn => "fn",
            Self::Mod => "mod",
            Self::Static => "static",
            Self::Struct => "struct",
            Self::Trait => "trait",
            Self::Type => "type",
            Self::Union => "union",
        }
    }
}

/// One field of a `*Props` struct.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Field {
    /// The props struct that declares the field.
    struct_name: String,

    /// The field name.
    name: String,

    /// The field's type, with the trailing comma removed.
    ty: String,

    /// The zero-based line index of the declaration.
    line: usize,
}

/// A root `pub use` entry: the module it comes from and the exported name.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Reexport {
    /// The module path before the braces, such as `components::flow_view`.
    module: String,

    /// The exported name.
    name: String,
}

/// A source file split into lines with attribute, doc, and test markers.
struct ScannedSource {
    /// The path relative to the crate root, such as `src/lib.rs`.
    relative: PathBuf,

    /// The file's lines.
    lines: Vec<String>,

    /// True for every line that belongs to an attribute, including the
    /// continuation lines of a multi-line attribute.
    attribute: Vec<bool>,

    /// True for every line that is a doc comment (`///` or `#[doc...]`).
    doc: Vec<bool>,

    /// True for every line inside a `#[cfg(test)]` module.
    test: Vec<bool>,
}

impl ScannedSource {
    /// Splits `text` into lines and classifies attributes, docs, and tests.
    fn new(relative: PathBuf, text: &str) -> Self {
        let lines: Vec<String> = text.lines().map(str::to_owned).collect();
        let (attribute, doc) = attribute_and_doc_flags(&lines);
        let excluded = test_module_flags(&lines);

        Self {
            relative,
            lines,
            attribute,
            doc,
            test: excluded,
        }
    }

    /// The lines outside `#[cfg(test)]` modules.
    fn production_lines(&self) -> impl Iterator<Item = (usize, &str)> + '_ {
        self.lines
            .iter()
            .enumerate()
            .filter(|(index, _)| !self.test[*index])
            .map(|(index, line)| (index, line.as_str()))
    }

    /// The contiguous attribute lines directly above `line`, joined.
    fn attributes_above(&self, line: usize) -> String {
        let mut collected = Vec::new();
        let mut index = line;

        while index > 0 {
            index -= 1;

            if self.attribute[index] {
                collected.push(self.lines[index].trim());
                continue;
            }

            break;
        }

        collected.reverse();
        collected.join("\n")
    }

    /// Whether a doc comment sits above `line`, allowing attributes and plain
    /// comments in between.
    fn has_doc_above(&self, line: usize) -> bool {
        let mut index = line;

        while index > 0 {
            index -= 1;

            if self.doc[index] {
                return true;
            }

            if self.attribute[index] {
                continue;
            }

            let trimmed = self.lines[index].trim_start();
            if trimmed.starts_with("//") {
                continue;
            }

            return false;
        }

        false
    }

    /// Whether an `#[args(...)]` attribute sits above `line`, in the run of
    /// doc comments, attributes and plain comments directly above it.
    fn has_args_above(&self, line: usize) -> bool {
        let mut index = line;

        while index > 0 {
            index -= 1;

            let trimmed = self.lines[index].trim_start();

            if trimmed.starts_with("#[args(") {
                return true;
            }

            if self.attribute[index] || trimmed.starts_with("//") {
                continue;
            }

            break;
        }

        false
    }

    /// The doc text above `line`, with attributes skipped.
    fn doc_text_above(&self, line: usize) -> String {
        let mut collected = Vec::new();
        let mut index = line;

        while index > 0 {
            index -= 1;

            if self.doc[index] {
                let trimmed = self.lines[index].trim_start();

                if let Some(text) = trimmed.strip_prefix("///") {
                    collected.push(text.trim());
                } else if let Some(payload) = trimmed
                    .strip_prefix("#[doc =")
                    .and_then(|rest| rest.trim().strip_suffix(']'))
                {
                    collected.push(payload.trim().trim_matches('"').trim());
                }
                continue;
            }

            if self.attribute[index] {
                continue;
            }

            let trimmed = self.lines[index].trim_start();
            if trimmed.starts_with("//") {
                continue;
            }

            break;
        }

        collected.reverse();
        collected.join(" ")
    }
}

/// Every Rust file under `src/`, as its crate-relative path and text.
fn sources() -> Vec<(PathBuf, String)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let src = root.join("src");
    let mut paths = Vec::new();

    collect_rust_files(&src, &mut paths);
    paths.sort();

    paths
        .into_iter()
        .map(|path| {
            let relative = path
                .strip_prefix(&root)
                .map_or_else(|_| path.clone(), Path::to_path_buf);
            let text = fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));

            (relative, text)
        })
        .collect()
}

/// Appends every `.rs` file under `directory` to `output`.
fn collect_rust_files(directory: &Path, output: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", directory.display()));

    for entry in entries {
        let entry = entry.unwrap_or_else(|error| {
            panic!("cannot read an entry of {}: {error}", directory.display())
        });
        let path = entry.path();

        if path.is_dir() {
            collect_rust_files(&path, output);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            output.push(path);
        }
    }
}

/// The sources with their lines, attribute, doc, and test markers.
fn scanned_sources() -> Vec<ScannedSource> {
    sources()
        .into_iter()
        .map(|(relative, text)| ScannedSource::new(relative, &text))
        .collect()
}

/// The source at `relative`, or a panic naming the missing file.
fn source<'a>(sources: &'a [ScannedSource], relative: &Path) -> &'a ScannedSource {
    sources
        .iter()
        .find(|source| source.relative == relative)
        .unwrap_or_else(|| panic!("missing source {} under src/", relative.display()))
}

/// Marks attribute lines and doc-comment lines.
fn attribute_and_doc_flags(lines: &[String]) -> (Vec<bool>, Vec<bool>) {
    let mut attribute = vec![false; lines.len()];
    let mut doc = vec![false; lines.len()];
    let mut open = 0i32;

    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        let starts_attribute = trimmed.starts_with("#[");

        if open > 0 || starts_attribute {
            attribute[index] = true;
            open += bracket_delta(&sanitized(line));
            open = open.max(0);
        }

        // Only a doc comment, or a `#[doc = "..."]` attribute with text,
        // documents an item; `#[doc(hidden)]` and its kin do not.
        if (trimmed.starts_with("///") && !trimmed.starts_with("////"))
            || trimmed.starts_with("#[doc =")
        {
            doc[index] = true;
        }
    }

    (attribute, doc)
}

/// Marks every line of a `#[cfg(test)]` module.
fn test_module_flags(lines: &[String]) -> Vec<bool> {
    let mut flags = vec![false; lines.len()];
    let mut index = 0;

    while index < lines.len() {
        // Spacing is normalised, and a same-line `#[cfg(test)] mod` counts.
        let compact: String = lines[index].split_whitespace().collect();
        let attribute = "#[cfg(test)]";

        if compact.starts_with(attribute) {
            let same_line = compact
                .strip_prefix(attribute)
                .is_some_and(|rest| rest.starts_with("mod"));
            let start = if same_line {
                Some(index)
            } else {
                (index + 1..lines.len())
                    .find(|&next| !lines[next].trim().is_empty())
                    .filter(|&next| lines[next].trim_start().starts_with("mod "))
            };

            if let Some(start) = start {
                let end = block_end(lines, start);

                for flag in &mut flags[index..=end] {
                    *flag = true;
                }

                index = end + 1;
                continue;
            }
        }

        index += 1;
    }

    flags
}

/// The line index of the `}` that closes the block starting at `start`.
fn block_end(lines: &[String], start: usize) -> usize {
    let mut depth = 0i32;

    for (index, line) in lines.iter().enumerate().skip(start) {
        for byte in sanitized(line).bytes() {
            match byte {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth <= 0 {
                        return index;
                    }
                }
                _ => {}
            }
        }
    }

    lines.len().saturating_sub(1)
}

/// Removes a trailing line comment from `line`, and its string contents too
/// unless `keep_strings` is set.
fn scan_line(line: &str, keep_strings: bool) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut output = String::with_capacity(line.len());
    let mut index = 0;

    while index < chars.len() {
        let ch = chars[index];

        if ch == '\''
            && let Some(end) = char_literal_end(&chars, index)
        {
            if keep_strings {
                output.extend(&chars[index..end]);
            }

            index = end;
            continue;
        }

        if ch == '"' {
            if keep_strings {
                output.push('"');
            }

            index += 1;
            let mut escaped = false;

            while index < chars.len() {
                let next = chars[index];
                index += 1;

                if keep_strings {
                    output.push(next);
                }

                let done = if escaped {
                    escaped = false;
                    false
                } else if next == '\\' {
                    escaped = true;
                    false
                } else {
                    next == '"'
                };

                if done {
                    break;
                }
            }

            continue;
        }

        if ch == 'r'
            && let Some(hashes) = raw_string_hashes(&chars, index)
        {
            let start = index;
            index += 1 + hashes + 1;

            while index < chars.len() {
                if chars[index] == '"' {
                    let mut look = index + 1;
                    let mut count = 0;

                    while count < hashes && chars.get(look) == Some(&'#') {
                        count += 1;
                        look += 1;
                    }

                    if count == hashes {
                        index = look;
                        break;
                    }
                }

                index += 1;
            }

            if keep_strings {
                output.extend(&chars[start..index]);
            }

            continue;
        }

        if ch == '/' && chars.get(index + 1) == Some(&'/') {
            break;
        }

        output.push(ch);
        index += 1;
    }

    output
}

/// The index just after the char literal starting at `start`, if it is one.
///
/// A lifetime or a label (`'a`, `'static`, `'outer:`) has no closing quote
/// after one character, so it is not a char literal.
fn char_literal_end(chars: &[char], start: usize) -> Option<usize> {
    if chars.get(start) != Some(&'\'') {
        return None;
    }

    let mut index = start + 1;

    if chars.get(index) == Some(&'\\') {
        index += 1;

        if chars.get(index) == Some(&'u') {
            index += 1;

            while index < chars.len() && chars[index] != '}' {
                index += 1;
            }
        }

        index += 1;
    } else {
        index += 1;
    }

    (chars.get(index) == Some(&'\'')).then_some(index + 1)
}

/// The hash count when a raw string starts at `start`, if it does.
fn raw_string_hashes(chars: &[char], start: usize) -> Option<usize> {
    if chars.get(start) != Some(&'r') {
        return None;
    }

    let mut index = start + 1;
    let mut hashes = 0;

    while chars.get(index) == Some(&'#') {
        hashes += 1;
        index += 1;
    }

    (chars.get(index) == Some(&'"')).then_some(hashes)
}

/// `line` without its string contents or trailing comment.
fn sanitized(line: &str) -> String {
    scan_line(line, false)
}

/// `line` without a trailing comment, leaving string contents intact.
fn without_line_comment(line: &str) -> String {
    scan_line(line, true)
}

/// `[` minus `]` on a sanitized line.
fn bracket_delta(line: &str) -> i32 {
    line.bytes().fold(0, |delta, byte| match byte {
        b'[' => delta + 1,
        b']' => delta - 1,
        _ => delta,
    })
}

/// The leading identifier of `rest`, if it has one.
fn identifier(rest: &str) -> Option<String> {
    let end = rest
        .find(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
        .unwrap_or(rest.len());

    if end == 0 {
        return None;
    }

    Some(rest[..end].to_owned())
}

/// The kind and name of a `pub` declaration line, if `trimmed` is one.
fn parse_public_item(trimmed: &str) -> Option<(ItemKind, String)> {
    let mut rest = trimmed.strip_prefix("pub ")?;

    // Modifiers come before the item keyword, in any order.
    while let Some(stripped) = rest
        .strip_prefix("unsafe ")
        .or_else(|| rest.strip_prefix("async "))
    {
        rest = stripped;
    }

    // An `extern "ABI"` or bare `extern` function.
    if let Some(after_extern) = rest.strip_prefix("extern ") {
        rest = after_extern;

        if let Some(quoted) = rest.strip_prefix('"') {
            let end = quoted.find('"')?;
            rest = quoted[end + 1..].trim_start();
        }
    }

    if let Some(after_const) = rest.strip_prefix("const ") {
        let qualified = after_const.strip_prefix("unsafe ").unwrap_or(after_const);

        if let Some(after_fn) = qualified.strip_prefix("fn ") {
            return Some((ItemKind::Fn, identifier(after_fn)?));
        }

        return Some((ItemKind::Const, identifier(after_const)?));
    }

    for (prefix, kind) in [
        ("fn ", ItemKind::Fn),
        ("struct ", ItemKind::Struct),
        ("enum ", ItemKind::Enum),
        ("type ", ItemKind::Type),
        ("mod ", ItemKind::Mod),
        ("trait ", ItemKind::Trait),
        ("union ", ItemKind::Union),
        ("static ", ItemKind::Static),
    ] {
        if let Some(rest) = rest.strip_prefix(prefix) {
            return Some((kind, identifier(rest)?));
        }
    }

    None
}

/// Every public declaration in `source`, outside test modules.
fn pub_items(source: &ScannedSource) -> Vec<Item> {
    let mut items = Vec::new();

    for (index, line) in source.production_lines() {
        let trimmed = line.trim_start();

        if let Some((kind, name)) = parse_public_item(trimmed) {
            let kind = if kind == ItemKind::Fn
                && source.attributes_above(index).contains("#[component]")
            {
                ItemKind::Component
            } else {
                kind
            };

            items.push(Item {
                kind,
                name,
                line: index,
            });
        }
    }

    items
}

/// Every field of a `*Props` struct in `source`.
fn props_fields(source: &ScannedSource) -> Vec<Field> {
    let mut fields = Vec::new();
    let mut index = 0;

    while index < source.lines.len() {
        if source.test[index] {
            index += 1;
            continue;
        }

        let trimmed = source.lines[index].trim_start();
        let Some(rest) = trimmed.strip_prefix("pub struct ") else {
            index += 1;
            continue;
        };
        let Some(struct_name) = identifier(rest) else {
            index += 1;
            continue;
        };

        if !struct_name.ends_with("Props") || !trimmed.contains('{') {
            index += 1;
            continue;
        }

        let mut cursor = index + 1;

        while cursor < source.lines.len() {
            let line = source.lines[cursor].trim_start();

            if line.starts_with('}') {
                break;
            }

            if !source.test[cursor]
                && let Some(rest) = line.strip_prefix("pub ")
                && let Some((name, ty)) = parse_field(rest)
            {
                fields.push(Field {
                    struct_name: struct_name.clone(),
                    name,
                    ty,
                    line: cursor,
                });
            }

            cursor += 1;
        }

        index = cursor;
    }

    fields
}

/// The name and type of a `name: Type,` field body.
fn parse_field(rest: &str) -> Option<(String, String)> {
    let name = identifier(rest)?;
    let remainder = &rest[name.len()..];
    let ty = remainder.strip_prefix(':')?.trim();
    let ty = ty.strip_suffix(',').unwrap_or(ty).trim();

    Some((name, ty.to_owned()))
}

/// `ty` trimmed, with every run of whitespace collapsed to one space.
///
/// A type reflowed across lines then snapshots as the same words instead of
/// as a formatting accident.
fn normalize_type(ty: &str) -> String {
    ty.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The declaration starting at `start`, joined across wrapped lines until its
/// terminating comma, as `(text, last line consumed)`.
fn joined_declaration(source: &ScannedSource, start: usize, end: usize) -> (String, usize) {
    let mut text = without_line_comment(&source.lines[start]);
    let mut cursor = start;

    while !declaration_is_complete(&text) && cursor + 1 < end {
        cursor += 1;

        text.push(' ');
        text.push_str(without_line_comment(&source.lines[cursor]).trim());
    }

    (text, cursor)
}

/// Whether `text` ends at a field's terminating comma with every bracket
/// closed, so a wrapped type is read whole rather than line by line.
fn declaration_is_complete(text: &str) -> bool {
    if !text.trim_end().ends_with(',') {
        return false;
    }

    // The `>` of `=>` (a patch field) and of `->` (a function type) is not a
    // generic close, so blank those arrows out before counting. Field types
    // carry no shift or comparison operators, so every remaining `<`/`>` is a
    // generic bracket.
    let code = sanitized(text).replace("=>", " ").replace("->", " ");
    let mut angle = 0i32;
    let mut paren = 0i32;
    let mut bracket = 0i32;
    let mut brace = 0i32;

    for byte in code.bytes() {
        match byte {
            b'<' => angle += 1,
            b'>' => angle -= 1,
            b'(' => paren += 1,
            b')' => paren -= 1,
            b'[' => bracket += 1,
            b']' => bracket -= 1,
            b'{' => brace += 1,
            b'}' => brace -= 1,
            _ => {}
        }
    }

    angle == 0 && paren == 0 && bracket == 0 && brace == 0
}

/// Every `pub` field of a `JsObject` struct in `source`.
///
/// The derive writes the struct's JS shape from these fields, so a rename or
/// a type change is a TSX-facing change even though the struct's own line in
/// the snapshot does not move.
fn tsx_struct_fields(source: &ScannedSource) -> Vec<Field> {
    let mut fields = Vec::new();

    for item in pub_items(source) {
        if item.kind != ItemKind::Struct {
            continue;
        }

        if !contains_identifier(&source.attributes_above(item.line), "JsObject") {
            continue;
        }

        // A tuple struct has no named fields to pin.
        if !sanitized(&source.lines[item.line]).contains('{') {
            continue;
        }

        let end = block_end(&source.lines, item.line);
        let mut cursor = item.line + 1;

        while cursor < end {
            if source.test[cursor] || !source.lines[cursor].trim_start().starts_with("pub ") {
                cursor += 1;
                continue;
            }

            let (declaration, last) = joined_declaration(source, cursor, end);

            if let Some(rest) = declaration.trim_start().strip_prefix("pub ")
                && let Some((name, ty)) = parse_field(rest)
            {
                fields.push(Field {
                    struct_name: item.name.clone(),
                    name,
                    ty,
                    line: cursor,
                });
            }

            cursor = last + 1;
        }
    }

    fields
}

/// The name and type of a `name: "jsName" => Type,` patch field body.
///
/// The JS key is skipped rather than leaked into the type: the snapshot pins
/// the Rust field the macro generates (`pub name: Type`), not the key.
fn parse_patch_field(trimmed: &str) -> Option<(String, String)> {
    let name = identifier(trimmed)?;
    let rest = trimmed[name.len()..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let rest = &rest[rest.find('"')? + 1..];
    let ty = rest.trim_start().strip_prefix("=>")?.trim();
    let ty = ty.strip_suffix(',').unwrap_or(ty).trim();

    Some((name, ty.to_owned()))
}

/// The struct a `patch_object!` block starting at `start` declares.
fn patch_object_struct_name(source: &ScannedSource, start: usize, end: usize) -> Option<String> {
    (start + 1..end).find_map(|cursor| {
        if source.test[cursor] {
            return None;
        }

        source.lines[cursor]
            .trim_start()
            .strip_prefix("pub struct ")
            .and_then(identifier)
    })
}

/// Every field declared inside a `patch_object!` block in `source`.
///
/// The macro generates a `pub` field per entry, so these are pinned exactly
/// like the fields of a `JsObject` struct even though they never carry the
/// derive.
fn patch_object_fields(source: &ScannedSource) -> Vec<Field> {
    let mut fields = Vec::new();
    let mut index = 0;

    while index < source.lines.len() {
        let code = sanitized(&source.lines[index]);

        if source.test[index] || !contains_identifier(&code, "patch_object!") {
            index += 1;
            continue;
        }

        let end = block_end(&source.lines, index);

        let Some(struct_name) = patch_object_struct_name(source, index, end) else {
            index = end + 1;
            continue;
        };

        let mut cursor = index + 1;

        while cursor < end {
            if source.test[cursor] {
                cursor += 1;
                continue;
            }

            // Only a line that already parses as a patch field may join the
            // lines after it; a doc line must not swallow the field below.
            let first = without_line_comment(&source.lines[cursor]);

            if parse_patch_field(first.trim()).is_none() {
                cursor += 1;
                continue;
            }

            let (declaration, last) = joined_declaration(source, cursor, end);

            if let Some((name, ty)) = parse_patch_field(declaration.trim()) {
                fields.push(Field {
                    struct_name: struct_name.clone(),
                    name,
                    ty,
                    line: cursor,
                });
            }

            cursor = last + 1;
        }

        index = end + 1;
    }

    fields
}

/// Every TSX-facing field in `source`: the `pub` fields of its `JsObject`
/// structs and of its `patch_object!` structs.
///
/// Component `*Props` structs stay out on purpose: the props rules cover
/// their fields, while this snapshot pins the wire shape the derives generate.
fn tsx_facing_fields(source: &ScannedSource) -> Vec<Field> {
    let mut fields = tsx_struct_fields(source);

    fields.extend(patch_object_fields(source));
    fields
}

/// Whether `name` has no uppercase letters.
fn is_snake_case(name: &str) -> bool {
    !name.chars().any(char::is_uppercase)
}

/// Whether `token` looks like lowerCamelCase.
fn is_lower_camel(token: &str) -> bool {
    let mut chars = token.chars();
    let Some(first) = chars.next() else {
        return false;
    };

    first.is_ascii_lowercase() && chars.any(|ch| ch.is_ascii_uppercase())
}

/// The first lowerCamelCase token in sanitized `code`.
fn first_lower_camel_token(code: &str) -> Option<String> {
    let mut token = String::new();

    for ch in code.chars().chain(std::iter::once(' ')) {
        if ch.is_alphanumeric() || ch == '_' {
            token.push(ch);
        } else {
            if is_lower_camel(&token) {
                return Some(token);
            }

            token.clear();
        }
    }

    None
}

/// The first color literal in comment-free `code`, if any.
fn color_literal(code: &str) -> Option<String> {
    let lower = code.to_ascii_lowercase();

    // A function name counts only at an identifier boundary, so `srgb(` and
    // `argb(` do not trip the CSS-function checks.
    for needle in ["rgb(", "rgba(", "hsl(", "hsla(", "oklch("] {
        let mut rest = lower.as_str();
        let mut offset = 0;

        while let Some(index) = rest.find(needle) {
            let start = offset + index;
            let before = code[..start].chars().next_back();

            if !before.is_some_and(is_identifier_char) {
                return Some(code[start..start + needle.len()].to_owned());
            }

            offset = start + 1;
            rest = &lower[start + 1..];
        }
    }

    for needle in ["color::parse", "from_hex"] {
        let mut rest = lower.as_str();
        let mut offset = 0;

        while let Some(index) = rest.find(needle) {
            let start = offset + index;
            let before = code[..start].chars().next_back();
            let after = code[start + needle.len()..].chars().next();

            if !before.is_some_and(is_identifier_char) && !after.is_some_and(is_identifier_char) {
                return Some(code[start..start + needle.len()].to_owned());
            }

            offset = start + 1;
            rest = &lower[start + 1..];
        }
    }

    for (index, _) in code.match_indices('#') {
        let digits = code[index + 1..]
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .count();
        let after = code[index + 1 + digits..].chars().next();
        let bounded = after.is_none_or(|ch| !is_identifier_char(ch));

        if bounded && matches!(digits, 3 | 4 | 6 | 8) {
            return Some(code[index..index + 1 + digits].to_owned());
        }
    }

    // An integer color literal: `0xFF0000`, `0xff_00_00`.
    for (index, _) in lower.match_indices("0x") {
        let before = lower[..index].chars().next_back();

        if before.is_some_and(is_identifier_char) {
            continue;
        }

        let digits: String = lower[index + 2..]
            .chars()
            .take_while(|ch| ch.is_ascii_hexdigit() || *ch == '_')
            .filter(|ch| *ch != '_')
            .collect();

        // Six or eight digits is a color; shorter numbers read as values.
        if matches!(digits.len(), 6 | 8) {
            return Some(lower[index..index + 2 + digits.len()].to_owned());
        }
    }

    None
}

/// The name of a variant declaration such as `Move(MoveEvent),`.
fn variant_name(trimmed: &str) -> Option<String> {
    let first = trimmed.chars().next()?;

    if !first.is_ascii_uppercase() {
        return None;
    }

    let name = identifier(trimmed)?;
    let rest = trimmed[name.len()..].trim_start();

    if rest.starts_with('(') || rest.starts_with('{') || rest.starts_with(',') {
        Some(name)
    } else {
        None
    }
}

/// The variant a line at an enum's own level declares, if it declares one.
///
/// `variant_name` covers the tuple, struct, and comma-terminated shapes. The
/// fallback covers a unit variant that omits its trailing comma (the last
/// variant) or carries a discriminant (`Variant = 1`).
fn enum_variant_at(trimmed: &str) -> Option<String> {
    if let Some(name) = variant_name(trimmed) {
        return Some(name);
    }

    let name = identifier(trimmed)?;

    if !name
        .chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_uppercase())
    {
        return None;
    }

    let rest = trimmed[name.len()..].trim_start();

    if rest.is_empty() || rest.starts_with('=') {
        Some(name)
    } else {
        None
    }
}

/// Every variant of every public enum in `source`, as `(enum, variant)` pairs.
///
/// Only lines at the enum's own level count: the fields of a struct variant
/// and the payload lines of a wrapped tuple variant sit deeper and are not
/// variants of their own. Payloads are ignored, so a payload change alone
/// does not move the snapshot.
fn public_enum_variants(source: &ScannedSource) -> Vec<(String, String)> {
    let mut variants = Vec::new();

    for item in pub_items(source) {
        if item.kind != ItemKind::Enum {
            continue;
        }

        let end = block_end(&source.lines, item.line);
        let mut brace_depth = 0i32;
        let mut paren_depth = 0i32;

        for cursor in item.line..=end {
            if cursor > item.line
                && !source.test[cursor]
                && brace_depth == 1
                && paren_depth == 0
                && let Some(name) =
                    enum_variant_at(without_line_comment(&source.lines[cursor]).trim_start())
            {
                variants.push((item.name.clone(), name));
            }

            for byte in sanitized(&source.lines[cursor]).bytes() {
                match byte {
                    b'{' => brace_depth += 1,
                    b'}' => brace_depth -= 1,
                    b'(' => paren_depth += 1,
                    b')' => paren_depth -= 1,
                    _ => {}
                }
            }

            brace_depth = brace_depth.max(0);
            paren_depth = paren_depth.max(0);
        }
    }

    variants
}

#[test]
fn wrapped_field_types_join_into_one_declaration() {
    let source = ScannedSource::new(
        PathBuf::from("src/x.rs"),
        "#[derive(JsObject)]\npub struct Wrapped {\n    pub value: Vec<\n        Option<String>,\n    >,\n}\n",
    );

    let fields = tsx_struct_fields(&source);

    assert_eq!(fields.len(), 1, "the wrapped field is one field");
    assert_eq!(normalize_type(&fields[0].ty), "Vec< Option<String>, >");
}

#[test]
fn enum_variants_ignore_struct_variant_fields() {
    let source = ScannedSource::new(
        PathBuf::from("src/x.rs"),
        "pub enum Shape {\n    Rect(Rect),\n    Corners { min: Rect, max: Rect },\n    Tagged = 1,\n    Legacy // retired\n}\n",
    );

    let variants: Vec<String> = public_enum_variants(&source)
        .into_iter()
        .map(|(_, variant)| variant)
        .collect();

    assert_eq!(variants, ["Rect", "Corners", "Tagged", "Legacy"]);
}

#[test]
fn patch_fields_pin_the_rust_name_not_the_js_key() {
    assert_eq!(
        parse_patch_field("z_index: \"zIndex\" => PatchField<i32>,"),
        Some(("z_index".to_owned(), "PatchField<i32>".to_owned())),
    );
}

/// Whether `text` contains `name` as a whole identifier.
fn contains_identifier(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(index, _)| {
        let before = text[..index].chars().next_back();
        let after = text[index + name.len()..].chars().next();

        !before.is_some_and(is_identifier_char) && !after.is_some_and(is_identifier_char)
    })
}

/// Whether `ch` can be part of a Rust identifier.
fn is_identifier_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// The registry builder's body from `src/lib.rs`.
fn registry_body(source: &ScannedSource) -> String {
    for (index, line) in source.production_lines() {
        let trimmed = line.trim_start();

        if trimmed.starts_with("fn native(")
            && source.attributes_above(index).contains("#[native_module")
        {
            let end = block_end(&source.lines, index);

            return source.lines[index..=end].join("\n");
        }
    }

    panic!(
        "{}: no `#[native_module]` registry builder found",
        source.relative.display()
    );
}

/// Every root `pub use` entry in `src/lib.rs`.
fn root_reexports(source: &ScannedSource) -> Vec<Reexport> {
    let mut statements = Vec::new();
    let mut current: Option<String> = None;

    for (_, line) in source.production_lines() {
        // A trailing comment must not become part of a statement.
        let code = scan_line(line, true);
        let trimmed = code.trim();

        if let Some(buffer) = &mut current {
            buffer.push(' ');
            buffer.push_str(trimmed);

            if trimmed.contains(';') {
                statements.push(buffer.clone());
                current = None;
            }

            continue;
        }

        if trimmed.starts_with("pub use ") {
            if trimmed.contains(';') {
                statements.push(trimmed.to_owned());
            } else {
                current = Some(trimmed.to_owned());
            }
        }
    }

    statements
        .into_iter()
        .flat_map(|statement| parse_reexport(&statement))
        .collect()
}

/// The module and exported names of one `pub use` statement.
fn parse_reexport(statement: &str) -> Vec<Reexport> {
    let body = statement.strip_prefix("pub use ").unwrap_or(statement);
    let body = body.trim_end_matches(';').trim();
    let mut exports = Vec::new();

    if let Some(open) = body.find('{') {
        let module = body[..open].trim().trim_end_matches("::");
        let inner = body[open + 1..].trim_end_matches('}').trim();

        for entry in inner.split(',') {
            let entry = entry.trim();

            if entry.is_empty() {
                continue;
            }

            let name = entry
                .split_once(" as ")
                .map_or(entry, |(_, alias)| alias)
                .trim();

            exports.push(Reexport {
                module: module.to_owned(),
                name: name.to_owned(),
            });
        }
    } else if let Some(separator) = body.rfind("::") {
        exports.push(Reexport {
            module: body[..separator].to_owned(),
            name: body[separator + 2..].trim().to_owned(),
        });
    }

    exports
}

/// Public declarations of every source, keyed by file and then by name.
fn declarations(sources: &[ScannedSource]) -> BTreeMap<PathBuf, BTreeMap<String, ItemKind>> {
    let mut all = BTreeMap::new();

    for source in sources {
        let mut file_items = BTreeMap::new();

        for item in pub_items(source) {
            file_items.entry(item.name).or_insert(item.kind);
        }

        all.insert(source.relative.clone(), file_items);
    }

    all
}

/// The `snake_case` builder a `#[component]` named `name` emits.
fn builder_name(name: &str) -> String {
    let mut builder = String::new();

    for (index, ch) in name.chars().enumerate() {
        if ch.is_uppercase() {
            if index > 0 {
                builder.push('_');
            }

            builder.extend(ch.to_lowercase());
        } else {
            builder.push(ch);
        }
    }

    builder
}

/// Every builder name the crate's components emit.
fn component_builders(
    declarations: &BTreeMap<PathBuf, BTreeMap<String, ItemKind>>,
) -> BTreeSet<String> {
    declarations
        .values()
        .flat_map(|items| items.iter())
        .filter(|(_, kind)| **kind == ItemKind::Component)
        .map(|(name, _)| builder_name(name))
        .collect()
}

/// The kind of a root re-export, looked up in its declaring module.
fn reexport_kind(
    reexport: &Reexport,
    declarations: &BTreeMap<PathBuf, BTreeMap<String, ItemKind>>,
) -> ItemKind {
    let module_path = format!("src/{}.rs", reexport.module.replace("::", "/"));

    if let Some(kind) = declarations
        .get(Path::new(&module_path))
        .and_then(|items| items.get(&reexport.name))
    {
        return *kind;
    }

    // A `#[component]` also emits a snake_case builder in its module; the
    // builder has no declaration line of its own, so verify the name against
    // the component list instead of trusting every lowercase re-export.
    if component_builders(declarations).contains(&reexport.name) {
        return ItemKind::Fn;
    }

    declarations
        .values()
        .find_map(|items| items.get(&reexport.name).copied())
        .unwrap_or_else(|| {
            panic!(
                "root re-export `{}` from `{}` has no declaration under src/",
                reexport.name, reexport.module
            )
        })
}

/// The crate's public surface, sorted: the item lines of the root export
/// surface, plus one `field` line per TSX-facing field and one `variant` line
/// per public enum variant.
fn public_surface() -> BTreeSet<String> {
    let sources = scanned_sources();
    let lib = source(&sources, Path::new("src/lib.rs"));
    let declarations = declarations(&sources);
    let mut surface = BTreeSet::new();

    for item in pub_items(lib) {
        // Only the `stats` module is exempt from the default surface: it
        // exists only with `--features stats`, so listing it would read
        // as default API. Any other feature-gated module must be
        // allowlisted here deliberately, so new gated API fails loudly
        // instead of hiding. Assumes one single-condition
        // `#[cfg(feature = "...")]` directly above the `pub mod`
        // (attributes contiguous, no doc line between); anything else
        // shows up in the snapshot and gets reviewed by hand.
        let feature_gated =
            item.name == "stats" && lib.attributes_above(item.line).contains("cfg(feature");

        if item.kind == ItemKind::Mod && !feature_gated {
            surface.insert(format!("{} {}", item.kind.label(), item.name));
        }
    }

    for reexport in root_reexports(lib) {
        let kind = reexport_kind(&reexport, &declarations);

        surface.insert(format!("{} {}", kind.label(), reexport.name));
    }

    // The field and variant lines pin what an item line cannot: renaming a
    // field, changing its type, or renaming a variant leaves every item line
    // above untouched, so without these lines such a change passes unnoticed.
    for source in &sources {
        for field in tsx_facing_fields(source) {
            surface.insert(format!(
                "field {}.{}: {}",
                field.struct_name,
                field.name,
                normalize_type(&field.ty),
            ));
        }

        for (enum_name, variant) in public_enum_variants(source) {
            surface.insert(format!("variant {enum_name}.{variant}"));
        }
    }

    surface
}

/// The snapshot file's contents for `surface`.
fn snapshot_text(surface: &BTreeSet<String>) -> String {
    let mut text = String::new();

    text.push_str("# nsh-flow public surface: one item per line, sorted.\n");
    text.push_str(
        "# `field` lines pin the `pub` fields of `JsObject` structs and `patch_object!` structs; `variant` lines pin a public enum's variants (payload ignored).\n",
    );
    text.push_str(
        "# While the crate is 0.1.x this list only grows: append items, never remove them.\n# Removals are limited to the reviewed list in `ALIGNMENT_REMOVALS`.\n",
    );
    text.push_str("# Regenerate with `NSH_FLOW_BLESS=1 cargo test --test api`.\n");

    for item in surface {
        text.push_str(item);
        text.push('\n');
    }

    text
}

/// The snapshot's item lines, or the reason it cannot be read.
fn read_snapshot(path: &Path) -> Result<Vec<String>, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;

    Ok(text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect())
}

/// The root names the reviewed breaking changes intentionally remove.
///
/// The snapshot normally only grows; this branch renames every component to
/// `NshFlow*`, drops the `Flow` prefix from the non-component API, unifies
/// the value types and removes the legacy `apply*` helpers. Regenerating the
/// snapshot may remove exactly these names and nothing else.
const ALIGNMENT_REMOVALS: &[&str] = &[
    // The reviewed `feat/alignment` renames.
    "component Attribution",
    "component EdgeLabelRenderer",
    "component EdgeToolbar",
    "component FlowBackground",
    "component FlowControls",
    "component FlowView",
    "component Handle",
    "component MiniMap",
    "component NodeResizeControl",
    "component NodeResizer",
    "component NodeToolbar",
    "component Panel",
    "component ViewportPortal",
    // `ConnectionLineKind` is now a type alias of `EdgeKind`.
    "enum ConnectionLineKind",
    "enum FlowViewEvent",
    // The deferred breaking follow-ups, approved by the user: the public
    // enums become aliases of the upstream types, so their TSX names go.
    "enum ToolbarAlign",
    "fn apply_edge_changes",
    "fn apply_node_changes",
    "fn flow_background",
    "fn flow_controls",
    "fn flow_view",
    "fn mini_map",
    "fn node_resize_control",
    "fn node_resizer",
    "struct AttributionProps",
    "struct EdgeToolbarProps",
    "struct FlowBackgroundProps",
    "struct FlowConnection",
    "struct FlowController",
    "struct FlowControllerConfig",
    "struct FlowControlsProps",
    "struct FlowDeletion",
    "struct FlowEdge",
    "struct FlowEdgeRender",
    "struct FlowGeometry",
    "struct FlowNode",
    "struct FlowNodeRender",
    "struct FlowPoint",
    "struct FlowRect",
    "struct FlowSize",
    "struct FlowSnapshot",
    "struct FlowViewProps",
    "struct FlowViewport",
    "struct HandleProps",
    "struct MiniMapProps",
    "struct NodeResizeControlProps",
    "struct NodeResizerProps",
    "struct NodeToolbarProps",
    "struct PanelProps",
    "trait FlowData",
    // `LiveGesture` is removed: per-frame reports ride `NodeDrag`/`Move`,
    // and live geometry is unconditional, so the sample event has no
    // consumer left.
    "field LiveGestureEvent.delta: Point",
    "field LiveGestureEvent.point: Point",
    "struct LiveGestureEvent",
    "variant NshFlowViewEvent.LiveGesture",
    // The view-level resize trio is removed: resize reports ride the
    // resizer spec handlers (`onResizeStart`/`onResize`/`onResizeEnd`),
    // which are now the only resize channel.
    "variant NshFlowViewEvent.NodeResize",
    "variant NshFlowViewEvent.NodeResizeEnd",
    "variant NshFlowViewEvent.NodeResizeStart",
];

/// The snapshot path from `CARGO_MANIFEST_DIR`.
fn snapshot_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/api-surface.txt")
}

#[test]
fn component_modules_have_files_and_registry_entries() {
    let sources = scanned_sources();
    let modules = source(&sources, Path::new("src/components/mod.rs"));
    let lib = source(&sources, Path::new("src/lib.rs"));
    let registry = registry_body(lib);
    let mut modules_seen = 0;
    let mut components_seen = 0;
    let mut failures = Vec::new();

    for item in pub_items(modules) {
        if item.kind != ItemKind::Mod {
            continue;
        }

        modules_seen += 1;

        let file = PathBuf::from(format!("src/components/{}.rs", item.name));
        let folder_entry = PathBuf::from(format!("src/components/{}/mod.rs", item.name));

        if !sources
            .iter()
            .any(|source| source.relative == file || source.relative == folder_entry)
        {
            failures.push(format!(
                "{}:{}: `pub mod {};` has no {} or {}",
                modules.relative.display(),
                item.line + 1,
                item.name,
                file.display(),
                folder_entry.display(),
            ));
        }
    }

    for source in sources
        .iter()
        .filter(|source| source.relative.starts_with(Path::new("src/components")))
    {
        for item in pub_items(source) {
            if item.kind != ItemKind::Component {
                continue;
            }

            components_seen += 1;

            if !contains_identifier(&registry, &item.name) {
                failures.push(format!(
                    "{}:{}: component `{}` is not registered in {}",
                    source.relative.display(),
                    item.line + 1,
                    item.name,
                    lib.relative.display(),
                ));
            }
        }
    }

    assert!(modules_seen > 0, "no component modules found");
    assert!(components_seen > 0, "no components found");
    assert!(
        failures.is_empty(),
        "component coverage:\n{}",
        failures.join("\n"),
    );
}

#[test]
fn components_and_their_public_types_are_exported_at_the_root() {
    let sources = scanned_sources();
    let lib = source(&sources, Path::new("src/lib.rs"));
    let exports: BTreeSet<String> = root_reexports(lib)
        .into_iter()
        .map(|reexport| reexport.name)
        .collect();
    let mut exports_needed = 0;
    let mut failures = Vec::new();

    for source in sources
        .iter()
        .filter(|source| source.relative.starts_with(Path::new("src/components")))
    {
        for item in pub_items(source) {
            let needs_export = match item.kind {
                ItemKind::Component | ItemKind::Enum => true,
                ItemKind::Struct => item.name.ends_with("Props"),
                _ => false,
            };

            if !needs_export {
                continue;
            }

            exports_needed += 1;

            if !exports.contains(&item.name) {
                failures.push(format!(
                    "{}:{}: `{}` is not re-exported from {}",
                    source.relative.display(),
                    item.line + 1,
                    item.name,
                    lib.relative.display(),
                ));
            }
        }
    }

    assert!(exports_needed > 0, "no components, Props, or enums found");
    assert!(
        failures.is_empty(),
        "root exports:\n{}",
        failures.join("\n"),
    );
}

#[test]
fn public_items_have_doc_comments() {
    let sources = scanned_sources();
    let mut items_seen = 0;
    let mut failures = Vec::new();

    for source in &sources {
        if source
            .production_lines()
            .any(|(_, line)| sanitized(line).contains("allow(missing_docs)"))
        {
            failures.push(format!(
                "{}: `#[allow(missing_docs)]` is not allowed",
                source.relative.display(),
            ));
        }

        for item in pub_items(source) {
            items_seen += 1;

            if !source.has_doc_above(item.line) {
                failures.push(format!(
                    "{}:{}: pub {} `{}` has no doc comment",
                    source.relative.display(),
                    item.line + 1,
                    item.kind.label(),
                    item.name,
                ));
            }
        }
    }

    assert!(items_seen > 0, "no public items found");
    assert!(failures.is_empty(), "docs:\n{}", failures.join("\n"));
}

#[test]
fn public_names_are_snake_case() {
    let sources = scanned_sources();
    let mut names_seen = 0;
    let mut failures = Vec::new();

    assert!(!sources.is_empty(), "no sources found");

    for source in &sources {
        for field in props_fields(source) {
            names_seen += 1;

            if !is_snake_case(&field.name) {
                failures.push(format!(
                    "{}:{}: `{}::{}` is not snake_case",
                    source.relative.display(),
                    field.line + 1,
                    field.struct_name,
                    field.name,
                ));
            }
        }

        for item in pub_items(source) {
            names_seen += 1;

            // A component is named in UpperCamelCase by the framework's
            // convention; the snake_case builder it emits is the function.
            if item.kind == ItemKind::Fn && !is_snake_case(&item.name) {
                failures.push(format!(
                    "{}:{}: public fn `{}` is not snake_case",
                    source.relative.display(),
                    item.line + 1,
                    item.name,
                ));
            }
        }

        for (index, line) in source.lines.iter().enumerate() {
            if let Some(token) = first_lower_camel_token(&sanitized(line)) {
                failures.push(format!(
                    "{}:{}: camelCase identifier `{token}`",
                    source.relative.display(),
                    index + 1,
                ));
            }
        }
    }

    assert!(names_seen > 0, "no names found");
    assert!(failures.is_empty(), "naming:\n{}", failures.join("\n"));
}

#[test]
fn public_enums_are_non_exhaustive() {
    let sources = scanned_sources();
    let mut enums_seen = 0;
    let mut failures = Vec::new();

    for source in &sources {
        for item in pub_items(source) {
            if item.kind != ItemKind::Enum {
                continue;
            }

            enums_seen += 1;

            if !source
                .attributes_above(item.line)
                .contains("non_exhaustive")
            {
                failures.push(format!(
                    "{}:{}: enum `{}` is not `#[non_exhaustive]`",
                    source.relative.display(),
                    item.line + 1,
                    item.name,
                ));
            }
        }
    }

    assert!(enums_seen > 0, "no public enums found");
    assert!(failures.is_empty(), "enums:\n{}", failures.join("\n"));
}

#[test]
fn source_uses_theme_tokens_instead_of_color_literals() {
    let sources = scanned_sources();
    let mut failures = Vec::new();

    assert!(!sources.is_empty(), "no sources found");

    for source in &sources {
        for (index, line) in source.lines.iter().enumerate() {
            let code = without_line_comment(line);

            if let Some(literal) = color_literal(&code) {
                failures.push(format!(
                    "{}:{}: color literal `{literal}`; read a theme token instead",
                    source.relative.display(),
                    index + 1,
                ));
            }
        }
    }

    assert!(
        failures.is_empty(),
        "color literals:\n{}",
        failures.join("\n"),
    );
}

#[test]
fn canvas_event_variants_document_their_arguments() {
    let sources = scanned_sources();
    let source = source(&sources, Path::new("src/components/flow_view.rs"));
    let event = pub_items(source)
        .into_iter()
        .find(|item| item.kind == ItemKind::Enum && item.name == "NshFlowViewEvent")
        .unwrap_or_else(|| {
            panic!(
                "{}: `NshFlowViewEvent` enum not found",
                source.relative.display()
            )
        });
    let end = block_end(&source.lines, event.line);
    let mut variants = 0;
    let mut failures = Vec::new();

    for index in event.line + 1..end {
        if source.test[index] {
            continue;
        }

        let trimmed = source.lines[index].trim_start();

        if trimmed.is_empty() || trimmed.starts_with("//") || source.attribute[index] {
            continue;
        }

        let Some(name) = variant_name(trimmed) else {
            continue;
        };

        variants += 1;

        if !source.has_doc_above(index) {
            failures.push(format!(
                "{}:{}: variant `{}` has no doc comment",
                source.relative.display(),
                index + 1,
                name,
            ));
        }

        if !source.has_args_above(index) {
            failures.push(format!(
                "{}:{}: variant `{}` has no `#[args(...)]` attribute",
                source.relative.display(),
                index + 1,
                name,
            ));
        }
    }

    assert!(variants > 0, "no `NshFlowViewEvent` variants found");
    assert!(failures.is_empty(), "events:\n{}", failures.join("\n"));
}

#[test]
fn props_fields_are_defaulted_or_documented_required() {
    let sources = scanned_sources();
    let mut fields_seen = 0;
    let mut failures = Vec::new();

    for source in &sources {
        for field in props_fields(source) {
            fields_seen += 1;

            if !field_has_default(source, &field) {
                failures.push(format!(
                    "{}:{}: `{}::{}` has no `#[prop(default...)]`, is not optional, and is not documented as required",
                    source.relative.display(),
                    field.line + 1,
                    field.struct_name,
                    field.name,
                ));
            }
        }
    }

    assert!(fields_seen > 0, "no `*Props` fields found");
    assert!(failures.is_empty(), "props:\n{}", failures.join("\n"));
}

/// Whether `field` defaults or documents itself as required.
fn field_has_default(source: &ScannedSource, field: &Field) -> bool {
    if source
        .attributes_above(field.line)
        .contains("#[prop(default")
    {
        return true;
    }

    if field.ty.contains("Option<") {
        return true;
    }

    if contains_identifier(&field.ty, "Children") {
        return true;
    }

    // The convention is a doc comment whose last sentence is "Required": a
    // negation ("Not required.") and a different verb ("Requires") do not
    // pass, so the marker cannot be produced by accident.
    let doc = source.doc_text_above(field.line);
    doc.split(['.', '!', '?', ';'])
        .map(str::trim)
        .rfind(|sentence| !sentence.is_empty())
        .is_some_and(|sentence| sentence.eq_ignore_ascii_case("required"))
}

/// How many surface lines a failure message shows per section: a large
/// rename can drift hundreds of lines, and the CI log should stay readable.
const SHOWN_SURFACE_LINES: usize = 30;

#[test]
fn public_surface_matches_the_snapshot() {
    let path = snapshot_path();
    let surface = public_surface();

    assert!(!surface.is_empty(), "the public surface is empty");

    if env::var("NSH_FLOW_BLESS").is_ok_and(|value| value == "1") {
        // The list only grows while the crate is 0.1.x, except for the
        // renames this branch reviews below: a removal outside that list is a
        // breaking change, not a refresh.
        if let Ok(previous) = read_snapshot(&path) {
            let previous: BTreeSet<String> = previous.into_iter().collect();
            let removed: Vec<&String> = previous.difference(&surface).collect();
            let unexpected: Vec<&&String> = removed
                .iter()
                .filter(|item| !ALIGNMENT_REMOVALS.contains(&item.as_str()))
                .collect();

            assert!(
                unexpected.is_empty(),
                "{}: regenerating would remove items outside the reviewed removal list: {unexpected:?}\nadd each removal to `ALIGNMENT_REMOVALS` or keep the name",
                path.display(),
            );
        }

        fs::write(&path, snapshot_text(&surface))
            .unwrap_or_else(|error| panic!("cannot write {}: {error}", path.display()));

        return;
    }

    let lines = read_snapshot(&path).unwrap_or_else(|error| {
        panic!("{error}\n\nGenerate the snapshot with `NSH_FLOW_BLESS=1 cargo test --test api`.")
    });
    let mut sorted = lines.clone();
    sorted.sort();
    sorted.dedup();

    assert_eq!(
        sorted,
        lines,
        "{}: items must be unique and sorted",
        path.display(),
    );

    let snapshot: BTreeSet<String> = lines.into_iter().collect();
    let missing: Vec<&String> = surface.difference(&snapshot).collect();
    let unexpected: Vec<&String> = snapshot.difference(&surface).collect();

    if missing.is_empty() && unexpected.is_empty() {
        return;
    }

    let mut message = format!("{}: the public surface is out of date.\n", path.display());

    if !missing.is_empty() {
        message.push_str("\nmissing from the snapshot:\n");

        for item in missing.iter().take(SHOWN_SURFACE_LINES) {
            message.push_str("  + ");
            message.push_str(item);
            message.push('\n');
        }

        if missing.len() > SHOWN_SURFACE_LINES {
            message.push_str("  ... and ");
            message.push_str(&(missing.len() - SHOWN_SURFACE_LINES).to_string());
            message.push_str(" more\n");
        }
    }

    if !unexpected.is_empty() {
        message.push_str("\nno longer exported:\n");

        for item in unexpected.iter().take(SHOWN_SURFACE_LINES) {
            message.push_str("  - ");
            message.push_str(item);
            message.push('\n');
        }

        if unexpected.len() > SHOWN_SURFACE_LINES {
            message.push_str("  ... and ");
            message.push_str(&(unexpected.len() - SHOWN_SURFACE_LINES).to_string());
            message.push_str(" more\n");
        }
    }

    message.push_str(
        "\nWhile the crate is 0.1.x the list only grows. Regenerate it with `NSH_FLOW_BLESS=1 cargo test --test api`.\n",
    );

    panic!("{message}");
}

#[test]
fn sources_use_no_block_comments() {
    // The scanners lex line comments, strings and char literals; a block
    // comment would corrupt their brace counting, so the sources keep to
    // `//` lines and this test says so before a scanner misreads one.
    let sources = scanned_sources();
    let mut offenders = Vec::new();

    for source in &sources {
        for (index, line) in source.lines.iter().enumerate() {
            if sanitized(line).contains("/*") {
                offenders.push(format!("{}:{}", source.relative.display(), index + 1));
            }
        }
    }

    assert!(
        offenders.is_empty(),
        "block comments are not supported by these scans; use `//` lines instead: {offenders:?}",
    );
}
