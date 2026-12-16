# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.1.1](https://github.com/brilliantnz/nsh-flow/releases/tag/v0.1.1) - 2026-12-16

### Added

- Pure-Rust Flow Studio example app (`examples/flow-studio-rs`) mirroring the
  TSX studio, with a parity check between the two.
- Render-stat counters behind the off-by-default `stats` cargo feature,
  for benchmarks.

### Fixed

- Pinched zoom is clamped with a static interpolate instead of a stateful
  clamp, so the picture no longer jumps when a pinch ends past a zoom limit.
- The canvas background grid now tracks pan and zoom in realtime and paints
  flat.
- Turning `interactive` off clears the selection and keyboard focus
  immediately; unlock and later clicks can no longer leave stale selection
  boxes or focus rings, and nothing resurrects when input returns.
- The selection-follow node toolbar now hides while more than one node is
  selected, instead of showing on the first selected node only.
- Co-dragging a parent and its `extent: 'parent'` child keeps the child's
  relative offset: the child clamps against the parent's committed box, not
  its pre-drag box.

### Performance

- Edge hit-testing rejects edges outside their route bounds before
  measuring distance.
- Minimap node rects, edge lines, and mask bands are painted in batched
  paths per ink instead of per item.

## [0.1.0](https://github.com/brilliantnz/nsh-flow/releases/tag/v0.1.0) - 2026-12-13

### Added

- Initial release of nsh-flow, a flow/graph canvas library for NSH apps: one
  Rust implementation consumed from TSX and Rust, running on every platform
  NSH runs on.
- `NshFlowView` canvas with pan and zoom, selection, connect validation,
  live drag following, fit view, translate extent, and viewport animation,
  plus overlays (background, controls, minimap, panels, toolbars, edge
  labels, handles, resizer).
- A `Controller` class and `Geometry` module for programmatic graph state,
  and a pure Rust core (`nsh_flow::core`) for viewport math, edge paths,
  bounds and intersection queries, resizing, selection, and change
  application — usable without any UI.
- Optional `nshf-*` theme tokens to restyle every painted surface; see
  `themes/default.json` and `themes/README.md`.
