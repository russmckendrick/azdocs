import { SearchField } from "./workspace-controls";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  ArrowDownAZ,
  ChartPie,
  PanelRight,
  Tags,
  ChevronDown,
  ChevronRight,
  GitBranch,
  Layers3,
  MapPin,
  SearchX,
  Network,
  Tag,
  X,
} from "lucide-react";
import {
  ALL_RESOURCES_ICON,
  RESOURCE_GROUP_ICON,
  SUBSCRIPTION_ICON,
  resourceIcon,
} from "../azure-icons";
import { displayLocation } from "../azure-values";
import type {
  DashboardFilter,
  EstateSnapshot,
  QueryDefMeta,
  QueryRows,
  Resource,
  ResourceType,
  ScopeSelection,
} from "../types";
import { getQueryPackMetadata, getQueryRows } from "../api";
import { QueryRecord } from "./query-record";
import {
  cellText,
  detailColumns,
  isMachineShaped,
  joinRows,
  typeQueries,
  type JoinedRow,
} from "./resource-queries";
import { PagedItems } from "./progressive-list";
import { EmptyState, ErrorStrip } from "./view-chrome";
import { errorMessage, fill, fillNodes, plural, spaced } from "../format";
import { useLabels } from "../labels";
import {
  matchesResourceSearch,
  useResourceTypeMap,
  useSubscriptionNames,
} from "../estate-lookups";
import { readPreference, tenantKey, writePreference } from "../preferences";

import { useEstatePage } from "./use-estate-page";
import { EstateSidebar, type EstateView } from "./EstateControls";
import { EstateBreakdown } from "./EstateBreakdown";
import { resourceMatchesDashboard } from "./dashboard-model";

type SortKey = "name" | "type" | "location" | "findings";

/** The local filters, remembered per tenant between sessions. */
interface ExplorerFilters {
  typeFilter: string;
  locationFilter: string;
  tagKey: string;
  tagValue: string;
  sortKey: SortKey;
}

const byName = new Intl.Collator("en", { numeric: true });
const EMPTY_ROWS: JoinedRow[] = [];
const DEFAULT_FILTERS: ExplorerFilters = {
  typeFilter: "",
  locationFilter: "",
  tagKey: "",
  tagValue: "",
  sortKey: "name",
};

function tagText(value: unknown) {
  return typeof value === "string" ? value : JSON.stringify(value ?? "");
}

interface EstateExplorerProps {
  dashboardFilter?: DashboardFilter;
  hidden?: boolean;
  onChangeView?: (view: EstateView) => void;
  estate: EstateSnapshot;
  search: string;
  scope: ScopeSelection;
  onOpenGroup?: (groupId: string) => void;
  onScopeChange: (scope: ScopeSelection) => void;
  onSelectResource: (id: string) => void;
}

export function EstateExplorer({
  estate,
  hidden,
  onChangeView,
  search,
  scope,
  onScopeChange,
  onOpenGroup,
  onSelectResource,
  dashboardFilter,
}: EstateExplorerProps) {
  const filtersKey = tenantKey(estate.tenantId, "explorer-filters");
  const [filters, setFilters] = useState<ExplorerFilters>(() => ({
    ...DEFAULT_FILTERS,
    ...readPreference<Partial<ExplorerFilters>>(filtersKey, {}),
  }));
  const { typeFilter, locationFilter, tagKey, tagValue, sortKey } = filters;
  const setFilter = (patch: Partial<ExplorerFilters>) =>
    setFilters((current) => ({ ...current, ...patch }));
  useEffect(() => {
    writePreference(filtersKey, filters);
  }, [filters, filtersKey]);
  const [localSearch, setLocalSearch] = useState("");
  const [signal, setSignal] = useState<
    "all" | "with_findings" | "linked" | "untagged"
  >("all");
  const [breakdown, setBreakdown] = useState<boolean>();
  const breakdownToggle = useRef<HTMLButtonElement>(null);
  function closeBreakdown() {
    setBreakdown(false);
    requestAnimationFrame(() => breakdownToggle.current?.focus());
  }
  const [activeId, setActiveId] = useState<string>();
  const [expandedSubscriptions, setExpandedSubscriptions] = useState<
    Set<string>
  >(
    () =>
      new Set(
        estate.subscriptions.length === 1 ? [estate.subscriptions[0].id] : [],
      ),
  );
  const [expandedGroups, setExpandedGroups] = useState<Set<string>>(
    () => new Set(),
  );
  const resourceListRef = useRef<HTMLDivElement>(null);

  const resourceTypeMap = useResourceTypeMap(estate);
  const subscriptionMap = useSubscriptionNames(estate);
  const {
    common,
    desktop: { estate: words, inventory: inventoryWords, overview, nav },
  } = useLabels();

  // Type-aware columns: once the view is down to one resource type, a query
  // that describes that type can supply the table. The pack says which; an
  // unreadable pack only means the summary columns stay.
  const [pack, setPack] = useState<QueryDefMeta[]>([]);
  useEffect(() => {
    let active = true;
    getQueryPackMetadata()
      .then((defs) => {
        if (active) setPack(defs);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);
  const selectedType = typeFilter || dashboardFilter?.azureType || "";
  const covering = useMemo(
    () =>
      selectedType ? typeQueries(pack, estate.queryRuns, selectedType) : [],
    [estate.queryRuns, pack, selectedType],
  );
  /** Per type: the chosen query, or "" for the summary columns. Unset means the default. */
  const [columnChoice, setColumnChoice] = useState<Record<string, string>>({});
  const choice = columnChoice[selectedType];
  const detailDef =
    choice === ""
      ? undefined
      : (covering.find((def) => def.name === choice) ?? covering[0]);
  const [detailRows, setDetailRows] = useState<QueryRows>();
  const [detailError, setDetailError] = useState<string>();
  useEffect(() => {
    if (!detailDef) return;
    let active = true;
    setDetailError(undefined);
    getQueryRows(detailDef.name, estate.id)
      .then((rows) => {
        if (active) setDetailRows(rows);
      })
      .catch((caught) => {
        if (active)
          setDetailError(
            fill(inventoryWords.rows_failed, { error: errorMessage(caught) }),
          );
      });
    return () => {
      active = false;
    };
  }, [detailDef, estate.id, inventoryWords.rows_failed]);

  const [branchSearch, setBranchSearch] = useState("");
  // Keep the Rust membership order and only resolve resources on open pages.
  const resourcesById = useMemo(
    () => new Map(estate.resources.map((r) => [r.id, r])),
    [estate.resources],
  );
  const branches = useMemo(() => {
    const groupsBySubscription = new Map<
      string,
      EstateSnapshot["resourceGroupSummaries"]
    >();
    const counts = new Map<string, number>();
    for (const group of estate.resourceGroupSummaries) {
      const id = group.subscriptionId;
      let groups = groupsBySubscription.get(id);
      if (!groups) {
        groups = [];
        groupsBySubscription.set(id, groups);
      }
      groups.push(group);
      counts.set(id, (counts.get(id) ?? 0) + group.resourceCount);
    }
    return estate.subscriptions.map((subscription) => ({
      subscription,
      groups: groupsBySubscription.get(subscription.id) ?? [],
      count: counts.get(subscription.id) ?? 0,
    }));
  }, [estate.resourceGroupSummaries, estate.subscriptions]);
  const query = branchSearch.trim().toLowerCase();
  const visibleBranches = useMemo(() => {
    if (!query) return branches;
    return branches.flatMap((branch) => {
      if (
        branch.subscription.displayName.toLowerCase().includes(query) ||
        branch.subscription.id.toLowerCase().includes(query)
      )
        return [branch];
      const groups = branch.groups.filter((g) =>
        g.name.toLowerCase().includes(query),
      );
      return groups.length ? [{ ...branch, groups }] : [];
    });
  }, [branches, query]);
  const selectedGroup = useMemo(() => {
    const name = scope.resourceGroup?.toLowerCase();
    if (!scope.subscriptionId || !name) return;
    return branches
      .find((b) => b.subscription.id === scope.subscriptionId)
      ?.groups.find((g) => g.name.toLowerCase() === name);
  }, [branches, scope.subscriptionId, scope.resourceGroup]);
  const candidates = useMemo(() => {
    if (!selectedGroup) return estate.resources;
    const members: Resource[] = [];
    for (const id of selectedGroup.resourceIds) {
      const resource = resourcesById.get(id);
      if (resource) members.push(resource);
    }
    return members;
  }, [estate.resources, resourcesById, selectedGroup]);
  const matching = useMemo(() => {
    const { resourceIds, ...constraints } = dashboardFilter ?? {};
    const allowed = resourceIds ? new Set(resourceIds) : undefined;
    const matches = candidates.filter((resource) => {
      const inSubscription =
        !scope.subscriptionId ||
        resource.subscriptionId === scope.subscriptionId;
      const inGroup =
        !!selectedGroup ||
        !scope.resourceGroup ||
        resource.resourceGroup === scope.resourceGroup;
      const hasType = !typeFilter || resource.azureType === typeFilter;
      const inLocation =
        !locationFilter || resource.location === locationFilter;
      const tags = resource.tags ?? {};
      const hasTag =
        !tagKey ||
        (tagKey in tags && (!tagValue || tagText(tags[tagKey]) === tagValue));
      return (
        (!allowed || allowed.has(resource.id)) &&
        resourceMatchesDashboard(resource, constraints) &&
        inSubscription &&
        inGroup &&
        hasType &&
        inLocation &&
        hasTag &&
        matchesResourceSearch(resource, search, estate.azureMetadata) &&
        matchesResourceSearch(resource, localSearch, estate.azureMetadata)
      );
    });
    const nameOrder = (a: Resource, b: Resource) =>
      byName.compare(a.name, b.name) || a.id.localeCompare(b.id);
    return matches.sort((a, b) => {
      if (sortKey === "findings")
        return b.findingCount - a.findingCount || nameOrder(a, b);
      if (sortKey === "type")
        return a.azureType.localeCompare(b.azureType) || nameOrder(a, b);
      if (sortKey === "location")
        return (
          (a.location ?? "").localeCompare(b.location ?? "") || nameOrder(a, b)
        );
      return nameOrder(a, b);
    });
  }, [
    candidates,
    selectedGroup,
    dashboardFilter,
    estate.azureMetadata,
    locationFilter,
    scope,
    search,
    localSearch,
    sortKey,
    tagKey,
    tagValue,
    typeFilter,
  ]);
  const subsets = useMemo(
    () => ({
      all: matching,
      with_findings: matching.filter((r) => r.findingCount > 0),
      linked: matching.filter((r) => r.edgeCount > 0),
      untagged: matching.filter((r) => !Object.keys(r.tags ?? {}).length),
    }),
    [matching],
  );
  const filtered = subsets[signal];
  const list = useEstatePage(filtered);
  useEffect(() => {
    if (resourceListRef.current) resourceListRef.current.scrollTop = 0;
  }, [list.start, filtered]);
  const loadedDetail =
    detailDef && detailRows?.queryName === detailDef.name
      ? detailRows
      : undefined;
  const detail = useMemo(
    () =>
      detailDef?.resourceColumn && loadedDetail
        ? joinRows(filtered, loadedDetail.rows, detailDef.resourceColumn)
        : undefined,
    [detailDef, filtered, loadedDetail],
  );
  const tagKeys = useMemo(
    () =>
      [
        ...new Set(
          estate.resources.flatMap((resource) =>
            Object.keys(resource.tags ?? {}),
          ),
        ),
      ].sort((a, b) => a.localeCompare(b)),
    [estate.resources],
  );
  const tagValues = useMemo(
    () =>
      tagKey
        ? [
            ...new Set(
              estate.resources.flatMap((resource) =>
                resource.tags && tagKey in resource.tags
                  ? [tagText(resource.tags[tagKey])]
                  : [],
              ),
            ),
          ].sort((a, b) => a.localeCompare(b))
        : [],
    [estate.resources, tagKey],
  );
  const visibleResources = list.visible;

  const activeScopeName = scope.resourceGroup
    ? (selectedGroup?.name ?? scope.resourceGroup)
    : scope.subscriptionId
      ? subscriptionMap.get(scope.subscriptionId)
      : words.entire_estate;

  useEffect(() => {
    const subscriptionId = scope.subscriptionId;
    if (subscriptionId) {
      setExpandedSubscriptions((current) => {
        if (current.has(subscriptionId)) return current;
        const next = new Set(current);
        next.add(subscriptionId);
        return next;
      });
    }
    const resourceGroup = scope.resourceGroup;
    if (!subscriptionId || !resourceGroup) return;
    const group = selectedGroup;
    if (!group) return;
    setExpandedGroups((current) => {
      if (current.has(group.id)) return current;
      const next = new Set(current);
      next.add(group.id);
      return next;
    });
  }, [selectedGroup, scope.resourceGroup, scope.subscriptionId]);

  function toggleExpanded(
    setter: React.Dispatch<React.SetStateAction<Set<string>>>,
    id: string,
  ) {
    setter((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }

  function focusResource(index: number) {
    const resource = visibleResources[index];
    if (!resource) return;
    setActiveId(resource.id);
    onSelectResource(resource.id);
    const option = resourceListRef.current?.querySelector<HTMLButtonElement>(
      `[data-resource-index="${index}"]`,
    );
    option?.focus();
  }

  function handleResourceListKeyDown(
    event: React.KeyboardEvent<HTMLDivElement>,
  ) {
    if (visibleResources.length === 0) return;
    const activeIndex = Number(
      (document.activeElement as HTMLElement | null)?.dataset.resourceIndex ??
        0,
    );
    let nextIndex: number | undefined;
    if (event.key === "ArrowDown")
      nextIndex = Math.min(activeIndex + 1, visibleResources.length - 1);
    if (event.key === "ArrowUp") nextIndex = Math.max(activeIndex - 1, 0);
    if (event.key === "Home") nextIndex = 0;
    if (event.key === "End") nextIndex = visibleResources.length - 1;
    if (nextIndex === undefined) return;
    event.preventDefault();
    focusResource(nextIndex);
  }

  return (
    <div
      className="estate-explorer"
      hidden={hidden}
      data-breakdown={breakdown}
      onKeyDown={(event) => {
        if (
          event.key === "Escape" &&
          breakdown &&
          !event.defaultPrevented &&
          !(event.target instanceof HTMLInputElement)
        ) {
          closeBreakdown();
        }
      }}
    >
      <EstateSidebar active="estate" onChangeView={onChangeView}>
        <SearchField
          label={overview.atlas.group_search}
          placeholder={words.scope_search}
          value={branchSearch}
          onChange={setBranchSearch}
        />
        <div className="scope-tree">
          <button
            className={!scope.subscriptionId ? "scope-all active" : "scope-all"}
            onClick={() => onScopeChange({})}
          >
            <span>
              <img src={ALL_RESOURCES_ICON} alt="" /> {words.entire_estate}
            </span>
            <b>{estate.totals.resources.toLocaleString()}</b>
          </button>
          <h3 className="estate-subscriptions">
            {common.columns.subscriptions}
            <small>{visibleBranches.length.toLocaleString()}</small>
          </h3>
          {!visibleBranches.length && query && (
            <p className="muted-copy">{overview.dashboard.empty}</p>
          )}
          <PagedItems
            items={visibleBranches}
            key={query}
            initialIndex={visibleBranches.findIndex(
              (b) => b.subscription.id === scope.subscriptionId,
            )}
          >
            {({ subscription, groups, count: subscriptionCount }) => {
              const subActive =
                scope.subscriptionId === subscription.id &&
                !scope.resourceGroup;
              // Expanding every branch for a common prefix mounts thousands of rows.
              const revealMatches = !!query && visibleBranches.length <= 3;
              const expanded =
                revealMatches || expandedSubscriptions.has(subscription.id);
              return (
                <div className="subscription-branch" key={subscription.id}>
                  <div
                    className={
                      subActive
                        ? "tree-node subscription-row active"
                        : "tree-node subscription-row"
                    }
                  >
                    <button
                      className="tree-disclosure"
                      onClick={() =>
                        toggleExpanded(
                          setExpandedSubscriptions,
                          subscription.id,
                        )
                      }
                      disabled={revealMatches}
                      aria-expanded={expanded}
                      aria-label={fill(
                        expanded ? words.collapse : words.expand,
                        { name: subscription.displayName },
                      )}
                    >
                      {expanded ? (
                        <ChevronDown size={14} />
                      ) : (
                        <ChevronRight size={14} />
                      )}
                    </button>
                    <button
                      className="tree-selection"
                      onClick={() =>
                        onScopeChange({ subscriptionId: subscription.id })
                      }
                    >
                      <img src={SUBSCRIPTION_ICON} alt="" />
                      <span title={subscription.displayName}>
                        {subscription.displayName}
                      </span>
                      <b>{subscriptionCount.toLocaleString()}</b>
                    </button>
                  </div>
                  <div
                    className={
                      expanded ? "group-branches open" : "group-branches"
                    }
                  >
                    {expanded && (
                      <PagedItems
                        items={groups}
                        initialIndex={groups.findIndex(
                          (g) => g.id === selectedGroup?.id,
                        )}
                      >
                        {(group) => {
                          const groupName = group.name.toLowerCase();
                          const count = group.resourceCount;
                          const active = selectedGroup?.id === group.id;
                          const groupExpanded = expandedGroups.has(group.id);
                          return (
                            <div className="group-branch" key={group.id}>
                              <div
                                className={
                                  active
                                    ? "tree-node group-row active"
                                    : "tree-node group-row"
                                }
                              >
                                <button
                                  className="tree-disclosure"
                                  onClick={() =>
                                    toggleExpanded(setExpandedGroups, group.id)
                                  }
                                  aria-expanded={groupExpanded}
                                  aria-label={fill(
                                    groupExpanded
                                      ? words.collapse
                                      : words.expand,
                                    { name: group.name },
                                  )}
                                >
                                  {groupExpanded ? (
                                    <ChevronDown size={12} />
                                  ) : (
                                    <ChevronRight size={12} />
                                  )}
                                </button>
                                <button
                                  className="tree-selection"
                                  onClick={() => {
                                    onScopeChange({
                                      subscriptionId: subscription.id,
                                      resourceGroup: groupName,
                                    });
                                    setExpandedGroups((current) =>
                                      new Set(current).add(group.id),
                                    );
                                  }}
                                >
                                  <img src={RESOURCE_GROUP_ICON} alt="" />
                                  <span title={group.name}>{group.name}</span>
                                  <b>{count.toLocaleString()}</b>
                                </button>
                              </div>
                              {groupExpanded ? (
                                <div className="resource-branches">
                                  {count > 0 ? (
                                    <PagedItems items={group.resourceIds}>
                                      {(id) => {
                                        const resource = resourcesById.get(id);
                                        if (!resource) return null;
                                        const resourceType =
                                          resourceTypeMap.get(
                                            resource.azureType,
                                          );
                                        return (
                                          <button
                                            key={resource.id}
                                            className="tree-resource-row"
                                            onClick={() => {
                                              onScopeChange({
                                                subscriptionId: subscription.id,
                                                resourceGroup: groupName,
                                              });
                                              onSelectResource(resource.id);
                                            }}
                                            title={resource.name}
                                          >
                                            <img
                                              src={resourceIcon(resourceType)}
                                              alt=""
                                            />
                                            <span>{resource.name}</span>
                                            {resource.findingCount > 0 ? (
                                              <em>{resource.findingCount}</em>
                                            ) : null}
                                          </button>
                                        );
                                      }}
                                    </PagedItems>
                                  ) : (
                                    <EmptyState
                                      className="tree-empty-row"
                                      icon={
                                        <img src={ALL_RESOURCES_ICON} alt="" />
                                      }
                                      detail={words.no_stored_resources}
                                    />
                                  )}
                                </div>
                              ) : null}
                            </div>
                          );
                        }}
                      </PagedItems>
                    )}
                  </div>
                </div>
              );
            }}
          </PagedItems>
        </div>
      </EstateSidebar>

      <section
        className="resource-pane"
        data-group={!!selectedGroup}
        aria-label={words.inventory_aria}
      >
        <header className="resource-header">
          <img
            src={
              selectedGroup
                ? RESOURCE_GROUP_ICON
                : scope.subscriptionId
                  ? SUBSCRIPTION_ICON
                  : ALL_RESOURCES_ICON
            }
            alt=""
          />
          <div className="estate-context">
            {scope.subscriptionId && (
              <div className="estate-crumbs">
                <button onClick={() => onScopeChange({})}>
                  {words.entire_estate}
                </button>
                {scope.resourceGroup && (
                  <>
                    <ChevronRight size={13} />
                    <button
                      onClick={() =>
                        onScopeChange({ subscriptionId: scope.subscriptionId })
                      }
                    >
                      {subscriptionMap.get(scope.subscriptionId)}
                    </button>
                  </>
                )}
              </div>
            )}
            <h2 title={activeScopeName}>{activeScopeName}</h2>
            <p>
              {scope.subscriptionId ||
              filtered.length !== estate.resources.length
                ? fillNodes(words.of_total, {
                    count: <strong>{filtered.length.toLocaleString()}</strong>,
                    total: estate.totals.resources.toLocaleString(),
                  })
                : fill(words.summary, {
                    subscriptions: estate.totals.subscriptions.toLocaleString(),
                    groups: estate.totals.resourceGroups.toLocaleString(),
                  })}
              {search ? fill(words.matching, { search }) : null}
            </p>
          </div>
          {onOpenGroup && selectedGroup && (
            <button
              className="quiet-button open-group-map"
              onClick={() => onOpenGroup(selectedGroup.id)}
              title={overview.dashboard.open_map}
            >
              <Network size={16} />
              {nav.topology}
            </button>
          )}
          <button
            ref={breakdownToggle}
            className="estate-breakdown-open"
            title={words.show_breakdown}
            aria-label={words.show_breakdown}
            onClick={() => setBreakdown(true)}
          >
            <PanelRight size={18} />
          </button>
        </header>

        <div className="estate-lenses">
          {(["all", "with_findings", "linked", "untagged"] as const).map(
            (key) => {
              const Icon = {
                all: ChartPie,
                linked: GitBranch,
                untagged: Tags,
                with_findings: AlertTriangle,
              }[key];
              return (
                <button
                  key={key}
                  data-filter={key}
                  aria-pressed={signal === key}
                  onClick={() => setSignal(key === signal ? "all" : key)}
                >
                  <Icon size={15} />
                  {words[key]}
                  <b>{subsets[key].length.toLocaleString()}</b>
                </button>
              );
            },
          )}
        </div>
        <div className="resource-controls">
          <SearchField
            value={localSearch}
            onChange={setLocalSearch}
            placeholder={words.resource_search}
          />
          <label>
            <Layers3 size={14} />
            <select
              value={typeFilter}
              onChange={(event) =>
                setFilter({ typeFilter: event.target.value })
              }
              aria-label={words.type_filter_aria}
            >
              <option value="">{words.all_types}</option>
              {estate.resourceTypes.map((type) => (
                <option key={type.azureType} value={type.azureType}>
                  {type.displayName} ({type.count})
                </option>
              ))}
            </select>
          </label>
          <label>
            <MapPin size={14} />
            <select
              value={locationFilter}
              onChange={(event) =>
                setFilter({ locationFilter: event.target.value })
              }
              aria-label={words.location_filter_aria}
            >
              <option value="">{words.all_locations}</option>
              {estate.locations.map((location) => (
                <option key={location.name} value={location.name}>
                  {displayLocation(
                    estate.azureMetadata,
                    location.name,
                    words.location_not_stored,
                  )}{" "}
                  ({location.count})
                </option>
              ))}
            </select>
          </label>
          {tagKeys.length > 0 ? (
            <label className="tag-facet">
              <Tag size={14} />
              <select
                value={tagKey}
                onChange={(event) =>
                  setFilter({ tagKey: event.target.value, tagValue: "" })
                }
                aria-label={words.tag_filter_aria}
              >
                <option value="">{words.all_tags}</option>
                {tagKeys.map((key) => (
                  <option key={key} value={key}>
                    {key}
                  </option>
                ))}
              </select>
              {tagKey ? (
                <select
                  value={tagValue}
                  onChange={(event) =>
                    setFilter({ tagValue: event.target.value })
                  }
                  aria-label={words.tag_value_aria}
                >
                  <option value="">{words.any_value}</option>
                  {tagValues.map((value) => (
                    <option key={value} value={value}>
                      {value}
                    </option>
                  ))}
                </select>
              ) : null}
            </label>
          ) : null}
          <label>
            <ArrowDownAZ size={14} />
            <select
              value={sortKey}
              onChange={(event) =>
                setFilter({ sortKey: event.target.value as SortKey })
              }
              aria-label={words.sort_aria}
            >
              <option value="name">{words.sort_name}</option>
              <option value="type">{words.sort_type}</option>
              <option value="location">{words.sort_location}</option>
              <option value="findings">{words.sort_findings}</option>
            </select>
          </label>
          {typeFilter ||
          locationFilter ||
          tagKey ||
          localSearch ||
          signal !== "all" ? (
            <button
              className="clear-filters"
              aria-label={words.clear_filters}
              title={words.clear_filters}
              onClick={() => {
                setFilter({
                  typeFilter: "",
                  locationFilter: "",
                  tagKey: "",
                  tagValue: "",
                });
                setLocalSearch("");
                setSignal("all");
              }}
            >
              <X size={15} />
            </button>
          ) : null}
        </div>

        {covering.length > 0 ? (
          <div
            className="column-picker"
            role="group"
            aria-label={words.columns_aria}
          >
            <button
              aria-pressed={!detailDef}
              onClick={() =>
                setColumnChoice((current) => ({
                  ...current,
                  [selectedType]: "",
                }))
              }
            >
              {words.columns_summary}
            </button>
            {covering.map((def) => (
              <button
                key={def.name}
                aria-pressed={detailDef?.name === def.name}
                onClick={() =>
                  setColumnChoice((current) => ({
                    ...current,
                    [selectedType]: def.name,
                  }))
                }
                title={def.description}
              >
                {spaced(def.name)}
              </button>
            ))}
          </div>
        ) : null}

        {detailDef ? (
          <DetailTable
            def={detailDef}
            rows={loadedDetail}
            detail={detail}
            error={detailError}
            run={estate.queryRuns.find(
              (run) => run.queryName === detailDef.name,
            )}
            resourceTypeMap={resourceTypeMap}
            onDismissError={() => setDetailError(undefined)}
            onSelect={(id) => {
              setActiveId(id);
              onSelectResource(id);
            }}
          />
        ) : (
          <>
            <div className="resource-table-head" aria-hidden="true">
              <span>{common.columns.resource}</span>
              <span className="resource-group-head">
                {selectedGroup
                  ? common.columns.type
                  : common.columns.resource_group}
              </span>
              <span className="resource-location-head">
                {common.columns.location}
              </span>
              <span>{words.signals}</span>
            </div>
            <div
              ref={resourceListRef}
              className="resource-list"
              role="listbox"
              aria-label={words.list_aria}
              onKeyDown={handleResourceListKeyDown}
            >
              {visibleResources.map((resource, index) => (
                <ResourceRow
                  key={resource.id}
                  resource={resource}
                  inGroup={!!selectedGroup}
                  subscription={subscriptionMap.get(resource.subscriptionId)}
                  type={resourceTypeMap.get(resource.azureType)}
                  locationName={displayLocation(
                    estate.azureMetadata,
                    resource.location,
                    words.location_global,
                  )}
                  index={index}
                  tabIndex={index === 0 ? 0 : -1}
                  selected={activeId === resource.id}
                  onSelect={() => {
                    setActiveId(resource.id);
                    onSelectResource(resource.id);
                  }}
                />
              ))}
              {!filtered.length ? (
                <EmptyState
                  className="no-results"
                  icon={<SearchX size={28} />}
                  title={words.empty_title}
                  detail={words.empty_detail}
                />
              ) : null}
            </div>
            {list.controls}
          </>
        )}
      </section>
      {breakdown !== false && (
        <>
          <button
            className="breakdown-scrim"
            aria-label={words.hide_breakdown}
            onClick={closeBreakdown}
          />
          <EstateBreakdown
            estate={estate}
            resources={filtered}
            typeFilter={typeFilter}
            locationFilter={locationFilter}
            onType={(typeFilter) => setFilter({ typeFilter })}
            onLocation={(locationFilter) => setFilter({ locationFilter })}
            onClose={closeBreakdown}
          />
        </>
      )}
    </div>
  );
}

function ResourceRow({
  resource,
  subscription,
  inGroup,
  type,
  locationName,
  index,
  tabIndex,
  selected,
  onSelect,
}: {
  resource: Resource;
  subscription?: string;
  inGroup: boolean;
  type?: ResourceType;
  locationName: string;
  index: number;
  tabIndex: number;
  selected: boolean;
  onSelect: () => void;
}) {
  const {
    common,
    desktop: { overview },
  } = useLabels();
  const typeName = type?.displayName ?? resource.azureType;
  return (
    <button
      className={selected ? "resource-row selected" : "resource-row"}
      data-resource-index={index}
      data-resource-id={resource.id}
      tabIndex={tabIndex}
      onClick={onSelect}
      role="option"
      aria-selected={selected}
    >
      <span className="resource-identity">
        <img src={resourceIcon(type)} alt="" />
        <span>
          <strong title={resource.name}>{resource.name}</strong>
          <small title={typeName}>{typeName}</small>
        </span>
      </span>
      <span
        className="resource-group-cell"
        title={inGroup ? typeName : (resource.resourceGroup ?? subscription)}
      >
        {inGroup ? (
          typeName
        ) : (
          <>
            <span>{resource.resourceGroup ?? common.verdict.none}</span>
            <small>{subscription}</small>
          </>
        )}
      </span>
      <span className="resource-location-cell">{locationName}</span>
      <span className="signal-cell">
        {resource.findingCount > 0 ? (
          <em className="finding-signal" title={common.columns.findings}>
            <AlertTriangle size={13} />
            {resource.findingCount}
          </em>
        ) : null}
        {resource.edgeCount > 0 ? (
          <em className="edge-signal" title={overview.relationships}>
            <GitBranch size={13} />
            {resource.edgeCount}
          </em>
        ) : null}
        {!resource.findingCount && !resource.edgeCount ? (
          <small>{common.verdict.none}</small>
        ) : null}
      </span>
    </button>
  );
}

/**
 * One query's columns under the resources in view. The first cell is always the
 * resource, so a child row (a subnet, a rule) still says whose it is; a
 * resource with no stored row keeps an empty line rather than vanishing.
 */
function DetailTable({
  def,
  rows,
  detail,
  error,
  run,
  resourceTypeMap,
  onDismissError,
  onSelect,
}: {
  def: QueryDefMeta;
  rows?: QueryRows;
  detail?: ReturnType<typeof joinRows>;
  error?: string;
  run?: EstateSnapshot["queryRuns"][number];
  resourceTypeMap: Map<string, ResourceType>;
  onDismissError: () => void;
  onSelect: (id: string) => void;
}) {
  const {
    common,
    desktop: { estate: words, inventory: inventoryWords },
  } = useLabels();
  const none = common.verdict.none;
  const list = useEstatePage(detail?.rows ?? EMPTY_ROWS, 250);
  const columns = rows
    ? detailColumns(rows.columns, def.resourceColumn ?? "id")
    : [];
  return (
    <div className="resource-detail-table">
      {error ? <ErrorStrip message={error} onDismiss={onDismissError} /> : null}
      <p className="query-description">{def.description}</p>
      <QueryRecord key={def.name} run={run} />
      <div key={list.start} className="data-grid-wrap">
        {!detail ? (
          <p className="muted-copy">{inventoryWords.reading}</p>
        ) : detail.rows.length === detail.missing ? (
          <p className="muted-copy">{words.detail_empty}</p>
        ) : (
          <table className="data-grid">
            <thead>
              <tr>
                <th>{common.columns.resource}</th>
                {columns.map((column) => (
                  <th key={column}>{column}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {list.visible.map(({ resource, row, first }, index) => (
                <tr
                  key={`${resource.id}:${index}`}
                  className={first || !index ? undefined : "continued"}
                >
                  <td>
                    {first || !index ? (
                      <button
                        className="detail-resource"
                        onClick={() => onSelect(resource.id)}
                        title={resource.name}
                      >
                        <img
                          src={resourceIcon(
                            resourceTypeMap.get(resource.azureType),
                          )}
                          alt=""
                        />
                        <span>{resource.name}</span>
                      </button>
                    ) : null}
                  </td>
                  {columns.map((column) => (
                    <td
                      key={column}
                      className={
                        isMachineShaped(column) ? "mono-cell" : undefined
                      }
                      title={row ? cellText(row[column], none) : undefined}
                    >
                      {row ? cellText(row[column], none) : null}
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
          {detail
            ? plural(
                inventoryWords.row_count,
                detail.rows.length - detail.missing,
                {
                  count: (detail.rows.length - detail.missing).toLocaleString(),
                },
              )
            : ""}
          {detail?.missing
            ? ` · ${plural(words.detail_missing, detail.missing)}`
            : ""}
        </span>
        {list.controls}
      </div>
    </div>
  );
}
