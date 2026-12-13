import { useDeferredValue, useEffect, useMemo, useState, type JSX, type ReactNode } from "react";
import type {
  ArtifactDiff,
  ArtifactDto,
  CapabilityDto,
  EvidenceDto,
  ExportState,
  OpportunityDto,
  ProfileDto,
  Severity
} from "../../app/model";
import { ClaimBadge } from "../../components/ClaimBadge";
import { DemoBadge } from "../../components/DemoBadge";
import { EvidenceList } from "../../components/EvidenceList";
import { PagedList } from "../../components/PagedList";
import { SeverityBadge } from "../../components/SeverityBadge";
import { StatusBadge } from "../../components/StatusBadge";
import { OpportunityGraph } from "../graph/OpportunityGraph";
import { buildEvidenceIndex, evidenceLocation, isCredentialEvidence } from "../../lib/evidence";
import { formatDate } from "../../lib/format";
import { buildAgentPrompt, buildExecutiveBrief } from "../../lib/resurrection";
import { DependencyInventory } from "./DependencyInventory";
import { FindingCard, FindingSection } from "./FindingCard";
import { ReportSection } from "./ReportSection";
import { ResurrectionOverview, type CopyState } from "./ResurrectionOverview";
import {
  REPORT_SECTIONS,
  classifyFindings,
  filterFindings,
  prioritizedRecommendations,
  severityCounts,
  type ReportSectionId
} from "./reportModel";
import type { Callback } from "../../lib/callback";

const SEVERITY_FILTERS: ReadonlyArray<{ value: Severity | "all"; label: string }> = [
  { value: "all", label: "All" },
  { value: "high", label: "High impact" },
  { value: "medium", label: "Medium impact" },
  { value: "low", label: "Low impact" },
  { value: "info", label: "Info" }
];

// Highest impact first.
const SEVERITY_SUMMARY: { level: Severity; summary: string }[] = [
  { level: "high", summary: "high impact" },
  { level: "medium", summary: "medium impact" },
  { level: "low", summary: "low impact" },
  { level: "info", summary: "info" }
];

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
  onSelectOpportunity: Callback<[opportunityId: string]>;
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
        onClick={() => { onSelectOpportunity(opportunity.id); }}
      >
        View plan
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
  sourceToken,
  onExport,
  onRescan,
  onSelectOpportunity
}: {
  artifact: ArtifactDto;
  exportState: ExportState;
  diff?: ArtifactDiff | null;
  diffState?: "idle" | "loading" | "ready" | "error";
  sourceToken?: string;
  onExport: () => void;
  onRescan?: () => void;
  onSelectOpportunity: Callback<[opportunityId: string]>;
}): JSX.Element {
  const [query, setQuery] = useState("");
  const deferredQuery = useDeferredValue(query);
  const [severity, setSeverity] = useState<Severity | "all">("all");
  const [openSections, setOpenSections] = useState<ReadonlySet<string>>(
    () =>
      new Set(
        REPORT_SECTIONS.filter((section) => !section.collapsed).map((section) => section.id)
      )
  );
  const [activeSection, setActiveSection] = useState<string>(REPORT_SECTIONS[0].id);

  const evidenceById = useMemo(() => buildEvidenceIndex(artifact.evidence), [artifact.evidence]);
  const credentialEvidence = useMemo(
    () => artifact.evidence.filter(isCredentialEvidence),
    [artifact.evidence]
  );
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

  const copySpec = () => {
    const text = buildAgentPrompt(artifact, brief, evidenceById);
    const report = (state: CopyState) => {
      setCopyState(state);
      window.setTimeout(() => { setCopyState("idle"); }, 2400);
    };
    // Some webviews and insecure contexts expose no clipboard API at all.
    const clipboard = navigator.clipboard as Clipboard | undefined;
    if (!clipboard?.writeText) {
      report("error");
      return;
    }
    clipboard.writeText(text).then(
      () => { report("copied"); },
      () => { report("error"); }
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
    return () => { observer.disconnect(); };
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
    // jsdom, which the tests run in, does not implement scrollIntoView.
    const section: Partial<Pick<HTMLElement, "scrollIntoView">> | null = document.getElementById(id);
    section?.scrollIntoView?.({ block: "start" });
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
  const scannedLabel = artifact.demo ? "Generated" : "Scanned";

  const sections: Record<ReportSectionId, { body: ReactNode; note?: string }> = {
    "report-security": {
      note: "Pattern matches on source text, not confirmed vulnerabilities. Reachability, input trust and runtime configuration are not checked.",
      body: (
        <>
          {credentialEvidence.length > 0 ? (
            <div className="credential-alert" role="note" aria-labelledby="credential-alert-title">
              <h3 id="credential-alert-title">Possible leaked credentials</h3>
              <p>
                These files look like they contain keys, tokens or passwords. Only a redacted
                marker was saved, never the value. Check each one, rotate any real credential, and
                remove it from the code and its Git history.
              </p>
              <PagedList
                className="credential-list"
                noun="locations"
                items={credentialEvidence}
                renderItem={(item) => (
                  <li key={item.id}>
                    <code className="evidence-path">{evidenceLocation(item)}</code>
                    <span className="redacted-marker">[REDACTED]</span>
                  </li>
                )}
              />
            </div>
          ) : null}
          <FindingSection
            key={sectionKey}
            title="Security concerns"
            findings={groups.security}
            evidenceById={evidenceById}
            emptyNote={sectionEmptyNote("No risky source patterns were matched.")}
          />
        </>
      )
    },
    "report-testing": {
      note: "Test files and declared tooling are counted. The scan does not run tests or measure coverage.",
      body: (
        <FindingSection
          key={sectionKey}
          title="Testing"
          findings={groups.testing}
          evidenceById={evidenceById}
          emptyNote={sectionEmptyNote("No testing concerns were found in this scan.")}
        />
      )
    },
    "report-dependencies": {
      body: (
        <>
          <DependencyInventory dependencies={artifact.dependencies} />
          {groups.dependencyNotes.length > 0 ? (
            <div className="claim-grid">
              {groups.dependencyNotes.map((finding) => (
                <FindingCard key={finding.id} finding={finding} evidenceById={evidenceById} />
              ))}
            </div>
          ) : null}
        </>
      )
    },
    "report-debt": {
      body: (
        <FindingSection
          key={sectionKey}
          title="Maintainability & technical debt"
          findings={groups.debt}
          evidenceById={evidenceById}
          emptyNote={sectionEmptyNote("No maintainability concerns were found in this scan.")}
        />
      )
    },
    "report-architecture": {
      body: (
        <FindingSection
          key={sectionKey}
          title="Architecture & technology"
          findings={groups.architecture}
          evidenceById={evidenceById}
          emptyNote={sectionEmptyNote("No architecture notes were produced for this scan.")}
        />
      )
    },
    "report-signals": {
      body: (
        <FindingSection
          key={sectionKey}
          title="Other notes"
          findings={groups.signals}
          evidenceById={evidenceById}
          emptyNote={sectionEmptyNote("Nothing else to note.")}
        />
      )
    },
    "report-recommendations": {
      body:
        recommendations.length === 0 ? (
          <p className="quiet-note">
            {filtering
              ? "No recommendations match the current filter."
              : "No recommendations were produced for this scan."}
          </p>
        ) : (
          <PagedList
            key={sectionKey}
            ordered
            className="recommendation-list"
            noun="recommendations"
            items={recommendations}
            renderItem={(finding) => (
              <li key={finding.id}>
                <div className="recommendation-heading">
                  <SeverityBadge severity={finding.severity} />
                  <span>{finding.title}</span>
                </div>
                <p>{finding.recommendation}</p>
              </li>
            )}
          />
        )
    },
    "report-capabilities": {
      body:
        artifact.capabilities.length === 0 ? (
          <p className="quiet-note">No features were identified.</p>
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
        )
    },
    "report-dormancy": {
      body: (
        <FindingSection
          key={sectionKey}
          title="Recent activity"
          findings={groups.dormancy}
          evidenceById={evidenceById}
          emptyNote={sectionEmptyNote("No activity information was found.")}
        />
      )
    },
    "report-profile": {
      body: artifact.profile ? (
        <ProfileGrid profile={artifact.profile} />
      ) : (
        <p className="quiet-note">
          No code or configuration files were measured, so no measurements are shown.
        </p>
      )
    },
    "report-identity": {
      body: (
        <>
          <dl className="identity-grid">
            <div>
              <dt>Project</dt>
              <dd>{artifact.sourceName}</dd>
            </div>
            <div>
              <dt>{scannedLabel}</dt>
              <dd>
                <time dateTime={artifact.scannedAt}>{formatDate(artifact.scannedAt)}</time>
              </dd>
            </div>
            <div>
              <dt>Status</dt>
              <dd>
                <StatusBadge status={artifact.status} />
              </dd>
            </div>
          </dl>
          {artifact.demo ? (
            <p className="demo-line">
              <DemoBadge />
              <span>Built-in example data. No folder was scanned.</span>
            </p>
          ) : null}
        </>
      )
    },
    "report-anatomy": {
      body: (
        <>
          {artifact.status === "empty" ? (
            <p className="quiet-note">No files were found in the selected folder.</p>
          ) : null}
          {artifact.status === "partial" ? (
            <p className="quiet-note">
              Some files were skipped: a scan limit was reached, or a file couldn’t be read.
            </p>
          ) : null}
          <ul className="anatomy-counts">
            <li>{countLabel(artifact.evidence.length, "evidence item", "evidence items")}</li>
            <li>{countLabel(artifact.capabilities.length, "feature found", "features found")}</li>
            <li>{countLabel(artifact.opportunities.length, "product idea", "product ideas")}</li>
          </ul>
          <h3>Evidence by category</h3>
          <ul className="category-counts">
            {categories.map(([category, count]) => (
              <li key={category}>
                {category}: {count}
              </li>
            ))}
          </ul>
        </>
      )
    },
    "report-limits": {
      body: (
        <ul className="limits-list">
          <li>Your code is never run, so runtime behaviour is not verified.</li>
          <li>Tests are not run, and coverage is not measured.</li>
          <li>
            No vulnerability database is queried. A dependency is never called vulnerable because
            it is old or loosely pinned.
          </li>
          <li>
            Possible credentials are redacted before saving and are never checked with a provider.
          </li>
          <li>Pattern matches point to code worth reviewing, not confirmed exploits.</li>
          <li>No code leaves this PC, and no external service is contacted.</li>
        </ul>
      )
    },
    "report-opportunities": {
      note: "Guesses about what this code could become. They are not part of the health check.",
      body: openSections.has("report-opportunities") ? (
        <>
          {artifact.opportunities.length === 0 ? (
            <p className="quiet-note">No product ideas were suggested for this project.</p>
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
          <section className="graph-section" aria-labelledby="opportunity-graph-title">
            <div className="graph-heading">
              <h3 id="opportunity-graph-title">Idea map</h3>
              {artifact.demo ? <DemoBadge /> : null}
            </div>
            <OpportunityGraph
              graph={artifact.graph}
              evidence={artifact.evidence}
              findings={artifact.findings}
              opportunities={artifact.opportunities}
              artifactId={artifact.id}
              sourceToken={sourceToken}
              onSelectOpportunity={onSelectOpportunity}
            />
          </section>
        </>
      ) : null
    }
  };

  return (
    <div className="report-layout">
      <div className="report-main">
        <header className="report-header">
          <div className="report-header-copy">
            <p className="eyebrow">Health report</p>
            <h1>{artifact.sourceName}: health report</h1>
            <p className="quiet-note">Each finding links to the file and line it came from.</p>
          </div>
          <div className="report-header-actions">
            {onRescan ? (
              <button
                type="button"
                className="button button-primary"
                onClick={onRescan}
                aria-label={`Rescan ${artifact.sourceName}`}
              >
                Rescan
              </button>
            ) : null}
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

        {artifact.status === "partial" ? (
          <p className="partial-banner">
            <StatusBadge status="partial" />
            <span>
              Partial scan: a limit was reached (5,000 files or 64 MiB), so some files were
              skipped. Add large folders to Skip and rescan.
            </span>
          </p>
        ) : null}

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
              Evidence {artifact.evidence.length} · Dependencies {artifact.dependencies.length}
            </p>
          </div>
          {filtered.length > 0 ? (
            <ul className="summary-severity" aria-label="Findings by impact">
              {SEVERITY_SUMMARY.filter(({ level }) => counts.has(level)).map(({ level, summary }) => (
                <li key={level}>
                  {counts.get(level)} {summary}
                </li>
              ))}
            </ul>
          ) : null}
        </section>

        <div className="report-filters">
          <label className="vault-field report-search">
            <span>Search findings</span>
            <input
              type="search"
              value={query}
              placeholder="Search titles, summaries, and recommendations"
              onChange={(event) => { setQuery(event.target.value); }}
            />
          </label>
          <div className="severity-filter" role="group" aria-label="Impact filter">
            {SEVERITY_FILTERS.map((option) => (
              <button
                key={option.value}
                type="button"
                className="button button-quiet"
                aria-pressed={severity === option.value}
                onClick={() => { setSeverity(option.value); }}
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

        {REPORT_SECTIONS.map((section) => (
          <ReportSection
            key={section.id}
            id={section.id}
            title={section.title}
            open={openSections.has(section.id)}
            onToggle={() => { toggleSection(section.id); }}
            note={sections[section.id].note}
          >
            {sections[section.id].body}
          </ReportSection>
        ))}
      </div>

      <aside className="report-sidebar" aria-label="Report outline">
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
        <p className="sidebar-label">Project</p>
        <p className="sidebar-name">{artifact.sourceName}</p>
        <dl className="sidebar-facts">
          <div>
            <dt>{scannedLabel}</dt>
            <dd>
              <time dateTime={artifact.scannedAt}>{formatDate(artifact.scannedAt)}</time>
            </dd>
          </div>
          <div>
            <dt>Status</dt>
            <dd>
              <StatusBadge status={artifact.status} />
            </dd>
          </div>
          <div>
            <dt>Findings</dt>
            <dd>{artifact.findings.length}</dd>
          </div>
          <div>
            <dt>Dependencies</dt>
            <dd>{artifact.dependencies.length}</dd>
          </div>
          <div>
            <dt>Evidence</dt>
            <dd>{artifact.evidence.length}</dd>
          </div>
        </dl>
        <p className="quiet-note">
          Reports keep relative paths and redacted observations only.
        </p>
      </aside>
    </div>
  );
}
