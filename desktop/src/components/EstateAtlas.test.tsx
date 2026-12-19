import { it, expect, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { atlasEstate } from "../fixtures/atlas-estate";
import { mockBootstrap, mockEstate } from "../mock-data";
import { DEFAULT_LABELS } from "../labels";
import { OverviewView } from "./OverviewView";
import { buildAtlas } from "./atlas-model";
const a = DEFAULT_LABELS.desktop.overview.atlas;

it("conserves every group, resource, finding and tagged resource in a bounded scene", () => {
  const estate = atlasEstate();
  const { islands, mode } = buildAtlas(estate);
  expect(mode).toBe("risk");
  expect(islands).toHaveLength(3);
  expect(
    new Set(islands.flatMap((i) => i.groups.map((g) => g.summary.id))).size,
  ).toBe(5000);
  expect(islands.reduce((n, i) => n + i.findings, 0)).toBe(
    estate.findings.length,
  );
  const blocks = islands.flatMap((i) => i.blocks);
  expect(blocks).toHaveLength(30);
  expect(blocks.reduce((n, b) => n + b.count, 0)).toBe(25000);
  expect(blocks.reduce((n, b) => n + b.tagged, 0)).toBe(
    estate.tagCoverage.tagged,
  );
  expect(islands.find((i) => i.risk === "high")?.groups.length).toBe(
    estate.severityCounts.high,
  );
});

it("rolls up subscriptions and respects the selected scope", () => {
  const estate = atlasEstate(50, 2);
  const model = buildAtlas(estate);
  expect(model.mode).toBe("subscription");
  expect(model.islands).toHaveLength(2);
  expect(model.bridges.size).toBe(1);
  const scoped = buildAtlas(estate, "sub-0");
  expect(scoped.groups).toHaveLength(25);
  expect(scoped.groups.every((g) => g.summary.subscriptionId === "sub-0")).toBe(
    true,
  );
  expect(scoped.bridges.size).toBe(0);
});

it("keeps empty groups and only connects islands linked by a stored edge", () => {
  const estate = {
    ...mockEstate,
    edges: [],
    resourceGroupSummaries: mockEstate.resourceGroupSummaries.map((g) => ({
      ...g,
      resourceCount: 0,
      resourceIds: [],
      findingCount: 0,
    })),
  };
  const model = buildAtlas(estate);
  expect(model.islands).toHaveLength(3);
  expect(model.islands.flatMap((i) => i.blocks)).toHaveLength(0);
  expect(model.bridges.size).toBe(0);
  expect(buildAtlas(mockEstate).bridges.size).toBe(1);
  expect(buildAtlas(estate, "absent").islands).toHaveLength(0);
});

it("highlights the matching island when its label receives keyboard focus", () => {
  const { container } = render(
    <OverviewView
      estate={mockEstate}
      bootstrap={mockBootstrap}
      onOpenResults={vi.fn()}
      onOpenResource={vi.fn()}
      onOpenRelationships={vi.fn()}
      onLoadSnapshot={vi.fn()}
      onOpenRegions={vi.fn()}
    />,
  );
  const label = container.querySelector(".atlas-label")!;
  fireEvent.focus(label);
  expect(container.querySelector(".atlas-island")).toHaveAttribute("data-active", "true");
  fireEvent.blur(label);
  expect(container.querySelector(".atlas-island[data-active=true]")).toBeNull();
});

it("finds and opens the last group without mounting thousands of rows", () => {
  const estate = atlasEstate();
  const onOpenResource = vi.fn();
  const { container } = render(
    <OverviewView
      estate={estate}
      bootstrap={mockBootstrap}
      onOpenResults={vi.fn()}
      onOpenResource={onOpenResource}
      onOpenRelationships={vi.fn()}
      onLoadSnapshot={vi.fn()}
      onOpenRegions={vi.fn()}
    />,
  );
  expect(container.querySelectorAll(".atlas-label")).toHaveLength(3);
  fireEvent.click(
    screen.getByRole("button", { name: /5,?000 resource groups/i }),
  );
  expect(container.querySelectorAll(".atlas-rows button")).toHaveLength(40);
  fireEvent.click(screen.getByRole("button", { name: a.next }));
  expect(container.querySelectorAll(".atlas-rows button")).toHaveLength(40);
  fireEvent.change(screen.getByRole("searchbox"), {
    target: { value: "RG-service-05000" },
  });
  const search = screen.getByRole("searchbox");
  fireEvent.click(screen.getByRole("button", { name: DEFAULT_LABELS.desktop.estate.clear_search }));
  expect(search).toHaveFocus();
  expect(search).toHaveValue("");
  expect(container.querySelectorAll(".atlas-rows button")).toHaveLength(40);
  fireEvent.change(search, { target: { value: "RG-service-05000" } });
  expect(container.querySelectorAll(".atlas-rows button")).toHaveLength(1);
  fireEvent.click(screen.getByRole("button", { name: /rg-service-05000/ }));
  const dialog = screen.getByRole("dialog", { name: "rg-service-05000" });
  fireEvent.click(within(dialog).getByRole("button", { name: /vm-5000-0/ }));
  expect(onOpenResource).toHaveBeenCalledWith(
    estate.resourceGroupSummaries[4999].resourceIds[0],
  );
});
