// Regenerate from the browser preview without running a server or loading user data.
import { build } from "vite";
import { copyFile, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";

const here = (path) => new URL(path, import.meta.url);
const result = await build({
  configFile: false,
  build: { ssr: fileURLToPath(here("../../src/mock-data.ts")), write: false },
});
const code = result.output[0].code;
const {
  mockBootstrap,
  mockComparison,
  mockNetwork,
  mockEstate: estate,
  mockResourceDetails,
  mockQueryPack,
  mockQueryRows,
} = await import(
  "data:text/javascript;base64," + Buffer.from(code).toString("base64")
);
const { id, status, createdAt, resourceGroups, findings, edges } = estate;
const demo = {
  id,
  status,
  createdAt: new Date(createdAt).toLocaleDateString("en-GB", {
    day: "numeric",
    month: "short",
    year: "numeric",
    timeZone: "UTC",
  }),
  tenant: mockBootstrap.tenants.find((t) => t.tenantId === estate.tenantId)
    .name,
  subscriptions: estate.subscriptions.map(({ id, displayName }) => ({
    subscriptionId: id,
    name: displayName,
  })),
  resourceGroups,
  resources: estate.resources.map(
    ({
      displayId,
      name,
      azureType,
      resourceGroup,
      subscriptionId,
      location,
      tags,
      kind,
      id,
    }) => ({
      ...mockResourceDetails[id],
      id: displayId,
      name,
      type: azureType,
      resourceGroup,
      subscriptionId,
      location,
      tags,
      kind,
    }),
  ),
  findings,
  // The wire snapshot has already collapsed ARM subnet endpoints to VNets.
  // Restore the recorded placement before passing the fixture to Rust.
  edges: edges.map(edge => ["nic_in_subnet", "in_vnet"].includes(edge.kind)
    ? { ...edge, targetId: mockNetwork.placement.get(edge.sourceId) ?? edge.targetId }
    : edge),
  comparison: mockComparison,
  queryRuns: estate.queryRuns,
  required: mockBootstrap.requiredTags,
  history: mockBootstrap.snapshots.map(s => ({
    ...s,
    date: new Date(s.createdAt).toLocaleDateString("en-GB", {
      day: "numeric", month: "short", year: "numeric", timeZone: "UTC",
    }),
  })),
  queries: Object.fromEntries(
    mockQueryPack
      .map((q) => [q.name, mockQueryRows(q.name).rows])
      .filter(([, rows]) => rows.length),
  ),
};
for (const row of demo.resources) {
  const children = mockNetwork.subnets.filter(s => s.vnetId === row.id.toLowerCase());
  if (children.length) {
    row.properties = { ...row.properties, subnets: children.map(({id, name, prefix}) => ({
      id, name, properties: { addressPrefix: prefix },
    })) };
  }
}
await writeFile(here("estate.json"), JSON.stringify(demo, null, 2) + "\n");
for (const [source, target] of [
  ["files/inter-latin-wght-normal.woff2", "inter.woff2"],
  ["LICENSE", "Inter-OFL.txt"],
]) {
  await copyFile(
    here("../../node_modules/@fontsource-variable/inter/" + source),
    here(target),
  );
}
// Geometry receives the resolved label pack as an argument. Keep the React
// context and the browser's default label data out of the embedded runtime.
const geometry = await build({
  plugins: [
    {
      name: "geometry-only",
      enforce: "pre",
      load(id) {
        if (id.endsWith("/src/labels.ts"))
          return "export const DEFAULT_LABELS = {}; export const labels = () => DEFAULT_LABELS;";
      },
    },
  ],
  configFile: false,
  build: {
    rollupOptions: {
      external: ["react"],
      output: { globals: { react: "undefined" } },
    },
    lib: {
      entry: fileURLToPath(here("layout.js")),
      name: "AzLayout",
      formats: ["iife"],
    },
    write: false,
    target: "es2022",
    minify: false,
  },
});
await writeFile(here("layout.bundle.js"), geometry[0].output[0].code);
