# Map contract

[Development](README.md) · [App internals](gpui.md) · [Design language](../reference/design.md)

What a map in the desktop app must show, which code owns which part, and the
defects this has to keep out. A map can look tidy on a small fixture and still be
wrong, so read this before changing one.

## Who owns what

```mermaid
flowchart LR
    db[(SQLite snapshot)] --> meaning[src/topology<br/>nodes, links and honest counts]
    meaning --> plan[explore/layout.rs<br/>places, frames, ports and routes]
    plan --> draw[shell/maps<br/>drawing, camera and interaction]
    tokens[tokens.css] --> draw
```

- [`src/topology/`](../../src/topology/mod.rs) decides what the graph means:
  folding, aggregation, links to other groups, collapsed subscriptions, filters
  and counts. The app never recreates those rules.
- [`src/topology/groups.rs`](../../src/topology/groups.rs) decides which resource
  group a resource belongs to, including the group made up for a resource whose
  own row is missing.
- [`layout.rs`](../../desktop/gpui/src/shell/maps/explore/layout.rs) decides where
  things go and how connectors run. It is a pure function of the graph and the
  window width.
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

Order is always by position first, then name and id. It must not depend on
insertion order, timing or the pointer.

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
- Routes go round the boxes between their ends.
- Ports are only for drawing. Counts, tracing, cameras, navigation and
  accessibility use the resources themselves.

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

Then look at the estate, a group and a one- and two-step neighbourhood at
1440 × 900 and at the smallest window, 960 × 590, in both themes. Watch while you
pan, zoom and resize as well as after it settles, and check with reduced motion on.
