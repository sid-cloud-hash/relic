import { readFileSync } from "node:fs";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ArtifactReport } from "../../src/features/artifact/ArtifactReport";
import { artifactFixture, opportunityId } from "./fixtures";
import { present } from "./dom";

const fixtureSecret = readFileSync(
  "tests/fixtures/relic-mini-repo/.env.example",
  "utf8"
)
  .split("=")[1]
  .trim();

function expand(title: string): void {
  fireEvent.click(screen.getByRole("button", { name: `Expand ${title}` }));
}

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
    expand("Product ideas (experimental)");
    expect(screen.getByText("Educated guess")).toBeVisible();
    // Brief conflict: every claim card has its own control, so the single-button
    // assertion is scoped to the Hypothesis opportunity card.
    const opportunityCard = screen
      .getByRole("heading", { name: /product direction: relicclient/i })
      .closest("article");
    expect(opportunityCard).not.toBeNull();
    expect(
      within(present(opportunityCard)).getByRole("button", { name: /show evidence/i })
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
      "Security concerns",
      "Testing",
      "Dependencies",
      "Maintainability & technical debt",
      "Architecture & technology",
      "Other notes",
      "All recommendations",
      "What the app does",
      "Recent activity",
      "Measurements",
      "Identity",
      "Scan coverage",
      "What this report can’t check",
      "Product ideas (experimental)"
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

    expand("Measurements");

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

    expand("Recent activity");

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

    expand("Recent activity");
    expand("What the app does");
    expand("Product ideas (experimental)");

    const articles = document.querySelectorAll<HTMLElement>("article.claim-card");
    expect(articles.length).toBe(4);
    for (const article of articles) {
      expect(
        article.querySelector(".claim-badge"),
        "claim badge missing"
      ).not.toBeNull();
      expect(
        within(article).getByRole("button", { name: /show evidence/i })
      ).toBeEnabled();
    }
  });

  it("reveals paths, line ranges, confidence, redaction and rule IDs on hover", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );
    expand("Product ideas (experimental)");
    const card = present(
      screen.getByRole("heading", { name: /product direction: relicclient/i }).closest("article")
    );

    fireEvent.click(within(card).getByRole("button", { name: /show evidence/i }));

    expect(within(card).getByText("package.json")).toBeVisible();
    expect(within(card).getByText("—")).toBeVisible();
    expect(within(card).getByText("src/client.test.ts")).toBeVisible();
    expect(within(card).getByText("1–12")).toBeVisible();
    expect(within(card).getByText(".env.example")).toBeVisible();
    expect(within(card).getByText("1")).toBeVisible();
    expect(within(card).getAllByText("High").length).toBeGreaterThanOrEqual(2);
    expect(within(card).queryByText("Not redacted")).toBeNull();
    expect(within(card).queryByText("0.90")).toBeNull();
    expect(within(card).getByText("package.json").closest("li")).toHaveAttribute(
      "title",
      "Rule: manifest.detect"
    );
    expect(within(card).getByText(".env.example").closest("li")).toHaveAttribute(
      "title",
      "Rule: secret.detect"
    );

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
    expand("Product ideas (experimental)");

    const card = present(
      screen.getByRole("heading", { name: /product direction: relicclient/i }).closest("article")
    );
    fireEvent.click(within(card).getByRole("button", { name: /show evidence/i }));

    expect(within(card).getByText("Evidence unavailable")).toBeVisible();
  });

  it("shows SAMPLE DATA only for demo artifacts", () => {
    const { rerender } = render(
      <ArtifactReport
        artifact={{ ...artifactFixture, demo: true }}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );
    expect(screen.getAllByText("SAMPLE DATA").length).toBeGreaterThan(0);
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
    expect(screen.queryByText("SAMPLE DATA")).not.toBeInTheDocument();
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
    expand("Scan coverage");

    expect(screen.getByText(/no files were found in the selected folder/i)).toBeVisible();
    expect(screen.getAllByText("Empty").length).toBeGreaterThan(0);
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

    expect(screen.getByText(/partial scan: a limit was reached/i)).toBeVisible();
    expect(screen.getByText(/add large folders to skip and rescan/i)).toBeVisible();
  });

  it("opens the plan for a product idea", () => {
    const onSelectOpportunity = vi.fn();
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={onSelectOpportunity}
      />
    );
    expand("Product ideas (experimental)");

    fireEvent.click(screen.getByRole("button", { name: /view plan/i }));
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
    expand("Recent activity");

    expect(screen.getByText(/no activity information was found/i)).toBeVisible();
  });

  it("summarizes scan coverage and evidence categories", () => {
    render(
      <ArtifactReport
        artifact={artifactFixture}
        exportState={{ kind: "idle" }}
        onExport={vi.fn()}
        onSelectOpportunity={vi.fn()}
      />
    );

    expand("Scan coverage");

    expect(screen.getByText(/3 evidence items/i)).toBeVisible();
    expect(screen.getByText(/1 feature found/i)).toBeVisible();
    expect(screen.getByText(/1 product idea/i)).toBeVisible();
    expect(screen.getByText(/manifest: 1/i)).toBeVisible();
    expect(screen.getByText(/secret: 1/i)).toBeVisible();
    expect(screen.getByText(/test: 1/i)).toBeVisible();
  });

  it("shows a summary with impact counts and no duplicate recommendations", () => {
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
    expect(within(summary).getByText(/1 medium impact/i)).toBeVisible();
    // The top issues live in the overview; the summary no longer repeats them.
    expect(within(summary).queryByText(/confirm whether the project is still maintained/i)).toBeNull();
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
