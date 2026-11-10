import { useMemo, useState, type JSX, type KeyboardEvent } from "react";
import type { EvidenceDto, GraphEdgeDto, GraphNodeDto } from "@/app/model";
import { ClaimBadge } from "@/components/ClaimBadge";
import { buildEvidenceIndex, evidenceSummary } from "@/lib/evidence";

const LAYERS = [
  "repository",
  "capability",
  "problem",
  "audience",
  "product",
  "monetization",
  "resurrection"
] as const;

const WIDTH = 1400;
const MIN_HEIGHT = 620;
const HORIZONTAL_PADDING = 110;
const VERTICAL_PADDING = 70;
const ROW_GAP = 56;
const NODE_HALF_WIDTH = 82;

type Position = { x: number; y: number };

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

export function OpportunityGraph({
  graph,
  evidence,
  onSelectOpportunity
}: {
  graph: { nodes: GraphNodeDto[]; edges: GraphEdgeDto[] };
  evidence: EvidenceDto[];
  onSelectOpportunity: (opportunityId: string) => void;
}): JSX.Element {
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const evidenceById = useMemo(() => buildEvidenceIndex(evidence), [evidence]);
  const height = graphHeight(graph.nodes);
  const positions = layoutNodes(graph.nodes, height);
  const selected = graph.nodes.find((node) => node.id === selectedId) ?? null;
  const hasNodes = positions.size > 0;

  const select = (nodeId: string) => {
    setSelectedId(nodeId);
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLButtonElement>, nodeId: string) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      select(nodeId);
    }
  };

  return (
    <div className="graph-shell">
      <div className="graph-scroll">
        <div className="graph-canvas" style={{ aspectRatio: `${WIDTH} / ${height}` }}>
          <div className="graph-visual" role="img" aria-label="Opportunity graph">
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
                  type="button"
                  className="graph-node"
                  data-kind={node.kind}
                  style={{
                    left: `${(position.x / WIDTH) * 100}%`,
                    top: `${(position.y / height) * 100}%`
                  }}
                  aria-label={`${node.label}, ${node.claimType}`}
                  aria-pressed={selectedId === node.id}
                  onClick={() => select(node.id)}
                  onKeyDown={(event) => handleKeyDown(event, node.id)}
                >
                  <span className="graph-node-kind">{node.kind}</span>
                  <span className="graph-node-label">{node.label}</span>
                </button>
              );
            })}
          </div>
        </div>
      </div>

      <div className="graph-detail" aria-live="polite">
        {selected ? (
          <>
            <div className="graph-detail-head">
              <h3>{selected.label}</h3>
              <ClaimBadge claimType={selected.claimType} />
            </div>
            <p className="graph-confidence">Confidence: {selected.confidence.toFixed(2)}</p>
            <ul className="graph-evidence">
              {selected.evidenceIds.map((evidenceId) => {
                const item = evidenceById.get(evidenceId);
                return item ? (
                  <li key={evidenceId}>{evidenceSummary(item)}</li>
                ) : (
                  <li key={evidenceId} className="evidence-missing">
                    Evidence unavailable
                  </li>
                );
              })}
            </ul>
            {selected.evidenceIds.length === 0 ? (
              <p className="quiet-note">No evidence is linked to this node.</p>
            ) : null}
            {selected.kind === "product" ? (
              <button
                type="button"
                className="button button-primary"
                onClick={() => onSelectOpportunity(opportunityIdFor(selected))}
              >
                Open resurrection
              </button>
            ) : null}
          </>
        ) : (
          <>
            <p>Select a node to inspect its evidence links.</p>
            {hasNodes ? (
              <p className="quiet-note">Each node lists its evidence when selected.</p>
            ) : (
              <p className="quiet-note">No graph nodes were recovered.</p>
            )}
          </>
        )}
      </div>
    </div>
  );
}
