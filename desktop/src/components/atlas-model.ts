import { severityRank, stableCompare } from "../ordering";
import type { EstateSnapshot, ResourceGroupSummary, Severity } from "../types";

export type AtlasLayer = "resources" | "findings" | "tags";
export interface AtlasGroup {
  summary: ResourceGroupSummary;
  tagged: number;
  severity?: Severity;
}
export interface AtlasBlock {
  count: number;
  tagged: number;
  severity?: Severity;
}
export interface Island {
  groups: AtlasGroup[];
  resources: number;
  findings: number;
  tagged: number;
  risk?: "high" | "other" | "none";
  blocks: AtlasBlock[];
}

function highest(a?: Severity, b?: Severity) {
  return b && (!a || severityRank(b) < severityRank(a)) ? b : a;
}

// The snapshot owns membership, including synthetic groups and subscription scope.
// Partition groups before drawing. The scene never grows beyond 3 × 10 blocks.
export function buildAtlas(estate: EstateSnapshot, subscriptionId = "") {
  const severity = new Map<string, Severity>();
  for (const f of estate.findings) {
    if (f.resourceId)
      severity.set(
        f.resourceId,
        highest(severity.get(f.resourceId), f.severity) ?? f.severity,
      );
  }
  const tagged = new Set(
    estate.resources
      .filter((r) => Object.keys(r.tags ?? {}).length)
      .map((r) => r.id),
  );
  const groups: AtlasGroup[] = [];
  const subs = new Set<string>();
  for (const summary of estate.resourceGroupSummaries) {
    if (subscriptionId && summary.subscriptionId !== subscriptionId) continue;
    subs.add(summary.subscriptionId);
    const group: AtlasGroup = { summary, tagged: 0 };
    for (const id of summary.resourceIds) {
      if (tagged.has(id)) group.tagged++;
      group.severity = highest(group.severity, severity.get(id));
    }
    groups.push(group);
  }
  groups.sort(
    (a, b) =>
      b.summary.findingCount - a.summary.findingCount ||
      stableCompare(a.summary.name, b.summary.name) ||
      stableCompare(a.summary.id, b.summary.id),
  );
  const mode =
    groups.length <= 3
      ? "group"
      : subs.size > 1 && subs.size <= 3
        ? "subscription"
        : "risk";
  const buckets = new Map<string, Island>();
  for (const group of groups) {
    const s = group.summary;
    const risk =
      group.severity === "high" ? "high" : s.findingCount ? "other" : "none";
    const key =
      mode === "group"
        ? s.id
        : mode === "subscription"
          ? s.subscriptionId
          : risk;
    let island = buckets.get(key);
    if (!island) {
      island = {
        groups: [],
        resources: 0,
        tagged: 0,
        findings: 0,
        blocks: [],
        risk: mode === "risk" ? risk : undefined,
      };
      buckets.set(key, island);
    }
    island.groups.push(group);
    island.resources += s.resourceCount;
    island.findings += s.findingCount;
    island.tagged += group.tagged;
  }

  // The largest island sits in the foreground, the next largest on the left.
  const islands = [...buckets.values()].sort(
    (a, b) => b.resources - a.resources || b.groups.length - a.groups.length,
  );
  if (islands.length > 1) islands.push(islands.shift()!);
  const membership = new Map<string, number>();
  islands.forEach((island, index) => {
    const size = island.resources;
    const count = Math.min(size, 10);
    island.blocks = Array.from({ length: count }, () => ({
      count: 0,
      tagged: 0,
    }));
    let offset = 0;
    for (const group of island.groups) {
      for (const id of group.summary.resourceIds) {
        membership.set(id, index);
        const block = island.blocks[Math.floor((offset++ * count) / size)];
        block.count++;
        if (tagged.has(id)) block.tagged++;
        block.severity = highest(block.severity, severity.get(id));
      }
    }
  });
  const bridges = new Set<string>();
  for (const edge of estate.edges) {
    const a = membership.get(edge.sourceId),
      b = membership.get(edge.targetId);
    if (a !== undefined && b !== undefined && a !== b)
      bridges.add([Math.min(a, b), Math.max(a, b)].join("-"));
  }
  return { groups, mode, islands, bridges };
}
