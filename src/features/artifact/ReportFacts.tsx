import { useMemo, type JSX } from "react";
import type { ArtifactDto } from "../../app/model";
import { DemoBadge } from "../../components/DemoBadge";
import { StatusBadge } from "../../components/StatusBadge";
import { countLabel, formatDate } from "../../lib/format";

export function ReportIdentity({
  artifact,
  scannedLabel
}: {
  artifact: ArtifactDto;
  scannedLabel: string;
}): JSX.Element {
  return (
    <>
      <dl className="identity-grid">
        <div>
          <dt>Project</dt>
          <dd>{artifact.sourceName}</dd>
        </div>
        <div>
          <dt>{scannedLabel}</dt>
          <dd>
            <time dateTime={artifact.scannedAt}>{formatDate(artifact.scannedAt)}</time>
          </dd>
        </div>
        <div>
          <dt>Status</dt>
          <dd>
            <StatusBadge status={artifact.status} />
          </dd>
        </div>
      </dl>
      {artifact.demo ? (
        <p className="demo-line">
          <DemoBadge />
          <span>Built-in example data. No folder was scanned.</span>
        </p>
      ) : null}
    </>
  );
}

export function ScanAnatomy({ artifact }: { artifact: ArtifactDto }): JSX.Element {
  const categoryCounts = useMemo(
    () =>
      artifact.evidence.reduce<Record<string, number>>((accumulator, item) => {
        accumulator[item.category] = (accumulator[item.category] ?? 0) + 1;
        return accumulator;
      }, {}),
    [artifact.evidence]
  );
  const categories = Object.entries(categoryCounts).sort(([left], [right]) =>
    left.localeCompare(right)
  );

  return (
    <>
      {artifact.status === "empty" ? (
        <p className="quiet-note">No files were found in the selected folder.</p>
      ) : null}
      {artifact.status === "partial" ? (
        <p className="quiet-note">
          Some files were skipped: a scan limit was reached, or a file couldn’t be read.
        </p>
      ) : null}
      <ul className="anatomy-counts">
        <li>{countLabel(artifact.evidence.length, "evidence item", "evidence items")}</li>
        <li>{countLabel(artifact.capabilities.length, "feature found", "features found")}</li>
        <li>{countLabel(artifact.opportunities.length, "product idea", "product ideas")}</li>
      </ul>
      <h3>Evidence by category</h3>
      <ul className="category-counts">
        {categories.map(([category, count]) => (
          <li key={category}>
            {category}: {count}
          </li>
        ))}
      </ul>
    </>
  );
}

export function ScanLimits(): JSX.Element {
  return (
    <ul className="limits-list">
      <li>Your code is never run, so runtime behaviour is not verified.</li>
      <li>Tests are not run, and coverage is not measured.</li>
      <li>
        No vulnerability database is queried. A dependency is never called vulnerable because
        it is old or loosely pinned.
      </li>
      <li>
        Possible credentials are redacted before saving and are never checked with a provider.
      </li>
      <li>Pattern matches point to code worth reviewing, not confirmed exploits.</li>
      <li>No code leaves this PC, and no external service is contacted.</li>
    </ul>
  );
}
