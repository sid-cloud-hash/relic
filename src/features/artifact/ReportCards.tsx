import type { JSX } from "react";
import type { CapabilityDto, EvidenceDto, OpportunityDto, ProfileDto } from "../../app/model";
import { ClaimBadge } from "../../components/ClaimBadge";
import { EvidenceList } from "../../components/EvidenceList";
import type { Callback } from "../../lib/callback";

export function CapabilityCard({
  capability,
  evidenceById
}: {
  capability: CapabilityDto;
  evidenceById: Map<string, EvidenceDto>;
}): JSX.Element {
  return (
    <article className="claim-card">
      <header className="claim-card-header">
        <h3>{capability.name}</h3>
        <ClaimBadge claimType={capability.claimType} />
      </header>
      <p>{capability.description}</p>
      <EvidenceList evidenceIds={capability.evidenceIds} evidenceById={evidenceById} />
    </article>
  );
}

export function OpportunityCard({
  opportunity,
  evidenceById,
  onSelectOpportunity
}: {
  opportunity: OpportunityDto;
  evidenceById: Map<string, EvidenceDto>;
  onSelectOpportunity: Callback<[opportunityId: string]>;
}): JSX.Element {
  return (
    <article className="claim-card opportunity-card">
      <header className="claim-card-header">
        <h3>{opportunity.title}</h3>
        <ClaimBadge claimType={opportunity.claimType} />
      </header>
      <p>{opportunity.rationale}</p>
      <EvidenceList evidenceIds={opportunity.evidenceIds} evidenceById={evidenceById} />
      <button
        type="button"
        className="button button-primary"
        onClick={() => { onSelectOpportunity(opportunity.id); }}
      >
        View plan
      </button>
    </article>
  );
}

export function ProfileGrid({ profile }: { profile: ProfileDto }): JSX.Element {
  return (
    <dl className="identity-grid profile-grid">
      <div>
        <dt>Primary language</dt>
        <dd>{profile.primaryLanguage || "Not determined"}</dd>
      </div>
      <div>
        <dt>Languages</dt>
        <dd>{profile.languages}</dd>
      </div>
      <div>
        <dt>Code files</dt>
        <dd>{profile.codeFiles}</dd>
      </div>
      <div>
        <dt>Test files</dt>
        <dd>{profile.testFiles}</dd>
      </div>
      <div>
        <dt>Documentation files</dt>
        <dd>{profile.documentationFiles}</dd>
      </div>
      <div>
        <dt>Config files</dt>
        <dd>{profile.configFiles}</dd>
      </div>
      <div>
        <dt>Manifests</dt>
        <dd>{profile.manifestFiles}</dd>
      </div>
      <div>
        <dt>Entry points</dt>
        <dd>{profile.entryPoints}</dd>
      </div>
      <div>
        <dt>Measured lines</dt>
        <dd>{profile.totalLines}</dd>
      </div>
      <div>
        <dt>Test file ratio</dt>
        <dd>{(profile.testRatio * 100).toFixed(0)}%</dd>
      </div>
      <div>
        <dt>Generated files</dt>
        <dd>{profile.generatedFiles}</dd>
      </div>
      <div>
        <dt>Partially read files</dt>
        <dd>{profile.truncatedFiles}</dd>
      </div>
    </dl>
  );
}
