import { mockEstate } from "../mock-data";
import type { EstateSnapshot, Severity } from "../types";

// Synthetic snapshot for exercising the atlas without accessing a tenant.
export function atlasEstate(
  count = 5000,
  subscriptionCount = 12,
): EstateSnapshot {
  const subscriptions = Array.from({ length: subscriptionCount }, (_, i) => ({
    id: "sub-" + i,
    displayName: "Subscription " + (i + 1),
    state: "Enabled",
  }));
  const estate: EstateSnapshot = {
    ...mockEstate,
    subscriptions,
    resources: [],
    resourceGroups: [],
    resourceGroupSummaries: [],
    edges: [],
    findings: [],
    severityCounts: { high: 0, medium: 0, low: 0, info: 0 },
    previousSnapshotId: null,
  };
  let tagged = 0;
  for (let i = 0; i < count; i++) {
    const sub = subscriptions[i % subscriptionCount];
    const name = "rg-service-" + String(i + 1).padStart(5, "0");
    const id = "/subscriptions/" + sub.id + "/resourcegroups/" + name;
    const location = i % 2 ? "uksouth" : "ukwest";
    const group = { id, name, location, subscriptionId: sub.id };
    estate.resourceGroups.push(group);
    const resourceIds: string[] = [];
    const severity: Severity | undefined =
      i % 25 === 0 ? "high" : i % 5 === 0 ? "medium" : undefined;
    for (let j = 0; j < 5; j++) {
      const resourceId =
        id + "/providers/microsoft.compute/virtualmachines/vm-" + j;
      resourceIds.push(resourceId);
      const hasTags = (i + j) % 5 !== 0;
      if (hasTags) tagged++;
      estate.resources.push({
        ...mockEstate.resources[0],
        id: resourceId,
        displayId: resourceId,
        name: "vm-" + (i + 1) + "-" + j,
        resourceGroup: name,
        subscriptionId: sub.id,
        location,
        azureType: "microsoft.compute/virtualmachines",
        tags: hasTags ? { owner: "platform" } : {},
        findingCount: severity && j === 0 ? 1 : 0,
        edgeCount: j === 0 ? Number(i > 0) + Number(i + 1 < count) : 0,
      });
    }
    if (severity) {
      estate.findings.push({
        ...mockEstate.findings[0],
        resourceId: resourceIds[0],
        severity,
      });
      estate.severityCounts[severity]++;
    }
    if (i > 0)
      estate.edges.push({
        ...mockEstate.edges[0],
        sourceId: resourceIds[0],
        targetId: estate.resourceGroupSummaries[i - 1].resourceIds[0],
      });
    estate.resourceGroupSummaries.push({
      ...group,
      subscriptionName: sub.displayName,
      resourceCount: resourceIds.length,
      resourceIds,
      findingCount: severity ? 1 : 0,
    });
  }
  estate.resourceTypes = mockEstate.resourceTypes
    .filter((type) => type.azureType === "microsoft.compute/virtualmachines")
    .map((type) => ({ ...type, count: estate.resources.length }));
  estate.locations = [
    { name: "ukwest", count: Math.ceil(count / 2) * 5 },
    { name: "uksouth", count: Math.floor(count / 2) * 5 },
  ];
  estate.totals = {
    subscriptions: subscriptionCount,
    resources: estate.resources.length,
    resourceGroups: count,
    findings: estate.findings.length,
  };
  estate.tagCoverage = {
    tagged,
    untagged: estate.resources.length - tagged,
    percent: 80,
  };
  return estate;
}
