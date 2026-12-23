// Full dependency audit with a narrow, dated list of known test-only advisories.
// The production audit (npm run audit:prod) has no exceptions. Run from the repository root.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

export interface KnownAdvisory {
  id: string;
  package: string;
}

export interface KnownAdvisories {
  owner: string;
  reviewBy: string;
  reason: string;
  advisories: KnownAdvisory[];
}

interface AuditVia {
  name?: string;
  severity?: string;
  url?: string;
}

interface AuditReport {
  vulnerabilities?: Record<string, { via: (string | AuditVia)[] }>;
}

const blocking = new Set(["high", "critical"]);

/** Returns the problems that should fail the audit; an empty list passes. */
export function auditProblems(report: AuditReport, known: KnownAdvisories, today: string): string[] {
  const problems: string[] = [];
  if (today > known.reviewBy) {
    problems.push(`Known test-only advisories were due for review on ${known.reviewBy}. Check for fixed versions and update audit-known-advisories.json.`);
  }
  const seen = new Set<string>();
  for (const { via } of Object.values(report.vulnerabilities ?? {})) {
    for (const item of via) {
      // String entries only name a dependency that carries an advisory listed elsewhere.
      if (typeof item === "string" || !item.severity || !blocking.has(item.severity)) continue;
      const id = item.url?.split("/").pop() ?? "unknown advisory";
      const key = `${id} ${item.name ?? "unknown package"}`;
      if (seen.has(key)) continue;
      seen.add(key);
      if (!known.advisories.some((entry) => entry.id === id && entry.package === item.name)) {
        problems.push(`${item.severity}: ${key} is not a known test-only advisory.`);
      }
    }
  }
  return problems;
}

function main(): void {
  let output: string;
  try {
    output = execFileSync("npm", ["audit", "--json"], { encoding: "utf8", shell: process.platform === "win32" });
  } catch (error) {
    // npm audit exits non-zero when it finds anything; its JSON is still on stdout.
    const stdout = (error as { stdout?: unknown }).stdout;
    if (typeof stdout !== "string" || stdout === "") throw error;
    output = stdout;
  }
  const known = JSON.parse(readFileSync("audit-known-advisories.json", "utf8")) as KnownAdvisories;
  const problems = auditProblems(JSON.parse(output) as AuditReport, known, new Date().toISOString().slice(0, 10));
  if (problems.length > 0) {
    for (const problem of problems) console.error(problem);
    process.exit(1);
  }
  console.log(`Full audit passed. Known test-only advisories (${known.advisories.length}) are due for review on ${known.reviewBy}.`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main();
