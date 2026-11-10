import type { JSX } from "react";
import type { Severity } from "@/app/model";

const LABELS: Record<Severity, string> = {
  info: "Info",
  low: "Low impact",
  medium: "Medium impact",
  high: "High impact"
};

export function SeverityBadge({ severity }: { severity: Severity }): JSX.Element {
  return (
    <span className="severity-badge" data-severity={severity}>
      {LABELS[severity]}
    </span>
  );
}
