import type { JSX } from "react";
import type { ArtifactDto, ExportState } from "../../app/model";
import { StatusBadge } from "../../components/StatusBadge";

export function ReportHeader({
  artifact,
  exportState,
  onExport,
  onRescan
}: {
  artifact: ArtifactDto;
  exportState: ExportState;
  onExport: () => void;
  onRescan?: () => void;
}): JSX.Element {
  return (
    <>
      <header className="report-header">
        <div className="report-header-copy">
          <p className="eyebrow">Health report</p>
          <h1>{artifact.sourceName}: health report</h1>
          <p className="quiet-note">Each finding links to the file and line it came from.</p>
        </div>
        <div className="report-header-actions">
          {onRescan ? (
            <button
              type="button"
              className="button button-primary"
              onClick={onRescan}
              aria-label={`Rescan ${artifact.sourceName}`}
            >
              Rescan
            </button>
          ) : null}
          {artifact.demo ? (
            <p className="quiet-note">This is a sample. Scan a folder to export its report as Markdown.</p>
          ) : (
            <button
              type="button"
              className="button"
              onClick={onExport}
              disabled={exportState.kind === "exporting"}
            >
              {exportState.kind === "exporting" ? "Exporting…" : "Export Markdown"}
            </button>
          )}
        </div>
      </header>

      {artifact.status === "partial" ? (
        <p className="partial-banner">
          <StatusBadge status="partial" />
          <span>
            Partial scan: a limit was reached (5,000 files or 64 MiB), so some files were
            skipped. Add large folders to Skip and rescan.
          </span>
        </p>
      ) : null}

      {exportState.kind === "saved" ? (
        <p className="export-status" role="status" aria-live="polite">
          Report exported as {exportState.fileName}.
        </p>
      ) : exportState.kind === "error" ? (
        <p className="export-status export-status-error" role="alert">
          The report could not be exported.
        </p>
      ) : null}
    </>
  );
}
