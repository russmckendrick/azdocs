import { useMemo } from "react";
import { MapPin, X } from "lucide-react";
import { resourceIcon } from "../azure-icons";
import { displayLocation } from "../azure-values";
import { useResourceTypeMap } from "../estate-lookups";
import { fill } from "../format";
import { useLabels } from "../labels";
import type { EstateSnapshot, Resource } from "../types";
import { PagedItems } from "./progressive-list";

function ranked(resources: Resource[], key: "location" | "azureType") {
  const counts = new Map<string, number>();
  for (const resource of resources) {
    const value = resource[key] ?? "";
    counts.set(value, (counts.get(value) ?? 0) + 1);
  }
  return [...counts].sort(([a, n], [b, m]) => m - n || a.localeCompare(b));
}

export function EstateBreakdown({
  estate,
  resources,
  typeFilter,
  locationFilter,
  onType,
  onLocation,
  onClose,
}: {
  estate: EstateSnapshot;
  resources: Resource[];
  typeFilter: string;
  locationFilter: string;
  onType: (value: string) => void;
  onLocation: (value: string) => void;
  onClose: () => void;
}) {
  const {
    desktop: { estate: words, overview },
  } = useLabels();
  const types = useResourceTypeMap(estate);
  const byType = useMemo(() => ranked(resources, "azureType"), [resources]);
  const byLocation = useMemo(() => ranked(resources, "location"), [resources]);
  const tagged = useMemo(
    () => resources.filter((r) => Object.keys(r.tags ?? {}).length > 0).length,
    [resources],
  );
  const percent = resources.length
    ? Math.round((tagged / resources.length) * 100)
    : 0;
  return (
    <aside className="estate-breakdown" aria-label={words.breakdown}>
      <header>
        <h2>{words.breakdown}</h2>
        <button aria-label={words.hide_breakdown} onClick={onClose}>
          <X size={16} />
        </button>
      </header>
      {!resources.length ? (
        <p className="muted-copy">{words.empty_title}</p>
      ) : (
        <>
          <section className="estate-coverage">
            <h3>{overview.tag_coverage}</h3>
            <div className="estate-donut">
              <svg viewBox="0 0 100 100" aria-hidden="true">
                <circle cx="50" cy="50" r="44" />
                <circle
                  cx="50"
                  cy="50"
                  r="44"
                  pathLength="100"
                  strokeDasharray={percent + " 100"}
                />
              </svg>
              <b>{percent}%</b>
            </div>
            <dl>
              <dt>{words.tagged}</dt>
              <dd>{tagged.toLocaleString()}</dd>
              <dt>{words.untagged}</dt>
              <dd>{(resources.length - tagged).toLocaleString()}</dd>
            </dl>
          </section>
          <section>
            <h3>
              {words.types}
              <small>{byType.length.toLocaleString()}</small>
            </h3>
            <PagedItems items={byType} size={6} key={typeFilter}>
              {([kind, count]) => {
                const type = types.get(kind);
                const name = type?.displayName ?? kind;
                return (
                  <button
                    key={kind}
                    className="estate-type"
                    aria-pressed={typeFilter === kind}
                    onClick={() => onType(typeFilter === kind ? "" : kind)}
                    title={fill(words.filter_type, { type: name })}
                  >
                    <img src={resourceIcon(type)} alt="" />
                    <span>{name}</span>
                    <b>{count.toLocaleString()}</b>
                  </button>
                );
              }}
            </PagedItems>
          </section>
          <section>
            <h3>
              {words.locations}
              <small>{byLocation.length.toLocaleString()}</small>
            </h3>
            <PagedItems items={byLocation} size={5} key={locationFilter}>
              {([key, count]) => {
                const name = displayLocation(
                  estate.azureMetadata,
                  key,
                  words.location_not_stored,
                );
                return (
                  <button
                    key={key}
                    className="estate-region"
                    disabled={!key}
                    aria-pressed={!!key && locationFilter === key}
                    title={
                      key
                        ? fill(words.filter_location, { location: name })
                        : name
                    }
                    onClick={() =>
                      onLocation(locationFilter === key ? "" : key)
                    }
                  >
                    <MapPin size={14} />
                    <span>{name}</span>
                    <b>{count.toLocaleString()}</b>
                    <i>
                      <i
                        style={{
                          width: (count / resources.length) * 100 + "%",
                        }}
                      />
                    </i>
                  </button>
                );
              }}
            </PagedItems>
          </section>
        </>
      )}
    </aside>
  );
}
