# Diagram standards

Diagrams are drawn from the snapshot only — never the network — and are
emitted as draw.io, Mermaid, SVG and PNG. This page is the contract every
emitter follows. It exists because the two consumers of a diagram want
opposite things, and the design turns on that split.

## Detail levels

A diagram embedded in a document has a page to respect. A diagram exported on
its own does not. One flag, `DiagramDetail`, decides both.

| | `Summary` | `Full` |
|---|---|---|
| Resources | Aggregated by type (`Storage Account ×13`) | One tile per resource |
| Canvas | Full text-column width, height from the content | Natural, 1400px working width |
| Consumers | PDF, DOCX, HTML report | `azdocs diagram` |

The summary is what makes a 59-resource group fit a page at a readable size.
The full export is what you open in draw.io when you need every name.

```sh
azdocs report  --format pdf        # summarised, page-width canvases
azdocs diagram --type resource-groups --format svg   # full detail
```

## Reports use the shared pipeline

The PDF and Word reports draw two kinds of graph, both picked by
`assets::build_studies`: the peered networks, and the resource groups worth a
picture. A group with a handful of resources, or of one or two types, is a list and
not a picture. `--everything` draws every group that would say more than its list,
largest first, up to `[report] max_group_diagrams`.

They go through the same `page`, `layout`, `route`, `text`, `icons`, `svg` and `png`
components as every other diagram. Report composition must never draw its own cards,
positions, paths or text wrapping for resources and connections. Charts are a different
thing: bars, rings, spans and tiles come from `report/figure`, which draws a closed set of
forms from the theme.

Figures fold known NIC, disk and child attachments with explicit counts, retain named
external group frames, and split large connection sets. Counts describe all resources
represented by an aggregate, not a claim that every member has every drawn connection.

## The workbook

`diagram/workbook.rs` decides which sheets the draw.io file has; `drawio.rs` draws them.

- The first sheet is an **index** (`drawio/index.rs`): every other sheet by name, with
  how much is on it, as a link.
- Then the estate: **Network**, **Private links**, **Security groups** and **Regions**. A
  sheet with nothing to show is left out.
- Then one sheet for each resource group with something in it, in the index's order.

Each sheet has a heading that says what it shows, a link back to the index and, for a
group, a link to it in the Azure portal. Private links and security groups use
`LayoutMode::Columns`: rows on the left joined to what they use on the right, each line
straight across.

## Page sizing

A summary diagram is **exactly the width of the text column** — 680px, the
170mm A4 content box — and as tall as its content needs at that width, capped
at the 250mm page height. `PX_PER_MM` is exactly `4.0`, so one layout pixel is
0.25mm and every integer pixel is an exact millimetre quantity.

The width sets the scale, so every diagram in a report downscales by the same
~0.95 and its labels print at the same size. The height was previously snapped
*up* to a quarter/third/half/full page, which let the height set the scale
instead — every diagram came out a shrunken block adrift in white space.
`PageFraction` survives to name the share a canvas claims (`data-page-fraction`
on the drawing); it no longer imposes it.

A label must reach the shared fitter intact; do not truncate it first.

The title band is a `Full`-export affair. In a report the section heading above
and the figure caption below already name the diagram, so `Summary` drops it
(`DiagramDetail::shows_title`). The legend band is likewise only reserved when
there are boundaries to explain.

## Density rungs

The rung is chosen once per graph from its box count, so a resource type is
never drawn at two sizes in one picture.

| Rung | Boxes | Leaf | Icon | Label | Sublabel |
|---|---|---|---|---|---|
| `comfortable` | ≤ 14 | 152 × 112 | 48 | 11px | shown |
| `compact` | 15–32 | 116 × 88 | 40 | 10px | shown |
| `dense` | > 32 | 88 × 64 | 32 | 9px | shown |

Labels are **fitted, never left to overflow**. A name is wrapped at separators
to the box width, and if it still does not fit it steps down a point at a time
to a floor of 8px before any cut is made — an Azure group name runs past thirty
characters, and `rg-n4-corp-dwh-…` on two tiles that differ only in what was
cut tells a reader nothing. A cut that does happen is always marked with an
ellipsis, which is also the signal the fitter tests. In a container band the
CIDR or count takes at most 40% of the width and shrinks to fit it, so the two
can never overprint.

Padding, gutter and title band decay by 2px per nesting level to a floor —
nested chrome otherwise compounds, and a resource group > VNet > subnet > leaf
shape pays its padding four times. Fonts and leaf sizes never decay.

## Layout

Two passes, in `diagram/layout.rs`:

1. **Measure** — post-order, every subtree at its natural size.
2. **Justify** — pre-order, every row stretched to exactly the width it was
   given, so containers span the sheet instead of huddling in the middle.

Column count is chosen by **lookahead**: halving the measure makes a child
re-flow into a narrower, taller shape, so a parent only goes side-by-side if
that reflow still comes out shorter. Height is the objective. Optimising for a
perfectly filled last row instead made layouts taller to avoid one empty cell.

## Connectors

Right-angled, always. Straight centre-to-centre lines were the original defect:
for a container the centre sits *inside* the box, so a VNet peering erupted
from the middle of a subnet and crossed the icons on its way out.

- **Containment edges are not drawn.** Nesting already says it.
- Edges leave from a **boundary anchor**. The four opposite and four matching side-pairs are
  scored and the one running through the **fewest boxes** wins, ties going to
  the pair geometry suggests. Two tiles in one row are "side by side", so the
  direct line was drawn straight through whatever sat between them; leaving
  through the top and running above the row is clear.
- A leaf is met **under its label** when an edge arrives from below. The label
  sits directly beneath the glyph, so anchoring on the glyph drew the connector
  through the name of the resource it pointed at.
- The **channel slides off** any box it would be drawn through, to the nearest
  free lane between the two anchors — a trunk runs down the gutter between two
  tiles rather than across one.
- Several edges meeting one box **fan out** along that side rather than piling
  onto the midpoint, turning a fan into a bus.
- Mid-segments **snap to an 8px lane grid** and deconflict, so parallel trunks
  stack. A lane adjustment is rejected if it would enter a box; narrow gaps
  keep bends between their boundaries even when shorter than the preferred escape.
- Corners are rounded 8px — what draw.io's own `rounded=1` draws, so the SVG
  and the `.drawio` agree.
- Labels prefer long horizontal segments, with positions scored against fitted node
  text, glyphs, container borders, heading bands and other labels. They stay in connector space rather than being
  shifted blindly into a nearby box.

There is deliberately **no path search**. Every step above is closed-form — a
fixed set of candidates scored against the boxes — because routing is paid once
per edge per diagram and a report renders hundreds of diagrams. A connector may
still cross an unrelated box; that is accepted.

## Zones and containers

A resource group splits into two zones, following the Azure reference
topologies:

- **Virtual network** — pale blue, resources nested in subnets.
- **Not in a virtual network** — white, everything else,
  aggregated by type in `Summary`.

Headers are top-left, not centred: the icon, then the name, with the CIDR or count
right-aligned in the same band in grey. The icon and the legend say what kind it is, so
the name is what the eye lands on. A centred header competes with the content beneath it.

A **neighbourhood** graph (one resource and its direct relationships, as the
desktop's map draws) is built inside its resource group's frame too, with the
subject in the *middle* of the row: nearly every edge ends on it, and from one
end a connector has to cross the tiles in between.

Empty subnets collapse to a **strip** carrying just name and CIDR. The address
space being allocated is worth stating; a full-height empty box reads as a
rendering fault.

Resource tiles are **type-primary**: the Azure display name on top, the
resource name (or `×N`) below. Azure names are long and noisy; the type is
what a reader scans for.

Tiles beyond `MAX_TILES` (11) collapse into a single
`Other resources · N types · ×M` entry.

## Colour

| Element | Fill | Border or line |
|---|---|---|
| Tenant | `#FFFFFF` | `#D2D2D7` |
| Subscription | `#F5F5F7` | `#D2D2D7` |
| Resource group | `#F5F5F7` | `#DCDCE0` |
| Virtual network | `#EAF3FE` | `#8CC0F8` |
| Subnet | `#FFFFFF` | `#CFDDEE` |
| Not in a virtual network | `#FFFFFF` | `#DCDCE0` |
| Peering, connected | | `#248A3D` |
| Peering, disconnected or initiated | | `#C0000E` |
| Peering, state not recorded | | `#606065`; it does not imply a failure |
| Private link, security group | | `#15A58E` |
| Other connection | | `#606065`, with an arrow |
| Text; second lines and address ranges | | `#1D1D1F`; `#606065` |

Containers are told apart by fill and depth, as panels are in the desktop app, and no
border is dashed. Corners tighten inwards, so nested ones stay parallel. The values are in
`drawio::container_palette`, which the SVG shares. Mermaid has its own class colours,
chosen to read on GitHub.

Every diagram carries a legend keyed to the kinds actually present
(`graph::legend_kinds`), so a simple diagram is not captioned with boundaries
it does not use. The SVG draws it as a band below the content, Mermaid as a
`legend` subgraph, and draw.io as swatch cells beside the provenance stamp; the
`×N` convention is explained only when a tile carries a count.

## Icons

Official Azure service icons, embedded as base64 data URIs so an SVG needs no
external assets. Icon selection is data: `data/icon_mapping.toml`, with the display
names in `data/display_names.toml`. Adding a resource type is a TOML edit,
never Rust. See [Queries](../reference/queries.md) for the same pattern applied to the query
pack.

## Determinism

Golden tests and `$skipToken` pagination both depend on it:

- Routing uses `BTreeMap` and `total_cmp` with index tie-breaks, never
  `HashMap` iteration order.
- Fan-out graphs are sorted by slug.
- draw.io single-sheet cell ids stay bare `n{i}`/`e{i}` with sheet id
  `azdocs-0`; workbook sheets prefix `s{i}-`. Geometry moves freely with any
  layout change — the **id scheme** is what is frozen, not the bytes.

## Caps

| Cap | Value | Behaviour |
|---|---|---|
| `MAX_TILES` | 11 | Remainder collapses to one tile |
| `MAX_GROUP_DIAGRAMS` | 60 (`[report] max_group_diagrams`) | Remainder reported without a diagram, logged |

No cap is silent — each logs a warning naming the total and the cap.
