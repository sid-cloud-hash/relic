// @vitest-environment node
import { expect, it } from "vitest";
import { auditProblems, type KnownAdvisories } from "../../scripts/audit-dev";

const known: KnownAdvisories = {
  owner: "test",
  reviewBy: "2027-03-31",
  reason: "test",
  advisories: [{ id: "GHSA-42h4-gpjh-8xhf", package: "domutils" }],
};
const advisory = (name: string, severity: string, id: string) => ({
  name,
  severity,
  url: `https://github.com/advisories/${id}`,
});

it("passes known high advisories and moderate ones", () => {
  const report = {
    vulnerabilities: {
      domutils: { via: [advisory("domutils", "high", "GHSA-42h4-gpjh-8xhf")] },
      "css-what": { via: [advisory("css-what", "moderate", "GHSA-4x64-245j-54h4")] },
      cheerio: { via: ["domutils"] },
    },
  };
  expect(auditProblems(report, known, "2026-12-23")).toEqual([]);
});

it("fails a new high advisory, the same ID on another package, and an overdue review", () => {
  const report = {
    vulnerabilities: {
      domutils: { via: [advisory("domutils", "critical", "GHSA-new1-new1-new1")] },
      other: { via: [advisory("other", "high", "GHSA-42h4-gpjh-8xhf")] },
    },
  };
  expect(auditProblems(report, known, "2026-12-23")).toHaveLength(2);
  expect(auditProblems({}, known, "2027-04-01")).toHaveLength(1);
});
