import type { JSX } from "react";
import { ResurrectionPlan } from "../features/resurrection/ResurrectionPlan";
import type { Callback } from "../lib/callback";
import type { ArtifactDto } from "./model";

export function ResurrectionView({
  artifact,
  opportunityId,
  onOpenPlan,
  onBackToReport
}: {
  artifact: ArtifactDto;
  opportunityId: string;
  onOpenPlan: Callback<[opportunityId: string]>;
  onBackToReport: () => void;
}): JSX.Element {
  const plans = artifact.resurrections;
  const plan = plans.find((resurrection) => resurrection.opportunityId === opportunityId);
  const planIndex = plan ? plans.indexOf(plan) : -1;
  const previousPlan = planIndex > 0 ? plans[planIndex - 1] : undefined;
  const nextPlan =
    planIndex >= 0 && planIndex < plans.length - 1 ? plans[planIndex + 1] : undefined;
  return plan ? (
    <div className="view-stack">
      <button
        type="button"
        className="button button-quiet"
        onClick={onBackToReport}
      >
        Back to report
      </button>
      <ResurrectionPlan
        resurrection={plan}
        evidence={artifact.evidence}
        demo={artifact.demo}
        onBack={onBackToReport}
        onPrevious={previousPlan ? () => { onOpenPlan(previousPlan.opportunityId); } : undefined}
        onNext={nextPlan ? () => { onOpenPlan(nextPlan.opportunityId); } : undefined}
        previousLabel={previousPlan?.title}
        nextLabel={nextPlan?.title}
      />
    </div>
  ) : (
    <section className="placeholder-view" aria-label="Plan unavailable">
      <p className="eyebrow">Product idea</p>
      <h1>Plan unavailable</h1>
      <p className="quiet-note">This plan isn’t part of the saved report.</p>
      <button
        type="button"
        className="button"
        onClick={onBackToReport}
      >
        Back to report
      </button>
    </section>
  );
}
