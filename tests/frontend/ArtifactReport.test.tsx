import { readFileSync } from "node:fs";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ArtifactReport } from "@/features/artifact/ArtifactReport";
import { artifactFixture, opportunityId } from "./fixtures";

const fixtureSecret = readFileSync(
  "tests/fixtures/relic-mini-repo/.env.example",
  "utf8"
)
  .split("=")[1]
  .trim();

describe("ArtifactReport", () => {
  it("shows a claim type and its evidence trail", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );
    expect(screen.getByText("Hypothesis")).toBeVisible();
    // Brief conflict: every claim card has its own control, so the single-button
    // assertion is scoped to the Hypothesis opportunity card.
    const opportunityCard = screen
      .getByRole("heading", { name: /product direction: relicclient/i })
      .closest("article");
    expect(opportunityCard).not.toBeNull();
    expect(
      within(opportunityCard as HTMLElement).getByRole("button", { name: /show evidence/i })
    ).toBeEnabled();
  });

  it("renders the intelligence report sections as headings", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    for (const heading of [
      "Identity",
      "Anatomy",
      "Project Measurements",
      "Architecture & Technology",
      "Dependency Inventory",
      "Maintainability & Technical Debt",
      "Testing Maturity",
      "Potential Security Concerns",
      "Dormancy",
      "Signals",
      "Prioritized Recommendations",
      "What this report cannot verify",
      "Recovered Capabilities",
      "Opportunities"
    ]) {
      expect(screen.getByRole("heading", { name: heading })).toBeVisible();
    }
  });

  it("states measured profile values and the limits of static analysis", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    expect(screen.getByText("Primary language")).toBeVisible();
    expect(screen.getAllByText("TypeScript").length).toBeGreaterThan(0);
    expect(screen.getByText("Measured lines")).toBeVisible();
    expect(screen.getByText("42")).toBeVisible();
    expect(screen.getByText("50%")).toBeVisible();
    expect(
      screen.getByText(/no vulnerability database is queried/i)
    ).toBeVisible();
  });

  it("lists declared dependencies with their manifest locations", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    const summary = screen.getByText(/3 declared dependencies \(3 direct, 0 indirect\)/i);
    expect(summary).toBeVisible();
    fireEvent.click(summary);
    const inventory = screen.getByRole("table", { name: /declared dependencies/i });
    expect(within(inventory).getByText("ky")).toBeVisible();
    expect(within(inventory).getByText("vitest")).toBeVisible();
    expect(within(inventory).getByText("package.json:11")).toBeVisible();
    expect(within(inventory).getAllByText("Direct")).toHaveLength(3);
  });

  it("shows impact severity and the recommended next step", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    expect(screen.getAllByText("Medium impact").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Info").length).toBeGreaterThan(0);
    expect(screen.getByText(/recommended next step:/i)).toBeVisible();
    expect(
      screen.getAllByText(/confirm whether the project is still maintained/i).length
    ).toBeGreaterThan(0);

    const recommendationItems = document.querySelectorAll(".recommendation-list li");
    expect(recommendationItems).toHaveLength(1);
  });

  it("gives every finding, capability, and opportunity a claim badge and evidence control", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    const articles = document.querySelectorAll("article.claim-card");
    expect(articles.length).toBe(4);
    for (const article of articles) {
      expect(
        article.querySelector(".claim-badge"),
        "claim badge missing"
      ).not.toBeNull();
      expect(
        within(article as HTMLElement).getByRole("button", { name: /show evidence/i })
      ).toBeEnabled();
    }
  });

  it("reveals paths, line ranges, confidence, redaction status, and rule IDs", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );
    const card = screen
      .getByRole("heading", { name: /product direction: relicclient/i })
      .closest("article") as HTMLElement;

    fireEvent.click(within(card).getByRole("button", { name: /show evidence/i }));

    expect(within(card).getByText("package.json")).toBeVisible();
    expect(within(card).getByText("—")).toBeVisible();
    expect(within(card).getByText("src/client.test.ts")).toBeVisible();
    expect(within(card).getByText("1–12")).toBeVisible();
    expect(within(card).getByText(".env.example")).toBeVisible();
    expect(within(card).getByText("1")).toBeVisible();
    expect(within(card).getAllByText("0.90").length).toBeGreaterThanOrEqual(2);
    expect(within(card).getAllByText("Not redacted")).toHaveLength(2);
    expect(within(card).getByText("manifest.detect")).toBeVisible();
    expect(within(card).getByText("secret.detect")).toBeVisible();

    expect(within(card).getAllByText("Potential credential detected [REDACTED]")).toHaveLength(1);
    expect(within(card).getByText("Redacted")).toBeVisible();
    expect(document.body.textContent).not.toContain(fixtureSecret);

    fireEvent.click(within(card).getByRole("button", { name: /hide evidence/i }));
    expect(within(card).queryByText("package.json")).not.toBeInTheDocument();
  });

  it("reports missing evidence without crashing", () => {
    const artifact = {
      ...artifactFixture,
      opportunities: [
        { ...artifactFixture.opportunities[0], evidenceIds: ["evidence-missing"] }
      ]
    };
    render(
      <ArtifactReport
        artifact={artifact}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    const card = screen
      .getByRole("heading", { name: /product direction: relicclient/i })
      .closest("article") as HTMLElement;
    fireEvent.click(within(card).getByRole("button", { name: /show evidence/i }));

    expect(within(card).getByText("Evidence unavailable")).toBeVisible();
  });

  it("shows DEMO SPECIMEN only for demo artifacts", () => {
    const { rerender } = render(
      <ArtifactReport
        artifact={{ ...artifactFixture, demo: true }}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );
    expect(screen.getAllByText("DEMO SPECIMEN").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Generated").length).toBeGreaterThan(0);
    expect(screen.queryByText("Scanned")).not.toBeInTheDocument();

    rerender(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );
    expect(screen.queryByText("DEMO SPECIMEN")).not.toBeInTheDocument();
    expect(screen.getAllByText("Scanned")).toHaveLength(2);
  });

  it("names an empty folder instead of implying zero findings", () => {
    render(
      <ArtifactReport
        artifact={{
          ...artifactFixture,
          status: "empty",
          evidence: [],
          findings: [],
          capabilities: [],
          opportunities: [],
          graph: { nodes: [], edges: [] },
          resurrections: []
        }}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    expect(screen.getByText(/no files were found in the selected folder/i)).toBeVisible();
    expect(screen.getAllByText("empty").length).toBeGreaterThan(0);
  });

  it("explains why a partial artifact may be incomplete", () => {
    render(
      <ArtifactReport
        artifact={{ ...artifactFixture, status: "partial" }}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    expect(screen.getByText(/a scan limit was reached, or an entry could not be read/i)).toBeVisible();
    expect(screen.getByText(/this report may be incomplete/i)).toBeVisible();
  });

  it("opens the resurrection for an opportunity", () => {
    const onSelectOpportunity = vi.fn();
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={onSelectOpportunity}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: /open resurrection/i }));
    expect(onSelectOpportunity).toHaveBeenCalledWith(opportunityId);
  });

  it("falls back to a quiet line when no dormancy signal exists", () => {
    render(
      <ArtifactReport
        artifact={{ ...artifactFixture, findings: [artifactFixture.findings[0]] }}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    expect(screen.getByText(/no dormancy signals recovered/i)).toBeVisible();
  });

  it("summarizes anatomy counts and evidence categories", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    expect(screen.getByText(/3 evidence items/i)).toBeVisible();
    expect(screen.getByText(/1 recovered capability/i)).toBeVisible();
    expect(screen.getByText(/1 opportunity/i)).toBeVisible();
    expect(screen.getByText(/manifest: 1/i)).toBeVisible();
    expect(screen.getByText(/secret: 1/i)).toBeVisible();
    expect(screen.getByText(/test: 1/i)).toBeVisible();
  });

  it("shows an executive summary with severity counts and top recommendations", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    const summary = screen.getByRole("region", { name: /report summary/i });
    expect(within(summary).getByText(/2 findings/i)).toBeVisible();
    expect(within(summary).getByText(/1 medium/i)).toBeVisible();
    expect(
      within(summary).getByText(/confirm whether the project is still maintained/i)
    ).toBeVisible();
  });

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
    expect(within(nav).getByRole("link", { name: /identity/i })).toHaveAttribute(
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

    fireEvent.click(screen.getByRole("button", { name: "High" }));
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

    const architecture = screen
      .getByRole("heading", { name: "Architecture & Technology" })
      .closest("section") as HTMLElement;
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
});
