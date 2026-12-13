import { useMemo, type JSX, type ReactNode } from "react";
import type { ClaimType, EvidenceDto, ResurrectionDto } from "../../app/model";
import { ClaimBadge } from "../../components/ClaimBadge";
import { DemoBadge } from "../../components/DemoBadge";
import { PagedList } from "../../components/PagedList";
import { buildEvidenceIndex, evidenceLocation } from "../../lib/evidence";

function PlanSection({
  title,
  claimType,
  children
}: {
  title: string;
  claimType?: ClaimType;
  children: ReactNode;
}): JSX.Element {
  return (
    <section className="plan-section">
      <div className="plan-section-heading">
        <h2>{title}</h2>
        {claimType ? <ClaimBadge claimType={claimType} /> : null}
      </div>
      {children}
    </section>
  );
}

export function ResurrectionPlan({
  resurrection,
  evidence,
  demo = false,
  onBack,
  onPrevious,
  onNext,
  previousLabel,
  nextLabel
}: {
  resurrection: ResurrectionDto;
  evidence: EvidenceDto[];
  demo?: boolean;
  onBack: () => void;
  onPrevious?: () => void;
  onNext?: () => void;
  previousLabel?: string;
  nextLabel?: string;
}): JSX.Element {
  const evidenceById = useMemo(() => buildEvidenceIndex(evidence), [evidence]);

  return (
    <article className="resurrection-plan">
      <header className="plan-header">
        <div className="plan-header-meta">
          <p className="eyebrow">Product idea plan (experimental)</p>
          {demo ? <DemoBadge /> : null}
        </div>
        <h1>{resurrection.title}</h1>
        <p className="plan-meta">
          <ClaimBadge claimType={resurrection.claimType} />
          <span>Confidence {resurrection.confidence.toFixed(2)}</span>
        </p>
      </header>

      <div className="plan-sections">
        <PlanSection title="Product Concept">
          <p>{resurrection.productConcept}</p>
        </PlanSection>

        <PlanSection title="Target Customer">
          <p>{resurrection.targetCustomer}</p>
        </PlanSection>

        <PlanSection title="Problem Statement">
          <p>{resurrection.problemStatement}</p>
        </PlanSection>

        <PlanSection title="Value Proposition">
          <p>{resurrection.valueProposition}</p>
        </PlanSection>

        <PlanSection title="Existing Assets">
          <ul className="plain-list">
            {resurrection.existingAssets.map((asset) => (
              <li key={asset}>{asset}</li>
            ))}
          </ul>
        </PlanSection>

        <PlanSection title="Missing Pieces">
          <ul className="plain-list">
            {resurrection.missingPieces.map((piece) => (
              <li key={piece}>{piece}</li>
            ))}
          </ul>
        </PlanSection>

        <PlanSection title="MVP Scope" claimType="Recommendation">
          <ul className="plain-list">
            {resurrection.mvpScope.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </PlanSection>

        <PlanSection title="Technical Roadmap">
          <ol className="plain-list">
            {resurrection.technicalRoadmap.map((step) => (
              <li key={step}>{step}</li>
            ))}
          </ol>
        </PlanSection>

        <PlanSection title="Validation Experiment" claimType="Recommendation">
          <p>{resurrection.validationExperiment}</p>
        </PlanSection>

        <PlanSection title="Assumptions and Uncertainty">
          <div className="plan-split">
            <div>
              <h3>Assumptions</h3>
              <ul className="plain-list">
                {resurrection.assumptions.map((assumption) => (
                  <li key={assumption}>{assumption}</li>
                ))}
              </ul>
            </div>
            <div>
              <h3>Uncertainty</h3>
              <ul className="plain-list">
                {resurrection.uncertainty.map((item) => (
                  <li key={item}>{item}</li>
                ))}
              </ul>
            </div>
          </div>
        </PlanSection>

        <PlanSection title="Evidence Trail">
          <p className="quiet-note">
            Every section above is traceable to these evidence items.
          </p>
          <PagedList
            className="plan-evidence-list"
            noun="evidence"
            items={resurrection.evidenceIds}
            renderItem={(evidenceId) => {
              const item = evidenceById.get(evidenceId);
              if (!item) {
                return (
                  <li key={evidenceId} className="evidence-missing">
                    Evidence unavailable
                  </li>
                );
              }
              return (
                <li key={evidenceId}>
                  <span className="evidence-path">{evidenceLocation(item)}</span>
                  <span className="plan-evidence-observation">{item.observation}</span>
                </li>
              );
            }}
          />
        </PlanSection>
      </div>

      <footer className="plan-footer">
        <button type="button" className="button" onClick={onBack}>
          Back to report
        </button>
        {onPrevious ? (
          <button
            type="button"
            className="button"
            onClick={onPrevious}
            title={previousLabel}
          >
            Previous plan
          </button>
        ) : null}
        {onNext ? (
          <button type="button" className="button" onClick={onNext} title={nextLabel}>
            Next plan
          </button>
        ) : null}
      </footer>
    </article>
  );
}
