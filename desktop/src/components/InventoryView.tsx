import { SearchField } from "./workspace-controls";
import { useEffect, useMemo, useState } from "react";
import { Table2 } from "lucide-react";
import { getQueryPackMetadata, getQueryRows } from "../api";
import type {
  DashboardFilter,
  EstateSnapshot,
  QueryDefMeta,
  QueryRows,
} from "../types";

/** What the browser needs of a definition; recorded provenance supplies no more. */
type ListedQuery = Pick<QueryDefMeta, "name" | "category" | "description">;
import { ShowMore } from "./progressive-list";
import { useProgressiveList } from "./use-progressive-list";
import { useEstatePage } from "./use-estate-page";
import { EstateSidebar, type EstateView } from "./EstateControls";
import { EmptyState, ErrorStrip } from "./view-chrome";
import { capitalise, errorMessage, fill, plural, spaced } from "../format";
import { QueryRecord } from "./query-record";
import { cellText, isMachineShaped } from "./resource-queries";
import { useLabels } from "../labels";

/// Category dot colours follow the design language: chart slots for the big
/// categories, the wider category_color() family for the rest, neutral
/// otherwise.
const CATEGORY_VARS: Record<string, string> = {
  compute: "--cat-compute",
  networking: "--cat-networking",
  storage: "--cat-storage",
  databases: "--cat-databases",
  "app services": "--cat-appservices",
  integration: "--cat-appservices",
  security: "--az-danger",
  identity: "--kind-identity",
  monitoring: "--kind-monitoring",
};

function categoryVar(category: string) {
  return CATEGORY_VARS[category] ?? "--cat-other";
}

function EvidenceSummary({
  evidence,
}: {
  evidence: EstateSnapshot["evidenceSummaries"][number];
}) {
  // Large assignment registers reveal more rows explicitly, matching inventory behaviour.
  const list = useProgressiveList(evidence.rows, [evidence.key], 100);
  return (
    <section>
      <h3>{evidence.title}</h3>
      <p>{evidence.status}</p>
      <p className="muted-copy">{evidence.note}</p>
      {!!evidence.rows.length && (
        <>
          <div className="data-grid-wrap">
            <table className="data-grid">
              <thead>
                <tr>
                  {evidence.columns.map((column) => (
                    <th key={column}>{column}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {list.visible.map((row, index) => (
                  <tr key={index}>
                    {row.map((cell, column) => (
                      <td key={column}>{cell}</td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <ShowMore list={list} inline />
        </>
      )}
    </section>
  );
}

export function InventoryView({
  estate,
  search,
  dashboardFilter,
  onChangeView,
}: {
  onChangeView?: (view: EstateView) => void;
  estate: EstateSnapshot;
  search: string;
  dashboardFilter?: DashboardFilter;
}) {
  const [localSearch, setLocalSearch] = useState("");
  const [pack, setPack] = useState<QueryDefMeta[]>();
  const [packError, setPackError] = useState<string>();
  const [category, setCategory] = useState<string | undefined>(
    dashboardFilter?.category,
  );
  const [queryName, setQueryName] = useState<string | undefined>(
    dashboardFilter?.queryName,
  );
  const [result, setResult] = useState<QueryRows>();
  const [rowsLoading, setRowsLoading] = useState(false);
  const [rowsError, setRowsError] = useState<string>();
  const {
    common,
    desktop: { inventory: words, estate: estateWords },
  } = useLabels();
  const none = common.verdict.none;

  const runByName = useMemo(
    () => new Map(estate.queryRuns.map((run) => [run.queryName, run])),
    [estate.queryRuns],
  );

  useEffect(() => {
    let active = true;
    getQueryPackMetadata()
      .then((defs) => {
        if (active) setPack(defs);
      })
      .catch((error) => {
        if (active) setPackError(errorMessage(error, words.pack_unreadable));
      });
    return () => {
      active = false;
    };
  }, [words.pack_unreadable]);

  // Only inventory queries that actually ran for this snapshot are listed —
  // recorded definitions survive changes to the current pack.
  const inventory = useMemo(
    () =>
      estate.queryRuns.flatMap((run) => {
        // Prefer the snapshot's definition: an override may have changed or vanished.
        const recorded = run.provenance;
        const def = recorded
          ? {
              name: run.queryName,
              category: run.category,
              kind: recorded.kind,
              description: recorded.description,
            }
          : pack?.find((entry) => entry.name === run.queryName);
        return def?.kind === "inventory" && def.name !== "all_resources"
          ? [
              {
                name: def.name,
                category: def.category,
                description: def.description,
              },
            ]
          : [];
      }),
    [pack, estate.queryRuns],
  );
  const categories = useMemo(() => {
    const byCategory = new Map<string, ListedQuery[]>();
    for (const def of inventory) {
      byCategory.set(def.category, [
        ...(byCategory.get(def.category) ?? []),
        def,
      ]);
    }
    return [...byCategory.entries()].sort(([a], [b]) => a.localeCompare(b));
  }, [inventory]);

  const activeCategory =
    category && categories.some(([name]) => name === category)
      ? category
      : categories[0]?.[0];
  const queries =
    categories.find(([name]) => name === activeCategory)?.[1] ?? [];
  const activeQuery =
    queryName && queries.some((def) => def.name === queryName)
      ? queryName
      : queries[0]?.name;
  const activeDef = queries.find((def) => def.name === activeQuery);

  useEffect(() => {
    if (!activeQuery) return;
    let active = true;
    setRowsLoading(true);
    setRowsError(undefined);
    getQueryRows(activeQuery, estate.id)
      .then((rows) => {
        if (!active) return;
        setResult(rows);
      })
      .catch((caught) => {
        // The previous table stays up; a failed read is said, not blanked.
        if (active)
          setRowsError(
            fill(words.rows_failed, { error: errorMessage(caught) }),
          );
      })
      .finally(() => {
        if (active) setRowsLoading(false);
      });
    return () => {
      active = false;
    };
  }, [activeQuery, estate.id, words.rows_failed]);

  const columns = (result?.columns ?? []).filter((column) => column !== "id");
  const filteredRows = useMemo(() => {
    const rows = result?.rows ?? [];
    const needles = [search, localSearch]
      .map((text) => text.trim().toLowerCase())
      .filter(Boolean);
    if (!needles.length) return rows;
    return rows.filter((row) => {
      const values = Object.values(row).map((value) =>
        cellText(value, none).toLowerCase(),
      );
      return needles.every((needle) =>
        values.some((value) => value.includes(needle)),
      );
    });
  }, [result, search, localSearch, none]);
  const run = activeQuery ? runByName.get(activeQuery) : undefined;
  const list = useEstatePage(filteredRows, 250);
  const visibleRows = list.visible;

  return (
    <div className="inventory-workspace">
      <EstateSidebar active="inventory" onChangeView={onChangeView}>
        <h3 className="estate-subscriptions">
          {estateWords.query_categories}
          <small>{categories.length}</small>
        </h3>
        <nav className="inv-cats" aria-label={words.categories_aria}>
          {categories.map(([name, defs]) => (
            <button
              key={name}
              className={name === activeCategory ? "cat-row active" : "cat-row"}
              onClick={() => {
                setCategory(name);
                setQueryName(undefined);
              }}
            >
              <span
                className="cat-dot"
                style={{ background: `var(${categoryVar(name)})` }}
              />
              {capitalise(name)}
              <b>{defs.length}</b>
            </button>
          ))}
        </nav>
        <p className="region-caption" title={words.collected_stamp}>
          {fill(words.collected_value, {inventory: inventory.length, total: estate.queryRuns.length})}
        </p>
      </EstateSidebar>
      <div className="inventory-body">
        <h2 className="sr-only">{words.title}</h2>
        {packError && inventory.length === 0 && (
          <p role="alert">{fill(words.pack_failed, { error: packError })}</p>
        )}
        {rowsError ? (
          <ErrorStrip
            message={rowsError}
            onDismiss={() => setRowsError(undefined)}
          />
        ) : null}

        {!!estate.evidenceSummaries?.length && (
          <details className="inventory-evidence">
            <summary>{words.summaries}</summary>
            <div className="inventory-evidence-body">
              {/* Rust owns coverage and age decisions; these are the report's labelled cells. */}
              {estate.evidenceSummaries.map((evidence) => (
                <EvidenceSummary key={evidence.key} evidence={evidence} />
              ))}
            </div>
          </details>
        )}

        {categories.length === 0 ? (
          <EmptyState
            className="inventory-empty"
            icon={<Table2 size={30} strokeWidth={1.4} />}
            title={words.empty_title}
            detail={words.empty_detail}
            detailClassName="muted-copy"
          />
        ) : (
          <section className="inv-main" tabIndex={0} aria-label={words.title}>
            <div className="query-picker">
              <label>
                <span>{words.table}</span>
                <select
                  value={activeQuery ?? ""}
                  onChange={(event) => setQueryName(event.target.value)}
                >
                  {queries.map((def) => (
                    <option key={def.name} value={def.name}>
                      {fill(words.query_option, {
                        name: spaced(def.name),
                        rows: plural(
                          words.row_count,
                          runByName.get(def.name)?.rowCount ?? 0,
                        ),
                      })}
                    </option>
                  ))}
                </select>
              </label>
              <SearchField
                value={localSearch}
                onChange={setLocalSearch}
                placeholder={estateWords.query_search}
              />
              <span className="query-position">
                {fill(words.position, {
                  index:
                    queries.findIndex((def) => def.name === activeQuery) + 1,
                  total: queries.length,
                  category: activeCategory ?? "",
                })}
              </span>
            </div>
            <div className="query-description">
              {activeDef?.description}
              {run?.error ? (
                <span style={{ color: "var(--az-danger)" }}>
                  {fill(words.failed, { error: run.error })}
                </span>
              ) : null}
            </div>

            <QueryRecord key={activeQuery} run={run} />

            <div
              key={JSON.stringify([
                activeQuery,
                search,
                localSearch,
                list.start,
              ])}
              className="data-grid-wrap"
            >
              {rowsLoading ? (
                <p className="muted-copy">{words.reading}</p>
              ) : filteredRows.length === 0 ? (
                <p className="muted-copy">
                  {search.trim() ? words.no_search_rows : words.no_rows}
                </p>
              ) : (
                <table className="data-grid">
                  <thead>
                    <tr>
                      {columns.map((column) => (
                        <th key={column}>{column}</th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {visibleRows.map((row, index) => (
                      <tr key={index}>
                        {columns.map((column) => (
                          <td
                            key={column}
                            className={
                              isMachineShaped(column) ? "mono-cell" : undefined
                            }
                            title={cellText(row[column], none)}
                          >
                            {cellText(row[column], none)}
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
            </div>

            <div className="grid-footer">
              <span>
                {plural(words.row_count, filteredRows.length, {
                  count: filteredRows.length.toLocaleString(),
                })}
                {search.trim()
                  ? fill(words.matching, { search: search.trim() })
                  : ""}
                {run?.durationMs != null
                  ? fill(words.collected_in, { ms: run.durationMs })
                  : ""}
              </span>
              {list.controls}
              <span
                className="mono"
                style={{ marginLeft: "auto", color: "var(--az-text-muted)" }}
              >
                queries/{activeCategory}/{activeQuery}.toml
              </span>
            </div>
          </section>
        )}
      </div>
    </div>
  );
}
