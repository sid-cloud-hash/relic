import { useId, useState, type JSX } from "react";
import type { EvidenceDto } from "@/app/model";

function lineRange(start: number | null, end: number | null): string {
  if (start === null && end === null) {
    return "—";
  }
  const from = start ?? end;
  const to = end ?? start;
  if (from === null || to === null) {
    return "—";
  }
  return from === to ? `${from}` : `${from}–${to}`;
}

export function EvidenceList({
  evidenceIds,
  evidence
}: {
  evidenceIds: string[];
  evidence: EvidenceDto[];
}): JSX.Element {
  const [open, setOpen] = useState(false);
  const listId = useId();

  return (
    <div className="evidence">
      <button
        type="button"
        className="button evidence-toggle"
        aria-expanded={open}
        aria-controls={open ? listId : undefined}
        onClick={() => setOpen((current) => !current)}
      >
        {open ? "Hide evidence" : "Show evidence"}
      </button>

      {open ? (
        <ul className="evidence-list" id={listId}>
          {evidenceIds.map((evidenceId) => {
            const item = evidence.find((candidate) => candidate.id === evidenceId);
            if (!item) {
              return (
                <li key={evidenceId} className="evidence-row evidence-missing">
                  Evidence unavailable
                </li>
              );
            }
            return (
              <li key={evidenceId} className="evidence-row">
                <p className="evidence-path">
                  <span className="evidence-file">{item.relativePath}</span>
                  <span className="evidence-lines">
                    {lineRange(item.lineStart, item.lineEnd)}
                  </span>
                </p>
                <p className="evidence-observation">{item.observation}</p>
                <p className="evidence-meta">
                  <span>
                    Confidence{" "}
                    <span className="evidence-confidence">{item.confidence.toFixed(2)}</span>
                  </span>
                  {item.redacted ? (
                    <strong className="redacted-marker">Redacted</strong>
                  ) : (
                    <span>Not redacted</span>
                  )}
                  <span className="evidence-rule">{item.ruleId}</span>
                </p>
              </li>
            );
          })}
        </ul>
      ) : null}
    </div>
  );
}
