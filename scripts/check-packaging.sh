#!/usr/bin/env bash
# Checks that a fresh NSH app can install this crate as an nshm and
# type-check an import from it.
#
# Usage:
#   scripts/check-packaging.sh                # install from the local checkout
#   scripts/check-packaging.sh --github TAG   # install from GitHub at TAG
#   scripts/check-packaging.sh --crates-io VERSION  # install from crates.io at VERSION
set -euo pipefail

usage() {
  echo "usage: $0 [--github <tag> | --crates-io <version>]" >&2
}

mode="local"
tag=""
version=""

while [ "$#" -gt 0 ]; do
  case "$1" in
    --github)
      if [ "$mode" != "local" ]; then
        echo "error: --github and --crates-io are mutually exclusive" >&2
        exit 2
      fi
      if [ "$#" -lt 2 ]; then
        usage
        exit 2
      fi
      mode="github"
      tag="$2"
      shift 2
      ;;
    --crates-io)
      if [ "$mode" != "local" ]; then
        echo "error: --github and --crates-io are mutually exclusive" >&2
        exit 2
      fi
      if [ "$#" -lt 2 ]; then
        usage
        exit 2
      fi
      mode="crates-io"
      version="$2"
      shift 2
      ;;
    --help | -h)
      usage
      exit 0
      ;;
    *)
      echo "unknown argument: $1" >&2
      usage
      exit 2
      ;;
  esac
done

if [ "$mode" = "github" ] && [ -z "$tag" ]; then
  echo "error: --github needs a tag" >&2
  exit 2
fi

if [ "$mode" = "crates-io" ] && [ -z "$version" ]; then
  echo "error: --crates-io needs a version" >&2
  exit 2
fi

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$script_dir/.." && pwd)"

if ! command -v nsh >/dev/null 2>&1; then
  echo "error: nsh is not installed or not on PATH" >&2
  exit 1
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

echo "==> creating a scratch app in $work"
cd "$work"
nsh init packcheck --template ts
cd packcheck

echo "==> installing nsh-flow"
if [ "$mode" = "github" ]; then
  echo "    source: github:brilliantnz/nsh-flow (tag $tag)"
  nsh add "github:brilliantnz/nsh-flow" --tag "$tag"
elif [ "$mode" = "crates-io" ]; then
  echo "    source: crates.io nsh-flow@$version"
  attempts=0
  until curl -sf --max-time 30 -A "nsh-flow-release (github.com/brilliantnz/nsh-flow)" "https://crates.io/api/v1/crates/nsh-flow/$version" > /dev/null; do
    attempts=$((attempts + 1))
    if [ "$attempts" -ge 30 ]; then
      echo "error: nsh-flow $version is not visible on crates.io after 30 attempts" >&2
      exit 1
    fi
    echo "    waiting for crates.io to index nsh-flow@$version (attempt $attempts/30)"
    sleep 10
  done
  nsh add "nsh-flow@$version"
else
  echo "    source: $root"
  nsh add --path "$root"
fi

# The scratch app's code is the template below: a React app's CI release
# deployment as a flow diagram. It proves a fresh consumer can install
# nsh-flow, type-check this surface, build the Rust crate, and render
# through the public API — a nicer template than a minimal import snippet.
echo "==> writing the scratch app (scaffold template)"
cat >App.tsx <<'TSX'
import { mount, Text, View } from 'nsh';
import {
  Controller,
  NshFlowBackground,
  NshFlowControls,
  NshFlowMiniMap,
  NshFlowView,
  type ControllerEdge,
  type ControllerNode,
} from 'nsh-flow';

// A React app's CI release deployment as a flow diagram. This template is
// written into a fresh scratch app by scripts/check-packaging.sh: it proves
// a new consumer can install nsh-flow, type-check this surface, build the
// Rust crate, and render through the public API.
const NODE_W = 208;
const NODE_H = 56;

const NODES: ControllerNode[] = [
  {
    id: 'push',
    x: 0,
    y: 150,
    width: NODE_W,
    height: NODE_H,
    selected: false,
    label: 'Push / PR opened',
    data: { label: 'Push / PR opened' },
  },
  {
    id: 'ci',
    x: 280,
    y: 150,
    width: NODE_W,
    height: NODE_H,
    selected: false,
    label: 'CI checks',
    data: { label: 'CI checks' },
  },
  {
    id: 'build',
    x: 560,
    y: 150,
    width: NODE_W,
    height: NODE_H,
    selected: false,
    label: 'Build React app',
    data: { label: 'Build React app' },
  },
  {
    id: 'preview',
    x: 560,
    y: 380,
    width: NODE_W,
    height: NODE_H,
    selected: false,
    label: 'Preview deployment',
    data: { label: 'Preview deployment' },
  },
  {
    id: 'tag',
    x: 840,
    y: 150,
    width: NODE_W,
    height: NODE_H,
    selected: false,
    label: 'Tag vX.Y.Z',
    data: { label: 'Tag vX.Y.Z' },
  },
  {
    id: 'publish',
    x: 1120,
    y: 150,
    width: NODE_W,
    height: NODE_H,
    selected: false,
    label: 'Publish package',
    data: { label: 'Publish package' },
  },
  {
    id: 'gh-release',
    x: 1400,
    y: 150,
    width: NODE_W,
    height: NODE_H,
    selected: false,
    label: 'GitHub Release',
    data: { label: 'GitHub Release' },
  },
  {
    id: 'production',
    x: 1120,
    y: 380,
    width: NODE_W,
    height: NODE_H,
    selected: false,
    label: 'Production deploy',
    data: { label: 'Production deploy' },
  },
];

const link = (id: string, source: string, target: string): ControllerEdge => ({
  id,
  source,
  target,
  selected: false,
  markerEnd: { kind: 'arrowClosed' },
});

const EDGES: ControllerEdge[] = [
  link('push-ci', 'push', 'ci'),
  link('ci-build', 'ci', 'build'),
  link('build-preview', 'build', 'preview'),
  link('build-tag', 'build', 'tag'),
  link('tag-publish', 'tag', 'publish'),
  link('publish-release', 'publish', 'gh-release'),
  link('publish-production', 'publish', 'production'),
];

const flow = new Controller({ initialNodes: NODES, initialEdges: EDGES });

function App() {
  return (
    <View class="flex-1 flex-col bg-background">
      <View class="gap-1 px-5 py-4">
        <Text class="text-lg font-semibold text-foreground">CI release deployment — React app</Text>
        <Text class="text-sm text-muted-foreground">
          {`${NODES.length} stages · push → CI → build → tag → publish → deploy`}
        </Text>
      </View>
      <View class="flex-1">
        <NshFlowView controller={flow} fitView fitViewOptions={{ padding: 0.08 }}>
          <NshFlowBackground variant="dots" />
          <NshFlowControls position="topRight" />
          <NshFlowMiniMap position="bottomRight" />
        </NshFlowView>
      </View>
    </View>
  );
}

mount(App);
TSX

cat >App.test.tsx <<'TSX'
import { expect, open, test } from 'nsh/test';

test('the template diagram renders through the public API', async () => {
  const app = await open('./App.tsx');
  await app.waitFor('text:CI release deployment — React app');
  expect(app.texts()).toContain('CI release deployment — React app');
  expect(app.texts()).toContain('8 stages · push → CI → build → tag → publish → deploy');
});
TSX

echo "==> nsh check"
nsh check

echo "==> nsh test"
nsh test

echo "packaging check passed: nsh-flow installs and type-checks"
