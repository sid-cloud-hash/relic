import type { JSX } from "react";
import type {
  ArtifactDto,
  CapabilityDto,
  EvidenceDto,
  FindingDto,
  OpportunityDto
} from "@/app/model";
import { ClaimBadge } from "@/components/ClaimBadge";
import { DemoBadge } from "@/components/DemoBadge";
import { EvidenceList } from "@/components/EvidenceList";

function FindingCard({
  finding,
  evidence
}: {
  finding: FindingDto;
  evidence: EvidenceDto[];
}): JSX.Element {
  return (
    <article className="claim-card">
      <header className="claim-card-header">
        <h3>{finding.title}</h3>
        <ClaimBadge claimType={finding.claimType} />
      </header>
      <p>{finding.summary}</p>
      <EvidenceList evidenceIds={finding.evidenceIds} evidence={evidence} />
    </article>
  );
}

function CapabilityCard({
  capability,
  evidence
}: {
  capability: CapabilityDto;
  evidence: EvidenceDto[];
}): JSX.Element {
  return (
    <article className="claim-card">
      <header className="claim-card-header">
        <h3>{capability.name}</h3>
        <ClaimBadge claimType={capability.claimType} />
      </header>
      <p>{capability.description}</p>
      <EvidenceList evidenceIds={capability.evidenceIds} evidence={evidence} />
    </article>
  );
}

function OpportunityCard({
  opportunity,
  evidence,
  onSelectOpportunity
}: {
  opportunity: OpportunityDto;
  evidence: EvidenceDto[];
  onSelectOpportunity: (opportunityId: string) => void;
}): JSX.Element {
  return (
    <article className="claim-card opportunity-card">
      <header className="claim-card-header">
        <h3>{opportunity.title}</h3>
        <ClaimBadge claimType={opportunity.claimType} />
      </header>
      <p>{opportunity.rationale}</p>
      <EvidenceList evidenceIds={opportunity.evidenceIds} evidence={evidence} />
      <button
        type="button"
        className="button button-primary"
        onClick={() => onSelectOpportunity(opportunity.id)}
      >
        Open resurrection
      </button>
    </article>
  );
}

function dormancyFindings(findings: FindingDto[]): FindingDto[] {
  const titled = findings.filter((finding) => finding.title === "Signs of dormancy");
  if (titled.length > 0) {
    return titled;
  }
  return findings.filter(
    (finding) =>
      finding.claimType === "InferredInsight" && finding.title !== "Detected technology stack"
  );
}

export function ArtifactReport({
  artifact,
  onSelectOpportunity
}: {
  artifact: ArtifactDto;
  onSelectOpportunity: (opportunityId: string) => void;
}): JSX.Element {
  const dormancy = dormancyFindings(artifact.findings);
  const dormancyIds = new Set(dormancy.map((finding) => finding.id));
  const signals = artifact.findings.filter((finding) => !dormancyIds.has(finding.id));

  const categoryCounts = artifact.evidence.reduce<Record<string, number>>((counts, item) => {
    counts[item.category] = (counts[item.category] ?? 0) + 1;
    return counts;
  }, {});
  const categories = Object.entries(categoryCounts).sort(([left], [right]) =>
    left.localeCompare(right)
  );

  return (
    <div className="report-layout">
      <div className="report-main">
        <header className="report-header">
          <p className="eyebrow">Artifact report</p>
          <h1>Evidence from {artifact.sourceName}</h1>
          <p className="quiet-note">
            Every conclusion carries a claim type and a link back to its evidence.
          </p>
        </header>

        <section className="report-section" aria-labelledby="report-identity">
          <h2 id="report-identity">Identity</h2>
          <dl className="identity-grid">
            <div>
              <dt>Source</dt>
              <dd>{artifact.sourceName}</dd>
            </div>
            <div>
              <dt>{artifact.demo ? "Generated" : "Scanned"}</dt>
              <dd>{artifact.scannedAt}</dd>
            </div>
            <div>
              <dt>Status</dt>
              <dd>{artifact.status}</dd>
            </div>
          </dl>
          {artifact.demo ? (
            <p className="demo-line">
              <DemoBadge />
              <span>Structured demonstration data. No folder was scanned.</span>
            </p>
          ) : null}
        </section>

        <section className="report-section" aria-labelledby="report-anatomy">
          <h2 id="report-anatomy">Anatomy</h2>
          {artifact.status === "empty" ? (
            <p className="quiet-note">No files were found in the selected folder.</p>
          ) : null}
          <ul className="anatomy-counts">
            <li>
              {artifact.evidence.length}{" "}
              {artifact.evidence.length === 1 ? "evidence item" : "evidence items"}
            </li>
            <li>
              {artifact.capabilities.length} recovered{" "}
              {artifact.capabilities.length === 1 ? "capability" : "capabilities"}
            </li>
            <li>
              {artifact.opportunities.length}{" "}
              {artifact.opportunities.length === 1 ? "opportunity" : "opportunities"}
            </li>
          </ul>
          <h3>Evidence categories</h3>
          <ul className="category-counts">
            {categories.map(([category, count]) => (
              <li key={category}>
                {category}: {count}
              </li>
            ))}
          </ul>
        </section>

        <section className="report-section" aria-labelledby="report-capabilities">
          <h2 id="report-capabilities">Recovered Capabilities</h2>
          {artifact.capabilities.length === 0 ? (
            <p className="quiet-note">No reusable capabilities were recovered.</p>
          ) : (
            <div className="claim-grid">
              {artifact.capabilities.map((capability) => (
                <CapabilityCard
                  key={capability.id}
                  capability={capability}
                  evidence={artifact.evidence}
                />
              ))}
            </div>
          )}
        </section>

        <section className="report-section" aria-labelledby="report-dormancy">
          <h2 id="report-dormancy">Dormancy</h2>
          {dormancy.length === 0 ? (
            <p className="quiet-note">No dormancy signals recovered.</p>
          ) : (
            <div className="claim-grid">
              {dormancy.map((finding) => (
                <FindingCard key={finding.id} finding={finding} evidence={artifact.evidence} />
              ))}
            </div>
          )}
        </section>

        <section className="report-section" aria-labelledby="report-signals">
          <h2 id="report-signals">Signals</h2>
          {signals.length === 0 ? (
            <p className="quiet-note">No additional signals were recovered.</p>
          ) : (
            <div className="claim-grid">
              {signals.map((finding) => (
                <FindingCard key={finding.id} finding={finding} evidence={artifact.evidence} />
              ))}
            </div>
          )}
        </section>

        <section className="report-section" aria-labelledby="report-opportunities">
          <h2 id="report-opportunities">Opportunities</h2>
          {artifact.opportunities.length === 0 ? (
            <p className="quiet-note">No opportunities were projected from this artifact.</p>
          ) : (
            <div className="claim-grid">
              {artifact.opportunities.map((opportunity) => (
                <OpportunityCard
                  key={opportunity.id}
                  opportunity={opportunity}
                  evidence={artifact.evidence}
                  onSelectOpportunity={onSelectOpportunity}
                />
              ))}
            </div>
          )}
        </section>
      </div>

      <aside className="report-sidebar" aria-label="Artifact summary">
        {artifact.demo ? <DemoBadge /> : null}
        <p className="sidebar-label">Specimen</p>
        <p className="sidebar-name">{artifact.sourceName}</p>
        <dl className="sidebar-facts">
          <div>
            <dt>{artifact.demo ? "Generated" : "Scanned"}</dt>
            <dd>{artifact.scannedAt}</dd>
          </div>
          <div>
            <dt>Status</dt>
            <dd>{artifact.status}</dd>
          </div>
          <div>
            <dt>Evidence</dt>
            <dd>{artifact.evidence.length}</dd>
          </div>
          <div>
            <dt>Claims</dt>
            <dd>
              {artifact.findings.length +
                artifact.capabilities.length +
                artifact.opportunities.length}
            </dd>
          </div>
        </dl>
        <p className="quiet-note">
          Evidence rows show only relative paths, observations, confidence, and rule IDs.
        </p>
      </aside>
    </div>
  );
}
