import { vi } from "vitest";
import { artifactFixture } from "./fixtures";

/** Mocked Tauri commands shared by the App journey tests. */
export const tauri = {
  cancelScan: vi.fn(),
  deleteArtifact: vi.fn(),
  exportArtifactMarkdown: vi.fn(),
  getArtifact: vi.fn(),
  getPreferences: vi.fn(),
  loadDemo: vi.fn(),
  listArtifacts: vi.fn(),
  savePreferences: vi.fn(),
  scanSource: vi.fn(),
  selectSourceDirectory: vi.fn(),
  takeDroppedSource: vi.fn(),
  compareArtifact: vi.fn(),
  readEvidencePreview: vi.fn()
};

/** Stand-in for src/app/tauri, returned from each test file's vi.mock factory. */
export const tauriModule = { tauriApi: tauri };

export const demoArtifact = { ...artifactFixture, demo: true };

/** Clears every mock and restores the quiet defaults each journey starts from. */
export function resetTauriMocks(): void {
  vi.clearAllMocks();
  tauri.cancelScan.mockResolvedValue(undefined);
  tauri.listArtifacts.mockResolvedValue([]);
  tauri.takeDroppedSource.mockResolvedValue(null);
  tauri.compareArtifact.mockResolvedValue(null);
  tauri.readEvidencePreview.mockRejectedValue({ code: "PreviewUnavailable" });
  tauri.getPreferences.mockResolvedValue({
    defaultExclusions: [],
    reduceMotion: false,
    theme: "system"
  });
  tauri.savePreferences.mockResolvedValue(undefined);
}
