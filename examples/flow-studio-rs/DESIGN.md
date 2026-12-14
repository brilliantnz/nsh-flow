# Flow Studio RS design notes

Flow Studio is a dense desktop/web workflow studio for `nsh-flow`. It targets
desktop and web first (macOS, Windows, Linux, web); phones are out of scope for
this example. This app is the pure-Rust mirror of `examples/flow-studio-tsx`:
same regions, same controls, same motion, written against the Rust APIs. Where
the Rust form differs, the difference is named here and in `PARITY.md`.

## Visual language

- Compact professional tool: hairline borders, flat surfaces, one accent.
- Type scale: `text_xs` for chrome and metadata, `text_sm` for values and
  headings, larger only where prose needs it.
- Spacing: `gap_1` inside a control, `gap_2` between controls, `gap_3/4`
  between sections. Panel padding is `p_2`.
- Density: controls are 24–28 points tall; rows 20–28; the canvas is the only
  region that gets surplus space.
- Regions: top bar 36, palette 184, inspector 252, wiretap 116 (28 folded).
- Colors come from `theme.rs` only (the tables behind `theme.json`). Flow
  surfaces read `nshf-*` tokens first.
- Presets switch at runtime exactly as in TSX: `theme.rs` rebuilds a preset's
  `cssVars` JSON and applies it with `set_tokens`; appearance forcing uses
  `set_color_scheme`. `theme.json` paints the studio preset at launch. The
  default preset is `studio`, with compact tuning (radius, edge width, grid
  gap) applied. `neutral` remains the NSH built-in theme with no library
  token, size or color overrides — only this app's own success/warning roles,
  which the built-in palette lacks, are added — and tuning does not apply to
  it.
- Node boxes size to their text: the app estimates the widest of label and
  note and writes an explicit width (132–420), because the canvas has no DOM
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
  panel padding 8. Surplus space belongs to the canvas alone; phones are
  out of scope.
- Compact type. `text_xs` (12) for chrome and metadata, `text_sm` (14) for
  values and headings. The built-in node label runs at 11
  (`nshf-chrome-text-size`).

## Design system

- Spacing scale: 4 / 8 / 12 / 16 / 24 — `gap_1` inside a control, `gap_2`
  between controls, `gap_3/4` between sections, 24 only between regions.
- Radius comes from the theme (`radius`, mirrored to `nshf-chrome-radius`):
  panels and nodes share one corner language that the compact tuning can
  tighten at runtime. Nothing hard-codes a radius.
- Elevation only for floating canvas chrome (controls, minimap,
  attribution chip, selection toolbar). Panels, palette and inspector sit
  flat on hairline dividers.
- Handles: source is a filled dot, target is a ring, everywhere. The
  convention carries the direction of flow before color or labels do;
  sizes stay at the library's 8 points in every preset.
- Colors come from `theme.rs` only, through semantic roles for app chrome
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
- Icons are the Lucide glyphs the TSX studio draws, from the same
  `nsh-icon-lucide` crate family behind the one `ui::icon` component
  (`Filter` is Lucide's old name for `Funnel`, `Trash2` for `Trash`).

## Layout

```
top bar (title bar + run + commands + selection)
palette | canvas (flow view + overlays) | inspector (tabs)
wiretap (filters + event rows)
```

The canvas is the product's primary object; every other region is auxiliary
and can be folded, except the palette and inspector on the desktop minimum.

## Motion inventory

| Change                     | Motion                                                                                                                                                             |
| -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Button hover               | Background wash, 150 ms ease-out                                                                                                                                   |
| Button press               | Opacity settle (the TSX also scales 0.97; typed styles have no press scale)                                                                                        |
| Palette row press          | Opacity 0.8                                                                                                                                                        |
| Inspector tab change       | Content swaps in place; no slide (dense panel)                                                                                                                     |
| Node added                 | Node appears from the canvas's own placement; selection ring follows the theme transition                                                                          |
| Node selected              | Ring and border color transition                                                                                                                                   |
| Node running               | Primary spinner (an `AnimatedValue` loop; still under reduced motion) and primary edge march                                                                       |
| Edge animated during a run | Dash march (library-owned); reduced motion: static dashes                                                                                                          |
| Wiretap row arrives        | Newest-first list; rows are data updates, not animated (many per second)                                                                                           |
| Wiretap fold               | Height change is a layout update                                                                                                                                   |
| Theme/tuning/appearance    | Token values change natively; no cross-fade (the canvas must stay legible)                                                                                         |
| Connection line            | Dashed primary line follows the pointer (library-owned); the custom-preview toggle remounts the canvas (its renderer is a mount-time prop in Rust) and refits once |
| Toolbar on selection       | Popup surface appears; library-owned placement, no app motion                                                                                                      |

Reduced motion is honored by the library's dash handling and by the spinner
loop standing still; press feedback is opacity only.

## Verification

Run from the repository root, with `CARGO_TARGET_DIR` pointing at the
repository `target/` (the `scripts/nsh.mjs` wrapper sets it):

```sh
node scripts/nsh.mjs examples/flow-studio-rs check
node scripts/nsh.mjs examples/flow-studio-rs test
node scripts/nsh.mjs examples/flow-studio-rs test --target macos Visual.test.tsx   # saves shots/studio-{light,dark}.png
cargo fmt --check && cargo clippy --all-targets -- -D warnings   # inside examples/flow-studio-rs
node scripts/check-example-parity.mjs
```

The visual test draws nothing headless, so it only saves the PNGs on a real
target. The Rust `Headless` driver has no screenshot step; its captures are
the TSX-shaped `Visual.test.tsx` run through `nsh test`, exactly like the
TSX studio's.

## Known limits

- The canvas's own press targets are covered by node/edge content in the
  headless test harness; tests drive selection through the palette and the
  inspector's demos instead, and the library's own interaction tests cover
  the gestures.
- Desktop and web are the targets; a phone layout is out of scope for this
  example.
- The store mirrors the controller by refreshing after its own writes and
  after the canvas's change events, because a Rust host cannot subscribe
  to the controller's listener callbacks (see `PARITY.md`). The visible
  behavior is the TSX studio's; the mechanism is the adaptation.

## Accessibility

- Every icon-only control has an accessible label; the `ui` icon component
  hides decorative glyphs from screen readers.
- Tabs are real `Tab`s in one `Tabs` list; toggles are `Switch`/`Toggle`;
  selects are `Select`; rows are `button`s.
- Keyboard: Tab through regions, arrows inside tab lists and toggle groups,
  Enter/Space activate, Escape closes popups. The canvas adds arrow movement,
  focus stops for nodes/edges and Backspace/Delete.
- Status is never color alone: the run state has text, the node state has a
  spinner plus the edge bar, and the wiretap names each event.
