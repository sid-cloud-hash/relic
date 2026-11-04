import { useEffect, useState, type JSX } from "react";
import { ScanStage, type ScanStageStatus } from "@/components/ScanStage";

export type ExcavationState =
  | { kind: "running" }
  | { kind: "error"; code: string };

const STAGES = [
  "Preparing specimen",
  "Mapping structure",
  "Recovering evidence",
  "Reconstructing capabilities",
  "Projecting opportunities"
] as const;

const STAGE_INTERVAL_MS = 700;

const ERROR_COPY = new Map<string, string>([
  ["InvalidSource", "That folder can’t be read as a source."],
  ["InaccessibleSource", "The folder couldn’t be opened."],
  ["LimitReached", "Scan limit reached. Try a smaller folder."],
  ["UnsupportedSource", "That source type isn’t supported."],
  ["StorageFailure", "The local artifact store couldn’t be written."],
  ["ScanCancelled", "The scan was cancelled."],
  ["Unknown", "The scan could not be completed."]
]);

function errorCopy(code: string): string {
  return ERROR_COPY.get(code) ?? ERROR_COPY.get("Unknown") ?? "The scan could not be completed.";
}

function stageStatus(index: number, activeStage: number): ScanStageStatus {
  if (index < activeStage) {
    return "done";
  }
  if (index === activeStage) {
    return "active";
  }
  return "pending";
}

export function ExcavationScreen({
  state,
  onRetry,
  onCancel
}: {
  state: ExcavationState;
  onRetry: () => void;
  onCancel?: () => void;
}): JSX.Element {
  const [activeStage, setActiveStage] = useState(0);
  const running = state.kind === "running";

  useEffect(() => {
    if (!running) {
      return;
    }
    setActiveStage(0);
    const timer = window.setInterval(() => {
      // The last stage stays active until the scan returns: marking it done
      // would claim completion the pipeline has not reported yet.
      setActiveStage((current) => Math.min(current + 1, STAGES.length - 1));
    }, STAGE_INTERVAL_MS);
    return () => window.clearInterval(timer);
  }, [running]);

  return (
    <section className="excavation" aria-labelledby="excavation-title">
      <p className="eyebrow">Excavation</p>
      <h1 id="excavation-title">{running ? "Reading the specimen." : "The excavation stopped."}</h1>
      <p className="excavation-lede">
        Local analysis only. Nothing leaves this device while the artifact is reconstructed.
      </p>

      {running ? (
        <>
          <ol className="stage-list" aria-live="polite">
            {STAGES.map((label, index) => (
              <ScanStage key={label} label={label} status={stageStatus(index, activeStage)} />
            ))}
          </ol>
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
