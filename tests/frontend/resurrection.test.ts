import { describe, expect, it } from "vitest";
import type { EvidenceDto } from "../../src/app/model";
import {
  buildAgentPrompt,
  buildExecutiveBrief,
  buildRunbook,
  detectedStack,
  readinessSummary,
  topBlockers
} from "../../src/lib/resurrection";
import { artifactFixture } from "./fixtures";

const noCredentials = {
  ...artifactFixture,
  evidence: artifactFixture.evidence.filter((item) => item.category !== "secret")
};
const fixtureProfile = noCredentials.profile;
if (!fixtureProfile) {
  throw new Error("artifactFixture must include a profile");
}
// A tidy project: tests, docs, an entry point, no findings, complete scan.
const healthy = {
  ...noCredentials,
  findings: [],
  profile: { ...fixtureProfile, testFiles: 4, testRatio: 0.5, documentationFiles: 2 }
};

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
    expect(readiness.signals.some((signal) => signal.label === "Tests present")).toBe(true);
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

    expect(prompt).toContain("# Fix-it SPEC: relic-mini-repo");
    expect(prompt).toContain("## Fix-it plan");
    expect(prompt).toContain("package.json");
    expect(prompt).toContain("Do not run untrusted scripts");
    expect(prompt).not.toMatch(/[a-z]:\\/i);
    expect(prompt).not.toContain("C:\\");
  });

  it("caps the score below Good and flags files with possible leaked credentials", () => {
    const clean = readinessSummary(healthy);
    expect(clean.label).toBe("Good");
    expect(clean.signals.find((signal) => signal.label === "Possible leaked credentials")?.ok).toBe(
      true
    );

    const leaked = readinessSummary({ ...healthy, evidence: artifactFixture.evidence });
    expect(leaked.score).toBeLessThan(75);
    expect(leaked.label).not.toBe("Good");
    const signal = leaked.signals.find((item) => item.label === "Possible leaked credentials");
    expect(signal).toMatchObject({ ok: false, detail: "1 file" });
  });

  it("raises the credential step to high impact with the leaked file paths", () => {
    const step = buildRunbook(artifactFixture, evidenceById).find((item) => item.id === "secrets");
    expect(step?.severity).toBe("high");
    expect(step?.evidencePaths).toEqual([".env.example"]);
    expect(buildRunbook(noCredentials, evidenceById).some((item) => item.id === "secrets")).toBe(
      false
    );
  });
});
