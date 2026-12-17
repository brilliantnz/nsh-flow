#!/usr/bin/env node
// Check the README compatibility matrix against the declared Cargo floor
// and the latest in-band NSH version pinned in CI.
//
// Usage: node scripts/check-compat.mjs
//
// This checks the compatibility matrix against exactly two points — the
// declared Cargo floor and the latest in-band version pinned in CI's
// `.github/actions/setup-nsh/action.yml` — not a combinatorial matrix.
// It fails when:
//   - the published `nsh-*` requirements in the root `Cargo.toml` disagree
//     on a band,
//   - a README `## Compatibility` row has an unbounded or malformed Rust
//     range or a TSX cell that is not a semver minor band,
//   - the Compatibility section regresses to an unbounded NSH statement,
//   - no (or more than one) matrix row matches the Cargo floor/upper band,
//     or
//   - the CI-pinned NSH version falls outside the matched row's Rust range
//     or does not match its TSX band.
// It prints one line per problem and exits 1; clean trees exit 0 apart
// from a one-line summary.
import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const cargoPath = path.join(root, 'Cargo.toml');
const readmePath = path.join(root, 'README.md');
const actionPath = path.join(root, '.github/actions/setup-nsh/action.yml');

const problems = [];

for (const file of [cargoPath, readmePath, actionPath]) {
  if (!existsSync(file)) {
    console.error(`error: required file not found: ${path.relative(root, file)}`);
    process.exit(1);
  }
}

function splitLines(text) {
  return text.split(/\r\n|\r|\n/);
}

function formatVersion(parts) {
  return `${parts[0]}.${parts[1]}.${parts[2]}`;
}

function compareVersion(a, b) {
  for (let i = 0; i < 3; i += 1) {
    if (a[i] !== b[i]) return a[i] - b[i];
  }
  return 0;
}

function sameVersion(a, b) {
  return compareVersion(a, b) === 0;
}

// Parse 1-3 dot-separated numeric components; returns the parts as written
// plus the zero-padded floor, or null when malformed.
function parseParts(raw) {
  const pieces = raw.split('.');
  if (pieces.length < 1 || pieces.length > 3) return null;
  if (pieces.some((piece) => !/^\d+$/.test(piece))) return null;
  const numbers = pieces.map((piece) => Number.parseInt(piece, 10));
  return { written: numbers, floor: [numbers[0] ?? 0, numbers[1] ?? 0, numbers[2] ?? 0] };
}

// Cargo caret semantics: ^0.10 is >=0.10.0, <0.11.0.
function caretBand(raw) {
  const parsed = parseParts(raw);
  if (!parsed) return null;
  const [major, minor, patch] = parsed.floor;
  let upper;
  if (major > 0) {
    upper = [major + 1, 0, 0];
  } else if (minor > 0 || parsed.written.length === 1) {
    upper = parsed.written.length === 1 ? [1, 0, 0] : [0, minor + 1, 0];
  } else if (parsed.written.length >= 3) {
    upper = [0, 0, patch + 1];
  } else {
    upper = [0, 1, 0];
  }
  return { floor: parsed.floor, upper };
}

// Parse a version requirement into a bounded { floor, upper } band.
// Accepts a caret/plain version ("0.10", "^0.10") and an explicit bounded
// range (">=0.10.0, <0.11.0").
function parseRequirement(raw) {
  const bounded = raw.match(/^>=\s*([\d.]+)\s*,\s*<\s*([\d.]+)$/);
  if (bounded) {
    const floor = parseParts(bounded[1]);
    const upper = parseParts(bounded[2]);
    if (!floor || !upper) return null;
    return { floor: floor.floor, upper: upper.floor };
  }
  const caret = raw.match(/^\^?([\d.]+)$/);
  if (caret) return caretBand(caret[1]);
  return null;
}

function formatBand(band) {
  return `>=${formatVersion(band.floor)}, <${formatVersion(band.upper)}`;
}

// Strip a trailing TOML/YAML comment that sits outside quotes.
function stripComment(line) {
  let quote = null;
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i];
    if (quote === '"') {
      if (ch === '\\') i += 1;
      else if (ch === '"') quote = null;
    } else if (quote === "'") {
      if (ch === "'") quote = null;
    } else if (ch === '"' || ch === "'") {
      quote = ch;
    } else if (ch === '#') {
      return line.slice(0, i);
    }
  }
  return line;
}

// --- Cargo.toml: every published nsh-* requirement must agree on one band.
// Dev-only pins are outside the compatibility matrix's published floor.

const cargoLines = splitLines(readFileSync(cargoPath, 'utf8'));
const cargoEntries = [];
let section = null;

for (let index = 0; index < cargoLines.length; index += 1) {
  const line = stripComment(cargoLines[index]).trim();
  if (!line) continue;

  if (line.startsWith('[')) {
    section = line.replace(/^\[+/, '').replace(/\]+$/, '').trim();
    continue;
  }

  if (section !== 'dependencies') continue;

  const entry = line.match(/^(?:"([^"]+)"|'([^']+)'|([A-Za-z0-9_-]+))\s*=\s*(.+)$/);
  if (!entry) continue;
  const name = entry[1] ?? entry[2] ?? entry[3];
  if (!name.startsWith('nsh-')) continue;

  let value = entry[4].trim();

  // An inline table may span lines; gather until the braces balance.
  while (value.startsWith('{') && !value.includes('}') && index + 1 < cargoLines.length) {
    index += 1;
    value += ` ${stripComment(cargoLines[index]).trim()}`;
  }

  let requirement = null;
  const plain = value.match(/^(?:"([^"]*)"|'([^']*)')/);
  if (plain) {
    requirement = plain[1] ?? plain[2];
  } else if (value.startsWith('{')) {
    const version = value.match(/(?:^|[,{\s])version\s*=\s*(?:"([^"]*)"|'([^']*)')/);
    if (version) requirement = version[1] ?? version[2];
    // No version key (path/git-only): the spec only governs requirements
    // that declare a version, so skip it.
  }

  if (requirement === null) continue;

  const band = parseRequirement(requirement.trim());
  if (!band) {
    problems.push(
      `Cargo.toml: unsupported version requirement for ${name}: "${requirement}" ` +
        `(expected a caret like "0.10" or a bounded ">=X.Y.Z, <A.B.C" range)`,
    );
    continue;
  }
  cargoEntries.push({ name, requirement: requirement.trim(), band });
}

if (cargoEntries.length === 0) {
  problems.push('Cargo.toml declares no versioned nsh-* dependencies in [dependencies]');
}

let cargoBand = null;
if (cargoEntries.length > 0) {
  cargoBand = cargoEntries[0].band;
  for (const entry of cargoEntries) {
    if (
      !sameVersion(entry.band.floor, cargoBand.floor) ||
      !sameVersion(entry.band.upper, cargoBand.upper)
    ) {
      problems.push(
        `Cargo.toml: ${entry.name} requirement "${entry.requirement}" (${formatBand(entry.band)}) ` +
          `disagrees with ${cargoEntries[0].name} "${cargoEntries[0].requirement}" (${formatBand(cargoBand)})`,
      );
    }
  }
  if (problems.some((problem) => problem.startsWith('Cargo.toml:'))) {
    cargoBand = null;
  }
}

// --- README: the ## Compatibility table must stay bounded and parseable.

const readmeLines = splitLines(readFileSync(readmePath, 'utf8'));
let compatStart = -1;
let compatEnd = readmeLines.length;
for (let i = 0; i < readmeLines.length; i += 1) {
  if (compatStart === -1) {
    if (/^##\s+Compatibility\b/.test(readmeLines[i])) compatStart = i;
  } else if (/^##\s+/.test(readmeLines[i])) {
    compatEnd = i;
    break;
  }
}

const rows = [];
if (compatStart === -1) {
  problems.push('README.md has no ## Compatibility section');
} else {
  const sectionLines = readmeLines.slice(compatStart + 1, compatEnd);

  for (const rawLine of sectionLines) {
    const stripped = rawLine.replaceAll('`', '');
    const unbounded = /\bNSH\s*>=\s*\d+\.\d+/i.test(stripped);
    const bounded = />=\s*\d+(?:\.\d+)*\s*,\s*<\s*\d+(?:\.\d+)*/.test(stripped);
    if (unbounded && !bounded) {
      problems.push(
        `README.md Compatibility section regressed to an unbounded statement: ${rawLine.trim()}`,
      );
    }
  }

  let seenHeader = false;
  for (const rawLine of sectionLines) {
    const trimmed = stripComment(rawLine).trim();
    if (!trimmed.startsWith('|')) continue;

    const cells = trimmed
      .split('|')
      .slice(1, trimmed.endsWith('|') ? -1 : undefined)
      .map((cell) => cell.trim());

    if (cells.length > 0 && cells.every((cell) => /^:?-{2,}:?$/.test(cell))) continue; // separator
    if (!seenHeader) {
      seenHeader = true;
      continue; // the first table line is the header
    }

    const label = (cells[0] ?? '?').replaceAll('`', '');
    if (cells.length !== 4) {
      problems.push(
        `README.md Compatibility row (${label}): expected 4 columns, got ${cells.length}: ${trimmed}`,
      );
      continue;
    }

    const rustCell = cells[1].replaceAll('`', '').trim();
    const rustMatch = rustCell.match(/^>=\s*(\d+)\.(\d+)\.(\d+)\s*,\s*<\s*(\d+)\.(\d+)\.(\d+)$/);
    if (!rustMatch) {
      problems.push(
        `README.md Compatibility row (${label}): Rust range must be bounded like ">=0.10.0, <0.11.0", got "${cells[1]}"`,
      );
      continue;
    }
    const floor = [Number(rustMatch[1]), Number(rustMatch[2]), Number(rustMatch[3])];
    const upper = [Number(rustMatch[4]), Number(rustMatch[5]), Number(rustMatch[6])];
    if (compareVersion(floor, upper) >= 0) {
      problems.push(
        `README.md Compatibility row (${label}): Rust range ${formatBand({ floor, upper })} is empty or inverted`,
      );
      continue;
    }

    const tsxCell = cells[2].replaceAll('`', '').trim();
    const tsxMatch = tsxCell.match(/^(\d+)\.(\d+)\.x$/);
    if (!tsxMatch) {
      problems.push(
        `README.md Compatibility row (${label}): TSX band must be a semver minor band like "0.10.x", got "${cells[2]}"`,
      );
      continue;
    }

    rows.push({
      label,
      floor,
      upper,
      tsxMajor: Number(tsxMatch[1]),
      tsxMinor: Number(tsxMatch[2]),
    });
  }

  if (
    rows.length === 0 &&
    !problems.some((problem) => problem.startsWith('README.md Compatibility'))
  ) {
    problems.push('README.md Compatibility section has no matrix rows');
  }
}

// --- Tie the Cargo floor to exactly one matrix row.

let matchedRow = null;
if (cargoBand && rows.length > 0) {
  const matches = rows.filter(
    (row) => sameVersion(row.floor, cargoBand.floor) && sameVersion(row.upper, cargoBand.upper),
  );
  if (matches.length === 0) {
    problems.push(
      `README.md Compatibility matrix has no row matching the Cargo floor ` +
        `${formatBand(cargoBand)}; raising the floor requires updating the matrix in the same change`,
    );
  } else if (matches.length > 1) {
    problems.push(
      `README.md Compatibility matrix has ${matches.length} rows matching the Cargo floor ` +
        `${formatBand(cargoBand)} (${matches.map((row) => row.label).join(', ')}); expected exactly one`,
    );
  } else {
    matchedRow = matches[0];
  }
}

// --- The CI-pinned NSH version must lie in the matched row's band.

// Guard assumes every setup-nsh caller uses the action default; do not pass
// an explicit `version:` input in workflows without extending this check.
const actionLines = splitLines(readFileSync(actionPath, 'utf8'));
const ciVersions = [];
for (const rawLine of actionLines) {
  const line = stripComment(rawLine);
  const match = line.match(/\bdefault:\s*["']?v(\d+)\.(\d+)\.(\d+)["']?/);
  if (match) ciVersions.push([Number(match[1]), Number(match[2]), Number(match[3])]);
}

let ciVersion = null;
if (ciVersions.length === 0) {
  problems.push('.github/actions/setup-nsh/action.yml declares no default vX.Y.Z NSH version');
} else if (ciVersions.length > 1) {
  problems.push(
    `.github/actions/setup-nsh/action.yml declares ${ciVersions.length} default versions ` +
      `(${ciVersions.map((version) => `v${formatVersion(version)}`).join(', ')}); expected exactly one`,
  );
} else {
  ciVersion = ciVersions[0];
}

if (matchedRow && ciVersion) {
  const range = formatBand(matchedRow);
  if (
    compareVersion(ciVersion, matchedRow.floor) < 0 ||
    compareVersion(ciVersion, matchedRow.upper) >= 0
  ) {
    problems.push(
      `CI-pinned NSH v${formatVersion(ciVersion)} is outside the matched matrix row ` +
        `(${matchedRow.label}, Rust ${range})`,
    );
  }
  if (ciVersion[0] !== matchedRow.tsxMajor || ciVersion[1] !== matchedRow.tsxMinor) {
    problems.push(
      `CI-pinned NSH v${formatVersion(ciVersion)} (${ciVersion[0]}.${ciVersion[1]}.x) does not match ` +
        `the matched matrix row TSX band ${matchedRow.tsxMajor}.${matchedRow.tsxMinor}.x (${matchedRow.label})`,
    );
  }
}

if (problems.length > 0) {
  for (const problem of problems) {
    console.error(`error: ${problem}`);
  }
  process.exit(1);
}

const floorLabel =
  cargoBand.floor[2] === 0
    ? `${cargoBand.floor[0]}.${cargoBand.floor[1]}`
    : formatVersion(cargoBand.floor);
console.log(
  `compatibility matrix ok: ${rows.length} rows; Cargo floor ${floorLabel} -> ${formatBand(cargoBand)}; ` +
    `CI NSH v${formatVersion(ciVersion)} in band ${matchedRow.tsxMajor}.${matchedRow.tsxMinor}.x`,
);
