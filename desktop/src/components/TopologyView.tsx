import { useEffect, useMemo, useRef, useState, Fragment } from "react";
import {
  Activity,
  Crosshair,
  PanelLeftOpen,
  FileText,
  AlertTriangle,
  ArrowLeft,
  ChevronDown,
  ChevronRight,
  CircleHelp,
  PauseCircle,
  PlayCircle,
  RotateCcw,
  Scan,
  Unplug,
  Waypoints,
  Maximize2,
  Minimize2,
  Plus,
  Minus,
} from "lucide-react";
import type { EstateSnapshot, TopologyGraph, TopologyRequest } from "../types";
import {
  cloneRelationshipWorkspace,
  locationKey,
  type RelationshipWorkspaceState,
} from "../navigation-state";
import { getTopology } from "../api";
import { RESOURCE_GROUP_ICON } from "../azure-icons";
import {
  CytoscapeResourceGraph,
  type GraphActivation,
  type GraphCameraMode,
  type GraphCameraRequest,
} from "./CytoscapeResourceGraph";
import { kindClassColor } from "./graph-tokens";
import {
  startingGroup,
  refreshFailed,
  refreshStarted,
  refreshSucceeded,
  resolveAggregateActivation,
  toggleSubscriptionLane,
  describeCounts,
  expandSubscriptionLane,
} from "./topology-view-state";
import { errorMessage, fill, fillNodes, plural } from "../format";
import { labels, useLabels } from "../labels";
import { ExploreNavigator } from "./ExploreNavigator";
import { EmptyState } from "./view-chrome";

const ALL_KIND_CLASSES = ["network", "structure", "data", "identity", "monitoring"] as const;

interface TopologyError {
  message: string;
  hasPrevious: boolean;
}

export function TopologyView({
  estate,
  theme,
  workspace,
  active,
  backLabel,
  onBack,
  onNavigate,
  onWorkspaceChange,
  onInspect,
}: {
  estate: EstateSnapshot;
  theme: "light" | "dark";
  workspace: RelationshipWorkspaceState;
  active: boolean;
  backLabel?: string;
  onBack?: () => void;
  onNavigate: (workspace: RelationshipWorkspaceState) => void;
  onWorkspaceChange: (workspace: RelationshipWorkspaceState) => void;
  onInspect: (id: string) => void;
}) {
  const opening = workspace.startInGroup && workspace.location.kind === "estate";
  // Commit the initial location to navigation history before the first graph
  // request. Back from the estate map must restore the group the reader saw.
  useEffect(() => {
    if (!opening) return;
    const group = startingGroup(estate);
    onWorkspaceChange({
      ...workspace,
      startInGroup: false,
      location: group ? { kind: "group", groupId: group.id } : { kind: "estate" },
    });
  }, [estate, opening, workspace, onWorkspaceChange]);
  const location = workspace.location;
  const mode = location.kind === "neighbourhood" ? "neighbourhood" : "estate";
  const selectedResourceId = location.kind === "neighbourhood" ? location.resourceId : undefined;
  const selected = selectedResourceId
    ? estate.resources.find((resource) => resource.id === selectedResourceId)
    : undefined;
  const activeResourceGroupId = location.kind === "group" ? location.groupId : undefined;
  const { depth, excludedClasses, expandedSubscriptions, showUnconnected, expandedAggregateId } = workspace;
  const [motionEnabled, setMotionEnabled] = useState(true);
  const [motionReduced, setMotionReduced] = useState(false);
  const host = useRef<HTMLDivElement>(null);
  const [compact, setCompact] = useState(false);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [focusMode, setFocusMode] = useState(false);
  const browserOpen = !focusMode && (compact ? drawerOpen : sidebarOpen);
  const zoomReadout = useRef<HTMLSpanElement>(null);
  const setBrowserOpen = compact ? setDrawerOpen : setSidebarOpen;
  const [trace, setTrace] = useState<{ graph: TopologyGraph; index: number }>();
  useEffect(() => {
    const root = host.current;
    if (!root) return;
    const observer = new ResizeObserver(([entry]) => {
      const narrow = entry.contentRect.width < 1080;
      setCompact(narrow);
      if (!narrow) setDrawerOpen(false);
    });
    observer.observe(root);
    return () => observer.disconnect();
  }, []);
  const [helpOpen, setHelpOpen] = useState(false);
  const [legendOpen, setLegendOpen] = useState(false);
  const [camera, setCamera] = useState<GraphCameraRequest>({ mode: "core", nonce: 0 });
  const [topology, setTopology] = useState<TopologyGraph>();
  const [topologyStale, setTopologyStale] = useState(false);
  const [topologyError, setTopologyError] = useState<TopologyError>();
  const [retryNonce, setRetryNonce] = useState(0);
  const {
    desktop: { nav, topology: words },
  } = useLabels();
  const lastLocationRef = useRef("");
  const requestTokenRef = useRef(0);
  const successfulControlsRef = useRef<RelationshipWorkspaceState | undefined>(undefined);

  // Group membership is decided in Rust and arrives on the snapshot; deriving
  // it again here is what let the two drift apart on synthetic-group ids.
  const resourceGroups = estate.resourceGroupSummaries;
  const groupByResourceId = useMemo(() => {
    const map = new Map<string, string>();
    for (const group of resourceGroups) {
      for (const id of group.resourceIds) map.set(id, group.id);
    }
    return map;
  }, [resourceGroups]);
  const activeResourceGroup = resourceGroups.find((group) => group.id === activeResourceGroupId);
  const selectedResourceGroupId = selected ? groupByResourceId.get(selected.id) : undefined;
  const selectedResourceGroup = selectedResourceGroupId
    ? resourceGroups.find((group) => group.id === selectedResourceGroupId)
    : undefined;
  const selectedNodeId = mode === "neighbourhood" ? selected?.id : undefined;

  function nextWorkspace(update: Partial<RelationshipWorkspaceState>) {
    return { ...workspace, startInGroup: false, ...update };
  }

  function replaceWorkspace(update: Partial<RelationshipWorkspaceState>) {
    onWorkspaceChange(nextWorkspace(update));
  }

  function navigateWorkspace(update: Partial<RelationshipWorkspaceState>) {
    onNavigate(nextWorkspace(update));
  }

  useEffect(() => {
    if (workspace.location.kind === "neighbourhood" && !selected) {
      replaceWorkspace({ location: { kind: "estate" }, expandedAggregateId: undefined });
    }
    // The workspace callback is intentionally driven by the controlled location.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selected, workspace.location]);

  // Keep the previous successful graph visible while a replacement is being
  // built. A failed replacement can then be retried or reverted without
  // losing spatial context.
  useEffect(() => {
    if (opening || (mode === "neighbourhood" && !selected)) return;
    const controls = cloneRelationshipWorkspace(workspace);
    const request: TopologyRequest = {
      snapshotId: estate.id,
      mode:
        mode === "neighbourhood"
          ? {
              kind: "neighbourhood",
              resourceId: selected?.id ?? "",
              depth,
              kindClasses:
                excludedClasses.length > 0
                  ? ALL_KIND_CLASSES.filter((kindClass) => !excludedClasses.includes(kindClass))
                  : [],
            }
          : activeResourceGroupId
            ? { kind: "group", groupId: activeResourceGroupId }
            : { kind: "estate", expandedSubscriptions: expandedSubscriptions ?? [] },
      // TopologyScope is a wire type: Rust defaults every field, but the
      // request carries them explicitly so the shape matches the DTO.
      scope: { subscriptions: [], azureTypes: [], showUnconnected },
    };
    const token = requestTokenRef.current + 1;
    requestTokenRef.current = token;
    const started = refreshStarted(Boolean(topology));
    setTopologyStale(started.stale);
    setTopologyError(started.error);
    getTopology(request)
      .then((graph) => {
        if (requestTokenRef.current !== token) return;
        successfulControlsRef.current = controls;
        setTopology(graph);
        const succeeded = refreshSucceeded();
        setTopologyStale(succeeded.stale);
        setTopologyError(succeeded.error);
      })
      .catch((error: unknown) => {
        if (requestTokenRef.current !== token) return;
        const failed = refreshFailed(
          Boolean(topology),
          errorMessage(error, labels().desktop.topology.refresh_failed),
        );
        setTopologyStale(failed.stale);
        setTopologyError(failed.error);
      });
    // The retained topology is deliberately read at request start only.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    activeResourceGroupId,
    opening,
    depth,
    estate.id,
    excludedClasses,
    expandedSubscriptions,
    mode,
    retryNonce,
    selected?.id,
    showUnconnected,
  ]);

  useEffect(() => {
    if (workspace.location.kind !== "group") return;
    const groupId = workspace.location.groupId;
    if (resourceGroups.some((group) => group.id === groupId)) return;
    replaceWorkspace({ location: { kind: "estate" }, expandedAggregateId: undefined });
    // The workspace callback is intentionally driven by the controlled location.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [resourceGroups, workspace.location]);

  useEffect(() => {
    const preference = window.matchMedia("(prefers-reduced-motion: reduce)");
    const update = () => setMotionReduced(preference.matches);
    update();
    preference.addEventListener("change", update);
    return () => preference.removeEventListener("change", update);
  }, []);

  useEffect(() => {
    const key = locationKey(workspace.location);
    if (!lastLocationRef.current) {
      lastLocationRef.current = key;
      requestCamera("core");
      return;
    }
    if (lastLocationRef.current === key) return;
    lastLocationRef.current = key;
    requestCamera("core");
  }, [workspace.location]);

  useEffect(() => {
    if (!active) return;
    requestCamera("core");
    // Reopening the relationship surface must refit after the record overlay is removed.
  }, [active]);

  const tracing = !!trace && trace.graph === topology;
  useEffect(() => {
    if (!active) return;
    function escape(event: KeyboardEvent) {
      if (event.key !== "Escape" || event.defaultPrevented || event.target instanceof HTMLInputElement) return;
      if (helpOpen) setHelpOpen(false);
      else if (legendOpen) setLegendOpen(false);
      else if (drawerOpen) setDrawerOpen(false);
      else if (tracing) requestCamera("core");
      else if (focusMode) setFocusMode(false);
    }
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, [active, drawerOpen, focusMode, helpOpen, legendOpen, tracing]);

  const counts = topology?.counts;
  const graphUnit = topology?.level === "estate" ? words.unit_groups : words.unit_resources;
  const classCounts = new Map((topology?.kindClasses ?? []).map((entry) => [entry.class, entry.count]));
  const countsCaption = topology ? describeCounts(topology) : undefined;
  // The trail is the title: Map › subscription › group › resource, every
  // crumb but the last a link, the last the page's own name. "Estate" as a
  // separate crumb pointed at the same place as Map and named nothing the
  // reader had seen, so it is gone.
  const title =
    mode === "neighbourhood"
      ? (selected?.name ?? words.choose_resource)
      : (activeResourceGroup?.name ?? words.map_view);
  const subtitle =
    mode === "neighbourhood"
      ? selected
        ? fill(words.reach_subtitle, { hops: plural(words.hops, depth), count: counts?.total ?? "…" })
        : words.select_prompt
      : activeResourceGroup
        ? plural(words.group_subtitle, activeResourceGroup.resourceCount)
        : fill(words.estate_subtitle, {
            subscriptions: plural(words.subscription_count, estate.subscriptions.length),
            groups: resourceGroups.length.toLocaleString(),
            resources: estate.resources.length.toLocaleString(),
          });
  const trailGroup = mode === "neighbourhood" ? selectedResourceGroup : activeResourceGroup;
  const trail: Array<{ key: string; label: string; open: () => void }> = [];
  if (trailGroup) {
    trail.push({ key: "map", label: nav.topology, open: showResourceGroups });
    trail.push({
      key: "subscription",
      label: trailGroup.subscriptionName,
      open: () => openSubscription(trailGroup.subscriptionId),
    });
  }
  if (mode === "neighbourhood" && selectedResourceGroup) {
    trail.push({
      key: "group",
      label: selectedResourceGroup.name,
      open: () => openResourceGroup(selectedResourceGroup.id),
    });
  }

  const unconnectedLabel = activeResourceGroup
    ? words.include_unconnected_resources
    : words.include_unconnected_groups;

  function requestCamera(cameraMode: GraphCameraMode, targets?: string[]) {
    if (cameraMode === "core" || cameraMode === "all") setTrace(undefined);
    setCamera((current) => ({ mode: cameraMode, nonce: current.nonce + 1, targets }));
  }

  function traceConnection(index?: number) {
    const link = index === undefined ? undefined : topology?.links[index];
    if (topology && link && index !== undefined) {
      setTrace({ graph: topology, index });
      requestCamera("selection", [link.sourceId, link.targetId]);
      if (compact) setBrowserOpen(false);
    } else {
      requestCamera("core");
    }
  }

  function openResourceGroup(id: string) {
    const group = resourceGroups.find((candidate) => candidate.id === id);
    if (!group) return;
    navigateWorkspace({ location: { kind: "group", groupId: id }, expandedAggregateId: undefined });
    setHelpOpen(false);
    if (compact) setBrowserOpen(false);
  }

  function showResourceGroups() {
    if (compact) setBrowserOpen(false);
    navigateWorkspace({ location: { kind: "estate" }, expandedAggregateId: undefined });
  }

  function openSubscription(subscriptionId: string) {
    const drawnExpanded =
      topology?.lanes.filter((lane) => lane.expanded).map((lane) => lane.subscriptionId) ?? [];
    navigateWorkspace({
      location: { kind: "estate" },
      expandedAggregateId: undefined,
      expandedSubscriptions: expandSubscriptionLane(expandedSubscriptions, drawnExpanded, subscriptionId),
    });
  }

  function openNeighbourhood(resourceId: string) {
    navigateWorkspace({
      location: { kind: "neighbourhood", resourceId },
      expandedAggregateId: undefined,
    });
    setHelpOpen(false);
    if (compact) setBrowserOpen(false);
  }

  function toggleLane(subscriptionId: string) {
    const drawnExpanded =
      topology?.lanes.filter((lane) => lane.expanded).map((lane) => lane.subscriptionId) ?? [];
    replaceWorkspace({
      expandedSubscriptions: toggleSubscriptionLane(expandedSubscriptions, drawnExpanded, subscriptionId),
    });
    requestCamera("core");
  }

  function activateGraphItem(activation: GraphActivation) {
    if (activation.kind === "connection") {
      traceConnection(activation.index);
      return;
    }
    if (activation.kind === "subscription") {
      toggleLane(activation.subscriptionId);
      return;
    }
    if (activation.kind === "resource-group") {
      openResourceGroup(activation.groupId);
      return;
    }
    if (activation.kind === "resource-neighbourhood") {
      openNeighbourhood(activation.resourceId);
      return;
    }
    if (activation.kind === "aggregate") {
      const aggregate = topology?.nodes.find((node) => node.id === activation.nodeId);
      if (!aggregate) return;
      const next = resolveAggregateActivation(
        expandedAggregateId,
        activation.nodeId,
        aggregate.memberIds,
        aggregate.groupIds,
      );
      if (next.kind === "open-resource") {
        onInspect(next.resourceId);
        return;
      }
      if (next.kind === "open-group") {
        openResourceGroup(next.groupId);
        return;
      }
      replaceWorkspace({ expandedAggregateId: next.expandedId });
      return;
    }
    onInspect(activation.resourceId);
  }

  function toggleClass(kindClass: string) {
    replaceWorkspace({
      excludedClasses: excludedClasses.includes(kindClass)
        ? excludedClasses.filter((candidate) => candidate !== kindClass)
        : [...excludedClasses, kindClass],
    });
  }

  function handleDepthKeyDown(event: React.KeyboardEvent<HTMLDivElement>) {
    if (!["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"].includes(event.key)) return;
    event.preventDefault();
    const nextDepth = event.key === "ArrowLeft" || event.key === "ArrowUp" || event.key === "Home" ? 1 : 2;
    replaceWorkspace({ depth: nextDepth });
    event.currentTarget.querySelector<HTMLButtonElement>(`[data-depth="${nextDepth}"]`)?.focus();
  }

  function revertGraph() {
    const controls = successfulControlsRef.current;
    if (!controls) return;
    onWorkspaceChange(cloneRelationshipWorkspace(controls));
    setTopologyError(undefined);
    setTopologyStale(false);
    requestCamera("core");
  }

  return (
    <div
      ref={host}
      className={active ? "topology-workspace" : "topology-workspace covered"}
      aria-hidden={!active}
      data-compact={compact}
      data-focus={active && focusMode}
    >
      {browserOpen && compact && (
        <button
          className="explore-scrim"
          aria-label={words.hide_browser}
          onClick={() => setBrowserOpen(false)}
        />
      )}
      <ExploreNavigator
        key={estate.id}
        estate={estate}
        graph={topology}
        hidden={!browserOpen}
        currentGroup={trailGroup}
        selectedId={selectedResourceId}
        onGroup={openResourceGroup}
        onResource={openNeighbourhood}
        onEstate={showResourceGroups}
        onTrace={traceConnection}
        activeTrace={trace?.graph === topology ? trace?.index : undefined}
        onClose={() => setBrowserOpen(false)}
      />
      <section
        className="topology-stage"
        aria-label={
          mode === "neighbourhood"
            ? fill(words.neighbourhood_stage, { name: selected?.name ?? words.no_selected_resource })
            : activeResourceGroup
              ? fill(words.group_stage, { name: activeResourceGroup.name })
              : words.estate_stage
        }
      >
        <header className="topology-commandbar">
          {!browserOpen && !focusMode && (
            <button
              className="explore-reveal"
              aria-label={words.show_browser}
              title={words.show_browser}
              onClick={() => setBrowserOpen(true)}
            >
              <PanelLeftOpen size={19} />
            </button>
          )}
          {backLabel && onBack ? (
            <button className="topology-return" onClick={onBack} aria-label={backLabel} title={backLabel}>
              <ArrowLeft size={15} /> <span>{words.back}</span>
            </button>
          ) : null}
          {activeResourceGroup && <img className="explore-scope-icon" src={RESOURCE_GROUP_ICON} alt="" />}
          <nav className="topology-trail" aria-label={words.trail_aria}>
            <div className="explore-path">
              {trail.map((crumb) => (
                <Fragment key={crumb.key}>
                  <button className="topology-trail-crumb" title={crumb.label} onClick={crumb.open}>
                    {crumb.label}
                  </button>
                  {crumb !== trail.at(-1) && <ChevronRight size={12} aria-hidden="true" />}
                </Fragment>
              ))}
            </div>
            <h1 title={title}>{title}</h1>
            <span className="topology-trail-note">{subtitle}</span>
          </nav>

          {selected && (
            <button
              className="quiet-button explore-inspect"
              title={words.inspect_resource}
              aria-label={words.inspect_resource}
              onClick={() => onInspect(selected.id)}
            >
              <FileText size={15} />
              <span>{words.inspect_resource}</span>
            </button>
          )}
          {mode === "neighbourhood" ? (
            <div
              className="graph-depth-switch"
              role="radiogroup"
              aria-label={words.depth_aria}
              onKeyDown={handleDepthKeyDown}
            >
              <span className="graph-depth-label" aria-hidden="true">
                <Waypoints size={14} /> {words.reach}
              </span>
              {[1, 2].map((value) => (
                <button
                  key={value}
                  data-depth={value}
                  role="radio"
                  aria-checked={depth === value}
                  tabIndex={depth === value ? 0 : -1}
                  className={depth === value ? "active" : ""}
                  onClick={() => replaceWorkspace({ depth: value as 1 | 2 })}
                >
                  {plural(words.hops, value)}
                </button>
              ))}
            </div>
          ) : null}

          {mode === "estate" ? (
            <button
              className={showUnconnected ? "topology-inline-toggle active" : "topology-inline-toggle"}
              aria-pressed={showUnconnected}
              aria-label={unconnectedLabel}
              title={unconnectedLabel}
              onClick={() => {
                replaceWorkspace({ showUnconnected: !showUnconnected });
                requestCamera(!showUnconnected && activeResourceGroup ? "all" : "core");
              }}
            >
              <Unplug size={15} />
              <span>{words.unconnected}</span>
            </button>
          ) : null}
          <button
            className="explore-focus"
            aria-label={focusMode ? words.tools.exit_focus : words.tools.focus_mode}
            title={focusMode ? words.tools.exit_focus : words.tools.focus_mode}
            onClick={() => setFocusMode(!focusMode)}
          >
            {focusMode ? <Minimize2 size={18} /> : <Maximize2 size={18} />}
          </button>
        </header>

        <div className="topology-tools" role="group" aria-label={words.tools.controls_aria}>
          <button
            className="topology-tool-button"
            aria-label={words.focus_core}
            data-tooltip={words.focus_core}
            onClick={() => requestCamera("core")}
          >
            <Crosshair size={16} />
          </button>
          <button
            className="topology-tool-button"
            aria-label={words.tools.fit_all_aria}
            data-tooltip={words.tools.fit_all}
            onClick={() => requestCamera("all")}
          >
            <Scan size={16} />
          </button>
          <i />
          <button
            className="topology-tool-button"
            aria-label={words.tools.zoom_out}
            data-tooltip={words.tools.zoom_out_tip}
            onClick={() => requestCamera("zoom-out")}
          >
            <Minus size={16} />
          </button>
          <span className="explore-zoom" ref={zoomReadout} />
          <button
            className="topology-tool-button"
            aria-label={words.tools.zoom_in}
            data-tooltip={words.tools.zoom_in_tip}
            onClick={() => requestCamera("zoom-in")}
          >
            <Plus size={16} />
          </button>
          <i />
          <button
            className="topology-tool-button"
            aria-label={
              motionReduced
                ? words.tools.motion_reduced_aria
                : motionEnabled
                  ? words.tools.motion_pause_aria
                  : words.tools.motion_play_aria
            }
            aria-pressed={motionEnabled && !motionReduced}
            data-tooltip={
              motionReduced
                ? words.tools.motion_reduced
                : motionEnabled
                  ? words.tools.motion_pause
                  : words.tools.motion_play
            }
            onClick={() => setMotionEnabled((current) => !current)}
            disabled={motionReduced}
          >
            {motionEnabled && !motionReduced ? <PauseCircle size={16} /> : <PlayCircle size={16} />}
          </button>
          {location.kind === "estate" && (
            <button
              className="topology-tool-button"
              aria-label={words.tools.reset_lanes}
              data-tooltip={expandedSubscriptions ? words.tools.reset_lanes : words.tools.lanes_default}
              onClick={() => replaceWorkspace({ expandedSubscriptions: undefined })}
              disabled={!expandedSubscriptions?.length}
            >
              <RotateCcw size={16} />
            </button>
          )}
          <button
            className="topology-tool-button"
            aria-label={words.tools.help_aria}
            data-tooltip={words.tools.help}
            onClick={() => setHelpOpen((current) => !current)}
            aria-expanded={helpOpen}
            aria-controls="topology-help-popover"
          >
            <CircleHelp size={16} />
          </button>
          {helpOpen ? (
            <div id="topology-help-popover" className="topology-help-popover" role="note">
              <strong>{words.tools.help_title}</strong>
              <span>{words.tools.help_body}</span>
            </div>
          ) : null}
        </div>
        {topologyError ? (
          <div className="topology-error-rail" role="alert" aria-live="assertive">
            <AlertTriangle size={16} />
            <span>
              <strong>{words.error_title}</strong> {topologyError.message}
              {topologyError.hasPrevious ? words.error_previous : ""}
            </span>
            <button onClick={() => setRetryNonce((value) => value + 1)}>{words.retry}</button>
            {topologyError.hasPrevious ? <button onClick={revertGraph}>{words.revert}</button> : null}
          </div>
        ) : null}

        {topology ? (
          <CytoscapeResourceGraph
            graph={topology}
            zoomReadout={zoomReadout}
            pinnedIndex={trace?.graph === topology ? trace?.index : undefined}
            estate={estate}
            theme={theme}
            selectedNodeId={selectedNodeId}
            expandedAggregateId={expandedAggregateId}
            motionEnabled={active && motionEnabled && !motionReduced}
            camera={camera}
            onActivate={activateGraphItem}
          />
        ) : topologyError ? (
          <EmptyState
            className="graph-empty-state"
            role="status"
            icon={<AlertTriangle size={24} />}
            title={words.no_map_title}
            detail={words.no_map_detail}
          />
        ) : (
          <EmptyState
            className="graph-empty-state"
            role="status"
            icon={<img src={RESOURCE_GROUP_ICON} alt="" />}
            title={words.building}
          />
        )}

        <footer className="topology-status-rail" aria-label={words.status_aria}>
          <div className="topology-counts" role="status">
            <Activity size={14} />
            {counts && countsCaption ? (
              <span>
                {fillNodes(words.drawn_caption, {
                  drawn: <strong>{counts.drawn}</strong>,
                  total: <strong>{counts.total}</strong>,
                  unit: graphUnit,
                })}
                {countsCaption.extras.map((extra) => (
                  <span key={extra.kind}>
                    {" "}
                    ·{" "}
                    {extra.emphasis ? (
                      <strong>
                        {extra.count} {words.counts[extra.kind]}
                      </strong>
                    ) : (
                      <>
                        {extra.count} {words.counts[extra.kind]}
                      </>
                    )}
                  </span>
                ))}
              </span>
            ) : (
              <span>{words.building_short}</span>
            )}
            <i />
            <span>
              <strong>{counts?.totalLinks ?? 0}</strong>{" "}
              {topology?.level === "estate" ? words.cross_group : ""}
              {plural(words.relationship, counts?.totalLinks ?? 0)}
              {words.drawn_as}
              <strong>{counts?.drawnLinks ?? 0}</strong> {plural(words.connector, counts?.drawnLinks ?? 0)}
            </span>
            {topologyStale ? <b className="topology-stale">{words.stale}</b> : null}
          </div>
          <button
            className="topology-legend-toggle"
            onClick={() => setLegendOpen((current) => !current)}
            aria-expanded={legendOpen}
            aria-controls="topology-kind-legend"
          >
            {words.legend} <ChevronDown size={13} />
          </button>
          <div
            id="topology-kind-legend"
            className={legendOpen ? "topology-kind-legend open" : "topology-kind-legend"}
            aria-label={words.legend_aria}
          >
            {ALL_KIND_CLASSES.map((kindClass) => {
              const active = !excludedClasses.includes(kindClass);
              const count = classCounts.get(kindClass);
              return mode === "neighbourhood" ? (
                <button
                  key={kindClass}
                  aria-pressed={active}
                  className={active ? "active" : ""}
                  onClick={() => toggleClass(kindClass)}
                >
                  <i style={{ background: kindClassColor(kindClass) }} />
                  {words.kind_classes[kindClass]}
                  {count !== undefined ? <b>{count}</b> : null}
                </button>
              ) : (
                <span key={kindClass}>
                  <i style={{ background: kindClassColor(kindClass) }} />
                  {words.kind_classes[kindClass]}
                  {count !== undefined ? <b>{count}</b> : null}
                </span>
              );
            })}
          </div>
        </footer>
      </section>
    </div>
  );
}
