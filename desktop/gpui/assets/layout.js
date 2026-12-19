// Retain the desktop camera and per-endpoint slots. Only geometry crosses into
// GPUI. Snapshot data is passed as a string argument, never evaluated as code.
import {
  layoutTopology,
  GRAPH_SIZE as size,
} from "../../src/components/topology-layout";
import {
  connectorPortAssignments,
  connectorPortPosition,
  buildLinkPresentations,
  serviceBoundary,
} from "../../src/components/topology-presentation";
export function plan(json) {
  const { graph, words, viewport } = JSON.parse(json);
  const { positions, entryNodeIds } = layoutTopology(graph, viewport);
  const bounds = new Map();
  // Compound parents surround their children and never become logical edges.
  const frames = new Map();
  for (const kind of ["subnet", "vnet"])
    for (const n of graph.nodes.filter((n) => n.kind === kind)) {
      const children = graph.nodes
        .filter((c) => c.parentId === n.id && positions.has(c.id))
        .map((c) => {
          const p = positions.get(c.id),
            [w, h] = frames.get(c.id) ?? [
              size.resourceWidth,
              size.resourceHeight,
            ];
          return [p.x - w / 2, p.y - h / 2, p.x + w / 2, p.y + h / 2];
        });
      if (!children.length) {
        if (!positions.has(n.id)) {
          const index = graph.nodes.filter((m) => m.kind === kind).indexOf(n);
          positions.set(n.id, { x: 168, y: index * 142 + 65 });
        }
        frames.set(n.id, kind === "subnet" ? [242, 52] : [242, 98]);
        continue;
      }
      const minX = Math.min(...children.map((c) => c[0])) - 18,
        minY = Math.min(...children.map((c) => c[1])) - 40;
      const maxX = Math.max(...children.map((c) => c[2])) + 18,
        maxY = Math.max(...children.map((c) => c[3])) + 18;
      positions.set(n.id, { x: (minX + maxX) / 2, y: (minY + maxY) / 2 });
      frames.set(n.id, [maxX - minX, maxY - minY]);
    }
  const nodes = graph.nodes.map((n) => {
    const p = positions.get(n.id);
    if (!p) return null;
    const [w, h] = frames.has(n.id)
      ? frames.get(n.id)
      : n.kind === "subscription"
        ? [size.laneBarWidth, size.laneBarHeight]
        : n.kind === "resource-group"
          ? [size.groupWidth, size.groupHeight]
          : n.kind === "aggregate"
            ? [size.aggregateWidth, size.aggregateHeight]
            : [size.resourceWidth, size.resourceHeight];
    const rect = {
      x1: p.x - w / 2,
      x2: p.x + w / 2,
      y1: p.y - h / 2,
      y2: p.y + h / 2,
    };
    bounds.set(n.id, ["resource", "external"].includes(n.kind) ? serviceBoundary(p) : rect);
    return { x: rect.x1, y: rect.y1, w, h, entry: entryNodeIds.includes(n.id) };
  });
  const lines = connectorPortAssignments(
    buildLinkPresentations(graph, words),
    positions,
    bounds,
  ).map((a) => {
    const from = connectorPortPosition(bounds.get(a.sourceId), a.sourcePort);
    const to = connectorPortPosition(bounds.get(a.targetId), a.targetPort);
    const fraction = parseFloat(a.taxiTurn) / 100;
    const x = from.x + (to.x - from.x) * fraction,
      y = from.y + (to.y - from.y) * fraction;
    return a.taxiDirection === "horizontal"
      ? [from, { x, y: from.y }, { x, y: to.y }, to]
      : [from, { x: from.x, y }, { x: to.x, y }, to];
  });
  return JSON.stringify({ nodes, lines });
}

import { buildAtlas } from "../../src/components/atlas-model";
export function atlas(json) {
  const { estate, scope } = JSON.parse(json);
  const { mode, islands, bridges } = buildAtlas(estate, scope);
  return JSON.stringify({
    mode,
    bridges: [...bridges],
    islands: islands.map(({ groups, ...other }) => ({
      ...other,
      groups: groups.map((g) => g.summary.index),
    })),
  });
}
