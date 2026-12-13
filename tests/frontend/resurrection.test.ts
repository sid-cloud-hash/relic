import { describe, expect, it } from "vitest";
import type { EvidenceDto } from "@/app/model";
import {
  buildAgentPrompt,
  buildExecutiveBrief,
  buildRunbook,
  detectedStack,
  readinessSummary,
  topBlockers
} from "@/lib/resurrection";
import { artifactFixture } from "./fixtures";

const evidenceById = new Map<string, EvidenceDto>(
  artifactFixture.evidence.map((item) => [item.id, item])
);

describe("resurrection brief", () => {
  it("detects the stack and entry points from the stored scan", () => {
    expect(detectedStack(artifactFixture)).toEqual(["TypeScript", "Node.js / npm"]);
    expect(buildExecutiveBrief(artifactFixture, evidenceById).entryPoints).toBe(1);
  });

  it("scores readiness and exposes gaps as signals", () => {
    const readiness = readinessSummary(artifactFixture);
    expect(readiness.score).toBeGreaterThanOrEqual(0);
    expect(readiness.score).toBeLessThanOrEqual(100);
    expect(readiness.signals.some((signal) => signal.label === "Test coverage signal")).toBe(true);
    expect(readiness.signals.find((signal) => signal.label === "Documentation")?.ok).toBe(true);
  });

  it("ranks actionable blockers above informational findings", () => {
    const blockers = topBlockers(artifactFixture);
    expect(blockers.every((finding) => finding.recommendation !== "")).toBe(true);
    expect(blockers.some((finding) => finding.severity === "info")).toBe(false);
  });

  it("builds an ordered runbook that ends with a rescan", () => {
    const runbook = buildRunbook(artifactFixture, evidenceById);
    expect(runbook.length).toBeGreaterThan(0);
    expect(runbook[runbook.length - 1].id).toBe("rescan");
    expect(runbook.some((step) => step.evidencePaths.includes("package.json"))).toBe(true);
  });

  it("emits a paste-ready prompt with relative evidence paths only", () => {
    const brief = buildExecutiveBrief(artifactFixture, evidenceById);
    const prompt = buildAgentPrompt(artifactFixture, brief, evidenceById);

    expect(prompt).toContain("# Resurrection SPEC: relic-mini-repo");
    expect(prompt).toContain("## Resurrection runbook");
    expect(prompt).toContain("package.json");
    expect(prompt).toContain("Do not run untrusted scripts");
    expect(prompt).not.toMatch(/[a-z]:\\/i);
    expect(prompt).not.toContain("C:\\");
  });
});
