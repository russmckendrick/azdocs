# Desktop design language

The desktop app should look and behave like a native app: a see-through sidebar,
one toolbar, the system typeface, neutral greys in light and dark, and colour kept
for data, signals, selection and actions.

This page is the only written description of the look. It covers the desktop app
alone: PDF and Word use the selected [document theme](themes.md).

| Where | What it holds |
|---|---|
| This page | The rules and the reasons for them |
| [tokens.css](../../desktop/gpui/assets/tokens.css) | Every colour value. Nowhere else states one |
| [design.html](design.html) | Swatches, type and marks, because Markdown cannot show a colour. Generated, so never edit it |
| [Map contract](../development/desktop-relationships.md) | What a map must show and how links are drawn |

After changing a token, rebuild the swatches. CI runs the second command.

```sh
python3 docs/reference/tools/build_design_sheet.py
python3 docs/reference/tools/build_design_sheet.py --check
```

## Rules that get broken most

- **The sidebar is a sidebar.** It is one plain sheet, full height and flush to the
  window's edges. Never inset it, round it or float it as a card.
- **The Overview shows each figure once.** Before adding one, check that it is not
  already on the page. Put a count in the link that opens its list. History over
  time belongs in Timeline, because most people hold few snapshots.
- **Colour means something.** Blue is for actions, links and selection. Other colour
  is for data and signals. Orange always means medium severity or a warning, so a
  plain series is never orange.
- **A selected row is solid `--az-selection` with white text.** The open place in the
  sidebar is a neutral fill. Neither is ever a coloured bar.
- **One filled button on each surface.** The rest are quiet pills or links.
- **Nothing below 11px**, and no numbering on figures or headings. A picture of a page,
  such as a cover in Publish, is a picture: its text is as small as the page is.
- **Dark is tuned, not inverted.** Read a token; never write a colour in Rust.

## Frame

The sidebar holds five places, Overview, Estate, Review, Publish and Snapshots, then
Settings, with the tenant at the foot. It is 212px wide and folds to icons, at 64px,
or 99px on macOS so that the window controls still fit with an even margin.

The toolbar is 52px high. It has back, forward and history, the place with the
snapshot date under it, the views of the place as segments, and **Find anything**.
There is no title bar or status bar. A new view joins a place: it does not get a
sidebar row, a toolbar button or a second menu.

The smallest window is 960 × 590. The four Snapshots views, a long tenant name and
the collection warning must all fit there.

### What is behind the sidebar

| System | Material |
|---|---|
| macOS 26 and later | Liquid Glass |
| Earlier macOS | Blur |
| Windows 11 | Mica |
| Linux and older Windows | A solid colour |

A tint lies over the material. **Glass opacity** in Settings changes it for every
window, and the standard level is the thinnest that keeps text at AA over a black or a
white desktop. Everything beside the sidebar is opaque. GPUI cannot blur inside a
window, so menus, popovers and the Find panel are solid.

## Modes

Settings offers System, Light and Dark. The choice applies to the whole window, maps
and charts included. Severity and category colours keep their meaning in both. The two
dark blocks in `tokens.css` must agree; the sheet's script fails if they do not.

## Tokens

| Token | Role |
|---|---|
| `--az-canvas` | The ground that cards and grouped panels sit on |
| `--az-sheet` | The toolbar and the ground of a list |
| `--az-surface-1`, `--az-popover` | Cards and grouped panels; menus and floating panels |
| `--az-surface-3` | Tracks, quiet buttons, fields for stored values |
| `--az-hover`, `--az-selected` | A row under the pointer; the open place and pressed buttons |
| `--az-segment` | The chosen segment |
| `--az-text-primary`, `-secondary` | Text; captions and second lines. There is no third level |
| `--az-edge`, `--az-border`, `--az-border-subtle` | The ring round a card; a control that takes text; the line between rows |
| `--az-primary` | Links and icons that act |
| `--az-primary-fill` (`-hover`, `-active`), `--az-on-primary` | Filled buttons and active filters, and the text on them |
| `--az-selection` | A selected row |
| `--az-success`, `-warning`, `-danger`, `-info`, `-neutral` | Signals, for dots, bars and rings |
| `--az-success-text`, `-warning-text`, `-danger-text` | The same signals as words |
| `--severity-*` | The severity set, taken from the signals |
| `--az-resource`, `-findings`, `-governance`, `-relationship` | Series that carry no signal |
| `--az-sidebar-glass`, `--az-sidebar`, `--az-sidebar-plain` | The tint over glass, the tint over a blur or Mica, and the solid colour |
| `--az-sidebar-muted`, `--az-sidebar-icon` | Second lines and icons in the sidebar |
| `--cat-*`, `--kind-*` | Service categories; relationship kinds |
| `--code-*` | The covers of Bicep, Terraform and Azure CLI. The same in both modes |
| `--graph-*`, `--chart-*`, `--map-*` | Maps and charts |

`theme.rs` reads hex only, so write a translucent colour as `#rrggbbaa`.

### Signals and severity

High is danger, medium is warning, low is info and info is neutral. Always write the
word or the count beside the colour. The bright signal colours are for shapes; a word
takes its `-text` tone, which stays readable on every surface.

### Categories

The `--cat-*` set has a fixed order that charts never cycle; the tail folds into
*Other*. Check both modes with a colour-vision simulation when changing it.

## Type

macOS and Windows use the system typeface, and Linux the bundled Inter. Apple's fonts
and SF Symbols may not be bundled. ARM ids, hashes and stored values use a monospace
face. The PDF has [its own fonts](themes.md#fonts).

| Role | Size | Weight |
|---|---:|---:|
| Overview figure | 36 to 48px | 700 |
| Figure in a ring | As large as clears the ring | 700 |
| Count in a list on the Overview | 20px | 600 |
| Page or tenant title | 20px | 600 to 700 |
| Inspector title | 17px | 600 |
| Toolbar title and card heading | 15px | 600 |
| Running text, rows, buttons, fields | 13px | 400 |
| Heading above a panel, table heading | 11px | 600 |
| Caption, second line | 11 to 12px | 400 |

Size and weight carry the hierarchy first, then the two text levels.

## Structure

- **Spacing** is in steps of 4px.
- **Corners** are 8 to 9px on rows, 10px on grouped panels, 12px on cards and 16px on
  floating panels. Buttons, filters, segments, search fields and chips are pills.
- **Lines** are half a point wide. A line between rows starts where their text starts.
- **Depth**: a card has a hairline edge and a very soft shadow in light, and no shadow
  in dark. Only floating panels and menus have a stronger one, and the covers in
  Publish, which are sheets of paper on the canvas.
- **Motion** takes 120 to 180ms with `cubic-bezier(.2,.8,.2,1)`, and the reduced-motion
  setting removes it.

## Components

- **Overview cards** are for the Overview. Other places use lists, maps and grouped
  panels, so that they stay dense. Review is the one exception, below.
- **Review charts** are cards in the panel beside the list, never above it: the list
  keeps its height. Selecting a row puts the inspector in their place, and closing it
  brings them back. Every bar and cell is a filter, and its number is what a click
  gives. A chart leaves out its own filter, so the other choices stay in view. Text
  starts under the heading, and the numbers of a column share one right edge.
- **Publish** shows what you will get before what you can set. The left side is pictures
  of the real thing, a cover or the first lines of the code, large enough to choose by
  looking. The chosen one has a ring in `--az-primary` and its name under it. The right
  side is one column of options that ends with where to save and the one filled button.
  The covers are drawn by the library that writes the files, so do not draw another.
- **Lists** have inset, rounded rows on the sheet. The Azure icon is 20px, with the
  name and a second line beside it. On a selected row every colour turns white.
- **Inspectors** have the icon, name and type centred at the top, then grouped panels
  under small headings, as in System Settings.
- **Forms and settings** are grouped panels in one centred column on the canvas.
- **Buttons** are filled for the main action, a quiet grey pill for the rest, and blue
  text with an arrow for a link to another view.
- **Filters** are pills that fill with blue when on. **Views** and other choices of one
  are segments.
- **Priority findings** sit on a light tint of their severity, with the word at the end.
- **Stored values**, such as JSON and ARM ids, are monospace on a quiet track.
- **Tooltips** name icon buttons and cut-off text. Nothing essential is only there.
- **Collection** shows what is really happening: the stage, queries done, rows and
  failures.
- **Empty and error states** say what happened and whether the data is still usable.
  They have no illustrations.

Azure's official icons identify real resources in the content. Navigation and controls
use Lucide outline icons. Do not mix in another set. The azdocs mark has a light and a
dark version; see [its rules](../marks/USAGE.md).

## Maps

The [map contract](../development/desktop-relationships.md) covers what a map must show.
The regions view draws the bundled Natural Earth coastline as a globe or a flat map,
offline. Pins stay on their published coordinates from `data/azure_regions.toml`.
Regions in use are solid with a count and others are hollow. A location the catalogue
cannot place is listed, never dropped.

## Accessibility

The target is WCAG 2.2 AA in both modes. Tests in `theme.rs` check text on every
surface, and sidebar text over a black and a white desktop. Every control has to show
focus and work from the keyboard, no finding may rely on colour alone, and an icon
button needs a name.
