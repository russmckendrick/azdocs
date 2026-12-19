import { SegmentedControl } from "./workspace-controls";
import { useMemo, useState } from "react";
import {
  ArrowUpRight,
  ChevronDown,
  ListFilter,
  ShieldAlert,
} from "lucide-react";
import type { AppBootstrap, EstateSnapshot } from "../types";
import { fill, plural } from "../format";
import { useLabels } from "../labels";
import { buildAtlas, type AtlasGroup, type AtlasLayer } from "./atlas-model";
import { AtlasScene } from "./AtlasScene";
import type { dashboardData } from "./dashboard-model";

import { GroupDirectory, type Directory } from "./GroupDirectory";

export function EstateAtlas({
  estate,
  bootstrap,
  data,
  subscriptionId,
  onScope,
  onRegions,
  onGroup,
  onInspect,
  delta,
  details,
  onDetails,
}: {
  estate: EstateSnapshot;
  bootstrap: AppBootstrap;
  data: ReturnType<typeof dashboardData>;
  subscriptionId: string;
  onScope: (id: string) => void;
  onRegions: () => void;
  onGroup: (group: AtlasGroup, layer: AtlasLayer) => void;
  onInspect: (
    kind: "resources" | "relationships" | "tags" | "high" | "findings",
  ) => void;
  delta?: { text: string; description: string };
  details: boolean;
  onDetails: () => void;
}) {
  const { overview: words, nav } = useLabels().desktop;
  const { atlas: a, dashboard: d } = words;
  const [layer, setLayer] = useState<AtlasLayer>("resources");
  const [directory, setDirectory] = useState<Directory<AtlasGroup>>();
  const model = useMemo(
    () => buildAtlas(estate, subscriptionId),
    [estate, subscriptionId],
  );
  const tenant =
    bootstrap.tenants.find((t) => t.tenantId === estate.tenantId)?.name ||
    estate.tenantId;
  const scope = estate.subscriptions.find(
    (s) => s.id === subscriptionId,
  )?.displayName;
  const aggregated = model.islands.some(
    (island) => island.resources > island.blocks.length,
  );
  const legend =
    layer === "tags"
      ? aggregated
        ? a.aggregate_missing
        : a.missing
      : aggregated
        ? a.aggregate_marker
        : a.marker;
  const layers = {
    resources: words.resources,
    findings: nav.findings,
    tags: a.tags,
  };
  function select(group: AtlasGroup) {
    setDirectory(undefined);
    onGroup(group, layer);
  }
  return (
    <section className="estate-atlas" aria-label={a.name}>
      <div className="atlas-field">
        <div className="atlas-info">
          <div className="atlas-mast">
            <span className="atlas-eyebrow">{a.eyebrow}</span>
            <h1 title={tenant}>{tenant}</h1>
            <div className="atlas-scope">
              <label>
                <span>
                  {scope ??
                    plural(a.subscriptions, estate.subscriptions.length)}
                </span>
                <ChevronDown size={13} />
                <select
                  aria-label={d.scope}
                  value={subscriptionId}
                  onChange={(e) => onScope(e.target.value)}
                >
                  <option value="">{d.all_subscriptions}</option>
                  {estate.subscriptions.map((s) => (
                    <option key={s.id} value={s.id}>
                      {s.displayName}
                    </option>
                  ))}
                </select>
              </label>
              <span>·</span>
              <button title={d.all_regions} onClick={onRegions}>
                {plural(a.regions, data.locations.filter((l) => l.name).length)}
              </button>
            </div>
            <button
              className="atlas-browse"
              aria-haspopup="dialog"
              onClick={() =>
                setDirectory({
                  groups: model.groups,
                  title: words.resource_groups,
                })
              }
            >
              <ListFilter size={15} />
              {plural(d.groups_context, data.groups, {
                count: data.groups.toLocaleString(),
              })}
            </button>
          </div>
          <div className="atlas-vitals">
            <button
              aria-haspopup="dialog"
              onClick={() => onInspect("resources")}
            >
              {delta && <span title={delta.description}>{delta.text}</span>}
              <b>{data.resources.length.toLocaleString()}</b>
              {words.resources}
            </button>
            <button
              aria-haspopup="dialog"
              onClick={() => onInspect("relationships")}
            >
              <b>{data.edges.length.toLocaleString()}</b>
              {words.relationships}
            </button>
            <button
              aria-haspopup="dialog"
              title={fill(d.tags_context, {
                tagged: data.tagged.length,
                total: data.resources.length,
              })}
              onClick={() => onInspect("tags")}
            >
              <b>{data.percent}%</b>
              {words.tag_coverage}
            </button>
          </div>
        </div>
        <div className="atlas-stage">
          <AtlasScene
            key={subscriptionId}
            model={model}
            layer={layer}
            onIsland={(island, title) => {
              if (model.mode === "group") select(island.groups[0]);
              else setDirectory({ groups: island.groups, title });
            }}
          />
        </div>
        <div className="atlas-legend" title={aggregated ? a.blocks : undefined}>
          {model.mode !== "group" && (
            <span>{model.mode === "risk" ? a.by_risk : a.by_subscription}</span>
          )}
          <span>
            <i className={layer === "tags" ? "atlas-missing" : "atlas-high"} />
            {legend}
          </span>
        </div>
      </div>
      <div className="atlas-bottom">
        <span className="atlas-eyebrow">{a.layer}</span>
        <SegmentedControl
          className="atlas-layers"
          label={a.layer}
          value={layer}
          onChange={setLayer}
          options={(["resources", "findings", "tags"] as const).map(
            (value) => ({
              value,
              label: layers[value],
            }),
          )}
        />
        <button
          className="atlas-details"
          onClick={onDetails}
          aria-expanded={details}
        >
          {a.details}
          <ChevronDown size={15} />
        </button>
        <button
          className="atlas-critical"
          data-high={data.severity.high > 0}
          aria-haspopup="dialog"
          onClick={() => onInspect(data.severity.high ? "high" : "findings")}
        >
          <ShieldAlert size={17} />
          {data.severity.high
            ? fill(d.high_context, {
                count: data.severity.high.toLocaleString(),
              })
            : plural(a.findings, data.findings.length)}
          <ArrowUpRight size={15} />
        </button>
      </div>
      {directory && (
        <GroupDirectory
          directory={directory}
          onClose={() => setDirectory(undefined)}
          onSelect={select}
        />
      )}
    </section>
  );
}
