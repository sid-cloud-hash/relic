import type { JSX } from "react";
import type { ArtifactDto, Severity } from "../../app/model";
import type { Callback } from "../../lib/callback";
import { countLabel } from "../../lib/format";

const SEVERITY_FILTERS: ReadonlyArray<{ value: Severity | "all"; label: string }> = [
  { value: "all", label: "All" },
  { value: "high", label: "High impact" },
  { value: "medium", label: "Medium impact" },
  { value: "low", label: "Low impact" },
  { value: "info", label: "Info" }
];

// Highest impact first.
const SEVERITY_SUMMARY: { level: Severity; summary: string }[] = [
  { level: "high", summary: "high impact" },
  { level: "medium", summary: "medium impact" },
  { level: "low", summary: "low impact" },
  { level: "info", summary: "info" }
];

export function ReportSummary({
  artifact,
  findingCount,
  counts
}: {
  artifact: ArtifactDto;
  findingCount: number;
  counts: Map<Severity, number>;
}): JSX.Element {
  return (
    <section className="report-summary" role="region" aria-label="Report summary">
      <div className="summary-lead">
        <p className="summary-count">{countLabel(findingCount, "finding", "findings")}</p>
        <p className="summary-meta">
          Evidence {artifact.evidence.length} · Dependencies {artifact.dependencies.length}
        </p>
      </div>
      {findingCount > 0 ? (
        <ul className="summary-severity" aria-label="Findings by impact">
          {SEVERITY_SUMMARY.filter(({ level }) => counts.has(level)).map(({ level, summary }) => (
            <li key={level}>
              {counts.get(level)} {summary}
            </li>
          ))}
        </ul>
      ) : null}
    </section>
  );
}

export function ReportFilters({
  query,
  severity,
  findingCount,
  onQueryChange,
  onSeverityChange
}: {
  query: string;
  severity: Severity | "all";
  findingCount: number;
  onQueryChange: Callback<[query: string]>;
  onSeverityChange: Callback<[severity: Severity | "all"]>;
}): JSX.Element {
  return (
    <div className="report-filters">
      <label className="vault-field report-search">
        <span>Search findings</span>
        <input
          type="search"
          value={query}
          placeholder="Search titles, summaries, and recommendations"
          onChange={(event) => { onQueryChange(event.target.value); }}
        />
      </label>
      <div className="severity-filter" role="group" aria-label="Impact filter">
        {SEVERITY_FILTERS.map((option) => (
          <button
            key={option.value}
            type="button"
            className="button button-quiet"
            aria-pressed={severity === option.value}
            onClick={() => { onSeverityChange(option.value); }}
          >
            {option.label}
          </button>
        ))}
      </div>
      <p className="filter-status" role="status">
        {countLabel(findingCount, "finding", "findings")}
      </p>
    </div>
  );
}
