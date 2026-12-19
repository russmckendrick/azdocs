import { describe, expect, it } from "vitest";
import { atlasEstate } from "../fixtures/atlas-estate";
import { mockEstate } from "../mock-data";
import { resourceMatchesDashboard } from "./dashboard-model";
import {
  matchesRegion,
  regionCallouts,
  regionDirectory,
  regionTypes,
} from "./region-model";

describe("region directory", () => {
  it("keeps global and missing locations outside the regional share", () => {
    const { total, unplaced } = regionDirectory(
      {
        ...mockEstate,
        locations: [
          ...mockEstate.locations,
          { name: "global", count: 12 },
          { name: "(none)", count: 7 },
        ],
      },
      "Not stored",
    );
    expect(total).toBe(15);
    expect(unplaced.map((item) => item.name)).toEqual(["global", ""]);
    expect(
      resourceMatchesDashboard(
        { ...mockEstate.resources[0], location: null },
        { location: unplaced[1].name },
      ),
    ).toBe(true);
  });

  it("combines differently cased codes and opens the same resources in Estate", () => {
    const { active } = regionDirectory(
      {
        ...mockEstate,
        locations: [
          { name: "UKSouth", count: 7 },
          { name: "uksouth", count: 6 },
        ],
      },
      "",
    );
    expect(active).toHaveLength(1);
    expect(active[0]).toMatchObject({ count: 13, storedName: "UKSouth" });
    expect(
      resourceMatchesDashboard(
        { ...mockEstate.resources[0], location: "uksouth" },
        { location: active[0].storedName! },
      ),
    ).toBe(true);
  });

  it("matches programmatic names, geographies and cities", () => {
    const {
      active: [region],
    } = regionDirectory(mockEstate, "");
    for (const query of ["uksouth", "uk south", "united kingdom", "london"])
      expect(matchesRegion(region, query)).toBe(true);
    expect(matchesRegion(region, "cardiff")).toBe(false);
  });

  it("accounts for every resource across 5,000 groups", () => {
    const estate = atlasEstate();
    const { active, total } = regionDirectory(estate, "");
    const types = regionTypes(estate.resources);
    expect(total).toBe(25000);
    expect(active.map((region) => region.key)).toEqual(["uksouth", "ukwest"]);
    for (const { key, count } of active) {
      expect(count).toBe(12500);
      expect(types.get(key)?.get("microsoft.compute/virtualmachines")).toBe(
        count,
      );
    }
  });
});

describe("region callouts", () => {
  const { catalogue } = regionDirectory(mockEstate, "");
  it("keeps neighbouring labels separate and stationary on hover", () => {
    const pins = catalogue
      .slice(0, 2)
      .map((region, i) => ({ region, x: 395 - i * 5, y: 230 }));
    const calls = regionCallouts(pins, "uksouth", undefined, 800, 600);
    expect(regionCallouts(pins, "uksouth", "ukwest", 800, 600)).toEqual(calls);
    const [a, b] = calls.map((c) => c.box);
    expect(b.x + b.width).toBeLessThan(a.x);
  });

  it("gives selection and hover priority in a crowded cluster", () => {
    const pins = catalogue.map((region) => ({
      region: { ...region, count: 12500 },
      x: 200,
      y: 160,
    }));
    const calls = regionCallouts(pins, "ukwest", "japaneast", 400, 320);
    expect(calls.map((c) => c.pin.region.key)).toEqual(["ukwest", "japaneast"]);
    for (const { box } of calls) {
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(400);
    }
  });
});
