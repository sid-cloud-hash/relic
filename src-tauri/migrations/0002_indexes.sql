-- Additive indexes only. This migration changes no column, row, or constraint,
-- so an existing vault keeps every artifact and can still be opened by the
-- previous schema version for reads.
--
-- SQLite does not index foreign-key child columns automatically. Without these
-- indexes, deleting a scan or source cascades through every link table with a
-- full scan per row.

CREATE INDEX IF NOT EXISTS idx_scan_completed ON scan(completed_at DESC);

CREATE INDEX IF NOT EXISTS idx_finding_evidence_evidence
    ON finding_evidence(evidence_id);
CREATE INDEX IF NOT EXISTS idx_capability_evidence_evidence
    ON capability_evidence(evidence_id);
CREATE INDEX IF NOT EXISTS idx_opportunity_capability_capability
    ON opportunity_capability(capability_id);
CREATE INDEX IF NOT EXISTS idx_opportunity_evidence_evidence
    ON opportunity_evidence(evidence_id);
CREATE INDEX IF NOT EXISTS idx_resurrection_finding_finding
    ON resurrection_finding(finding_id);
CREATE INDEX IF NOT EXISTS idx_resurrection_capability_capability
    ON resurrection_capability(capability_id);
CREATE INDEX IF NOT EXISTS idx_resurrection_evidence_evidence
    ON resurrection_evidence(evidence_id);
CREATE INDEX IF NOT EXISTS idx_graph_node_evidence_evidence
    ON graph_node_evidence(evidence_id);
CREATE INDEX IF NOT EXISTS idx_graph_edge_evidence_evidence
    ON graph_edge_evidence(evidence_id);
