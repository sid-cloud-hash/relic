import { Channel, invoke } from "@tauri-apps/api/core";
import type {
  ArtifactDiff,
  ArtifactDto,
  ArtifactSummaryDto,
  EvidencePreview,
  PreferencesDto,
  ScanProgressDto
} from "./model";

export const tauriApi = {
  // Returns an opaque handle for a folder chosen in the native picker; the
  // absolute path never reaches the renderer.
  selectSourceDirectory: () => invoke<string | null>("select_source_directory"),
  scanSource: (
    sourceToken: string,
    exclusions: string[] = [],
    onProgress?: (progress: ScanProgressDto) => void
  ) => {
    const channel = new Channel<ScanProgressDto>();
    if (onProgress) {
      channel.onmessage = onProgress;
    }
    return invoke<ArtifactDto>("scan_source", {
      sourceToken,
      exclusions,
      onProgress: channel
    });
  },
  cancelScan: () => invoke<void>("cancel_scan"),
  // A folder dropped on the window is staged in Rust; the renderer polls for an
  // opaque token and never sees the path.
  takeDroppedSource: () => invoke<string | null>("take_dropped_source"),
  getArtifact: (artifactId: string) =>
    invoke<ArtifactDto | null>("get_artifact", { artifactId }),
  listArtifacts: () => invoke<ArtifactSummaryDto[]>("list_artifacts"),
  deleteArtifact: (artifactId: string) => invoke<void>("delete_artifact", { artifactId }),
  loadDemo: () => invoke<ArtifactDto>("load_demo_artifact"),
  exportArtifactMarkdown: (artifactId: string) =>
    invoke<string | null>("export_artifact_markdown", { artifactId }),
  compareArtifact: (artifactId: string) =>
    invoke<ArtifactDiff | null>("compare_artifact", { artifactId }),
  readEvidencePreview: (sourceToken: string, artifactId: string, evidenceId: string) =>
    invoke<EvidencePreview>("read_evidence_preview", {
      sourceToken,
      artifactId,
      evidenceId
    }),
  getPreferences: () => invoke<PreferencesDto>("get_preferences"),
  savePreferences: (preferences: PreferencesDto) =>
    invoke<void>("save_preferences", { preferences })
};
