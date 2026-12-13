import type { JSX } from "react";
import type { ArtifactDto } from "../../app/model";
import { DemoBadge } from "../../components/DemoBadge";
import { StatusBadge } from "../../components/StatusBadge";
import type { Callback } from "../../lib/callback";
import { formatDate } from "../../lib/format";
import { REPORT_SECTIONS } from "./reportModel";

export function ReportSidebar({
  artifact,
  activeSection,
  scannedLabel,
  onJump
}: {
  artifact: ArtifactDto;
  activeSection: string;
  scannedLabel: string;
  onJump: Callback<[id: string]>;
}): JSX.Element {
  return (
    <aside className="report-sidebar" aria-label="Report outline">
      <nav className="section-nav" aria-label="Report sections">
        <p className="sidebar-label">Sections</p>
        <ul>
          {REPORT_SECTIONS.map((section) => (
            <li key={section.id}>
              <a
                href={`#${section.id}`}
                aria-current={activeSection === section.id ? "location" : undefined}
                onClick={(event) => {
                  event.preventDefault();
                  onJump(section.id);
                }}
              >
                {section.title}
              </a>
            </li>
          ))}
        </ul>
      </nav>
      {artifact.demo ? <DemoBadge /> : null}
      <p className="sidebar-label">Project</p>
      <p className="sidebar-name">{artifact.sourceName}</p>
      <dl className="sidebar-facts">
        <div>
          <dt>{scannedLabel}</dt>
          <dd>
            <time dateTime={artifact.scannedAt}>{formatDate(artifact.scannedAt)}</time>
          </dd>
        </div>
        <div>
          <dt>Status</dt>
          <dd>
            <StatusBadge status={artifact.status} />
          </dd>
        </div>
        <div>
          <dt>Findings</dt>
          <dd>{artifact.findings.length}</dd>
        </div>
        <div>
          <dt>Dependencies</dt>
          <dd>{artifact.dependencies.length}</dd>
        </div>
        <div>
          <dt>Evidence</dt>
          <dd>{artifact.evidence.length}</dd>
        </div>
      </dl>
      <p className="quiet-note">
        Reports keep relative paths and redacted observations only.
      </p>
    </aside>
  );
}
