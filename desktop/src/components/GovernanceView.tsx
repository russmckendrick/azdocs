import { useMemo, useState } from "react";
import { ArrowUpRight, ChevronRight, SearchX } from "lucide-react";
import type { DashboardDestination, EstateSnapshot } from "../types";
import { fill, fillNodes } from "../format";
import { useLabels } from "../labels";
import { stableCompare } from "../ordering";
import { resourceIcon, RESOURCE_GROUP_ICON } from "../azure-icons";
import { useResourceTypeMap, useSubscriptionNames } from "../estate-lookups";
import { PagedItems } from "./progressive-list";
import { ReviewRing } from "./ReviewRing";
import { SearchField } from "./workspace-controls";
import { useEstatePage } from "./use-estate-page";
import { EmptyState } from "./view-chrome";

type TagScope = "all" | "tagged" | "untagged";

export function GovernanceView({
  estate,
  requiredTags,
  onOpenResults,
  onOpenResource,
}: {
  estate: EstateSnapshot;
  requiredTags: string[];
  onOpenResults: (destination: DashboardDestination) => void;
  onOpenResource: (id: string) => void;
}) {
  const { governance, tagCoverage, resources } = estate;
  const {
    common,
    desktop: { governance: words, estate: inventory },
  } = useLabels();
  const columns = common.columns;
  const types = useResourceTypeMap(estate);
  const subscriptions = useSubscriptionNames(estate);
  const [query, setQuery] = useState("");
  const [scope, setScope] = useState<TagScope>("all");
  const counts = {
    all: resources.length,
    tagged: tagCoverage.tagged,
    untagged: tagCoverage.untagged,
  };
  const governanceFindings = useMemo(
    () => estate.findings.filter((f) => f.category === "governance").length,
    [estate.findings],
  );

  // These are the actual stored values. Only the snapshot's analysis supplies compliance verdicts.
  const rows = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return resources
      .filter((resource) => {
        if (
          scope !== "all" &&
          !!Object.keys(resource.tags ?? {}).length !== (scope === "tagged")
        )
          return false;
        return (
          !needle ||
          [
            resource.name,
            resource.resourceGroup,
            subscriptions.get(resource.subscriptionId),
            JSON.stringify(resource.tags ?? {}),
          ].some((field) => field?.toLowerCase().includes(needle))
        );
      })
      .sort(
        (a, b) => stableCompare(a.name, b.name) || stableCompare(a.id, b.id),
      );
  }, [resources, scope, query, subscriptions]);
  const page = useEstatePage(rows);

  return (
    <div className="governance-workspace review-workspace">
      <h1 className="sr-only">{words.title}</h1>
      <aside className="review-rail" aria-label={columns.coverage}>
        <ReviewRing
          value={`${tagCoverage.percent}%`}
          label={columns.tag_coverage}
          slices={[
            { count: tagCoverage.tagged, colour: "var(--az-governance)" },
            { count: tagCoverage.untagged, colour: "var(--az-border-strong)" },
          ]}
        />
        <section role="group" aria-label={columns.tag_coverage}>
          {(["all", "tagged", "untagged"] as const).map((key) => (
            <button
              key={key}
              className="review-option"
              data-scope={key}
              aria-pressed={key === scope}
              onClick={() => setScope(scope === key ? "all" : key)}
            >
              {key !== "all" && <i />}
              {inventory[key]}
              <b>{counts[key].toLocaleString()}</b>
            </button>
          ))}
        </section>
        <section>
          <h2>
            {common.governance.coverage_by_key}
            <b title={columns.distinct_keys}>{governance.distinctKeys}</b>
          </h2>
          {governance.topKeys.map((entry) => (
            <CoverageRow
              key={entry.key}
              name={entry.key}
              percent={entry.percent}
              onClick={() =>
                onOpenResults({
                  view: "estate",
                  label: entry.key,
                  filter: {
                    resourceIds: resources
                      .filter((r) => Object.hasOwn(r.tags ?? {}, entry.key))
                      .map((r) => r.id),
                  },
                })
              }
            />
          ))}
          <p>
            {governance.topKeys.length
              ? fill(words.key_caption, { tagged: tagCoverage.tagged })
              : common.governance.no_tags}
          </p>
          {governance.topKeysTotal > governance.topKeys.length && (
            <p>
              {fill(common.governance.top_keys_note, {
                shown: governance.topKeys.length,
                total: governance.topKeysTotal,
              })}
            </p>
          )}
        </section>
        <section>
          <h2>{common.governance.coverage_by_subscription}</h2>
          <PagedItems items={governance.subscriptions}>
            {(entry) => (
              <CoverageRow
                key={entry.subscriptionId}
                name={entry.displayName}
                percent={entry.percent}
                healthy={entry.healthy}
                onClick={() =>
                  onOpenResults({
                    view: "estate",
                    label: entry.displayName,
                    filter: { subscriptionId: entry.subscriptionId },
                  })
                }
              />
            )}
          </PagedItems>
          <p>{words.subscription_caption}</p>
        </section>
      </aside>

      <section className="tag-register" aria-label={words.tag_register}>
        <div className="review-tools">
          <SearchField
            value={query}
            onChange={setQuery}
            placeholder={words.search}
          />
          <strong>
            {fill(inventory.of_total, {
              count: rows.length.toLocaleString(),
              total: resources.length.toLocaleString(),
            })}
          </strong>
        </div>
        <div className="tag-columns">
          <span>{columns.resource}</span>
          <span>{columns.resource_group}</span>
          <span>{columns.tags}</span>
        </div>
        <div
          className="tag-rows"
          key={JSON.stringify([scope, query, page.start])}
        >
          {page.visible.map((resource) => {
            const type = types.get(resource.azureType);
            const tags = Object.entries(resource.tags ?? {}).sort(([a], [b]) =>
              stableCompare(a, b),
            );
            return (
              <button
                className="tag-entry"
                key={resource.id}
                onClick={() => onOpenResource(resource.id)}
              >
                <span className="tag-identity">
                  <img src={resourceIcon(type)} alt="" />
                  <span>
                    <strong>{resource.name}</strong>
                    <small>{type?.displayName ?? resource.azureType}</small>
                  </span>
                </span>
                <span>
                  {resource.resourceGroup ?? common.subscription_scope}
                  <small>
                    {subscriptions.get(resource.subscriptionId) ??
                      resource.subscriptionId}
                  </small>
                </span>
                <span className="tag-values">
                  {tags.length ? (
                    tags.map(([key, value]) => (
                      <span key={key} className="tag-chip">
                        <b>{key}</b>
                        {typeof value === "string"
                          ? value
                          : JSON.stringify(value)}
                      </span>
                    ))
                  ) : (
                    <small>{inventory.untagged}</small>
                  )}
                </span>
                <ChevronRight size={15} aria-hidden="true" />
              </button>
            );
          })}
          {!rows.length && (
            <EmptyState
              className="no-findings"
              icon={<SearchX size={24} />}
              title={words.no_results}
            />
          )}
        </div>
        {page.controls}
      </section>

      <aside className="review-inspector governance-inspector">
        <section>
          <h3>{words.required}</h3>
          {requiredTags.length
            ? fillNodes(words.required_tags_from, {
                tags: (
                  <span className="tag-values">
                    {requiredTags.map((tag) => (
                      <span className="tag-chip" key={tag}>
                        {tag}
                      </span>
                    ))}
                  </span>
                ),
              })
            : words.not_enforced}
        </section>
        <section>
          <h3>{words.gaps}</h3>
          <div className="governance-count">
            <strong>{governance.nonCompliant.toLocaleString()}</strong>
            {columns.non_compliant}
          </div>
          {governance.worstGroups.map((group) => (
            <div
              key={group.subscriptionName + "/" + group.name}
              className="tag-gap"
            >
              <button
                className="text-link"
                onClick={() =>
                  onOpenResults({
                    view: "findings",
                    label: fill(words.open_group_findings, {
                      group: group.name,
                    }),
                    filter: {
                      category: "governance",
                      resourceGroup: group.name.toLowerCase(),
                      subscriptionId: estate.subscriptions.find(
                        (s) => s.displayName === group.subscriptionName,
                      )?.id,
                    },
                  })
                }
              >
                <img src={RESOURCE_GROUP_ICON} alt="" />
                {group.name}
                <ArrowUpRight size={14} />
              </button>
              <small>{group.subscriptionName}</small>
              <dl>
                <div>
                  <dt>{columns.non_compliant}</dt>
                  <dd className={group.flagged ? "flagged" : undefined}>
                    {group.nonCompliant} / {group.resources}
                  </dd>
                </div>
              </dl>
              <div className="tag-values" aria-label={columns.missed_tags}>
                {group.missedTags.map((tag) => (
                  <span key={tag} className="tag-chip missing">
                    {tag}
                  </span>
                ))}
              </div>
            </div>
          ))}
          <p>
            {governance.worstGroups.length
              ? fillNodes(words.worst_caption, {
                  audit: <code>missing_required_tags</code>,
                })
              : words.all_clear}
          </p>
          {governance.worstGroupsTotal > governance.worstGroups.length && (
            <p>
              {fill(common.governance.worst_groups_note, {
                shown: governance.worstGroups.length,
                total: governance.worstGroupsTotal,
              })}
            </p>
          )}
        </section>
        <section>
          <button
            className="review-option"
            onClick={() =>
              onOpenResults({
                view: "findings",
                label: words.governance_findings,
                filter: { category: "governance" },
              })
            }
          >
            {words.governance_findings}
            <b>{governanceFindings.toLocaleString()}</b>
            <ArrowUpRight size={16} />
          </button>
        </section>
      </aside>
    </div>
  );
}

function CoverageRow({
  name,
  percent,
  healthy,
  onClick,
}: {
  name: string;
  percent: number;
  healthy?: boolean;
  onClick: () => void;
}) {
  return (
    <button className="meter-row" onClick={onClick}>
      <span className={healthy === undefined ? "mono" : undefined} title={name}>
        {name}
      </span>
      <b>{percent}%</b>
      <ArrowUpRight size={14} />
      <span className="meter" data-healthy={healthy}>
        <span style={{ width: `${percent}%` }} />
      </span>
    </button>
  );
}
