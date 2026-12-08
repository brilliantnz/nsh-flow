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
- Node boxes size to their text: the app estimates the widest of label and
  note and writes an explicit width (120–360), because the canvas has no DOM
  measurement pass. Group boxes keep their resized size.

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
| Theme preset change        | Token colors change natively; no cross-fade (the canvas must stay legible while it changes)  |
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
target; `shots/` is local and gitignored. At the repository root, `pnpm
fmt:check` plus the Cargo checks cover the shared sources.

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
