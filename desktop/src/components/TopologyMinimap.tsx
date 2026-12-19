import { useImperativeHandle, useRef, useState, type Ref, type PointerEvent } from "react";
import { Map as MapIcon, Minus } from "lucide-react";
import { useLabels } from "../labels";
import type { LabelRect } from "./topology-presentation";
import type { Placement } from "./topology-layout";
import { cssToken } from "./graph-tokens";

export interface MinimapHandle {
  draw: (boxes: ReadonlyMap<string, LabelRect>) => void;
  updateViewport: (extent: LabelRect) => void;
}

const WIDTH = 160;
const HEIGHT = 96;

export function TopologyMinimap({ ref, onPan }: {
  ref: Ref<MinimapHandle>;
  onPan: (point: Placement) => void;
}) {
  const [open, setOpen] = useState(true);
  const { tools } = useLabels().desktop.topology;
  const canvas = useRef<HTMLCanvasElement>(null);
  const windowRef = useRef<HTMLDivElement>(null);
  const origin = useRef({ x: 0, y: 0, scaleX: 1, scaleY: 1 });
  const camera = useRef({ x: 0, y: 0, width: 0, height: 0 });

  // Redraw the static silhouette only on layout changes. A pan or zoom
  // moves just one rectangle, even for a subscription with thousands of groups.
  useImperativeHandle(ref, () => ({
    draw(boxes) {
      const ctx = canvas.current?.getContext("2d");
      if (!ctx || !boxes.size) return;
      let x = Infinity, y = Infinity, right = -Infinity, bottom = -Infinity;
      for (const box of boxes.values()) {
        x = Math.min(x, box.x1);
        y = Math.min(y, box.y1);
        right = Math.max(right, box.x2);
        bottom = Math.max(bottom, box.y2);
      }
      const scaleX = WIDTH / Math.max(right - x, 1);
      const scaleY = HEIGHT / Math.max(bottom - y, 1);
      origin.current = { x, y, scaleX, scaleY };
      ctx.setTransform(2, 0, 0, 2, 0, 0);
      ctx.clearRect(0, 0, WIDTH, HEIGHT);
      ctx.fillStyle = cssToken("--kind-structure", cssToken("--az-primary", ""));
      for (const box of boxes.values()) {
        ctx.fillRect((box.x1 - x) * scaleX, (box.y1 - y) * scaleY,
          Math.max(1, (box.x2 - box.x1) * scaleX), Math.max(1, (box.y2 - box.y1) * scaleY));
      }
    },
    updateViewport(extent) {
      const viewport = windowRef.current;
      if (!viewport) return;
      const { x, y, scaleX, scaleY } = origin.current;
      camera.current = {
        x: (extent.x1 + extent.x2) / 2, y: (extent.y1 + extent.y2) / 2,
        width: extent.x2 - extent.x1, height: extent.y2 - extent.y1,
      };
      const left = Math.min(WIDTH - 4, Math.max(0, (extent.x1 - x) * scaleX));
      const top = Math.min(HEIGHT - 4, Math.max(0, (extent.y1 - y) * scaleY));
      viewport.style.transform = `translate(${left}px,${top}px)`;
      viewport.style.width = Math.max(4, Math.min(WIDTH, (extent.x2 - x) * scaleX) - left) + "px";
      viewport.style.height = Math.max(4, Math.min(HEIGHT, (extent.y2 - y) * scaleY) - top) + "px";
    },
  }), []);

  function moveTo(point: Placement) {
    const { x, y, scaleX, scaleY } = origin.current;
    // Keep short axes centred when one subscription spans hundreds of rows.
    function clamp(value: number, start: number, size: number, visible: number) {
      const inset = Math.min(size, visible) / 2;
      return Math.min(start + size - inset, Math.max(start + inset, value));
    }
    onPan({
      x: clamp(point.x, x, WIDTH / scaleX, camera.current.width),
      y: clamp(point.y, y, HEIGHT / scaleY, camera.current.height),
    });
  }

  function pan(event: PointerEvent<HTMLCanvasElement>) {
    const bounds = event.currentTarget.getBoundingClientRect();
    const { x, y, scaleX, scaleY } = origin.current;
    moveTo({
      x: x + (event.clientX - bounds.left) / scaleX,
      y: y + (event.clientY - bounds.top) / scaleY,
    });
  }

  return (
    <div className="diagram-minimap">
      <button
        aria-expanded={open}
        aria-label={open ? tools.hide_map : tools.show_map}
        title={open ? tools.hide_map : tools.show_map}
        onClick={() => setOpen(!open)}
      >
        {open ? <Minus size={14} /> : <MapIcon size={16} />}
      </button>
      <div hidden={!open}>
        <canvas
          ref={canvas}
          width={WIDTH * 2}
          height={HEIGHT * 2}
          style={{ width: WIDTH, height: HEIGHT }}
          tabIndex={0}
          aria-label={tools.minimap}
          title={tools.minimap}
          onPointerDown={(event) => {
            event.currentTarget.setPointerCapture(event.pointerId);
            pan(event);
          }}
          onPointerMove={(event) => {
            if (event.currentTarget.hasPointerCapture(event.pointerId)) pan(event);
          }}
          onKeyDown={(event) => {
            const dx = Number(event.key === "ArrowRight") - Number(event.key === "ArrowLeft");
            const dy = Number(event.key === "ArrowDown") - Number(event.key === "ArrowUp");
            if (!dx && !dy) return;
            event.preventDefault();
            const { scaleX, scaleY } = origin.current;
            moveTo({
              x: camera.current.x + dx * 8 / scaleX,
              y: camera.current.y + dy * 8 / scaleY,
            });
          }}
        />
        <div ref={windowRef} className="diagram-viewport" />
      </div>
    </div>
  );
}
