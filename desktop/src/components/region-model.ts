import { displayLocation } from "../azure-values";
import type { EstateSnapshot, RegionPoint } from "../types";
import { stableCompare } from "../ordering";

export interface RegionEntry {
  key: string;
  label: string;
  point: RegionPoint;
  storedName: string | null;
  count: number;
}

export function regionDirectory(estate: EstateSnapshot, missing: string) {
  const { azureMetadata, locations } = estate;
  const used = new Map<string, { name: string; count: number }>();
  for (const item of locations) {
    const key = item.name.toLowerCase();
    const existing = used.get(key);
    if (existing) existing.count += item.count;
    else used.set(key, { ...item });
  }
  const catalogue = Object.entries(azureMetadata.regions)
    .map(([key, point]) => {
      const location = used.get(key.toLowerCase());
      return {
        key,
        point,
        label: displayLocation(azureMetadata, key, missing),
        count: location?.count ?? 0,
        storedName: location?.name ?? null,
      };
    })
    .sort(
      (a, b) =>
        b.count - a.count ||
        stableCompare(a.label, b.label) ||
        stableCompare(a.key, b.key),
    );

  const keys = new Set(catalogue.map((entry) => entry.key.toLowerCase()));
  const unplaced = locations
    .filter((item) => !keys.has(item.name.toLowerCase()))
    .map((item) => {
      // The snapshot counts missing locations as "(none)". Dashboard filters use the empty string.
      const name = item.name === "(none)" ? "" : item.name;
      return {
        name,
        count: item.count,
        label: displayLocation(azureMetadata, name, missing),
      };
    });
  const active = catalogue.filter((entry) => entry.count > 0);
  const total = active.reduce((sum, entry) => sum + entry.count, 0);
  return { catalogue, active, total, unplaced };
}

export function matchesRegion(region: RegionEntry, query: string) {
  return [
    region.key,
    region.label,
    region.point.geography,
    region.point.physicalLocation,
  ].some((value) => value.toLowerCase().includes(query));
}

export function regionTypes(resources: EstateSnapshot["resources"]) {
  const index = new Map<string, Map<string, number>>();
  for (const resource of resources) {
    if (!resource.location) continue;
    const key = resource.location.toLowerCase();
    let types = index.get(key);
    if (!types) {
      types = new Map();
      index.set(key, types);
    }
    types.set(resource.azureType, (types.get(resource.azureType) ?? 0) + 1);
  }
  return index;
}

export interface RegionPin {
  region: RegionEntry;
  x: number;
  y: number;
}

interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}
function overlaps(a: Rect, b: Rect) {
  return (
    a.x < b.x + b.width + 4 &&
    a.x + a.width + 4 > b.x &&
    a.y < b.y + b.height + 4 &&
    a.y + a.height + 4 > b.y
  );
}

// Keep markers at the published coordinates. Only move their callouts.
// A dense cluster can run out of label space; the pins and directory remain.
export function regionCallouts(
  pins: RegionPin[],
  selected: string,
  hover: string | undefined,
  width: number,
  height: number,
) {
  const occupied: Rect[] = pins.map(({ x, y }) => ({
    x: x - 7,
    y: y - 7,
    width: 14,
    height: 14,
  }));
  const priority = (pin: RegionPin) =>
    pin.region.key === selected ? 2 : pin.region.count ? 1 : 0;
  const labelled = pins
    .filter((pin) => priority(pin))
    .sort((a, b) => priority(b) - priority(a));
  // Give busy views a readable spread of callouts, favouring the busiest
  // regions. Zooming increases the distance between pins and reveals more.
  const capacity = Math.max(3, Math.floor((width * height) / 76000));
  const chosen: RegionPin[] = [];
  for (const pin of labelled) {
    if (chosen.length >= capacity) break;
    if (
      labelled.length > capacity &&
      chosen.some((other) => Math.hypot(pin.x - other.x, pin.y - other.y) < 96)
    )
      continue;
    chosen.push(pin);
  }
  const hovered = pins.find((pin) => pin.region.key === hover);
  if (hovered && !chosen.includes(hovered)) chosen.push(hovered);
  return chosen.flatMap((pin) => {
    const count = pin.region.count ? pin.region.count.toLocaleString() : "";
    const fixed = 25 + (count ? 19 + count.length * 8 : 0);
    const available = Math.min(width - 16, 260);
    const maxChars = Math.max(3, Math.floor((available - fixed) / 8));
    const label =
      pin.region.label.length > maxChars
        ? pin.region.label.slice(0, maxChars - 1) + "…"
        : pin.region.label;
    const w = Math.min(available, fixed + label.length * 8);
    const h = 32;
    const gap = width > 550 ? 53 : 25;
    const right = pin.x + gap;
    const left = pin.x - w - gap;
    const sides = pin.x > width * 0.62 ? [left, right] : [right, left];
    // On narrow windows there may be room only above or below the pin.
    sides.push(Math.max(6, Math.min(width - w - 6, pin.x - w / 2)));
    // Hover never displaces an existing callout under the pointer.
    const offsets = [-42, 42, 0, -84, 84, -126, 126];
    if (pin.region.key === selected || pin === hovered)
      offsets.push(-168, 168, -210, 210);
    const candidates = offsets.flatMap((dy) =>
      sides.map((x) => ({
        x,
        y: pin.y + dy - h / 2,
        width: w,
        height: h,
      })),
    );
    const free = candidates.find(
      (box) =>
        box.x >= 6 &&
        box.y >= 6 &&
        box.x + w <= width - 6 &&
        box.y + h <= height - 6 &&
        !occupied.some((other) => overlaps(box, other)),
    );
    if (!free && pin.region.key !== selected) return [];
    const box = free ?? {
      x: Math.max(6, Math.min(width - w - 6, pin.x - w / 2)),
      y: pin.y > height / 2 ? pin.y - 49 : pin.y + 17,
      width: w,
      height: h,
    };
    occupied.push(box);
    return [
      {
        pin,
        box,
        count,
        label,
        anchorX: Math.max(box.x, Math.min(box.x + w, pin.x)),
        anchorY: box.y + h / 2,
      },
    ];
  });
}
