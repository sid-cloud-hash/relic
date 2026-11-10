import type { JSX, ReactNode } from "react";

export function ReportSection({
  id,
  title,
  open,
  onToggle,
  note,
  children
}: {
  id: string;
  title: string;
  open: boolean;
  onToggle: () => void;
  note?: string;
  children: ReactNode;
}): JSX.Element {
  return (
    <section className="report-section" aria-labelledby={id}>
      <div className="report-section-heading">
        <h2 id={id}>{title}</h2>
        <button
          type="button"
          className="button button-quiet"
          aria-expanded={open}
          aria-controls={`${id}-body`}
          onClick={onToggle}
        >
          {open ? `Collapse ${title}` : `Expand ${title}`}
        </button>
      </div>
      {note ? <p className="quiet-note">{note}</p> : null}
      <div id={`${id}-body`} className="report-section-body" hidden={!open}>
        {children}
      </div>
    </section>
  );
}
