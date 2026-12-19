import { GroupDirectory } from "./GroupDirectory";
import { useSubscriptionNames } from "../estate-lookups";
import { useEffect, useRef, useState } from "react";
import {
  Check,
  FileOutput,
  FilePenLine,
  FileText,
  FolderOpen,
  LoaderCircle,
  Network,
  Square,
  Table2,
} from "lucide-react";
import {
  cancelExport,
  chooseExportDirectory,
  exportSnapshot,
  getReportThemes,
  isTauri,
  openExportFolder,
  revealExportPath,
} from "../api";
import type {
  EstateSnapshot,
  ExportEvent,
  ExportResult,
  ReportThemes,
  Severity,
} from "../types";

import { SEVERITIES } from "../ordering";
import { errorMessage, fill, plural, sentenceCase } from "../format";
import { useLabels } from "../labels";
import { EXPORT_PRESETS, type ExportPresetId } from "./export-presets";
import { ThemeSpecimen } from "./ThemeSpecimen";

const DEFAULT_PRESET = EXPORT_PRESETS[0]!;

function PresetIcon({ id }: { id: ExportPresetId }) {
  if (id === "field-report") return <FileText size={18} />;
  if (id === "word-report") return <FilePenLine size={18} />;
  if (id === "data-workbook") return <Table2 size={18} />;
  return <Network size={18} />;
}

function relativeOutput(result: ExportResult, output: string) {
  const root = result.destination.replace(/[\\/]+$/, "");
  return output.startsWith(root)
    ? output.slice(root.length).replace(/^[\\/]/, "")
    : output;
}

export function ExportsView({ estate }: { estate: EstateSnapshot }) {
  const [presetId, setPresetId] = useState<ExportPresetId>("field-report");
  const [includeReference, setIncludeReference] = useState(false);
  const [subscriptionId, setSubscriptionId] = useState("");
  const [groupPicker, setGroupPicker] = useState(false);
  const subscriptions = useSubscriptionNames(estate);
  const [resourceGroup, setResourceGroup] = useState("");
  const [minSeverity, setMinSeverity] = useState<Severity | "">("");
  const [destination, setDestination] = useState("");
  const {
    common,
    desktop: { exports: words },
  } = useLabels();
  const [running, setRunning] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [message, setMessage] = useState<string>();
  const receipt = useRef<HTMLDivElement>(null);
  const [result, setResult] = useState<ExportResult>();
  const [error, setError] = useState<string>();
  useEffect(() => {
    if (result) receipt.current?.scrollIntoView?.({ block: "nearest" });
  }, [result]);
  const [themes, setThemes] = useState<ReportThemes>();
  const [themeName, setThemeName] = useState<string>();

  useEffect(() => {
    let current = true;
    getReportThemes(estate.id)
      .then((next) => {
        if (!current) return;
        setThemes(next);
        // Open on the configured theme; keep a choice already made.
        setThemeName(
          (chosen) =>
            chosen ??
            next.themes.find((theme) => theme.name === next.configured)?.name ??
            next.themes[0]?.name,
        );
      })
      // Without previews the export still uses the configured theme.
      .catch(() => {
        if (current) setThemes(undefined);
      });
    return () => {
      current = false;
    };
  }, [estate.id]);

  const preset =
    EXPORT_PRESETS.find((item) => item.id === presetId) ?? DEFAULT_PRESET;
  const copy = words.presets[preset.id];
  const printed = preset.formats.some(
    (format) => format === "pdf" || format === "docx",
  );
  const theme = themes?.themes.find((item) => item.name === themeName);
  const themeTitle = (item: { name: string; title: string }) =>
    item.title || sentenceCase(item.name);

  const severity = preset.exportKind === "reports" ? minSeverity : "";
  const scoped = Boolean(subscriptionId || resourceGroup || severity);

  function invalidateRun() {
    setResult(undefined);
    setError(undefined);
    setMessage(undefined);
  }

  function selectPreset(value: ExportPresetId) {
    setPresetId(value);
    invalidateRun();
  }

  function handleEvent(event: ExportEvent) {
    if (event.event === "phase") setMessage(event.data.message);
    if (event.event === "complete") {
      setMessage(plural(words.exported, event.data.outputCount));
    }
    if (event.event === "failed") setMessage(event.data.message);
  }

  async function chooseDestination() {
    const path = await chooseExportDirectory();
    if (path) {
      setDestination(path);
      setMessage(undefined);
      setResult(undefined);
      setError(undefined);
    }
    return path;
  }

  async function runExport() {
    if (running) return;
    const outputDirectory = destination || (await chooseDestination());
    if (!outputDirectory) return;
    setRunning(true);
    setResult(undefined);
    setError(undefined);
    setMessage(words.preparing);
    try {
      setStopping(false);
      const next = await exportSnapshot(
        {
          snapshotId: estate.id,
          destination: outputDirectory,
          exportKind: preset.exportKind,
          formats: preset.formats,
          diagramType: preset.diagramType,
          includeReference: printed && includeReference,
          subscriptionId: subscriptionId || null,
          resourceGroup: resourceGroup || null,
          minSeverity: severity || null,
          theme: printed && theme ? theme.name : null,
        },
        handleEvent,
      );
      setResult(next);
      if (next.cancelled) setMessage(words.cancelled);
    } catch (caught) {
      const detail = errorMessage(caught, words.failed);
      setError(detail);
      setMessage(words.incomplete);
    } finally {
      setRunning(false);
      setStopping(false);
    }
  }

  async function stopExport() {
    setStopping(true);
    try {
      await cancelExport();
    } catch (caught) {
      setError(errorMessage(caught, words.failed));
    }
  }

  return (
    <div className="exports-workspace">
      <h1 className="sr-only">{words.title}</h1>
      <div className="export-layout">
        <aside className="export-presets">
          <section
            className="export-section"
            aria-labelledby="export-deliverable-heading"
          >
            <header className="export-section-heading">
              <h2 id="export-deliverable-heading">{words.choose_title}</h2>
            </header>

            <fieldset className="export-deliverable-list" disabled={running}>
              <legend className="sr-only">{words.legend}</legend>
              {EXPORT_PRESETS.map((item) => {
                const selected = item.id === presetId;
                const itemCopy = words.presets[item.id];
                return (
                  <label
                    key={item.id}
                    className={
                      selected
                        ? "export-deliverable-row selected"
                        : "export-deliverable-row"
                    }
                  >
                    <input
                      type="radio"
                      name="export-deliverable"
                      value={item.id}
                      checked={selected}
                      onChange={() => selectPreset(item.id)}
                    />
                    <span
                      className="export-deliverable-icon"
                      aria-hidden="true"
                    >
                      <PresetIcon id={item.id} />
                    </span>
                    <span className="export-deliverable-copy">
                      <span>
                        <strong>{itemCopy.label}</strong>
                        <code>{item.extension}</code>
                      </span>
                      <small>{itemCopy.detail}</small>
                    </span>
                    <span className="export-choice" aria-hidden="true">
                      {selected ? <Check size={14} /> : null}
                    </span>
                  </label>
                );
              })}
            </fieldset>

            <p className="export-advanced-note">{words.advanced_note}</p>
          </section>
        </aside>
        <div className="export-composer">
          <section className="export-section">
            <div className="export-selection" key={presetId}>
              <h2>
                {copy.label} <code>{preset.extension}</code>
              </h2>
              <p>{copy.includes}</p>
            </div>
            {printed && (
              <label className="export-reference-option">
                <input
                  type="checkbox"
                  checked={includeReference}
                  disabled={running}
                  onChange={(event) => {
                    setIncludeReference(event.target.checked);
                    invalidateRun();
                  }}
                />
                <span>
                  <strong>{words.include_reference}</strong>
                  <small>{words.reference_detail}</small>
                </span>
              </label>
            )}
            {printed && themes && themes.themes.length > 0 ? (
              <fieldset className="export-style">
                <legend className="export-section-heading">
                  <h2>{words.theme_title}</h2>
                </legend>
                <p>{words.theme_detail}</p>
                <div
                  className="export-style-options"
                  role="radiogroup"
                  aria-label={words.theme_legend}
                >
                  {themes.themes.map((item) => {
                    const selected = item.name === themeName;
                    return (
                      <label
                        key={item.name}
                        className={
                          selected
                            ? "export-style-option selected"
                            : "export-style-option"
                        }
                      >
                        <input
                          type="radio"
                          name="export-style"
                          value={item.name}
                          checked={selected}
                          disabled={running}
                          onChange={() => {
                            setThemeName(item.name);
                            invalidateRun();
                          }}
                        />
                        <ThemeSpecimen theme={item} />
                        <span className="export-style-copy">
                          <span>
                            <strong>{themeTitle(item)}</strong>
                            {selected && <Check size={15} aria-hidden="true" />}
                            {item.name === themes.configured ? (
                              <small className="export-style-configured">
                                {words.theme_configured}
                              </small>
                            ) : null}
                          </span>
                          <small>{item.description}</small>
                        </span>
                      </label>
                    );
                  })}
                </div>
              </fieldset>
            ) : null}
            <fieldset className="export-scope">
              <legend className="export-section-heading">
                <h2>{words.scope_title}</h2>
              </legend>
              <p>{words.scope_note}</p>
              <div className="export-scope-fields">
                <label>
                  <span>{words.scope_subscription}</span>
                  <select
                    value={subscriptionId}
                    disabled={running}
                    onChange={(event) => {
                      setSubscriptionId(event.target.value);
                      setResourceGroup("");
                      invalidateRun();
                    }}
                  >
                    <option value="">{words.scope_any}</option>
                    {estate.subscriptions.map((subscription) => (
                      <option key={subscription.id} value={subscription.id}>
                        {subscription.displayName}
                      </option>
                    ))}
                  </select>
                </label>
                {estate.resourceGroups.length > 100 ? (
                  <div className="export-group-picker">
                    <span>{words.scope_resource_group}</span>
                    <div>
                      <button
                        type="button"
                        className="quiet-button"
                        aria-label={words.scope_resource_group}
                        aria-haspopup="dialog"
                        disabled={running}
                        onClick={() => setGroupPicker(true)}
                      >
                        {resourceGroup || words.scope_any}
                      </button>
                      {resourceGroup && (
                        <button
                          type="button"
                          className="text-link"
                          disabled={running}
                          onClick={() => {
                            setResourceGroup("");
                            invalidateRun();
                          }}
                        >
                          {words.scope_any}
                        </button>
                      )}
                    </div>
                    {groupPicker && (
                      <GroupDirectory
                        directory={{
                          title: words.scope_resource_group,
                          groups: estate.resourceGroups
                            .filter(
                              (g) =>
                                !subscriptionId ||
                                g.subscriptionId === subscriptionId,
                            )
                            .map((g) => ({
                              summary: {
                                ...g,
                                subscriptionName:
                                  subscriptions.get(g.subscriptionId) ??
                                  g.subscriptionId,
                              },
                            })),
                        }}
                        onClose={() => setGroupPicker(false)}
                        onSelect={({ summary }) => {
                          setResourceGroup(summary.name);
                          setGroupPicker(false);
                          invalidateRun();
                        }}
                      />
                    )}
                  </div>
                ) : (
                  <label>
                    <span>{words.scope_resource_group}</span>
                    <select
                      value={resourceGroup}
                      disabled={running}
                      onChange={(event) => {
                        setResourceGroup(event.target.value);
                        invalidateRun();
                      }}
                    >
                      <option value="">{words.scope_any}</option>
                      {estate.resourceGroups
                        .filter(
                          (group) =>
                            !subscriptionId ||
                            group.subscriptionId === subscriptionId,
                        )
                        .map((group) => (
                          <option
                            key={`${group.subscriptionId}/${group.name}`}
                            value={group.name}
                          >
                            {group.name}
                          </option>
                        ))}
                    </select>
                  </label>
                )}
                {preset.exportKind === "reports" ? (
                  <label>
                    <span>{words.scope_severity}</span>
                    <select
                      value={minSeverity}
                      disabled={running}
                      onChange={(event) => {
                        setMinSeverity(event.target.value as Severity | "");
                        invalidateRun();
                      }}
                    >
                      <option value="">{words.scope_any}</option>
                      {SEVERITIES.map((severity) => (
                        <option key={severity} value={severity}>
                          {fill(words.scope_severity_option, {
                            severity: common.severity[severity].label,
                          })}
                        </option>
                      ))}
                    </select>
                  </label>
                ) : null}
              </div>
            </fieldset>
            {scoped && (
              <button
                type="button"
                className="text-link export-reset"
                disabled={running}
                onClick={() => {
                  setSubscriptionId("");
                  setResourceGroup("");
                  setMinSeverity("");
                  invalidateRun();
                }}
              >
                {words.scope_reset}
              </button>
            )}
          </section>
        </div>

        <aside
          className="export-dispatch"
          aria-label={words.run_title}
          aria-live="polite"
        >
          <div className="export-run-details">
            <div className="export-dispatch-heading">
              <div>
                <h2>{words.run_title}</h2>
                {!isTauri && <p>{words.preview_note}</p>}
              </div>
            </div>

            <dl className="export-summary" aria-label={words.source_aria}>
              <div>
                <dt>{words.snapshot}</dt>
                <dd title={estate.id}>{estate.id.slice(0, 8)}</dd>
              </div>
              <div>
                <dt>{words.source}</dt>
                <dd>{fill(words.source_value, { status: estate.status })}</dd>
              </div>
              <div>
                <dt>{words.deliverable}</dt>
                <dd>
                  {copy.label}
                  {printed && includeReference && (
                    <small>{words.reference}</small>
                  )}
                </dd>
              </div>
              {printed && theme ? (
                <div>
                  <dt>{words.theme}</dt>
                  <dd>{themeTitle(theme)}</dd>
                </div>
              ) : null}
              <div>
                <dt>{words.format}</dt>
                <dd className="mono">{preset.extension}</dd>
              </div>
              <div>
                <dt>{words.access}</dt>
                <dd>{words.access_value}</dd>
              </div>
            </dl>
            <h3>{words.scope_title}</h3>
            <dl className="export-summary">
              <div>
                <dt>{words.scope_subscription}</dt>
                <dd>{subscriptions.get(subscriptionId) ?? words.scope_any}</dd>
              </div>
              <div>
                <dt>{words.scope_resource_group}</dt>
                <dd>{resourceGroup || words.scope_any}</dd>
              </div>
              {preset.exportKind === "reports" && (
                <div>
                  <dt>{words.scope_severity}</dt>
                  <dd>
                    {severity
                      ? common.severity[severity].label
                      : words.scope_any}
                  </dd>
                </div>
              )}
            </dl>
            <div className="export-destination">
              <span>{words.destination}</span>
              <code title={destination}>
                {destination || words.not_selected}
              </code>
              <button
                className="quiet-button"
                onClick={() => void chooseDestination()}
                disabled={running}
              >
                <FolderOpen size={15} />
                {words.choose_folder}
              </button>
            </div>

            {result && !result.cancelled ? (
              <div className="export-receipt" ref={receipt}>
                <strong>
                  <Check size={14} /> {words.complete}
                </strong>
                {isTauri ? (
                  <button
                    className="quiet-button"
                    onClick={() => void openExportFolder(result.destination)}
                  >
                    <FolderOpen size={14} />
                    {words.open_folder}
                  </button>
                ) : null}
                <ul>
                  {result.outputs.map((output) => (
                    <li key={output}>
                      <code title={output}>
                        {relativeOutput(result, output)}
                      </code>
                      {isTauri ? (
                        <button
                          className="text-link"
                          onClick={() => void revealExportPath(output)}
                        >
                          {words.reveal}
                        </button>
                      ) : null}
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}
          </div>
          <div className="export-actions">
            <button
              className="collect-button export-run-button"
              onClick={() => void runExport()}
              disabled={running}
            >
              {running ? (
                <LoaderCircle className="spin" size={16} />
              ) : (
                <FileOutput size={16} />
              )}
              {running
                ? words.generating
                : fill(isTauri ? words.run_action : words.preview_action, {
                    preset: copy.action,
                  })}
            </button>
            {running ? (
              <button
                className="quiet-button"
                onClick={() => void stopExport()}
                disabled={stopping}
              >
                <Square size={14} />
                {words.cancel}
              </button>
            ) : null}
            <p
              className={
                error ? "export-run-status error" : "export-run-status"
              }
            >
              {error ??
                message ??
                (destination ? words.ready : words.choose_directory)}
            </p>
          </div>
        </aside>
      </div>
    </div>
  );
}
