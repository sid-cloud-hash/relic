import { useDeferredValue, useEffect, useMemo, useState, type JSX } from "react";
import type {
  ArtifactDiff,
  ArtifactDto,
  CapabilityDto,
  EvidenceDto,
  ExportState,
  OpportunityDto,
  ProfileDto,
  Severity
} from "@/app/model";
import { ClaimBadge } from "@/components/ClaimBadge";
import { DemoBadge } from "@/components/DemoBadge";
import { EvidenceList } from "@/components/EvidenceList";
import { SeverityBadge } from "@/components/SeverityBadge";
import { buildEvidenceIndex } from "@/lib/evidence";
import { buildAgentPrompt, buildExecutiveBrief } from "@/lib/resurrection";
import { DependencyInventory } from "./DependencyInventory";
import { FindingCard, FindingSection } from "./FindingCard";
import { ReportSection } from "./ReportSection";
import { ResurrectionOverview, type CopyState } from "./ResurrectionOverview";
import {
  REPORT_SECTIONS,
  classifyFindings,
  filterFindings,
  prioritizedRecommendations,
  severityCounts
} from "./reportModel";

const SEVERITY_FILTERS: ReadonlyArray<{ value: Severity | "all"; label: string }> = [
  { value: "all", label: "All" },
  { value: "high", label: "High" },
  { value: "medium", label: "Medium" },
  { value: "low", label: "Low" },
  { value: "info", label: "Info" }
];

const SEVERITY_ORDER: Severity[] = ["high", "medium", "low", "info"];

function CapabilityCard({
  capability,
  evidenceById
}: {
  capability: CapabilityDto;
  evidenceById: Map<string, EvidenceDto>;
}): JSX.Element {
  return (
    <article className="claim-card">
      <header className="claim-card-header">
        <h3>{capability.name}</h3>
        <ClaimBadge claimType={capability.claimType} />
      </header>
      <p>{capability.description}</p>
      <EvidenceList evidenceIds={capability.evidenceIds} evidenceById={evidenceById} />
    </article>
  );
}

function OpportunityCard({
  opportunity,
  evidenceById,
  onSelectOpportunity
}: {
  opportunity: OpportunityDto;
  evidenceById: Map<string, EvidenceDto>;
  onSelectOpportunity: (opportunityId: string) => void;
}): JSX.Element {
  return (
    <article className="claim-card opportunity-card">
      <header className="claim-card-header">
        <h3>{opportunity.title}</h3>
        <ClaimBadge claimType={opportunity.claimType} />
      </header>
      <p>{opportunity.rationale}</p>
      <EvidenceList evidenceIds={opportunity.evidenceIds} evidenceById={evidenceById} />
      <button
        type="button"
        className="button button-primary"
        onClick={() => onSelectOpportunity(opportunity.id)}
      >
        Open resurrection
      </button>
    </article>
  );
}

function ProfileGrid({ profile }: { profile: ProfileDto }): JSX.Element {
  return (
    <dl className="identity-grid profile-grid">
      <div>
        <dt>Primary language</dt>
        <dd>{profile.primaryLanguage || "Not determined"}</dd>
      </div>
      <div>
        <dt>Languages</dt>
        <dd>{profile.languages}</dd>
      </div>
      <div>
        <dt>Code files</dt>
        <dd>{profile.codeFiles}</dd>
      </div>
      <div>
        <dt>Test files</dt>
        <dd>{profile.testFiles}</dd>
      </div>
      <div>
        <dt>Documentation files</dt>
        <dd>{profile.documentationFiles}</dd>
      </div>
      <div>
        <dt>Config files</dt>
        <dd>{profile.configFiles}</dd>
      </div>
      <div>
        <dt>Manifests</dt>
        <dd>{profile.manifestFiles}</dd>
      </div>
      <div>
        <dt>Entry points</dt>
        <dd>{profile.entryPoints}</dd>
      </div>
      <div>
        <dt>Measured lines</dt>
        <dd>{profile.totalLines}</dd>
      </div>
      <div>
        <dt>Test file ratio</dt>
        <dd>{(profile.testRatio * 100).toFixed(0)}%</dd>
      </div>
      <div>
        <dt>Generated files</dt>
        <dd>{profile.generatedFiles}</dd>
      </div>
      <div>
        <dt>Partially read files</dt>
        <dd>{profile.truncatedFiles}</dd>
      </div>
    </dl>
  );
}

function countLabel(count: number, singular: string, plural: string): string {
  return `${count} ${count === 1 ? singular : plural}`;
}

export function ArtifactReport({
  artifact,
  exportState,
  diff = null,
  diffState = "ready",
  onExport,
  onSelectOpportunity
}: {
  artifact: ArtifactDto;
  exportState: ExportState;
  diff?: ArtifactDiff | null;
  diffState?: "idle" | "loading" | "ready";
  onExport: () => void;
  onSelectOpportunity: (opportunityId: string) => void;
}): JSX.Element {
  const [query, setQuery] = useState("");
  const deferredQuery = useDeferredValue(query);
  const [severity, setSeverity] = useState<Severity | "all">("all");
  const [openSections, setOpenSections] = useState<ReadonlySet<string>>(
    () => new Set(REPORT_SECTIONS.map((section) => section.id))
  );
  const [activeSection, setActiveSection] = useState<string>(REPORT_SECTIONS[0].id);

  const evidenceById = useMemo(() => buildEvidenceIndex(artifact.evidence), [artifact.evidence]);
  const brief = useMemo(
    () => buildExecutiveBrief(artifact, evidenceById),
    [artifact, evidenceById]
  );
  const [copyState, setCopyState] = useState<CopyState>("idle");
  const filtered = useMemo(
    () => filterFindings(artifact.findings, { query: deferredQuery, severity }),
    [artifact.findings, deferredQuery, severity]
  );
  const groups = useMemo(() => classifyFindings(filtered), [filtered]);
  const counts = useMemo(() => severityCounts(filtered), [filtered]);
  const recommendations = useMemo(() => prioritizedRecommendations(filtered), [filtered]);
  const topRecommendations = useMemo(
    () => prioritizedRecommendations(artifact.findings).slice(0, 3),
    [artifact.findings]
  );

  const copySpec = () => {
    const text = buildAgentPrompt(artifact, brief, evidenceById);
    const report = (state: CopyState) => {
      setCopyState(state);
      window.setTimeout(() => setCopyState("idle"), 2400);
    };
    if (!navigator.clipboard?.writeText) {
      report("error");
      return;
    }
    navigator.clipboard.writeText(text).then(
      () => report("copied"),
      () => report("error")
    );
  };

  const filtering = deferredQuery.trim() !== "" || severity !== "all";
  const sectionEmptyNote = (base: string): string =>
    filtering ? "No matching findings in this section." : base;

  useEffect(() => {
    if (typeof IntersectionObserver === "undefined") {
      return;
    }
    const sections = REPORT_SECTIONS.map((section) =>
      document.getElementById(section.id)
    ).filter((element): element is HTMLElement => element !== null);
    if (sections.length === 0) {
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        const visible = entries
          .filter((entry) => entry.isIntersecting)
          .sort((left, right) => left.boundingClientRect.top - right.boundingClientRect.top);
        if (visible.length > 0) {
          setActiveSection(visible[0].target.id);
        }
      },
      { rootMargin: "-10% 0px -70% 0px" }
    );
    for (const section of sections) {
      observer.observe(section);
    }
    return () => observer.disconnect();
  }, []);

  const toggleSection = (id: string): void => {
    setOpenSections((current) => {
      const next = new Set(current);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return next;
    });
  };

  const jumpTo = (id: string): void => {
    setOpenSections((current) => {
      if (current.has(id)) {
        return current;
      }
      const next = new Set(current);
      next.add(id);
      return next;
    });
    setActiveSection(id);
    document.getElementById(id)?.scrollIntoView?.({ block: "start" });
  };

  const categoryCounts = useMemo(
    () =>
      artifact.evidence.reduce<Record<string, number>>((accumulator, item) => {
        accumulator[item.category] = (accumulator[item.category] ?? 0) + 1;
        return accumulator;
      }, {}),
    [artifact.evidence]
  );
  const categories = Object.entries(categoryCounts).sort(([left], [right]) =>
    left.localeCompare(right)
  );

  const sectionKey = `${severity}:${deferredQuery}`;

  return (
    <div className="report-layout">
      <div className="report-main">
        <header className="report-header">
          <div className="report-header-copy">
            <p className="eyebrow">Artifact report</p>
            <h1>Evidence from {artifact.sourceName}</h1>
            <p className="quiet-note">
              Every conclusion carries a claim type and a link back to its evidence.
            </p>
          </div>
          <div className="report-header-actions">
            <button
              type="button"
              className="button"
              onClick={onExport}
              disabled={exportState.kind === "exporting"}
            >
              {exportState.kind === "exporting" ? "Exporting…" : "Export Markdown"}
            </button>
          </div>
        </header>

        {exportState.kind === "saved" ? (
          <p className="export-status" role="status" aria-live="polite">
            Report exported as {exportState.fileName}.
          </p>
        ) : exportState.kind === "error" ? (
          <p className="export-status export-status-error" role="alert">
            The report could not be exported.
          </p>
        ) : null}

        <ResurrectionOverview
          artifact={artifact}
          brief={brief}
          diff={diff}
          diffState={diffState}
          onJump={jumpTo}
          copyState={copyState}
          onCopySpec={copySpec}
        />

        <section className="report-summary" role="region" aria-label="Report summary">
          <div className="summary-lead">
            <p className="summary-count">{countLabel(filtered.length, "finding", "findings")}</p>
            <p className="summary-meta">
              Evidence {artifact.evidence.length} · Capabilities {artifact.capabilities.length} ·
              Opportunities {artifact.opportunities.length}
            </p>
          </div>
          {filtered.length > 0 ? (
            <ul className="summary-severity" aria-label="Findings by impact">
              {SEVERITY_ORDER.filter((level) => counts[level] > 0).map((level) => (
                <li key={level}>
                  {counts[level]} {level}
                </li>
              ))}
            </ul>
          ) : null}
          {topRecommendations.length > 0 ? (
            <div className="summary-next">
              <h2>Top recommendations</h2>
              <ol>
                {topRecommendations.map((finding) => (
                  <li key={finding.id}>
                    <span className="summary-next-title">{finding.title}</span>
                    <p className="summary-next-action">{finding.recommendation}</p>
                  </li>
                ))}
              </ol>
            </div>
          ) : null}
        </section>

        <div className="report-filters">
          <label className="vault-field report-search">
            <span>Search findings</span>
            <input
              type="search"
              value={query}
              placeholder="Search titles, summaries, and recommendations"
              onChange={(event) => setQuery(event.target.value)}
            />
          </label>
          <div className="severity-filter" role="group" aria-label="Severity filter">
            {SEVERITY_FILTERS.map((option) => (
              <button
                key={option.value}
                type="button"
                className="button button-quiet"
                aria-pressed={severity === option.value}
                onClick={() => setSeverity(option.value)}
              >
                {option.label}
              </button>
            ))}
          </div>
          <p className="filter-status" role="status">
            {countLabel(filtered.length, "finding", "findings")}
          </p>
        </div>

        {filtered.length === 0 && filtering ? (
          <p className="quiet-note report-no-match">No findings match the current filter.</p>
        ) : null}

        <ReportSection
          id="report-identity"
          title="Identity"
          open={openSections.has("report-identity")}
          onToggle={() => toggleSection("report-identity")}
        >
          <dl className="identity-grid">
            <div>
              <dt>Source</dt>
              <dd>{artifact.sourceName}</dd>
            </div>
            <div>
              <dt>{artifact.demo ? "Generated" : "Scanned"}</dt>
              <dd>{artifact.scannedAt}</dd>
            </div>
            <div>
              <dt>Status</dt>
              <dd>{artifact.status}</dd>
            </div>
          </dl>
          {artifact.demo ? (
            <p className="demo-line">
              <DemoBadge />
              <span>Structured demonstration data. No folder was scanned.</span>
            </p>
          ) : null}
        </ReportSection>

        <ReportSection
          id="report-anatomy"
          title="Anatomy"
          open={openSections.has("report-anatomy")}
          onToggle={() => toggleSection("report-anatomy")}
        >
          {artifact.status === "empty" ? (
            <p className="quiet-note">No files were found in the selected folder.</p>
          ) : null}
          {artifact.status === "partial" ? (
            <p className="quiet-note">
              Some entries or evidence were skipped: a scan limit was reached, or an entry could
              not be read. This report may be incomplete.
            </p>
          ) : null}
          <ul className="anatomy-counts">
            <li>
              {artifact.evidence.length}{" "}
              {artifact.evidence.length === 1 ? "evidence item" : "evidence items"}
            </li>
            <li>
              {artifact.capabilities.length} recovered{" "}
              {artifact.capabilities.length === 1 ? "capability" : "capabilities"}
            </li>
            <li>
              {artifact.opportunities.length}{" "}
              {artifact.opportunities.length === 1 ? "opportunity" : "opportunities"}
            </li>
          </ul>
          <h3>Evidence categories</h3>
          <ul className="category-counts">
            {categories.map(([category, count]) => (
              <li key={category}>
                {category}: {count}
              </li>
            ))}
          </ul>
        </ReportSection>

        <ReportSection
          id="report-profile"
          title="Project Measurements"
          open={openSections.has("report-profile")}
          onToggle={() => toggleSection("report-profile")}
        >
          {artifact.profile ? (
            <ProfileGrid profile={artifact.profile} />
          ) : (
            <p className="quiet-note">
              No code or configuration files were measured, so no project profile is shown.
            </p>
          )}
        </ReportSection>

        <ReportSection
          id="report-architecture"
          title="Architecture & Technology"
          open={openSections.has("report-architecture")}
          onToggle={() => toggleSection("report-architecture")}
        >
          <FindingSection
            key={sectionKey}
            title="Architecture & Technology"
            findings={groups.architecture}
            evidenceById={evidenceById}
            emptyNote={sectionEmptyNote(
              "No architecture observations were produced for this scan."
            )}
          />
        </ReportSection>

        <ReportSection
          id="report-dependencies"
          title="Dependency Inventory"
          open={openSections.has("report-dependencies")}
          onToggle={() => toggleSection("report-dependencies")}
        >
          <DependencyInventory dependencies={artifact.dependencies} />
          {groups.dependencyNotes.length > 0 ? (
            <div className="claim-grid">
              {groups.dependencyNotes.map((finding) => (
                <FindingCard key={finding.id} finding={finding} evidenceById={evidenceById} />
              ))}
            </div>
          ) : null}
        </ReportSection>

        <ReportSection
          id="report-debt"
          title="Maintainability & Technical Debt"
          open={openSections.has("report-debt")}
          onToggle={() => toggleSection("report-debt")}
        >
          <FindingSection
            key={sectionKey}
            title="Maintainability & Technical Debt"
            findings={groups.debt}
            evidenceById={evidenceById}
            emptyNote={sectionEmptyNote(
              "No maintainability concerns were measured in this scan."
            )}
          />
        </ReportSection>

        <ReportSection
          id="report-testing"
          title="Testing Maturity"
          open={openSections.has("report-testing")}
          onToggle={() => toggleSection("report-testing")}
          note="Test files and declared tooling are counted. The scan does not run tests or measure coverage."
        >
          <FindingSection
            key={sectionKey}
            title="Testing Maturity"
            findings={groups.testing}
            evidenceById={evidenceById}
            emptyNote={sectionEmptyNote("No testing concerns were measured in this scan.")}
          />
        </ReportSection>

        <ReportSection
          id="report-security"
          title="Potential Security Concerns"
          open={openSections.has("report-security")}
          onToggle={() => toggleSection("report-security")}
          note="These are pattern matches on source text, not confirmed vulnerabilities. Reachability, input trust, and runtime configuration are not evaluated."
        >
          <FindingSection
            key={sectionKey}
            title="Potential Security Concerns"
            findings={groups.security}
            evidenceById={evidenceById}
            emptyNote={sectionEmptyNote("No risky source patterns were matched.")}
          />
        </ReportSection>

        <ReportSection
          id="report-capabilities"
          title="Recovered Capabilities"
          open={openSections.has("report-capabilities")}
          onToggle={() => toggleSection("report-capabilities")}
        >
          {artifact.capabilities.length === 0 ? (
            <p className="quiet-note">No reusable capabilities were recovered.</p>
          ) : (
            <div className="claim-grid">
              {artifact.capabilities.map((capability) => (
                <CapabilityCard
                  key={capability.id}
                  capability={capability}
                  evidenceById={evidenceById}
                />
              ))}
            </div>
          )}
        </ReportSection>

        <ReportSection
          id="report-dormancy"
          title="Dormancy"
          open={openSections.has("report-dormancy")}
          onToggle={() => toggleSection("report-dormancy")}
        >
          <FindingSection
            key={sectionKey}
            title="Dormancy"
            findings={groups.dormancy}
            evidenceById={evidenceById}
            emptyNote={sectionEmptyNote("No dormancy signals recovered.")}
          />
        </ReportSection>

        <ReportSection
          id="report-signals"
          title="Signals"
          open={openSections.has("report-signals")}
          onToggle={() => toggleSection("report-signals")}
        >
          <FindingSection
            key={sectionKey}
            title="Signals"
            findings={groups.signals}
            evidenceById={evidenceById}
            emptyNote={sectionEmptyNote("No additional signals were recovered.")}
          />
        </ReportSection>

        <ReportSection
          id="report-recommendations"
          title="Prioritized Recommendations"
          open={openSections.has("report-recommendations")}
          onToggle={() => toggleSection("report-recommendations")}
        >
          {recommendations.length === 0 ? (
            <p className="quiet-note">
              {filtering
                ? "No recommendations match the current filter."
                : "No recommendations were produced for this scan."}
            </p>
          ) : (
            <ol className="recommendation-list">
              {recommendations.map((finding) => (
                <li key={finding.id}>
                  <div className="recommendation-heading">
                    <SeverityBadge severity={finding.severity} />
                    <span>{finding.title}</span>
                  </div>
                  <p>{finding.recommendation}</p>
                </li>
              ))}
            </ol>
          )}
        </ReportSection>

        <ReportSection
          id="report-limits"
          title="What this report cannot verify"
          open={openSections.has("report-limits")}
          onToggle={() => toggleSection("report-limits")}
        >
          <ul className="limits-list">
            <li>The scan does not execute inspected code, so runtime behaviour is not verified.</li>
            <li>Tests are not run, and coverage is not measured.</li>
            <li>
              No vulnerability database is queried. A dependency is never called vulnerable
              because it is old or loosely pinned.
            </li>
            <li>
              Secret values are redacted before storage and are never validated against a
              provider.
            </li>
            <li>
              Pattern matches report source text that deserves review, not confirmed exploit
              paths.
            </li>
            <li>No source code leaves this machine, and no external service is contacted.</li>
          </ul>
        </ReportSection>

        <ReportSection
          id="report-opportunities"
          title="Opportunities"
          open={openSections.has("report-opportunities")}
          onToggle={() => toggleSection("report-opportunities")}
        >
          {artifact.opportunities.length === 0 ? (
            <p className="quiet-note">No opportunities were projected from this artifact.</p>
          ) : (
            <div className="claim-grid">
              {artifact.opportunities.map((opportunity) => (
                <OpportunityCard
                  key={opportunity.id}
                  opportunity={opportunity}
                  evidenceById={evidenceById}
                  onSelectOpportunity={onSelectOpportunity}
                />
              ))}
            </div>
          )}
        </ReportSection>
      </div>

      <aside className="report-sidebar" aria-label="Artifact summary">
        <nav className="section-nav" aria-label="Report sections">
          <p className="sidebar-label">Sections</p>
          <ul>
            {REPORT_SECTIONS.map((section) => (
              <li key={section.id}>
                <a
                  href={`#${section.id}`}
                  aria-current={activeSection === section.id ? "location" : undefined}
                  onClick={(event) => {
                    event.preventDefault();
                    jumpTo(section.id);
                  }}
                >
                  {section.title}
                </a>
              </li>
            ))}
          </ul>
        </nav>
        {artifact.demo ? <DemoBadge /> : null}
        <p className="sidebar-label">Specimen</p>
        <p className="sidebar-name">{artifact.sourceName}</p>
        <dl className="sidebar-facts">
          <div>
            <dt>{artifact.demo ? "Generated" : "Scanned"}</dt>
            <dd>{artifact.scannedAt}</dd>
          </div>
          <div>
            <dt>Status</dt>
            <dd>{artifact.status}</dd>
          </div>
          <div>
            <dt>Evidence</dt>
            <dd>{artifact.evidence.length}</dd>
          </div>
          <div>
            <dt>Dependencies</dt>
            <dd>{artifact.dependencies.length}</dd>
          </div>
          <div>
            <dt>Claims</dt>
            <dd>
              {artifact.findings.length +
                artifact.capabilities.length +
                artifact.opportunities.length}
            </dd>
          </div>
        </dl>
        <p className="quiet-note">
          Evidence rows show only relative paths, observations, confidence, and rule IDs.
        </p>
      </aside>
    </div>
  );
}
