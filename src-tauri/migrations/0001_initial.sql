-- RE.LIC initial schema.
-- A source row intentionally stores only the display name: the absolute scan
-- path is transient renderer state and must not be persisted.
-- Evidence rows store redacted observations only; no column holds a file body
-- or a raw secret value.

CREATE TABLE IF NOT EXISTS source (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS scan (
    id TEXT PRIMARY KEY,
    source_id TEXT NOT NULL REFERENCES source(id) ON DELETE CASCADE,
    status TEXT NOT NULL,
    completed_at TEXT NOT NULL,
    demo INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS evidence (
    id TEXT PRIMARY KEY,
    scan_id TEXT NOT NULL REFERENCES scan(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    category TEXT NOT NULL,
    observation TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    line_start INTEGER,
    line_end INTEGER,
    file_fingerprint TEXT NOT NULL,
    confidence REAL NOT NULL,
    redacted INTEGER NOT NULL,
    rule_id TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS finding (
    id TEXT PRIMARY KEY,
    scan_id TEXT NOT NULL REFERENCES scan(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    claim_type TEXT NOT NULL,
    confidence REAL NOT NULL,
    rule_id TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS finding_evidence (
    finding_id TEXT NOT NULL REFERENCES finding(id) ON DELETE CASCADE,
    evidence_id TEXT NOT NULL REFERENCES evidence(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (finding_id, evidence_id)
);

CREATE TABLE IF NOT EXISTS capability (
    id TEXT PRIMARY KEY,
    scan_id TEXT NOT NULL REFERENCES scan(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL,
    claim_type TEXT NOT NULL,
    confidence REAL NOT NULL,
    rule_id TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS capability_evidence (
    capability_id TEXT NOT NULL REFERENCES capability(id) ON DELETE CASCADE,
    evidence_id TEXT NOT NULL REFERENCES evidence(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (capability_id, evidence_id)
);

CREATE TABLE IF NOT EXISTS opportunity (
    id TEXT PRIMARY KEY,
    scan_id TEXT NOT NULL REFERENCES scan(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    claim_type TEXT NOT NULL,
    confidence REAL NOT NULL,
    status TEXT NOT NULL,
    rule_id TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS opportunity_capability (
    opportunity_id TEXT NOT NULL REFERENCES opportunity(id) ON DELETE CASCADE,
    capability_id TEXT NOT NULL REFERENCES capability(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (opportunity_id, capability_id)
);

CREATE TABLE IF NOT EXISTS opportunity_evidence (
    opportunity_id TEXT NOT NULL REFERENCES opportunity(id) ON DELETE CASCADE,
    evidence_id TEXT NOT NULL REFERENCES evidence(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (opportunity_id, evidence_id)
);

CREATE TABLE IF NOT EXISTS resurrection (
    id TEXT PRIMARY KEY,
    scan_id TEXT NOT NULL REFERENCES scan(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    opportunity_id TEXT NOT NULL REFERENCES opportunity(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    claim_type TEXT NOT NULL,
    confidence REAL NOT NULL,
    product_concept TEXT NOT NULL,
    target_customer TEXT NOT NULL,
    problem_statement TEXT NOT NULL,
    value_proposition TEXT NOT NULL,
    existing_assets TEXT NOT NULL,
    missing_pieces TEXT NOT NULL,
    mvp_scope TEXT NOT NULL,
    technical_roadmap TEXT NOT NULL,
    validation_experiment TEXT NOT NULL,
    assumptions TEXT NOT NULL,
    uncertainty TEXT NOT NULL,
    rule_id TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS resurrection_finding (
    resurrection_id TEXT NOT NULL REFERENCES resurrection(id) ON DELETE CASCADE,
    finding_id TEXT NOT NULL REFERENCES finding(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (resurrection_id, finding_id)
);

CREATE TABLE IF NOT EXISTS resurrection_capability (
    resurrection_id TEXT NOT NULL REFERENCES resurrection(id) ON DELETE CASCADE,
    capability_id TEXT NOT NULL REFERENCES capability(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (resurrection_id, capability_id)
);

CREATE TABLE IF NOT EXISTS resurrection_evidence (
    resurrection_id TEXT NOT NULL REFERENCES resurrection(id) ON DELETE CASCADE,
    evidence_id TEXT NOT NULL REFERENCES evidence(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (resurrection_id, evidence_id)
);

CREATE TABLE IF NOT EXISTS graph_node (
    id TEXT NOT NULL,
    scan_id TEXT NOT NULL REFERENCES scan(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    layer TEXT NOT NULL,
    label TEXT NOT NULL,
    claim_type TEXT NOT NULL,
    confidence REAL NOT NULL,
    PRIMARY KEY (scan_id, id)
);

CREATE TABLE IF NOT EXISTS graph_node_evidence (
    scan_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    evidence_id TEXT NOT NULL REFERENCES evidence(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (scan_id, node_id, evidence_id),
    FOREIGN KEY (scan_id, node_id) REFERENCES graph_node(scan_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS graph_edge (
    id TEXT NOT NULL,
    scan_id TEXT NOT NULL REFERENCES scan(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    from_node TEXT NOT NULL,
    to_node TEXT NOT NULL,
    relationship TEXT NOT NULL,
    claim_type TEXT NOT NULL,
    confidence REAL NOT NULL,
    PRIMARY KEY (scan_id, id)
);

CREATE TABLE IF NOT EXISTS graph_edge_evidence (
    scan_id TEXT NOT NULL,
    edge_id TEXT NOT NULL,
    evidence_id TEXT NOT NULL REFERENCES evidence(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (scan_id, edge_id, evidence_id),
    FOREIGN KEY (scan_id, edge_id) REFERENCES graph_edge(scan_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS preference (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_scan_source_completed ON scan(source_id, completed_at DESC);
CREATE INDEX IF NOT EXISTS idx_evidence_scan_category ON evidence(scan_id, category);
CREATE INDEX IF NOT EXISTS idx_finding_scan_claim_type ON finding(scan_id, claim_type);
CREATE INDEX IF NOT EXISTS idx_capability_scan ON capability(scan_id);
CREATE INDEX IF NOT EXISTS idx_opportunity_scan_status ON opportunity(scan_id, status);
