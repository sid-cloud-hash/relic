import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ExcavationScreen } from "@/features/excavation/ExcavationScreen";

const stageNames = [
  "Preparing specimen",
  "Mapping structure",
  "Recovering evidence",
  "Reconstructing capabilities",
  "Projecting opportunities"
];

describe("ExcavationScreen", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("renders a safe scanner failure", () => {
    render(
      <ExcavationScreen state={{ kind: "error", code: "LimitReached" }} onRetry={vi.fn()} />
    );
    expect(screen.getByText(/scan limit reached/i)).toBeVisible();
    expect(screen.queryByText(/C:\\|\/Users\//)).not.toBeInTheDocument();
  });

  it("renders every named stage while running", () => {
    render(<ExcavationScreen state={{ kind: "running" }} onRetry={vi.fn()} />);

    for (const name of stageNames) {
      expect(screen.getByText(name)).toBeVisible();
    }
    expect(screen.getByRole("list")).toHaveAttribute("aria-live", "polite");
    expect(screen.getByRole("list").closest("[aria-busy]")).toBeNull();
  });

  it("advances the active stage on a timer", () => {
    vi.useFakeTimers();
    render(<ExcavationScreen state={{ kind: "running" }} onRetry={vi.fn()} />);

    const stages = screen.getAllByRole("listitem");
    expect(stages[0]).toHaveAttribute("data-status", "active");

    act(() => {
      vi.advanceTimersByTime(700);
    });
    expect(stages[0]).toHaveAttribute("data-status", "done");
    expect(stages[1]).toHaveAttribute("data-status", "active");
  });

  it("keeps the final stage active while a long scan is still running", () => {
    vi.useFakeTimers();
    render(<ExcavationScreen state={{ kind: "running" }} onRetry={vi.fn()} />);

    act(() => {
      vi.advanceTimersByTime(700 * 10);
    });

    const stages = screen.getAllByRole("listitem");
    expect(stages.at(-1)).toHaveAttribute("data-status", "active");
    expect(stages.filter((stage) => stage.dataset.status === "done")).toHaveLength(
      stageNames.length - 1
    );
  });

  it.each([
    ["InvalidSource", "That folder can’t be read as a source."],
    ["InaccessibleSource", "The folder couldn’t be opened."],
    ["LimitReached", "Scan limit reached. Try a smaller folder."],
    ["UnsupportedSource", "That source type isn’t supported."],
    ["StorageFailure", "The local artifact store couldn’t be written."],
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
