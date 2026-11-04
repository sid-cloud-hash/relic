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
    render(<ArtifactReport artifact={artifactFixture} onSelectOpportunity={vi.fn()} />);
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

  it("renders the six report sections as headings", () => {
    render(<ArtifactReport artifact={artifactFixture} onSelectOpportunity={vi.fn()} />);

    for (const heading of [
      "Identity",
      "Anatomy",
      "Recovered Capabilities",
      "Dormancy",
      "Signals",
      "Opportunities"
    ]) {
      expect(screen.getByRole("heading", { name: heading })).toBeVisible();
    }
  });

  it("gives every finding, capability, and opportunity a claim badge and evidence control", () => {
    render(<ArtifactReport artifact={artifactFixture} onSelectOpportunity={vi.fn()} />);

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
    render(<ArtifactReport artifact={artifactFixture} onSelectOpportunity={vi.fn()} />);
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
    render(<ArtifactReport artifact={artifact} onSelectOpportunity={vi.fn()} />);

    const card = screen
      .getByRole("heading", { name: /product direction: relicclient/i })
      .closest("article") as HTMLElement;
    fireEvent.click(within(card).getByRole("button", { name: /show evidence/i }));

    expect(within(card).getByText("Evidence unavailable")).toBeVisible();
  });

  it("shows DEMO SPECIMEN only for demo artifacts", () => {
    const { rerender } = render(
      <ArtifactReport artifact={{ ...artifactFixture, demo: true }} onSelectOpportunity={vi.fn()} />
    );
    expect(screen.getAllByText("DEMO SPECIMEN").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Generated").length).toBeGreaterThan(0);
    expect(screen.queryByText("Scanned")).not.toBeInTheDocument();

    rerender(<ArtifactReport artifact={artifactFixture} onSelectOpportunity={vi.fn()} />);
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
        onSelectOpportunity={vi.fn()}
      />
    );

    expect(screen.getByText(/no files were found in the selected folder/i)).toBeVisible();
    expect(screen.getAllByText("empty").length).toBeGreaterThan(0);
  });

  it("opens the resurrection for an opportunity", () => {
    const onSelectOpportunity = vi.fn();
    render(
      <ArtifactReport artifact={artifactFixture} onSelectOpportunity={onSelectOpportunity} />
    );

    fireEvent.click(screen.getByRole("button", { name: /open resurrection/i }));
    expect(onSelectOpportunity).toHaveBeenCalledWith(opportunityId);
  });

  it("falls back to a quiet line when no dormancy signal exists", () => {
    render(
      <ArtifactReport
        artifact={{ ...artifactFixture, findings: [artifactFixture.findings[0]] }}
        onSelectOpportunity={vi.fn()}
      />
    );

    expect(screen.getByText(/no dormancy signals recovered/i)).toBeVisible();
  });

  it("summarizes anatomy counts and evidence categories", () => {
    render(<ArtifactReport artifact={artifactFixture} onSelectOpportunity={vi.fn()} />);

    expect(screen.getByText(/3 evidence items/i)).toBeVisible();
    expect(screen.getByText(/1 recovered capability/i)).toBeVisible();
    expect(screen.getByText(/1 opportunity/i)).toBeVisible();
    expect(screen.getByText(/manifest: 1/i)).toBeVisible();
    expect(screen.getByText(/secret: 1/i)).toBeVisible();
    expect(screen.getByText(/test: 1/i)).toBeVisible();
  });
});
