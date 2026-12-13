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
    <section className="report-section" aria-labelledby={id} data-open={open ? "true" : "false"}>
      <div className="report-section-heading">
        <h2 id={id}>{title}</h2>
        <button
          type="button"
          className="button button-quiet section-toggle"
          aria-expanded={open}
          aria-controls={`${id}-body`}
          aria-label={`${open ? "Collapse" : "Expand"} ${title}`}
          title={open ? "Collapse" : "Expand"}
          onClick={onToggle}
        >
          <span className="section-chevron" aria-hidden="true">
            ▾
          </span>
        </button>
      </div>
      {note && open ? <p className="quiet-note">{note}</p> : null}
      <div id={`${id}-body`} className="report-section-body" hidden={!open}>
        {children}
      </div>
    </section>
  );
}
