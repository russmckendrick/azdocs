import { SearchField } from "./workspace-controls";
import { DetailDialog } from "./DetailDialog";
import { useMemo, useState } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import type { ResourceGroupSummary } from "../types";
import { fill, plural } from "../format";
import { useLabels } from "../labels";

export type Directory<T> = { groups: T[]; title: string };
const pageSize = 40;

export function GroupDirectory<
  T extends {
    summary: Pick<
      ResourceGroupSummary,
      "id" | "name" | "subscriptionName" | "subscriptionId"
    > &
      Partial<Pick<ResourceGroupSummary, "resourceCount" | "findingCount">>;
    tagged?: number;
  },
>({
  directory,
  onClose,
  onSelect,
}: {
  directory: Directory<T>;
  onClose: () => void;
  onSelect: (group: T) => void;
}) {
  const { atlas: a, dashboard: d } = useLabels().desktop.overview;
  const [query, setQuery] = useState("");
  const [offset, setOffset] = useState(0);
  const matches = useMemo(() => {
    const q = query.trim().toLowerCase();
    return q
      ? directory.groups.filter(
          ({ summary: s }) =>
            s.name.toLowerCase().includes(q) ||
            s.subscriptionName.toLowerCase().includes(q) ||
            s.subscriptionId.toLowerCase().includes(q),
        )
      : directory.groups;
  }, [directory, query]);
  return (
    <DetailDialog
      className="atlas-directory"
      title={directory.title}
      onClose={onClose}
    >
      <SearchField
        placeholder={a.group_search}
        value={query}
        onChange={(value) => {
          setQuery(value);
          setOffset(0);
        }}
      />
      <div key={offset + ":" + query} className="atlas-rows">
        {matches.slice(offset, offset + pageSize).map((group) => {
          const s = group.summary;
          return (
            <button type="button" key={s.id} onClick={() => onSelect(group)}>
              <span>
                <strong>{s.name}</strong>
                <small title={s.subscriptionId}>{s.subscriptionName}</small>
              </span>
              {s.resourceCount !== undefined && (
                <span>
                  {plural(a.resources, s.resourceCount)}
                  <small>
                    {s.findingCount !== undefined &&
                      plural(a.findings, s.findingCount)}
                    {group.tagged !== undefined &&
                      " · " +
                        fill(a.tagged, {
                          tagged: group.tagged,
                          total: s.resourceCount,
                        })}
                  </small>
                </span>
              )}
              <ChevronRight size={15} />
            </button>
          );
        })}
        {!matches.length && <p>{d.empty}</p>}
      </div>
      <footer>
        <span role="status">
          {fill(a.page, {
            start: (matches.length ? offset + 1 : 0).toLocaleString(),
            end: Math.min(matches.length, offset + pageSize).toLocaleString(),
            total: matches.length.toLocaleString(),
          })}
        </span>
        <button
          type="button"
          aria-label={a.previous}
          disabled={!offset}
          onClick={() => setOffset(offset - pageSize)}
        >
          <ChevronLeft size={18} />
        </button>
        <button
          type="button"
          aria-label={a.next}
          disabled={offset + pageSize >= matches.length}
          onClick={() => setOffset(offset + pageSize)}
        >
          <ChevronRight size={18} />
        </button>
      </footer>
    </DetailDialog>
  );
}
