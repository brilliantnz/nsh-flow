# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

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
