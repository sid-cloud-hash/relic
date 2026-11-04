import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { SourceConsent } from "@/features/excavation/SourceConsent";
import { tauriApi } from "@/app/tauri";

vi.mock("@/app/tauri", () => ({
  tauriApi: {
    selectSourceDirectory: vi.fn()
  }
}));

const selectSourceDirectory = vi.mocked(tauriApi.selectSourceDirectory);

beforeEach(() => {
  selectSourceDirectory.mockReset();
});

describe("SourceConsent", () => {
  it("states that source code remains local before excavation", () => {
    render(<SourceConsent onConfirm={vi.fn()} />);
    expect(screen.getByText(/source code remains on this device/i)).toBeVisible();
    expect(screen.getByRole("button", { name: /select folder/i })).toBeEnabled();
  });

  it("lists the scan limits and the no-execution promise", () => {
    render(<SourceConsent onConfirm={vi.fn()} />);

    expect(screen.getByText(/5,000 files/i)).toBeVisible();
    expect(screen.getByText(/1 MiB per file/i)).toBeVisible();
    expect(screen.getByText(/64 MiB total/i)).toBeVisible();
    expect(screen.getByText(/depth 32/i)).toBeVisible();
    expect(screen.getByText(/never runs your code/i)).toBeVisible();
  });

  it("passes the chosen folder to onConfirm", async () => {
    const onConfirm = vi.fn();
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
    render(<SourceConsent onConfirm={onConfirm} />);

    fireEvent.click(screen.getByRole("button", { name: /select folder/i }));

    await waitFor(() =>
      expect(onConfirm).toHaveBeenCalledWith("C:\\specimens\\relic-mini-repo")
    );
  });

  it("does nothing when the folder picker is cancelled", async () => {
    const onConfirm = vi.fn();
    selectSourceDirectory.mockResolvedValue(null);
    render(<SourceConsent onConfirm={onConfirm} />);

    fireEvent.click(screen.getByRole("button", { name: /select folder/i }));

    await waitFor(() => expect(selectSourceDirectory).toHaveBeenCalled());
    expect(onConfirm).not.toHaveBeenCalled();
  });

  it("shows a path-free notice when the folder picker fails", async () => {
    selectSourceDirectory.mockRejectedValue({ message: "C:\\secret\\folder" });
    render(<SourceConsent onConfirm={vi.fn()} />);

    fireEvent.click(screen.getByRole("button", { name: /select folder/i }));

    expect(await screen.findByRole("status")).toHaveTextContent(/couldn’t be opened/i);
    expect(document.body.textContent).not.toMatch(/C:\\|\/Users\//);
  });
});
