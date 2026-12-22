import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "../../src/App";
import { artifactFixture, artifactSummaryFixture } from "./fixtures";
import type { Callback } from "../../src/lib/callback";
import { present } from "./dom";
import { demoArtifact, resetTauriMocks, tauri } from "./appHarness";

vi.mock("../../src/app/tauri", async () => (await import("./appHarness")).tauriModule);

const {
  cancelScan,
  exportArtifactMarkdown,
  getArtifact,
  getPreferences,
  loadDemo,
  listArtifacts,
  savePreferences,
  scanSource,
  selectSourceDirectory
} = tauri;

describe("App demo journey", () => {
  beforeEach(resetTauriMocks);

  it("opens the demo without scanning and keeps the marker through resurrection", async () => {
    loadDemo.mockResolvedValue(demoArtifact);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "View a sample report" }));
    expect(
      await screen.findByRole("heading", { name: /relic-mini-repo: health report/i })
    ).toBeVisible();
    expect(screen.queryByRole("button", { name: "Export Markdown" })).not.toBeInTheDocument();
    expect(screen.getByText(/scan a folder to export its report as markdown/i)).toBeVisible();
    expect(exportArtifactMarkdown).not.toHaveBeenCalled();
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
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
    scanSource.mockResolvedValue(artifactFixture);
    exportArtifactMarkdown.mockResolvedValue("relic-relic-mini-repo-2026-09-23.md");
    render(<App />);

    fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
    await screen.findByRole("heading", { name: /relic-mini-repo: health report/i });
    fireEvent.click(screen.getByRole("button", { name: "Export Markdown" }));

    expect(exportArtifactMarkdown).toHaveBeenCalledWith(artifactFixture.id);
    expect(
      await screen.findByText("Report exported as relic-relic-mini-repo-2026-09-23.md.")
    ).toBeVisible();
    expect(document.body.textContent).not.toMatch(/[a-z]:\\/i);
  });

  it.each(["saved", "cancelled", "failed"])(
    "waits for an outstanding native export after reopening a report (%s)",
    async (outcome) => {
      listArtifacts.mockResolvedValue([artifactSummaryFixture]);
      getArtifact.mockResolvedValue(artifactFixture);
      let finishExport: Callback<[fileName: string | null]> = () => undefined;
      let rejectExport: Callback<[reason: unknown]> = () => undefined;
      exportArtifactMarkdown
        .mockReturnValueOnce(new Promise((resolve, reject) => {
          finishExport = resolve;
          rejectExport = reject;
        }))
        .mockResolvedValueOnce("second-report.md");
      render(<App />);

      fireEvent.click(await screen.findByRole("button", { name: /^relic-mini-repo / }));
      fireEvent.click(await screen.findByRole("button", { name: "Export Markdown" }));
      expect(screen.getByRole("button", { name: "Exporting…" })).toBeDisabled();

      fireEvent.click(screen.getByRole("button", { name: "Back to reports" }));
      fireEvent.click(await screen.findByRole("button", { name: /^relic-mini-repo / }));
      const pending = await screen.findByRole("button", { name: "Exporting…" });
      expect(pending).toBeDisabled();
      fireEvent.click(pending);
      expect(exportArtifactMarkdown).toHaveBeenCalledTimes(1);

      await act(async () => {
        if (outcome === "failed") rejectExport({ code: "ExportFailed" });
        else finishExport(outcome === "saved" ? "first-report.md" : null);
      });
      expect(screen.queryByText("Report exported as first-report.md.")).not.toBeInTheDocument();
      expect(screen.queryByText("The report could not be exported.")).not.toBeInTheDocument();
      fireEvent.click(await screen.findByRole("button", { name: "Export Markdown" }));
      expect(await screen.findByText("Report exported as second-report.md.")).toBeVisible();
      expect(exportArtifactMarkdown).toHaveBeenCalledTimes(2);
    }
  );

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
});
