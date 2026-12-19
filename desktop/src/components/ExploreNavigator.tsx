import { SearchField } from "./workspace-controls";
import { useMemo, useState, useRef, useLayoutEffect } from "react";
import {
  ArrowLeft,
  ArrowDown,
  ChevronDown,
  ChevronRight,
  GitBranch,
  Network,
  PanelLeftClose,
} from "lucide-react";
import { RESOURCE_GROUP_ICON, SUBSCRIPTION_ICON, resourceIcon } from "../azure-icons";
import { useResourceTypeMap } from "../estate-lookups";
import { fill, plural } from "../format";
import { useLabels } from "../labels";
import type { EstateSnapshot, Resource, ResourceGroupSummary, TopologyGraph } from "../types";
import { PagedItems } from "./progressive-list";
import { kindClassColor } from "./graph-tokens";

interface Props {
  estate: EstateSnapshot;
  hidden: boolean;
  graph?: TopologyGraph;
  currentGroup?: ResourceGroupSummary;
  selectedId?: string;
  activeTrace?: number;
  onTrace: (index?: number) => void;
  onClose: () => void;
  onGroup: (id: string) => void;
  onResource: (id: string) => void;
  onEstate: () => void;
}

function Connections({ graph, activeTrace, onTrace }: Pick<Props, "graph" | "activeTrace" | "onTrace">) {
  const words = useLabels().desktop.topology;
  const [search, setSearch] = useState("");
  const nodes = useMemo(() => new Map(graph?.nodes.map((n) => [n.id, n.name])), [graph]);
  const rows = useMemo(() => {
    const q = search.trim().toLowerCase();
    return (graph?.links ?? [])
      .map((link, index) => ({
        link,
        index,
        source: nodes.get(link.sourceId) ?? link.sourceId,
        target: nodes.get(link.targetId) ?? link.targetId,
      }))
      .filter(
        ({ link, source, target }) =>
          !q || [link.label, source, target].some((s) => s.toLowerCase().includes(q)),
      );
  }, [graph, nodes, search]);
  return (
    <>
      <SearchField placeholder={words.connection_list} value={search} onChange={setSearch} />
      <p className="explore-hint">{rows.length ? words.connection_hint : words.no_connections}</p>
      <div className="explore-scroll" key={search}>
        <PagedItems items={rows} size={30}>
          {({ link, index, source, target }) => (
            <button
              className="explore-link"
              key={index}
              aria-pressed={index === activeTrace}
              onClick={() => onTrace(index === activeTrace ? undefined : index)}
            >
              <strong title={source}>{source}</strong>
              <span style={{ color: kindClassColor(link.kindClass) }}>
                <ArrowDown size={14} />
                {link.label}
                {link.count > 1 && " ×" + link.count}
              </span>
              <strong title={target}>{target}</strong>
            </button>
          )}
        </PagedItems>
      </div>
    </>
  );
}

export function ExploreNavigator({
  estate,
  hidden,
  graph,
  currentGroup,
  selectedId,
  activeTrace,
  onTrace,
  onClose,
  onGroup,
  onResource,
  onEstate,
}: Props) {
  const {
    desktop: { nav, overview, topology: words },
  } = useLabels();
  const [subscription, setSubscription] = useState("");
  const [search, setSearch] = useState("");
  const [connections, setConnections] = useState(false);
  const [collapsed, setCollapsed] = useState<string>();
  const types = useResourceTypeMap(estate);
  const query = search.trim().toLowerCase();
  const byId = useMemo(() => new Map(estate.resources.map((r) => [r.id, r])), [estate.resources]);
  const groups = useMemo(
    () =>
      estate.resourceGroupSummaries.filter(
        (g) =>
          (!subscription || g.subscriptionId === subscription) &&
          (!query ||
            g.name.toLowerCase().includes(query) ||
            g.subscriptionName.toLowerCase().includes(query)),
      ),
    [estate, query, subscription],
  );
  const matches = useMemo(
    () =>
      query
        ? estate.resources.filter(
            (resource) =>
              (!subscription || resource.subscriptionId === subscription) &&
              (resource.name.toLowerCase().includes(query) ||
                types.get(resource.azureType)?.displayName.toLowerCase().includes(query)),
          )
        : [],
    [estate, query, subscription, types],
  );
  function resourceRow(r: Resource, detail = false) {
    return (
      <button
        type="button"
        key={r.id}
        className="explore-resource"
        title={r.displayId}
        aria-label={fill(words.focus_resource, { name: r.name })}
        aria-current={selectedId === r.id ? "true" : undefined}
        onClick={() => {
          onResource(r.id);
          setSearch("");
          setCollapsed(undefined);
        }}
      >
        <img src={resourceIcon(types.get(r.azureType))} alt="" />
        <span>
          <strong>{r.name}</strong>
          {detail && <small>{r.resourceGroup ?? r.subscriptionId}</small>}
        </span>
        {r.edgeCount > 0 && (
          <span className="explore-degree">
            <GitBranch size={12} />
            {r.edgeCount}
          </span>
        )}
      </button>
    );
  }
  const scroll = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const panel = scroll.current;
    if (!panel || hidden || query) return;
    const row =
      panel.querySelector<HTMLElement>('[aria-current="true"]') ??
      panel.querySelector<HTMLElement>('.explore-branch[data-active="true"]');
    if (!row) return;
    const offset = row.getBoundingClientRect().top - panel.getBoundingClientRect().top;
    if (offset < 0 || offset + 56 > panel.clientHeight) panel.scrollTop += offset - 40;
  }, [currentGroup, selectedId, query, hidden, connections, subscription]);
  const groupIndex = groups.findIndex((g) => g.id === currentGroup?.id);
  return (
    <aside className="explore-browser" hidden={hidden} aria-label={words.browse}>
      <h1 className="sr-only">{nav.topology}</h1>
      <div className="rail-tools">
        {connections ? (
          <>
          <button
            aria-label={words.back}
            title={words.back}
            onClick={() => {
              setConnections(false);
              if (activeTrace !== undefined) onTrace();
            }}
          >
            <ArrowLeft size={18} />
          </button>
          <strong>{words.connection_list}</strong>
          </>
        ) : (
          <SearchField placeholder={words.search_objects} value={search} onChange={setSearch} />
        )}
        <button type="button" title={words.hide_browser} aria-label={words.hide_browser} onClick={onClose}>
          <PanelLeftClose size={18} />
        </button>
      </div>
      {connections ? (
        <Connections graph={graph} onTrace={onTrace} activeTrace={activeTrace} />
      ) : (
        <>
          <label className="explore-scope">
            <img src={SUBSCRIPTION_ICON} alt="" />
            <select
              aria-label={words.scope_filter}
              value={subscription}
              onChange={(e) => setSubscription(e.target.value)}
            >
              <option value="">
                {overview.dashboard.all_subscriptions} ({estate.subscriptions.length.toLocaleString()})
              </option>
              {estate.subscriptions.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.displayName}
                </option>
              ))}
            </select>
            <ChevronDown size={14} />
          </label>
          <div className="explore-shortcuts">
            <button
              className="explore-estate"
              aria-current={!currentGroup && !selectedId ? "page" : undefined}
              onClick={() => {
                setSubscription("");
                setSearch("");
                onEstate();
              }}
            >
              <Network size={17} />
              {words.map_view}
            </button>
            <button className="explore-estate explore-connections" onClick={() => setConnections(true)}>
              <GitBranch size={17} />
              {words.connection_list}
              {graph && <b>{graph.links.length.toLocaleString()}</b>}
            </button>
          </div>
          <div
            className="explore-scroll"
            ref={scroll}
            key={JSON.stringify([subscription, query, currentGroup?.id, selectedId])}
          >
            {query && !groups.length && !matches.length && (
              <p className="explore-hint">{words.search_empty}</p>
            )}
            {!query && !groups.length && <p className="explore-hint">{overview.atlas.empty}</p>}
            {groups.length > 0 && (
              <>
                <div className="explore-label">
                  {query ? words.group_matches : overview.resource_groups}
                  <span>{groups.length.toLocaleString()}</span>
                </div>
                <PagedItems items={groups} size={35} initialIndex={groupIndex}>
                  {(group) => {
                    const active = currentGroup?.id === group.id;
                    const open = active && group.id !== collapsed && !query;
                    return (
                      <div key={group.id} className="explore-branch" data-active={active}>
                        <button
                          className="explore-group"
                          aria-current={active && !selectedId ? "page" : undefined}
                          aria-expanded={open}
                          title={
                            group.name +
                            " · " +
                            group.subscriptionName +
                            " · " +
                            plural(words.group_subtitle, group.resourceCount)
                          }
                          onClick={() => {
                            if (active && !selectedId && !query) {
                              setCollapsed(open ? group.id : undefined);
                              return;
                            }
                            setSearch("");
                            setCollapsed(undefined);
                            onGroup(group.id);
                          }}
                        >
                          {open ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
                          <img src={RESOURCE_GROUP_ICON} alt="" />
                          <span>
                            <strong>{group.name}</strong>
                            <small>{group.subscriptionName}</small>
                          </span>
                          <b>{group.resourceCount.toLocaleString()}</b>
                        </button>
                        {open && (
                          <div className="explore-members">
                            <PagedItems
                              items={group.resourceIds}
                              initialIndex={selectedId ? group.resourceIds.indexOf(selectedId) : -1}
                              size={30}
                            >
                              {(id) => {
                                const r = byId.get(id);
                                return r ? resourceRow(r) : null;
                              }}
                            </PagedItems>
                          </div>
                        )}
                      </div>
                    );
                  }}
                </PagedItems>
              </>
            )}
            {matches.length > 0 && (
              <>
                <div className="explore-label">
                  {words.resource_matches}
                  <span>{matches.length.toLocaleString()}</span>
                </div>
                <PagedItems items={matches} size={30}>
                  {(r) => resourceRow(r, true)}
                </PagedItems>
              </>
            )}
          </div>
        </>
      )}
    </aside>
  );
}
