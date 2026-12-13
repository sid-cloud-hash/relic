import { useEffect, useState } from "react";
import type { ArtifactDiff, ArtifactDto } from "./model";
import { tauriApi } from "./tauri";

// Compares the open report with the previous scan of the same folder.
export function useArtifactDiff(activeArtifact: ArtifactDto | null) {
  const [diffResult, setDiffResult] = useState<{
    artifactId: string;
    diff: ArtifactDiff | null;
    failed: boolean;
  } | null>(null);
  const activeArtifactId = activeArtifact?.id ?? null;
  const activeHasPreviousScan = activeArtifact?.hasPreviousScan ?? false;
  const diff =
    activeArtifactId && diffResult?.artifactId === activeArtifactId
      ? diffResult.diff
      : null;
  const diffState: "idle" | "loading" | "ready" | "error" =
    !activeArtifactId || !activeHasPreviousScan
      ? "idle"
      : diffResult?.artifactId !== activeArtifactId
        ? "loading"
        : diffResult.failed
          ? "error"
          : "ready";

  useEffect(() => {
    if (!activeArtifactId || !activeHasPreviousScan) {
      return;
    }
    let active = true;
    tauriApi
      .compareArtifact(activeArtifactId)
      .then((result) => {
        if (active) {
          setDiffResult({ artifactId: activeArtifactId, diff: result, failed: false });
        }
      })
      .catch(() => {
        if (active) {
          setDiffResult({ artifactId: activeArtifactId, diff: null, failed: true });
        }
      });
    return () => {
      active = false;
    };
  }, [activeArtifactId, activeHasPreviousScan]);

  return { diff, diffState };
}
