import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "@/App";
import { artifactFixture } from "./fixtures";

const { cancelScan, getArtifact, loadDemo, listArtifacts, scanSource, selectSourceDirectory } =
  vi.hoisted(() => ({
    cancelScan: vi.fn(),
    getArtifact: vi.fn(),
    loadDemo: vi.fn(),
    listArtifacts: vi.fn(),
    scanSource: vi.fn(),
    selectSourceDirectory: vi.fn()
  }));

vi.mock("@/app/tauri", () => ({
  tauriApi: {
    selectSourceDirectory,
    scanSource,
    cancelScan,
    getArtifact,
    listArtifacts,
    loadDemo
  }
}));

const demoArtifact = { ...artifactFixture, demo: true };

describe("App demo journey", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    cancelScan.mockResolvedValue(undefined);
    listArtifacts.mockResolvedValue([]);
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
    expect(screen.getByText(demoArtifact.resurrections[0].title)).toBeVisible();
    expect(screen.getAllByText("DEMO SPECIMEN").length).toBeGreaterThanOrEqual(2);
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Resurrection" })).toHaveFocus()
    );

    expect(loadDemo).toHaveBeenCalledTimes(1);
    expect(scanSource).not.toHaveBeenCalled();
    expect(selectSourceDirectory).not.toHaveBeenCalled();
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

    await waitFor(() => expect(scanSource).toHaveBeenCalledWith(selectedPath));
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

  it("refreshes the vault when returning from a scan", async () => {
    listArtifacts.mockResolvedValueOnce([]).mockResolvedValue([artifactFixture]);
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
    scanSource.mockResolvedValue(artifactFixture);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: "Excavate a folder" }));
    fireEvent.click(await screen.findByRole("button", { name: /select folder/i }));
    await screen.findByRole("heading", { name: /evidence from relic-mini-repo/i });

    fireEvent.click(screen.getByRole("button", { name: "Back to vault" }));

    await waitFor(() => expect(listArtifacts).toHaveBeenCalledTimes(2));
    expect(
      await screen.findByRole("button", { name: /relic-mini-repo/i })
    ).toBeVisible();
  });

  it("opens a saved artifact on demand from the vault", async () => {
    listArtifacts.mockResolvedValue([artifactFixture]);
    getArtifact.mockResolvedValue(artifactFixture);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: /relic-mini-repo/i }));

    expect(await screen.findByRole("heading", { name: /evidence from relic-mini-repo/i })).toBeVisible();
    expect(getArtifact).toHaveBeenCalledWith(artifactFixture.id);
    expect(scanSource).not.toHaveBeenCalled();
  });

  it("explains a vault entry that no longer resolves", async () => {
    listArtifacts.mockResolvedValueOnce([artifactFixture]).mockResolvedValue([]);
    getArtifact.mockResolvedValue(null);
    render(<App />);

    fireEvent.click(await screen.findByRole("button", { name: /relic-mini-repo/i }));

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
    expect(scanSource).toHaveBeenNthCalledWith(2, "C:\\specimens\\relic-mini-repo");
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
