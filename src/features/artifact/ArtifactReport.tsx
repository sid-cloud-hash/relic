import { useDeferredValue, useMemo, useState, type JSX, type ReactNode } from "react";
import type { ArtifactDiff, ArtifactDto, ExportState, Severity } from "../../app/model";
import { DemoBadge } from "../../components/DemoBadge";
import { PagedList } from "../../components/PagedList";
import { SeverityBadge } from "../../components/SeverityBadge";
import { OpportunityGraph } from "../graph/OpportunityGraph";
import { buildEvidenceIndex, evidenceLocation, isCredentialEvidence } from "../../lib/evidence";
import { buildAgentPrompt, buildExecutiveBrief } from "../../lib/resurrection";
import { DependencyInventory } from "./DependencyInventory";
import { FindingCard, FindingSection } from "./FindingCard";
import { CapabilityCard, OpportunityCard, ProfileGrid } from "./ReportCards";
import { ReportIdentity, ScanAnatomy, ScanLimits } from "./ReportFacts";
import { ReportFilters, ReportSummary } from "./ReportFilters";
import { ReportHeader } from "./ReportHeader";
import { ReportSection } from "./ReportSection";
import { ReportSidebar } from "./ReportSidebar";
import { ResurrectionOverview, type CopyState } from "./ResurrectionOverview";
import {
  REPORT_SECTIONS,
  classifyFindings,
  filterFindings,
  prioritizedRecommendations,
  severityCounts,
  type ReportSectionId
} from "./reportModel";
import { useReportNavigation } from "./useReportNavigation";
import type { Callback } from "../../lib/callback";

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
  const { openSections, activeSection, toggleSection, jumpTo } = useReportNavigation();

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
      body: <ReportIdentity artifact={artifact} scannedLabel={scannedLabel} />
    },
    "report-anatomy": {
      body: <ScanAnatomy artifact={artifact} />
    },
    "report-limits": {
      body: <ScanLimits />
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
        <ReportHeader
          artifact={artifact}
          exportState={exportState}
          onExport={onExport}
          onRescan={onRescan}
        />

        <ResurrectionOverview
          artifact={artifact}
          brief={brief}
          diff={diff}
          diffState={diffState}
          onJump={jumpTo}
          copyState={copyState}
          onCopySpec={copySpec}
        />

        <ReportSummary artifact={artifact} findingCount={filtered.length} counts={counts} />

        <ReportFilters
          query={query}
          severity={severity}
          findingCount={filtered.length}
          onQueryChange={setQuery}
          onSeverityChange={setSeverity}
        />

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

      <ReportSidebar
        artifact={artifact}
        activeSection={activeSection}
        scannedLabel={scannedLabel}
        onJump={jumpTo}
      />
    </div>
  );
}
