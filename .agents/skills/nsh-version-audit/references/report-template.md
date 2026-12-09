# NSH {{from}} → {{to}} update notice — {{repo}}

| Fact | Value |
|---|---|
| Release | Link each release in range: [nsh vX.Y.Z](https://github.com/longbridge/nsh/releases/tag/vX.Y.Z), published YYYY-MM-DD (one row or one bullet per release; include PR counts where the notes give them) |
| Scope since {{from}} | N PRs / M contributors across the range (note which patches were "fixes only") |
| Compare range | https://github.com/longbridge/nsh/compare/v{{from}}...v{{to}} |
| Local CLI | `nsh --version` output (e.g. `nsh 0.9.0 (24aaed6)`) |
| This repo's pin | Committed pin (HEAD:Cargo.toml, nsh.json) vs working-tree pin (`git diff`) — state pre-existing bumps explicitly |
| Audit date | YYYY-MM-DD |
| Branch | `chore/update-version` (or `chore/update-nsh-<to>`) |

## 1. What NSH changes in {{from}} → {{to}} (release digest)

One subsection per release in range (e.g. `### 1.x v0.9.0 digest`). Each
gives: theme paragraph, migration-relevant items, new APIs, behavior changes,
perf/size numbers, fixes summary. Patches with "no new public API, no
breaking changes" still get one paragraph and are marked "fixes only".

### 1.x The {{from}}→{{to}} migration table

| {{from}} | {{to}} | Notes (release + PR#) |
|---|---|---|
| Old name / flag / behavior | New name / replacement | e.g. Rust (#4252) |
<!-- One row per rename, removal, flag retirement, CLI swap. Later releases may supersede earlier rows — note supersessions here. -->

### 1.x Cumulative breaking-change list

Full-detail bullets for the whole range: renames, removals, shape changes
(struct fields, enum variants, `non_exhaustive`), stricter bundler/class/test
checks, async-ification, behavior changes, feature-gated items (e.g. WebP).
Cite PR numbers from the notes.

### 1.x New APIs

Bullets grouped by area (motion, styling/text, lists, components, runtime,
CLI/packaging, testing, accessibility, i18n). Cite PR numbers.

### 1.x Performance/size

Headline numbers first (before → after, host config, PR#), then category
one-liners. Copy numbers from the notes; never invent.

### 1.x Fixes

One line per fix group, by platform area (desktop, mobile, IME/editing, web,
Linux, runtime). Keep tight; this section just proves the range was read.

## 2. Verdict summary

| Tree | Breaking usages found | Confirmed failures | Checks run |
|---|---|---|---|
| `src/` (Rust lib) | e.g. 0 — no removed/renamed API used anywhere | e.g. 1 (`cargo test`: 471 passed / 1 failed — §4 P0) | `cargo check --all-targets` PASS; `cargo test` N/M |
| `gallery/` (TSX app) | e.g. 0 — no removed/renamed API used | e.g. 0 — `nsh check` PASS, `nsh test` 71/71 PASS | `nsh check`, `nsh test` (duration) |
| `examples/<name>-tsx/` (TSX app) | … | … | … |

Headline paragraph: total removed/renamed usages, total confirmed failures,
which suites are green under the target version.

## 3. Breaking-change impact per tree

For each §1 cumulative item, per tree: verdict + evidence citation.

- **<Item name> (<old> → <new>, #PR):** `<tree>/` clean / flagged-then-resolved / affected — evidence: `file:line` citations, grep terms with zero hits where clean, run output where resolved.
<!-- Repeat per item. "Resolved" means a run proved it (cite §7). Anything still open moves to §9. -->

Version-surface notes: `Cargo.toml` pins, `nsh.json` deps, `nsh.lock`
contents, `.nsh/types` staleness, transitive lock pins.

## 4. Required fixes before this branch can land

- **P0 (confirmed breaks):** one bullet per confirmed failure — failing
  command, pass/fail counts, test name + `file:line`, exact error text,
  upstream PR that introduced the strictness. Suggested fix directions marked
  as suggestions only (not implemented).
- **Finish-the-bump checklist:** commit the pin bump (ask user before
  committing per repo rules); re-run the full gate after fixes
  (`cargo fmt`/`clippy`/`cargo test` + `pnpm fmt:check`); `nsh.lock` or
  `Cargo.lock` notes; CLI-wording notes (`nsh update` vs `nsh upgrade` if the
  range renames them and the repo invokes them).

## 5. Workarounds in this codebase: retired, eased, or unchanged by {{to}}

One subsection per tree. Table per tree:

| Workaround (`file:line`) | {{to}} item | Verdict |
|---|---|---|
| Manual X (`path:line`) vs upstream Y | Upstream item + PR# | RETIRED / EASED / UNCHANGED / OPPORTUNITY / PARTIALLY-AFFECTED + one-line reason |

Then: capability-requests status vs the target (the repo's capability
records in `docs/` if it keeps them — section-by-section: CLOSED / STILL
PARTIAL / STILL OPEN, with source checks).

## 6. New-API adoption opportunities (ranked)

- **`src/`:** ranked bullets — API, what it replaces or enables,
  `file:line` of the call site; N/A items (no usage in tree) listed last.
- **`gallery/`:** same.
- **`examples/<name>-tsx/`:** same.

Rank by value/effort. Mark speculative fits as uncertain (needs spike).

## 7. Verification evidence (runs actually executed for this audit, YYYY-MM-DD, CLI + crate versions)

| Check | Result |
|---|---|
| `cargo check --all-targets` (root, `CARGO_TARGET_DIR=<repo>/target`) | PASS/FAIL + trailing output line |
| `cargo test` (root) | N passed, M failed — §4 P0 names |
| clippy / fmt | `cargo clippy --all-targets -- -D warnings` result; `cargo fmt --all --check` exit + diff note |
| <app> `nsh check` | PASS/FAIL + trailing output line |
| <app> `nsh test` | N/N PASS in duration |
| Uncertainties resolved by these runs | Which Step 3 flags the runs closed |

Every number matches terminal output exactly.

## 8. Toolchain workaround re-validation ({{question}}, e.g. does {{to}} still need CARGO_TARGET_DIR?) — {{VERDICT}}

- The workaround: one paragraph (what, where exported, why it exists).
- Source evidence (target tag): file paths + line numbers, env-vs-config behavior, what wins.
- Empirical evidence (installed binary, date): temp change made, cheapest real command run, where artifacts landed (dirs, sizes, mtimes), cleanup done (artifacts removed, prior state restored, root `target/` never deleted).
- Guidance: keep / drop / change the workaround; recommended AGENTS.md wording as a recommendation (not edited here).

## 9. Remaining uncertainties / not verified

Bullets, each with `file:line` and what would resolve it (spike, native run,
missing baselines, no upstream evidence either way). Nothing uncertain is
silently marked clean elsewhere.

## Appendix: execution prompt

Paste the filled Step 8 execution prompt here (fenced, ready to copy).
