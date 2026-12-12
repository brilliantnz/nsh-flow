# Themes

`default.json` is an optional starting point: a neutral look written in the
theme file format NSH reads. It is not installed by the library and no
component depends on it; the library draws with the app's theme, which
defaults to NSH's own `neutral` theme when the app sets none.

## Point `nsh.json` at it

`nsh.json`'s `"theme"` takes a path relative to `nsh.json`:

```json
{
  "name": "My App",
  "id": "com.example.my-app",
  "theme": "themes/default.json"
}
```

Copy `themes/default.json` into the app and edit its values; the file above
shows the usual location.

## Or inline its `cssVars`

`"theme"` also takes the theme object itself:

```json
{
  "name": "My App",
  "id": "com.example.my-app",
  "theme": {
    "cssVars": {
      "theme": { "radius": "0.5rem" },
      "light": { "primary": "#2563eb", "border": "#93c5fd" },
      "dark": { "primary": "#60a5fa", "border": "#1e40af" }
    }
  }
}
```

## Format

The file uses the `cssVars` theme format:

- `cssVars.theme` applies in both appearances (the corner radius lives here).
- `cssVars.light` and `cssVars.dark` are the two appearances. A value set in
  `light` only is used in both.
- Names are semantic roles, not component names: `background`, `foreground`,
  `card`, `card-foreground`, `popover`, `popover-foreground`, `primary`,
  `primary-foreground`, `secondary`, `secondary-foreground`, `muted`,
  `muted-foreground`, `accent`, `accent-foreground`, `destructive`, `border`,
  `input`, `ring` and `radius`.
- Values are CSS values: colors (`#rrggbb`, `oklch(...)`, `var(--ring)`), and
  lengths in `rem` or `px` for `radius`. An app may add its own names; this
  library reads the roles listed above plus the optional `nshf-*` tokens
  below.

Everything in the file is optional and applies over NSH's default theme, so a
file with only `{ "cssVars": { "light": { "primary": "#2563eb" } } }` changes
the primary color and keeps every other default.

## Omitting it

Without `"theme"` the app is drawn with NSH's `neutral` theme. That is the
look this library's default screenshots use, so a theme file is a choice, not
a requirement.

## Changing it while the app runs

An app can switch themes at runtime with `setTheme(theme)` and restore the
built one with `setTheme(null)` from `nsh`. The library only reads `theme()`
reactively, so every surface follows the new tokens.

## Override only the flow surfaces

Every surface reads optional `nshf-*` tokens first, then its role, so a theme
can restyle just this library surface by surface. No key is required: a token
left out keeps exactly the look the library ships today, and a component prop
that names its own ink always wins over the token. The fallback column is the
role (or number) an unset token resolves to; the last column says what the
token paints.

### Node

| Token                        | Fallback           | Paints                      |
| ---------------------------- | ------------------ | --------------------------- |
| `nshf-node-background`       | `card`             | Built-in node box fill      |
| `nshf-node-foreground`       | `card-foreground`  | Built-in node text          |
| `nshf-node-border`           | `border`           | Idle node border            |
| `nshf-node-border-hover`     | `nshf-node-border` | Node border while hovered   |
| `nshf-node-border-selected`  | `primary`          | Node border when selected   |
| `nshf-node-group-background` | transparent        | Group container fill        |
| `nshf-node-group-border`     | transparent        | Group container border      |
| `nshf-node-halo`             | `ring`             | Ring around a selected node |
| `nshf-halo-width` (number)   | 4                  | Halo spread, in flow points |

The hover border chains hover token, then `nshf-node-border`, then the
`border` role, so hovering changes nothing until a theme sets the hover
token (a group's hover border chains hover token, then
`nshf-node-group-border`, then transparent). A group node paints transparent
until its two tokens are set — except a selected group, whose border takes
`nshf-node-border-selected` (fallback `primary`) idle and hovered; a group
never draws the halo.

### Edge and connection

| Token                            | Fallback                  | Paints                                     |
| -------------------------------- | ------------------------- | ------------------------------------------ |
| `nshf-edge-stroke`               | `muted-foreground` at 55% | Default edge line                          |
| `nshf-edge-stroke-selected`      | `primary`                 | Selected, hovered or focused edge line     |
| `nshf-edge-width` (number)       | 1                         | Edge line width, in flow points            |
| `nshf-edge-label-color`          | `card-foreground`         | Edge label text                            |
| `nshf-edge-label-background`     | `card`                    | Edge label background box                  |
| `nshf-connection-stroke`         | `muted-foreground`        | In-progress connection line while dragging |
| `nshf-connection-width` (number) | 1                         | Connection line width, in flow points      |
| `nshf-marker`                    | `muted-foreground`        | Default marker ink (full opacity)          |

The in-progress connection line reads its style prop first, then these
tokens, then the `muted-foreground` role at 1 point. Selected, hovered and
keyboard-focused edges share the bright `nshf-edge-stroke-selected` ink;
every other edge paints the dim default above. An edge label's `color` prop
wins over `nshf-edge-label-color`, and `showBg={false}` still forces the
label box transparent. A marker's own color wins over `nshf-marker`, and the
view's `defaultMarkerColor` sits between the two.

### Handle and selection

| Token                                  | Fallback     | Paints                                                                       |
| -------------------------------------- | ------------ | ---------------------------------------------------------------------------- |
| `nshf-handle-fill`                     | `primary`    | Handle dot fill; ring-variant stroke when set                                |
| `nshf-handle-border`                   | `background` | Handle dot ring; ring-variant center fill                                    |
| `nshf-handle-size` (number)            | 8            | Dot-variant handle diameter, in flow points                                  |
| `nshf-handle-ring-size` (number)       | 8            | Ring-variant handle diameter, in flow points                                 |
| `nshf-handle-hit-slop` (number)        | 10           | Hit area past the painted dot on every side (a handle's `hitSlop` prop wins) |
| `nshf-selection-fill`                  | `primary`    | Selection marquee fill                                                       |
| `nshf-selection-stroke`                | `ring`       | Selection marquee border                                                     |
| `nshf-selection-fill-opacity` (number) | 0.12         | Selection marquee fill opacity                                               |

Handle rects are captured when a handle registers, so a runtime
`nshf-handle-size` change (or `nshf-handle-ring-size` for a ring-variant
handle) applies at the next registration or layout — the same cadence as
every other registration-time value. The painted handle's size and origin
bindings follow the tokens and the `variant` live, and the registered rect
follows on that cadence.
A synthetic fallback handle (a node with no registered handles) stays
zero-size and never reads the token.

A handle's `variant` picks how it paints. The default dot variant fills
the center with the `nshf-handle-fill` ink and rings it with the
`nshf-handle-border` ink at 1 point. The ring variant swaps those roles
at the same 1-point border, with one dimming: its center takes the
border ink, and its stroke takes the connection-state inks while a
connection is in progress, but while idle it falls back to dimmed
`muted-foreground` instead of the dot's fill ink — setting
`nshf-handle-fill` makes the idle ring that ink verbatim. The ring
paints at the `nshf-handle-ring-size` diameter instead of
`nshf-handle-size`.

### Background

| Token                     | Fallback    | Paints                            |
| ------------------------- | ----------- | --------------------------------- |
| `nshf-background-pattern` | `border`    | Pattern ink for every variant     |
| `nshf-background-dots`    | pattern     | Dots variant ink                  |
| `nshf-background-lines`   | pattern     | Lines variant ink                 |
| `nshf-background-cross`   | pattern     | Cross variant ink                 |
| `nshf-grid-gap` (number)  | 20          | Pattern spacing, in flow points   |
| `nshf-grid-size` (number) | 3 (cross 4) | Pattern mark size, in flow points |

Each variant token chains variant, then `nshf-background-pattern`, then the
`border` role; the background's `color` prop wins over all three. The canvas
painter and the shader grid resolve the same chain, so both paths match. The
shipped `default.json` sets `nshf-grid-size` to 1; a cross keeps its own
4-point arm default unless `size` is given explicitly.

### Controls

| Token                                   | Fallback     | Paints                                |
| --------------------------------------- | ------------ | ------------------------------------- |
| `nshf-controls-button-background`       | `card`       | Control button background             |
| `nshf-controls-button-background-hover` | `muted`      | Control button background on hover    |
| `nshf-controls-button-color`            | `foreground` | Control button icon ink               |
| `nshf-controls-button-border`           | `border`     | Control button border (only when set) |

The buttons keep the library's card design (28-point squares, radius, gap,
padding); only these inks are tokenized. There is no button border by
default: setting `nshf-controls-button-border` adds a 1-point edge in its
ink, and leaving it unset keeps the borderless card. There is no hover ink
token: the built-in icons paint on a canvas that no hover state reaches, so
a hovered button's icon keeps the `nshf-controls-button-color` ink.

### Minimap

| Token                                     | Fallback           | Paints                                        |
| ----------------------------------------- | ------------------ | --------------------------------------------- |
| `nshf-minimap-background`                 | `popover`          | Minimap surface                               |
| `nshf-minimap-node`                       | `muted-foreground` | Minimap node boxes                            |
| `nshf-minimap-node-stroke`                | none               | Minimap node box outline (unset: no stroke)   |
| `nshf-minimap-node-stroke-width` (number) | 1                  | Minimap node outline width, in picture points |
| `nshf-minimap-mask`                       | `background`       | Dimmed area outside the viewport              |
| `nshf-minimap-mask-stroke`                | `primary`          | Viewport rectangle outline                    |
| `nshf-minimap-mask-stroke-width` (number) | 1.5                | Viewport outline width, in picture points     |

Each color prop (`bgColor`, `nodeStrokeColor`, `maskStrokeColor`, …) wins
over its token; each width prop wins over its number token. Unset, a node
box has no stroke, exactly as before. When edges show, their lines take the
node stroke ink (the fill when no stroke is set), token included.

### Resize and attribution

| Token                                 | Fallback             | Paints                                     |
| ------------------------------------- | -------------------- | ------------------------------------------ |
| `nshf-resize-background`              | `primary` / `border` | Resize handle edge and resize line stroke  |
| `nshf-resize-handle-background`       | `card`               | Resize handle fill                         |
| `nshf-resize-handle-size` (number)    | 8                    | Resize handle side, in flow points         |
| `nshf-resize-handle-radius` (number)  | 2                    | Resize handle corner radius (zero allowed) |
| `nshf-attribution-background`         | transparent          | Padded box behind the attribution text     |
| `nshf-attribution-text-size` (number) | 12                   | Attribution font size, in points           |

The resizer's `color` prop wins over `nshf-resize-background` on both the
handle edge and the line stroke; unset, a handle's edge is `primary` and a
line's stroke is `border`, as shipped. The handle radius may be zero (square
corners). The attribution background draws a padded box (3 points across,
2 down) only when the token paints; unset, there is no box and no layout
change.

### Built-in node chrome

| Token                            | Fallback | Paints                                   |
| -------------------------------- | -------- | ---------------------------------------- |
| `nshf-chrome-padding` (number)   | 10       | Built-in node padding, in flow points    |
| `nshf-chrome-radius` (number)    | `radius` | Built-in node corner radius              |
| `nshf-chrome-text-size` (number) | 12       | Built-in node label font size, in points |

### Not tokenized

- **Shadows.** Node and controls shadows stay the `sm` preset; expressing
  shadows as tokens is a separate decision and is not built.
- **Border shorthands.** Node and selection borders are a fixed 1-point
  stroke (solid, or dotted for the marquee). The tokens cover their colors
  only; width and style are not variables here.
- **Preset roles.** Surfaces without a role equivalent — hover border,
  group fill and border, and the resize handle fill — carry the real tokens
  above; everything else reads the app theme's roles.

Colors go under `light`/`dark`; numbers under `theme` as lengths (for example
`"nshf-edge-width": "1px"`). For instance:

```json
{
  "cssVars": {
    "light": { "nshf-node-background": "#fff7ed", "nshf-node-border": "#fdba74" },
    "dark": { "nshf-node-background": "#431407", "nshf-node-border": "#9a3412" },
    "theme": { "nshf-edge-width": "2px", "nshf-grid-gap": "24px" }
  }
}
```
