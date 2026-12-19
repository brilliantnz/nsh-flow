#!/usr/bin/env bash
# Regenerate the lockfiles of the example apps and the test app after the
# root crate version changes.
#
# The root crate is a path dependency of each of these apps, so each app's
# lockfile records the root version. release-plz bumps the root Cargo.toml
# and Cargo.lock only: it knows nothing about these separate workspaces, and
# CI builds the Rust example with --locked, so a stale lockfile fails the
# Release PR. The release workflow runs this script on the Release PR
# branch; run it by hand after any local root version change as well.
#
# Idempotent: when every lockfile already matches the root version, it
# leaves them untouched.
set -euo pipefail

# Resolve the repository root from this script's location, never from the
# caller's working directory.
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

# Rust example: its own workspace, so refresh only the path dependency entry
# and keep every registry dependency pinned.
cargo update -w --manifest-path examples/flow-studio-rs/Cargo.toml

# TSX example and test app: `nsh check` rewrites each app's nsh.lock from
# the path dependency it resolves.
node scripts/nsh.mjs examples/flow-studio-tsx check
node scripts/nsh.mjs tests/app check
