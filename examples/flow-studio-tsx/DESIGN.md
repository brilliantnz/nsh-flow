# Flow Studio TSX design notes

Flow Studio is a dense desktop/web workflow studio for `nsh-flow`. It targets
desktop and web first (macOS, Windows, Linux, web); phones are out of scope for
this example.

## Visual language

- Compact professional tool: hairline borders, flat surfaces, one accent.
- Type scale: `text-xs` for chrome and metadata, `text-sm` for values and
  headings, `text-base` only where prose needs it.
- Spacing: `gap-1` inside a control, `gap-2` between controls, `gap-3/4`
  between sections. Panel padding is `p-2`.
- Density: controls are 24–28 points tall; rows 20–28; the canvas is the only
  region that gets surplus space.
- Regions: top bar 36, palette 184, inspector 252, wiretap 116 (28 folded).
- Colors come from `theme.ts` only. Flow surfaces read `nshf-*` tokens first.
- The default preset is `studio`, this app's theme, with compact tuning
  (radius, edge width, grid gap) applied. `neutral` remains the NSH
  built-in theme with no library token, size or color overrides — only
  this app's own success/warning roles, which the built-in palette lacks,
  are added — and tuning does not apply to it.
- Node boxes size to their text: the app estimates the widest of label and
  note and writes an explicit width (120–360), because the canvas has no DOM
  measurement pass. Group boxes keep their resized size.

## Design philosophy

Flow Studio is a quiet, precise instrument for building workflows — not a
dashboard competing with the graph. The canvas is the stage: it gets the
surplus space, the pattern, and the largest values. Panels are instruments
arranged around it: dense, flat, and deliberately boring so the graph stays
the loudest thing on screen.

The rules that follow from the thesis:

- One sparing accent. Selection, the in-progress connection, handles and
  the active edge take the preset's accent; everything idle stays neutral
  or a tint of the preset's own hue. If everything glows, nothing reads as
  selected.
- Hairlines over shadows. Structure is drawn with 1-point borders and
  tonal steps between canvas, panel and card. The library's small shadow
  on nodes and floating chrome is the only elevation.
- Compact desktop density. Controls are 24–28 points tall, rows 20–28,
  panel padding 8 (`p-2`). Surplus space belongs to the canvas alone;
  phones are out of scope.
- Compact type. `text-xs` (12) for chrome and metadata, `text-sm` (14) for
  values and headings; `text-base` only where prose needs it. The built-in
  node label runs at 11 (`nshf-chrome-text-size`).

## Design system

- Spacing scale: 4 / 8 / 12 / 16 / 24 — `gap-1` inside a control, `gap-2`
  between controls, `gap-3/4` between sections, 24 only between regions.
- Radius comes from the theme (`--radius`, mirrored to
  `nshf-chrome-radius`): panels and nodes share one corner language that
  the compact tuning can tighten at runtime. Nothing hard-codes a radius.
- Elevation only for floating canvas chrome (controls, minimap,
  attribution chip, selection toolbar). Panels, palette and inspector sit
  flat on hairline dividers.
- Handles: source is a filled dot, target is a ring, everywhere. The
  convention carries the direction of flow before color or labels do;
  sizes stay at the library's 8 points in every preset.
- Colors come from `theme.ts` only, through semantic roles for app chrome
  and the `nshf-*` token layer for flow surfaces. Every preset sets the
  full color-token layer in both appearances, so a preset never inherits
  another palette's ink by accident: studio is neutral zinc with an
  indigo accent (dark-first), blueprint is sky on white or deep blue,
  ember is warm orange on cream or near-black. `success` and `warning`
  roles exist in every preset and appearance.
- Themes are lighting conditions, not layouts. Geometry — spacing, sizes,
  handle and pattern metrics, chrome padding and text sizes — is numbered
  once in the shared base and identical across presets; only the inks
  change. Switching studio → blueprint → ember relights the same
  instrument.

## Layout

```
top bar (title bar + run + commands + selection)
palette | canvas (flow view + overlays) | inspector (tabs)
wiretap (filters + event rows)
```

The canvas is the product's primary object; every other region is auxiliary
and can be folded, except the palette and inspector on the desktop minimum.

## Motion inventory

| Change                     | Motion                                                                                       |
| -------------------------- | -------------------------------------------------------------------------------------------- |
| Button hover               | Background wash, `duration-150`, ease-out                                                    |
| Button press               | Scale 0.97 + opacity 0.9, soft settle; reduced motion: no scale                              |
| Palette row press          | Opacity 0.8; reduced motion: instant                                                         |
| Inspector tab change       | Content swaps in place; no slide (dense panel)                                               |
| Node added                 | Node appears from the canvas's own placement; selection ring fades with the theme transition |
| Node selected              | Ring and border color transition, `duration-150`                                             |
| Node running               | Primary edge bar and icon tint; static state, no pulse (readable with motion off)            |
| Edge animated during a run | Dash march (library-owned); reduced motion: static dashes                                    |
| Run token                  | Flow-space dot follows the active node; no tween, one position per step                      |
| Wiretap row arrives        | Newest-first list; rows are data updates, not animated (many per second)                     |
| Wiretap fold               | Height change is a layout update; reduced motion: instant                                    |
| Theme/tuning/appearance    | Token values change natively; no cross-fade (the canvas must stay legible while it changes)  |
| Connection line            | Dashed primary line follows the pointer (library-owned)                                      |
| Toolbar on selection       | Popup surface appears; library-owned placement, no app motion                                |

Reduced motion is honored by `motion-reduce:` classes on the app's press
feedback and by the library's own reduced-motion handling for dash animation.

## Verification

Run from `examples/flow-studio-tsx`, with `CARGO_TARGET_DIR` pointing at the
repository `target/`:

```sh
nsh check
nsh build
nsh test
nsh test --target macos Visual.test.tsx   # saves shots/studio-{light,dark}.png
```

The visual test draws nothing headless, so it only saves the PNGs on a real
target; the two studio baselines in `shots/` are tracked snapshots of the
opening graph. At the repository root, `pnpm fmt:check` plus the Cargo
checks cover the shared sources.

## Known limits

- The canvas's own press targets are covered by node/edge content in the
  headless test harness; tests drive selection through the palette and the
  inspector's demos instead, and the library's own interaction tests cover
  the gestures.
- Desktop and web are the targets; a phone layout is out of scope for this
  example.

## Accessibility

- Every icon-only control has an accessible label; the `ui` Icon wraps Lucide.
- Tabs are real `Tab`s in one `Tabs` list; toggles are `Switch`/`Toggle`;
  selects are `Select`; rows are `Button`s.
- Keyboard: Tab through regions, arrows inside tab lists and toggle groups,
  Enter/Space activate, Escape closes popups. The canvas adds arrow movement,
  focus stops for nodes/edges and Backspace/Delete.
- Status is never color alone: the run state has text, the node state has a
  dot plus the edge bar, and the wiretap names each event.
