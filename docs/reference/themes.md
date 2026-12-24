# Themes

Themes are data. A theme is a TOML file that supplies **values** — colours, a
type scale, and a choice from a closed set of layout strategies. Every emitter
implements each strategy once and branches only on those values, so a new
theme is a new TOML file, never new Rust.

```toml
# azdocs.toml
[branding]
theme = "azure"
```

`azure` is the default when `theme` is omitted, and the one theme that ships with
azdocs. Add another when an organisation needs its own document system. The desktop's
Reports & IaC page draws the real covers in the theme, and shows a **Style** picker once
there is more than one.

Built-in themes live in `data/themes/` and are embedded in the binary. Drop
files into `<config dir>/azdocs/themes/` to add your own or replace a built-in
of the same name — the same drop-in pattern as
[`queries.d/`](../usage/queries.md#custom-queries). An unknown theme name is an error
that lists the names that do exist.

`azure` is the desktop app in print: white pages, quiet grey panels, colour kept for
data, and a full-bleed cover in a colour of its own for each report.

Themes drive the PDF, Word, PowerPoint, HTML report, docs site and Excel workbook. The
Markdown and CSV outputs are deliberately unstyled.

## Colour expressions

Palette values are expressions over the two `[branding]` colours, so a theme
adapts to the brand instead of hardcoding hex:

| Form | Example |
|---|---|
| Literal | `"#0078d4"` |
| Branding reference | `"$primary"`, `"$accent"` |
| `lighten(colour, 0..1)` | `"lighten($primary, 0.88)"` — blend toward white |
| `darken(colour, 0..1)` | `"darken($primary, 0.2)"` — blend toward black |
| `mix(from, to, 0..1)` | `"mix($primary, #ffffff, 0.9)"` |
| `readable_on(colour)` | `"readable_on($primary)"` — white or near-black, whichever has more contrast |

Colour arguments may themselves be calls, so a theme that derives its primary
keeps the text on it legible: `readable_on(darken($primary, 0.25))`.

`readable_on` is the reason a pale `primary_color` does not produce
white-on-white table headers. Use it for any colour drawn **on top of** a
brand colour.

## Schema

Every key has a default, so a theme file only states what it changes. A key you
leave out takes the value shown here, which is close to `azure`. Unknown keys are an
error, so a typo fails loudly rather than being ignored.

```toml
title = "Acme"            # display name in the desktop picker; defaults to the file stem
description = "One line, shown in the theme listing."

[palette]
primary       = "#1d1d1f"                 # headings and filled headers; "$primary" follows the brand
primary_dark  = "#1d1d1f"
primary_tint  = "#f5f5f7"
accent        = "$primary"                # links, section names, highlights
accent_tint   = "lighten($primary, 0.9)"
on_primary    = "#ffffff"                 # text on a primary fill
band          = "#0b56dc"                 # cover band/block
on_band       = "#ffffff"                 # everything set on a cover
ink           = "#1d1d1f"
muted         = "#606065"
rule          = "#dcdce0"
surface       = "#ffffff"
zebra         = "#f5f5f7"                 # alternating row fill
card          = "$zebra"                  # the panels behind charts, lists and tables
bar           = "$muted"                  # single-series chart bars
bar_track     = "$zebra"                  # the track behind every bar

# Service-family charts, one colour per family.
[palette.series]
network = "$muted"
compute = "$muted"
data = "$muted"
identity = "$muted"
monitoring = "$muted"
integration = "$muted"
other = "$muted"

# Outcomes. A word always says the same.
[palette.status]
pass = "$primary"
fail = "$accent"
unknown = "$rule"

# The resource-locations world map. Land shades from `land` (north) to
# `land_south`; an empty `marker_ring` draws no halo.
[palette.map]
sea = "$zebra"
land = "$rule"
land_south = "$rule"
coast = "$surface"
grid = "$rule"
marker = "$accent"
marker_ring = ""
leader = "$muted"                          # line from a displaced marker to its region

# One block per severity: high, medium, low, info.
[palette.severity.high]
text = "#c0000e"
fill = "#ffe6e5"
mark = ""                                  # bars, dots and cells; empty takes `text`

# One block per cover: infrastructure, findings, full, appendix.
[palette.covers.infrastructure]
top = "$band"
bottom = "darken($band, 0.4)"
sheet_1 = "lighten($band, 0.12)"
sheet_2 = "lighten($band, 0.26)"
sheet_3 = "lighten($band, 0.42)"

[typography]
serif      = "Inter"          # display face for covers, headings and figures
sans       = "Inter"          # working face for PDF + HTML (see Fonts below)
mono       = "IBM Plex Mono"
docx_serif = "Arial"          # Word and PowerPoint resolve these on the reader's machine
docx_sans  = "Arial"
docx_mono  = "Courier New"
base_pt = 11.0
small_pt = 9.0
table_pt = 9.0
table_header_pt = 9.0
title_pt = 32.0
subtitle_pt = 14.0
h1_pt = 20.0
h2_pt = 15.0
h3_pt = 12.0
stat_value_pt = 22.0
stat_label_pt = 9.0
line_height = 1.45
heading_weight = 400          # a family without this weight takes its nearest
title_weight = 400
title_tracking_em = 0.0       # letter spacing of a cover title

[layout]
cover = "poster"          # poster | band | block
table = "card"            # card | solid-header | banded
stat  = "bare"            # card | outline | bare
heading_numbering = false
zebra_rows = false
rule_pt = 0.5
radius_pt = 3.0
table_inset_pt = 6.0
cover_band_pt = 0.0
cover_background = ""     # an A4 SVG drawn behind the cover; see Cover artwork
slide_background = ""     # the same for a presentation, 16:9
```

### Layout strategies

These three keys are the contract between data and code. Each emitter
implements all of the variants; a theme picks one.

| Key | Variant | Effect |
|---|---|---|
| `cover` | `poster` | The whole sheet in the report's own colour, large title at the foot |
| | `band` | Colour band across the top, content left-aligned below |
| | `block` | Colour block with a reversed-out title |
| `table` | `card` | Rows on a rounded panel, header in small quiet type |
| | `solid-header` | Filled header with reversed text, full grid |
| | `banded` | Tinted header, horizontal rules only |
| `stat` | `card` | Tinted card with an accent top rule |
| | `outline` | Box with a thin outline |
| | `bare` | No box: value over label |

## Cover artwork

`cover_background` names an A4 portrait SVG that is drawn full-bleed behind the
cover. It fills the whole sheet behind a `poster` or `block` cover and the strip at
the top of a `band` cover (cropped from the artwork's head), in place of the flat
fill. `slide_background` is the same for the covers of a PowerPoint deck, as a 16:9
SVG. The cover type sits on both in `on_band`, at the lower left, so the artwork
must keep that colour legible there.

Built-in artwork lives in `data/themes/backgrounds/`: `azdocs-sheets.svg` and
`azdocs-sheets-wide.svg` (three sheets leaning over the report's colour) and
`azure-gradient.svg` (navy to Azure, unused by the built-in theme). Drop your own
into `<config dir>/azdocs/themes/backgrounds/`; a file with the same name replaces
the built-in.

Artwork can follow the theme and branding colours: a double-braced palette name
is replaced with that resolved colour before rendering. For example,
`stop-color="{{accent}}"` becomes the brand accent. The names are the light
palette fields `primary`, `primary_dark`, `primary_tint`, `accent`, `accent_tint`,
`on_primary`, `band`, `on_band`, `ink`, `muted`, `rule`, `surface` and `zebra`, and
the colours of the report's own cover: `cover_top`, `cover_bottom`, `cover_sheet_1`
to `cover_sheet_3`, and `cover_foot_1` to `cover_foot_3`, which are the sheets where
they fade out. An unknown name, or a missing file, is an error rather than a silent
fallback.

The PDF embeds the SVG as vector artwork. Word has no per-page background, so
the DOCX rasterises it at 120 dpi and anchors it to the page, behind the text,
from the cover's first paragraph. It is deliberately not in a header: Word
greys header content out while you edit, which would wash the cover out.

## Fonts

Azure sets the PDF in the bundled [Inter](https://rsms.me/inter/), with IBM Plex Mono
for identifiers, and Word and PowerPoint in Arial and Courier New, which come with
Office. Font resolution is offline. The HTML report asks for the same families and falls
back to the system's. Bundled faces are under the SIL Open Font License 1.1, and
[IBM Plex](https://github.com/IBM/plex) Sans is there for themes that name it.

A fixed snapshot, theme and font files produce the same PDF content every time.

To use a different typeface in the PDF, point `[branding] font_dir` at a
directory of `.ttf`/`.otf` files and name the family:

```toml
[branding]
font_dir = "fonts/"          # relative to this config file
font_family = "Acme Grotesk"
mono_family = "Acme Mono"
```

**Word is different.** OOXML names a font and resolves it on the reader's
machine, and azdocs cannot embed fonts into a `.docx`, so naming a typeface
nobody has installed lands back at a Word default. If your organisation deploys its
own typeface, override the three `docx_*` keys in a user theme. PowerPoint uses the
same three.

## Native renderer differences

PDF and Word receive the same semantic `PrintDocument`, including heading
numbering, the sheets between parts, captions and severity roles. Their layout
engines still have unavoidable differences:

- Typst embeds the configured fonts; Word resolves `docx_serif`, `docx_sans`
  and `docx_mono` locally and may reflow the document after editing.
- Word has no page background for one page. Cover artwork is anchored to the page
  instead, so it bleeds in both. Without artwork, a `block` cover fills the sheet in
  the PDF and the printable area in Word.
- PDF and Word comparison tables repeat their headers. The DOCX emitter adds
  `w:tblHeader` to header rows in the packaged OOXML.
- Page breaks and total page counts may consequently differ; content,
  hierarchy, labels, captions and diagram selection do not.

## Adding a theme

Copy a built-in as a starting point, edit, and select it:

```bash
mkdir -p ~/.config/azdocs/themes && cp data/themes/azure.toml ~/.config/azdocs/themes/acme.toml
```

```toml
[branding]
theme = "acme"
```

On macOS the config directory is
`~/Library/Application Support/azdocs/`; on Windows `%APPDATA%\azdocs\`.

Next: [Labels](labels.md)
