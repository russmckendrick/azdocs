# Desktop design language

A navy navigation frame around workspaces for inspecting Azure inventory,
diagrams and audit evidence.

The palette applies to the desktop app. PDF and DOCX use the selected
document theme. The [design sheet](design.html) is generated from
[tokens.css](../../desktop/gpui/assets/tokens.css) and the marks manifest by
[build_design_sheet.py](tools/build_design_sheet.py).

## Frame

One title bar holds back and forward, the tenant and the snapshot on the left, and
**Find anything** on the right. The sidebar holds five places, Overview, Estate,
Review, Publish and Snapshots, with Settings at the bottom, and folds to icons in
narrow windows. A place with several views lists them in one bar above the
workspace; that bar also holds the action belonging to them. A new view joins a
place. It does not get a sidebar row, a title bar button or a second menu. On macOS the frame leaves room for the window
controls. The status bar names the open database.

## Modes

Settings offers Light, Dark and System. The frame stays navy in every mode; the
workspace, maps and charts follow the choice. Selection, severity and graph
colours keep their meaning across the app. Both dark token blocks in the
stylesheet must agree.

## Tokens

Values belong to `tokens.css`; the generated [design sheet](design.html)
shows the light and dark swatches.

| Token | Role |
|---|---|
| `--az-canvas` | workspace ground — never pure white; `--az-canvas-glow` is the barely-there cool wash near the header |
| `--az-surface-1` … `-3` | cards and the command bar; raised controls; evidence blocks, tracks and chips |
| `--az-hover` / `--az-selected` | rows under the pointer; the selected row, tab, tree node or control |
| `--az-text-primary` / `-secondary` / `-muted` | headings, values and running text; supporting copy, icons and captions; placeholders and micro metadata |
| `--az-border` / `-subtle` / `-strong` | card and control boundaries; row separators; hover and focus boundaries |
| `--az-primary` (`-hover`, `-active`, `-soft`) | blue or cyan for links, selected navigation, series and focus |
| `--az-primary-fill` (`-hover`, `-active`) + `--az-on-primary` | filled buttons and their contrasting text |
| `--az-success` / `-warning` / `-danger` / `-info` / `-neutral` | signals, always paired with a word or icon |
| `--severity-high` … `-info` | the severity set, aliased onto the signals |
| `--az-resource` / `-governance` / `-relationship` | supporting accents: KPI tints for resources, tags and stored connections |
| `--az-sidebar` (`-elevated`, `-hover`, `-selected`, `-text`, `-text-strong`, `-muted`, `-border`, `-badge`, `-focus`) | the navigation frame |
| `--cat-*`, `--kind-*` | the category chart set and relationship kind classes |
| `--graph-*`, `--chart-*`, `--map-land` | the topology plate, chart grid and axis text, the understated map land |
| `--space-*`, `--r-*`, `--control-h*`, `--motion`, `--ease` | the 4px spacing scale in rem, radii, control heights, motion |

### Category / chart set

Fixed order, never cycled — the top slots of the app's Rust
`category_color()` set. Charts fold the tail into *Other*; type dots
elsewhere may use the full set. Check both mode palettes against their
surfaces and with colour-vision deficiency simulation when changing them;
labels must retain the meaning without colour. Only the storage slot changes
in dark. Relationship kind classes (`--kind-network` green, `structure`
blue, `data` violet, `identity` orange-red, `monitoring` amber) map onto the
same set.

### Severity

High = danger, medium = warning, low = info, info = neutral. Always
combine icon, colour and the word or count; the severity counts also exist
in text outside every chart. Rows referenced by open findings carry a
dagger (†) in every table.

## Type

Inter is bundled in `desktop/gpui/assets/` and is the whole interface face;
machine values (ARM ids, subscription ids, hashes, raw values) use a monospace
face. The PDF keeps its own faces
(see [Fonts](themes.md#fonts)); IBM Plex Serif stays vendored in
`data/fonts-pdf/` only because `src/report/pdf.rs` embeds it.

| Role | Size | Weight | Line height |
|---|---:|---:|---:|
| Page title | 24px | 650 | 1.2 |
| Section heading | 16px | 650 | 1.35 |
| Card heading | 14px | 600 | 1.3 |
| KPI value | 26px | 650 | 1.15, tabular numerals |
| Body | 13px | 400 | 1.4 |
| UI control | 12px | 500 | 1.4 |
| Secondary | 11px | 400 | 1.4 |
| Label | 11px | 600 | tracked `0.08em` caps |
| Mono | 11px | 400 | ARM ids, tags, deltas, query names |

Graph geometry uses canvas coordinates and has its own zoom controls.

## Structure

- **Spacing** uses a 4px base: `4 · 8 · 12 · 16 · 20 · 24 · 32 · 40 · 48`
  (`--space-1` … `--space-12`). Avoid arbitrary values unless a native
  control dictates them.
- **Radii**: 5px badges and chips, 7px inputs, buttons and dropdowns, 8px
  menus, 10px cards, 12px large panels, 14px dialogs. Pills only for true
  statuses, filters and tags.
- **Depth**: cards sit only slightly above the canvas — surface-1, one
  `--az-border` hairline, a 10px radius and a whisper of shadow in light
  (`--az-shadow-card`), none in dark. Menus and dialogs use
  `--az-shadow-pop`. Rules are 1px hairlines; there are no heavy ink rules.
- **Controls** are 32px tall by default (28px compact, 36px prominent), with
  a 7px radius, one hairline and 12–14px text. Dropdown menus use an 8px
  radius, 6px internal padding and 32–36px rows.
- **Motion** is subtle: 120–180ms with `cubic-bezier(.2,.8,.2,1)`, for
  panel opening, hover states, navigation selection, topology zoom and menu
  appearance. KPI values and charts are never animated on page entry; they
  ease only when their data changes. Reduced motion removes the animations.
- **Focus** is `2px solid` Azure blue with a 2px offset (`#2997ff` on the
  navy frame), never only a background change.

### One job per workspace

The view bar names the workspace, so start it with controls or data. Panes meet
at hairline dividers and scroll on their own. What each workspace holds is in the
[desktop guide](../usage/desktop.md#workspaces). Relationships lead straight to
the records and maps behind them, and Back restores the record or map before.

## Components

- **Buttons** come in three levels: primary (high contrast fill and label,
  one per surface, so nothing competes with *Collect snapshot*), secondary
  (bordered neutral, e.g. *Open data*) and tertiary (text with an arrow, e.g.
  *View inventory →*).
- **Tables** are clean and flat: 12px semibold muted headers, 48–56px rows,
  `--az-hover` under the pointer, `--az-selected` when selected, and never a
  rounded rectangle per row. The resource name cell stacks the Azure icon
  (20px), the name and the human-readable type; the raw Microsoft type
  appears on the record. The **Signals** column surfaces concrete counts
  (findings, relationships) with tooltips, or the subdued word *Quiet*.
- **Filters** occupy a dedicated row above a dataset as 36px selects; a
  *Clear filters* text action appears only once something is applied.
- **Search results** are a command palette: 8px radius, a tracked group
  heading, 36px rows, the active row in `--az-selected`.
- **Tag chips** are mono on `--az-surface-3` with a 5px radius; a missing
  required tag is a dashed danger outline. Header badges (location, kind,
  counts) share the 5px badge radius.
- **Evidence blocks** (stored JSON, ARM ids) are mono on `--az-surface-3`
  with a subtle hairline — never a dark backplate in light mode.
- **Tooltips** cover
  truncated names, icon-only buttons, relationship types, chart points, Azure
  types and signal counts; essential information never lives only there.
- **Collection** shows
  real activity — stage, query progress, rows, failures and the latest query
  while it runs. **Empty** and **error** states stay technical:
  what happened, what was affected and whether the collected data remains
  usable, with no illustrations.

### Azure iconography

Official resource icons identify Azure entities everywhere in the workspace
and are never overpowering: 20px in table rows, 22px in cards and KPI
containers, 22–28px on the topology canvas, 32px on a record's header. UI
controls use Lucide outline icons; Fluent, Font Awesome, emoji and custom
cartoon icons are not mixed into the same context.

## Maps

What a map must show, how links are drawn and the defects to keep out are in the
[map contract](../development/desktop-relationships.md).

The regions view draws the bundled Natural Earth coastline as a globe or a flat
map, offline. Pins stay on their published coordinates, from
`data/azure_regions.toml`. Regions in use have solid markers with counts; others
are hollow. A location the catalogue cannot place is listed, never dropped.

## Accessibility

The target is WCAG 2.2 AA: body text at or above 4.5:1, large text at or
above 3:1, a visible focus state on every control, findings never conveyed
by colour alone, a text or tooltip equivalent for every chart, labelled
icon-only actions and targets of at least 32×32px. The one knowing
exception is the primary button: the specified Azure blue under a white
13px label measures about 4.3:1, marginally under AA; darken
`--az-primary-fill` to the hover shade if that ever needs to be strict.
