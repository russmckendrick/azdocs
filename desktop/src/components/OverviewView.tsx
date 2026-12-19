import { ReviewRing } from "./ReviewRing";
import { useMemo, useState, type CSSProperties, type ReactNode } from "react";
import { ArrowUpRight, ChevronRight } from "lucide-react";
import { SUBSCRIPTION_ICON } from "../azure-icons";
import { displayLocation } from "../azure-values";
import type {
  AppBootstrap,
  DashboardDestination,
  DashboardFilter,
  EstateSnapshot,
  SnapshotComparison,
} from "../types";
import {
  capitalise,
  dayMonth,
  dateTime,
  fill,
  plural,
  spaced,
} from "../format";
import { useLabels } from "../labels";
import { SEVERITIES, SEVERITY_TOKEN } from "../ordering";
import {
  dashboardComparison,
  dashboardData,
  dashboardHistory,
  queryCoverage,
} from "./dashboard-model";
import { EstateAtlas } from "./EstateAtlas";
import { DashboardModal, type DashboardSelection } from "./DashboardModal";
import { MAP_HEIGHT, MAP_WIDTH, project, spreadMarkers } from "./world-map";
import { WorldMapBackdrop } from "./WorldMapBackdrop";
import { HistoryChart } from "./HistoryChart";

function Panel({
  title,
  children,
  className = "",
  action,
}: {
  title: string;
  children: ReactNode;
  className?: string;
  action?: ReactNode;
}) {
  return (
    <section className={`dashboard-panel ${className}`}>
      <header>
        <h2>{title}</h2>
        {action}
      </header>
      {children}
    </section>
  );
}

function DataBar({
  label,
  count,
  max,
  icon,
  color,
  onClick,
}: {
  label: string;
  count: number;
  max: number;
  icon?: string;
  color?: string;
  onClick: () => void;
}) {
  return (
    <button
      className="dashboard-bar"
      onClick={onClick}
      aria-haspopup="dialog"
      style={{ "--bar-color": color ?? "var(--az-primary)" } as CSSProperties}
    >
      {icon && <img src={icon} alt="" />}
      <span className="dashboard-bar-main">
        <span className="dashboard-bar-label">
          <span title={label}>{label}</span>
          <b>{count.toLocaleString()}</b>
        </span>
        <span className="dashboard-bar-track">
          <span style={{ transform: `scaleX(${max ? count / max : 0})` }} />
        </span>
      </span>
    </button>
  );
}

/**
 * Resource locations: an understated world map with one small pulsing
 * Azure-blue marker per region. Regions the catalogue cannot place are still
 * counted in the list beneath, so nothing is only on the map.
 */
/** Marker centres sit at least this far apart, so hit targets never overlap. */
const MARKER_GAP = 14;

function ResourceMap({
  locations,
  regions,
  label,
  nameOf,
  onSelect,
}: {
  locations: Array<{ name: string; count: number }>;
  regions: EstateSnapshot["azureMetadata"]["regions"];
  label: string;
  nameOf: (location: string) => string;
  onSelect: (location: { name: string; count: number }) => void;
}) {
  const markers = spreadMarkers(
    locations.flatMap((location) => {
      const region = regions[location.name.toLowerCase()];
      if (!region) return [];
      const [x, y] = project(region.longitude, region.latitude);
      return [{ ...location, x, y, radius: 3.5 }];
    }),
    MARKER_GAP,
  );
  return (
    <div className="dashboard-map">
      <svg
        viewBox={`0 0 ${MAP_WIDTH} ${MAP_HEIGHT}`}
        role="img"
        aria-label={label}
      >
        <WorldMapBackdrop dotted />
        {markers.map((marker) => {
          const name = nameOf(marker.name);
          return (
            <g
              key={marker.name}
              className="dashboard-map-marker"
              role="button"
              tabIndex={0}
              aria-haspopup="dialog"
              aria-label={`${name} · ${marker.count.toLocaleString()}`}
              onClick={() => onSelect(marker)}
              onKeyDown={(event) => {
                if (event.key === "Enter" || event.key === " ") {
                  event.preventDefault();
                  onSelect(marker);
                }
              }}
            >
              <title>
                {name} · {marker.count.toLocaleString()}
              </title>
              {marker.x !== marker.anchorX || marker.y !== marker.anchorY ? (
                <>
                  <line
                    x1={marker.anchorX}
                    y1={marker.anchorY}
                    x2={marker.x}
                    y2={marker.y}
                    className="dashboard-map-leader"
                  />
                  <circle
                    cx={marker.anchorX}
                    cy={marker.anchorY}
                    r={1.4}
                    className="dashboard-map-anchor"
                  />
                </>
              ) : null}
              <circle
                cx={marker.x}
                cy={marker.y}
                r={MARKER_GAP / 2}
                className="dashboard-map-target"
              />
              <circle
                cx={marker.x}
                cy={marker.y}
                r={marker.radius}
                className="map-pulse"
              />
              <circle
                cx={marker.x}
                cy={marker.y}
                r={marker.radius + 3}
                className="map-marker-ring"
              />
              <circle cx={marker.x} cy={marker.y} r={marker.radius} />
            </g>
          );
        })}
      </svg>
    </div>
  );
}

export function OverviewView({
  bootstrap,
  estate,
  comparison: previousComparison,
  onOpenResults,
  onOpenResource,
  onOpenRelationships,
  onLoadSnapshot,
  onOpenRegions,
}: {
  bootstrap: AppBootstrap;
  estate: EstateSnapshot;
  /** Fetched by the shell after the snapshot paints; undefined until then. */
  comparison?: SnapshotComparison;
  onOpenResults: (destination: DashboardDestination) => void;
  onOpenResource: (id: string) => void;
  onOpenRelationships: (id: string) => void;
  onLoadSnapshot: (id: string) => void;
  /** The Regions page: every datacentre on a full map, not a resource list. */
  onOpenRegions: () => void;
}) {
  const [subscriptionId, setSubscriptionId] = useState("");
  const [details, setDetails] = useState(false);
  const [days, setDays] = useState(90);
  const [selection, setSelection] = useState<DashboardSelection>();
  const {
    common,
    desktop: { overview: words, history: historyWords },
  } = useLabels();
  const d = words.dashboard;
  const data = useMemo(
    () => dashboardData(estate, subscriptionId || undefined),
    [estate, subscriptionId],
  );
  const series = useMemo(
    () => dashboardHistory(bootstrap, estate, days),
    [bootstrap, estate, days],
  );
  const coverage = useMemo(() => queryCoverage(estate), [estate]);
  const comparison = dashboardComparison(bootstrap, estate, previousComparison);
  const scope = subscriptionId ? { subscriptionId } : {};
  const scopeName =
    estate.subscriptions.find(
      (subscription) => subscription.id === subscriptionId,
    )?.displayName ?? d.all_subscriptions;
  function inspect(
    kind: DashboardSelection["kind"],
    title: string,
    filter: DashboardFilter = {},
    scoped = true,
  ) {
    const constraints = { ...(scoped ? scope : {}), ...filter };
    const name =
      estate.subscriptions.find(
        (subscription) => subscription.id === constraints.subscriptionId,
      )?.displayName ?? (scoped ? scopeName : d.all_subscriptions);
    setSelection({ kind, title, scopeName: name, filter: constraints });
  }
  const change =
    comparison && !subscriptionId
      ? comparison.diff.targetCounts.resources -
        comparison.diff.baseCounts.resources
      : 0;
  const delta = fill(change > 0 ? d.delta_up : d.delta_down, {
    count: Math.abs(change).toLocaleString(),
  });
  const coverageRuns = coverage.reduce(
    (total, category) => ({
      succeeded: total.succeeded + category.succeeded,
      total: total.total + category.total,
    }),
    { succeeded: 0, total: 0 },
  );
  const coverageGaps = coverage.filter(
    (category) => category.succeeded < category.total,
  );
  return (
    <div className="overview-workspace">
      <EstateAtlas
        estate={estate}
        bootstrap={bootstrap}
        data={data}
        subscriptionId={subscriptionId}
        onScope={setSubscriptionId}
        onRegions={onOpenRegions}
        delta={
          change && comparison
            ? {
                text: delta,
                description: fill(d.kpi_delta, {
                  delta,
                  date: dayMonth(comparison.base.createdAt),
                }),
              }
            : undefined
        }
        onGroup={({ summary }, layer) => {
          const ids = summary.resourceIds;
          const tagged =
            layer === "tags"
              ? new Set(data.tagged.map((r) => r.id))
              : undefined;
          inspect(
            layer,
            layer === "tags" ? `${summary.name} · ${d.untagged}` : summary.name,
            {
              subscriptionId: summary.subscriptionId,
              resourceIds: tagged ? ids.filter((id) => !tagged.has(id)) : ids,
            },
          );
        }}
        onInspect={(kind) => {
          if (kind === "tags") {
            inspect(kind, d.untagged, {
              resourceIds: data.resources
                .filter((r) => !Object.keys(r.tags ?? {}).length)
                .map((r) => r.id),
            });
          } else if (kind === "high") {
            inspect("findings", words.atlas.high, { severity: "high" });
          } else {
            inspect(kind, kind === "findings" ? d.audit : words[kind]);
          }
        }}
        details={details}
        onDetails={() => {
          setDetails(!details);
          if (!details)
            requestAnimationFrame(() =>
              document
                .getElementById("snapshot-details")
                ?.scrollIntoView({ block: "start" }),
            );
        }}
      />
      {details && (
        <div className="dashboard-grid" id="snapshot-details">
          <Panel
            title={d.regions}
            className="dashboard-map-panel"
            action={
              <button className="dashboard-panel-link" onClick={onOpenRegions}>
                {d.all_regions}
                <ArrowUpRight size={14} />
              </button>
            }
          >
            <ResourceMap
              locations={data.locations}
              regions={estate.azureMetadata.regions}
              label={words.regions_caption}
              nameOf={(location) =>
                displayLocation(
                  estate.azureMetadata,
                  location,
                  words.location_not_stored,
                )
              }
              onSelect={(location) =>
                inspect(
                  "resources",
                  displayLocation(
                    estate.azureMetadata,
                    location.name,
                    words.location_not_stored,
                  ),
                  { location: location.name },
                )
              }
            />
            <ul className="dashboard-map-locations">
              {data.locations.slice(0, 6).map((location) => (
                <li key={location.name}>
                  <button
                    aria-haspopup="dialog"
                    onClick={() =>
                      inspect(
                        "resources",
                        displayLocation(
                          estate.azureMetadata,
                          location.name,
                          words.location_not_stored,
                        ),
                        { location: location.name },
                      )
                    }
                  >
                    <span>
                      {displayLocation(
                        estate.azureMetadata,
                        location.name,
                        words.location_not_stored,
                      )}
                    </span>
                    <b>{location.count.toLocaleString()}</b>
                  </button>
                </li>
              ))}
            </ul>
          </Panel>
          <Panel
            title={d.severity}
            className="dashboard-severity"
            action={
              <button
                className="dashboard-panel-link"
                onClick={() => inspect("findings", d.audit)}
                aria-haspopup="dialog"
              >
                {words.review_all}
                <ArrowUpRight size={14} />
              </button>
            }
          >
            <div className="dashboard-donut-wrap">
              <ReviewRing
                value={data.findings.length.toLocaleString()}
                label={d.audit}
                slices={SEVERITIES.map(level => ({
                  count: data.severity[level],
                  colour: SEVERITY_TOKEN[level],
                }))}
              />
              <div className="dashboard-severity-legend">
                {SEVERITIES.map((level) => (
                  <button
                    key={level}
                    onClick={() =>
                      inspect(
                        "findings",
                        capitalise(common.severity[level].name),
                        { severity: level },
                      )
                    }
                    aria-haspopup="dialog"
                  >
                    <i style={{ background: SEVERITY_TOKEN[level] }} />
                    <span>{capitalise(common.severity[level].name)}</span>
                    <b>{data.severity[level]}</b>
                    <ChevronRight size={14} />
                  </button>
                ))}
              </div>
            </div>
            {/* The most actionable list on the page sits under the counts it
              explains, not below the fold. */}
            <h3 className="dashboard-subhead">{d.attention}</h3>
            <div className="dashboard-checks">
              {data.checks.slice(0, 4).map((check) => (
                <button
                  className="dashboard-check"
                  key={`${check.queryName}:${check.severity}`}
                  onClick={() =>
                    inspect(
                      "findings",
                      check.title || spaced(check.queryName),
                      {
                        queryName: check.queryName,
                        severity: check.severity,
                      },
                    )
                  }
                  aria-haspopup="dialog"
                  aria-label={`${common.severity[check.severity].name} · ${check.title || spaced(check.queryName)} · ${plural(d.check_count, check.count)}`}
                >
                  <span className={`severity-label ${check.severity}`}>
                    {common.severity[check.severity].name}
                  </span>
                  <strong title={check.title || spaced(check.queryName)}>
                    {check.title || spaced(check.queryName)}
                  </strong>
                  <span>{check.count.toLocaleString()}</span>
                  <ChevronRight size={14} />
                </button>
              ))}
              {!data.checks.length && (
                <p className="dashboard-note">{words.no_findings}</p>
              )}
            </div>
          </Panel>
          <Panel title={d.types} className="dashboard-third">
            <div className="dashboard-bars">
              {data.types.slice(0, 6).map((type) => (
                <DataBar
                  key={type.azureType}
                  label={type.displayName}
                  icon={type.icon}
                  count={type.count}
                  color={type.color}
                  max={data.types[0]?.count ?? 1}
                  onClick={() =>
                    inspect("resources", type.displayName, {
                      azureType: type.azureType,
                    })
                  }
                />
              ))}
            </div>
            <button
              className="dashboard-panel-link"
              onClick={() => inspect("resources", words.resources)}
            >
              {d.all_types}
              <ArrowUpRight size={14} />
            </button>
          </Panel>
          <Panel
            title={d.history}
            className="dashboard-third dashboard-trend"
            action={
              <select
                aria-label={d.history_range}
                value={days}
                onChange={(event) => setDays(Number(event.target.value))}
              >
                <option value={30}>{d.range_month}</option>
                <option value={90}>{d.range_quarter}</option>
                <option value={0}>{d.range_all}</option>
              </select>
            }
          >
            <HistoryChart
              key={`${estate.id}:${days}`}
              series={series}
              onSelect={(snapshot) =>
                setSelection({
                  kind: "snapshot",
                  title: dateTime(snapshot.createdAt),
                  scopeName: d.all_subscriptions,
                  filter: {},
                  snapshot,
                })
              }
            />
            {/* Changes since the previous snapshot are part of the same story,
              so they close the trend instead of taking a panel of their own. */}
            <div
              className="dashboard-changes"
              role="group"
              aria-label={d.changes}
            >
              {!comparison ? (
                <span>{d.changes_empty}</span>
              ) : (["added", "changed", "removed"] as const).every(
                  (kind) => !comparison.diff[kind].length,
                ) ? (
                <span>
                  {fill(d.changes_none, {
                    date: dayMonth(comparison.base.createdAt),
                  })}
                </span>
              ) : (
                <>
                  <span>
                    {fill(d.baseline, {
                      date: dayMonth(comparison.base.createdAt),
                    })}
                  </span>
                  {(["added", "changed", "removed"] as const).map((kind) => (
                    <button
                      key={kind}
                      className={kind}
                      onClick={() =>
                        inspect(
                          "changes",
                          historyWords[kind],
                          { changeKind: kind },
                          false,
                        )
                      }
                      aria-haspopup="dialog"
                    >
                      <strong>{comparison.diff[kind].length}</strong>
                      {historyWords[kind]}
                    </button>
                  ))}
                </>
              )}
            </div>
            <p className="dashboard-note">{d.history_note}</p>
          </Panel>
          <Panel title={d.subscriptions} className="dashboard-third">
            <div className="dashboard-adoption">
              {estate.governance.subscriptions
                .filter(
                  (subscription) =>
                    !subscriptionId ||
                    subscription.subscriptionId === subscriptionId,
                )
                .map((subscription) => (
                  <button
                    key={subscription.subscriptionId}
                    onClick={() => {
                      const subset = dashboardData(
                        estate,
                        subscription.subscriptionId,
                      );
                      inspect("tags", d.untagged, {
                        subscriptionId: subscription.subscriptionId,
                        resourceIds: subset.resources
                          .filter(
                            (resource) =>
                              !Object.keys(resource.tags ?? {}).length,
                          )
                          .map((resource) => resource.id),
                      });
                    }}
                    aria-haspopup="dialog"
                  >
                    <span className="dashboard-adoption-value">
                      {subscription.percent}%
                    </span>
                    <span className="dashboard-adoption-track">
                      <span
                        style={{
                          transform: `scaleX(${subscription.percent / 100})`,
                        }}
                      />
                    </span>
                    <span className="dashboard-adoption-name">
                      <img src={SUBSCRIPTION_ICON} alt="" />
                      <span title={subscription.displayName}>
                        {subscription.displayName}
                      </span>
                    </span>
                  </button>
                ))}
            </div>
            {/* Key coverage is estate-wide, so it only joins the unscoped view. */}
            {!subscriptionId && estate.governance.topKeys.length > 0 && (
              <>
                <h3 className="dashboard-subhead">
                  {common.governance.coverage_by_key}
                </h3>
                <ul className="dashboard-keys">
                  {estate.governance.topKeys.slice(0, 6).map((entry) => (
                    <li key={entry.key} title={entry.key}>
                      <span>{entry.key}</span>
                      <b>{entry.percent}%</b>
                    </li>
                  ))}
                </ul>
              </>
            )}
            <p className="dashboard-note">{d.tags_note}</p>
          </Panel>
          {/* Collection health is one line when every query ran, and names
            only the categories that fell short when some did not. */}
          <section className="dashboard-panel dashboard-coverage">
            <h2>{d.coverage}</h2>
            {coverage.length ? (
              <>
                <span className="dashboard-bar-track">
                  <span
                    style={{
                      transform: `scaleX(${coverageRuns.total ? coverageRuns.succeeded / coverageRuns.total : 0})`,
                    }}
                  />
                </span>
                <span className="dashboard-coverage-summary">
                  {plural(d.coverage_summary, coverage.length, coverageRuns)}
                </span>
              </>
            ) : (
              <span className="dashboard-coverage-summary">
                {d.coverage_empty}
              </span>
            )}
            {coverageGaps.length > 0 && (
              <div className="dashboard-coverage-gaps">
                <span>{d.coverage_gaps}</span>
                {coverageGaps.map((category) => (
                  <button
                    key={category.category}
                    onClick={() =>
                      inspect(
                        "queries",
                        spaced(category.category),
                        { category: category.category },
                        false,
                      )
                    }
                    aria-haspopup="dialog"
                  >
                    {spaced(category.category)}
                    <b>
                      {fill(d.coverage_count, {
                        succeeded: category.succeeded,
                        total: category.total,
                      })}
                    </b>
                  </button>
                ))}
              </div>
            )}
            <button
              className="dashboard-panel-link"
              onClick={() => inspect("queries", d.coverage, {}, false)}
            >
              {d.all_queries}
              <ArrowUpRight size={14} />
            </button>
            <p className="dashboard-note">{d.coverage_note}</p>
          </section>
        </div>
      )}
      {selection && (
        <DashboardModal
          selection={selection}
          estate={estate}
          comparison={comparison?.diff}
          onClose={() => setSelection(undefined)}
          onOpenResults={onOpenResults}
          onOpenResource={onOpenResource}
          onOpenRelationships={onOpenRelationships}
          onLoadSnapshot={onLoadSnapshot}
        />
      )}
    </div>
  );
}
