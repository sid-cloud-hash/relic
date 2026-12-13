import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ArtifactReport } from "../../src/features/artifact/ArtifactReport";
import { artifactFixture } from "./fixtures";
import { present } from "./dom";
import { expand, fixtureSecret } from "./reportHelpers";

describe("ArtifactReport interactions", () => {
  it("offers a section table of contents with an active entry", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    const nav = screen.getByRole("navigation", { name: /report sections/i });
    expect(within(nav).getAllByRole("link")).toHaveLength(14);
    expect(within(nav).getByRole("link", { name: /security concerns/i })).toHaveAttribute(
      "aria-current",
      "location"
    );
  });

  it("collapses and expands a section", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    const toggle = screen.getByRole("button", {
      name: /collapse architecture & technology/i
    });
    const cardHeading = screen.getByRole("heading", { name: "Detected technology stack" });
    expect(cardHeading).toBeVisible();

    fireEvent.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(cardHeading).not.toBeVisible();

    fireEvent.click(screen.getByRole("button", { name: /expand architecture & technology/i }));
    expect(cardHeading).toBeVisible();
  });

  it("filters findings by severity and announces the count", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: "High impact" }));
    expect(screen.getByRole("status")).toHaveTextContent(/0 findings/i);
    expect(screen.getByText(/no findings match/i)).toBeVisible();
  });

  it("searches findings across sections", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    expand("Recent activity");
    fireEvent.change(screen.getByLabelText(/search findings/i), {
      target: { value: "dormancy" }
    });
    expect(screen.getByRole("heading", { name: "Signs of dormancy", level: 3 })).toBeVisible();
    expect(screen.queryByText("Detected technology stack")).toBeNull();
    expect(screen.getByRole("status")).toHaveTextContent(/1 finding/i);
  });

  it("filters dependencies and shows a direct-only view", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    fireEvent.click(screen.getByText(/3 declared dependencies/i));
    fireEvent.change(screen.getByLabelText(/filter dependencies/i), {
      target: { value: "vitest" }
    });
    expect(screen.getByText("vitest")).toBeVisible();
    expect(screen.queryByText("ky")).toBeNull();
    expect(screen.getByText(/showing 1 of 3/i)).toBeVisible();

    fireEvent.click(screen.getByLabelText(/direct dependencies only/i));
    expect(screen.getByText(/showing 1 of 3/i)).toBeVisible();
  });

  it("caps a large finding set and offers Show more", () => {
    const findings = Array.from({ length: 60 }, (_, index) => ({
      ...artifactFixture.findings[0],
      id: `finding-${index}`,
      title: `Finding ${index}`
    }));
    render(
      <ArtifactReport
        artifact={{ ...artifactFixture, findings }}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    const architecture = present(
      screen.getByRole("heading", { name: "Architecture & technology" }).closest("section")
    );
    expect(within(architecture).getAllByRole("article")).toHaveLength(50);

    fireEvent.click(within(architecture).getByRole("button", { name: /show more findings/i }));
    expect(within(architecture).getAllByRole("article")).toHaveLength(60);
  });

  it("confirms a saved export by file name without revealing a path", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "saved", fileName: "relic-relic-mini-repo-2026-09-23.md" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    expect(
      screen.getByText("Report exported as relic-relic-mini-repo-2026-09-23.md.")
    ).toBeVisible();
    expect(document.body.textContent).not.toMatch(/[a-z]:\\/i);
  });

  it("disables export while the save dialog is open", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "exporting" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    expect(screen.getByRole("button", { name: /exporting/i })).toBeDisabled();
  });

  it("reports an export failure as an alert", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "error" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    expect(screen.getByRole("alert")).toHaveTextContent(/could not be exported/i);
  });

  it("lists possible leaked credentials first in the security section, redacted only", () => {
    const secretFinding = {
      ...artifactFixture.findings[0],
      id: "finding-secret",
      ruleId: "finding.secret",
      severity: "high" as const,
      title: "Possible credential in .env.example",
      evidenceIds: ["evidence-secret"]
    };
    const riskFinding = {
      ...artifactFixture.findings[0],
      id: "finding-risk",
      ruleId: "finding.risk-pattern",
      title: "Shell command built from input"
    };
    render(
      <ArtifactReport
        artifact={{
          ...artifactFixture,
          findings: [...artifactFixture.findings, riskFinding, secretFinding]
        }}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    const security = present(
      screen.getByRole("heading", { name: "Security concerns" }).closest("section")
    );
    const block = within(security).getByRole("note", { name: "Possible leaked credentials" });
    expect(within(block).getByText(".env.example:1")).toBeVisible();
    expect(within(block).getByText("[REDACTED]")).toBeVisible();
    const titles = within(security)
      .getAllByRole("heading", { level: 3 })
      .map((heading) => heading.textContent);
    expect(titles).toEqual([
      "Possible leaked credentials",
      "Possible credential in .env.example",
      "Shell command built from input"
    ]);
    expect(document.body.textContent).not.toContain(fixtureSecret);
  });

  it("shows no credential block when no secret evidence exists", () => {
    render(
      <ArtifactReport
        artifact={{
          ...artifactFixture,
          evidence: artifactFixture.evidence.filter((item) => item.category !== "secret")
        }}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    expect(screen.queryByRole("note", { name: "Possible leaked credentials" })).toBeNull();
  });

  it("says a failed comparison couldn't be loaded", () => {
    render(
      <ArtifactReport
        artifact={{ ...artifactFixture, hasPreviousScan: true }}
        exportState={{ kind: "idle" }}
        diffState="error"
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    expect(screen.getByText("The comparison couldn’t be loaded.")).toBeVisible();
    expect(screen.queryByText(/no longer saved/i)).toBeNull();
  });

  it("offers Rescan in the header only when a handler is given", () => {
    const onRescan = vi.fn();
    const { rerender } = render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onRescan={onRescan}
        onSelectOpportunity={vi.fn()}
      />
    );
    fireEvent.click(screen.getByRole("button", { name: "Rescan relic-mini-repo" }));
    expect(onRescan).toHaveBeenCalledTimes(1);

    rerender(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );
    expect(screen.queryByRole("button", { name: /rescan/i })).toBeNull();
  });
});
