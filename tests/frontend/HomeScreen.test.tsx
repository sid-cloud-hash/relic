import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { HomeScreen } from "@/features/home/HomeScreen";
import type { ArtifactSummaryDto } from "@/app/model";

const artifact: ArtifactSummaryDto = {
  id: "artifact-1",
  sourceName: "relic-mini-repo",
  scannedAt: "2026-09-23T10:00:00Z",
  status: "complete",
  findingCount: 0,
  highSeverityCount: 0,
  hasPreviousScan: false
};

const older: ArtifactSummaryDto = {
  id: "artifact-older",
  sourceName: "relic-client",
  scannedAt: "2026-09-01T08:00:00Z",
  status: "complete",
  findingCount: 1,
  highSeverityCount: 0,
  hasPreviousScan: false
};

const newer: ArtifactSummaryDto = {
  id: "artifact-newer",
  sourceName: "relic-server",
  scannedAt: "2026-09-23T10:00:00Z",
  status: "partial",
  findingCount: 2,
  highSeverityCount: 1,
  hasPreviousScan: false
};

const handlers = {
  onExcavate: vi.fn(),
  onOpenDemo: vi.fn(),
  onOpenArtifact: vi.fn(),
  onDeleteArtifact: vi.fn(),
  onRetry: vi.fn()
};

function renderHome(
  artifacts: ArtifactSummaryDto[],
  overrides: Partial<Parameters<typeof HomeScreen>[0]> = {}
) {
  return render(
    <HomeScreen artifacts={artifacts} loading={false} error={null} {...handlers} {...overrides} />
  );
}

describe("HomeScreen", () => {
  it("offers excavation, the demo specimen, and the artifact list", () => {
    renderHome([artifact]);

    expect(screen.getByRole("button", { name: /excavate a folder/i })).toBeEnabled();
    expect(screen.getByRole("button", { name: /open demo specimen/i })).toBeEnabled();
    expect(screen.getByText("relic-mini-repo")).toBeVisible();
    expect(screen.getByRole("list")).toBeVisible();
  });

  it("opens a listed artifact", () => {
    const onOpenArtifact = vi.fn();
    renderHome([artifact], { onOpenArtifact });

    fireEvent.click(screen.getByRole("button", { name: /^relic-mini-repo / }));
    expect(onOpenArtifact).toHaveBeenCalledWith(artifact);
  });

  it("shows a quiet empty state", () => {
    renderHome([]);

    expect(screen.getByText(/no specimens yet/i)).toBeVisible();
  });

  it("triggers both actions", () => {
    const onExcavate = vi.fn();
    const onOpenDemo = vi.fn();
    renderHome([], { onExcavate, onOpenDemo });

    fireEvent.click(screen.getByRole("button", { name: /excavate a folder/i }));
    fireEvent.click(screen.getByRole("button", { name: /open demo specimen/i }));
    expect(onExcavate).toHaveBeenCalledTimes(1);
    expect(onOpenDemo).toHaveBeenCalledTimes(1);
  });

  it("requires inline confirmation before deleting an artifact", () => {
    const onDeleteArtifact = vi.fn();
    renderHome([artifact], { onDeleteArtifact });

    fireEvent.click(screen.getByRole("button", { name: /delete relic-mini-repo/i }));
    expect(onDeleteArtifact).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("button", { name: "Delete artifact" })).toBeNull();
    expect(onDeleteArtifact).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: /delete relic-mini-repo/i }));
    fireEvent.click(screen.getByRole("button", { name: "Delete artifact" }));
    expect(onDeleteArtifact).toHaveBeenCalledWith(artifact);
  });

  it("shows a loading state before the vault resolves", () => {
    renderHome([], { loading: true });

    expect(screen.getByRole("status", { name: /loading artifacts/i })).toBeVisible();
    expect(screen.getByRole("heading", { name: "Local artifacts" }).closest("section")).toHaveAttribute(
      "aria-busy",
      "true"
    );
  });

  it("filters and sorts artifacts", () => {
    renderHome([older, newer]);

    fireEvent.change(screen.getByLabelText(/search artifacts/i), {
      target: { value: "client" }
    });
    expect(screen.getByText("relic-client")).toBeVisible();
    expect(screen.queryByText("relic-server")).toBeNull();

    fireEvent.change(screen.getByLabelText(/search artifacts/i), { target: { value: "" } });
    fireEvent.change(screen.getByLabelText(/sort artifacts/i), { target: { value: "name" } });
    expect(screen.getAllByRole("listitem")[0]).toHaveTextContent("relic-client");

    fireEvent.change(screen.getByLabelText(/sort artifacts/i), { target: { value: "status" } });
    expect(screen.getAllByRole("listitem")[0]).toHaveTextContent("relic-server");
  });

  it("shows counts and a friendly date", () => {
    renderHome([newer]);

    expect(screen.getByText(/23 Sep 2026/, { selector: "time" })).toBeVisible();
    expect(screen.getByText(/2 findings/i)).toBeVisible();
    expect(screen.getByText(/1 high/i)).toBeVisible();
    expect(screen.getByText("Partial", { selector: ".status-badge" })).toBeVisible();
  });

  it("focuses the safe action when deletion is requested", () => {
    renderHome([newer]);

    fireEvent.click(screen.getByRole("button", { name: /delete relic-server/i }));
    expect(screen.getByRole("alertdialog")).toBeVisible();
    expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();

    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.getByRole("button", { name: /delete relic-server/i })).toHaveFocus();
  });

  it("explains when a search has no matches", () => {
    renderHome([artifact]);

    fireEvent.change(screen.getByLabelText(/search artifacts/i), {
      target: { value: "nothing-matches" }
    });
    expect(screen.getByText(/no artifacts match/i)).toBeVisible();
  });

  it("renders only the filtered rows when searching a large vault", () => {
    const many = Array.from({ length: 300 }, (_, index) => ({
      ...artifact,
      id: `artifact-${index}`,
      sourceName: `repo-${index}`
    }));
    renderHome(many);

    expect(document.querySelectorAll(".vault-list .vault-row")).toHaveLength(300);

    fireEvent.change(screen.getByLabelText(/search artifacts/i), {
      target: { value: "repo-299" }
    });

    expect(document.querySelectorAll(".vault-list .vault-row")).toHaveLength(1);
    expect(screen.getByText("repo-299")).toBeVisible();
  });

  it("shows an error with retry", () => {
    const onRetry = vi.fn();
    renderHome([], {
      error: "The local artifact vault couldn’t be read.",
      onRetry
    });

    expect(screen.getByRole("alert")).toHaveTextContent(/couldn’t be read/i);
    fireEvent.click(screen.getByRole("button", { name: /retry/i }));
    expect(onRetry).toHaveBeenCalledTimes(1);
  });
});
