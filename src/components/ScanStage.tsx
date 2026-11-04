import type { JSX } from "react";

export type ScanStageStatus = "pending" | "active" | "done";

export function ScanStage({
  label,
  status
}: {
  label: string;
  status: ScanStageStatus;
}): JSX.Element {
  return (
    <li className="scan-stage" data-status={status}>
      <span className="stage-marker" aria-hidden="true">
        {status === "done" ? "✓" : status === "active" ? "◆" : "·"}
      </span>
      <span className="stage-label">{label}</span>
      <span className="stage-state">{status === "done" ? "complete" : status}</span>
    </li>
  );
}
