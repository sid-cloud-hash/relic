import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { GraphNodeDto } from "../../src/app/model";
import { claimLabel } from "../../src/components/ClaimBadge";
import { OpportunityGraph } from "../../src/features/graph/OpportunityGraph";
import { artifactFixture, opportunityId } from "./fixtures";

describe("OpportunityGraph", () => {
  it("selects a graph node without using a generic graph canvas", () => {
    render(
      <OpportunityGraph graph={artifactFixture.graph} evidence={artifactFixture.evidence} onSelectOpportunity={vi.fn()} />
    );
    expect(screen.getByRole("img", { name: /idea map/i })).toBeVisible();
    expect(screen.getByText(/select a node to inspect its evidence links/i)).toBeVisible();
    expect(document.querySelector("canvas")).toBeNull();
  });

  it("renders a keyboard-focusable button for every node", () => {
    render(
      <OpportunityGraph graph={artifactFixture.graph} evidence={artifactFixture.evidence} onSelectOpportunity={vi.fn()} />
    );

    for (const node of artifactFixture.graph.nodes) {
      const button = screen.getByRole("button", {
        // Accessible name is "<label>, <kind>, <claim>"; compare as plain text.
        name: (name) => {
          const prefix = `${node.label}, `;
          const suffix = `, ${claimLabel(node.claimType)}`;
          return (
            name.length > prefix.length + suffix.length &&
            name.startsWith(prefix) &&
            name.endsWith(suffix)
          );
        }
      });
      expect(button).toHaveAttribute("title", node.label);
      expect(button).toBeEnabled();
      expect(button.tagName).toBe("BUTTON");
    }
  });

  it("shows a product node's evidence, focuses the drawer and opens its plan", () => {
    const onSelectOpportunity = vi.fn();
    render(
      <OpportunityGraph graph={artifactFixture.graph} evidence={artifactFixture.evidence} onSelectOpportunity={onSelectOpportunity} />
    );

    const product = screen.getByRole("button", {
      name: /relicclient revival kit, product idea, educated guess/i
    });
    fireEvent.click(product);

    expect(product).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText("Educated guess")).toBeVisible();
    expect(screen.getByText("Confidence: Medium")).toBeVisible();
    expect(screen.getByRole("heading", { level: 3, name: "RelicClient revival kit" })).toHaveFocus();
    expect(document.querySelector(".graph-drawer")).not.toHaveAttribute("aria-live");
    expect(screen.getByText(/package\.json/)).toBeVisible();
    expect(screen.getByText(/detected npm package manifest/i)).toBeVisible();
    expect(screen.getByText(/src\/client\.test\.ts/)).toBeVisible();
    expect(screen.queryByText(/evidence id/i)).toBeNull();
    expect(screen.queryByText("evidence-manifest")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: /view plan/i }));
    expect(onSelectOpportunity).toHaveBeenCalledWith(opportunityId);

    fireEvent.click(screen.getByRole("button", { name: "Close details" }));
    expect(product).toHaveFocus();
  });

  it("does not offer a plan for a capability node", () => {
    render(
      <OpportunityGraph graph={artifactFixture.graph} evidence={artifactFixture.evidence} onSelectOpportunity={vi.fn()} />
    );

    fireEvent.click(
      screen.getByRole("button", { name: /^relicclient, feature, inferred$/i })
    );

    expect(screen.getByText(/test file detected/i)).toBeVisible();
    expect(
      screen.queryByRole("button", { name: /view plan/i })
    ).not.toBeInTheDocument();
  });

  it("selects a node with the Enter key", () => {
    render(
      <OpportunityGraph graph={artifactFixture.graph} evidence={artifactFixture.evidence} onSelectOpportunity={vi.fn()} />
    );

    const problem = screen.getByRole("button", {
      name: /dormant client maintenance, problem, inferred/i
    });
    fireEvent.keyDown(problem, { key: "Enter" });

    expect(problem).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText("Confidence: Medium")).toBeVisible();
  });

  it("shows a prompt until a node is selected", () => {
    render(
      <OpportunityGraph graph={artifactFixture.graph} evidence={artifactFixture.evidence} onSelectOpportunity={vi.fn()} />
    );

    expect(
      screen.getByText(/select a node to inspect its evidence links/i)
    ).toBeVisible();
  });

  it("keeps the SVG presentational", () => {
    const { container } = render(
      <OpportunityGraph graph={artifactFixture.graph} evidence={artifactFixture.evidence} onSelectOpportunity={vi.fn()} />
    );

    const svg = container.querySelector("svg");
    expect(svg).not.toBeNull();
    expect(svg).toHaveAttribute("aria-hidden", "true");
  });

  it("draws one arrowheaded path for every edge", () => {
    const { container } = render(
      <OpportunityGraph graph={artifactFixture.graph} evidence={artifactFixture.evidence} onSelectOpportunity={vi.fn()} />
    );

    const paths = Array.from(container.querySelectorAll("path[data-edge-id]"));
    expect(paths).toHaveLength(artifactFixture.graph.edges.length);
    const byId = new Map(paths.map((path) => [path.getAttribute("data-edge-id"), path]));

    for (const edge of artifactFixture.graph.edges) {
      const path = byId.get(edge.id);
      expect(path, `missing edge ${edge.id}`).toBeDefined();
      expect(path?.getAttribute("marker-end")).toBe("url(#graph-arrow)");
      expect(path?.getAttribute("d")).toMatch(/^M /);
    }
  });

  it("grows the canvas and spaces a crowded layer", () => {
    const capabilities: GraphNodeDto[] = Array.from({ length: 12 }, (_, index) => ({
      id: `capability:${index}`,
      kind: "capability",
      label: `Capability ${index}`,
      claimType: "InferredInsight",
      confidence: 0.7,
      evidenceIds: ["evidence-test"],
      findingIds: [],
      opportunityIds: []
    }));
    const graph = {
      nodes: [artifactFixture.graph.nodes[0], ...capabilities],
      edges: []
    };

    const { container } = render(
      <OpportunityGraph
        graph={graph}
        evidence={artifactFixture.evidence}
        onSelectOpportunity={vi.fn()}
      />
    );

    const svg = container.querySelector("svg");
    expect(svg).not.toBeNull();
    const viewBox = (svg?.getAttribute("viewBox") ?? "").split(/\s+/).map(Number);
    const height = viewBox[3];
    expect(height).toBeGreaterThan(620);
    expect(container.querySelector(".graph-canvas")).toHaveStyle({
      aspectRatio: `1400 / ${height}`
    });

    const tops = Array.from(
      container.querySelectorAll<HTMLButtonElement>('button[data-kind="capability"]'),
      (node) => (Number.parseFloat(node.style.top) / 100) * height
    ).sort((left, right) => left - right);

    expect(tops).toHaveLength(12);
    let previous = tops[0];
    for (const top of tops.slice(1)) {
      expect(top - previous).toBeGreaterThanOrEqual(44);
      previous = top;
    }
  });
});
