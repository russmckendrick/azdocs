import { useState, type ReactNode } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { fill } from "../format";
import { useLabels } from "../labels";
import type { ProgressiveList } from "./use-progressive-list";

/**
 * The "Show N more" control.
 *
 * `inline` is the compact variant the inventory grid uses inside its status
 * strip, which omits the loaded-count line.
 */
export function ShowMore<T>({
  list,
  inline = false,
}: {
  list: ProgressiveList<T>;
  inline?: boolean;
}) {
  const words = useLabels().desktop.progressive;
  if (!list.hasMore) return null;
  return (
    <button
      className={inline ? "load-more inline" : "load-more"}
      onClick={list.showMore}
    >
      {fill(words.show_more, { count: list.remaining })}
      {inline ? null : (
        <span>
          {fill(words.loaded, {
            visible: list.visible.length.toLocaleString(),
            total: list.total.toLocaleString(),
          })}
        </span>
      )}
    </button>
  );
}

/** Keep a fixed number of rows mounted even at the end of a long branch. */
export function PagedItems<T>({
  items,
  children,
  size = 60,
  initialIndex = 0,
}: {
  items: readonly T[];
  children: (item: T, index: number) => ReactNode;
  size?: number;
  initialIndex?: number;
}) {
  const words = useLabels().desktop.overview.atlas;
  const [current, setCurrent] = useState(() =>
    Math.max(0, Math.floor(initialIndex / size)),
  );
  const pages = Math.ceil(items.length / size);
  const page = Math.min(current, Math.max(0, pages - 1));
  const start = page * size;
  return (
    <>
      {pages > 1 && (
        <nav className="page-controls">
          <button
            type="button"
            disabled={!page}
            aria-label={words.previous}
            onClick={() => setCurrent(page - 1)}
          >
            <ChevronLeft size={15} />
          </button>
          <span role="status">
            {fill(words.page, {
              start: (start + 1).toLocaleString(),
              end: Math.min(items.length, start + size).toLocaleString(),
              total: items.length.toLocaleString(),
            })}
          </span>
          <button
            type="button"
            disabled={page === pages - 1}
            aria-label={words.next}
            onClick={() => setCurrent(page + 1)}
          >
            <ChevronRight size={15} />
          </button>
        </nav>
      )}
      {items
        .slice(start, start + size)
        .map((item, index) => children(item, start + index))}
    </>
  );
}
