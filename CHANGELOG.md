# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Within `0.1.x`, the
public API only grows: names are appended, never removed or changed.

## [0.1.0](https://github.com/brilliantnz/nsh-flow/releases/tag/v0.1.0) - 2026-12-09

### Added

- *(release)* automate crates.io publishing, changelog, and TSX CI gating ([#4](https://github.com/brilliantnz/nsh-flow/pull/4))
- *(example)* open fitted and parent dropped nodes
- *(example)* follow live gestures in the inspector
- stream live gesture state to the layers
- draw the background grid as a fragment shader
- *(examples)* add Flow Studio TSX showcase app
- *(gallery)* wire minimap extras and resize the shell
- *(overlays)* anchor a toolbar to several nodes
- *(minimap)* extend the picture surface
- *(flow-view)* pan with the secondary button
- *(minimap)* follow a live node drag
- *(flow-view)* update a selection box live
- *(flow-view)* snap a live drag
- *(resizer)* preview a resize while the control drags
- *(flow-view)* follow a dragged node with its edges and labels
- *(flow-view)* sample live gestures through the touch responder
- *(flow-view)* expose pan activation thresholds
- *(flow-view)* report hover and mouse-move events
- *(extents-capabilities)* accept two-corner extents
- *(theme-tokens)* let a theme restyle the flow surfaces
- *(component-parity)* report unknown types and orphan extents
- *(component-parity)* give the minimap and background their ink props
- *(component-parity)* expose the control button and control callbacks
- *(component-parity)* shape the fit and place the attribution mark
- *(component-parity)* seed an uncontrolled canvas from defaults
- *(component-parity)* paint by z-index and draw the built-in node kinds
- *(subflows)* place nodes inside their parents and delete subtrees
- *(gallery)* organize demos into per-feature sidebar pages
- *(type-registry)* register a renderer for each node and edge kind
- *(keyboard-a11y)* move the selection with arrows and widen shortcuts
- *(live-gestures)* track gestures live and pan at the canvas edge
- *(instance-parity)* add changeset callbacks, delete substitution, and instance queries
- *(event-parity)* add pointer, lifecycle, and init events
- *(node-edge-fields)* carry the per-item payload surface
- *(edge-parity)* add five routes, markers, and reconnect parity
- *(alignment)* match upstream defaults, changesets, and public names
- add packaging check script for nsh-flow
- *(tokens)* read the app theme's roles everywhere
- *(resizer)* add the node resize controls
- *(overlays)* add panels, toolbars, portals, and the attribution
- *(minimap)* add the graph overview and navigation
- *(controls)* add the canvas toolbar and an interactive lock
- *(background)* add the canvas grid
- *(keyboard-a11y)* add keyboard focus, announcements, and key props
- *(selection)* add selection, box select, and the delete flow
- *(pan-zoom)* complete the viewport with extents, wheel panning, and culling ([#9](https://github.com/brilliantnz/nsh-flow/pull/9))
- *(connect)* add handles, connection rules, and reconnect ([#8](https://github.com/brilliantnz/nsh-flow/pull/8))
- *(drag)* wire FlowView to the controller and drag nodes ([#7](https://github.com/brilliantnz/nsh-flow/pull/7))
- *(controller)* add the FlowController class and geometry module ([#6](https://github.com/brilliantnz/nsh-flow/pull/6))
- *(flow-view)* add the FlowView canvas component ([#5](https://github.com/brilliantnz/nsh-flow/pull/5))
- *(core)* add graph utilities ([#4](https://github.com/brilliantnz/nsh-flow/pull/4))
- *(core)* add changesets and element model ([#3](https://github.com/brilliantnz/nsh-flow/pull/3))
- *(core)* add edge path math ([#2](https://github.com/brilliantnz/nsh-flow/pull/2))
- *(core)* add viewport math ([#1](https://github.com/brilliantnz/nsh-flow/pull/1))

### Fixed

- fall back to canvas grid when the device refuses the shader pipeline
- paint a pan-driven marquee without a mouse sample
- guard the live gesture loops and their transforms
- paint the connection preview above every layer
- paint labels, containers, and sub-flow edges in their bands
- report a click connection only through its click events
- stop auto-pan when a dragged node is pinned at its extent
- keep the selection marquee on the preview rectangle
- keep the shader and the fallback painter on the same sizes
- match registry winners by identity and keep first-wins node lookup
- restart the dot path per mark so the fill does not cover connectors
- *(resizer)* keep a live gesture's count with its own end
- *(flow-view)* harden live gesture sampling
- *(flow-view)* gate live samples by phase, source and finger
- *(flow-view)* guard live samples and scope their contract
- *(flow-view)* gate reconnect drags and prove the connection threshold
- *(flow-view)* tighten hover payload reuse and ordering
- *(flow-view)* match the reference's hover gating and ordering
- *(gestures)* scale auto-pan to the elapsed frame time
- *(input)* keep the delete key single-shot
- *(emit)* defer events with after_answer
- *(input)* repeat held shortcuts at the system rate
- *(flow-view)* stop auto-pan without a disposed signal
- *(theme-tokens)* add nshf-chrome-radius token
- *(overlays)* pin every panel alignment and one offset default
- *(overlays)* name overlays reactively and test their helpers
- *(minimap)* drop cancelled drags and no-op taps
- *(minimap)* gate navigation and claim its drags
- *(controls)* keep the event pairs balanced
- *(controls)* gate every gesture and balance its brackets
- *(background)* phase the grid and bound the frame
- *(keyboard-a11y)* clear the pointer focus record with the pane
- *(keyboard-a11y)* announce once and keep the focus honest
- *(minimap)* repaint on commits and reach the wheel

### Other

- replace fixed sleeps with deterministic clock steps in gallery
- press uncovered part of group node in subflow delete test
- add nsh-version-audit skill with templates
- bump nsh deps from 0.8 to 0.9
- cover the extent guard and the live viewport owner
- share the container lookup and index the resizer bounds
- *(gallery)* keep click connections out of the drag readouts
- pin the changeset order invariant across a drain and a partial remove
- drop the per-change order scan and the per-element id clones
- borrow the remaining edge payloads in the press and menu paths
- borrow payloads and selection in paint and hit paths
- build the focus-stop index only when the stops are enabled
- look up edge endpoints through one node index per pass
- stop copying the handle registry and rescanning nodes per hit test
- bound and batch background grid painting
- guard graph bench fixture against zero count
- add criterion benches and proptest suites for perf baseline
- *(edges)* animate dashes on display frames
- *(gallery)* show the live gesture event
- *(flow-view)* observe raw touches instead of claiming the gesture
- *(flow-view)* import the threshold helper consistently
- *(core)* name the 60 Hz baseline of the auto-pan speed
- *(gestures)* tick the tracking loop on display frames
- keep every Rust module within the size budget
- *(flow-view)* extract the view wiring from the canvas
- *(flow-view)* split placement, drag, painting and editing
- *(flow-view)* move pure helpers into their own modules
- *(core)* split viewport math by function
- *(core)* split changesets from per-kind changes
- *(core)* split edge routing by path family
- *(bridge)* split the TSX ABI modules by concern
- add CI and release workflows
- add GitHub issue templates
- add license notice with third-party acks
- add changelog file
- *(visual)* compare screenshots against baselines
- *(api)* enforce the public API rules from the sources
- *(themes)* spell out the roles in the sample readme
- merge feat/minimap into feat/overlays
- merge feat/controls into feat/minimap
- merge feat/background into feat/controls
- merge feat/keyboard-a11y into feat/background
- move lints from workspace to crate level
- add pull request template
- init project
- Initial commit
