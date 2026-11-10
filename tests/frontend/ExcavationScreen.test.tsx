import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ExcavationScreen } from "@/features/excavation/ExcavationScreen";

const phases = ["Discovering files", "Analyzing files"];

describe("ExcavationScreen", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("renders a safe scanner failure", () => {
    render(
      <ExcavationScreen state={{ kind: "error", code: "StorageFailure" }} onRetry={vi.fn()} />
    );
    expect(screen.getByText(/local artifact store/i)).toBeVisible();
    expect(screen.queryByText(/C:\\|\/Users\//)).not.toBeInTheDocument();
  });

  it("renders only the reported phases and never completes one on a timer", () => {
    vi.useFakeTimers();
    render(<ExcavationScreen state={{ kind: "running" }} onRetry={vi.fn()} />);

    for (const phase of phases) {
      expect(screen.getByText(phase)).toBeVisible();
    }

    act(() => {
      vi.advanceTimersByTime(10_000);
    });

    expect(
      screen.getAllByRole("listitem").filter((item) => item.dataset.status === "done")
    ).toHaveLength(0);
  });

  it("exposes a determinate progress bar while analyzing", () => {
    render(
      <ExcavationScreen
        state={{ kind: "running" }}
        progress={{
          phase: "analyzing",
          filesFound: 300,
          totalFiles: 1200,
          bytesFound: 1048576,
          elapsedMs: 80
        }}
        onRetry={vi.fn()}
      />
    );

    const bar = screen.getByRole("progressbar");
    expect(bar).toHaveAttribute("aria-valuenow", "300");
    expect(bar).toHaveAttribute("aria-valuemax", "1200");
    expect(bar).toHaveAttribute(
      "aria-valuetext",
      "Analyzing files: 300 of 1,200, 1.0 MiB read."
    );
  });

  it("keeps discovery indeterminate", () => {
    render(
      <ExcavationScreen
        state={{ kind: "running" }}
        progress={{
          phase: "discovering",
          filesFound: 42,
          totalFiles: 0,
          bytesFound: 1536,
          elapsedMs: 10
        }}
        onRetry={vi.fn()}
      />
    );

    expect(screen.getByRole("progressbar")).not.toHaveAttribute("aria-valuenow");
  });

  it("shows path-free discovery progress", () => {
    render(
      <ExcavationScreen
        state={{ kind: "running" }}
        progress={{
          phase: "discovering",
          filesFound: 42,
          totalFiles: 0,
          bytesFound: 1536,
          elapsedMs: 10
        }}
        onRetry={vi.fn()}
      />
    );

    expect(
      screen.getByText("Discovering files: 42 found, 1.5 KiB so far.", {
        selector: ".scan-progress"
      })
    ).toBeVisible();
    expect(screen.getByRole("status")).toHaveAttribute("aria-live", "polite");
  });

  it("throttles the live announcement without delaying the visible counts", () => {
    vi.useFakeTimers();
    const first = {
      phase: "discovering" as const,
      filesFound: 10,
      totalFiles: 0,
      bytesFound: 100,
      elapsedMs: 1
    };
    const second = {
      phase: "discovering" as const,
      filesFound: 20,
      totalFiles: 0,
      bytesFound: 200,
      elapsedMs: 2
    };
    const { rerender } = render(
      <ExcavationScreen state={{ kind: "running" }} progress={first} onRetry={vi.fn()} />
    );
    rerender(
      <ExcavationScreen state={{ kind: "running" }} progress={second} onRetry={vi.fn()} />
    );

    expect(screen.getByText(/20 found/)).toBeVisible();
    act(() => {
      vi.advanceTimersByTime(500);
    });
    expect(screen.getByRole("status")).toHaveTextContent(/20 found/);
  });

  it("shows analysis progress against the discovered total", () => {
    render(
      <ExcavationScreen
        state={{ kind: "running" }}
        progress={{
          phase: "analyzing",
          filesFound: 300,
          totalFiles: 1200,
          bytesFound: 1048576,
          elapsedMs: 80
        }}
        onRetry={vi.fn()}
      />
    );

    expect(
      screen.getByText("Analyzing files: 300 of 1,200, 1.0 MiB read.", {
        selector: ".scan-progress"
      })
    ).toBeVisible();
  });

  it("omits the progress bar until the engine reports progress", () => {
    render(<ExcavationScreen state={{ kind: "running" }} progress={null} onRetry={vi.fn()} />);

    expect(screen.queryByRole("progressbar")).toBeNull();
  });

  it.each([
    ["InvalidSource", "That folder can’t be read as a source."],
    ["InaccessibleSource", "The folder couldn’t be opened."],
    ["UnsupportedSource", "That source type isn’t supported."],
    ["InvalidOptions", "Those skip entries aren’t valid for the selected folder."],
    ["StorageFailure", "The local artifact store couldn’t be written."],
    ["ScanFailed", "The scan worker stopped before the scan completed."],
    ["ScanCancelled", "The scan was cancelled."],
    ["SomethingElse", "The scan could not be completed."],
    ["__proto__", "The scan could not be completed."],
    ["constructor", "The scan could not be completed."],
    ["toString", "The scan could not be completed."]
  ])("maps %s to friendly error copy", (code, message) => {
    render(<ExcavationScreen state={{ kind: "error", code }} onRetry={vi.fn()} />);

    expect(screen.getByRole("alert")).toHaveTextContent(message);
    expect(screen.getByRole("alert")).not.toHaveTextContent(code);
  });

  it("never leaks a path even when the error code contains one", () => {
    render(
      <ExcavationScreen state={{ kind: "error", code: "/Users/secret" }} onRetry={vi.fn()} />
    );

    expect(screen.getByRole("alert")).toHaveTextContent(/scan could not be completed/i);
    expect(document.body.textContent).not.toMatch(/\/Users\/|C:\\/);
  });

  it("retries the scan", () => {
    const onRetry = vi.fn();
    render(<ExcavationScreen state={{ kind: "error", code: "InvalidSource" }} onRetry={onRetry} />);

    fireEvent.click(screen.getByRole("button", { name: /retry scan/i }));
    expect(onRetry).toHaveBeenCalledTimes(1);
  });

  it("offers cancellation while a scan is running", () => {
    const onCancel = vi.fn();
    render(
      <ExcavationScreen state={{ kind: "running" }} onRetry={vi.fn()} onCancel={onCancel} />
    );

    fireEvent.click(screen.getByRole("button", { name: "Cancel scan" }));
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it("offers an escape from a failed scan", () => {
    const onCancel = vi.fn();
    render(
      <ExcavationScreen
        state={{ kind: "error", code: "InvalidSource" }}
        onRetry={vi.fn()}
        onCancel={onCancel}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: /choose another folder/i }));
    expect(onCancel).toHaveBeenCalledTimes(1);
  });
});
