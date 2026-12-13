import type { JSX } from "react";
import type { ClaimType } from "@/app/model";

export const CLAIM_LABELS: Record<ClaimType, string> = {
  ObservedFact: "Found in code",
  InferredInsight: "Inferred",
  Hypothesis: "Educated guess",
  Recommendation: "Suggestion"
};

const CLAIM_HINTS: Record<ClaimType, string> = {
  ObservedFact: "Seen directly in the scanned files.",
  InferredInsight: "Concluded from several things seen in the files.",
  Hypothesis: "A plausible guess the files don’t prove. Check it before relying on it.",
  Recommendation: "A suggested next step, not a fact about the code."
};

export function ClaimBadge({ claimType }: { claimType: ClaimType }): JSX.Element {
  return (
    <span className="claim-badge" data-claim={claimType} title={CLAIM_HINTS[claimType]}>
      {CLAIM_LABELS[claimType] ?? claimType}
    </span>
  );
}
