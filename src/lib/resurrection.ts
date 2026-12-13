import type { ArtifactDto, EvidenceDto, FindingDto, Severity } from "../app/model";
import { isCredentialEvidence } from "./evidence";

export type ReadinessTone = "strong" | "fair" | "weak";

export interface ReadinessSignal {
  label: string;
  detail: string;
  ok: boolean;
}

export interface ReadinessSummary {
  score: number;
  tone: ReadinessTone;
  label: string;
  signals: ReadinessSignal[];
}

export interface RunbookStep {
  id: string;
  title: string;
  detail: string;
  severity: Severity;
  evidencePaths: string[];
}

export interface ExecutiveBrief {
  stack: string[];
  entryPoints: number;
  readiness: ReadinessSummary;
  blockers: FindingDto[];
  runbook: RunbookStep[];
}

const ECOSYSTEM_LABELS: Record<string, string> = {
  npm: "Node.js / npm",
  cargo: "Rust / Cargo",
  pypi: "Python / PyPI",
  go: "Go modules",
  nuget: ".NET / NuGet",
  maven: "Java / Maven",
  gradle: "Java / Gradle",
  rubygems: "Ruby / RubyGems",
  composer: "PHP / Composer",
  pub: "Dart / pub",
  swift: "Swift packages"
};

const TEST_RULES = new Set(["finding.tests-missing", "finding.test-ratio"]);
const DOC_RULE = "finding.documentation";
const RISK_RULE = "finding.risk-pattern";
const LEAK_RULE_ID = "finding.secret";
const SECURITY_RULES = new Set([RISK_RULE, LEAK_RULE_ID]);
// Highest score a project with possible leaked credentials can get: below "Good".
const CREDENTIAL_SCORE_CAP = 74;

function credentialPaths(artifact: ArtifactDto): string[] {
  return [
    ...new Set(artifact.evidence.filter(isCredentialEvidence).map((item) => item.relativePath))
  ];
}

function severityRank(severity: Severity): number {
  switch (severity) {
    case "high":
      return 3;
    case "medium":
      return 2;
    case "low":
      return 1;
    case "info":
      return 0;
  }
}

function relativePaths(findings: FindingDto[], evidenceById: Map<string, EvidenceDto>): string[] {
  const paths = new Set<string>();
  for (const finding of findings) {
    for (const id of finding.evidenceIds) {
      const item = evidenceById.get(id);
      if (item) {
        paths.add(item.relativePath);
      }
    }
  }
  return [...paths].slice(0, 6);
}

function byImpact(left: FindingDto, right: FindingDto): number {
  return (
    severityRank(right.severity) - severityRank(left.severity) ||
    right.confidence - left.confidence
  );
}

export function detectedStack(artifact: ArtifactDto): string[] {
  const labels: string[] = [];
  if (artifact.profile?.primaryLanguage && artifact.profile.primaryLanguage !== "Not determined") {
    labels.push(artifact.profile.primaryLanguage);
  }
  const ecosystems = new Map<string, string>();
  for (const dependency of artifact.dependencies) {
    const label = ECOSYSTEM_LABELS[dependency.ecosystem.toLowerCase()];
    if (label) {
      ecosystems.set(label, label);
    }
  }
  return [...labels, ...ecosystems.keys()].slice(0, 6);
}

export function topBlockers(artifact: ArtifactDto, limit = 3): FindingDto[] {
  const actionable = artifact.findings
    .filter((finding) => finding.recommendation.trim() !== "")
    .slice()
    .sort(byImpact);
  const meaningful = actionable.filter((finding) => finding.severity !== "info");
  return (meaningful.length > 0 ? meaningful : actionable).slice(0, limit);
}

export function readinessSummary(artifact: ArtifactDto): ReadinessSummary {
  const profile = artifact.profile;
  const high = artifact.findings.filter((finding) => finding.severity === "high").length;
  const risk = artifact.findings.filter((finding) => SECURITY_RULES.has(finding.ruleId)).length;
  const highRisk = artifact.findings.filter(
    (finding) => SECURITY_RULES.has(finding.ruleId) && finding.severity === "high"
  ).length;
  const leakedFiles = credentialPaths(artifact).length;
  const testFiles = profile?.testFiles ?? 0;
  const testRatio = profile?.testRatio ?? 0;
  const docs = profile?.documentationFiles ?? 0;
  const entryPoints = profile?.entryPoints ?? 0;

  const testPoints =
    testFiles === 0 ? 0 : testRatio >= 0.25 ? 25 : Math.max(10, Math.round(testRatio * 100));
  const docPoints = docs > 0 ? 15 : 0;
  const entryPointsScore = entryPoints > 0 ? 15 : 0;
  const findingPoints = Math.max(0, 20 - high * 7);
  const securityPoints = Math.max(0, 15 - highRisk * 8 - Math.max(0, risk - highRisk) * 3);
  const completeness =
    artifact.status === "complete" ? 10 : artifact.status === "partial" ? 4 : 0;
  const score = Math.max(
    0,
    Math.min(
      leakedFiles > 0 ? CREDENTIAL_SCORE_CAP : 100,
      testPoints + docPoints + entryPointsScore + findingPoints + securityPoints + completeness
    )
  );

  const signals: ReadinessSignal[] = [
    {
      label: "Possible leaked credentials",
      detail:
        leakedFiles === 0
          ? "No credential markers found."
          : `${leakedFiles} file${leakedFiles === 1 ? "" : "s"}`,
      ok: leakedFiles === 0
    },
    {
      label: "Tests present",
      detail:
        testFiles > 0
          ? `${testFiles} test file${testFiles === 1 ? "" : "s"} (${Math.round(testRatio * 100)}% of code files)`
          : "No test files were found.",
      ok: testFiles > 0
    },
    {
      label: "Documentation",
      detail: docs > 0 ? `${docs} documentation file${docs === 1 ? "" : "s"}` : "No documentation files were found.",
      ok: docs > 0
    },
    {
      label: "Entry points",
      detail:
        entryPoints > 0
          ? `${entryPoints} entry point${entryPoints === 1 ? "" : "s"} detected`
          : "No entry point was detected.",
      ok: entryPoints > 0
    },
    {
      label: "High-impact findings",
      detail: high === 0 ? "No high-impact findings." : `${high} high-impact finding${high === 1 ? "" : "s"} to review.`,
      ok: high === 0
    },
    {
      label: "Risk patterns",
      detail: risk === 0 ? "No risky source patterns matched." : `${risk} source pattern${risk === 1 ? "" : "s"} need review.`,
      ok: risk === 0
    },
    {
      label: "Scan completeness",
      detail:
        artifact.status === "complete"
          ? "The scan completed within its limits."
          : artifact.status === "partial"
            ? "A scan limit was reached; some evidence may be missing."
            : "No files were recovered.",
      ok: artifact.status === "complete"
    }
  ];

  const tone: ReadinessTone = score >= 75 ? "strong" : score >= 50 ? "fair" : "weak";
  return {
    score,
    tone,
    label:
      tone === "strong"
        ? "Good"
        : tone === "fair"
          ? "Needs work"
          : "At risk",
    signals
  };
}

export function buildRunbook(
  artifact: ArtifactDto,
  evidenceById: Map<string, EvidenceDto>
): RunbookStep[] {
  const blockers = topBlockers(artifact, 5);
  const steps: RunbookStep[] = [];
  const profile = artifact.profile;
  const highBlockers = blockers.filter((finding) => finding.severity === "high");
  const security = artifact.findings.filter((finding) => SECURITY_RULES.has(finding.ruleId));
  const secrets = credentialPaths(artifact);
  const testFindings = artifact.findings.filter((finding) => TEST_RULES.has(finding.ruleId));
  const docFindings = artifact.findings.filter((finding) => finding.ruleId === DOC_RULE);
  const dependencyFindings = artifact.findings.filter((finding) =>
    finding.ruleId.startsWith("dependency.")
  );

  steps.push({
    id: "triage",
    title: "Triage the highest-impact findings",
    detail:
      blockers.length > 0
        ? `Start with: ${blockers.map((finding) => finding.title).join("; ")}.`
        : "No actionable findings were produced. Confirm the scan limits were sufficient.",
    severity: highBlockers.length > 0 ? "high" : "medium",
    evidencePaths: relativePaths(blockers, evidenceById)
  });

  if (security.length > 0 || secrets.length > 0) {
    steps.push({
      id: "secrets",
      title:
        secrets.length > 0
          ? "Rotate possible leaked credentials"
          : "Review risky code patterns",
      detail:
        "Open each flagged file and confirm whether the match is a live credential or risky call. RE.LIC stored only a redacted marker, never the value. Rotate anything real, move it to an environment variable or secret store, and remove it from Git history before publishing.",
      severity:
        secrets.length > 0 || highBlockers.some((finding) => SECURITY_RULES.has(finding.ruleId))
          ? "high"
          : "medium",
      evidencePaths: [...new Set([...secrets, ...relativePaths(security, evidenceById)])].slice(0, 6)
    });
  }

  const testFiles = profile?.testFiles ?? 0;
  if (testFiles === 0 || testFindings.length > 0) {
    steps.push({
      id: "tests",
      title: "Add a runnable test",
      detail:
        "Add the smallest test that exercises the primary entry point, wire it into one documented command, and make it pass before changing behavior. The scan counts test files; it does not run them.",
      severity: testFindings.some((finding) => finding.severity === "high") ? "high" : "medium",
      evidencePaths: relativePaths(testFindings, evidenceById)
    });
  }

  const docs = profile?.documentationFiles ?? 0;
  if (docs === 0 || docFindings.length > 0) {
    steps.push({
      id: "docs",
      title: "Write a minimal README and setup path",
      detail:
        "Document prerequisites, the build command, the test command, and one example invocation. New contributors and coding agents need this before changing code.",
      severity: "medium",
      evidencePaths: relativePaths(docFindings, evidenceById)
    });
  }

  if (dependencyFindings.length > 0 || artifact.dependencies.length > 0) {
    steps.push({
      id: "dependencies",
      title: "Audit and pin declared dependencies",
      detail:
        "Review direct runtime dependencies, restore a lockfile if it is missing, and remove unused packages. No vulnerability database was queried, so treat this as inventory rather than a security verdict.",
      severity: dependencyFindings.some((finding) => finding.severity === "high") ? "high" : "low",
      evidencePaths: relativePaths(dependencyFindings, evidenceById)
    });
  }

  const entryPoints = profile?.entryPoints ?? 0;
  steps.push({
    id: "build",
    title: entryPoints > 0 ? "Verify the build and entry point" : "Identify and document the entry point",
    detail:
      entryPoints > 0
        ? "Run the documented build command from a clean checkout and start the detected entry point. The scan did not execute code."
        : "Find the executable path or public API surface, then document how to start it. The scan could not infer an entry point.",
    severity: entryPoints > 0 ? "low" : "medium",
    evidencePaths: relativePaths(artifact.findings.filter((finding) => finding.ruleId.startsWith("stack.")), evidenceById)
  });

  steps.push({
    id: "rescan",
    title: "Rescan and compare",
    detail:
      "Rescan the folder after your fixes. The new report lists what was added and resolved since this scan.",
    severity: "low",
    evidencePaths: []
  });

  return steps;
}

export function buildExecutiveBrief(
  artifact: ArtifactDto,
  evidenceById: Map<string, EvidenceDto>
): ExecutiveBrief {
  return {
    stack: detectedStack(artifact),
    entryPoints: artifact.profile?.entryPoints ?? 0,
    readiness: readinessSummary(artifact),
    blockers: topBlockers(artifact),
    runbook: buildRunbook(artifact, evidenceById)
  };
}

/// Produces a paste-ready SPEC.md for a coding agent. Only relative paths and
/// already-redacted observations reach the text.
export function buildAgentPrompt(
  artifact: ArtifactDto,
  brief: ExecutiveBrief,
  evidenceById: Map<string, EvidenceDto>
): string {
  const lines: string[] = [];
  lines.push(`# Fix-it SPEC: ${artifact.sourceName}`);
  lines.push("");
  lines.push(
    "You are fixing issues found by a RE.LIC health check of a local project. Treat this document as the source of truth for the first repair pass."
  );
  lines.push("");
  lines.push("## Current state");
  lines.push(`- Source: ${artifact.sourceName}`);
  lines.push(`- Scanned: ${artifact.scannedAt}`);
  lines.push(`- Scan status: ${artifact.status}`);
  lines.push(`- Health score: ${brief.readiness.score}/100 (${brief.readiness.label})`);
  lines.push(
    `- Stack: ${brief.stack.length > 0 ? brief.stack.join(", ") : "Not determined"}`
  );
  lines.push(`- Entry points: ${brief.entryPoints}`);
  lines.push("");
  lines.push("## Health signals");
  for (const signal of brief.readiness.signals) {
    lines.push(`- [${signal.ok ? "ok" : "gap"}] ${signal.label}: ${signal.detail}`);
  }
  lines.push("");
  lines.push("## Blockers to address first");
  if (brief.blockers.length === 0) {
    lines.push("- No actionable blockers were produced by the scan.");
  } else {
    for (const finding of brief.blockers) {
      lines.push(`- (${finding.severity}) ${finding.title}: ${finding.recommendation || finding.summary}`);
    }
  }
  lines.push("");
  lines.push("## Fix-it plan");
  brief.runbook.forEach((step, index) => {
    lines.push(`${index + 1}. **${step.title}** — ${step.detail}`);
    if (step.evidencePaths.length > 0) {
      lines.push(`   Evidence: ${step.evidencePaths.join(", ")}`);
    }
  });
  lines.push("");
  lines.push("## Constraints");
  lines.push("- Keep the project local-first; do not add network calls, telemetry, or cloud services.");
  lines.push("- Do not run untrusted scripts, Git hooks, or package lifecycle scripts from the scanned project.");
  lines.push("- Preserve existing behavior unless a plan step explicitly changes it.");
  lines.push("- Never commit credentials. If a redacted match is real, rotate it outside the repository.");
  lines.push("- Keep changes small and verify each plan step before moving to the next.");
  lines.push("");
  lines.push("## Done criteria");
  lines.push("- The build command and one test command run cleanly from a fresh checkout.");
  lines.push("- The primary entry point starts or the public API is exercised by a test.");
  lines.push("- The blockers above are resolved or explicitly documented as deferred.");
  lines.push("- A new scan shows the intended findings resolved and no unexpected new high-impact findings.");
  lines.push("");
  lines.push("## Evidence references");
  lines.push("Relative paths only; raw absolute host paths are never included.");
  for (const finding of brief.blockers) {
    for (const id of finding.evidenceIds) {
      const item = evidenceById.get(id);
      if (item) {
        lines.push(`- ${item.relativePath}: ${item.observation}`);
      }
    }
  }
  lines.push("");
  return lines.join("\n");
}
