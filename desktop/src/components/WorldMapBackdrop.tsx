import { useId } from "react";
import { GRATICULE_PATH, LAND_PATH, SEA_PATH } from "./world-map";

/** Both map surfaces share the projection, shading and geographic grid. */
export function WorldMapBackdrop({ dotted = false }: { dotted?: boolean }) {
  const dots = useId();
  const landGradientId = useId();
  return (
    <g aria-hidden="true" className="world-map-backdrop">
      <defs>
        {dotted && (
          <pattern id={dots} width="2.1" height="2.1" patternUnits="userSpaceOnUse">
            <circle cx="1.05" cy="1.05" r="0.72" className="world-map-dot" />
          </pattern>
        )}
        <linearGradient id={landGradientId} x1="0" y1="0" x2="0" y2="1">
          <stop className="world-map-land-top" offset="0%" />
          <stop className="world-map-land-bottom" offset="100%" />
        </linearGradient>
      </defs>
      <path className="world-map-sea" d={SEA_PATH} />
      <path className="world-map-grid" d={GRATICULE_PATH} />
      <path className="world-map-land" d={LAND_PATH} fill={`url(#${dotted ? dots : landGradientId})`} fillRule="evenodd" />
    </g>
  );
}
