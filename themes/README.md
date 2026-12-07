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

The file is shadcn's `cssVars`, the form shadcn and tweakcn export:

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
  library only reads the roles listed above.

Everything in the file is optional and applies over NSH's default theme, so a
file with only `{ "cssVars": { "light": { "primary": "#2563eb" } } }` changes
the primary color and keeps every other default.

## Omitting it

Without `"theme"` the app is drawn with NSH's `neutral` theme. That is the
look this library's default screenshots use, so a theme file is a choice, not
a requirement.

## Changing it while the app runs

An app can switch themes at runtime with `setTheme(theme)` and restore the
built one with `setTheme(null)` from `nsh`; the gallery's theme button is the
example. The library only reads `theme()` reactively, so every surface follows
the new tokens.

## Override only the flow surfaces

Every surface reads an optional `nshf-*` token first and its role second, so a
theme can restyle just this library. No key is required; anything left out
keeps the role look.

| Token                            | Fallback           |
| -------------------------------- | ------------------ |
| `nshf-node-background`           | `card`             |
| `nshf-node-foreground`           | `card-foreground`  |
| `nshf-node-border`               | `border`           |
| `nshf-node-border-selected`      | `primary`          |
| `nshf-node-halo`                 | `ring`             |
| `nshf-edge-stroke`               | `primary`          |
| `nshf-edge-stroke-selected`      | `primary`          |
| `nshf-edge-width` (number)       | 1                  |
| `nshf-handle-fill`               | `primary`          |
| `nshf-handle-border`             | `background`       |
| `nshf-selection-fill`            | `primary`          |
| `nshf-selection-stroke`          | `ring`             |
| `nshf-background-pattern`        | `border`           |
| `nshf-grid-gap` (number)         | 20                 |
| `nshf-grid-size` (number)        | 1 (6 for crosses)  |
| `nshf-marker`                    | `border`           |
| `nshf-minimap-node`              | `muted-foreground` |
| `nshf-minimap-mask`              | `background`       |
| `nshf-chrome-padding` (number)   | 10                 |
| `nshf-chrome-radius` (number)    | `radius`           |
| `nshf-chrome-text-size` (number) | 12                 |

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
