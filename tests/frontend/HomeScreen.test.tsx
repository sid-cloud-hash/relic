import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { HomeScreen } from "@/features/home/HomeScreen";
import type { ArtifactDto } from "@/app/model";

const artifact: ArtifactDto = {
  id: "artifact-1",
  sourceName: "relic-mini-repo",
  scannedAt: "2026-09-23T10:00:00Z",
  status: "complete",
  findings: [],
  capabilities: [],
  evidence: [],
  opportunities: [],
  graph: { nodes: [], edges: [] },
  resurrections: [],
  demo: false
};

describe("HomeScreen", () => {
  it("offers excavation, the demo specimen, and the artifact list", () => {
    render(
      <HomeScreen
        artifacts={[artifact]}
        onExcavate={vi.fn()}
        onOpenDemo={vi.fn()}
        onOpenArtifact={vi.fn()}
      />
    );

    expect(screen.getByRole("button", { name: /excavate a folder/i })).toBeEnabled();
    expect(screen.getByRole("button", { name: /open demo specimen/i })).toBeEnabled();
    expect(screen.getByText("relic-mini-repo")).toBeVisible();
    expect(screen.getByRole("list")).toBeVisible();
  });

  it("opens a listed artifact", () => {
    const onOpenArtifact = vi.fn();
    render(
      <HomeScreen
        artifacts={[artifact]}
        onExcavate={vi.fn()}
        onOpenDemo={vi.fn()}
        onOpenArtifact={onOpenArtifact}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: /relic-mini-repo/i }));
    expect(onOpenArtifact).toHaveBeenCalledWith(artifact);
  });

  it("shows a quiet empty state", () => {
    render(
      <HomeScreen
        artifacts={[]}
        onExcavate={vi.fn()}
        onOpenDemo={vi.fn()}
        onOpenArtifact={vi.fn()}
      />
    );

    expect(screen.getByText(/no specimens yet/i)).toBeVisible();
  });

  it("triggers both actions", () => {
    const onExcavate = vi.fn();
    const onOpenDemo = vi.fn();
    render(
      <HomeScreen
        artifacts={[]}
        onExcavate={onExcavate}
        onOpenDemo={onOpenDemo}
        onOpenArtifact={vi.fn()}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: /excavate a folder/i }));
    fireEvent.click(screen.getByRole("button", { name: /open demo specimen/i }));
    expect(onExcavate).toHaveBeenCalledTimes(1);
    expect(onOpenDemo).toHaveBeenCalledTimes(1);
  });
});
