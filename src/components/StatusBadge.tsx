import type { JSX } from "react";
import type { ArtifactSummaryDto } from "@/app/model";

type ScanStatus = ArtifactSummaryDto["status"];

const LABELS: Record<ScanStatus, string> = {
  complete: "Complete",
  partial: "Partial",
  empty: "Empty"
};

export function StatusBadge({ status }: { status: ScanStatus }): JSX.Element {
  return (
    <span className="status-badge" data-status={status}>
      {LABELS[status]}
    </span>
  );
}
