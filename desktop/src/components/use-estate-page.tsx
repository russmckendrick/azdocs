import { useState } from "react";
import {
  ChevronFirst,
  ChevronLast,
  ChevronLeft,
  ChevronRight,
} from "lucide-react";
import { fill } from "../format";
import { useLabels } from "../labels";

// Keep the mounted window bounded even after jumping to the final record.
// Derive the reset synchronously so a new filter never flashes an empty page.
export function useEstatePage<T>(items: T[], size = 200) {
  const [cursor, setCursor] = useState({ items, page: 0 });
  if (cursor.items !== items) setCursor({ items, page: 0 });
  const page = cursor.items === items ? cursor.page : 0;
  const last = Math.max(0, Math.ceil(items.length / size) - 1);
  const start = page * size;
  const end = Math.min(start + size, items.length);
  const {
    overview: { atlas },
    estate,
  } = useLabels().desktop;
  const go = (page: number) => setCursor({ items, page });
  const controls = last > 0 && (
    <nav className="estate-pages">
      <button
        disabled={!page}
        aria-label={estate.first_page}
        onClick={() => go(0)}
      >
        <ChevronFirst size={16} />
      </button>
      <button
        disabled={!page}
        aria-label={atlas.previous}
        onClick={() => go(page - 1)}
      >
        <ChevronLeft size={16} />
      </button>
      <span role="status">
        {fill(atlas.page, {
          start: (start + 1).toLocaleString(),
          end: end.toLocaleString(),
          total: items.length.toLocaleString(),
        })}
      </span>
      <button
        disabled={page === last}
        aria-label={atlas.next}
        onClick={() => go(page + 1)}
      >
        <ChevronRight size={16} />
      </button>
      <button
        disabled={page === last}
        aria-label={estate.last_page}
        onClick={() => go(last)}
      >
        <ChevronLast size={16} />
      </button>
    </nav>
  );
  return { visible: items.slice(start, end), controls, start };
}
