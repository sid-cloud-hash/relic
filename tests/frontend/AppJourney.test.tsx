import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "../../src/App";
import { artifactFixture, artifactSummaryFixture } from "./fixtures";
import type { Callback } from "../../src/lib/callback";
import { present } from "./dom";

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

vi.mock("../../src/app/tauri", () => ({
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

    fireEvent.click(await screen.findByRole("button", { name: "View a sample report" }));
    expect(
      await screen.findByRole("heading", { name: /relic-mini-repo: health report/i })
    ).toBeVisible();
    expect(screen.getAllByText("SAMPLE DATA").length).toBeGreaterThanOrEqual(2);
    fireEvent.click(screen.getByRole("button", { name: "Expand Product ideas (experimental)" }));
    const graphSection = screen.getByRole("heading", { name: "Idea map" }).closest("section");
    expect(graphSection).not.toBeNull();
    expect(within(present(graphSection)).getByText("SAMPLE DATA")).toBeVisible();

    fireEvent.click(screen.getAllByRole("button", { name: "View plan" })[0]);
    expect(
      await screen.findByRole("heading", { level: 1, name: demoArtifact.resurrections[0].title })
    ).toBeVisible();
    expect(screen.getAllByText(demoArtifact.resurrections[0].title).length).toBeGreaterThan(0);
    expect(screen.getAllByText("SAMPLE DATA").length).toBeGreaterThanOrEqual(2);
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: demoArtifact.resurrections[0].title })).toHaveFocus()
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

    await waitFor(() => {
      expect(document.documentElement.dataset.reducedMotion).toBe("true");
    });
    fireEvent.click(await screen.findByRole("button", { name: "Settings" }));
    expect(await screen.findByLabelText(/default exclusions/i)).toHaveValue("dist");
    expect(screen.getByRole("checkbox", { name: /reduce motion/i })).toBeChecked();

    fireEvent.click(screen.getByRole("button", { name: "Reports" }));
    fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));

    await waitFor(() => {
      expect(scanSource).toHaveBeenCalledWith(
        "C:\\specimens\\relic-mini-repo",
        ["dist"],
        expect.any(Function)
      );
    });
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

    await waitFor(() => {
      expect(savePreferences).toHaveBeenCalledWith({
        defaultExclusions: ["build"],
        reduceMotion: true,
        theme: "system"
      });
    });
    expect(await screen.findByRole("status")).toHaveTextContent("Preferences saved.");
    expect(document.documentElement.dataset.reducedMotion).toBe("true");
  });

  it("exports the open report through the native save flow", async () => {
    loadDemo.mockResolvedValue(demoArtifact);
    exportArtifactMarkdown.mockResolvedValue("relic-relic-mini-repo-2026-09-23.md");
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "View a sample report" }));
    await screen.findByRole("heading", { name: /relic-mini-repo: health report/i });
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

    fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
    expect(
      await screen.findByRole("heading", { name: /choose a project folder to check/i })
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: /select folder/i }));

    await waitFor(() => {
      expect(scanSource).toHaveBeenCalledWith(selectedPath, [], expect.any(Function));
    });
    expect(
      await screen.findByRole("heading", { name: /relic-mini-repo: health report/i })
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Expand Product ideas (experimental)" }));
    expect(screen.getByRole("img", { name: /idea map/i })).toBeVisible();
    const graphSection = screen.getByRole("heading", { name: "Idea map" }).closest("section");
    expect(graphSection).not.toBeNull();
    expect(within(present(graphSection)).queryByText("SAMPLE DATA")).toBeNull();

    fireEvent.click(screen.getAllByRole("button", { name: "View plan" })[0]);
    expect(
      await screen.findByRole("heading", { level: 1, name: artifactFixture.resurrections[0].title })
    ).toBeVisible();
    expect(scanSource).toHaveBeenCalledTimes(1);
  });

  it.each(["Settings", "Reports"])(
    "keeps %s open when a background scan finishes",
    async (destination) => {
      listArtifacts
        .mockResolvedValueOnce([])
        .mockReturnValue(new Promise(() => undefined));
      selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
      let resolveScan: Callback<[artifact: typeof artifactFixture]> = () => undefined;
      scanSource.mockReturnValue(
        new Promise((resolve) => {
          resolveScan = resolve;
        })
      );
      render(<App />);

      fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
      fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
      expect(await screen.findByRole("button", { name: "Cancel scan" })).toBeVisible();
      fireEvent.click(screen.getByRole("button", { name: destination }));

      await act(async () => {
        resolveScan(artifactFixture);
      });

      expect(screen.queryByRole("heading", { name: /relic-mini-repo: health report/i })).toBeNull();
      if (destination === "Settings") {
        expect(screen.getByRole("heading", { name: "Settings" })).toBeVisible();
        fireEvent.click(screen.getByRole("button", { name: "Reports" }));
      }
      expect(screen.getByRole("heading", { name: "Saved reports" })).toBeVisible();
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

    fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
    await screen.findByRole("heading", { name: /relic-mini-repo: health report/i });

    fireEvent.click(screen.getByRole("button", { name: "Back to reports" }));

    await waitFor(() => { expect(listArtifacts).toHaveBeenCalledTimes(2); });
    expect(
      await screen.findByRole("button", { name: /^relic-mini-repo / })
    ).toBeVisible();
  });

  it("ignores the initial vault load once a scan has saved an artifact", async () => {
    let resolveInitialList: Callback<[items: unknown]> = () => undefined;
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

    fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
    await screen.findByRole("heading", { name: /relic-mini-repo: health report/i });

    await act(async () => {
      resolveInitialList([]);
    });

    fireEvent.click(screen.getByRole("button", { name: "Back to reports" }));
    await waitFor(() => { expect(listArtifacts).toHaveBeenCalledTimes(2); });

    expect(screen.getByRole("button", { name: /^relic-mini-repo / })).toBeVisible();
  });

  it("does not let a stale vault list erase the scanned artifact", async () => {
    let resolveInitialList: Callback<[items: unknown]> = () => undefined;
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

    fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
    await screen.findByRole("heading", { name: /relic-mini-repo: health report/i });

    fireEvent.click(screen.getByRole("button", { name: "Back to reports" }));
    await waitFor(() => { expect(listArtifacts).toHaveBeenCalledTimes(2); });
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

    expect(await screen.findByRole("heading", { name: /relic-mini-repo: health report/i })).toBeVisible();
    expect(getArtifact).toHaveBeenCalledWith(artifactFixture.id);
    expect(scanSource).not.toHaveBeenCalled();
  });

  it("explains a vault entry that no longer resolves", async () => {
    listArtifacts.mockResolvedValueOnce([artifactSummaryFixture]).mockResolvedValue([]);
    getArtifact.mockResolvedValue(null);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: /^relic-mini-repo / }));

    expect(await screen.findByRole("status")).toHaveTextContent(/no longer saved on this PC/i);
    await waitFor(() => { expect(listArtifacts).toHaveBeenCalledTimes(2); });
  });

  it("cancels a running scan and ignores its late result", async () => {
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
    let resolveScan: Callback<[artifact: unknown]> = () => undefined;
    scanSource.mockReturnValue(
      new Promise((resolve) => {
        resolveScan = resolve;
      })
    );
    render(<App />);

    fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
    fireEvent.click(await screen.findByRole("button", { name: "Cancel scan" }));

    expect(cancelScan).toHaveBeenCalledTimes(1);
    expect(
      await screen.findByRole("heading", { name: /choose a project folder to check/i })
    ).toBeVisible();

    await act(async () => {
      resolveScan(artifactFixture);
    });
    expect(screen.queryByRole("heading", { name: /relic-mini-repo: health report/i })).toBeNull();
  });

  it("ignores a late demo load after navigating away", async () => {
    let resolveDemo: Callback<[artifact: unknown]> = () => undefined;
    loadDemo.mockReturnValue(
      new Promise((resolve) => {
        resolveDemo = resolve;
      })
    );
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "View a sample report" }));
    fireEvent.click(screen.getAllByRole("button", { name: "Scan a folder" })[0]);
    await screen.findByRole("heading", { name: /choose a project folder to check/i });

    await act(async () => {
      resolveDemo(demoArtifact);
    });

    expect(screen.queryByRole("heading", { name: /relic-mini-repo: health report/i })).toBeNull();
    expect(
      screen.getByRole("heading", { name: /choose a project folder to check/i })
    ).toBeVisible();
  });

  it("shows a safe error without leaking the selected path", async () => {
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\secret-folder");
    scanSource.mockRejectedValue({
      code: "InaccessibleSource",
      message: "failed to read C:\\specimens\\secret-folder"
    });
    render(<App />);

    fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));

    expect(
      await screen.findByText("The folder couldn’t be opened. Check it still exists, then retry.")
    ).toBeVisible();
    expect(document.body.textContent).not.toContain("secret-folder");
    expect(screen.getByRole("button", { name: "Retry scan" })).toBeEnabled();
  });

  it("retries a failed scan on the same path", async () => {
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
    scanSource
      .mockRejectedValueOnce({ code: "InaccessibleSource" })
      .mockResolvedValueOnce(artifactFixture);
    render(<App />);

    fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/couldn’t be opened/i);

    fireEvent.click(screen.getByRole("button", { name: "Retry scan" }));

    expect(
      await screen.findByRole("heading", { name: /relic-mini-repo: health report/i })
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

    fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
    fireEvent.change(screen.getByLabelText(/skip folders or files/i), {
      target: { value: "node_modules, dist\n  docs  \nnode_modules" }
    });
    fireEvent.click(screen.getByRole("button", { name: /select folder/i }));

    await waitFor(() => {
      expect(scanSource).toHaveBeenCalledWith(
        "C:\\specimens\\relic-mini-repo",
        ["node_modules", "dist", "docs"],
        expect.any(Function)
      );
    });
    expect(await screen.findByRole("heading", { name: /relic-mini-repo: health report/i })).toBeVisible();
  });

  it("refuses more exclusions than a scan accepts", async () => {
    const entries = Array.from({ length: 33 }, (_, index) => `skip-${index}`).join("\n");
    render(<App />);

    fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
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
    let emit: Callback<[progress: unknown]> = () => undefined;
    scanSource.mockImplementation(
      (_token: string, _exclusions: string[], onProgress?: Callback<[progress: unknown]>) => {
        emit = onProgress ?? (() => undefined);
        return new Promise(() => undefined);
      }
    );
    render(<App />);

    fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
    fireEvent.click(screen.getByRole("button", { name: /select folder/i }));
    await waitFor(() => { expect(scanSource).toHaveBeenCalled(); });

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

    fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
    await screen.findByRole("alert");

    fireEvent.click(screen.getByRole("button", { name: "Choose another folder" }));

    expect(
      await screen.findByRole("heading", { name: /choose a project folder to check/i })
    ).toBeVisible();
    expect(screen.getByRole("button", { name: /select folder/i })).toBeEnabled();
  });

  it("deletes an artifact only after inline confirmation", async () => {
    listArtifacts.mockResolvedValue([artifactSummaryFixture]);
    deleteArtifact.mockResolvedValue(undefined);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: /delete relic-mini-repo/i }));
    expect(deleteArtifact).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Delete report" }));

    await waitFor(() => { expect(deleteArtifact).toHaveBeenCalledWith(artifactFixture.id); });
    expect(await screen.findByText("Report deleted from this PC.")).toBeVisible();
    expect(screen.queryByRole("button", { name: /^relic-mini-repo / })).toBeNull();
  });

  it("shows a quiet fallback when the selected plan is absent", async () => {
    loadDemo.mockResolvedValue({ ...demoArtifact, resurrections: [] });
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "View a sample report" }));
    await screen.findByRole("heading", { name: /relic-mini-repo: health report/i });
    fireEvent.click(screen.getByRole("button", { name: "Expand Product ideas (experimental)" }));
    fireEvent.click(screen.getAllByRole("button", { name: "View plan" })[0]);

    expect(await screen.findByText("This plan isn’t part of the saved report.")).toBeVisible();

    fireEvent.click(screen.getByRole("button", { name: "Back to report" }));
    expect(
      await screen.findByRole("heading", { name: /relic-mini-repo: health report/i })
    ).toBeVisible();
  });

  it("rescans a saved report through the picker when its folder isn't held", async () => {
    listArtifacts.mockResolvedValue([artifactSummaryFixture]);
    selectSourceDirectory.mockResolvedValue("picked-token");
    scanSource.mockResolvedValue(artifactFixture);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Rescan relic-mini-repo" }));

    await waitFor(() => {
      expect(scanSource).toHaveBeenCalledWith("picked-token", [], expect.any(Function));
    });
    expect(selectSourceDirectory).toHaveBeenCalledTimes(1);
  });

  it("rescans from the report header with the folder from this session", async () => {
    selectSourceDirectory.mockResolvedValue("session-token");
    scanSource.mockResolvedValue(artifactFixture);
    render(<App />);

    fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
    await screen.findByRole("heading", { name: /relic-mini-repo: health report/i });

    fireEvent.click(screen.getByRole("button", { name: "Rescan relic-mini-repo" }));

    await waitFor(() => { expect(scanSource).toHaveBeenCalledTimes(2); });
    expect(scanSource).toHaveBeenLastCalledWith("session-token", [], expect.any(Function));
    expect(selectSourceDirectory).toHaveBeenCalledTimes(1);
  });

  it("scans a dropped folder with the skip list typed on the New scan screen", async () => {
    takeDroppedSource.mockResolvedValue(null);
    scanSource.mockResolvedValue(artifactFixture);
    render(<App />);

    fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
    fireEvent.change(await screen.findByLabelText(/skip folders or files/i), {
      target: { value: "examples" }
    });
    takeDroppedSource.mockResolvedValueOnce("drop-token");

    await waitFor(
      () => {
        expect(scanSource).toHaveBeenCalledWith("drop-token", ["examples"], expect.any(Function));
      },
      { timeout: 3000 }
    );
  });

  it("ignores a folder dropped while a scan is running and says why", async () => {
    selectSourceDirectory.mockResolvedValue("first-token");
    scanSource.mockReturnValue(new Promise(() => undefined));
    render(<App />);

    fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
    await screen.findByRole("button", { name: "Cancel scan" });
    takeDroppedSource.mockResolvedValueOnce("second-token");

    expect(
      await screen.findByText("A scan is already running.", undefined, { timeout: 3000 })
    ).toBeVisible();
    expect(scanSource).toHaveBeenCalledTimes(1);
  });
});
