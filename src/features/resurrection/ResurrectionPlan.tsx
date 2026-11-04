import type { JSX, ReactNode } from "react";
import type { ClaimType, ResurrectionDto } from "@/app/model";
import { ClaimBadge } from "@/components/ClaimBadge";
import { DemoBadge } from "@/components/DemoBadge";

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
  demo = false,
  onBack
}: {
  resurrection: ResurrectionDto;
  demo?: boolean;
  onBack: () => void;
}): JSX.Element {
  return (
    <article className="resurrection-plan">
      <header className="plan-header">
        <div className="plan-header-meta">
          <p className="eyebrow">Resurrection plan</p>
          {demo ? <DemoBadge /> : null}
        </div>
        <h1>Resurrection</h1>
        <p className="plan-title">{resurrection.title}</p>
        <p className="plan-meta">
          <ClaimBadge claimType={resurrection.claimType} />
          <span>Confidence {resurrection.confidence.toFixed(2)}</span>
        </p>
        {resurrection.narrative !== resurrection.valueProposition ? (
          <p className="plan-narrative">{resurrection.narrative}</p>
        ) : null}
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
          <ul className="evidence-ids">
            {resurrection.evidenceIds.map((evidenceId) => (
              <li key={evidenceId}>Evidence id: {evidenceId}</li>
            ))}
          </ul>
        </PlanSection>
      </div>

      <footer className="plan-footer">
        <button type="button" className="button" onClick={onBack}>
          Back to report
        </button>
      </footer>
    </article>
  );
}
