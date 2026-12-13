import type { JSX } from "react";
import type { ArtifactDiff } from "@/app/model";
import { SeverityBadge } from "@/components/SeverityBadge";

export function ScanDiffCard({
  diff,
  state
}: {
  diff: ArtifactDiff | null;
  state: "idle" | "loading" | "ready";
}): JSX.Element {
  return (
    <section className="diff-card" aria-labelledby="diff-title">
      <header className="diff-head">
        <div>
          <p className="eyebrow">Rescan &amp; compare</p>
          <h3 id="diff-title">Changes since the previous scan</h3>
        </div>
        {diff ? (
          <p className="quiet-note">
            Previous scan {diff.previousScannedAt} · status {diff.statusBefore} → {diff.statusAfter}
          </p>
        ) : null}
      </header>

      {state === "loading" ? (
        <p className="quiet-note" role="status">
          Comparing with the previous scan…
        </p>
      ) : null}

      {state !== "loading" && !diff ? (
        <p className="quiet-note">
          The previous scan is no longer available, so no comparison is shown.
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
                <ul className="diff-list">
                  {diff.findingsAdded.map((finding) => (
                    <li key={`${finding.ruleId}:${finding.title}`}>
                      <SeverityBadge severity={finding.severity} />
                      <span>{finding.title}</span>
                    </li>
                  ))}
                </ul>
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
                <ul className="diff-list">
                  {diff.findingsResolved.map((finding) => (
                    <li key={`${finding.ruleId}:${finding.title}`}>
                      <SeverityBadge severity={finding.severity} />
                      <span>{finding.title}</span>
                    </li>
                  ))}
                </ul>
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
