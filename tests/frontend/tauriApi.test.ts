import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/core", () => ({
  invoke,
  Channel: class MockChannel {
    onmessage: Callback<[message: unknown]> | null = null;
  }
}));

import { tauriApi } from "../../src/app/tauri";
import type { Callback } from "../../src/lib/callback";

describe("tauriApi IPC contract", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("uses the registered command names and camelCase arguments", async () => {
    tauriApi.selectSourceDirectory();
    tauriApi.scanSource("source-token", ["dist"]);
    tauriApi.cancelScan();
    tauriApi.getArtifact("artifact-id");
    tauriApi.listArtifacts();
    tauriApi.deleteArtifact("artifact-id");
    tauriApi.loadDemo();
    tauriApi.exportArtifactMarkdown("artifact-id");
    tauriApi.getPreferences();
    tauriApi.savePreferences({
      defaultExclusions: ["target"],
      reduceMotion: true,
      theme: "system"
    });
    tauriApi.takeDroppedSource();
    tauriApi.compareArtifact("artifact-id");
    tauriApi.readEvidencePreview("source-token", "artifact-id", "evidence-id");

    expect(invoke.mock.calls).toEqual([
      ["select_source_directory"],
      ["scan_source", { sourceToken: "source-token", exclusions: ["dist"], onProgress: expect.any(Object) }],
      ["cancel_scan"],
      ["get_artifact", { artifactId: "artifact-id" }],
      ["list_artifacts"],
      ["delete_artifact", { artifactId: "artifact-id" }],
      ["load_demo_artifact"],
      ["export_artifact_markdown", { artifactId: "artifact-id" }],
      ["get_preferences"],
      [
        "save_preferences",
        {
          preferences: {
            defaultExclusions: ["target"],
            reduceMotion: true,
            theme: "system"
          }
        }
      ],
      ["take_dropped_source"],
      ["compare_artifact", { artifactId: "artifact-id" }],
      [
        "read_evidence_preview",
        {
          sourceToken: "source-token",
          artifactId: "artifact-id",
          evidenceId: "evidence-id"
        }
      ]
    ]);
  });

  it("defaults exclusions to an empty array", () => {
    tauriApi.scanSource("source-token");
    expect(invoke).toHaveBeenCalledWith("scan_source", {
      sourceToken: "source-token",
      exclusions: [],
      onProgress: expect.any(Object)
    });
  });
});
