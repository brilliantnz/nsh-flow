# nsh-flow

[![CI](https://github.com/brilliantnz/nsh-flow/actions/workflows/ci.yml/badge.svg)](https://github.com/brilliantnz/nsh-flow/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

> **Status.** This project is still in active development.
> The API is still evolving and may still change before 1.0.

A flow/graph canvas library for [Native Shell (NSH)](https://nsh.dev) apps. It
provides nodes, edges, handles, viewport math, and interaction states in one
Rust implementation, consumed from TSX and from Rust, and runs on every platform
NSH runs on (macOS, Windows, Linux, iOS, Android, and the web).

One implementation, two entries.

- **TSX.** `import { ... } from "nsh-flow"` gives components, the `Controller`
  class, and the `Geometry` module.
- **Rust.** `use nsh_flow::{...}` gives the same components and types as native
  Rust, plus the pure flow-canvas core.

## Demo app

[`examples/flow-studio-tsx/`](examples/flow-studio-tsx/) is the demo app
pictured below, a dense workflow studio built entirely on the public `nsh-flow`
surface. It is the reference for how the library is meant to be used, covering
the canvas, overlays, node and edge toolbars, resizing, selection, and theme
tokens in one real application.

<p align="center">
  <img src="assets/demo-app.png" alt="Flow Studio, the nsh-flow demo app" width="720">
</p>

```sh
pnpm example:studio run
```

[`examples/flow-studio-rs/`](examples/flow-studio-rs/) is the same studio written
as a pure-Rust NSH app, mirroring the TSX demo feature for feature. The TSX app
stays the source of truth; `examples/flow-studio-rs/PARITY.md` tracks the
mapping between the two and `node scripts/check-example-parity.mjs` verifies it.

```sh
pnpm example:studio-rs run
```

The `tests/app/` directory is a separate thing, a headless test harness, not a
demo.

## Features

- **Canvas view** with pan and zoom, selection, connect validation, live
  drag following, fit view, translate extent, and viewport animation.
- **Overlays** as first-class components, including dotted, lined, and cross
  backgrounds, zoom controls, a pannable and zoomable minimap, panels, node and
  edge toolbars, edge labels, flow-space portals, attribution, and styled
  handles.
- **Controlled or uncontrolled.** Drive the graph through a `Controller` with
  snapshots, patches, and changesets, or pass nodes, edges, and viewport as
  props.
- **Pure core math** in Rust for viewport transforms, edge paths (bezier,
  smoothstep, straight), bounds and intersection queries, resizing, selection,
  and node and edge change application, available without any UI.

## Installation

TSX apps from crates.io.

```sh
nsh add nsh-flow
```

TSX apps from Git.

```sh
nsh add github:brilliantnz/nsh-flow
```

Rust apps, under `[dependencies]` in `Cargo.toml`.

```toml
nsh-flow = "0.1"
```

Or install it with cargo.

```sh
cargo add nsh-flow
```

## Quick start

A minimal app with a webhook trigger that validates its payload and notifies
Slack. Each node needs an `id`, a position (`x`, `y`), a size (`width`,
`height`), and the label it renders. Each edge connects a `source` id to a
`target` id.

The TSX version.

```tsx
import { mount } from 'nsh';
import { Window } from 'nsh/desktop';
import {
  Controller,
  NshFlowBackground,
  NshFlowControls,
  NshFlowMiniMap,
  NshFlowView,
} from 'nsh-flow';

const flow = new Controller({
  initialNodes: [
    { id: 'webhook', x: 60, y: 120, width: 180, height: 48, data: { label: 'Webhook' } },
    { id: 'validate', x: 320, y: 120, width: 180, height: 48, data: { label: 'Validate payload' } },
    { id: 'slack', x: 580, y: 120, width: 180, height: 48, data: { label: 'Notify Slack' } },
  ],
  initialEdges: [
    { id: 'webhook-validate', source: 'webhook', target: 'validate' },
    { id: 'validate-slack', source: 'validate', target: 'slack' },
  ],
});

function App() {
  return (
    <NshFlowView controller={flow}>
      <NshFlowBackground variant="dots" />
      <NshFlowControls position="topRight" />
      <NshFlowMiniMap position="bottomRight" />
    </NshFlowView>
  );
}

mount(() => (
  <Window id="main">
    <App />
  </Window>
));
```

`Controller` owns the graph state and `NshFlowView` renders it. The overlays
are ordinary children. Read or mutate the graph through the controller with
`flow.getNodes()`, `flow.addNodes(...)`, or `flow.fitView()`. You can also skip
the controller entirely and pass `nodes`, `edges`, and `viewport` as props. The
view is then uncontrolled, while the controller adds programmatic snapshots,
patches, and changesets on top of the same rendering.

The Rust version renders the same canvas. It assumes the usual NSH Rust app
imports.

```rust
use nsh_core::prelude::*;
use nsh_flow::{
    Controller, ControllerConfig, ControllerEdge, ControllerHandle, NodeRender, PanelPosition,
    nsh_flow_background, nsh_flow_controls, nsh_flow_mini_map, nsh_flow_view,
};

#[component]
fn App() -> impl IntoElement {
    let flow = Instance::new(Controller::new(ControllerConfig {
        initial_nodes: vec![
            NodeRender::new("webhook", 60.0, 120.0, "Webhook").into(),
            NodeRender::new("validate", 320.0, 120.0, "Validate payload").into(),
            NodeRender::new("slack", 580.0, 120.0, "Notify Slack").into(),
        ],
        initial_edges: vec![
            ControllerEdge {
                id: "webhook-validate".into(),
                source: "webhook".into(),
                target: "validate".into(),
                ..ControllerEdge::default()
            },
            ControllerEdge {
                id: "validate-slack".into(),
                source: "validate".into(),
                target: "slack".into(),
                ..ControllerEdge::default()
            },
        ],
        ..ControllerConfig::default()
    }));

    nsh_flow_view()
        .controller(Some(ControllerHandle::new(flow)))
        .child(nsh_flow_background())
        .child(nsh_flow_controls().position(PanelPosition::TopRight))
        .child(nsh_flow_mini_map().position(PanelPosition::BottomRight))
}
```

## API surface

| Surface      | Contents                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Components   | `NshFlowView`, `NshFlowBackground`, `NshFlowControls`, `NshFlowControlButton`, `NshFlowMiniMap`, `NshFlowPanel`, `NshFlowViewportPortal`, `NshFlowEdgeLabelRenderer`, `NshFlowEdgeText`, `NshFlowNodeToolbar`, `NshFlowEdgeToolbar`, `NshFlowAttribution`, `NshFlowNodeResizer`, `NshFlowNodeResizeControl`, `NshFlowHandle`, `NshFlowNodeType`, `NshFlowEdgeType`. `NshFlowHandle` also takes a `variant` prop (`dot` default, `ring` for a hollow handle). |
| Class        | `Controller` owns nodes, edges, and viewport, and exposes snapshots, patches, and change application                                                                                                                                                                                                                                                                                                                                                         |
| Module       | `Geometry` covers viewport and point transforms, bounds, edge ids, and connection helpers                                                                                                                                                                                                                                                                                                                                                                    |
| Rust core    | `nsh_flow::core` provides pure math for viewport, edge paths, elements, changes, hit testing, resize, and selection                                                                                                                                                                                                                                                                                                                                          |
| Rust types   | `nsh_flow::*` re-exports the TSX-facing prop and event types and the component factories (`nsh_flow_view`, `nsh_flow_background`, and so on)                                                                                                                                                                                                                                                                                                                 |
| Theme tokens | 51 optional `nshf-*` custom properties in the app theme's `cssVars` restyle every painted surface (edges, markers, handles, connections, nodes, groups, background, minimap, controls, labels); unset tokens keep the library defaults. Starter file in `themes/default.json`; full list in [`themes/README.md`](themes/README.md)                                                                                                                           |

Rust names are `snake_case`. The same API is `camelCase` from TSX, so
`flow_to_screen` is `Geometry.flowToScreen` and `on_node_drag` is
`onNodeDrag`.

## Examples and tests

- [`examples/flow-studio-tsx/`](examples/flow-studio-tsx/) is the demo app, a
  full TSX workflow studio with its design notes in `DESIGN.md`.
- [`examples/flow-studio-rs/`](examples/flow-studio-rs/) is the pure-Rust mirror
  of the demo app (same studio, no TSX); its `PARITY.md` maps every feature to
  the TSX original and `node scripts/check-example-parity.mjs` keeps the two in
  sync.
- `tests/app/` is the TSX test harness. It exercises every component and
  interaction headlessly for CI and local development, and is driven through
  the `pnpm tests:app` scripts (see Development) instead of raw `nsh`
  commands.
- `tests/` holds Rust integration and property tests, including the public API
  snapshot in `tests/api-surface.txt`.
- `benches/` holds Criterion benchmarks for viewport math, edge paths, hit
  testing, resizing, selection, and changes.

## Development

You need the Rust toolchain pinned in `rust-toolchain.toml` (rustup installs it
automatically), the NSH CLI matching the current row of the
[Compatibility](#compatibility) matrix below, and Node.js 24+ with pnpm for
formatting tooling.

The `pnpm nsh`, `tests:app`, and `example:*` scripts wrap the NSH CLI (see
`scripts/nsh.mjs`): they point `CARGO_TARGET_DIR` at the shared root
`target/`, find `nsh` on macOS, Linux, and Windows without manual PATH
exports, and run in the app's directory for you. The subcommand comes first,
mirroring the CLI (`pnpm tests:app check|test|run`), and every argument after
it — a test file, `--filter`, `--target macos|linux|windows|ios|android|web`,
an entry such as `App.tsx` — passes through unchanged (a `--` separator
before flags also works). The baked aliases `pnpm app:check`, `pnpm app:test`,
and `pnpm app:run` skip the subcommand for the test app, and `pnpm nsh <args>`
runs the CLI from the root.

```sh
cargo test                                      # Rust unit/integration tests
cargo clippy --all-targets -- -D warnings        # lint gate
cargo fmt --all                                 # format Rust

pnpm tests:app check                            # TSX types
pnpm tests:app test                             # full suite; args pass through (a test file, --target macos, ...)
pnpm app:test                                   # alias of tests:app test
pnpm tests:app run App.tsx --target macos        # run an entry on a target
pnpm example:studio run --target web             # example apps work the same way
pnpm example:studio-rs check|test|run            # pure-Rust demo app, same pattern
pnpm nsh check tests/app                         # raw passthrough from the root

bash scripts/check-packaging.sh                 # fresh app installs the local crate
bash scripts/check-packaging.sh --github v0.1.0 # ...installed from a GitHub tag
bash scripts/check-packaging.sh --crates-io 0.1.0 # ...installed from crates.io
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the full verification checklist,
code rules, and PR expectations.

## Compatibility

| nsh-flow release line | `nsh-core` / `nsh-base` (Rust) | `nsh` CLI / JS runtime (TSX) | Notes                                                                                                                                                             |
| --------------------- | ------------------------------ | ---------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `0.1.x`               | `>=0.9.0, <0.10.0`             | `0.9.x`                      | Shipped through 0.1.1; closed patch line.                                                                                                                         |
| `0.2.0`               | `>=0.10.0, <0.11.0`            | `0.10.x`                     | In development on main, pins 0.10; current line. The `Cargo.toml` caret requirement `"0.10"` governs Rust only — the TSX CLI is not governed by Cargo's resolver. |

**Floor and support policy.**

- **One active NSH line.** While NSH is pre-1.0, nsh-flow supports one active
  NSH line (the current row above); there are no dual-line compatibility
  shims. Revisit this policy at NSH 1.0.
- **Raising the floor.** Consuming a new NSH API requires raising the
  `Cargo.toml` floor, updating the matching matrix row, and a changelog note
  in the same change. Floors never rise silently inside a patch release.
- **Minor bumps move together.** An NSH minor bump forces an nsh-flow minor
  bump.
- **Below the floor is unsupported.** NSH versions below the floor of the row
  you use are unsupported.
- **Rust toolchain.** Rust follows `rust-version` in `Cargo.toml`. The pinned
  toolchain in `rust-toolchain.toml` is the one CI uses.

A cheap CI check (`node scripts/check-compat.mjs`) verifies this matrix
against the declared Cargo floor and the CI-pinned in-band NSH CLI version,
so the table, `Cargo.toml`, and CI cannot drift apart silently.

## License

MIT, see [LICENSE](LICENSE).
