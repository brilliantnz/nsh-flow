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
