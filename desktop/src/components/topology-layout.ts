import type { TopologyGraph, TopologyNode } from "../types";
import { stableCompare } from "../ordering";

export interface GraphViewport {
  width: number;
  height: number;
}

export interface Placement {
  x: number;
  y: number;
}

export interface TopologyLayoutPlan {
  positions: Map<string, Placement>;
  coreNodeIds: string[];
  secondaryNodeIds: string[];
  entryNodeIds: string[];
}

export type TopologyCameraTarget = "core" | "selection" | "all" | "connection";

export interface TopologyCameraProfile {
  minZoom: number;
  maxZoom: number;
  padding: number;
  duration: number;
}

export function cameraProfile(
  level: TopologyGraph["level"],
  mode: TopologyCameraTarget,
  targetCount: number,
  viewport: GraphViewport,
): TopologyCameraProfile {
  const shortEdge = Math.min(viewport.width, viewport.height);
  const narrow = viewport.width < 900;
  if (mode === "all" || mode === "connection") {
    // An expanded subscription can be hundreds of rows high. A readability
    // floor on explicit fits would leave the far endpoint outside the frame.
    return {
      minZoom: 0.001,
      maxZoom: mode === "all" ? 1 : 1.35,
      padding: clamp(shortEdge * 0.07, 48, 80),
      duration: 320,
    };
  }
  if (mode === "selection") {
    return {
      minZoom: narrow ? 0.9 : 1.05,
      maxZoom: narrow ? 1.25 : 1.55,
      padding: clamp(shortEdge * 0.16, 86, 150),
      duration: 260,
    };
  }

  const roomyMaximum = level === "estate"
    ? targetCount <= 4 ? 1.22 : targetCount <= 12 ? 1.08 : 0.96
    : level === "group"
      ? targetCount <= 3 ? 1.55 : targetCount <= 7 ? 1.38 : targetCount <= 12 ? 1.22 : 1.06
      : targetCount <= 3 ? 1.52 : targetCount <= 7 ? 1.32 : 1.14;
  const narrowMaximum = level === "estate" ? 1.05 : 1.18;
  return {
    minZoom: narrow ? 0.57 : 0.82,
    maxZoom: narrow ? Math.min(roomyMaximum, narrowMaximum) : roomyMaximum,
    padding: clamp(shortEdge * 0.085, 56, 92),
    duration: 340,
  };
}

export function cameraEntryZoom(level: TopologyGraph["level"], targetZoom: number) {
  const multiplier = level === "estate" ? 0.88 : 0.8;
  return clamp(targetZoom * multiplier, 0.1, 2.2);
}

export function cameraTargetIds(
  plan: TopologyLayoutPlan,
  allNodeIds: readonly string[],
  mode: TopologyCameraTarget,
  selectedNodeId?: string,
) {
  if (mode === "selection" && selectedNodeId && allNodeIds.includes(selectedNodeId)) return [selectedNodeId];
  if (mode === "all") return [...allNodeIds];
  const available = new Set(allNodeIds);
  const entry = plan.entryNodeIds.filter((id) => available.has(id));
  if (entry.length > 0) return entry;
  const core = plan.coreNodeIds.filter((id) => available.has(id));
  return core.length > 0 ? core : [...allNodeIds];
}

export const GRAPH_SIZE = {
  resourceWidth: 164,
  resourceHeight: 116,
  groupWidth: 244,
  groupHeight: 118,
  aggregateWidth: 188,
  aggregateHeight: 60,
  laneBarWidth: 320,
  laneBarHeight: 58,
} as const;

const clamp = (value: number, minimum: number, maximum: number) =>
  Math.min(maximum, Math.max(minimum, value));

function gridPosition(
  count: number,
  columns: number,
  index: number,
  width: number,
  height: number,
  gapX: number,
  gapY: number,
) {
  const column = index % columns;
  const row = Math.floor(index / columns);
  return {
    x: column * (width + gapX),
    y: row * (height + gapY),
    rows: Math.ceil(count / columns),
  };
}

function columnCount(availableWidth: number, itemWidth: number, gap: number, maximum: number) {
  return clamp(Math.floor((availableWidth + gap) / (itemWidth + gap)), 1, maximum);
}

export function layoutTopology(graph: TopologyGraph, viewport: GraphViewport): TopologyLayoutPlan {
  if (graph.level === "estate") return layoutEstate(graph, viewport);
  if (graph.level === "group") return layoutGroup(graph, viewport);
  return layoutNeighbourhood(graph, viewport);
}

function layoutEstate(graph: TopologyGraph, viewport: GraphViewport): TopologyLayoutPlan {
  const positions = new Map<string, Placement>();
  const coreNodeIds: string[] = [];
  const secondaryNodeIds: string[] = [];
  const expandedLanes = graph.lanes.filter((lane) => lane.expanded);
  // The grid gets the whole width. A side rail for collapsed subscriptions
  // used to take 416px of it, which left the default window a two-column
  // strip with dead space either side.
  const availableWidth = Math.max(620, viewport.width - 96);
  const columns = columnCount(availableWidth, GRAPH_SIZE.groupWidth, 44, 6);
  let cursorY = 0;

  // Collapsed subscriptions are an orientation strip above the grids: they
  // read first, wrap with the width, and never narrow the cards below.
  const collapsed = graph.nodes
    .filter((node) => node.kind === "subscription")
    .sort((left, right) => stableCompare(left.name, right.name) || stableCompare(left.id, right.id));
  if (collapsed.length > 0) {
    const stripColumns = columnCount(availableWidth, GRAPH_SIZE.laneBarWidth, 24, 6);
    let rows = 1;
    for (const [index, node] of collapsed.entries()) {
      const cell = gridPosition(collapsed.length, stripColumns, index, GRAPH_SIZE.laneBarWidth, GRAPH_SIZE.laneBarHeight, 24, 20);
      rows = cell.rows;
      positions.set(node.id, { x: cell.x, y: cell.y });
      secondaryNodeIds.push(node.id);
    }
    // The first lane's frame reaches 22px above its cards and its header
    // straddles that border, so the strip needs clear air below it.
    cursorY = rows * (GRAPH_SIZE.laneBarHeight + 20) + 104;
  }

  const laneNodes = new Map<string, TopologyNode[]>();
  for (const node of graph.nodes) {
    if (!node.lane) continue;
    const existing = laneNodes.get(node.lane);
    if (existing) existing.push(node);
    else laneNodes.set(node.lane, [node]);
  }
  for (const lane of expandedLanes) {
    const nodes = laneNodes.get(lane.subscriptionId) ?? [];
    const cards = nodes
      .filter((node) => node.kind === "resource-group" && node.lane === lane.subscriptionId)
      .sort((left, right) => stableCompare(left.name, right.name) || stableCompare(left.id, right.id));
    // The lane's unconnected-groups tile takes the last cell, after every card.
    const tiles = nodes
      .filter((node) => node.kind === "aggregate" && node.lane === lane.subscriptionId)
      .sort((left, right) => stableCompare(left.id, right.id));
    const cells = [...cards, ...tiles];
    if (cells.length === 0) continue;
    let rows = 1;
    for (const [index, cell] of cells.entries()) {
      const slot = gridPosition(cells.length, columns, index, GRAPH_SIZE.groupWidth, GRAPH_SIZE.groupHeight, 44, 42);
      rows = slot.rows;
      positions.set(cell.id, { x: slot.x, y: cursorY + slot.y });
      coreNodeIds.push(cell.id);
    }
    coreNodeIds.push(`lane:${lane.subscriptionId}`);
    cursorY += rows * (GRAPH_SIZE.groupHeight + 42) + 68;
  }

  if (coreNodeIds.length === 0) coreNodeIds.push(...secondaryNodeIds);
  return {
    positions,
    coreNodeIds,
    secondaryNodeIds,
    entryNodeIds: [...coreNodeIds, ...secondaryNodeIds],
  };
}

function childMap(graph: TopologyGraph) {
  const children = new Map<string, TopologyNode[]>();
  for (const node of graph.nodes) {
    if (!node.parentId) continue;
    const siblings = children.get(node.parentId);
    if (siblings) siblings.push(node);
    else children.set(node.parentId, [node]);
  }
  return children;
}

// Keep link order and multiplicity for the connection-aware rails. Index
// once so the sort comparator never scans the entire relationship set.
function neighboursById(graph: TopologyGraph) {
  const neighbours = new Map<string, string[]>();
  function add(id: string, peer: string) {
    const list = neighbours.get(id);
    if (list) list.push(peer);
    else neighbours.set(id, [peer]);
  }
  for (const {sourceId, targetId} of graph.links) {
    add(sourceId, targetId);
    if (sourceId !== targetId) add(targetId, sourceId);
  }
  return neighbours;
}

function positionExternalRail(
  graph: TopologyGraph,
  positions: Map<string, Placement>,
  externalNodes: TopologyNode[],
  peers: Map<string, string[]>,
) {
  const anchors = withContainerAnchors(graph, positions);
  const desired = externalNodes.map((node) => {
    const neighbours = (peers.get(node.id) ?? [])
      .map((peer) => anchors.get(peer)?.y)
      .filter((value): value is number => value !== undefined);
    const y = neighbours.length > 0
      ? neighbours.reduce((total, value) => total + value, 0) / neighbours.length
      : 0;
    return { node, desiredY: y };
  }).sort((left, right) => left.desiredY - right.desiredY || stableCompare(left.node.id, right.node.id));

  let nextY = 0;
  for (const entry of desired) {
    const y = Math.max(entry.desiredY, nextY);
    positions.set(entry.node.id, { x: -(GRAPH_SIZE.resourceWidth + 144), y });
    nextY = y + GRAPH_SIZE.resourceHeight + 30;
  }
}

function withContainerAnchors(
  graph: TopologyGraph,
  positions: ReadonlyMap<string, Placement>,
) {
  const anchors = new Map(positions);
  const children = childMap(graph);
  for (const kind of ["subnet", "vnet"] as const) {
    for (const node of graph.nodes.filter((candidate) => candidate.kind === kind)) {
      if (anchors.has(node.id)) continue;
      const childPositions = (children.get(node.id) ?? [])
        .map((candidate) => anchors.get(candidate.id))
        .filter((position): position is Placement => position !== undefined);
      if (childPositions.length === 0) continue;
      anchors.set(node.id, {
        x: childPositions.reduce((total, position) => total + position.x, 0) / childPositions.length,
        y: childPositions.reduce((total, position) => total + position.y, 0) / childPositions.length,
      });
    }
  }
  return anchors;
}

function neighbourAverageY(
  peers: Map<string, string[]>,
  positions: ReadonlyMap<string, Placement>,
  nodeId: string,
) {
  const neighbours = (peers.get(nodeId) ?? [])
    .map((peer) => positions.get(peer)?.y)
    .filter((value): value is number => value !== undefined);
  if (neighbours.length === 0) return Number.POSITIVE_INFINITY;
  return neighbours.reduce((total, value) => total + value, 0) / neighbours.length;
}

function packedRailYs(desiredValues: readonly number[]) {
  const step = GRAPH_SIZE.resourceHeight + 40;
  const desired = desiredValues.map((value) => Number.isFinite(value) ? value : 0);
  const packed: number[] = [];
  for (const value of desired) {
    const previous = packed.length > 0 ? packed[packed.length - 1] : Number.NEGATIVE_INFINITY;
    packed.push(Math.max(value, previous + step));
  }
  if (packed.length === 0) return packed;
  const desiredCentre = desired.reduce((total, value) => total + value, 0) / desired.length;
  const packedCentre = packed.reduce((total, value) => total + value, 0) / packed.length;
  const shift = Math.max(-packed[0], desiredCentre - packedCentre);
  return packed.map((value) => value + shift);
}

function layoutGroup(graph: TopologyGraph, viewport: GraphViewport): TopologyLayoutPlan {
  const positions = new Map<string, Placement>();
  const children = childMap(graph);
  const coreNodeIds: string[] = [];
  const secondaryNodeIds: string[] = [];
  const coreWidth = Math.max(620, Math.min(1320, viewport.width - 144));
  const services = new Set(graph.nodes
    .filter((node) => node.kind === "resource" && !node.parentId && node.zone === "core")
    .map((node) => node.id));
  const peers = neighboursById(graph);

  let vnetY = 0;
  let vnetColumnWidth = 0;
  const vnets = graph.nodes
    .filter((node) => node.kind === "vnet")
    .sort((left, right) => stableCompare(left.name, right.name) || stableCompare(left.id, right.id));
  for (const vnet of vnets) {
    coreNodeIds.push(vnet.id);
    let subnetY = vnetY + 60;
    const directChildren = (children.get(vnet.id) ?? [])
      .sort((left, right) => stableCompare(left.name, right.name) || stableCompare(left.id, right.id));
    const subnets = directChildren.filter((node) => node.kind === "subnet");
    for (const subnet of subnets) {
      coreNodeIds.push(subnet.id);
      const members = (children.get(subnet.id) ?? [])
        .sort((left, right) => stableCompare(left.name, right.name) || stableCompare(left.id, right.id));
      if (members.length === 0) {
        positions.set(subnet.id, { x: 168, y: subnetY + 20 });
        subnetY += 78;
        continue;
      }
      // Give small subnets a clear right boundary when a connector runs out
      // to the service rail. A second column would mask the first card's link.
      const connectsRight = members.length <= 6 && members.some(member =>
        peers.get(member.id)?.some(id => services.has(id)));
      const columns = connectsRight ? 1 : Math.min(
        members.length,
        columnCount(
          Math.min(coreWidth * 0.58, 720),
          GRAPH_SIZE.resourceWidth,
          34,
          services.size ? 2 : 3,
        ),
      );
      let rows = 1;
      for (const [index, member] of members.entries()) {
        const cell = gridPosition(members.length, columns, index, GRAPH_SIZE.resourceWidth, GRAPH_SIZE.resourceHeight, 34, 40);
        rows = cell.rows;
        positions.set(member.id, { x: 58 + cell.x, y: subnetY + 42 + cell.y });
        coreNodeIds.push(member.id);
      }
      const width = 58 + columns * GRAPH_SIZE.resourceWidth + Math.max(0, columns - 1) * 34 + 40;
      vnetColumnWidth = Math.max(vnetColumnWidth, width);
      subnetY += rows * (GRAPH_SIZE.resourceHeight + 40) + 88;
    }
    const directResources = directChildren.filter((node) => node.kind === "resource");
    for (const [index, resource] of directResources.entries()) {
      positions.set(resource.id, { x: 58 + index * (GRAPH_SIZE.resourceWidth + 34), y: subnetY + 36 });
      coreNodeIds.push(resource.id);
    }
    if (directResources.length > 0) subnetY += GRAPH_SIZE.resourceHeight + 82;
    vnetY = subnetY + 82;
  }
  if (vnets.length > 0 && vnetColumnWidth === 0) vnetColumnWidth = 440;

  const freeX = vnetColumnWidth > 0 ? vnetColumnWidth + 154 : 0;
  const coreAnchors = withContainerAnchors(graph, positions);
  const free = graph.nodes
    .filter((node) => node.kind === "resource" && !node.parentId && node.zone === "core")
    .sort((left, right) => {
      const vertical = neighbourAverageY(peers, coreAnchors, left.id)
        - neighbourAverageY(peers, coreAnchors, right.id);
      return Number.isNaN(vertical) || vertical === 0
        ? stableCompare(left.name, right.name) || stableCompare(left.id, right.id)
        : vertical;
    });
  const freeWidth = Math.max(GRAPH_SIZE.resourceWidth, coreWidth - freeX);
  const availableColumns = columnCount(freeWidth, GRAPH_SIZE.resourceWidth, 44, 2);
  const freeColumns = free.length <= 6 ? 1 : Math.min(free.length || 1, availableColumns);
  if (freeColumns === 1) {
    const railY = packedRailYs(free.map((node) => neighbourAverageY(peers, coreAnchors, node.id)));
    for (const [index, node] of free.entries()) {
      positions.set(node.id, { x: freeX, y: railY[index] });
      coreNodeIds.push(node.id);
    }
  } else {
    const columnBottoms = Array.from({ length: freeColumns }, () => Number.NEGATIVE_INFINITY);
    for (const node of free) {
      const desiredY = neighbourAverageY(peers, coreAnchors, node.id);
      let column = 0;
      let y = Number.POSITIVE_INFINITY;
      for (let candidate = 0; candidate < freeColumns; candidate += 1) {
        const nextY = Number.isFinite(desiredY)
          ? Math.max(desiredY, columnBottoms[candidate] + 40)
          : Math.max(0, columnBottoms[candidate] + 40);
        if (nextY < y) {
          column = candidate;
          y = nextY;
        }
      }
      positions.set(node.id, {
        x: freeX + column * (GRAPH_SIZE.resourceWidth + 44),
        y,
      });
      columnBottoms[column] = y + GRAPH_SIZE.resourceHeight;
      coreNodeIds.push(node.id);
    }
  }

  const external = graph.nodes
    .filter((node) => node.zone === "external")
    .sort((left, right) => stableCompare(left.name, right.name) || stableCompare(left.id, right.id));
  positionExternalRail(graph, positions, external, peers);
  coreNodeIds.push(...external.map((node) => node.id));

  let coreBottom = Math.max(0, vnetY);
  for (const node of graph.nodes) {
    const placement = positions.get(node.id);
    if (placement && node.zone !== "unconnected")
      coreBottom = Math.max(coreBottom, placement.y + GRAPH_SIZE.resourceHeight);
  }
  const shelf = graph.nodes
    .filter((node) => node.zone === "unconnected")
    .sort((left, right) => stableCompare(left.azureType ?? left.name, right.azureType ?? right.name) || stableCompare(left.id, right.id));
  const shelfHeight = shelf.some(node => node.kind === "resource") ? GRAPH_SIZE.resourceHeight : GRAPH_SIZE.aggregateHeight;
  const shelfColumns = Math.min(
    shelf.length || 1,
    columnCount(coreWidth, GRAPH_SIZE.aggregateWidth, 34, 5),
  );
  for (const [index, node] of shelf.entries()) {
    const cell = gridPosition(shelf.length, shelfColumns, index, GRAPH_SIZE.aggregateWidth, shelfHeight, 34, 24);
    positions.set(node.id, { x: cell.x, y: coreBottom + 320 + cell.y });
    secondaryNodeIds.push(node.id);
  }

  if (coreNodeIds.length === 0) coreNodeIds.push(...secondaryNodeIds);
  return { positions, coreNodeIds, secondaryNodeIds, entryNodeIds: [...coreNodeIds] };
}

function neighbourhoodSides(graph: TopologyGraph, subjectId: string) {
  const sides = new Map<string, -1 | 1>();
  const scores = new Map<string, number>();
  const peers = neighboursById(graph);
  for (const {sourceId, targetId, count} of graph.links) {
    if (sourceId === subjectId) scores.set(targetId, (scores.get(targetId) ?? 0) + count);
    if (targetId === subjectId) scores.set(sourceId, (scores.get(sourceId) ?? 0) - count);
  }
  for (const node of graph.nodes.filter((node) => node.hop === 1)) {
    const score = scores.get(node.id) ?? 0;
    const direct = score === 0 ? undefined : score > 0 ? 1 : -1;
    sides.set(node.id, direct ?? (stableCompare(node.id, subjectId) < 0 ? -1 : 1));
  }
  for (const node of graph.nodes.filter((candidate) => (candidate.hop ?? 0) > 1)) {
    const neighbours = (peers.get(node.id) ?? [])
      .map((peer) => sides.get(peer))
      .filter((side): side is -1 | 1 => side !== undefined);
    const score = neighbours.reduce((total: number, side) => total + side, 0);
    sides.set(node.id, score === 0 ? (stableCompare(node.id, subjectId) < 0 ? -1 : 1) : score > 0 ? 1 : -1);
  }
  return sides;
}

function layoutNeighbourhood(graph: TopologyGraph, viewport: GraphViewport): TopologyLayoutPlan {
  const positions = new Map<string, Placement>();
  const coreNodeIds: string[] = [];
  const secondaryNodeIds: string[] = [];
  const subject = graph.nodes.find((node) => node.hop === 0);
  if (!subject) return { positions, coreNodeIds, secondaryNodeIds, entryNodeIds: [] };
  positions.set(subject.id, { x: 0, y: 0 });
  coreNodeIds.push(subject.id);
  const sides = neighbourhoodSides(graph, subject.id);
  const columnGap = clamp(viewport.width / 3.2, 300, 410);

  for (const hop of [1, 2]) {
    for (const side of [-1, 1] as const) {
      const members = graph.nodes
        .filter((node) => node.hop === hop && sides.get(node.id) === side)
        .sort((left, right) => stableCompare(left.name, right.name) || stableCompare(left.id, right.id));
      for (const [index, node] of members.entries()) {
        positions.set(node.id, {
          x: side * hop * columnGap,
          y: (index - (members.length - 1) / 2) * (GRAPH_SIZE.resourceHeight + 38),
        });
        if (hop === 1) coreNodeIds.push(node.id);
        else secondaryNodeIds.push(node.id);
      }
    }
  }
  return { positions, coreNodeIds, secondaryNodeIds, entryNodeIds: [...coreNodeIds] };
}

export type SpatialDirection = "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown";

export function nearestNodeInDirection(
  currentId: string,
  direction: SpatialDirection,
  points: ReadonlyMap<string, Placement>,
) {
  const current = points.get(currentId);
  if (!current) return undefined;
  const horizontal = direction === "ArrowLeft" || direction === "ArrowRight";
  const sign = direction === "ArrowLeft" || direction === "ArrowUp" ? -1 : 1;
  let best: { id: string; score: number } | undefined;
  for (const [id, point] of points) {
    if (id === currentId) continue;
    const primary = horizontal ? point.x - current.x : point.y - current.y;
    if (primary * sign <= 0) continue;
    const secondary = horizontal ? Math.abs(point.y - current.y) : Math.abs(point.x - current.x);
    const score = Math.abs(primary) + secondary * 1.8;
    if (!best || score < best.score || (score === best.score && stableCompare(id, best.id) < 0)) {
      best = { id, score };
    }
  }
  return best?.id;
}
