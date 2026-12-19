import { SearchField } from "./workspace-controls";
import { useMemo, useRef, useState } from "react";
import {
  ArrowRight,
  ArrowUpRight,
  ChevronRight,
  MapPin,
  PanelLeftOpen,
  X,
} from "lucide-react";
import { resourceIcon } from "../azure-icons";
import { useEscapeKey, useResourceTypeMap } from "../estate-lookups";
import { fill } from "../format";
import { useLabels } from "../labels";
import { stableCompare } from "../ordering";
import type { DashboardDestination, EstateSnapshot } from "../types";
import { RegionMap } from "./RegionMap";
import {
  matchesRegion,
  regionDirectory,
  regionTypes,
  type RegionEntry,
} from "./region-model";
import { PagedItems } from "./progressive-list";

function percent(count: number, total: number) {
  return ((100 * count) / Math.max(1, total)).toLocaleString(undefined, {
    maximumFractionDigits: 1,
  });
}

function RegionInspector({
  region,
  catalogue,
  total,
  types,
  estate,
  onSelect,
  onOpen,
  onClose,
}: {
  region: RegionEntry;
  catalogue: RegionEntry[];
  total: number;
  types?: Map<string, number>;
  estate: EstateSnapshot;
  onSelect: (entry: RegionEntry) => void;
  onOpen: () => void;
  onClose: () => void;
}) {
  const {
    common,
    desktop: { regions: words, estate: inventory },
  } = useLabels();
  const { point, count } = region;
  const typeMap = useResourceTypeMap(estate);
  const ranked = useMemo(
    () =>
      [...(types ?? [])].sort(([a, n], [b, m]) => m - n || stableCompare(a, b)),
    [types],
  );
  const coordinates = fill(words.coordinate_format, {
    latitude: Math.abs(point.latitude).toFixed(2),
    ns: point.latitude >= 0 ? words.north : words.south,
    longitude: Math.abs(point.longitude).toFixed(2),
    ew: point.longitude >= 0 ? words.east : words.west,
  });
  const pair = catalogue.find(
    (other) =>
      point.pairedRegion &&
      [other.label, other.key].some(
        (name) => name.toLowerCase() === point.pairedRegion?.toLowerCase(),
      ),
  );
  return (
    <aside className="region-inspector" aria-label={words.detail_aria}>
      <header>
        <div>
          <span className="region-status" data-active={point.open}>
            {point.open ? words.status_open : words.status_announced}
          </span>
          <button
            className="region-dismiss"
            onClick={onClose}
            aria-label={words.close}
          >
            <X size={18} />
          </button>
        </div>
        <h2>{region.label}</h2>
        <p>
          <MapPin size={14} />
          {point.physicalLocation} · {point.geography}
        </p>
      </header>
      <section className="region-amount">
        <h3>{words.column_resources}</h3>
        <strong>{count.toLocaleString()}</strong>
        {!!count && (
          <span>
            {fill(words.regional_share, { percent: percent(count, total) })}
          </span>
        )}
        {!!count && region.storedName !== null && (
          <button className="region-jump" onClick={onOpen}>
            {words.open_resources}
            <ArrowRight size={16} />
          </button>
        )}
      </section>
      <section>
        <h3>{words.inspect}</h3>
        <dl>
          <div>
            <dt>{words.programmatic_name}</dt>
            <dd>
              <code>{region.key}</code>
            </dd>
          </div>
          <div>
            <dt>{words.coordinates}</dt>
            <dd>{coordinates}</dd>
          </div>
          <div>
            <dt>{words.availability_zones}</dt>
            <dd>
              {point.availabilityZones
                ? words.zones_available
                : words.zones_unavailable}
            </dd>
          </div>
          <div>
            <dt>{words.paired_region}</dt>
            <dd>
              {pair ? (
                <button
                  className="region-pair"
                  onClick={() => onSelect(pair)}
                  title={fill(words.paired_link, { name: pair.label })}
                >
                  {pair.label} <ChevronRight size={14} />
                </button>
              ) : (
                (point.pairedRegion ?? common.verdict.none)
              )}
            </dd>
          </div>
          <div>
            <dt>{words.opened}</dt>
            <dd>{point.yearOpened ?? common.verdict.none}</dd>
          </div>
          <div className="region-residency">
            <dt>{words.data_residency}</dt>
            <dd>{point.dataResidency ?? common.verdict.none}</dd>
          </div>
        </dl>
      </section>
      {!!ranked.length && (
        <section>
          <h3>
            {inventory.types}
            <span>{ranked.length.toLocaleString()}</span>
          </h3>
          {ranked.slice(0, 4).map(([kind, n]) => {
            const type = typeMap.get(kind);
            return (
              <div key={kind} className="region-kind">
                <img src={resourceIcon(type)} alt="" />
                <span title={type?.displayName ?? kind}>
                  {type?.displayName ?? kind}
                </span>
                <b>{n.toLocaleString()}</b>
              </div>
            );
          })}
          {ranked.length > 4 && (
            <div className="region-kind rest">
              <span>{words.remaining}</span>
              <b>
                {ranked
                  .slice(4)
                  .reduce((sum, [, n]) => sum + n, 0)
                  .toLocaleString()}
              </b>
            </div>
          )}
        </section>
      )}
    </aside>
  );
}

export function RegionsView({
  estate,
  onOpenResults,
}: {
  estate: EstateSnapshot;
  onOpenResults: (destination: DashboardDestination) => void;
}) {
  const {
    desktop: { regions: words, overview },
  } = useLabels();
  const { catalogue, active, unplaced, total } = useMemo(
    () => regionDirectory(estate, overview.location_not_stored),
    [estate, overview.location_not_stored],
  );
  const types = useMemo(
    () => regionTypes(estate.resources),
    [estate.resources],
  );
  const [selectedKey, setSelectedKey] = useState<string>();
  const selected =
    catalogue.find((entry) => entry.key === selectedKey) ?? catalogue[0];
  const [focusNonce, setFocusNonce] = useState(0);
  const [hover, setHover] = useState<string>();
  const [drawer, setDrawer] = useState<"directory" | "detail">();
  const [search, setSearch] = useState("");
  const directory = useRef<HTMLDivElement>(null);
  const query = search.trim().toLowerCase();
  const matching = catalogue.filter((entry) => matchesRegion(entry, query));
  const other = matching.filter((entry) => !entry.count);
  const inUse = matching.filter((entry) => entry.count);
  const outside = unplaced.filter((item) =>
    [item.name, item.label].some((name) => name.toLowerCase().includes(query)),
  );
  useEscapeKey(!!drawer, () => setDrawer(undefined));

  function select(entry: RegionEntry) {
    setSelectedKey(entry.key);
    setFocusNonce((n) => n + 1);
    setHover(undefined);
    if (drawer === "directory") setDrawer(undefined);
  }
  function chooseOnMap(entry: RegionEntry) {
    if (!matchesRegion(entry, query)) setSearch("");
    select(entry);
    requestAnimationFrame(() => {
      directory.current
        ?.querySelector('[aria-pressed="true"]')
        ?.scrollIntoView?.({ block: "nearest" });
    });
  }
  function open(name: string, label: string) {
    onOpenResults({ view: "estate", label, filter: { location: name } });
  }
  function regionRow(entry: RegionEntry) {
    const used = entry.count > 0;
    return (
      <div
        key={entry.key}
        className="region-entry"
        data-used={used}
        data-hover={hover === entry.key}
        onMouseEnter={() => setHover(entry.key)}
        onMouseLeave={() => setHover(undefined)}
      >
        <button
          className="region-select"
          onClick={() => select(entry)}
          aria-pressed={selected?.key === entry.key}
          aria-label={fill(words.show_region, { name: entry.label })}
        >
          <i />
          <span>
            <strong>{entry.label}</strong>
            <small>
              {entry.point.physicalLocation} · {entry.point.geography}
            </small>
          </span>
          {used && (
            <span className="region-weight">
              <strong>{entry.count.toLocaleString()}</strong>
              <small>
                {fill(words.share, { percent: percent(entry.count, total) })}
              </small>
            </span>
          )}
          {used && (
            <span className="region-meter">
              <i style={{ width: (100 * entry.count) / total + "%" }} />
            </span>
          )}
        </button>
        {used && entry.storedName !== null && (
          <button
            className="regions-open"
            aria-label={fill(words.open_region, { name: entry.label })}
            title={fill(words.open_region, { name: entry.label })}
            onClick={() => open(entry.storedName ?? entry.key, entry.label)}
          >
            <ArrowUpRight size={16} />
          </button>
        )}
      </div>
    );
  }
  return (
    <div className="regions-workspace" data-drawer={drawer}>
      <button
        className="region-directory-open"
        aria-label={words.directory}
        onClick={() => setDrawer("directory")}
      >
        <PanelLeftOpen size={18} />
      </button>
      {drawer && (
        <button
          className="region-scrim"
          aria-label={words.close}
          onClick={() => setDrawer(undefined)}
        />
      )}
      <aside className="region-directory" aria-label={words.directory}>
        <h1 className="sr-only">{words.title}</h1>
        <div className="rail-tools">
          <SearchField placeholder={words.search} value={search} onChange={setSearch} />
          <button
            className="region-dismiss"
            aria-label={words.close}
            onClick={() => setDrawer(undefined)}
          >
            <X size={18} />
          </button>
        </div>
        <p className="region-caption">{fill(words.description, { active: active.length, total: catalogue.length })}</p>
        <div className="region-list" ref={directory} key={query}>
          {!!inUse.length && (
            <>
              <h3>
                {words.active}
                <span>{inUse.length}</span>
              </h3>
              {inUse.map(regionRow)}
            </>
          )}
          {!active.length && !query && (
            <div className="region-message">
              <strong>{words.empty_title}</strong>
              <p>{words.empty_detail}</p>
            </div>
          )}
          {!!outside.length && (
            <>
              <h3>
                {words.unmapped}
                <span>{outside.length}</span>
              </h3>
              <PagedItems items={outside} size={12}>
                {(item) => (
                  <button
                    key={item.name}
                    className="region-outside"
                    onClick={() => open(item.name, item.label)}
                  >
                    {item.label}
                    <b>{item.count.toLocaleString()}</b>
                    <ArrowUpRight size={15} />
                  </button>
                )}
              </PagedItems>
            </>
          )}
          {!!other.length && (
            <>
              <h3>
                {words.other}
                <span>{other.length}</span>
              </h3>
              {other.map(regionRow)}
            </>
          )}
          {!matching.length && !outside.length && !!query && (
            <p className="region-message">{words.no_matches}</p>
          )}
        </div>
      </aside>
      <div className="region-field">
        <RegionMap
          regions={catalogue}
          selected={selected}
          onSelect={chooseOnMap}
          focusNonce={focusNonce}
          hover={hover}
          onHover={setHover}
        />
        <div className="region-strip">
          <div className="region-key">
            <span>
              <i />
              {words.legend_active}
            </span>
            <span>
              <i />
              {words.legend_quiet}
            </span>
          </div>
          <span className="region-total">
            {words.mapped}
            <b>{total.toLocaleString()}</b>
          </span>
          {selected && (
            <button className="region-peek" onClick={() => setDrawer("detail")}>
              <MapPin size={16} />
              <strong>{selected.label}</strong>
              {words.inspect}
              <ChevronRight size={15} />
            </button>
          )}
        </div>
      </div>
      {selected && (
        <RegionInspector
          key={selected.key}
          estate={estate}
          region={selected}
          catalogue={catalogue}
          types={types.get(selected.key.toLowerCase())}
          total={total}
          onSelect={chooseOnMap}
          onClose={() => setDrawer(undefined)}
          onOpen={() =>
            open(selected.storedName ?? selected.key, selected.label)
          }
        />
      )}
    </div>
  );
}
