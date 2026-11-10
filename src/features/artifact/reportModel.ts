import type { FindingDto, Severity } from "@/app/model";

export const REPORT_SECTIONS = [
  { id: "report-identity", title: "Identity" },
  { id: "report-anatomy", title: "Anatomy" },
  { id: "report-profile", title: "Project Measurements" },
  { id: "report-architecture", title: "Architecture & Technology" },
  { id: "report-dependencies", title: "Dependency Inventory" },
  { id: "report-debt", title: "Maintainability & Technical Debt" },
  { id: "report-testing", title: "Testing Maturity" },
  { id: "report-security", title: "Potential Security Concerns" },
  { id: "report-capabilities", title: "Recovered Capabilities" },
  { id: "report-dormancy", title: "Dormancy" },
  { id: "report-signals", title: "Signals" },
  { id: "report-recommendations", title: "Prioritized Recommendations" },
  { id: "report-limits", title: "What this report cannot verify" },
  { id: "report-opportunities", title: "Opportunities" }
] as const;

export const FINDING_PAGE_SIZE = 50;
export const DEPENDENCY_PAGE_SIZE = 50;

const ARCHITECTURE_RULES = new Set([
  "finding.architecture",
  "finding.technology-stack",
  "finding.layer-separation",
  "finding.api-surface",
  "finding.build-system",
  "stack.manifest"
]);

const DEBT_RULES = new Set([
  "finding.large-module",
  "finding.duplicate-code",
  "finding.branch-density",
  "finding.possibly-unused-module",
  "finding.documentation"
]);

const TESTING_RULES = new Set(["finding.tests-missing", "finding.test-ratio"]);

const SECURITY_RULES = new Set(["finding.risk-pattern"]);

export type FindingGroups = {
  architecture: FindingDto[];
  debt: FindingDto[];
  testing: FindingDto[];
  security: FindingDto[];
  dormancy: FindingDto[];
  dependencyNotes: FindingDto[];
  signals: FindingDto[];
};

export function isDependencyFinding(finding: FindingDto): boolean {
  return finding.ruleId.startsWith("dependency.");
}

export function classifyFindings(findings: FindingDto[]): FindingGroups {
  const used = new Set<string>();
  const take = (predicate: (finding: FindingDto) => boolean): FindingDto[] => {
    const picked = findings.filter(
      (finding) => !used.has(finding.id) && predicate(finding)
    );
    for (const finding of picked) {
      used.add(finding.id);
    }
    return picked;
  };

  return {
    architecture: take((finding) => ARCHITECTURE_RULES.has(finding.ruleId)),
    debt: take((finding) => DEBT_RULES.has(finding.ruleId)),
    testing: take((finding) => TESTING_RULES.has(finding.ruleId)),
    security: take((finding) => SECURITY_RULES.has(finding.ruleId)),
    dormancy: take((finding) => finding.ruleId === "finding.dormancy"),
    dependencyNotes: take(isDependencyFinding),
    signals: take(() => true)
  };
}

export function severityCounts(findings: FindingDto[]): Record<Severity, number> {
  const counts: Record<Severity, number> = { info: 0, low: 0, medium: 0, high: 0 };
  for (const finding of findings) {
    counts[finding.severity] += 1;
  }
  return counts;
}

function severityRank(severity: Severity): number {
  switch (severity) {
    case "high":
      return 3;
    case "medium":
      return 2;
    case "low":
      return 1;
    default:
      return 0;
  }
}

export function prioritizedRecommendations(findings: FindingDto[]): FindingDto[] {
  return findings
    .filter((finding) => finding.recommendation.trim() !== "")
    .slice()
    .sort(
      (left, right) =>
        severityRank(right.severity) - severityRank(left.severity) ||
        right.confidence - left.confidence
    );
}

export function filterFindings(
  findings: FindingDto[],
  filter: { query: string; severity: Severity | "all" }
): FindingDto[] {
  const needle = filter.query.trim().toLowerCase();
  return findings.filter((finding) => {
    if (filter.severity !== "all" && finding.severity !== filter.severity) {
      return false;
    }
    if (!needle) {
      return true;
    }
    return [finding.title, finding.summary, finding.recommendation].some((value) =>
      value.toLowerCase().includes(needle)
    );
  });
}
