import type { JSX } from "react";
import type { ArtifactDto, ArtifactDiff, ClaimType, FindingDto, Severity } from "../../app/model";
import { ClaimBadge } from "../../components/ClaimBadge";
import { SeverityBadge } from "../../components/SeverityBadge";
import type { ExecutiveBrief } from "../../lib/resurrection";
import { ScanDiffCard } from "./ScanDiffCard";
import type { Callback } from "../../lib/callback";

export type CopyState = "idle" | "copied" | "error";

export function sectionForRule(ruleId: string): string {
  if (ruleId.startsWith("dependency.")) {
    return "report-dependencies";
  }
  if (ruleId === "finding.tests-missing" || ruleId === "finding.test-ratio") {
    return "report-testing";
  }
  if (ruleId === "finding.documentation") {
    return "report-debt";
  }
  if (ruleId === "finding.risk-pattern" || ruleId === "finding.secret") {
    return "report-security";
  }
  if (ruleId === "finding.dormancy") {
    return "report-dormancy";
  }
  if (
    ruleId === "stack.manifest" ||
    ruleId === "finding.architecture" ||
    ruleId === "finding.technology-stack" ||
    ruleId === "finding.layer-separation" ||
    ruleId === "finding.api-surface" ||
    ruleId === "finding.build-system"
  ) {
    return "report-architecture";
  }
  return "report-recommendations";
}

function blockerSection(finding: FindingDto): string {
  return sectionForRule(finding.ruleId);
}

function ReadinessDial({ score, label, tone }: { score: number; label: string; tone: string }): JSX.Element {
  return (
    <div className="readiness" data-tone={tone}>
      <p className="readiness-score" aria-label={`Health score ${score} out of 100`}>
        {score}
        <span>/100</span>
      </p>
      <p className="readiness-label">{label}</p>
      <div
        className="readiness-meter"
        role="img"
        aria-label={`Health score meter at ${score} percent`}
      >
        <span style={{ width: `${score}%` }} />
      </div>
    </div>
  );
}

function severitySummary(findings: FindingDto[]): string {
  const counts = new Map<Severity, number>();
  for (const finding of findings) {
    counts.set(finding.severity, (counts.get(finding.severity) ?? 0) + 1);
  }
  return ["high", "medium", "low", "info"]
    .filter((severity) => (counts.get(severity as Severity) ?? 0) > 0)
    .map((severity) =>
      severity === "info"
        ? `${counts.get("info")} info`
        : `${counts.get(severity as Severity)} ${severity} impact`
    )
    .join(" · ");
}

export function ResurrectionOverview({
  artifact,
  brief,
  diff,
  diffState,
  onJump,
  copyState,
  onCopySpec
}: {
  artifact: ArtifactDto;
  brief: ExecutiveBrief;
  diff: ArtifactDiff | null;
  diffState: "idle" | "loading" | "ready" | "error";
  onJump: Callback<[sectionId: string]>;
  copyState: CopyState;
  onCopySpec: () => void;
}): JSX.Element {
  const totalEvidencePaths = new Set(
    brief.runbook.flatMap((step) => step.evidencePaths)
  );

  return (
    <section className="overview" aria-labelledby="overview-title">
      <header className="overview-head">
        <div className="overview-title-block">
          <p className="eyebrow">Summary</p>
          <h2 id="overview-title">
            {brief.readiness.tone === "strong"
              ? "Solid base: a few items to tidy."
              : brief.readiness.tone === "fair"
                ? "Fixable: work through the plan below before you ship."
                : "Not ready to ship: fix the items below first."}
          </h2>
          <p className="quiet-note">
            Based on {artifact.findings.length} findings, {artifact.dependencies.length}{" "}
            dependencies and {artifact.evidence.length} evidence rows. No code was run.
          </p>
        </div>
        <ReadinessDial
          score={brief.readiness.score}
          label={brief.readiness.label}
          tone={brief.readiness.tone}
        />
      </header>

      <div className="overview-grid">
        <article className="overview-card" aria-labelledby="overview-stack-title">
          <h3 id="overview-stack-title">Detected stack</h3>
          {brief.stack.length > 0 ? (
            <ul className="stack-chips">
              {brief.stack.map((item) => (
                <li key={item}>{item}</li>
              ))}
            </ul>
          ) : (
            <p className="quiet-note">No stack was detected from manifests.</p>
          )}
          <dl className="overview-facts">
            <div>
              <dt>Entry points</dt>
              <dd>{brief.entryPoints}</dd>
            </div>
            <div>
              <dt>Test files</dt>
              <dd>{artifact.profile?.testFiles ?? 0}</dd>
            </div>
            <div>
              <dt>Docs</dt>
              <dd>{artifact.profile?.documentationFiles ?? 0}</dd>
            </div>
            <div>
              <dt>Evidence paths</dt>
              <dd>{totalEvidencePaths.size}</dd>
            </div>
          </dl>
        </article>

        <article className="overview-card overview-blockers" aria-labelledby="overview-blockers-title">
          <h3 id="overview-blockers-title">Top issues</h3>
          {brief.blockers.length > 0 ? (
            <ol>
              {brief.blockers.map((finding) => (
                <li key={finding.id}>
                  <div className="blocker-head">
                    <SeverityBadge severity={finding.severity} />
                    <span>{finding.title}</span>
                  </div>
                  <p>{finding.recommendation || finding.summary}</p>
                  <button
                    type="button"
                    className="button button-quiet"
                    onClick={() => { onJump(blockerSection(finding)); }}
                  >
                    Show in report
                  </button>
                </li>
              ))}
            </ol>
          ) : (
            <p className="quiet-note">No urgent issues found.</p>
          )}
        </article>

        <article className="overview-card" aria-labelledby="overview-signals-title">
          <h3 id="overview-signals-title">Health signals</h3>
          <ul className="signal-list">
            {brief.readiness.signals.map((signal) => (
              <li key={signal.label} data-ok={signal.ok ? "true" : "false"}>
                <span className="signal-mark" aria-hidden="true">
                  {signal.ok ? "OK" : "GAP"}
                </span>
                <span>
                  <strong>{signal.label}</strong>
                  <span className="signal-detail">{signal.detail}</span>
                </span>
              </li>
            ))}
          </ul>
        </article>
      </div>

      <section className="runbook" aria-labelledby="runbook-title">
        <div className="runbook-head">
          <div>
            <h3 id="runbook-title">Fix-it plan</h3>
            <p className="quiet-note">
              Ordered by impact: findings first, then test, documentation and dependency gaps.
            </p>
          </div>
          <div className="runbook-actions">
            <button type="button" className="button button-primary" onClick={onCopySpec}>
              Copy as SPEC.md / AI prompt
            </button>
            {copyState !== "idle" ? (
              <span className="copy-status" role="status" aria-live="polite">
                {copyState === "copied" ? "Copied to clipboard." : "Clipboard unavailable."}
              </span>
            ) : null}
          </div>
        </div>
        <ol className="runbook-list">
          {brief.runbook.map((step, index) => (
            <li key={step.id}>
              <span className="runbook-marker" aria-hidden="true">
                {index + 1}
              </span>
              <div className="runbook-body">
                <div className="runbook-title">
                  <strong>{step.title}</strong>
                  <SeverityBadge severity={step.severity} />
                </div>
                <p>{step.detail}</p>
                {step.evidencePaths.length > 0 ? (
                  <p className="runbook-paths">
                    Evidence: {step.evidencePaths.join(", ")}
                  </p>
                ) : null}
              </div>
            </li>
          ))}
        </ol>
      </section>

      {artifact.hasPreviousScan ? (
        <ScanDiffCard diff={diff} state={diffState} />
      ) : null}

      <div className="overview-foot">
        <p className="quiet-note">
          <ClaimBadge claimType={"Recommendation" as ClaimType} /> The health score and fix-it plan
          come from reading files, not from running the app, so they can’t prove it works.
        </p>
        <p className="quiet-note">{severitySummary(artifact.findings)}</p>
      </div>
    </section>
  );
}
