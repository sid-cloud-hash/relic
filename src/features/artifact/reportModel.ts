import type { FindingDto, Severity } from "../../app/model";
import type { Callback } from "../../lib/callback";

// Display order: what to fix first, then context, then the experimental extras.
// `collapsed` sections start closed so the report opens on what matters.
export const REPORT_SECTIONS = [
  { id: "report-security", title: "Security concerns", collapsed: false },
  { id: "report-testing", title: "Testing", collapsed: false },
  { id: "report-dependencies", title: "Dependencies", collapsed: false },
  { id: "report-debt", title: "Maintainability & technical debt", collapsed: false },
  { id: "report-architecture", title: "Architecture & technology", collapsed: false },
  { id: "report-signals", title: "Other notes", collapsed: false },
  { id: "report-recommendations", title: "All recommendations", collapsed: false },
  { id: "report-capabilities", title: "What the app does", collapsed: true },
  { id: "report-dormancy", title: "Recent activity", collapsed: true },
  { id: "report-profile", title: "Measurements", collapsed: true },
  { id: "report-identity", title: "Identity", collapsed: true },
  { id: "report-anatomy", title: "Scan coverage", collapsed: true },
  { id: "report-limits", title: "What this report can’t check", collapsed: false },
  { id: "report-opportunities", title: "Product ideas (experimental)", collapsed: true }
] as const;

export type ReportSectionId = (typeof REPORT_SECTIONS)[number]["id"];

export function sectionTitle(id: ReportSectionId): string {
  return REPORT_SECTIONS.find((section) => section.id === id)?.title ?? id;
}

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

export const LEAK_RULE_ID = "finding.secret";

const SECURITY_RULES = new Set(["finding.risk-pattern", LEAK_RULE_ID]);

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
  const take = (predicate: Callback<[finding: FindingDto], boolean>): FindingDto[] => {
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
    // Leaked credentials lead the security section; the sort is stable otherwise.
    security: take((finding) => SECURITY_RULES.has(finding.ruleId)).sort(
      (left, right) =>
        Number(right.ruleId === LEAK_RULE_ID) - Number(left.ruleId === LEAK_RULE_ID)
    ),
    dormancy: take((finding) => finding.ruleId === "finding.dormancy"),
    dependencyNotes: take(isDependencyFinding),
    signals: take(() => true)
  };
}

export function severityCounts(findings: FindingDto[]): Map<Severity, number> {
  const counts = new Map<Severity, number>();
  for (const finding of findings) {
    counts.set(finding.severity, (counts.get(finding.severity) ?? 0) + 1);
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
