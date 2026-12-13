import { useEffect, useMemo, useRef, useState, type JSX, type KeyboardEvent } from "react";
import type {
  EvidenceDto,
  EvidencePreview,
  FindingDto,
  GraphEdgeDto,
  GraphNodeDto,
  OpportunityDto
} from "../../app/model";
import { tauriApi } from "../../app/tauri";
import { ClaimBadge, claimLabel } from "../../components/ClaimBadge";
import { confidenceLabel } from "../../components/EvidenceList";
import { PagedList } from "../../components/PagedList";
import { SeverityBadge } from "../../components/SeverityBadge";
import { buildEvidenceIndex, evidenceSummary } from "../../lib/evidence";
import type { Callback } from "../../lib/callback";

const LAYERS = [
  "repository",
  "capability",
  "problem",
  "audience",
  "product",
  "monetization",
  "resurrection"
] as const;

// Display names for node kinds; the data keeps its own identifiers.
const KIND_LABELS = new Map<string, string>([
  ["repository", "project"],
  ["capability", "feature"],
  ["problem", "problem"],
  ["audience", "audience"],
  ["product", "product idea"],
  ["monetization", "pricing"],
  ["resurrection", "plan"]
]);

function kindLabel(kind: string): string {
  return KIND_LABELS.get(kind) ?? kind;
}

const WIDTH = 1400;
const MIN_HEIGHT = 620;
const HORIZONTAL_PADDING = 110;
const VERTICAL_PADDING = 70;
const ROW_GAP = 56;
const NODE_HALF_WIDTH = 82;

type Position = { x: number; y: number };

type PreviewState =
  | { kind: "idle" }
  | { kind: "loading"; evidenceId: string }
  | { kind: "ready"; evidenceId: string; preview: EvidencePreview }
  | { kind: "error"; evidenceId: string; message: string };

function graphHeight(nodes: GraphNodeDto[]): number {
  const maxRows = Math.max(
    1,
    ...LAYERS.map((layer) => nodes.filter((node) => node.kind === layer).length)
  );
  return Math.max(MIN_HEIGHT, VERTICAL_PADDING * 2 + (maxRows - 1) * ROW_GAP);
}

function layoutNodes(nodes: GraphNodeDto[], height: number): Map<string, Position> {
  const positions = new Map<string, Position>();
  const span = WIDTH - HORIZONTAL_PADDING * 2;
  const step = span / (LAYERS.length - 1);

  LAYERS.forEach((layer, column) => {
    const group = nodes.filter((node) => node.kind === layer);
    group.forEach((node, row) => {
      const x = HORIZONTAL_PADDING + column * step;
      const y =
        group.length === 1
          ? height / 2
          : VERTICAL_PADDING +
            (row * (height - VERTICAL_PADDING * 2)) / (group.length - 1);
      positions.set(node.id, { x, y });
    });
  });

  return positions;
}

function edgePath(from: Position, to: Position): string {
  const startX = from.x + NODE_HALF_WIDTH;
  const endX = to.x - NODE_HALF_WIDTH;
  const curve = Math.max(36, (endX - startX) / 2);
  return `M ${startX} ${from.y} C ${startX + curve} ${from.y}, ${endX - curve} ${to.y}, ${endX} ${to.y}`;
}

function opportunityIdFor(node: GraphNodeDto): string {
  if (node.kind === "product" && node.id.startsWith("product:")) {
    return node.id.slice("product:".length);
  }
  return node.id;
}

function previewErrorMessage(error: unknown): string {
  if (typeof error === "object" && error !== null && "code" in error) {
    const code = (error as { code?: unknown }).code;
    if (code === "PreviewChanged") {
      return "The file changed since the scan, so its snippet is withheld.";
    }
    if (code === "PreviewUnavailable") {
      return "A preview is not available for this evidence.";
    }
  }
  return "The snippet could not be read.";
}

export function OpportunityGraph({
  graph,
  evidence,
  findings = [],
  opportunities = [],
  artifactId,
  sourceToken,
  onSelectOpportunity
}: {
  graph: { nodes: GraphNodeDto[]; edges: GraphEdgeDto[] };
  evidence: EvidenceDto[];
  findings?: FindingDto[];
  opportunities?: OpportunityDto[];
  artifactId?: string;
  sourceToken?: string;
  onSelectOpportunity: Callback<[opportunityId: string]>;
}): JSX.Element {
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [hoveredId, setHoveredId] = useState<string | null>(null);
  const [preview, setPreview] = useState<PreviewState>({ kind: "idle" });
  const drawerHeading = useRef<HTMLHeadingElement | null>(null);
  const nodeButtons = useRef<Map<string, HTMLButtonElement>>(new Map());
  const evidenceById = useMemo(() => buildEvidenceIndex(evidence), [evidence]);
  const findingsById = useMemo(
    () => new Map(findings.map((finding) => [finding.id, finding])),
    [findings]
  );
  const opportunitiesById = useMemo(
    () => new Map(opportunities.map((opportunity) => [opportunity.id, opportunity])),
    [opportunities]
  );
  // Layout depends only on the nodes, so hovering never recomputes it.
  const { height, positions } = useMemo(() => {
    const nodeHeight = graphHeight(graph.nodes);
    return { height: nodeHeight, positions: layoutNodes(graph.nodes, nodeHeight) };
  }, [graph.nodes]);
  const selected = graph.nodes.find((node) => node.id === selectedId) ?? null;
  const hasNodes = positions.size > 0;
  const canPreview = Boolean(sourceToken && artifactId);

  const linkedFindings = useMemo(() => {
    if (!selected) {
      return [];
    }
    const explicit = selected.findingIds
      .map((id) => findingsById.get(id))
      .filter((finding): finding is FindingDto => Boolean(finding));
    if (explicit.length > 0) {
      return explicit;
    }
    const nodeEvidence = new Set(selected.evidenceIds);
    return findings.filter((finding) =>
      finding.evidenceIds.some((id) => nodeEvidence.has(id))
    );
  }, [selected, findingsById, findings]);

  const linkedOpportunities = useMemo(() => {
    if (!selected) {
      return [];
    }
    const explicit = selected.opportunityIds
      .map((id) => opportunitiesById.get(id))
      .filter((opportunity): opportunity is OpportunityDto => Boolean(opportunity));
    if (explicit.length > 0) {
      return explicit;
    }
    const nodeEvidence = new Set(selected.evidenceIds);
    return opportunities.filter((opportunity) =>
      opportunity.evidenceIds.some((id) => nodeEvidence.has(id))
    );
  }, [selected, opportunitiesById, opportunities]);

  useEffect(() => {
    if (selectedId) {
      drawerHeading.current?.focus();
    }
  }, [selectedId]);

  const select = (nodeId: string) => {
    setSelectedId(nodeId);
    setPreview({ kind: "idle" });
  };

  const closeDrawer = () => {
    const returnTo = selectedId ? nodeButtons.current.get(selectedId) : undefined;
    setSelectedId(null);
    returnTo?.focus();
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLButtonElement>, nodeId: string) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      select(nodeId);
    }
  };

  const loadPreview = (evidenceId: string) => {
    if (!sourceToken || !artifactId) {
      return;
    }
    setPreview({ kind: "loading", evidenceId });
    tauriApi
      .readEvidencePreview(sourceToken, artifactId, evidenceId)
      .then((result) => {
        setPreview({ kind: "ready", evidenceId, preview: result });
      })
      .catch((error: unknown) => {
        setPreview({ kind: "error", evidenceId, message: previewErrorMessage(error) });
      });
  };

  const edgeActive = (edge: GraphEdgeDto): boolean => {
    const focus = hoveredId ?? selectedId;
    return focus !== null && (edge.sourceId === focus || edge.targetId === focus);
  };

  return (
    <div className="graph-shell">
      <div className="graph-scroll">
        <div className="graph-canvas" style={{ aspectRatio: `${WIDTH} / ${height}` }}>
          <div className="graph-visual" role="img" aria-label="Idea map">
            <svg viewBox={`0 0 ${WIDTH} ${height}`} aria-hidden="true" focusable="false">
              <defs>
                <marker
                  id="graph-arrow"
                  viewBox="0 0 10 10"
                  refX="9"
                  refY="5"
                  markerWidth="6"
                  markerHeight="6"
                  orient="auto-start-reverse"
                >
                  <path d="M 0 0 L 10 5 L 0 10 z" className="graph-arrowhead" />
                </marker>
              </defs>
              {graph.edges.map((edge) => {
                const from = positions.get(edge.sourceId);
                const to = positions.get(edge.targetId);
                if (!from || !to) {
                  return null;
                }
                return (
                  <path
                    key={edge.id}
                    className="graph-edge"
                    d={edgePath(from, to)}
                    markerEnd="url(#graph-arrow)"
                    data-edge-id={edge.id}
                    data-active={edgeActive(edge) ? "true" : "false"}
                  />
                );
              })}
            </svg>
          </div>

          <div className="graph-node-layer">
            {graph.nodes.map((node) => {
              const position = positions.get(node.id);
              if (!position) {
                return null;
              }
              return (
                <button
                  key={node.id}
                  ref={(element) => {
                    if (element) {
                      nodeButtons.current.set(node.id, element);
                    } else {
                      nodeButtons.current.delete(node.id);
                    }
                  }}
                  type="button"
                  className="graph-node"
                  title={node.label}
                  data-kind={node.kind}
                  data-hovered={hoveredId === node.id ? "true" : "false"}
                  style={{
                    left: `${(position.x / WIDTH) * 100}%`,
                    top: `${(position.y / height) * 100}%`
                  }}
                  aria-label={`${node.label}, ${kindLabel(node.kind)}, ${claimLabel(node.claimType)}`}
                  aria-pressed={selectedId === node.id}
                  onClick={() => { select(node.id); }}
                  onMouseEnter={() => { setHoveredId(node.id); }}
                  onMouseLeave={() => { setHoveredId(null); }}
                  onFocus={() => { setHoveredId(node.id); }}
                  onBlur={() => { setHoveredId(null); }}
                  onKeyDown={(event) => { handleKeyDown(event, node.id); }}
                >
                  <span className="graph-node-kind">{kindLabel(node.kind)}</span>
                  <span className="graph-node-label">{node.label}</span>
                </button>
              );
            })}
          </div>
        </div>
      </div>

      <aside className="graph-detail graph-drawer" aria-label="Node details">
        {selected ? (
          <>
            <div className="graph-detail-head">
              <div>
                <p className="sidebar-label">{kindLabel(selected.kind)}</p>
                <h3 ref={drawerHeading} tabIndex={-1}>
                  {selected.label}
                </h3>
              </div>
              <div className="graph-drawer-actions">
                <ClaimBadge claimType={selected.claimType} />
                <button
                  type="button"
                  className="button button-quiet"
                  onClick={closeDrawer}
                >
                  Close details
                </button>
              </div>
            </div>
            <p className="graph-confidence">Confidence: {confidenceLabel(selected.confidence)}</p>

            <section className="drawer-section" aria-labelledby="drawer-findings">
              <h4 id="drawer-findings">Linked findings</h4>
              {linkedFindings.length === 0 ? (
                <p className="quiet-note">No findings share evidence with this node.</p>
              ) : (
                <PagedList
                  key={selected.id}
                  className="drawer-links"
                  noun="findings"
                  items={linkedFindings}
                  renderItem={(finding) => (
                    <li key={finding.id}>
                      <div className="drawer-link-head">
                        <SeverityBadge severity={finding.severity} />
                        <span>{finding.title}</span>
                        <ClaimBadge claimType={finding.claimType} />
                      </div>
                      <p>{finding.summary}</p>
                      {finding.recommendation ? (
                        <p className="drawer-recommendation">{finding.recommendation}</p>
                      ) : null}
                    </li>
                  )}
                />
              )}
            </section>

            {linkedOpportunities.length > 0 ? (
              <section className="drawer-section" aria-labelledby="drawer-opportunities">
                <h4 id="drawer-opportunities">Linked product ideas</h4>
                <PagedList
                  key={selected.id}
                  className="drawer-links"
                  noun="ideas"
                  items={linkedOpportunities}
                  renderItem={(opportunity) => (
                    <li key={opportunity.id}>
                      <div className="drawer-link-head">
                        <span>{opportunity.title}</span>
                        <ClaimBadge claimType={opportunity.claimType} />
                      </div>
                      <p>{opportunity.rationale}</p>
                    </li>
                  )}
                />
              </section>
            ) : null}

            <section className="drawer-section" aria-labelledby="drawer-evidence">
              <h4 id="drawer-evidence">Evidence</h4>
              {selected.evidenceIds.length === 0 ? (
                <p className="quiet-note">No evidence is linked to this node.</p>
              ) : (
                <PagedList
                  key={selected.id}
                  className="drawer-evidence"
                  noun="evidence"
                  items={selected.evidenceIds}
                  renderItem={(evidenceId) => {
                    const item = evidenceById.get(evidenceId);
                    const active =
                      preview.kind !== "idle" && preview.evidenceId === evidenceId
                        ? preview
                        : null;
                    return item ? (
                      <li key={evidenceId}>
                        <div className="drawer-evidence-row">
                          <span>{evidenceSummary(item)}</span>
                          {canPreview ? (
                            <button
                              type="button"
                              className="button button-quiet"
                              onClick={() => { loadPreview(evidenceId); }}
                              disabled={active?.kind === "loading"}
                            >
                              {active?.kind === "loading" ? "Reading…" : "Preview snippet"}
                            </button>
                          ) : null}
                        </div>
                        {active && active.kind === "ready" ? (
                          <div className="preview-block">
                            <p className="preview-note">
                              {active.preview.relativePath}:{active.preview.lineStart}–
                              {active.preview.lineEnd}
                              {active.preview.truncated ? " · truncated" : ""}
                              {active.preview.maskedLines > 0
                                ? ` · ${active.preview.maskedLines} credential line(s) masked`
                                : ""}
                            </p>
                            <pre>
                              {active.preview.lines.map((line) => (
                                <span key={line.number} className="preview-line">
                                  <span className="preview-line-number">{line.number}</span>
                                  <span>{line.text}</span>
                                </span>
                              ))}
                            </pre>
                          </div>
                        ) : null}
                        {active && active.kind === "error" ? (
                          <p className="quiet-note" role="status">
                            {active.message}
                          </p>
                        ) : null}
                      </li>
                    ) : (
                      <li key={evidenceId} className="evidence-missing">
                        Evidence unavailable
                      </li>
                    );
                  }}
                />
              )}
              {!canPreview ? (
                <p className="quiet-note">
                  Snippet previews need the folder from this session. Rescan the folder to enable
                  them.
                </p>
              ) : null}
            </section>

            {selected.kind === "product" ? (
              <button
                type="button"
                className="button button-primary"
                onClick={() => { onSelectOpportunity(opportunityIdFor(selected)); }}
              >
                View plan
              </button>
            ) : null}
          </>
        ) : (
          <>
            <p>Select a node to inspect its evidence links.</p>
            {hasNodes ? (
              <p className="quiet-note">
                Hover to trace edges. Select a node to open its evidence drawer.
              </p>
            ) : (
              <p className="quiet-note">No graph nodes were recovered.</p>
            )}
          </>
        )}
      </aside>
    </div>
  );
}
