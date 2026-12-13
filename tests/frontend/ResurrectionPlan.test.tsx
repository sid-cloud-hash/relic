import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ResurrectionPlan } from "../../src/features/resurrection/ResurrectionPlan";
import { artifactFixture, resurrectionFixture } from "./fixtures";
import { present } from "./dom";

const sectionNames = [
  "Product Concept",
  "Target Customer",
  "Problem Statement",
  "Value Proposition",
  "Existing Assets",
  "Missing Pieces",
  "MVP Scope",
  "Technical Roadmap",
  "Validation Experiment",
  "Assumptions and Uncertainty",
  "Evidence Trail"
];

describe("ResurrectionPlan", () => {
  it("separates existing assets, missing work, and uncertainty", () => {
    render(<ResurrectionPlan resurrection={resurrectionFixture} evidence={artifactFixture.evidence} onBack={vi.fn()} />);
    expect(screen.getByRole("heading", { name: /existing assets/i })).toBeVisible();
    expect(screen.getByRole("heading", { name: /missing pieces/i })).toBeVisible();
    expect(screen.getByRole("heading", { name: /assumptions and uncertainty/i })).toBeVisible();
  });

  it("renders every section as a heading in the prescribed order", () => {
    render(<ResurrectionPlan resurrection={resurrectionFixture} evidence={artifactFixture.evidence} onBack={vi.fn()} />);

    const headings = screen
      .getAllByRole("heading", { level: 2 })
      .map((heading) => heading.textContent.trim());

    expect(headings).toEqual(sectionNames);
  });

  it("marks recommendation content and lists the assets, gaps, and uncertainty", () => {
    render(<ResurrectionPlan resurrection={resurrectionFixture} evidence={artifactFixture.evidence} onBack={vi.fn()} />);

    expect(screen.getByText(resurrectionFixture.title)).toBeVisible();
    expect(screen.getByText(resurrectionFixture.productConcept)).toBeVisible();
    expect(screen.getByText(resurrectionFixture.targetCustomer)).toBeVisible();
    expect(screen.getByText(resurrectionFixture.problemStatement)).toBeVisible();
    expect(screen.getByText(resurrectionFixture.valueProposition)).toBeVisible();
    expect(screen.getByText("A reusable TypeScript client module")).toBeVisible();
    expect(screen.getByText("A maintained release process")).toBeVisible();
    expect(screen.getByText("Former users still need a client library")).toBeVisible();
    expect(screen.getByText("No usage telemetry is available locally.")).toBeVisible();

    for (const heading of ["MVP Scope", "Validation Experiment"]) {
      const section = screen.getByRole("heading", { name: heading }).closest("section");
      expect(section).not.toBeNull();
      expect(within(present(section)).getByText("Suggestion")).toBeVisible();
    }
  });

  it("marks the plan itself with its claim type and confidence", () => {
    const { container } = render(
      <ResurrectionPlan resurrection={resurrectionFixture} evidence={artifactFixture.evidence} onBack={vi.fn()} />
    );

    const header = container.querySelector<HTMLElement>(".plan-header");
    expect(header).not.toBeNull();
    expect(within(present(header)).getByText("Suggestion")).toBeVisible();
    expect(within(present(header)).getByText("Confidence 0.60")).toBeVisible();
  });

  it("shows readable evidence in the trail", () => {
    render(
      <ResurrectionPlan
        resurrection={resurrectionFixture}
        evidence={artifactFixture.evidence}
        onBack={vi.fn()}
      />
    );

    expect(screen.getByText(/package\.json/)).toBeVisible();
    expect(screen.getByText(/test file detected/i)).toBeVisible();
    expect(screen.getByText(/potential credential detected/i)).toBeVisible();
    expect(screen.queryByText(/evidence id:/i)).toBeNull();
  });

  it("moves between plans", () => {
    const onPrevious = vi.fn();
    const onNext = vi.fn();
    render(
      <ResurrectionPlan
        resurrection={resurrectionFixture}
        evidence={artifactFixture.evidence}
        onBack={vi.fn()}
        onPrevious={onPrevious}
        onNext={onNext}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: /previous plan/i }));
    fireEvent.click(screen.getByRole("button", { name: /next plan/i }));

    expect(onPrevious).toHaveBeenCalledTimes(1);
    expect(onNext).toHaveBeenCalledTimes(1);
  });

  it("returns to the report", () => {
    const onBack = vi.fn();
    render(<ResurrectionPlan resurrection={resurrectionFixture} evidence={artifactFixture.evidence} onBack={onBack} />);

    fireEvent.click(screen.getByRole("button", { name: "Back to report" }));
    expect(onBack).toHaveBeenCalledTimes(1);
  });

  it("shows the demo marker only for demo data", () => {
    const { rerender } = render(
      <ResurrectionPlan resurrection={resurrectionFixture} evidence={artifactFixture.evidence} onBack={vi.fn()} />
    );
    expect(screen.queryByText("SAMPLE DATA")).not.toBeInTheDocument();

    rerender(<ResurrectionPlan resurrection={resurrectionFixture} evidence={artifactFixture.evidence} demo={false} onBack={vi.fn()} />);
    expect(screen.queryByText("SAMPLE DATA")).not.toBeInTheDocument();

    rerender(<ResurrectionPlan resurrection={resurrectionFixture} evidence={artifactFixture.evidence} demo onBack={vi.fn()} />);
    expect(screen.getByText("SAMPLE DATA")).toBeVisible();
  });

  it("never claims that a repository was analyzed or that code was scanned", () => {
    render(<ResurrectionPlan resurrection={resurrectionFixture} evidence={artifactFixture.evidence} demo onBack={vi.fn()} />);

    const copy = document.body.textContent.toLowerCase();
    expect(copy).not.toContain("your code was scanned");
    expect(copy).not.toContain("we analyzed your repository");
  });
});
