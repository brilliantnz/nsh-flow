# Contributing to nsh-flow

## Purpose

`nsh-flow` is a Rust library that provides a flow/graph canvas for Native
Shell (NSH) apps. One Rust implementation is consumed from both TSX and Rust,
and the library exposes components and a controller for graph state.

Two TSX consumers live in this repository.

- `examples/flow-studio-tsx/` is the demo app, a real workflow studio built on
  the public surface.
- `examples/flow-studio-rs/` is its pure-Rust mirror: the same studio written
  as a Rust NSH app, kept feature-for-feature in sync with the TSX demo.
- `tests/app/` is the test harness, where every component and interaction is
  exercised headlessly, doubling as the TSX test suite.

This guide covers what you need to make a change, verify it locally, and open a
pull request that can be reviewed and merged.

## Prerequisites

- **Rust 1.100.1**, pinned in `rust-toolchain.toml` along with the `clippy` and
  `rustfmt` components. Running `rustup show` from the repository root installs
  and selects the pinned toolchain.
- **A C toolchain.** The engine links a C dependency. Ubuntu CI installs
  `clang` and `libclang-dev`, so install the equivalent for your platform
  before building.
- **Node 24 and pnpm 12** for the formatting check. `package.json` declares
  `node >= 24` and `pnpm@12.26.0`, and `pnpm-lock.yaml` is committed.
- **The `nsh` CLI, 0.11.x**, to build, type-check, and test the TSX apps and
  their native module. `tests/app/nsh.json` declares `nsh-flow` as a path
  dependency on `../..`, so the CLI always builds the library from this checkout.

## Getting started

- Fork and clone the repository, then create a branch for one focused concern.
- Install JavaScript tooling with `pnpm install --frozen-lockfile`.
- Run `cargo test` once to warm the Rust build cache.
- Set `CARGO_TARGET_DIR` to this repository's `target/` directory in every
  shell where you run plain `cargo` or `nsh`. The `nsh` CLI ignores
  `.cargo/config.toml`, so this is the only way the two tools share a cache.
  The pnpm scripts below do it for you through `scripts/nsh.mjs`: they also
  prepend the NSH and cargo install directories to `PATH`, so neither the
  export nor a `cd` into the app directory is needed for `nsh` commands.
- Never delete `target/`. The first build compiles the engine and takes minutes
  at full CPU, while warm builds take seconds.
- Formatting is automatic. Fix Rust formatting with `cargo fmt` and TSX or JSON
  formatting with `pnpm fmt` before committing.

## Before you open a PR

CI runs on Ubuntu and checks Rust formatting, compilation, lints, and tests with
the lockfile, plus JavaScript dependency installation and formatting. Run the
same commands locally, then add the native and TSX checks that CI cannot do.
Every command below must pass before a PR is ready for review.

```sh
# From the repository root. The pnpm nsh scripts set CARGO_TARGET_DIR and find
# the nsh binary, so only plain cargo commands need the export.
export CARGO_TARGET_DIR="$(pwd)/target"

pnpm install --frozen-lockfile
pnpm fmt:check

cargo fmt --all --check
cargo check --all-targets --locked
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked

# TSX checks run through the wrapper, which points at tests/app for you.
pnpm tests:app check
pnpm tests:app test
pnpm tests:app test --target macos App.test.tsx    # native proof
pnpm tests:app test --target macos Visual.test.tsx # visual changes only
pnpm tests:app test --trace                       # gesture or per-frame changes only
```

Record the commands you actually ran and their outcomes in the PR, and mark
anything not run as "not run" with a short reason.

## Rust and API rules

- Do not use `unwrap()` in library code. Library code handles errors with
  `Result` and `Option` plus meaningful error types, because
  `clippy::unwrap_used` is enabled.
- Document every public item in English. `missing_docs` is enabled.
- Mark public enums `#[non_exhaustive]` so the surface can grow. The test suite
  enforces this.
- Do not put raw color literals in `src/`. Use theme roles or `nshf-*` tokens.
- Prefer readability to vertical compression. Leave blank lines between
  logically distinct operations, keep closely related statements together, and
  do not add blank lines mechanically after every statement.
- All Rust changes must pass rustfmt, and behavior changes need tests.

## TSX app and UI rules

These rules apply to both TSX apps. The demo app lives in
`examples/flow-studio-tsx/`. The test harness lives in `tests/app/`.

- Components run once and bindings follow signals. Do not rebuild the view tree
  inside a state update.
- Use semantic components and theme tokens rather than raw layout or color
  values.
- UI work requires accessible keyboard operation and light and dark visual
  proof. Attach before and after screenshots in both themes on each platform if
  possible.

### Demo app (`examples/flow-studio-tsx/`)

- Keep each region focused on one concern. `src/catalog.ts` defines the node
  vocabulary, `src/shell.tsx` lays out the studio, and `src/state.ts` holds
  shared state. The regions live in `src/canvas.tsx`, `src/inspector.tsx`,
  `src/palette.tsx`, `src/topbar.tsx`, and `src/wiretap.tsx`. Add a focused
  module or view instead of growing a catch-all screen.
- The shell keeps one canvas mounted in `src/canvas.tsx`. Put feature-specific
  canvas content there rather than mounting a second canvas elsewhere.
- `DESIGN.md` records the visual language, layout, and motion inventory. Update
  it when the design changes.
- Run it with `pnpm example:studio run`.
- `examples/flow-studio-rs/` mirrors the TSX studio 1:1 with TSX as the source
  of truth. Any change to either example MUST update the other and
  `examples/flow-studio-rs/PARITY.md` in the same change, then run
  `node scripts/check-example-parity.mjs` and both examples' check/test
  (`pnpm example:studio check|test` and `pnpm example:studio-rs check|test`).
  Intentional platform adaptations are recorded as `adapted` rows in
  PARITY.md — never silent divergence.
- Run the Rust example with `pnpm example:studio-rs run`. It is its own
  workspace, so the root cargo gates do not cover it: when you touch it, also
  run `cargo fmt --check`, `cargo check --all-targets`, and
  `cargo clippy --all-targets -- -D warnings` inside `examples/flow-studio-rs/`
  (CI runs fmt/clippy/check/test over the example's lib and tests with
  --no-default-features, since its platform deps need GTK 4.14 system
  libraries the Linux runner lacks — plus the
  parity script; full `nsh check|test` runs locally).

### Test app (`tests/app/`)

- It is a harness, not a demo. Each test file targets one area, such as
  `Controller.test.tsx` for controller behavior, `Events.test.tsx` for
  interaction events, `Api.test.tsx` for the public surface, and
  `Visual.test.tsx` for visual baselines.
- Keep the TSX tests (`App.test.tsx`, `Controller.test.tsx`,
  `Uncontrolled.test.tsx`, `Events.test.tsx`, `Api.test.tsx`, and
  `Visual.test.tsx`) in sync with behavior changes.
- Add or extend a test when a public component, prop, event, or edge case
  changes.
- Run it through the pnpm wrapper from the repository root — no `cd`, no
  manual `PATH`/`CARGO_TARGET_DIR` exports (`scripts/nsh.mjs` handles both):
  `pnpm tests:app check` type-checks, `pnpm tests:app test` runs the full
  suite, and arguments pass straight through to `nsh`
  (`pnpm tests:app test Controller.test.tsx`,
  `pnpm tests:app test --filter reconnect`,
  `pnpm tests:app test --target macos Visual.test.tsx`). The subcommand comes
  first, mirroring the CLI; a `--` separator before flags also works.
  `pnpm tests:app run App.tsx --target macos` (or the `pnpm app:run` alias)
  opens an entry interactively, and `pnpm app:check` / `pnpm app:test` are
  the baked-subcommand aliases. Example apps follow the same pattern:
  `pnpm example:studio check|test|run` — add one `example:<name>` script per
  app in `package.json` and the wrapper does the rest. `pnpm nsh <args>` runs
  the CLI from the root when no app directory is implied.

## Tests and performance evidence

- `tests/api-surface.txt` is the snapshot of the public surface. While the
  crate is pre-1.0 the surface only grows, apart from reviewed and documented
  removals. Append names and never remove or change them casually.
- To add exports, regenerate the snapshot deliberately with
  `NSH_FLOW_BLESS=1 cargo test --test api` and review the diff. Do not bless an
  accidental change just to make a test pass.
- A breaking API change needs a maintainer decision before you implement it.
- For gesture handling, Canvas painting, or anything per-frame, include
  same-machine before and after numbers from `pnpm tests:app test --trace`, the
  delta, and what was measured. Otherwise write "Not applicable."
- Intended platforms are macOS, Linux, Windows, and web for desktop, with
  phones later. CI runs only on Ubuntu, so run platform-specific proof locally
  and report it in the PR.

## Commits and pull requests

- Use Conventional Commits for commit messages and PR titles.
- Keep each branch and PR focused on one concern.
- Fill every section of `.github/PULL_REQUEST_TEMPLATE.md`, including
  compatibility, verification, performance, screenshots, and scope.
- Open PRs as draft. Mark one ready only when all checks and review are clean.
- Do not force-push or squash while iterating on a PR.

## Releases

Releases are automated but maintainer-driven, nothing publishes on its own.

One active NSH line at a time (no dual-line shims before 1.0). The floor
never rises silently in a patch release, and an NSH minor bump forces an
nsh-flow minor bump. Rust follows `rust-version` in `Cargo.toml`.
`node scripts/check-compat.mjs` keeps the README compatibility table in
sync with `Cargo.toml` and CI.

## Licensing and attribution

- The crate is MIT licensed. See `LICENSE`.
- `LICENSE-NOTICE.md` records third-party acknowledgments. No third-party
  source files are shipped in this repository.
- If you add a dependency or port behavior from another project, preserve
  attribution and update `LICENSE-NOTICE.md` accordingly.
