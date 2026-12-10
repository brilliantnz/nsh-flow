## Summary

<!-- Explain the user-visible or developer-facing change and why it is needed. -->

## Changes

<!-- List the important implementation details. Keep this focused on what reviewers need to understand. -->

-

## Compatibility

<!-- Within 0.1.x the public API only grows: state whether this PR adds, renames, or changes any export, prop, event, method, part, slot, or token. A breaking change needs a maintainer decision. Otherwise write "Additive only." -->

- Public API:
- Platforms affected (macOS, Linux, Windows, web):
- Visual impact (tokens changed, screenshots attached):

## Verification

<!-- List commands actually run and their outcomes. Mark anything not run as not run, with a short reason. Built with CARGO_TARGET_DIR set to the repo target/. -->

- [ ] `cargo fmt --check`
- [ ] `cargo clippy --all-targets -- -D warnings`
- [ ] `cargo test`
- [ ] `nsh check` (tests/app)
- [ ] `nsh test` (tests/app)
- [ ] `nsh test --target macos` (only for native/visual changes)
- Manual checks:

## Performance

<!-- Required when changing gesture handling, Canvas painting, or anything per-frame. Include same-machine before/after numbers (nsh test --trace), the delta, and what was measured. Otherwise write "Not applicable." -->

Not applicable.

## Screenshots or recordings

<!-- For UI changes, add before/after screenshots in light and dark (macOS + web). Otherwise write "Not applicable." -->

Not applicable.

## Scope

<!-- Note meaningful exclusions or follow-up work. If none, write "None." -->

- Not included:

## Checklist

- [ ] The PR title follows Conventional Commits.
- [ ] Tests cover behavior changed by this PR.
- [ ] No color literals in `src/` (theme tokens only).
