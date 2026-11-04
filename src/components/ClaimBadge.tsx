import type { JSX } from "react";
import type { ClaimType } from "@/app/model";

export function ClaimBadge({ claimType }: { claimType: ClaimType }): JSX.Element {
  return (
    <span className="claim-badge" data-claim={claimType}>
      {claimType}
    </span>
  );
}
