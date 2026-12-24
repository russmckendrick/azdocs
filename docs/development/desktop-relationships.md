# Map contract

[Development](README.md) · [App internals](gpui.md) · [Design language](../reference/design.md)

What a map in the desktop app must show, which code owns which part, and the
defects this has to keep out. A map can look tidy on a small fixture and still be
wrong, so read this before changing one.

## Who owns what

```mermaid
flowchart LR
    db[(SQLite snapshot)] --> meaning[src/topology<br/>nodes, links and honest counts]
    meaning --> plan[explore/layout.rs<br/>places and frames]
    plan --> lines[explore/route.rs<br/>ports and routes]
    lines --> draw[shell/maps<br/>drawing, camera and interaction]
    lines --> save[maps/export.rs<br/>the same plan as an SVG]
    tokens[tokens.css] --> draw
    tokens --> save
```

- [`src/topology/`](../../src/topology/mod.rs) decides what the graph means:
  folding, aggregation, links to other groups, collapsed subscriptions, filters
  and counts. The app never recreates those rules.
- [`src/topology/groups.rs`](../../src/topology/groups.rs) decides which resource
  group a resource belongs to, including the group made up for a resource whose
  own row is missing.
- [`layout.rs`](../../desktop/gpui/src/shell/maps/explore/layout.rs) decides where
  things go, and
  [`route.rs`](../../desktop/gpui/src/shell/maps/explore/route.rs) how connectors
  run between them. Together they are a pure function of the graph and the window
  width.
- [`export.rs`](../../desktop/gpui/src/shell/maps/export.rs) writes the open map
  as an SVG from the same plan and the same tokens. Anything added to the drawing
  is added there too.
- The rest of `desktop/gpui/src/shell/maps/` draws the plan and handles the
  camera, tracing and selection.

## Every resource is accounted for

```text
drawn + folded + aggregated == total
```

There is no limit on nodes. A resource is drawn, folded into its host or parent,
or part of a ×N tile, and never silently left out. Anything a filter hides is
counted in `counts.hidden_by_filter`.

Containment is a frame around the children, never a connector. Neighbours in
other groups are dashed stubs. Resources without links sit on their own shelf.
A resource group with no link to another group does not get a card of its own on
the estate map; those share one tile per subscription.

## Layout

Order starts from position, then name and id. Linked cards and services are then
swapped closer together where that shortens their connectors. Both steps depend
only on the graph, never on insertion order, timing or the pointer.

| Scope | Composition | First view leaves out |
|---|---|---|
| Estate | Subscriptions with their connected resource groups | – |
| Resource group | Networks as the core, other groups on a left rail, connected services on a right rail | The shelf of unconnected resources |
| Neighbourhood | The subject in the centre, inbound left, outbound right, second steps further out | Second steps |

Rails are ordered by where the things they connect to are. An alphabetical rail
brings back long diagonals and lines through other cards.

## Connectors

- Routes are orthogonal and end on a boundary, never at a centre.
- Each link has its own port at each end. Ports on one side are ordered by where
  the other end is, kept clear of corners and spread apart, so shared endpoints
  do not collapse into one line.
- Routes go round the boxes between their ends. The router searches an 8px grid
  for each link and pays for every bend, crossing, step beside another line, step
  along a shared one and step over a name. All links are laid three times, so the
  first ones can make room for the last. Change the costs in `route.rs`, never the
  route of one link.
- Ports are only for drawing. Counts, tracing, cameras, navigation and
  accessibility use the resources themselves.

## Focus mode

Focus mode gives the map the whole window and fades what the choice does not
touch. `focus.rs` decides what stays bright: the chosen node or link, its links,
their other ends and the frames around them. The drawing and the SVG both ask it.
Nothing is removed, so the counts still hold. It ends with Escape, with its button
or when another view opens.

## Do not bring back

- Connectors that end at a centre, share a port or run through another card.
- Names under lines.
- A first view that includes the unconnected shelf, or fits everything every time.
- Text below 11px to make a map fit, or a colour written outside `tokens.css`.
- A silent limit on nodes, connectors or tile members.
- A second implementation of group membership or any other meaning in the app.

## Tests and review

```sh
cargo test --locked topology            # meaning, counts and folding
cargo test --locked -p azdocs-gpui maps # layout, tracing and navigation
```

To see the maps of a real database as pictures, in `output/preview/maps`:

```sh
AZDOCS_DB=/path/to/azdocs.db cargo test -p azdocs-gpui preview_maps -- --ignored --nocapture
```

It also prints how many connectors go through a box or share a run. Both should be
at or near zero.

Then look at the estate, a group and a one- and two-step neighbourhood at
1440 × 900 and at the smallest window, 960 × 590, in both themes. Watch while you
pan, zoom and resize as well as after it settles, and check with reduced motion on.
