import type { JSX } from "react";
import type { ScanProgressDto } from "@/app/model";
import { ScanStage, type ScanStageStatus } from "@/components/ScanStage";
import { useThrottledValue } from "@/lib/useThrottledValue";

export type ExcavationState =
  | { kind: "running" }
  | { kind: "error"; code: string };

const PHASES = [
  { key: "discovering", label: "Discovering files" },
  { key: "analyzing", label: "Analyzing files" }
] as const;

const ERROR_COPY = new Map<string, string>([
  ["InvalidSource", "That folder can’t be read as a source."],
  ["InaccessibleSource", "The folder couldn’t be opened."],
  ["UnsupportedSource", "That source type isn’t supported."],
  ["InvalidOptions", "Those skip entries aren’t valid for the selected folder."],
  ["StorageFailure", "The local artifact store couldn’t be written."],
  ["ScanFailed", "The scan worker stopped before the scan completed."],
  ["ScanCancelled", "The scan was cancelled."],
  ["Unknown", "The scan could not be completed."]
]);

function errorCopy(code: string): string {
  return ERROR_COPY.get(code) ?? ERROR_COPY.get("Unknown") ?? "The scan could not be completed.";
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return "0 B";
  }
  const units = ["B", "KiB", "MiB", "GiB"] as const;
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(unit === 0 ? 0 : 1)} ${units[unit]}`;
}

function formatCount(count: number): string {
  return count.toLocaleString("en-US");
}

function progressText(progress: ScanProgressDto): string {
  if (progress.phase === "discovering") {
    return `Discovering files: ${formatCount(progress.filesFound)} found, ${formatBytes(
      progress.bytesFound
    )} so far.`;
  }
  const total = progress.totalFiles > 0 ? progress.totalFiles : progress.filesFound;
  return `Analyzing files: ${formatCount(progress.filesFound)} of ${formatCount(
    total
  )}, ${formatBytes(progress.bytesFound)} read.`;
}

function phaseStatus(index: number, activePhase: ScanProgressDto["phase"]): ScanStageStatus {
  if (activePhase === "analyzing") {
    return index === 0 ? "done" : "active";
  }
  return index === 0 ? "active" : "pending";
}

export function ExcavationScreen({
  state,
  progress = null,
  onRetry,
  onCancel
}: {
  state: ExcavationState;
  progress?: ScanProgressDto | null;
  onRetry: () => void;
  onCancel?: () => void;
}): JSX.Element {
  const running = state.kind === "running";
  const activePhase = progress?.phase ?? "discovering";
  const text = progress ? progressText(progress) : "";
  const announced = useThrottledValue(text, 500);

  const determinate = progress !== null && progress.phase === "analyzing" && progress.totalFiles > 0;
  const percent = determinate
    ? Math.min(100, Math.round((progress.filesFound / progress.totalFiles) * 100))
    : 0;

  return (
    <section className="excavation" aria-labelledby="excavation-title">
      <p className="eyebrow">Excavation</p>
      <h1 id="excavation-title">{running ? "Reading the specimen." : "The excavation stopped."}</h1>
      <p className="excavation-lede">
        Local analysis only. Nothing leaves this device while the artifact is reconstructed.
      </p>

      {running ? (
        <>
          {progress ? (
            <div
              className={`progress-track${determinate ? "" : " progress-track-indeterminate"}`}
              role="progressbar"
              aria-label={progress.phase === "analyzing" ? "Analysis progress" : "Discovery progress"}
              aria-valuemin={determinate ? 0 : undefined}
              aria-valuemax={determinate ? progress.totalFiles : undefined}
              aria-valuenow={
                determinate ? Math.min(progress.filesFound, progress.totalFiles) : undefined
              }
              aria-valuetext={text}
            >
              <span
                className="progress-fill"
                style={determinate ? { width: `${percent}%` } : undefined}
              />
            </div>
          ) : null}
          {progress ? <p className="scan-progress">{text}</p> : null}
          <p className="sr-only" role="status" aria-live="polite">
            {announced}
          </p>
          <ol className="stage-list">
            {PHASES.map((phase, index) => (
              <ScanStage
                key={phase.key}
                label={phase.label}
                status={phaseStatus(index, activePhase)}
              />
            ))}
          </ol>
          <p className="quiet-note">
            Counts come from the local scanner. The analyzing phase stays active until results
            arrive.
          </p>
          {onCancel ? (
            <div className="excavation-actions">
              <button type="button" className="button button-quiet" onClick={onCancel}>
                Cancel scan
              </button>
            </div>
          ) : null}
        </>
      ) : (
        <div className="alert" role="alert">
          <p>{errorCopy(state.code)}</p>
          <div className="alert-actions">
            <button type="button" className="button" onClick={onRetry}>
              Retry scan
            </button>
            {onCancel ? (
              <button type="button" className="button button-quiet" onClick={onCancel}>
                Choose another folder
              </button>
            ) : null}
          </div>
        </div>
      )}
    </section>
  );
}
