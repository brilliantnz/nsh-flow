#!/usr/bin/env node
// Check that the Flow Studio TSX/RS parity table is honest and current.
//
// Usage: node scripts/check-example-parity.mjs
//
// The TSX studio is the source of truth (examples/flow-studio-rs/PARITY.md).
// This dependency-free check fails when:
//   - a file a row's TSX or RS cell references does not exist,
//   - a status cell is empty or outside {ported, adapted},
//   - a file under examples/flow-studio-tsx (excluding generated .nsh/,
//     node_modules/ and the shots/ captures) is referenced by no row, or
//   - a source file under examples/flow-studio-rs/src or tests, or one of
//     its root project files, is referenced by no row.
// Only the TSX and RS columns are scanned for references, so prose in the
// Feature or Status cells can never satisfy (or break) the coverage rules.
// It prints one line per problem and exits 1; clean trees exit 0 apart
// from a one-line summary.
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const parityPath = path.join(root, 'examples/flow-studio-rs/PARITY.md');
const tsxRoot = path.join(root, 'examples/flow-studio-tsx');
const rsRoot = path.join(root, 'examples/flow-studio-rs');

const problems = [];

if (!existsSync(parityPath)) {
  console.error(`error: parity table not found: ${path.relative(root, parityPath)}`);
  process.exit(1);
}

const lines = readFileSync(parityPath, 'utf8').split('\n');

// Every table row: split on unescaped pipes (the table uses none escaped).
const rows = [];
for (const line of lines) {
  const trimmed = line.trim();
  if (!trimmed.startsWith('|')) continue;
  const cells = trimmed
    .split('|')
    .slice(1, -1)
    .map((cell) => cell.trim());
  if (cells.length < 4) continue;
  if (cells.every((cell) => /^:?-{2,}:?$/.test(cell))) continue; // separator
  if (cells[0].toLowerCase() === 'feature') continue; // header
  rows.push(cells);
}

if (rows.length === 0) {
  problems.push('PARITY.md has no feature rows');
}

const referenced = new Set();
const pathPattern = /examples\/flow-studio-(?:tsx|rs)\/[^\s|`,()[\]]+/g;

for (const [index, cells] of rows.entries()) {
  const status = (cells[3] ?? '').trim().toLowerCase();

  if (status !== 'ported' && status !== 'adapted') {
    problems.push(
      `row ${index + 1} (${cells[0] ?? '?'}): status cell must be "ported" or "adapted", got "${cells[3] ?? ''}"`,
    );
  }

  // References count only in the TSX (cells[1]) and RS (cells[2]) columns.
  for (const cell of [cells[1] ?? '', cells[2] ?? '']) {
    for (const match of cell.matchAll(pathPattern)) {
      const referencedPath = match[0].replace(/[.:;]+$/, '');
      referenced.add(referencedPath);

      if (!existsSync(path.join(root, referencedPath))) {
        problems.push(
          `row ${index + 1} (${cells[0]}): referenced file is missing: ${referencedPath}`,
        );
      }
    }
  }
}

function filesUnder(dir, skip = new Set()) {
  const found = [];

  for (const entry of readdirSync(dir)) {
    const full = path.join(dir, entry);
    const relative = path.relative(root, full).split(path.sep).join('/');

    if (skip.has(entry) || skip.has(relative)) continue;

    if (statSync(full).isDirectory()) {
      found.push(...filesUnder(full, skip));
    } else {
      found.push(relative);
    }
  }

  return found;
}

// Every TSX file must be referenced — generated caches, installed
// packages and the screenshot baselines are not source the table tracks.
// (.gitignore rides along: ignores live at the repo root, not in a row.)
const requiredTsx = filesUnder(tsxRoot, new Set(['.nsh', 'node_modules', 'shots', '.gitignore']));

for (const source of requiredTsx) {
  if (!referenced.has(source)) {
    problems.push(`TSX file is referenced by no parity row: ${source}`);
  }
}

// Every RS source file must be referenced too, so a new module cannot land
// unrecorded. The walk covers src/, tests/ and the named root files; the
// allowlist below is the whole of the exceptions: Cargo.lock is generated
// by the build (its input, Cargo.toml, is referenced), PARITY.md is this
// table itself, and shots/ holds generated captures like the TSX side.
const RS_ALLOWLIST = new Set([
  'examples/flow-studio-rs/Cargo.lock',
  'examples/flow-studio-rs/PARITY.md',
]);
const requiredRs = [
  ...filesUnder(path.join(rsRoot, 'src')),
  ...filesUnder(path.join(rsRoot, 'tests')),
  'examples/flow-studio-rs/Visual.test.tsx',
  'examples/flow-studio-rs/theme.json',
  'examples/flow-studio-rs/nsh.json',
  'examples/flow-studio-rs/DESIGN.md',
  'examples/flow-studio-rs/tsconfig.json',
  'examples/flow-studio-rs/Cargo.toml',
].filter((file) => !RS_ALLOWLIST.has(file));

for (const source of requiredRs) {
  if (!referenced.has(source)) {
    problems.push(`RS file is referenced by no parity row: ${source}`);
  }
}

if (problems.length > 0) {
  for (const problem of problems) {
    console.error(`error: ${problem}`);
  }
  process.exit(1);
}

console.log(
  `parity ok: ${rows.length} rows, ${referenced.size} referenced files, ${requiredTsx.length} TSX + ${requiredRs.length} RS files covered`,
);
