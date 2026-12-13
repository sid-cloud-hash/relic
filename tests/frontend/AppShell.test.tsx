import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { AppShell } from "../../src/app/AppShell";

function renderShell() {
  const onHome = vi.fn();
  const onSettings = vi.fn();
  render(
    <AppShell
      crumbs={[{ label: "Vault", onClick: onHome }, { label: "Report" }]}
      onHome={onHome}
      onSettings={onSettings}
    >
      <div>Specimen content</div>
    </AppShell>
  );
  return { onHome, onSettings };
}

describe("AppShell", () => {
  it("identifies the product and its local-only posture", () => {
    renderShell();
    expect(screen.getByText("RE.LIC")).toBeInTheDocument();
    expect(screen.getByText(/offline · read-only/i)).toBeInTheDocument();
  });

  it("provides a skip link, landmarks, brand home, and current breadcrumb", () => {
    const { onHome } = renderShell();

    expect(screen.getByRole("link", { name: /skip to content/i })).toHaveAttribute(
      "href",
      "#main"
    );
    expect(screen.getByRole("main")).toHaveAttribute("id", "main");
    expect(screen.getByRole("navigation", { name: /breadcrumb/i })).toBeVisible();
    expect(screen.getByText("Report")).toHaveAttribute("aria-current", "page");

    fireEvent.click(screen.getByRole("button", { name: "RE.LIC" }));
    expect(onHome).toHaveBeenCalledTimes(1);
  });

  it("moves focus to the main landmark from the skip link", () => {
    renderShell();
    fireEvent.click(screen.getByRole("link", { name: /skip to content/i }));
    expect(screen.getByRole("main")).toHaveFocus();
    expect(window.location.hash).toBe("#main");
  });

  it("opens settings from the header", () => {
    const { onSettings } = renderShell();
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    expect(onSettings).toHaveBeenCalledTimes(1);
  });
});
