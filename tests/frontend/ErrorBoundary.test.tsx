import { render, screen } from "@testing-library/react";
import type { JSX } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ErrorBoundary } from "../../src/components/ErrorBoundary";

function BrokenView(): JSX.Element {
  throw new Error("simulated render failure");
}

describe("ErrorBoundary", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("shows a safe recovery surface instead of a blank window", () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);

    render(
      <ErrorBoundary>
        <BrokenView />
      </ErrorBoundary>
    );

    expect(screen.getByRole("alert")).toHaveTextContent(/interface stopped unexpectedly/i);
    expect(screen.getByRole("button", { name: /reload application/i })).toBeVisible();
    expect(document.body.textContent).not.toMatch(/simulated render failure/);
  });
});
