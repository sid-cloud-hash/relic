import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  ArtifactDto,
  ArtifactSummaryDto,
  PreferencesDto,
  ScanProgressDto
} from "./model";

export const tauriApi = {
  // Returns an opaque handle for a folder chosen in the native picker; the
  // absolute path never reaches the renderer.
  selectSourceDirectory: () => invoke<string | null>("select_source_directory"),
  scanSource: (sourceToken: string, exclusions: string[] = []) =>
    invoke<ArtifactDto>("scan_source", { sourceToken, exclusions }),
  cancelScan: () => invoke<void>("cancel_scan"),
  onScanProgress: (handler: (progress: ScanProgressDto) => void): Promise<UnlistenFn> =>
    listen<ScanProgressDto>("scan-progress", (event) => handler(event.payload)),
  getArtifact: (artifactId: string) =>
    invoke<ArtifactDto | null>("get_artifact", { artifactId }),
  listArtifacts: () => invoke<ArtifactSummaryDto[]>("list_artifacts"),
  deleteArtifact: (artifactId: string) => invoke<void>("delete_artifact", { artifactId }),
  loadDemo: () => invoke<ArtifactDto>("load_demo_artifact"),
  exportArtifactMarkdown: (artifactId: string) =>
    invoke<string | null>("export_artifact_markdown", { artifactId }),
  getPreferences: () => invoke<PreferencesDto>("get_preferences"),
  savePreferences: (preferences: PreferencesDto) =>
    invoke<void>("save_preferences", { preferences })
};
