import { memo, useState, type ReactElement } from "react";
import type { EvidenceDto, FindingDto } from "../../app/model";
import { ClaimBadge } from "../../components/ClaimBadge";
import { EvidenceList } from "../../components/EvidenceList";
import { SeverityBadge } from "../../components/SeverityBadge";
import { FINDING_PAGE_SIZE } from "./reportModel";

export const FindingCard = memo(function FindingCard({
  finding,
  evidenceById
}: {
  finding: FindingDto;
  evidenceById: Map<string, EvidenceDto>;
}): ReactElement {
  return (
    <article className="claim-card" data-severity={finding.severity}>
      <header className="claim-card-header">
        <h3>{finding.title}</h3>
        <span className="badge-row">
          <SeverityBadge severity={finding.severity} />
          <ClaimBadge claimType={finding.claimType} />
        </span>
      </header>
      <p>{finding.summary}</p>
      {finding.recommendation ? (
        <p className="finding-recommendation">
          <span className="finding-label">Recommended next step:</span> {finding.recommendation}
        </p>
      ) : null}
      <EvidenceList evidenceIds={finding.evidenceIds} evidenceById={evidenceById} />
    </article>
  );
});

export function FindingSection({
  title,
  findings,
  evidenceById,
  emptyNote
}: {
  title: string;
  findings: FindingDto[];
  evidenceById: Map<string, EvidenceDto>;
  emptyNote?: string;
}): ReactElement | null {
  const [limit, setLimit] = useState(FINDING_PAGE_SIZE);

  if (findings.length === 0) {
    return emptyNote ? <p className="quiet-note">{emptyNote}</p> : null;
  }

  const visible = findings.slice(0, limit);

  return (
    <>
      <div className="claim-grid" aria-label={`${title} findings`}>
        {visible.map((finding) => (
          <FindingCard key={finding.id} finding={finding} evidenceById={evidenceById} />
        ))}
      </div>
      {findings.length > limit ? (
        <button
          type="button"
          className="button button-quiet"
          onClick={() => { setLimit((current) => current + FINDING_PAGE_SIZE); }}
        >
          Show more findings ({findings.length - limit} remaining)
        </button>
      ) : null}
    </>
  );
}
