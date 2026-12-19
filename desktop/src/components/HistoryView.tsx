import { resourceIcon } from "../azure-icons";
import { useResourceTypeMap } from "../estate-lookups";
import { SearchField } from "./workspace-controls";
import { HistoryChart } from "./HistoryChart";
import { dashboardHistory, hasCompleteInventory } from "./dashboard-model";
import { MetricStrip } from "./MetricStrip";
import { useEffect, useMemo, useState } from "react";
import {
  CheckCircle2,
  ChevronRight,
  CircleDashed,
  CircleMinus,
  CirclePlus,
  GitCompareArrows,
} from "lucide-react";
import { compareSnapshots } from "../api";
import type {
  AppBootstrap,
  DashboardFilter,
  EstateSnapshot,
  FieldChange,
  SnapshotComparison,
} from "../types";
import {
  snapshotStatusLabel,
  dateTime,
  dayMonth,
  errorMessage,
  fill,
  plural,
  resourceName,
} from "../format";
import { useLabels } from "../labels";
import { PagedItems, ShowMore } from "./progressive-list";
import { useProgressiveList } from "./use-progressive-list";
import { ErrorStrip } from "./view-chrome";

const changeKinds = ["added", "changed", "removed"] as const;
type ChangeKind = (typeof changeKinds)[number];
const changeIcons = {
  added: CirclePlus,
  changed: GitCompareArrows,
  removed: CircleMinus,
};

function ChangeIcon({ kind }: { kind: ChangeKind }) {
  const Icon = changeIcons[kind];
  return <Icon size={17} className={kind} aria-hidden="true" />;
}

function cell(value: unknown): string {
  if (value === null || value === undefined) return "—";
  return typeof value === "string" ? value : JSON.stringify(value);
}

function fieldPath(change: FieldChange) {
  return change.path ? `${change.field}.${change.path}` : change.field;
}

export function HistoryView({
  bootstrap,
  estate,
  previousComparison,
  onLoadSnapshot,
  dashboardFilter,
  onClearResults,
  onOpenResource,
}: {
  bootstrap: AppBootstrap;
  estate: EstateSnapshot;
  previousComparison?: SnapshotComparison;
  onLoadSnapshot: (id: string) => void;
  dashboardFilter?: DashboardFilter;
  onClearResults: () => void;
  onOpenResource: (id: string) => void;
}) {
  const older = useMemo(
    () => bootstrap.snapshots.filter((snapshot) => snapshot.id !== estate.id),
    [bootstrap.snapshots, estate.id],
  );
  const types = useResourceTypeMap(estate);
  const [query, setQuery] = useState("");
  const [kindFilter, setKindFilter] = useState<ChangeKind>();
  const [baseId, setBaseId] = useState<string>();
  // The last good comparison stays on screen when a later one fails.
  const [comparison, setComparison] = useState<SnapshotComparison | undefined>(
    previousComparison,
  );
  const [comparing, setComparing] = useState(false);
  const [compareError, setCompareError] = useState<string>();
  const resourceById = useMemo(
    () => new Map(estate.resources.map((resource) => [resource.id, resource])),
    [estate.resources],
  );
  const {
    common,
    desktop: {
      history: words,
      overview: {
        dashboard: { history: historyLabel },
      },
    },
  } = useLabels();

  const activeBase = baseId ?? comparison?.baseSnapshotId;

  useEffect(() => {
    setBaseId(undefined);
    setKindFilter(undefined);
    setQuery("");
    setCompareError(undefined);
    setComparison(previousComparison);
  }, [estate.id, previousComparison]);

  useEffect(() => {
    if (!baseId) {
      setComparing(false);
      return;
    }
    let active = true;
    setComparing(true);
    setCompareError(undefined);
    compareSnapshots(baseId, estate.id)
      .then((next) => {
        if (active) setComparison(next);
      })
      .catch((caught) => {
        if (active) {
          setCompareError(
            fill(words.compare_failed, { error: errorMessage(caught) }),
          );
          setBaseId(undefined);
        }
      })
      .finally(() => {
        if (active) setComparing(false);
      });
    return () => {
      active = false;
    };
  }, [baseId, estate.id, words.compare_failed]);

  const changes = useMemo(() => {
    if (!comparison) return [];
    const describe = (id: string, kind: ChangeKind) => {
      const resource = resourceById.get(id);
      return {
        id,
        kind,
        type: resource && types.get(resource.azureType),
        name: resource?.name ?? resourceName(id),
        detail: resource
          ? `${types.get(resource.azureType)?.displayName ?? resource.azureType} · ${resource.resourceGroup ?? common.verdict.none}`
          : (id.split("/providers/").at(-1) ?? id),
        fields: kind === "changed" ? (comparison.fields[id] ?? []) : [],
      };
    };
    return [
      ...comparison.added.map((id) => describe(id, "added")),
      ...comparison.changed.map((id) => describe(id, "changed")),
      ...comparison.removed.map((id) => describe(id, "removed")),
    ];
  }, [comparison, resourceById, common.verdict.none, types]);
  const failedQueries = estate.queryRuns.filter((run) => run.error).length;
  const activeKind = dashboardFilter?.changeKind ?? kindFilter;
  const needle = query.trim().toLowerCase();
  const matching = useMemo(
    () =>
      changes.filter((change) => {
        if (activeKind && change.kind !== activeKind) return false;
        return (
          !needle ||
          [change.id, change.name, change.detail].some((value) =>
            value.toLowerCase().includes(needle),
          ) ||
          change.fields.some((field) =>
            [fieldPath(field), cell(field.before), cell(field.after)].some(
              (value) => value.toLowerCase().includes(needle),
            ),
          )
        );
      }),
    [activeKind, changes, needle],
  );
  const list = useProgressiveList(matching, [matching], 250);
  const visibleChanges = list.visible;
  // The trend never includes running or failed snapshots; the Rust side
  // already filtered, so nothing here decides eligibility.
  const trend = estate.trend;
  const inventory = useMemo(
    () =>
      dashboardHistory(bootstrap, estate, 0).filter((snapshot) =>
        hasCompleteInventory(snapshot.status),
      ),
    [bootstrap, estate],
  );

  return (
    <div className="history-workspace">
      <h1 className="sr-only">{words.title}</h1>
      {compareError ? (
        <ErrorStrip
          message={compareError}
          onDismiss={() => setCompareError(undefined)}
        />
      ) : null}
      <div className="history-columns">
        <section className="snapshot-ledger">
          <h2 className="snapshot-head">
            {words.snapshots}
            <span>{bootstrap.snapshots.length.toLocaleString()}</span>
          </h2>
          {bootstrap.snapshots.map((snapshot) => (
            <button
              key={snapshot.id}
              className={
                snapshot.id === estate.id
                  ? "snapshot-row active"
                  : "snapshot-row"
              }
              aria-current={snapshot.id === estate.id ? "true" : undefined}
              onClick={() => onLoadSnapshot(snapshot.id)}
            >
              <span className="snapshot-time">
                <span>
                  <strong>{dateTime(snapshot.createdAt)}</strong>
                  <small>{snapshot.notes ?? snapshot.id.slice(0, 8)}</small>
                </span>
              </span>
              <span>
                {fill(words.resources, { count: snapshot.resources })}
                <small>
                  {fill(words.subscriptions, { count: snapshot.subscriptions })}
                </small>
              </span>
              <span>
                {snapshot.findings} {words.findings.toLowerCase()}
              </span>
              <span className={`snapshot-status ${snapshot.status}`}>
                {snapshot.status === "complete" ? (
                  <CheckCircle2 size={14} />
                ) : (
                  <CircleDashed size={14} />
                )}
                {snapshotStatusLabel(snapshot.status)}
              </span>
            </button>
          ))}
          {inventory.length > 1 && (
            <section className="ledger-chart">
              <h3>{historyLabel}</h3>
              <HistoryChart
                mode="ledger"
                series={inventory}
                onSelect={(snapshot) => onLoadSnapshot(snapshot.id)}
              />
            </section>
          )}
        </section>
        <section className="change-plate" aria-label={words.what_changed}>
          {older.length > 0 ? (
            <div className="compare-controls">
              <label htmlFor="base-snapshot">{words.base}</label>
              <select
                id="base-snapshot"
                value={activeBase ?? ""}
                onChange={(event) => setBaseId(event.target.value)}
                aria-label={words.base_aria}
              >
                {!activeBase && (
                  <option value="" disabled>
                    {words.base_aria}
                  </option>
                )}
                {older.map((snapshot) => (
                  <option key={snapshot.id} value={snapshot.id}>
                    {fill(words.base_option, {
                      date: dateTime(snapshot.createdAt),
                      count: snapshot.resources,
                    })}
                  </option>
                ))}
              </select>
              <span>
                {fill(words.target, { date: dayMonth(estate.createdAt) })}
              </span>
              {comparing ? (
                <span>{words.comparing}</span>
              ) : (
                comparison && (
                  <code>
                    {comparison.baseSnapshotId.slice(0, 8)} →{" "}
                    {comparison.targetSnapshotId.slice(0, 8)}
                  </code>
                )
              )}
            </div>
          ) : null}
          {comparison ? (
            <>
              <MetricStrip
                label={words.what_changed}
                items={changeKinds.map((kind) => ({
                  label: words[kind],
                  value: comparison[kind].length,
                  icon: changeIcons[kind],
                  tone:
                    kind === "added"
                      ? "positive"
                      : kind === "removed"
                        ? "high"
                        : "low",
                  pressed: activeKind === kind,
                  onClick: () => {
                    if (dashboardFilter?.changeKind) onClearResults();
                    setKindFilter(activeKind === kind ? undefined : kind);
                  },
                }))}
              />
              <SearchField
                placeholder={words.search}
                value={query}
                onChange={setQuery}
              />
              <div className="change-list" key={comparison.baseSnapshotId}>
                {!list.total && (
                  <p className="muted-copy">{words.no_changes}</p>
                )}
                {visibleChanges.map((item) => (
                  <div
                    key={`${item.kind}-${item.id}`}
                    className={item.fields.length ? "with-fields" : undefined}
                  >
                    {item.type ? (
                      <img src={resourceIcon(item.type)} alt="" />
                    ) : (
                      <ChangeIcon kind={item.kind} />
                    )}
                    {item.kind === "changed" ? (
                      <details className="change-fields">
                        <summary>
                          <span>
                            <strong>
                              {resourceById.has(item.id) ? (
                                <button
                                  className="text-link"
                                  onClick={(event) => {
                                    event.preventDefault();
                                    onOpenResource(item.id);
                                  }}
                                >
                                  {item.name}
                                </button>
                              ) : (
                                item.name
                              )}
                            </strong>
                            <small>{item.detail}</small>
                          </span>
                          <em>
                            {item.fields.length
                              ? plural(words.field_count, item.fields.length)
                              : words.kinds[item.kind]}
                          </em>
                          <ChevronRight size={15} aria-hidden="true" />
                        </summary>
                        {item.fields.length ? (
                          <table className="data-grid">
                            <thead>
                              <tr>
                                <th>{common.columns.field}</th>
                                <th>{common.columns.before}</th>
                                <th>{common.columns.after}</th>
                              </tr>
                            </thead>
                            <tbody>
                              {item.fields.map((change) => (
                                <tr key={fieldPath(change)}>
                                  <td className="mono-cell">
                                    {fieldPath(change)}
                                  </td>
                                  <td>{cell(change.before)}</td>
                                  <td>{cell(change.after)}</td>
                                </tr>
                              ))}
                            </tbody>
                          </table>
                        ) : (
                          <p className="muted-copy">{words.no_field_changes}</p>
                        )}
                      </details>
                    ) : (
                      <>
                        <span>
                          <strong>
                            {resourceById.has(item.id) ? (
                              <button
                                className="text-link"
                                onClick={() => onOpenResource(item.id)}
                              >
                                {item.name}
                              </button>
                            ) : (
                              item.name
                            )}
                          </strong>
                          <small>{item.detail}</small>
                        </span>
                        <em className={item.kind}>{words.kinds[item.kind]}</em>
                      </>
                    )}
                  </div>
                ))}
                <ShowMore list={list} />
              </div>
            </>
          ) : (
            <p className="muted-copy">{words.no_older}</p>
          )}
          {trend.length > 1 ? (
            <div className="history-trend">
              <h3>{words.trend}</h3>
              <p className="muted-copy">{words.trend_note}</p>
              <div className="data-grid-wrap">
                <table className="data-grid">
                  <thead>
                    <tr>
                      <th>{common.cover.collected}</th>
                      <th>{common.columns.status}</th>
                      <th className="numeric">{common.columns.resources}</th>
                      <th className="numeric">{common.columns.tagged}</th>
                      <th className="numeric">{common.columns.findings}</th>
                      <th className="numeric">{common.severity.high.label}</th>
                      <th className="numeric">
                        {common.severity.medium.label}
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {trend.map((point) => (
                      <tr
                        key={point.snapshotId}
                        className={
                          point.snapshotId === estate.id ? "current" : undefined
                        }
                      >
                        <td>{dateTime(point.createdAt)}</td>
                        <td>{snapshotStatusLabel(point.status)}</td>
                        <td className="numeric mono-cell">{point.resources}</td>
                        <td className="numeric mono-cell">{point.tagged}</td>
                        <td className="numeric mono-cell">{point.findings}</td>
                        <td className="numeric mono-cell">{point.high}</td>
                        <td className="numeric mono-cell">{point.medium}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          ) : null}
          <details
            className="query-health"
            data-priority={dashboardFilter?.healthOnly}
            open={dashboardFilter?.healthOnly || undefined}
          >
            <summary>
              {words.health}
              <span>
                {fill(words.health_summary, {
                  succeeded: estate.queryRuns.length - failedQueries,
                  total: estate.queryRuns.length,
                })}
              </span>
            </summary>
            <div className="query-health-list">
              {estate.queryRuns
                .filter(
                  (run) =>
                    (!dashboardFilter?.category ||
                      run.category === dashboardFilter.category) &&
                    (!dashboardFilter?.queryName ||
                      run.queryName === dashboardFilter.queryName),
                )
                .map((run) => (
                  <div key={run.queryName}>
                    <span>
                      <i className={run.error ? "failed" : "complete"} />
                      {run.queryName}
                    </span>
                    <small>
                      {run.error ??
                        fill(words.run_detail, {
                          rows: run.rowCount ?? 0,
                          ms: run.durationMs ?? 0,
                        })}
                    </small>
                  </div>
                ))}
            </div>
          </details>
        </section>
        {comparison && (
          <aside className="review-inspector comparison-evidence">
            {(["findingsAdded", "findingsResolved"] as const).map((key) => (
              <section key={key} className="change-findings">
                <h3>
                  {key === "findingsAdded"
                    ? words.new_findings
                    : words.resolved_findings}
                  <b>{comparison[key].length.toLocaleString()}</b>
                </h3>
                <PagedItems
                  items={comparison[key]}
                  key={comparison.baseSnapshotId}
                >
                  {(finding, index) => (
                    <div
                      key={`${finding.queryName}-${finding.resourceId}-${index}`}
                    >
                      <span className={`severity-marker ${finding.severity}`}>
                        {common.severity[finding.severity].name}
                      </span>
                      <span>
                        {finding.resourceId &&
                        resourceById.has(finding.resourceId) ? (
                          <button
                            className="text-link"
                            onClick={() => onOpenResource(finding.resourceId!)}
                          >
                            {finding.title}
                          </button>
                        ) : (
                          <strong>{finding.title}</strong>
                        )}
                        <small>
                          {finding.category} ·{" "}
                          {finding.resourceId
                            ? resourceName(finding.resourceId)
                            : common.verdict.none}
                        </small>
                      </span>
                    </div>
                  )}
                </PagedItems>
              </section>
            ))}
            {comparison.edgesAdded.length || comparison.edgesRemoved.length ? (
              <section className="change-findings">
                {comparison.edgesAdded.length ? (
                  <h3>{words.relationships_added}</h3>
                ) : null}
                <PagedItems
                  items={comparison.edgesAdded}
                  key={comparison.baseSnapshotId + "added"}
                >
                  {(edge) => (
                    <div
                      key={`a-${edge.sourceId}-${edge.kind}-${edge.targetId}`}
                    >
                      <span>
                        <strong>{resourceName(edge.sourceId)}</strong>
                        <small>
                          {common.columns.kind}: {edge.kind} →{" "}
                          {resourceName(edge.targetId)}
                        </small>
                      </span>
                    </div>
                  )}
                </PagedItems>
                {comparison.edgesRemoved.length ? (
                  <h3>{words.relationships_removed}</h3>
                ) : null}
                <PagedItems
                  items={comparison.edgesRemoved}
                  key={comparison.baseSnapshotId + "removed"}
                >
                  {(edge) => (
                    <div
                      key={`r-${edge.sourceId}-${edge.kind}-${edge.targetId}`}
                    >
                      <span>
                        <strong>{resourceName(edge.sourceId)}</strong>
                        <small>
                          {common.columns.kind}: {edge.kind} →{" "}
                          {resourceName(edge.targetId)}
                        </small>
                      </span>
                    </div>
                  )}
                </PagedItems>
              </section>
            ) : null}
          </aside>
        )}
      </div>
    </div>
  );
}
