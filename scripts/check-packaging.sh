#!/usr/bin/env bash
# Checks that a fresh NSH app can install this crate as an nshm and
# type-check an import from it.
#
# Usage:
#   scripts/check-packaging.sh                # install from the local checkout
#   scripts/check-packaging.sh --github TAG   # install from GitHub at TAG
set -euo pipefail

usage() {
  echo "usage: $0 [--github <tag>]" >&2
}

mode="local"
tag=""

while [ "$#" -gt 0 ]; do
  case "$1" in
    --github)
      if [ "$#" -lt 2 ]; then
        usage
        exit 2
      fi
      mode="github"
      tag="$2"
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
  echo "    source: github:brilliantnz/nsh-flow@$tag"
  nsh add "github:brilliantnz/nsh-flow@$tag"
else
  echo "    source: $root"
  nsh add --path "$root"
fi

echo "==> writing the scratch app"
cat >App.tsx <<'TSX'
import { mount, Text, View } from 'nsh';
import { FlowController, FlowGeometry } from 'nsh-flow';

const flow = new FlowController({ initialNodes: [], initialEdges: [] });
const viewport = flow.getViewport();
const screen = FlowGeometry.flowToScreen(viewport, 10, 20);
const edgeId = FlowGeometry.edgeId({ source: 'a', target: 'b' });

function App() {
  return (
    <View class="flex-1 items-center justify-center gap-2">
      <Text>{edgeId}</Text>
      <Text>{`${screen.x},${screen.y}`}</Text>
    </View>
  );
}

mount(() => <App />);
TSX

cat >App.test.tsx <<'TSX'
import { expect, open, test } from 'nsh/test';

test('the installed crate renders through the public API', async () => {
  const app = await open('./App.tsx');
  await app.waitFor('text:flow-edge__a-b');
  expect(app.texts()).toContain('10,20');
});
TSX

echo "==> nsh check"
nsh check

echo "==> nsh test"
nsh test

echo "packaging check passed: nsh-flow installs and type-checks"
