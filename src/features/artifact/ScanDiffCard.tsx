import type { JSX } from "react";
import type { ArtifactDiff, ArtifactSummaryDto, DiffFinding } from "../../app/model";
import { PagedList } from "../../components/PagedList";
import { SeverityBadge } from "../../components/SeverityBadge";
import { StatusBadge } from "../../components/StatusBadge";
import { formatDate } from "../../lib/format";

type ScanStatus = ArtifactSummaryDto["status"];

function ScanStatusText({ status }: { status: string }): JSX.Element {
  return status === "complete" || status === "partial" || status === "empty" ? (
    <StatusBadge status={status as ScanStatus} />
  ) : (
    <span>{status}</span>
  );
}

function renderDiffFinding(finding: DiffFinding): JSX.Element {
  return (
    <li key={`${finding.ruleId}:${finding.title}`}>
      <SeverityBadge severity={finding.severity} />
      <span>{finding.title}</span>
    </li>
  );
}

export function ScanDiffCard({
  diff,
  state
}: {
  diff: ArtifactDiff | null;
  state: "idle" | "loading" | "ready" | "error";
}): JSX.Element {
  return (
    <section className="diff-card" aria-labelledby="diff-title">
      <header className="diff-head">
        <div>
          <p className="eyebrow">Compared with previous scan</p>
          <h3 id="diff-title">Changes since the previous scan</h3>
        </div>
        {diff ? (
          <p className="quiet-note diff-meta">
            Previous scan{" "}
            <time dateTime={diff.previousScannedAt}>{formatDate(diff.previousScannedAt)}</time> ·
            status <ScanStatusText status={diff.statusBefore} /> →{" "}
            <ScanStatusText status={diff.statusAfter} />
          </p>
        ) : null}
      </header>

      {state === "loading" ? (
        <p className="quiet-note" role="status">
          Comparing with the previous scan…
        </p>
      ) : null}

      {state === "error" ? (
        <p className="quiet-note" role="status">
          The comparison couldn’t be loaded.
        </p>
      ) : null}

      {state === "ready" && !diff ? (
        <p className="quiet-note">
          The previous scan is no longer saved, so no comparison is shown.
        </p>
      ) : null}

      {diff ? (
        <div className="diff-grid">
          <div className="diff-metrics">
            <dl>
              <div>
                <dt>Findings added</dt>
                <dd>{diff.findingsAdded.length}</dd>
              </div>
              <div>
                <dt>Findings resolved</dt>
                <dd>{diff.findingsResolved.length}</dd>
              </div>
              <div>
                <dt>Evidence</dt>
                <dd>
                  {diff.evidenceBefore} → {diff.evidenceAfter}
                </dd>
              </div>
              <div>
                <dt>Dependencies</dt>
                <dd>
                  +{diff.dependenciesAdded.length} / −{diff.dependenciesRemoved.length}
                </dd>
              </div>
            </dl>
          </div>

          <div className="diff-columns">
            <div>
              <h4>Added</h4>
              {diff.findingsAdded.length === 0 ? (
                <p className="quiet-note">No new findings.</p>
              ) : (
                <PagedList
                  className="diff-list"
                  noun="findings"
                  items={diff.findingsAdded}
                  renderItem={renderDiffFinding}
                />
              )}
              {diff.dependenciesAdded.length > 0 ? (
                <p className="diff-deps">Dependencies: {diff.dependenciesAdded.join(", ")}</p>
              ) : null}
            </div>

            <div>
              <h4>Resolved</h4>
              {diff.findingsResolved.length === 0 ? (
                <p className="quiet-note">No findings were resolved.</p>
              ) : (
                <PagedList
                  className="diff-list"
                  noun="findings"
                  items={diff.findingsResolved}
                  renderItem={renderDiffFinding}
                />
              )}
              {diff.dependenciesRemoved.length > 0 ? (
                <p className="diff-deps">Removed: {diff.dependenciesRemoved.join(", ")}</p>
              ) : null}
            </div>
          </div>

          {diff.profileChanges.length > 0 ? (
            <div className="diff-profile">
              <h4>Measurement changes</h4>
              <ul>
                {diff.profileChanges.map((metric) => (
                  <li key={metric.label}>
                    <span>{metric.label}</span>
                    <span>
                      {metric.before} → {metric.after}
                    </span>
                  </li>
                ))}
              </ul>
            </div>
          ) : null}
        </div>
      ) : null}
    </section>
  );
}
