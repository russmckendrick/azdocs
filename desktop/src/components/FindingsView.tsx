import { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowRight,
  ArrowUpRight,
  Check,
  ClipboardCopy,
  Download,
  SearchX,
  X,
} from "lucide-react";
import { AdaptiveDataView } from "./AdaptiveDataView";
import { ReviewRing } from "./ReviewRing";
import { SearchField, SegmentedControl } from "./workspace-controls";
import { copyText, saveTextFile } from "../api";
import type {
  DashboardFilter,
  EstateSnapshot,
  Finding,
  Resource,
  ResourceType,
  Severity,
} from "../types";
import {
  capitalise,
  errorMessage,
  fill,
  plural,
  resourceName,
} from "../format";
import { useLabels } from "../labels";
import { ShowMore } from "./progressive-list";
import { useProgressiveList } from "./use-progressive-list";
import { SEVERITIES, SEVERITY_TOKEN, stableCompare } from "../ordering";
import { EmptyState, ErrorStrip } from "./view-chrome";
import { AUDIT_ICON, resourceIcon } from "../azure-icons";
import { useEscapeKey, useResourceTypeMap } from "../estate-lookups";

import { dashboardFindingFilter } from "./dashboard-model";
import { findingsCsv } from "./findings-csv";

export function FindingsView({
  estate,
  search,
  onOpenResource,
  dashboardFilter,
}: {
  dashboardFilter?: DashboardFilter;
  estate: EstateSnapshot;
  search: string;
  onOpenResource: (id: string) => void;
}) {
  const [severity, setSeverity] = useState<Severity | "all">("all");
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState<string>();
  // Undefined previews the first result on wide screens. Null closes the inspector.
  const [selection, setSelection] = useState<Finding | null>();
  const evidence = useRef<HTMLElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const [checked, setChecked] = useState<Set<Finding>>(() => new Set());
  const [notice, setNotice] = useState<string>();
  const [actionError, setActionError] = useState<string>();
  const resources = useMemo(
    () => new Map(estate.resources.map((r) => [r.id, r])),
    [estate.resources],
  );
  const types = useResourceTypeMap(estate);
  const searched = useMemo(() => {
    const matches = dashboardFindingFilter(resources, dashboardFilter);
    const needles = [search, query]
      .map((value) => value.trim().toLowerCase())
      .filter(Boolean);
    return estate.findings.filter((finding) => {
      if (!matches(finding)) return false;
      if (!needles.length) return true;
      const resource = finding.resourceId
        ? resources.get(finding.resourceId)
        : undefined;
      const fields = [
        finding.title,
        finding.category,
        finding.queryName,
        resource?.name,
        resource?.resourceGroup,
      ];
      return needles.every(
        (needle) =>
          fields.some((value) => value?.toLowerCase().includes(needle)) ||
          JSON.stringify(finding.detail ?? {})
            .toLowerCase()
            .includes(needle),
      );
    });
  }, [dashboardFilter, estate.findings, resources, search, query]);
  const categories = useMemo(() => {
    const totals = new Map<string, number>();
    for (const item of searched)
      totals.set(item.category, (totals.get(item.category) ?? 0) + 1);
    if (category !== undefined && !totals.has(category))
      totals.set(category, 0);
    return [...totals].sort(([a], [b]) => stableCompare(a, b));
  }, [searched, category]);
  const scoped = useMemo(
    () =>
      category === undefined
        ? searched
        : searched.filter((item) => item.category === category),
    [category, searched],
  );
  const counts = useMemo(() => {
    const totals = { high: 0, medium: 0, low: 0, info: 0 };
    for (const finding of scoped) totals[finding.severity]++;
    return totals;
  }, [scoped]);
  const filtered = useMemo(
    () =>
      severity === "all"
        ? scoped
        : scoped.filter((finding) => finding.severity === severity),
    [scoped, severity],
  );
  const list = useProgressiveList(filtered, [filtered]);
  const visibleFindings = list.visible;
  const selected = selection === undefined ? visibleFindings[0] : selection;
  const selectedResource = selected?.resourceId
    ? resources.get(selected.resourceId)
    : undefined;
  const {
    common,
    desktop: { findings: words, estate: inventory },
  } = useLabels();
  const csvColumns = common.columns;

  useEffect(() => {
    setSelection(undefined);
    setChecked(new Set());
    setNotice(undefined);
    if (listRef.current) listRef.current.scrollTop = 0;
  }, [filtered]);

  function closeEvidence() {
    setSelection(null);
    listRef.current
      ?.querySelector<HTMLButtonElement>(
        ".finding-row[data-active=true] button",
      )
      ?.focus();
  }
  useEscapeKey(!!selection, closeEvidence);
  useEffect(() => {
    const pane = evidence.current;
    if (!pane) return;
    pane.scrollTop = 0;
    if (selection && getComputedStyle(pane).position === "absolute")
      pane.focus();
  }, [selected, selection]);
  const checkedFindings = checked.size
    ? filtered.filter((finding) => checked.has(finding))
    : [];
  const allVisibleChecked =
    visibleFindings.length > 0 &&
    visibleFindings.every((finding) => checked.has(finding));

  function toggle(items: Finding[], remove: boolean) {
    setNotice(undefined);
    setChecked((current) => {
      const next = new Set(current);
      for (const finding of items) {
        if (remove) next.delete(finding);
        else next.add(finding);
      }
      return next;
    });
  }
  async function copyIds() {
    const ids = [
      ...new Set(
        checkedFindings.flatMap((finding) =>
          finding.resourceId ? [finding.resourceId] : [],
        ),
      ),
    ];
    try {
      await copyText(ids.join("\n"));
      setNotice(fill(words.copied, { count: ids.length }));
    } catch (caught) {
      setActionError(errorMessage(caught));
    }
  }
  async function exportCsv() {
    const csv = findingsCsv(checkedFindings, [
      csvColumns.severity,
      csvColumns.category,
      csvColumns.check,
      csvColumns.title,
      csvColumns.resource,
    ]);
    try {
      if (await saveTextFile(words.csv_name, csv))
        setNotice(fill(words.csv_saved, { count: checkedFindings.length }));
    } catch (caught) {
      setActionError(errorMessage(caught));
    }
  }

  return (
    <div
      className="findings-workspace review-workspace"
      data-preview={selection === undefined}
    >
      <h1 className="sr-only">{words.title}</h1>
      <aside className="review-rail">
        <ReviewRing
          value={scoped.length.toLocaleString()}
          label={common.columns.findings}
          slices={SEVERITIES.map((level) => ({
            count: counts[level],
            colour: SEVERITY_TOKEN[level],
          }))}
        />
        <section role="group" aria-label={words.severity_counts_aria}>
          <h2>{common.columns.severity}</h2>
          {SEVERITIES.map((level) => (
            <button
              key={level}
              className={`review-option ${level}`}
              aria-pressed={severity === level}
              onClick={() => setSeverity(severity === level ? "all" : level)}
            >
              <i />
              {common.severity[level].label}
              {severity === level && <Check size={14} />}
              <b>{counts[level].toLocaleString()}</b>
            </button>
          ))}
        </section>
        <section>
          <h2>{inventory.query_categories}</h2>
          {categories.map(([name, count]) => (
            <button
              key={name}
              className="review-option"
              aria-pressed={category === name}
              onClick={() => setCategory(category === name ? undefined : name)}
            >
              {capitalise(name)}
              {category === name && <Check size={14} />}
              <b>{count.toLocaleString()}</b>
            </button>
          ))}
        </section>
      </aside>
      <section className="finding-ledger">
        {actionError && (
          <ErrorStrip
            message={actionError}
            onDismiss={() => setActionError(undefined)}
          />
        )}
        <div className="review-tools">
          <SearchField
            value={query}
            onChange={setQuery}
            placeholder={words.search}
          />
          {(query || severity !== "all" || category !== undefined) && (
            <button
              className="text-link"
              onClick={() => {
                setQuery("");
                setSeverity("all");
                setCategory(undefined);
              }}
            >
              {inventory.clear_filters}
            </button>
          )}
          <strong>{plural(words.results, filtered.length)}</strong>
        </div>
        <div className="finding-select-bar">
          <label>
            <input
              type="checkbox"
              checked={allVisibleChecked}
              onChange={() => toggle(visibleFindings, allVisibleChecked)}
              ref={(node) => {
                if (node)
                  node.indeterminate =
                    !allVisibleChecked && checkedFindings.length > 0;
              }}
              disabled={!visibleFindings.length}
            />
            <span>{words.select_all}</span>
          </label>
          <span className="finding-selected-count" role="status">
            {notice ??
              (checkedFindings.length
                ? plural(words.selected, checkedFindings.length)
                : "")}
          </span>
          <button
            className="quiet-button"
            aria-label={words.copy_ids}
            title={words.copy_ids}
            disabled={!checkedFindings.some((f) => f.resourceId)}
            onClick={() => void copyIds()}
          >
            <ClipboardCopy size={15} />
            <span>{words.copy_ids}</span>
          </button>
          <button
            className="quiet-button"
            aria-label={words.export_csv}
            title={words.export_csv}
            disabled={!checkedFindings.length}
            onClick={() => void exportCsv()}
          >
            <Download size={15} />
            <span>{words.export_csv}</span>
          </button>
        </div>
        <div
          ref={listRef}
          className="finding-list"
          role="list"
          aria-label={words.list_aria}
        >
          {visibleFindings.map((finding, index) => {
            const resource = finding.resourceId
              ? resources.get(finding.resourceId)
              : undefined;
            const subject =
              resource?.name ??
              (finding.resourceId
                ? resourceName(finding.resourceId)
                : words.estate_level);
            return (
              <div
                key={`${finding.queryName}-${finding.resourceId}-${index}`}
                role="listitem"
                className="finding-row"
                data-active={selected === finding}
              >
                <input
                  type="checkbox"
                  aria-label={`${words.select_aria} · ${finding.title} · ${subject}`}
                  checked={checked.has(finding)}
                  onChange={() => toggle([finding], checked.has(finding))}
                />
                <button
                  className="finding-row-open"
                  aria-current={selection === finding || undefined}
                  onClick={() => setSelection(finding)}
                  onKeyDown={(event) => {
                    const step =
                      event.key === "ArrowDown"
                        ? 1
                        : event.key === "ArrowUp"
                          ? -1
                          : 0;
                    if (!step) return;
                    event.preventDefault();
                    const next =
                      listRef.current?.querySelectorAll<HTMLButtonElement>(
                        ".finding-row-open",
                      )[index + step];
                    next?.focus();
                    next?.click();
                  }}
                >
                  <img
                    alt=""
                    src={
                      resource
                        ? resourceIcon(types.get(resource.azureType))
                        : AUDIT_ICON
                    }
                  />
                  <span className="finding-copy">
                    <strong>{finding.title}</strong>
                    <small>
                      {[
                        subject,
                        resource?.resourceGroup,
                        capitalise(finding.category),
                      ]
                        .filter(Boolean)
                        .join(" · ")}
                    </small>
                  </span>
                  <span className={`severity-marker ${finding.severity}`}>
                    {common.severity[finding.severity].label}
                  </span>
                  <ArrowRight size={15} />
                </button>
              </div>
            );
          })}
          {!filtered.length && (
            <EmptyState
              className="no-findings"
              icon={<SearchX size={24} />}
              title={words.empty_title}
              detail={words.empty_detail}
            />
          )}
          <ShowMore list={list} />
        </div>
      </section>
      {selected && (
        <>
          <div
            className="evidence-scrim"
            aria-hidden="true"
            onClick={closeEvidence}
          />
          <aside
            className="finding-evidence review-inspector"
            aria-label={words.stored_evidence}
            ref={evidence}
            tabIndex={-1}
            onKeyDown={(event) => {
              const step =
                event.key === "ArrowDown"
                  ? 1
                  : event.key === "ArrowUp"
                    ? -1
                    : 0;
              if (!step || event.target !== event.currentTarget) return;
              event.preventDefault();
              const next =
                visibleFindings[visibleFindings.indexOf(selected) + step];
              if (next) setSelection(next);
            }}
          >
            <FindingEvidence
              key={`${selected.queryName}-${selected.resourceId}-${visibleFindings.indexOf(selected)}`}
              finding={selected}
              snapshot={estate.id}
              resource={selectedResource}
              type={selectedResource && types.get(selectedResource.azureType)}
              onOpenResource={onOpenResource}
              onClose={closeEvidence}
            />
          </aside>
        </>
      )}
    </div>
  );
}

function FindingEvidence({
  finding,
  snapshot,
  resource,
  type,
  onOpenResource,
  onClose,
}: {
  finding: Finding;
  snapshot: string;
  resource?: Resource;
  type?: ResourceType;
  onOpenResource: (id: string) => void;
  onClose: () => void;
}) {
  const {
    common,
    desktop: { findings: words },
  } = useLabels();
  const [mode, setMode] = useState<"summary" | "raw">("summary");
  const detail = finding.detail;
  const summary =
    detail &&
    typeof detail === "object" &&
    Object.keys(detail).length === 1 &&
    "summary" in detail &&
    typeof detail.summary === "string"
      ? detail.summary
      : undefined;
  return (
    <>
      <section>
        <div className="evidence-actions">
          <span className={`severity-label ${finding.severity}`}>
            {common.severity[finding.severity].label}
          </span>
          <button
            className="icon-button"
            onClick={onClose}
            aria-label={words.close_evidence}
          >
            <X size={17} />
          </button>
        </div>
        <h2>{finding.title}</h2>
      </section>
      {resource && (
        <section>
          <h3>{words.affected_resource}</h3>
          <button
            className="finding-resource-link"
            onClick={() => onOpenResource(resource.id)}
          >
            <img src={resourceIcon(type)} alt="" />
            <span>
              <strong>{resource.name}</strong>
              <small>{type?.displayName ?? resource.azureType}</small>
            </span>
            <ArrowUpRight size={16} />
          </button>
        </section>
      )}
      <section>
        <h3>{words.stored_evidence}</h3>
        {finding.detail == null ? (
          <p>{words.no_detail}</p>
        ) : (
          <>
            <SegmentedControl
              label={words.stored_evidence}
              value={mode}
              onChange={setMode}
              options={[
                { value: "summary", label: words.summary },
                { value: "raw", label: words.raw },
              ]}
            />
            {mode === "raw" ? (
              <pre>{JSON.stringify(finding.detail, null, 2)}</pre>
            ) : summary ? (
              <p>{summary}</p>
            ) : (
              <AdaptiveDataView value={detail} />
            )}
          </>
        )}
      </section>
      <section>
        <h3>{words.audit_context}</h3>
        <dl>
          <div>
            <dt>{words.query}</dt>
            <dd className="mono">{finding.queryName}</dd>
          </div>
          <div>
            <dt>{words.category}</dt>
            <dd>{capitalise(finding.category)}</dd>
          </div>
          {resource?.resourceGroup && (
            <div>
              <dt>{common.columns.resource_group}</dt>
              <dd>{resource.resourceGroup}</dd>
            </div>
          )}
          <div>
            <dt>{words.snapshot}</dt>
            <dd className="mono" title={snapshot}>
              {snapshot.slice(0, 8)}
            </dd>
          </div>
        </dl>
      </section>
    </>
  );
}
