import { SegmentedControl } from "./workspace-controls";
import {
  geoArea,
  geoDistance,
  geoGraticule,
  geoInterpolate,
  geoOrthographic,
  geoPath,
} from "d3-geo";
import {
  useEffect,
  useEffectEvent,
  useId,
  useMemo,
  useRef,
  useState,
  type MouseEvent,
  type PointerEvent,
} from "react";
import { Crosshair, Earth, Hand, Map as MapIcon } from "lucide-react";
import { fill } from "../format";
import { useLabels } from "../labels";
import { LAND_RINGS } from "./land-outline";
import { MapControls } from "./MapControls";
import {
  regionCallouts,
  type RegionEntry,
  type RegionPin,
} from "./region-model";
import {
  applyCamera,
  clampCamera,
  MAP_ZOOM_MAX,
  MAP_ZOOM_STEP,
  panCamera,
  useMapCamera,
} from "./use-map-camera";
import { MAP_HEIGHT, MAP_WIDTH, project } from "./world-map";
import { WorldMapBackdrop } from "./WorldMapBackdrop";

type Coordinates = [number, number];

// The report outline stores rings independently. D3 clips on the sphere, so
// restore closure and winding before projecting, then use even-odd fill for lakes.
const land = {
  type: "MultiPolygon" as const,
  coordinates: LAND_RINGS.map((ring) => {
    const points: Coordinates[] = [];
    for (let i = 0; i < ring.length; i += 2)
      points.push([ring[i], ring[i + 1]]);
    const first = points[0];
    const last = points[points.length - 1];
    if (first[0] !== last[0] || first[1] !== last[1]) points.push(first);
    if (geoArea({ type: "Polygon", coordinates: [points] }) > 2 * Math.PI)
      points.reverse();
    return [points];
  }),
};
const grid = geoGraticule().step([15, 15])();
const coordinates = (region: RegionEntry): Coordinates => [
  region.point.longitude,
  region.point.latitude,
];
function home(region?: RegionEntry): Coordinates {
  return region
    ? [region.point.longitude + 9, region.point.latitude * 0.68]
    : [8, 24];
}

function GlobeSurface({
  cx,
  cy,
  radius,
  coast,
  lines,
}: {
  cx: number;
  cy: number;
  radius: number;
  coast: string;
  lines: string;
}) {
  const id = useId();
  return (
    <g className="region-sphere" aria-hidden="true">
      <defs>
        <radialGradient id={id + "-ocean"} cx="42%" cy="32%" r="71%">
          <stop offset="0" stopColor="var(--sea-light)" />
          <stop offset=".77" stopColor="var(--sea-dark)" />
          <stop offset="1" stopColor="var(--sea-edge)" />
        </radialGradient>
        <linearGradient id={id + "-terrain"} x1="0" x2=".8" y1="0" y2="1">
          <stop stopColor="var(--land-light)" />
          <stop offset="1" stopColor="var(--land-dark)" />
        </linearGradient>
        <pattern
          id={id + "-dots"}
          width="4"
          height="4"
          patternUnits="userSpaceOnUse"
        >
          <circle cx="2" cy="2" r=".82" fill="var(--land-ink)" />
        </pattern>
        <radialGradient id={id + "-limb"}>
          <stop offset=".68" stopColor="var(--sea-dark)" stopOpacity="0" />
          <stop offset=".95" stopColor="var(--sea-dark)" stopOpacity=".4" />
          <stop offset="1" stopColor="var(--land-ink)" stopOpacity=".35" />
        </radialGradient>
      </defs>
      <circle className="region-orbit" cx={cx} cy={cy} r={radius + 12} />
      <circle cx={cx} cy={cy} r={radius} fill={`url(#${id}-ocean)`} />
      <path
        d={coast}
        fill={`url(#${id}-terrain)`}
        fillRule="evenodd"
        stroke="var(--land-edge)"
        strokeWidth=".85"
      />
      <path
        d={coast}
        fill={`url(#${id}-dots)`}
        fillRule="evenodd"
        opacity=".7"
      />
      <path d={lines} className="region-graticule" fill="none" />
      <circle
        cx={cx}
        cy={cy}
        r={radius}
        fill={`url(#${id}-limb)`}
        stroke="var(--land-edge)"
      />
    </g>
  );
}

export function RegionMap({
  regions,
  selected,
  onSelect,
  focusNonce,
  hover,
  onHover,
}: {
  regions: RegionEntry[];
  selected?: RegionEntry;
  onSelect: (entry: RegionEntry) => void;
  focusNonce: number;
  hover?: string;
  onHover: (key?: string) => void;
}) {
  const words = useLabels().desktop.regions;
  const host = useRef<HTMLDivElement>(null);
  const [{ width, height }, setSize] = useState({ width: 800, height: 600 });
  const [globe, setGlobe] = useState(true);
  const [center, setCenter] = useState<Coordinates>(() => home(selected));
  const [zoom, setZoom] = useState(1);
  const drag = useRef<{
    x: number;
    y: number;
    origin: Coordinates;
    moved: boolean;
    pointerId: number;
  } | null>(null);
  const motion = useRef(0);
  const flat = useMapCamera(width, height);
  const { setCamera } = flat;
  const scale = Math.min((width - 26) / MAP_WIDTH, (height - 24) / MAP_HEIGHT);
  const xOffset = (width - MAP_WIDTH * scale) / 2;
  const yOffset = (height - MAP_HEIGHT * scale) / 2;
  const radius = Math.max(20, Math.min(width, height) / 2 - 22) * zoom;
  const cx = width / 2;
  const cy = height / 2;

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const observer = new ResizeObserver(([{ contentRect }]) => {
      if (contentRect.width && contentRect.height)
        setSize({
          width: Math.max(1, Math.floor(contentRect.width)),
          height: Math.max(1, Math.floor(contentRect.height)),
        });
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  function stop() {
    cancelAnimationFrame(motion.current);
  }
  function aim(target: Coordinates) {
    stop();
    if (
      window.matchMedia("(prefers-reduced-motion: reduce)").matches ||
      geoDistance(center, target) < 0.002
    ) {
      setCenter(target);
      return;
    }
    const interpolate = geoInterpolate(center, target);
    const start = performance.now();
    const frame = (now: number) => {
      const t = Math.min(1, Math.max(0, now - start) / 540);
      setCenter(interpolate(t * t * (3 - 2 * t)));
      if (t < 1) motion.current = requestAnimationFrame(frame);
    };
    motion.current = requestAnimationFrame(frame);
  }
  const focusSelection = useEffectEvent(() => {
    if (!selected) return;
    if (globe) {
      aim(zoom > 1 ? coordinates(selected) : home(selected));
    } else {
      const [x, y] = project(...coordinates(selected));
      setCamera(({ k }) =>
        clampCamera(
          {
            k,
            tx: cx - (x * scale + xOffset) * k,
            ty: cy - (y * scale + yOffset) * k,
          },
          width,
          height,
        ),
      );
    }
  });
  // A selection or resize moves the camera once. Dragging must leave it free.
  useEffect(() => {
    focusSelection();
    return stop;
  }, [selected, focusNonce, globe, width, height]);

  const projection = useMemo(
    () =>
      geoOrthographic()
        .scale(radius)
        .translate([cx, cy])
        .rotate([-center[0], -center[1]])
        .precision(0.45),
    [center, radius, cx, cy],
  );
  const surface = useMemo(() => {
    if (!globe) return null;
    const path = geoPath(projection);
    return (
      <GlobeSurface
        cx={cx}
        cy={cy}
        radius={radius}
        coast={path(land) ?? ""}
        lines={path(grid) ?? ""}
      />
    );
  }, [globe, projection, cx, cy, radius]);
  const pins = useMemo(
    () =>
      regions.flatMap((region) => {
        const coord = coordinates(region);
        if (globe && geoDistance(coord, center) > Math.PI / 2) return [];
        const [u, v] = project(...coord);
        const position = globe
          ? projection(coord)
          : applyCamera(flat.camera, u * scale + xOffset, v * scale + yOffset);
        if (!position) return [];
        const [x, y] = position;
        if (x < 0 || y < 0 || x > width || y > height) return [];
        return [{ region, x, y }];
      }),
    [
      regions,
      globe,
      center,
      projection,
      flat.camera,
      width,
      height,
      scale,
      xOffset,
      yOffset,
    ],
  );

  const selectedKey = selected?.key ?? "";
  const callouts = regionCallouts(pins, selectedKey, hover, width, height);
  const place = (pin: RegionPin) =>
    pin.region.key === selectedKey ? 2 : pin.region.count ? 1 : 0;
  function nearest(event: MouseEvent<SVGSVGElement>) {
    const bounds = event.currentTarget.getBoundingClientRect();
    const x = event.clientX - bounds.left,
      y = event.clientY - bounds.top;
    const label = callouts.find(
      ({ box }) =>
        x >= box.x &&
        x <= box.x + box.width &&
        y >= box.y &&
        y <= box.y + box.height,
    );
    if (label) return label.pin.region;
    let best: RegionEntry | undefined;
    let distance = 12;
    for (const pin of pins) {
      const d = Math.hypot(pin.x - x, pin.y - y);
      if (d < distance) {
        best = pin.region;
        distance = d;
      }
    }
    return best;
  }
  function rotate(origin: Coordinates, dx: number, dy: number): Coordinates {
    const units = 180 / (Math.PI * radius);
    return [
      origin[0] - dx * units,
      Math.min(89, Math.max(-89, origin[1] + dy * units)),
    ];
  }
  function press(event: PointerEvent<SVGSVGElement>) {
    if (event.button !== 0) return;
    stop();
    drag.current = {
      x: event.clientX,
      y: event.clientY,
      origin: center,
      moved: false,
      pointerId: event.pointerId,
    };
    event.currentTarget.setPointerCapture(event.pointerId);
  }
  function move(event: PointerEvent<SVGSVGElement>) {
    const start = drag.current;
    if (!start || event.pointerId !== start.pointerId || !event.buttons) return;
    const dx = event.clientX - start.x,
      dy = event.clientY - start.y;
    if (!start.moved && Math.hypot(dx, dy) < 3) return;
    start.moved = true;
    setCenter(rotate(start.origin, dx, dy));
  }
  function changeZoom(inward: boolean) {
    if (!globe) {
      if (inward && selected && !flat.canZoomOut) {
        const [x, y] = project(...coordinates(selected));
        const k = MAP_ZOOM_STEP;
        setCamera(
          clampCamera(
            {
              k,
              tx: cx - (x * scale + xOffset) * k,
              ty: cy - (y * scale + yOffset) * k,
            },
            width,
            height,
          ),
        );
      } else if (inward) flat.zoomIn();
      else flat.zoomOut();
      return;
    }
    stop();
    if (
      selected &&
      inward &&
      zoom === 1 &&
      geoDistance(center, home(selected)) < 0.002
    )
      aim(coordinates(selected));
    setZoom((k) =>
      Math.max(
        1,
        Math.min(
          MAP_ZOOM_MAX,
          k * (inward ? MAP_ZOOM_STEP : 1 / MAP_ZOOM_STEP),
        ),
      ),
    );
  }
  function reset() {
    if (!globe) return flat.reset();
    setZoom(1);
    aim(home(selected));
  }

  return (
    <section
      className="region-stage"
      data-globe={globe}
      aria-label={words.map_aria}
    >
      <SegmentedControl
        className="region-projection"
        label={words.projection}
        value={globe ? "globe" : "map"}
        onChange={(value) => setGlobe(value === "globe")}
        options={[
          { value: "globe", label: words.globe, icon: <Earth size={15} /> },
          { value: "map", label: words.map, icon: <MapIcon size={15} /> },
        ]}
      />
      <div className="region-viewport" ref={host}>
        <svg
          role="group"
          tabIndex={0}
          aria-label={globe ? words.globe_help : words.map_help}
          width={width}
          height={height}
          className={globe || flat.canZoomOut ? "map-pannable" : undefined}
          {...(globe
            ? { onPointerDown: press, onPointerMove: move }
            : flat.pointerHandlers)}
          onMouseMove={(event) => {
            if (!event.buttons) onHover(nearest(event)?.key);
          }}
          onMouseLeave={() => onHover()}
          onClick={(event) => {
            if (globe ? drag.current?.moved : flat.consumedByDrag()) return;
            const entry = nearest(event);
            if (entry) onSelect(entry);
          }}
          onKeyDown={(event) => {
            if (event.key === "+" || event.key === "=") changeZoom(true);
            else if (event.key === "-") changeZoom(false);
            else if (event.key === "0") reset();
            else if (event.key.startsWith("Arrow")) {
              const x =
                Number(event.key === "ArrowLeft") -
                Number(event.key === "ArrowRight");
              const y =
                Number(event.key === "ArrowUp") -
                Number(event.key === "ArrowDown");
              if (globe) {
                stop();
                setCenter(rotate(center, x * 48, y * 48));
              } else
                setCamera((c) => panCamera(c, x * 48, y * 48, width, height));
            } else return;
            event.preventDefault();
          }}
        >
          {globe ? (
            surface
          ) : (
            <g
              transform={`translate(${flat.camera.tx + xOffset * flat.camera.k} ${flat.camera.ty + yOffset * flat.camera.k}) scale(${flat.camera.k * scale})`}
            >
              <WorldMapBackdrop />
            </g>
          )}
          {callouts.map(({ pin, anchorX, anchorY }) => (
            <path
              key={pin.region.key}
              className="region-line"
              data-selected={pin.region.key === selectedKey}
              d={`M${pin.x},${pin.y} L${anchorX},${anchorY}`}
            />
          ))}
          {[...pins]
            .sort((a, b) => place(a) - place(b))
            .map(({ region, x, y }) => {
              const highlight =
                region.key === selectedKey || region.key === hover;
              const inUse = region.count > 0;
              return (
                <g
                  className="regions-mark"
                  key={region.key}
                  role="button"
                  tabIndex={0}
                  aria-pressed={region.key === selectedKey}
                  aria-label={fill(words.show_region, { name: region.label })}
                  data-highlight={highlight}
                  data-used={inUse}
                  onFocus={() => onHover(region.key)}
                  onBlur={() => onHover()}
                  onKeyDown={(event) => {
                    if (event.key === "Enter" || event.key === " ") {
                      event.preventDefault();
                      onSelect(region);
                    }
                  }}
                >
                  <title>
                    {region.label} · {region.point.physicalLocation}
                  </title>
                  <circle className="regions-mark-target" cx={x} cy={y} r={8} />
                  {highlight && (
                    <circle className="map-pulse" cx={x} cy={y} r={6} />
                  )}
                  <circle
                    className="region-dot"
                    cx={x}
                    cy={y}
                    r={highlight ? 5 : inUse ? 4 : 3}
                  />
                </g>
              );
            })}
          {callouts.map(({ pin: { region }, box, count, label }) => {
            const badgeWidth = count ? count.length * 8 + 14 : 0;
            return (
              <g
                className="region-callout"
                key={region.key}
                aria-hidden="true"
                data-selected={region.key === selectedKey}
                transform={`translate(${box.x} ${box.y})`}
              >
                <rect width={box.width} height={box.height} rx={9} />
                <text x={11} y={21}>
                  {label}
                </text>
                {count && (
                  <>
                    <rect
                      className="region-badge"
                      x={box.width - badgeWidth - 5}
                      y={5}
                      width={badgeWidth}
                      height={22}
                      rx={6}
                    />
                    <text
                      className="region-count"
                      textAnchor="middle"
                      x={box.width - badgeWidth / 2 - 5}
                      y={20.5}
                    >
                      {count}
                    </text>
                  </>
                )}
              </g>
            );
          })}
        </svg>
      </div>
      <footer>
        {(globe || flat.canZoomOut) && (
          <span>
            <Hand size={14} />
            {globe ? words.roam : words.pan}
          </span>
        )}
        <div className="region-camera">
          {selected && (
            <button
              className="region-aim"
              title={fill(words.recenter, { name: selected.label })}
              aria-label={fill(words.recenter, { name: selected.label })}
              onClick={() => onSelect(selected)}
            >
              <Crosshair size={17} />
            </button>
          )}
          <MapControls
            onZoomIn={() => changeZoom(true)}
            onZoomOut={() => changeZoom(false)}
            onReset={reset}
            canZoomIn={globe ? zoom < MAP_ZOOM_MAX : flat.canZoomIn}
            canReset={
              globe
                ? zoom > 1 || geoDistance(center, home(selected)) > 0.002
                : flat.canZoomOut
            }
            canZoomOut={globe ? zoom > 1 : flat.canZoomOut}
          />
        </div>
      </footer>
    </section>
  );
}
