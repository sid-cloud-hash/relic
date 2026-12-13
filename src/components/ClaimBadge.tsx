import type { JSX } from "react";
import type { ClaimType } from "../app/model";

const CLAIM_LABELS = new Map<ClaimType, string>([
  ["ObservedFact", "Found in code"],
  ["InferredInsight", "Inferred"],
  ["Hypothesis", "Educated guess"],
  ["Recommendation", "Suggestion"]
]);

const CLAIM_HINTS = new Map<ClaimType, string>([
  ["ObservedFact", "Seen directly in the scanned files."],
  ["InferredInsight", "Concluded from several things seen in the files."],
  ["Hypothesis", "A plausible guess the files don’t prove. Check it before relying on it."],
  ["Recommendation", "A suggested next step, not a fact about the code."]
]);

// The claim type arrives over IPC, so an unknown one falls back to its raw name.
export function claimLabel(claimType: ClaimType): string {
  return CLAIM_LABELS.get(claimType) ?? claimType;
}

export function ClaimBadge({ claimType }: { claimType: ClaimType }): JSX.Element {
  return (
    <span className="claim-badge" data-claim={claimType} title={CLAIM_HINTS.get(claimType)}>
      {claimLabel(claimType)}
    </span>
  );
}
