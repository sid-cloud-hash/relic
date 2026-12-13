import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "@/App";
import { artifactFixture, artifactSummaryFixture } from "./fixtures";

const {
  cancelScan,
  deleteArtifact,
  exportArtifactMarkdown,
  getArtifact,
  getPreferences,
  loadDemo,
  listArtifacts,
  savePreferences,
  scanSource,
  selectSourceDirectory,
  takeDroppedSource,
  compareArtifact,
  readEvidencePreview
} = vi.hoisted(() => ({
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
}));

vi.mock("@/app/tauri", () => ({
  tauriApi: {
    selectSourceDirectory,
    scanSource,
    cancelScan,
    getArtifact,
    listArtifacts,
    deleteArtifact,
    loadDemo,
    exportArtifactMarkdown,
    getPreferences,
    savePreferences,
    takeDroppedSource,
    compareArtifact,
    readEvidencePreview
  }
}));

const demoArtifact = { ...artifactFixture, demo: true };

describe("App demo journey", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    cancelScan.mockResolvedValue(undefined);
    listArtifacts.mockResolvedValue([]);
    takeDroppedSource.mockResolvedValue(null);
    compareArtifact.mockResolvedValue(null);
    readEvidencePreview.mockRejectedValue({ code: "PreviewUnavailable" });
    getPreferences.mockResolvedValue({
      defaultExclusions: [],
      reduceMotion: false,
      theme: "system"
    });
    savePreferences.mockResolvedValue(undefined);
  });

  it("opens the demo without scanning and keeps the marker through resurrection", async () => {
    loadDemo.mockResolvedValue(demoArtifact);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Open demo specimen" }));
    expect(
      await screen.findByRole("heading", { name: /evidence from relic-mini-repo/i })
    ).toBeVisible();
    expect(screen.getAllByText("DEMO SPECIMEN").length).toBeGreaterThanOrEqual(2);
    const graphSection = screen
      .getByRole("heading", { name: "Opportunity graph" })
      .closest("section");
    expect(graphSection).not.toBeNull();
    expect(within(graphSection as HTMLElement).getByText("DEMO SPECIMEN")).toBeVisible();

    fireEvent.click(screen.getAllByRole("button", { name: "Open resurrection" })[0]);
    expect(
      await screen.findByRole("heading", { level: 1, name: "Resurrection" })
    ).toBeVisible();
    expect(screen.getAllByText(demoArtifact.resurrections[0].title).length).toBeGreaterThan(0);
    expect(screen.getAllByText("DEMO SPECIMEN").length).toBeGreaterThanOrEqual(2);
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Resurrection" })).toHaveFocus()
    );

    expect(loadDemo).toHaveBeenCalledTimes(1);
    expect(scanSource).not.toHaveBeenCalled();
    expect(selectSourceDirectory).not.toHaveBeenCalled();
  });

  it("loads saved preferences into settings and the next scan", async () => {
    getPreferences.mockResolvedValue({
      defaultExclusions: ["dist"],
      reduceMotion: true,
      theme: "dark"
    });
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
    scanSource.mockResolvedValue(artifactFixture);
    render(<App />);

    await waitFor(() =>
      expect(document.documentElement.dataset.reducedMotion).toBe("true")
    );
    fireEvent.click(await screen.findByRole("button", { name: "Settings" }));
    expect(await screen.findByLabelText(/default exclusions/i)).toHaveValue("dist");
    expect(screen.getByRole("checkbox", { name: /reduce motion/i })).toBeChecked();

    fireEvent.click(screen.getByRole("button", { name: "Vault" }));
    fireEvent.click(await screen.findByRole("button", { name: "Excavate a folder" }));
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));

    await waitFor(() =>
      expect(scanSource).toHaveBeenCalledWith(
        "C:\\specimens\\relic-mini-repo",
        ["dist"],
        expect.any(Function)
      )
    );
  });

  it("saves settings through the local preference command", async () => {
    getPreferences.mockResolvedValue({
      defaultExclusions: [],
      reduceMotion: false,
      theme: "system"
    });
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Settings" }));
    fireEvent.change(screen.getByLabelText(/default exclusions/i), {
      target: { value: "build" }
    });
    fireEvent.click(screen.getByRole("checkbox", { name: /reduce motion/i }));
    fireEvent.click(screen.getByRole("button", { name: /save preferences/i }));

    await waitFor(() =>
      expect(savePreferences).toHaveBeenCalledWith({
        defaultExclusions: ["build"],
        reduceMotion: true,
        theme: "system"
      })
    );
    expect(await screen.findByRole("status")).toHaveTextContent("Preferences saved.");
    expect(document.documentElement.dataset.reducedMotion).toBe("true");
  });

  it("exports the open report through the native save flow", async () => {
    loadDemo.mockResolvedValue(demoArtifact);
    exportArtifactMarkdown.mockResolvedValue("relic-relic-mini-repo-2026-09-23.md");
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Open demo specimen" }));
    await screen.findByRole("heading", { name: /evidence from relic-mini-repo/i });
    fireEvent.click(screen.getByRole("button", { name: "Export Markdown" }));

    expect(exportArtifactMarkdown).toHaveBeenCalledWith(demoArtifact.id);
    expect(
      await screen.findByText("Report exported as relic-relic-mini-repo-2026-09-23.md.")
    ).toBeVisible();
    expect(document.body.textContent).not.toMatch(/[a-z]:\\/i);
  });

  it("scans a selected folder into the report, graph, and resurrection", async () => {
    const selectedPath = "C:\\specimens\\relic-mini-repo";
    selectSourceDirectory.mockResolvedValue(selectedPath);
    scanSource.mockResolvedValue(artifactFixture);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Excavate a folder" }));
    expect(
      await screen.findByRole("heading", { name: /examine a folder on this device/i })
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: /select folder/i }));

    await waitFor(() => expect(scanSource).toHaveBeenCalledWith(selectedPath, [], expect.any(Function)));
    expect(
      await screen.findByRole("heading", { name: /evidence from relic-mini-repo/i })
    ).toBeVisible();
    expect(screen.getByRole("img", { name: /opportunity graph/i })).toBeVisible();
    const graphSection = screen
      .getByRole("heading", { name: "Opportunity graph" })
      .closest("section");
    expect(graphSection).not.toBeNull();
    expect(within(graphSection as HTMLElement).queryByText("DEMO SPECIMEN")).toBeNull();

    fireEvent.click(screen.getAllByRole("button", { name: "Open resurrection" })[0]);
    expect(
      await screen.findByRole("heading", { level: 1, name: "Resurrection" })
    ).toBeVisible();
    expect(scanSource).toHaveBeenCalledTimes(1);
  });

  it.each(["Settings", "Vault"])(
    "keeps %s open when a background scan finishes",
    async (destination) => {
      listArtifacts
        .mockResolvedValueOnce([])
        .mockReturnValue(new Promise(() => undefined));
      selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
      let resolveScan: (artifact: typeof artifactFixture) => void = () => undefined;
      scanSource.mockReturnValue(
        new Promise((resolve) => {
          resolveScan = resolve;
        })
      );
      render(<App />);

      fireEvent.click(await screen.findByRole("button", { name: "Excavate a folder" }));
      fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
      expect(await screen.findByRole("button", { name: "Cancel scan" })).toBeVisible();
      fireEvent.click(screen.getByRole("button", { name: destination }));

      await act(async () => {
        resolveScan(artifactFixture);
      });

      expect(screen.queryByRole("heading", { name: /evidence from relic-mini-repo/i })).toBeNull();
      if (destination === "Settings") {
        expect(screen.getByRole("heading", { name: "Settings" })).toBeVisible();
        fireEvent.click(screen.getByRole("button", { name: "Vault" }));
      }
      expect(screen.getByRole("heading", { name: "Local artifacts" })).toBeVisible();
      // The Vault refresh is unresolved, so this row must come from the scan result.
      expect(screen.getByRole("button", { name: /^relic-mini-repo / })).toBeVisible();
      expect(cancelScan).not.toHaveBeenCalled();
    }
  );

  it("refreshes the vault when returning from a scan", async () => {
    listArtifacts.mockResolvedValueOnce([]).mockResolvedValue([artifactSummaryFixture]);
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
    scanSource.mockResolvedValue(artifactFixture);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Excavate a folder" }));
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
    await screen.findByRole("heading", { name: /evidence from relic-mini-repo/i });

    fireEvent.click(screen.getByRole("button", { name: "Back to vault" }));

    await waitFor(() => expect(listArtifacts).toHaveBeenCalledTimes(2));
    expect(
      await screen.findByRole("button", { name: /^relic-mini-repo / })
    ).toBeVisible();
  });

  it("ignores the initial vault load once a scan has saved an artifact", async () => {
    let resolveInitialList: (items: unknown) => void = () => undefined;
    listArtifacts
      .mockReturnValueOnce(
        new Promise((resolve) => {
          resolveInitialList = resolve;
        })
      )
      .mockReturnValueOnce(new Promise(() => undefined));
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
    scanSource.mockResolvedValue(artifactFixture);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Excavate a folder" }));
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
    await screen.findByRole("heading", { name: /evidence from relic-mini-repo/i });

    await act(async () => {
      resolveInitialList([]);
    });

    fireEvent.click(screen.getByRole("button", { name: "Back to vault" }));
    await waitFor(() => expect(listArtifacts).toHaveBeenCalledTimes(2));

    expect(screen.getByRole("button", { name: /^relic-mini-repo / })).toBeVisible();
  });

  it("does not let a stale vault list erase the scanned artifact", async () => {
    let resolveInitialList: (items: unknown) => void = () => undefined;
    listArtifacts
      .mockReturnValueOnce(
        new Promise((resolve) => {
          resolveInitialList = resolve;
        })
      )
      .mockResolvedValue([artifactSummaryFixture]);
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
    scanSource.mockResolvedValue(artifactFixture);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Excavate a folder" }));
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
    await screen.findByRole("heading", { name: /evidence from relic-mini-repo/i });

    fireEvent.click(screen.getByRole("button", { name: "Back to vault" }));
    await waitFor(() => expect(listArtifacts).toHaveBeenCalledTimes(2));
    expect(await screen.findByRole("button", { name: /^relic-mini-repo / })).toBeVisible();

    await act(async () => {
      resolveInitialList([]);
    });

    expect(screen.getByRole("button", { name: /^relic-mini-repo / })).toBeVisible();
  });

  it("opens a saved artifact on demand from the vault", async () => {
    listArtifacts.mockResolvedValue([artifactSummaryFixture]);
    getArtifact.mockResolvedValue(artifactFixture);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: /^relic-mini-repo / }));

    expect(await screen.findByRole("heading", { name: /evidence from relic-mini-repo/i })).toBeVisible();
    expect(getArtifact).toHaveBeenCalledWith(artifactFixture.id);
    expect(scanSource).not.toHaveBeenCalled();
  });

  it("explains a vault entry that no longer resolves", async () => {
    listArtifacts.mockResolvedValueOnce([artifactSummaryFixture]).mockResolvedValue([]);
    getArtifact.mockResolvedValue(null);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: /^relic-mini-repo / }));

    expect(await screen.findByRole("status")).toHaveTextContent(/no longer in the local vault/i);
    await waitFor(() => expect(listArtifacts).toHaveBeenCalledTimes(2));
  });

  it("cancels a running scan and ignores its late result", async () => {
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
    let resolveScan: (artifact: unknown) => void = () => undefined;
    scanSource.mockReturnValue(
      new Promise((resolve) => {
        resolveScan = resolve;
      })
    );
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Excavate a folder" }));
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
    fireEvent.click(await screen.findByRole("button", { name: "Cancel scan" }));

    expect(cancelScan).toHaveBeenCalledTimes(1);
    expect(
      await screen.findByRole("heading", { name: /examine a folder on this device/i })
    ).toBeVisible();

    await act(async () => {
      resolveScan(artifactFixture);
    });
    expect(screen.queryByRole("heading", { name: /evidence from relic-mini-repo/i })).toBeNull();
  });

  it("ignores a late demo load after navigating away", async () => {
    let resolveDemo: (artifact: unknown) => void = () => undefined;
    loadDemo.mockReturnValue(
      new Promise((resolve) => {
        resolveDemo = resolve;
      })
    );
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Open demo specimen" }));
    fireEvent.click(screen.getByRole("button", { name: "Excavate a folder" }));
    await screen.findByRole("heading", { name: /examine a folder on this device/i });

    await act(async () => {
      resolveDemo(demoArtifact);
    });

    expect(screen.queryByRole("heading", { name: /evidence from relic-mini-repo/i })).toBeNull();
    expect(
      screen.getByRole("heading", { name: /examine a folder on this device/i })
    ).toBeVisible();
  });

  it("shows a safe error without leaking the selected path", async () => {
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\secret-folder");
    scanSource.mockRejectedValue({
      code: "InaccessibleSource",
      message: "failed to read C:\\specimens\\secret-folder"
    });
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Excavate a folder" }));
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));

    expect(await screen.findByText("The folder couldn’t be opened.")).toBeVisible();
    expect(document.body.textContent).not.toContain("secret-folder");
    expect(screen.getByRole("button", { name: "Retry scan" })).toBeEnabled();
  });

  it("retries a failed scan on the same path", async () => {
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
    scanSource
      .mockRejectedValueOnce({ code: "InaccessibleSource" })
      .mockResolvedValueOnce(artifactFixture);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Excavate a folder" }));
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/couldn’t be opened/i);

    fireEvent.click(screen.getByRole("button", { name: "Retry scan" }));

    expect(
      await screen.findByRole("heading", { name: /evidence from relic-mini-repo/i })
    ).toBeVisible();
    expect(scanSource).toHaveBeenCalledTimes(2);
    expect(scanSource).toHaveBeenNthCalledWith(
      2,
      "C:\\specimens\\relic-mini-repo",
      [],
      expect.any(Function)
    );
  });

  it("passes relative exclusions to the scan without saving them", async () => {
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
    scanSource.mockResolvedValue(artifactFixture);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Excavate a folder" }));
    fireEvent.change(screen.getByLabelText(/skip folders or files/i), {
      target: { value: "node_modules, dist\n  docs  \nnode_modules" }
    });
    fireEvent.click(screen.getByRole("button", { name: /select folder/i }));

    await waitFor(() =>
      expect(scanSource).toHaveBeenCalledWith(
        "C:\\specimens\\relic-mini-repo",
        ["node_modules", "dist", "docs"],
        expect.any(Function)
      )
    );
    expect(await screen.findByRole("heading", { name: /evidence from relic-mini-repo/i })).toBeVisible();
  });

  it("refuses more exclusions than a scan accepts", async () => {
    const entries = Array.from({ length: 33 }, (_, index) => `skip-${index}`).join("\n");
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Excavate a folder" }));
    fireEvent.change(screen.getByLabelText(/skip folders or files/i), {
      target: { value: entries }
    });
    fireEvent.click(screen.getByRole("button", { name: /select folder/i }));

    expect(await screen.findByRole("alert")).toHaveTextContent(/at most 32 exclusions/i);
    expect(selectSourceDirectory).not.toHaveBeenCalled();
    expect(scanSource).not.toHaveBeenCalled();
  });

  it("shows path-free scan progress while the scan runs", async () => {
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
    let emit: (progress: unknown) => void = () => undefined;
    scanSource.mockImplementation(
      (_token: string, _exclusions: string[], onProgress?: (progress: unknown) => void) => {
        emit = onProgress ?? (() => undefined);
        return new Promise(() => undefined);
      }
    );
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Excavate a folder" }));
    fireEvent.click(screen.getByRole("button", { name: /select folder/i }));
    await waitFor(() => expect(scanSource).toHaveBeenCalled());

    act(() => {
      emit({
        phase: "discovering",
        filesFound: 1200,
        totalFiles: 0,
        bytesFound: 2048,
        elapsedMs: 50
      });
    });
    expect(await screen.findByText(/Discovering files: 1,200 found/)).toBeVisible();
    expect(document.body.textContent).not.toContain("relic-mini-repo");

    act(() => {
      emit({
        phase: "analyzing",
        filesFound: 300,
        totalFiles: 1200,
        bytesFound: 1048576,
        elapsedMs: 80
      });
    });
    expect(await screen.findByText(/Analyzing files: 300 of 1,200, 1.0 MiB read/)).toBeVisible();
  });

  it("lets the user choose another folder after a failed scan", async () => {
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
    scanSource.mockRejectedValue({ code: "InaccessibleSource" });
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Excavate a folder" }));
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
    await screen.findByRole("alert");

    fireEvent.click(screen.getByRole("button", { name: "Choose another folder" }));

    expect(
      await screen.findByRole("heading", { name: /examine a folder on this device/i })
    ).toBeVisible();
    expect(screen.getByRole("button", { name: /select folder/i })).toBeEnabled();
  });

  it("deletes an artifact only after inline confirmation", async () => {
    listArtifacts.mockResolvedValue([artifactSummaryFixture]);
    deleteArtifact.mockResolvedValue(undefined);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: /delete relic-mini-repo/i }));
    expect(deleteArtifact).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Delete artifact" }));

    await waitFor(() => expect(deleteArtifact).toHaveBeenCalledWith(artifactFixture.id));
    expect(await screen.findByText("Artifact deleted from this device.")).toBeVisible();
    expect(screen.queryByRole("button", { name: /^relic-mini-repo / })).toBeNull();
  });

  it("shows a quiet fallback when the selected plan is absent", async () => {
    loadDemo.mockResolvedValue({ ...demoArtifact, resurrections: [] });
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Open demo specimen" }));
    await screen.findByRole("heading", { name: /evidence from relic-mini-repo/i });
    fireEvent.click(screen.getAllByRole("button", { name: "Open resurrection" })[0]);

    expect(await screen.findByText("This resurrection plan is unavailable.")).toBeVisible();

    fireEvent.click(screen.getByRole("button", { name: "Back to report" }));
    expect(
      await screen.findByRole("heading", { name: /evidence from relic-mini-repo/i })
    ).toBeVisible();
  });
});
