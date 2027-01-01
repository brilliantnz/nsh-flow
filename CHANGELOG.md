# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.3.0](https://github.com/brilliantnz/nsh-flow/compare/v0.2.1...v0.3.0) - 2027-01-01

### Added

- *(flow-view)* add opt-in edge-label collision avoidance ([#146](https://github.com/brilliantnz/nsh-flow/pull/146))
- *(flow-view)* map the splitter accessibility role ([#145](https://github.com/brilliantnz/nsh-flow/pull/145))

### Fixed

- *(flow-view)* keep the initial fit one-shot and eased ([#154](https://github.com/brilliantnz/nsh-flow/pull/154))
- *(flow-view)* honor reduced motion for viewport changes ([#143](https://github.com/brilliantnz/nsh-flow/pull/143))
- *(tests)* wait for the settled live label offset ([#137](https://github.com/brilliantnz/nsh-flow/pull/137))
- *(edges)* measure SmoothStep hits along the painted arcs ([#136](https://github.com/brilliantnz/nsh-flow/pull/136))
- *(nodes)* fall back on non-finite declared sizes ([#135](https://github.com/brilliantnz/nsh-flow/pull/135))
- *(flow-view)* convert armed node presses from view-local points ([#134](https://github.com/brilliantnz/nsh-flow/pull/134))

### Other

- *(flow-view)* elide sub-pixel edges at low zoom ([#152](https://github.com/brilliantnz/nsh-flow/pull/152))
- *(flow-view)* index hover candidates and cache sampled polylines ([#151](https://github.com/brilliantnz/nsh-flow/pull/151))
- *(flow-view)* split selection from geometry state ([#150](https://github.com/brilliantnz/nsh-flow/pull/150))
- *(core)* keep bulk addChanges linear ([#149](https://github.com/brilliantnz/nsh-flow/pull/149))
- *(flow-view)* memoise PaintZ ancestor resolution ([#148](https://github.com/brilliantnz/nsh-flow/pull/148))
- *(bridge)* type payload declarations honestly ([#142](https://github.com/brilliantnz/nsh-flow/pull/142))
- *(flow-view)* derive viewport and focus with linked signals ([#140](https://github.com/brilliantnz/nsh-flow/pull/140))
- *(core)* make the pure core framework-free in place ([#139](https://github.com/brilliantnz/nsh-flow/pull/139))
- *(deps)* bump NSH to 0.12.0 ([#138](https://github.com/brilliantnz/nsh-flow/pull/138))
- *(deps)* bump NSH to 0.11.0 ([#133](https://github.com/brilliantnz/nsh-flow/pull/133))

## [0.2.1](https://github.com/brilliantnz/nsh-flow/compare/v0.2.0...v0.2.1) - 2026-12-23

### Fixed

- *(flow-view)* apply the tenfold pinch factor on every platform ([#131](https://github.com/brilliantnz/nsh-flow/pull/131))
- *(viewport)* guard narrow auto-pan and non-finite snap steps ([#130](https://github.com/brilliantnz/nsh-flow/pull/130))
- *(flow-view)* lock the connection snap until the pointer leaves the radius ([#129](https://github.com/brilliantnz/nsh-flow/pull/129))

## [0.2.0](https://github.com/brilliantnz/nsh-flow/compare/v0.1.1...v0.2.0) - 2026-12-19

### Added

- *(flow-view)* add aux-click callback on pane, nodes and edges ([#105](https://github.com/brilliantnz/nsh-flow/pull/105))
- *(flow-view)* show grab and grabbing cursors while panning ([#101](https://github.com/brilliantnz/nsh-flow/pull/101))

### Fixed

- *(viewport)* reject non-finite bounds origin when fitting ([#120](https://github.com/brilliantnz/nsh-flow/pull/120))
- *(controller)* frame hidden-parent children at their painted position ([#119](https://github.com/brilliantnz/nsh-flow/pull/119))
- *(flow-view)* clear selected flags on retained elements after delete ([#118](https://github.com/brilliantnz/nsh-flow/pull/118))
- *(flow-view)* propagate explicit node width and height changes ([#117](https://github.com/brilliantnz/nsh-flow/pull/117))
- *(controller)* reject non-finite set_center coordinates ([#116](https://github.com/brilliantnz/nsh-flow/pull/116))
- *(flow-view)* hit-test by canvas band stacking across layers ([#114](https://github.com/brilliantnz/nsh-flow/pull/114))
- *(flow-view)* measure hit geometry in rounded painted coordinates ([#113](https://github.com/brilliantnz/nsh-flow/pull/113))
- *(flow-view)* follow paint order in node and edge hit testing ([#111](https://github.com/brilliantnz/nsh-flow/pull/111))
- *(flow-view)* draw keyboard focus rings and order focus stops by layer ([#110](https://github.com/brilliantnz/nsh-flow/pull/110))
- *(flow-view)* triage remaining 0.10 debug diagnostics ([#102](https://github.com/brilliantnz/nsh-flow/pull/102))
- *(flow-view)* drop the Os::Web grid gate ([#97](https://github.com/brilliantnz/nsh-flow/pull/97))
- *(flow-view)* take pending mirror values out before writing ([#96](https://github.com/brilliantnz/nsh-flow/pull/96))
- *(flow-view)* run the lock reaction from the controls' press ([#95](https://github.com/brilliantnz/nsh-flow/pull/95))
- *(flow-view)* derive resize-layer settle and stop registry effect writes ([#94](https://github.com/brilliantnz/nsh-flow/pull/94))
- *(flow-view)* stop component-body signal writes on mount ([#91](https://github.com/brilliantnz/nsh-flow/pull/91))

### Other

- *(release)* prepare compatibility docs and release automation ([#126](https://github.com/brilliantnz/nsh-flow/pull/126))
- *(build)* use opt-level 3 in the dev profile
- *(bench)* add selection-toggle baseline for focus stops ([#124](https://github.com/brilliantnz/nsh-flow/pull/124))
- *(flow-view)* move single-node drag payload instead of cloning ([#123](https://github.com/brilliantnz/nsh-flow/pull/123))
- *(flow-view)* look up focused node ring in the placed index ([#122](https://github.com/brilliantnz/nsh-flow/pull/122))
- *(edges)* round edge path coordinates to a tenth of a unit ([#109](https://github.com/brilliantnz/nsh-flow/pull/109))
- *(flow-view)* request the animated dash step rate from the platform ([#108](https://github.com/brilliantnz/nsh-flow/pull/108))
- *(deps)* bump NSH to 0.10.1 and Rust to 1.100.1 ([#107](https://github.com/brilliantnz/nsh-flow/pull/107))
- *(flow-view)* gate per-frame events on listener presence ([#106](https://github.com/brilliantnz/nsh-flow/pull/106))
- *(bridge)* add golden Rust-TSX payload parity tests ([#104](https://github.com/brilliantnz/nsh-flow/pull/104))
- add the NSH compatibility matrix ([#100](https://github.com/brilliantnz/nsh-flow/pull/100))
- *(bridge)* derive JsObject for the remaining value types ([#99](https://github.com/brilliantnz/nsh-flow/pull/99))
- *(controller)* remove the NativeStop wrapper ([#98](https://github.com/brilliantnz/nsh-flow/pull/98))
- *(flow-view)* derive gate, aria labels and toolbar anchors ([#92](https://github.com/brilliantnz/nsh-flow/pull/92))
- *(deps)* bump NSH dependencies to 0.10 ([#90](https://github.com/brilliantnz/nsh-flow/pull/90))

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
