import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ResurrectionPlan } from "@/features/resurrection/ResurrectionPlan";
import { resurrectionFixture } from "./fixtures";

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
    render(<ResurrectionPlan resurrection={resurrectionFixture} onBack={vi.fn()} />);
    expect(screen.getByRole("heading", { name: /existing assets/i })).toBeVisible();
    expect(screen.getByRole("heading", { name: /missing pieces/i })).toBeVisible();
    expect(screen.getByRole("heading", { name: /assumptions and uncertainty/i })).toBeVisible();
  });

  it("renders every section as a heading in the prescribed order", () => {
    render(<ResurrectionPlan resurrection={resurrectionFixture} onBack={vi.fn()} />);

    const headings = screen
      .getAllByRole("heading", { level: 2 })
      .map((heading) => heading.textContent?.trim());

    expect(headings).toEqual(sectionNames);
  });

  it("marks recommendation content and lists the assets, gaps, and uncertainty", () => {
    render(<ResurrectionPlan resurrection={resurrectionFixture} onBack={vi.fn()} />);

    expect(screen.getByText(resurrectionFixture.title)).toBeVisible();
    expect(screen.getByText(resurrectionFixture.narrative)).toBeVisible();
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
      expect(within(section as HTMLElement).getByText("Recommendation")).toBeVisible();
    }
  });

  it("marks the plan itself with its claim type and confidence", () => {
    const { container } = render(
      <ResurrectionPlan resurrection={resurrectionFixture} onBack={vi.fn()} />
    );

    const header = container.querySelector(".plan-header");
    expect(header).not.toBeNull();
    expect(within(header as HTMLElement).getByText("Recommendation")).toBeVisible();
    expect(within(header as HTMLElement).getByText("Confidence 0.60")).toBeVisible();
  });

  it("does not repeat a narrative that is identical to the value proposition", () => {
    render(
      <ResurrectionPlan
        resurrection={{
          ...resurrectionFixture,
          narrative: resurrectionFixture.valueProposition
        }}
        onBack={vi.fn()}
      />
    );

    expect(screen.getAllByText(resurrectionFixture.valueProposition)).toHaveLength(1);
  });

  it("exposes every evidence ID behind the plan", () => {
    render(<ResurrectionPlan resurrection={resurrectionFixture} onBack={vi.fn()} />);

    for (const evidenceId of resurrectionFixture.evidenceIds) {
      expect(screen.getByText(`Evidence id: ${evidenceId}`)).toBeVisible();
    }
  });

  it("returns to the report", () => {
    const onBack = vi.fn();
    render(<ResurrectionPlan resurrection={resurrectionFixture} onBack={onBack} />);

    fireEvent.click(screen.getByRole("button", { name: "Back to report" }));
    expect(onBack).toHaveBeenCalledTimes(1);
  });

  it("shows the demo marker only for demo data", () => {
    const { rerender } = render(
      <ResurrectionPlan resurrection={resurrectionFixture} onBack={vi.fn()} />
    );
    expect(screen.queryByText("DEMO SPECIMEN")).not.toBeInTheDocument();

    rerender(<ResurrectionPlan resurrection={resurrectionFixture} demo={false} onBack={vi.fn()} />);
    expect(screen.queryByText("DEMO SPECIMEN")).not.toBeInTheDocument();

    rerender(<ResurrectionPlan resurrection={resurrectionFixture} demo onBack={vi.fn()} />);
    expect(screen.getByText("DEMO SPECIMEN")).toBeVisible();
  });

  it("never claims that a repository was analyzed or that code was scanned", () => {
    render(<ResurrectionPlan resurrection={resurrectionFixture} demo onBack={vi.fn()} />);

    const copy = (document.body.textContent ?? "").toLowerCase();
    expect(copy).not.toContain("your code was scanned");
    expect(copy).not.toContain("we analyzed your repository");
  });
});
