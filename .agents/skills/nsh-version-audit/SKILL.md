---
name: nsh-version-audit
description: 'Audit NSH release notes before upgrading: update NSH to latest or a target version, check breaking changes before a version bump, produce docs/UPDATE-NOTICE.md with per-tree impact, verification evidence, and an execution prompt for the follow-up update.'
---

# NSH Version Audit

You audit an NSH version upgrade before anyone performs it. You read every
upstream release in the range from this repo's current pin to the target,
compare each breaking change against every NSH-touching tree in the codebase,
verify empirically with real checks and tests, and write the result to
`docs/UPDATE-NOTICE.md` plus a copy-paste execution prompt for the agent that
will do the update afterwards.

Use this skill when the user asks to update NSH to the latest or to a target
version, to audit release notes before upgrading, to check breaking changes
before a version bump, or to produce an UPDATE-NOTICE.

Do NOT use this skill to fix the update itself — fixing is the execution
prompt's job (Step 8 hands it off). Do NOT use it for non-NSH dependency
bumps; those have no NSH release range to audit.

Resolve `references/` paths relative to this skill's directory, not the repo
root.

## Naming decisions

- **Report file: `docs/UPDATE-NOTICE.md`** (one living file per repo).
  UPDATE-NOTICE names its purpose — upstream release delta, codebase impact,
  required actions. `AUDIT.md` is generic and reserved for non-version
  audits.
- **Archive rule:** if an existing `docs/UPDATE-NOTICE.md` covers a different
  version range, first rename it to
  `docs/UPDATE-NOTICE-<from>-to-<to>.md` (e.g.
  `docs/UPDATE-NOTICE-0.8-to-0.9.md`), then write the new one. Never silently
  overwrite a different-range notice.
- **Branch:** `chore/update-version` (or `chore/update-nsh-<to>` if that
  pattern already exists in the repo — check `git branch -a` first).

## Inputs to establish first

Before any step, establish these three inputs:

- **Target version.** Default: latest stable from
  `gh release list --repo longbridge/nsh`. If the user named a version, use
  it. Record the exact tag (e.g. `v0.9.0`).
- **Audit trees.** Default: every NSH-touching tree discovered — the Rust
  crate `src/`, TSX apps `gallery/`, `examples/*-tsx/`. Discover them by
  listing `Cargo.toml` workspace members, `nsh.json` files, and `examples/`.
  Confirm or narrow with the user only if ambiguous (e.g. a tree is clearly
  archived or out of scope).
- **Deliverable.** Default: report only, no fixes. Do not fix code, bump
  versions, or commit unless the user explicitly asked.

## Step 1 — Branch and pin survey

1. Run `git status` FIRST. Note every pre-existing uncommitted change.
2. CARRY those changes onto the new branch. Never discard, revert, stash
   away, or hide user changes.
3. Create the branch (`chore/update-version` or the repo's
   `chore/update-nsh-<to>` pattern).
4. Record THREE pins separately — they often disagree, and the audit range
   starts from the lowest committed pin:
   - **(a) Committed pin:** `git show HEAD:Cargo.toml` plus `nsh.json` deps
     (`grep -rn '"nsh' --include=nsh.json .`, `nsh.lock` if present).
   - **(b) Working-tree pin:** `git diff` on the same files. A pre-existing
     uncommitted bump (e.g. `0.8 -> 0.9` in `Cargo.toml`/`Cargo.lock`) is
     reported as pre-existing, not made by the audit, and not committed.
   - **(c) Installed CLI:** `nsh --version` (e.g. `nsh 0.9.0 (24aaed6)`).
5. Put all three pins plus the branch name, audit date, and range statement
   in the report header table.

## Step 2 — Release-range discovery (the core step)

This is the core step. Never audit only the endpoints.

1. Enumerate versions:
   `gh release list --repo longbridge/nsh --limit 50`.
2. The range is EVERY release from the current pin (exclusive) to the target
   (inclusive). Example: pin `0.8.x` to latest `0.12.x` means fetching
   `0.8.1`, `0.9.0`, `0.10.x`, `0.11.x`, `0.12.x` — including every patch.
3. For each release in range, fetch full notes:
   `gh release view <tag> --repo longbridge/nsh --json tagName,publishedAt,url,body`.
4. Save bodies to a temp dir OUTSIDE the repo (e.g.
   `$TMPDIR/nsh-releases/`). Never write scratch release notes into the repo.
5. Per release, extract this taxonomy from the body:
   - Breaking changes.
   - Renames and migrations (old name, new name, PR number).
   - New APIs and features.
   - Behavior changes (defaults, rendering, formatting, platform semantics).
   - Stricter checks (bundler errors, class checker, test harness).
   - Performance and size claims (with numbers where given).
   - Fixes (grouped by platform area, one line each at most).
   - CLI and toolchain changes.
6. **Fast-path rule:** a patch release whose notes say "no new public API, no
   breaking changes" still gets recorded: one digest paragraph summarizing
   its fixes, marked "fixes only" in the cumulative list. Patches can hide
   behavior changes behind "fixes".
7. Produce a CUMULATIVE breaking and renames list for the whole range in one
   table (old, new, release/PR). Later releases may supersede earlier items
   (a rename renamed again, a flag removed after deprecation) — note each
   supersession explicitly so the execution agent migrates once, to the final
   spelling.

## Step 3 — Static codebase audit per tree

One read-only `code-explorer` subagent per tree, launched in parallel
(orchestrator pattern). You do not grep every tree yourself; you brief,
launch, and synthesize.

Brief each subagent with all of the following:

- The cumulative breaking list for its language side (Rust items for `src/`,
  TSX/bundler/class/test items for `gallery/` and `examples/*-tsx/`).
- Exact search terms: removed and renamed identifiers, struct literals that
  gained fields (exhaustive literals without `..Default::default()` break),
  platform classes (`ios:` and friends), test-harness patterns
  (`press(`, `dropFiles`, `wait(`, hidden-node assertions, Escape handling).
- Workaround vocabulary grep:
  `workaround|hack|TODO|fallback|manual|shim` — every hit is a candidate for
  the §5 workarounds table.
- The repo's own records in `docs/` to cross-check (whatever exists —
  divergence, backlog, capability, porting/checklist, or codebase notes;
  do not hardcode filenames, list the folder).
- The tree's version surface to map: `Cargo.toml`/`nsh.json`/`nsh.lock`,
  generated `.nsh/types` staleness (does it already contain the target's new
  symbols?), locked transitive deps.

Require from each subagent:

- Every claim cited as `file:line` (relative to repo root).
- Verdicts split into three buckets: **confirmed** (found in code),
  **searched-not-found** (grep terms listed, zero hits), and
  **uncertain-needs-run** (cannot decide statically — e.g. whether a class
  string trips the new checker, whether a press point is now "covered").
- Uncertain flags flow into Step 4; nothing uncertain is silently marked
  clean.

## Step 4 — Empirical verification (never skip; static audit under-detects)

Static audit under-detects. New test strictness (press-through-cover,
engine-panic-fails) and stricter bundler/class checks only show up in runs.
Always execute all of the following:

1. At the repo root, with `CARGO_TARGET_DIR` set to the ABSOLUTE repo
   `target/` path (warm cache; never delete `target/`):
   - `cargo check --all-targets`
   - `cargo test`
   - `cargo clippy --all-targets -- -D warnings`
   - `cargo fmt --all --check`
2. Per TSX app, in the app dir (same absolute `CARGO_TARGET_DIR` exported):
   - `nsh check`
   - `nsh test`
3. Record exact counts in the report's verification table, e.g. "71/71 PASS
   in 4m29s", "471 passed / 1 failed". Copy numbers from terminal output;
   never round or estimate.
4. Every "uncertain" flag from Step 3 must be resolved by these runs or
   explicitly carried into the report's uncertainties section (§9) with its
   `file:line` and why it stays open.

## Step 5 — Re-validate documented tooling workarounds

Build and toolchain workarounds rot. Re-validate each one against the target
version instead of copying the old guidance forward.

1. List the build/toolchain workarounds documented in `AGENTS.md` and `docs/`
   (canonical example: exporting `CARGO_TARGET_DIR` so `nsh` shares the root
   `target/`, because the `nsh` CLI was documented as ignoring
   `.cargo/config.toml`).
2. Check the target-version CLI source at the release tag:
   - `gh search code "<symbol>" --repo longbridge/nsh` to find the
     implementation (e.g. `target_dir`, `CARGO_TARGET_DIR`).
   - `gh api repos/longbridge/nsh/contents/<path>?ref=<tag>` with the raw
     accept header to read the exact lines. Look for env pinning vs `cargo
     metadata` target resolution vs config-file handling. Cite file paths
     and line numbers at the tag.
3. Then PROVE it empirically with the installed binary:
   - Make a temporary config or env change (e.g. add a temporary
     `.cargo/config.toml`, unset `CARGO_TARGET_DIR`).
   - Run the cheapest real command (`nsh check` in one TSX app).
   - Observe where artifacts land (created dirs, sizes, mtimes — e.g. a new
     `gallery/target/` vs reuse of root `target/`).
   - REMOVE all test artifacts afterwards and restore the prior state
     (delete temp configs and created target dirs; root `target/` is never
     deleted).
4. Verdict format per workaround: **still-required**, **obsolete**, or
   **partially-obsolete**, with source lines plus empirical evidence.
5. Write the replacement wording for `AGENTS.md` as a recommendation in the
   report. Do not edit `AGENTS.md` unless asked.

## Step 6 — Write the report

1. Copy the `references/report-template.md` structure exactly (same headings,
   same order).
2. Write `docs/UPDATE-NOTICE.md` at the repo root `docs/` directory. Apply
   the archive rule first if an existing notice covers a different range.
3. Fill every section from Steps 2–5 evidence only. No invented citations,
   no placeholder citations, no guessed numbers. Every number matches a run
   output; every `file:line` was observed.
4. Suggested fix directions in §4 are marked as suggestions, not
   implementations — the audit does not implement them.

## Step 7 — Self-review pass

Before presenting anything, re-verify the report:

1. Re-grep every citation used in §3–§5. Fix or drop any citation whose line
   drifted.
2. Remove ALL placeholders (`TODO`, `TBD`, `<fill>`, `{{...}}`, `???`). None
   survive in the report body (the execution-prompt appendix keeps its
   template only if unfilled — normally you fill it; see Step 8).
3. Confirm release-range coverage: one digest subsection per release in
   range, plus the cumulative migration table and cumulative breaking list.
   A release with no subsection means the range was skipped — go back to
   Step 2.
4. Confirm the verification table numbers match terminal outputs exactly
   (command strings, pass/fail counts, durations).

## Step 8 — Generate the execution prompt (always end with this)

1. Fill every `{{placeholder}}` in
   `references/execution-prompt-template.md` (branch, range, report path, P0
   list, trees, gates).
2. Append the filled prompt to the report as its final appendix.
3. AND present it to the user in a fenced code block in your final message,
   preceded by exactly one line:
   `Copy-paste this to the agent that will execute the update:`

## Guardrails

- **Report-only by default.** Do not fix code, bump versions, or
  commit/push unless the user explicitly asked. A pre-existing working-tree
  bump, if any, is reported (Step 1), not hidden and not committed.
- **Never edit upstream sources** if the repo mirrors them locally; they
  are read-only truth. Record shipped differences and missing features in
  the repo's relevant docs (see Step 3) — post-update work, noted in the
  report, not done here. Never commit the generated report
  (`docs/UPDATE-NOTICE.md` / `docs/AUDIT.md`) or other local-only docs.
- **Never delete `target/`.** Always use an absolute `CARGO_TARGET_DIR`.
  Prefer cheap checks (`cargo check`, `nsh check`) while iterating; run full
  `nsh test` per app for evidence; `nsh test --target macos` only for native
  proof.
- **English everywhere** in the report: code comments, prose, tables. No
  internal process markers in the report or the branch.

## Final message format

Your final message after the audit follows this order:

1. Verdict per tree (one line each: clean / affected + what).
2. Confirmed failures, each with `file:line` and the error text.
3. Workaround verdicts (still-required / obsolete / partially-obsolete, one
   line each).
4. Report path (`docs/UPDATE-NOTICE.md`, plus archive path if the rule
   fired).
5. The filled execution prompt in a fenced code block, introduced by the
   Step 8 line.
