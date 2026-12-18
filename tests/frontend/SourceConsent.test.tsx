import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { SourceConsent } from "../../src/features/excavation/SourceConsent";
import { tauriApi } from "../../src/app/tauri";

vi.mock("../../src/app/tauri", () => ({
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
    expect(screen.getByText(/your code stays on this PC/i)).toBeVisible();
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

    await waitFor(() => {
      expect(onConfirm).toHaveBeenCalledWith("C:\\specimens\\relic-mini-repo", []);
    });
  });

  it("passes normalized exclusions alongside the chosen folder", async () => {
    const onConfirm = vi.fn();
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
    render(<SourceConsent onConfirm={onConfirm} />);

    fireEvent.change(screen.getByLabelText(/skip folders or files/i), {
      target: { value: " node_modules ,\n dist\ndist\n\n" }
    });
    fireEvent.click(screen.getByRole("button", { name: /select folder/i }));

    await waitFor(() => {
      expect(onConfirm).toHaveBeenCalledWith("C:\\specimens\\relic-mini-repo", [
        "node_modules",
        "dist"
      ]);
    });
  });

  it("rejects more exclusions than the engine accepts before opening the picker", () => {
    const onConfirm = vi.fn();
    render(<SourceConsent onConfirm={onConfirm} />);

    fireEvent.change(screen.getByLabelText(/skip folders or files/i), {
      target: { value: Array.from({ length: 33 }, (_, index) => `skip-${index}`).join("\n") }
    });
    fireEvent.click(screen.getByRole("button", { name: /select folder/i }));

    expect(screen.getByRole("alert")).toHaveTextContent(/at most 32 exclusions/i);
    expect(screen.getByRole("button", { name: /select folder/i })).toBeDisabled();
    expect(selectSourceDirectory).not.toHaveBeenCalled();
    expect(onConfirm).not.toHaveBeenCalled();
  });

  it("rejects control characters before opening the picker", () => {
    render(<SourceConsent onConfirm={vi.fn()} />);

    fireEvent.change(screen.getByLabelText(/skip folders or files/i), {
      target: { value: "bad\u0001path" }
    });

    expect(screen.getByRole("alert")).toHaveTextContent(/control characters/i);
    expect(screen.getByRole("button", { name: /select folder/i })).toBeDisabled();
    expect(selectSourceDirectory).not.toHaveBeenCalled();
  });

  it.each([
    ["x".repeat(129), /under 128 characters/i],
    ["logs\\private", /backslashes or drive letters/i],
    ["C:cache", /backslashes or drive letters/i],
    ["/etc", /relative to the selected folder/i],
    ["docs/../private", /cannot contain empty/i],
    ["docs//private", /cannot contain empty/i]
  ])("rejects the invalid exclusion %s before opening the picker", (value, message) => {
    render(<SourceConsent onConfirm={vi.fn()} />);

    fireEvent.change(screen.getByLabelText(/skip folders or files/i), {
      target: { value }
    });

    expect(screen.getByRole("alert")).toHaveTextContent(message);
    expect(screen.getByRole("button", { name: /select folder/i })).toBeDisabled();
    expect(selectSourceDirectory).not.toHaveBeenCalled();
  });

  it("passes exclusions at the length and nesting boundaries", async () => {
    const onConfirm = vi.fn();
    selectSourceDirectory.mockResolvedValue("C:\\specimens\\relic-mini-repo");
    render(<SourceConsent onConfirm={onConfirm} />);

    fireEvent.change(screen.getByLabelText(/skip folders or files/i), {
      target: { value: `${"x".repeat(128)}\npackages/app/build` }
    });
    fireEvent.click(screen.getByRole("button", { name: /select folder/i }));

    await waitFor(() => {
      expect(onConfirm).toHaveBeenCalledWith("C:\\specimens\\relic-mini-repo", [
        "x".repeat(128),
        "packages/app/build"
      ]);
    });
  });

  it("adds and removes a common exclusion chip without duplicates", () => {
    render(<SourceConsent onConfirm={vi.fn()} />);

    const chip = screen.getByRole("button", { name: "examples" });
    fireEvent.click(chip);
    expect(screen.getByLabelText(/skip folders or files/i)).toHaveValue("examples");
    expect(chip).toHaveAttribute("aria-pressed", "true");

    fireEvent.click(chip);
    expect(screen.getByLabelText(/skip folders or files/i)).toHaveValue("");
    expect(chip).toHaveAttribute("aria-pressed", "false");
  });

  it("pre-populates default exclusions once", () => {
    render(<SourceConsent onConfirm={vi.fn()} defaultExclusions={["dist", "target"]} />);

    expect(screen.getByLabelText(/skip folders or files/i)).toHaveValue("dist\ntarget");
  });

  it("waits for the folder picker and allows a new selection after cancellation", async () => {
    const onConfirm = vi.fn();
    let cancelPicker!: () => void;
    selectSourceDirectory
      .mockReturnValueOnce(new Promise((resolve) => { cancelPicker = () => { resolve(null); }; }))
      .mockResolvedValueOnce("picked-source-token");
    render(<SourceConsent onConfirm={onConfirm} />);

    fireEvent.click(screen.getByRole("button", { name: /select folder/i }));

    const pendingButton = screen.getByRole("button", { name: /opening folder picker/i });
    expect(pendingButton).toBeDisabled();
    fireEvent.click(pendingButton);
    expect(selectSourceDirectory).toHaveBeenCalledTimes(1);

    cancelPicker();
    const retryButton = await screen.findByRole("button", { name: /select folder/i });
    expect(retryButton).toBeEnabled();
    expect(onConfirm).not.toHaveBeenCalled();

    fireEvent.click(retryButton);
    await waitFor(() => {
      expect(onConfirm).toHaveBeenCalledExactlyOnceWith("picked-source-token", []);
    });
  });

  it("shows a path-free notice when the folder picker fails", async () => {
    selectSourceDirectory.mockRejectedValue({ message: "C:\\secret\\folder" });
    render(<SourceConsent onConfirm={vi.fn()} />);

    fireEvent.click(screen.getByRole("button", { name: /select folder/i }));

    expect(await screen.findByRole("status")).toHaveTextContent(/couldn’t be opened/i);
    expect(document.body.textContent).not.toMatch(/C:\\|\/Users\//);
  });

  it("explains which folders are always skipped instead of offering them as chips", () => {
    render(<SourceConsent onConfirm={vi.fn()} />);

    expect(
      screen.getByText(/dependency and build folders \(node_modules, \.git, dist, build, \.venv and similar\) are always skipped/i)
    ).toBeVisible();
    for (const name of ["node_modules", ".git", "dist", "build", "target", ".venv"]) {
      expect(screen.queryByRole("button", { name })).toBeNull();
    }
  });

  it("asks for another folder when the picker returns an unsupported source", async () => {
    selectSourceDirectory.mockRejectedValue({ code: "UnsupportedSource" });
    render(<SourceConsent onConfirm={vi.fn()} />);

    fireEvent.click(screen.getByRole("button", { name: /select folder/i }));

    expect(
      await screen.findByText("That folder can’t be scanned. Choose another one.")
    ).toBeVisible();
  });
});
