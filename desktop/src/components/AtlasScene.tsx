import { useId, useState } from "react";
import { fill, plural } from "../format";
import { useLabels } from "../labels";
import type { AtlasBlock, AtlasLayer, Island, buildAtlas } from "./atlas-model";

const positions = [
  { x: 170, y: 167, width: 130, labelX: 23, labelY: 8, tone: "sky" },
  { x: 548, y: 160, width: 117, labelX: 73, labelY: 8, tone: "mint" },
  { x: 353, y: 340, width: 204, labelX: 81, labelY: 66, tone: "violet" },
];
const bridges = [
  { key: "0-1", path: "M235 159 L482 159", x: 357, y: 159 },
  { key: "0-2", path: "M126 189V227 Q126 238 136 243L266 308", x: 176, y: 263 },
  { key: "1-2", path: "M581 190V223 Q581 234 568 240L424 312", x: 522, y: 263 },
];
// Paint from back to front. The heights give the roofs clearance for markers.
const lots = [
  [0, -24, 39],
  [-66, -8, 66],
  [33, -8, 31],
  [-33, 8, 42],
  [-99, 8, 34],
  [66, 8, 58],
  [0, 24, 43],
  [-66, 24, 53],
  [33, 40, 33],
  [-33, 40, 30],
];
const smallLots = [
  [-33, 0, 47],
  [33, 0, 36],
  [0, 17, 43],
];

function diamond(width: number, y = 0) {
  const h = width / 2;
  return `M0 ${y - h}l${width} ${h} -${width} ${h} -${width} -${h}Z`;
}

function Block({
  block,
  layer,
  lot,
  id,
}: {
  block: AtlasBlock;
  layer: AtlasLayer;
  lot: number[];
  id: string;
}) {
  const [x, y, h] = lot;
  const flag =
    layer === "tags"
      ? block.tagged < block.count
        ? "missing"
        : undefined
      : block.severity;
  return (
    <g
      transform={`translate(${x} ${y})`}
      opacity={layer !== "resources" && !flag ? 0.32 : 1}
      className={flag ? "atlas-" + flag + "-pin" : undefined}
    >
      <path d={diamond(30, 4)} className="atlas-shadow" />
      <path
        d={`M-28 0L0 14V${14 - h}L-28 -${h}Z`}
        fill={`url(#${id}-side)`}
        stroke="var(--top)"
      />
      <path
        d={`M0 14L28 0V-${h}L0 ${14 - h}Z`}
        fill="var(--right)"
        stroke="var(--top)"
      />
      {Array.from({ length: Math.floor((h - 3) / 10) }, (_, i) => (
        <g
          key={i}
          transform={`translate(0 ${-7 - i * 10})`}
          stroke="var(--glow)"
          fill="none"
        >
          <path
            d="M-27 0l27 13.5 27 -13.5"
            strokeOpacity=".4"
            strokeWidth="1.2"
          />
          <path d="M5 11l7 -3.5" strokeWidth="1.6" />
        </g>
      ))}
      <path
        d={diamond(28, -h)}
        fill={`url(#${id}-top)`}
        stroke="var(--glow)"
        strokeWidth="1.3"
      />
      <path
        d={diamond(20, -h)}
        fill="none"
        stroke="var(--atlas-highlight)"
        strokeOpacity=".48"
        strokeWidth=".8"
      />
      <path
        d={diamond(9, -h)}
        fill="var(--pin,var(--glow))"
        stroke="var(--atlas-highlight)"
        strokeOpacity=".55"
      />
      {flag && (
        <g transform={`translate(0 ${-h - 21})`} fill="var(--pin)">
          <path d="M0 21V0" stroke="var(--pin)" strokeWidth="1.6" />
          <circle r="14" opacity=".2" />
          <circle r="8" />
          <circle r="3" fill="var(--atlas-highlight)" />
        </g>
      )}
    </g>
  );
}

function Platform({
  island,
  slot,
  layer,
}: {
  island: Island;
  slot: number;
  layer: AtlasLayer;
}) {
  const id = useId();
  const { width: w, x, y } = positions[slot];
  const h = w / 2;
  const n = island.blocks.length;
  const layout = n === 1 ? [[0, 0, 49]] : n <= 3 ? smallLots : lots;
  const scale = n <= 3 ? Math.min(1.4, w / 120) : w / 195;
  return (
    <g transform={`translate(${x} ${y})`} strokeLinejoin="round">
      <defs>
        <linearGradient id={id + "-side"} x2="0" y2="1">
          <stop stopColor="var(--top)" />
          <stop offset="1" stopColor="var(--left)" />
        </linearGradient>
        <linearGradient id={id + "-top"} x2="1" y2=".4">
          <stop stopColor="var(--glow)" />
          <stop offset="1" stopColor="var(--top)" />
        </linearGradient>
      </defs>
      <path d={diamond(w + 6, 24)} className="atlas-shadow" />
      <path
        d={diamond(w + 3, 15)}
        fill="var(--right)"
        stroke="var(--top)"
        strokeWidth="1.3"
      />
      <path
        d={`M-${w} 0L0 ${h} ${w} 0v12L0 ${h + 12} -${w} 12Z`}
        fill="var(--right)"
        stroke="var(--top)"
        strokeWidth="1.3"
      />
      <path d={`M-${w} 0L0 ${h}v12L-${w} 12Z`} fill="var(--left)" />
      <path
        d={diamond(w)}
        className="atlas-deck"
        stroke="var(--glow)"
        strokeWidth="1.6"
      />
      <path
        d={diamond(w - 7)}
        fill="var(--top)"
        fillOpacity=".26"
        stroke="var(--top)"
        strokeWidth="1.2"
      />
      {Array.from({ length: Math.floor(w / 11) }, (_, i) => {
        const x = -w + 22 * (i + 1),
          height = w - Math.abs(x);
        return (
          <path
            key={x}
            d={`M${x} ${-height / 2}v${height}`}
            stroke="var(--glow)"
            strokeOpacity=".15"
          />
        );
      })}
      <path
        d={`M-${w} 7L0 ${h + 7} ${w} 7`}
        stroke="var(--glow)"
        strokeWidth="1.4"
        fill="none"
      />
      <g className="atlas-buildings" transform={`scale(${scale})`}>
        {island.blocks.map((block, i) => (
          <Block key={i} id={id} block={block} layer={layer} lot={layout[i]} />
        ))}
      </g>
    </g>
  );
}

export function AtlasScene({
  model,
  layer,
  onIsland,
}: {
  model: ReturnType<typeof buildAtlas>;
  layer: AtlasLayer;
  onIsland: (island: Island, title: string) => void;
}) {
  const { atlas: a, dashboard: d } = useLabels().desktop.overview;
  const [hovered, setHovered] = useState<number>();
  const [focused, setFocused] = useState<number>();
  const active = hovered ?? focused;
  const { islands, mode } = model;
  if (!islands.length) return <p className="atlas-empty">{a.empty}</p>;
  const slots =
    islands.length === 1 ? [2] : islands.length === 2 ? [0, 2] : [0, 1, 2];
  const single = islands.length === 1;
  const tiles = islands.map((island, i) => {
    const slot = slots[i];
    const group = island.groups[0].summary;
    const title = island.risk
      ? a[island.risk]
      : mode === "subscription"
        ? group.subscriptionName
        : group.name;
    const metric =
      layer === "tags"
        ? fill(a.tagged, {
            tagged: island.tagged.toLocaleString(),
            total: island.resources.toLocaleString(),
          })
        : layer === "findings"
          ? plural(a.findings, island.findings, {
              count: island.findings.toLocaleString(),
            })
          : plural(a.resources, island.resources, {
              count: island.resources.toLocaleString(),
            });
    const context =
      mode === "group"
        ? group.subscriptionName
        : plural(d.groups_context, island.groups.length, {
            count: island.groups.length.toLocaleString(),
          });
    return { island, slot, title, metric, context, position: positions[slot] };
  });
  return (
    <div className="atlas-scene">
      <svg viewBox="0 0 750 470" aria-hidden="true">
        {bridges.map(({ key, path, x, y }) => {
          const [from, to] = key
            .split("-")
            .map(Number)
            .map((slot) => slots.indexOf(slot));
          if (!model.bridges.has(`${from}-${to}`)) return null;
          return (
            <g key={key} fill="none" className="atlas-bridge">
              <path d={path} strokeWidth="10" stroke="var(--az-canvas)" />
              <path
                d={path}
                strokeWidth="7"
                strokeOpacity=".28"
                stroke="currentColor"
              />
              <path d={path} strokeWidth="2" stroke="currentColor" />
              <circle cx={x} cy={y} r="6" fill="currentColor" opacity=".45" />
              <circle cx={x} cy={y} r="3" fill="var(--atlas-highlight)" />
            </g>
          );
        })}
        {tiles.map(({ island, slot, position, title, context, metric }, i) => (
          <g
            key={slot}
            className={`atlas-island atlas-${position.tone}`}
            data-active={active === i}
            opacity={active === undefined || active === i ? 1 : 0.5}
            transform={single ? "translate(-26 -91)" : undefined}
            onMouseEnter={() => setHovered(i)}
            onMouseLeave={() => setHovered(undefined)}
            onClick={() => onIsland(island, title)}
          >
            <title>{[title, context, metric].join(" · ")}</title>
            <path
              d={["M170 60v32", "M548 60v32", "M516 310h72"][slot]}
              stroke="var(--az-text-secondary)"
              opacity=".55"
            />
            <Platform island={island} slot={slot} layer={layer} />
          </g>
        ))}
      </svg>
      {tiles.map(({ island, slot, position, title, context, metric }, i) => (
        <button
          key={slot}
          className={`atlas-label atlas-${position.tone}`}
          style={{
            left: (single ? 78 : position.labelX) + "%",
            top: (single ? 47 : position.labelY) + "%",
          }}
          onMouseEnter={() => setHovered(i)}
          onMouseLeave={() => setHovered(undefined)}
          onFocus={() => setFocused(i)}
          onBlur={() => setFocused(undefined)}
          data-active={active === i}
          aria-haspopup="dialog"
          title={[title, context, metric].join(" · ")}
          onClick={() => onIsland(island, title)}
        >
          <strong>
            <i />
            <span>{title}</span>
          </strong>
          {mode !== "group" ||
          islands.some(
            (other) =>
              other !== island && other.groups[0].summary.name === title,
          ) ? (
            <small>{context}</small>
          ) : null}
          <small>{metric}</small>
        </button>
      ))}
    </div>
  );
}
