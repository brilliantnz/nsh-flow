#!/usr/bin/env node
// Run the NSH CLI for one app directory, without shell setup.
//
// Usage (through pnpm, see package.json):
//   node scripts/nsh.mjs <app-dir> <nsh args...>
//
// The wrapper resolves the repository root from this file's location (never
// from the caller's cwd or a hardcoded path), points CARGO_TARGET_DIR at the
// shared root target/ unless the caller already set it, and prepends the NSH
// install directories to PATH. That makes the pnpm scripts work identically
// on macOS, Linux, and Windows with no manual `export` or `cd` first.
import { spawn } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const [appDir, ...args] = process.argv.slice(2);

// pnpm/npm forward a literal `--` separator to scripts when the caller writes
// `pnpm tests:app test -- --filter x`. Drop it in the two separator positions
// (before the subcommand, or right after it) so both spellings reach nsh
// identically; a later `--` (e.g. tsc args for `nsh check`) is preserved.
if (args[0] === '--') args.shift();
if (args[1] === '--') args.splice(1, 1);

if (!appDir) {
  console.error('usage: node scripts/nsh.mjs <app-dir> <nsh args...>');
  process.exit(2);
}

const env = { ...process.env };

// One shared build directory for cargo and every nsh-spawned build. Respect
// an explicit override; the nsh CLI pins its builds to this variable.
env.CARGO_TARGET_DIR ??= path.join(root, 'target');

// A Rust-root app (nsh.json "rust") on the pinned nsh 0.12.0 CLI: its debug
// `run` links the Rust dev dylib, whose re-exported upstream crates make rustc
// export trait impls it never compiled (undefined quickjs_jit_stdlib FromJs
// symbols on macOS). Newer nsh falls back to linking without the dylib on such
// errors; until the CLI pin carries that, run Rust-root apps without the dylib
// (the app is the same; a Rust edit relinks the whole program). An explicit
// NSH_DEV_DYLIB still wins, and this can go when the CLI pin does.
if (args[0] === 'run') {
  const manifestPath = path.join(root, appDir, 'nsh.json');
  if (existsSync(manifestPath)) {
    const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
    if (manifest.rust !== undefined) env.NSH_DEV_DYLIB ??= '0';
  }
}

// Find `nsh` (and cargo, which `nsh check` shells out to) even when the
// caller's PATH was never extended by hand. The NSH installer puts its
// binary in ~/.nsh/bin and links it into ~/.local/bin; rustup puts its
// proxies in ~/.cargo/bin.
const home = homedir();
const prepend = [
  path.join(home, '.nsh', 'bin'),
  path.join(home, '.local', 'bin'),
  path.join(home, '.cargo', 'bin'),
];
const currentPath = env.PATH ? env.PATH.split(path.delimiter) : [];
env.PATH = [...new Set([...prepend, ...currentPath])].join(path.delimiter);

const child = spawn('nsh', args, {
  cwd: path.resolve(root, appDir),
  env,
  stdio: 'inherit',
});

child.on('error', (error) => {
  if (error.code === 'ENOENT') {
    console.error(
      'error: `nsh` not found. Install NSH first: https://nsh.dev ' +
        '(unix: curl -fsSL https://nsh.dev/install.sh | sh)',
    );
    process.exit(127);
  }

  throw error;
});

child.on('exit', (code, signal) => {
  if (signal) {
    process.kill(process.pid, signal);
    return;
  }

  process.exit(code ?? 1);
});
