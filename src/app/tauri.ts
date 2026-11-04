import { invoke } from "@tauri-apps/api/core";
import type { ArtifactDto, ArtifactSummaryDto } from "./model";

export const tauriApi = {
  selectSourceDirectory: () => invoke<string | null>("select_source_directory"),
  scanSource: (rootPath: string) => invoke<ArtifactDto>("scan_source", { rootPath }),
  cancelScan: () => invoke<void>("cancel_scan"),
  getArtifact: (artifactId: string) =>
    invoke<ArtifactDto | null>("get_artifact", { artifactId }),
  listArtifacts: () => invoke<ArtifactSummaryDto[]>("list_artifacts"),
  loadDemo: () => invoke<ArtifactDto>("load_demo_artifact")
};
