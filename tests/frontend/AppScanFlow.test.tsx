import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "../../src/App";
import { artifactFixture, artifactSummaryFixture } from "./fixtures";
import type { Callback } from "../../src/lib/callback";
import { demoArtifact, resetTauriMocks, tauri } from "./appHarness";

vi.mock("../../src/app/tauri", async () => (await import("./appHarness")).tauriModule);

const {
  deleteArtifact,
  loadDemo,
  listArtifacts,
  scanSource,
  selectSourceDirectory,
  takeDroppedSource
} = tauri;

describe("App scan errors, edits and rescans", () => {
  beforeEach(resetTauriMocks);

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

  it("opens only one picker until a saved-report rescan picker settles", async () => {
    listArtifacts.mockResolvedValue([artifactSummaryFixture]);
    let finish: Callback<[token: string | null]> = () => undefined;
    const pending = new Promise((resolve) => { finish = resolve; });
    selectSourceDirectory.mockReturnValue(pending);
    render(<App />);

    const rescan = await screen.findByRole("button", { name: "Rescan relic-mini-repo" });
    fireEvent.click(rescan);
    fireEvent.click(rescan);

    expect(selectSourceDirectory).toHaveBeenCalledTimes(1);
    expect(scanSource).not.toHaveBeenCalled();

    await act(async () => { finish(null); });
    fireEvent.click(rescan);
    expect(selectSourceDirectory).toHaveBeenCalledTimes(2);
    expect(scanSource).not.toHaveBeenCalled();
  });

  it("ignores a saved-report rescan selection after leaving the Reports screen", async () => {
    listArtifacts.mockResolvedValue([artifactSummaryFixture]);
    let finish: Callback<[token: string | null]> = () => undefined;
    selectSourceDirectory.mockReturnValueOnce(new Promise((resolve) => { finish = resolve; }));
    scanSource.mockResolvedValue(artifactFixture);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Rescan relic-mini-repo" }));
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    await screen.findByRole("heading", { name: "Settings" });
    await act(async () => { finish("no-longer-requested"); });

    expect(scanSource).not.toHaveBeenCalled();
    expect(screen.getByRole("heading", { name: "Settings" })).toBeVisible();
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

  it("preserves a background scan when a second folder is dropped from Saved reports", async () => {
    selectSourceDirectory.mockResolvedValue("first-token");
    let finish: Callback<[artifact: typeof artifactFixture]> = () => undefined;
    scanSource.mockReturnValueOnce(new Promise((resolve) => { finish = resolve; }));
    scanSource.mockResolvedValue(artifactFixture);
    render(<App />);

    fireEvent.click((await screen.findAllByRole("button", { name: "Scan a folder" }))[0]);
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
    await screen.findByRole("button", { name: "Cancel scan" });
    fireEvent.click(screen.getByRole("button", { name: "Reports" }));
    takeDroppedSource.mockResolvedValueOnce("second-token");

    expect(await screen.findByText("A scan is already running.")).toBeVisible();
    expect(scanSource).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("heading", { name: "Saved reports" })).toBeVisible();

    await act(async () => { finish(artifactFixture); });
    expect(screen.getByRole("button", { name: /^relic-mini-repo / })).toBeVisible();
    expect(screen.queryByText("A scan is already running.")).toBeNull();

    takeDroppedSource.mockResolvedValueOnce("third-token");
    await waitFor(() => {
      expect(scanSource).toHaveBeenLastCalledWith("third-token", [], expect.any(Function));
    }, { timeout: 3000 });
    expect(scanSource).toHaveBeenCalledTimes(2);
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
