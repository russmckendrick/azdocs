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
  SERVICE_TOP,
  SERVICE_SIZE,
} from "../../src/components/topology-presentation";
function measure(graph, viewport) {
  const { positions, entryNodeIds } = layoutTopology(graph, viewport);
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
  return { positions, frames, entryNodeIds };
}

// Measure each group independently with the shared network layout. The
// estate renderer owns the space around these drawings, never membership.
function groupBox(nodes, links, viewport, mirror) {
  const group = { level: "group", nodes, links, lanes: [] };
  const { positions, frames } = measure(group, viewport);
  const local = new Map();
  const networks = nodes.filter((n) => n.kind === "vnet");
  const rail = nodes.filter(
    (n) => n.kind === "resource" && !n.parentId && n.zone === "core",
  );
  const shelf = nodes.filter((n) => n.zone === "unconnected");
  let nw = 0,
    nh = 0;
  // Empty networks have no child anchor. Stack measured envelopes to
  // reserve their height even between two populated VNets.
  for (const network of networks) {
    const [w, h] = frames.get(network.id);
    const p = positions.get(network.id);
    const ids = new Set([network.id]);
    for (const child of nodes)
      if (child.parentId === network.id) ids.add(child.id);
    for (const child of nodes) {
      if (!ids.has(child.id) && !ids.has(child.parentId)) continue;
      const q = positions.get(child.id);
      local.set(child.id, { x: q.x - p.x + w / 2, y: q.y - p.y + nh + h / 2 });
    }
    nw = Math.max(nw, w);
    nh += h + 44;
  }
  if (nh) nh -= 44;
  // Keep the connection-aware vertical order. A short service-only rail
  // reads horizontally inside a group, leaving room for adjacent groups.
  rail.sort((a, b) => positions.get(a.id).y - positions.get(b.id).y);
  const cols = Math.min(rail.length, nw && rail.length <= 3 ? 1 : 2);
  const rw = cols ? cols * 208 - 44 : 0;
  const rh = cols ? Math.ceil(rail.length / cols) * 156 - 40 : 0;
  const coreW = nw + rw + (nw && rw ? 64 : 0),
    coreH = Math.max(nh, rh);
  const shelfCols = Math.max(
    1,
    Math.min(shelf.length, Math.max(3, Math.floor((coreW + 24) / 212))),
  );
  const width = Math.max(208, coreW, shelf.length ? shelfCols * 212 - 24 : 0);
  const height =
    coreH +
    (shelf.length
      ? (coreH ? 40 : 0) + Math.ceil(shelf.length / shelfCols) * 136 - 20
      : 0);
  const left = (width - coreW) / 2;
  for (const p of local.values()) {
    p.x += left + (mirror ? coreW - nw : 0);
    p.y += (coreH - nh) / 2;
  }
  // A one-column rail can line up with the services inside the subnet.
  // Keep the existing order, and leave room for each caption and badge.
  const targets = new Map();
  if (nw && cols === 1) {
    const record = (id, peer) => {
      const point = local.get(peer);
      if (!point) return;
      const frame = frames.get(peer);
      // Enter a network above its midline so a peering link leaving the
      // opposite side cannot read as a continuation of this connection.
      const y = frame
        ? point.y -
          0.22 * frame[1] +
          size.resourceHeight / 2 -
          SERVICE_TOP -
          SERVICE_SIZE / 2
        : point.y;
      if (!targets.has(id)) targets.set(id, []);
      targets.get(id).push(y);
    };
    for (const link of links) {
      record(link.sourceId, link.targetId);
      record(link.targetId, link.sourceId);
    }
  }
  let previous = -Infinity;
  rail.forEach((n, i) => {
    let y =
      (coreH - rh) / 2 + Math.floor(i / cols) * 156 + size.resourceHeight / 2;
    if (targets.size) {
      const peers = targets.get(n.id);
      const ideal = peers ? peers.reduce((a, b) => a + b, 0) / peers.length : y;
      const start = Math.max(size.resourceHeight / 2, previous + 136);
      const end = coreH - size.resourceHeight / 2 - (rail.length - i - 1) * 136;
      previous = y = Math.min(end, Math.max(start, ideal));
    }
    local.set(n.id, {
      x:
        left +
        (mirror ? 0 : coreW - rw) +
        (i % cols) * 208 +
        size.resourceWidth / 2,
      y,
    });
  });
  shelf.forEach((n, i) =>
    local.set(n.id, {
      x: width / 2 + ((i % shelfCols) - (shelfCols - 1) / 2) * 212,
      y:
        coreH +
        (coreH ? 40 : 0) +
        Math.floor(i / shelfCols) * 136 +
        size.resourceHeight / 2,
    }),
  );
  return { w: width + 40, h: height + 88, local, frames };
}

function estatePlan(graph, children, viewport) {
  const positions = new Map(),
    frames = new Map();
  const lanes = new Map(graph.lanes.map((l) => [l.subscriptionId, []]));
  const outer = Math.min(
    graph.nodes.length,
    ...Object.values(children).map((r) => r.start),
  );
  for (let i = 0; i < outer; i++) lanes.get(graph.nodes[i].lane).push(i);
  // Pack complete subscription envelopes, including their header gutters.
  // The map can zoom, so avoid stacking tall neighbours on a wide screen.
  const available = Math.max(1320, viewport.width * 1.75);
  const bands = [];
  for (const lane of graph.lanes) {
    const items = lanes.get(lane.subscriptionId);
    if (!items.length) continue;
    const cells = items.map((i, k) => {
      const n = graph.nodes[i],
        span = children[i];
      if (span) {
        const members = graph.nodes.slice(span.start, span.end);
        const ids = new Set(members.map((m) => m.id));
        const links = graph.links.filter(
          (l) => ids.has(l.sourceId) && ids.has(l.targetId),
        );
        return {
          n,
          ...groupBox(members, links, viewport, k === 0 && items.length > 1),
        };
      }
      const bar = n.kind === "subscription";
      return {
        n,
        w: bar ? size.laneBarWidth : size.groupWidth,
        h: bar ? size.laneBarHeight : 76,
      };
    });

    const rows = [];
    for (const c of cells) {
      let row = rows[rows.length - 1];
      if (!row || row.w + 56 + c.w > available) {
        row = { w: 0, h: 0, items: [] };
        rows.push(row);
      }
      row.w += (row.w ? 56 : 0) + c.w;
      row.h = Math.max(row.h, c.h);
      row.items.push(c);
    }
    const w = Math.max(
      size.laneBarWidth,
      ...rows.map((row) => row.w + (lane.expanded ? 36 : 0)),
    );
    const h =
      rows.reduce((sum, r) => sum + r.h + 48, -48) + (lane.expanded ? 80 : 0);
    let band = bands[bands.length - 1];
    if (!band || band.w + 44 + w > available) {
      band = { w: 0, h: 0, lanes: [] };
      bands.push(band);
    }
    band.lanes.push({ w, h, rows, expanded: lane.expanded });
    band.w += (band.w ? 44 : 0) + w;
    band.h = Math.max(h, band.h);
  }
  let top = 0;
  for (const band of bands) {
    let left = -band.w / 2;
    for (const lane of band.lanes) {
      let y = top + (lane.expanded ? 62 : 0);
      for (const row of lane.rows) {
        let x = left + (lane.w - row.w) / 2;
        for (const { n, w, h, local, frames: inner } of row.items) {
          positions.set(n.id, { x: x + w / 2, y: y + row.h / 2 });
          frames.set(n.id, [w, h]);
          if (local) {
            for (const [id, p] of local)
              positions.set(id, {
                x: x + 20 + p.x,
                y: y + (row.h - h) / 2 + 64 + p.y,
              });
            for (const [id, box] of inner) frames.set(id, box);
          }
          x += w + 56;
        }
        y += row.h + 48;
      }
      left += lane.w + 44;
    }
    top += band.h + 48;
  }
  return {
    positions,
    frames,
    entryNodeIds: graph.nodes.slice(0, outer).map((n) => n.id),
  };
}

export function plan(json) {
  const { graph, words, viewport, children } = JSON.parse(json);
  const { positions, frames, entryNodeIds } =
    graph.level === "estate"
      ? estatePlan(graph, children, viewport)
      : measure(graph, viewport);
  const bounds = new Map();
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
    bounds.set(
      n.id,
      ["resource", "external"].includes(n.kind) ? serviceBoundary(p) : rect,
    );
    return { x: rect.x1, y: rect.y1, w, h, entry: entryNodeIds.includes(n.id) };
  });
  // The icon is above the centre of a service's full label box. Project
  // its actual side port onto the opposite frame to avoid short doglegs.
  const anchors = new Map(positions);
  for (const [id, box] of bounds) {
    if (box.bottomExit !== undefined)
      anchors.set(id, { x: positions.get(id).x, y: (box.y1 + box.y2) / 2 });
  }
  const lines = connectorPortAssignments(
    buildLinkPresentations(graph, words),
    anchors,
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
