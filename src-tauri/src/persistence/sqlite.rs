//! SQLite persistence for RE.LIC scan projections.
//!
//! `SqliteStore` is the single write path for scan artifacts. Every save runs in
//! one transaction; link rows are position-ordered so evidence trails round-trip
//! exactly. Only redacted observations ever reach the database.

use std::collections::HashSet;
use std::error::Error;
use std::fmt;
use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::domain::model::{
    Artifact, ArtifactSummary, Capability, ClaimType, Evidence, Finding, GraphEdge, GraphLayer,
    GraphNode, Opportunity, OpportunityGraph, Resurrection, ScanStatus,
};

const MIGRATION_SQL: &str = include_str!("../../migrations/0001_initial.sql");
const REDACTED_SECRET_OBSERVATION: &str = "Potential credential detected [REDACTED]";

#[derive(Debug)]
pub enum StoreError {
    Database(String),
    InvalidArtifact(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Database(message) => write!(f, "storage failure: {message}"),
            StoreError::InvalidArtifact(message) => write!(f, "invalid artifact: {message}"),
        }
    }
}

impl Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        StoreError::Database(error.to_string())
    }
}

impl From<uuid::Error> for StoreError {
    fn from(error: uuid::Error) -> Self {
        StoreError::Database(error.to_string())
    }
}

pub struct SqliteStore {
    conn: Connection,
}

impl SqliteStore {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let conn = Connection::open(path)?;
        Self::from_connection(conn)
    }

    pub fn in_memory() -> Result<Self, StoreError> {
        let conn = Connection::open_in_memory()?;
        Self::from_connection(conn)
    }

    fn from_connection(mut conn: Connection) -> Result<Self, StoreError> {
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version < 1 {
            let tx = conn.transaction()?;
            tx.execute_batch(MIGRATION_SQL)?;
            tx.pragma_update(None, "user_version", 1)?;
            tx.commit()?;
        }
        Ok(Self { conn })
    }

    /// Stores one immutable artifact in a single transaction.
    ///
    /// The source row is owned by this artifact (`source.id == artifact.id`);
    /// its absolute path is never stored. Returns `InvalidArtifact` if any
    /// capability, finding, or opportunity has no evidence link, if a link
    /// points outside the artifact's evidence set, or if the id already exists.
    pub fn save_artifact(&self, artifact: &Artifact) -> Result<(), StoreError> {
        self.validate_privacy(artifact)?;
        self.validate_links(artifact)?;

        let already_exists: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM scan WHERE id = ?1)",
            params![artifact.id.to_string()],
            |row| row.get(0),
        )?;
        if already_exists {
            return Err(StoreError::InvalidArtifact(
                "an artifact with this id is already stored".to_string(),
            ));
        }

        let tx = self.conn.unchecked_transaction()?;

        tx.execute(
            "INSERT INTO source (id, name, created_at) VALUES (?1, ?2, ?3)",
            params![
                artifact.id.to_string(),
                artifact.source_name,
                artifact.scanned_at
            ],
        )?;
        tx.execute(
            "INSERT INTO scan (id, source_id, status, completed_at, demo)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                artifact.id.to_string(),
                artifact.id.to_string(),
                artifact.status.as_str(),
                artifact.scanned_at,
                i64::from(artifact.demo)
            ],
        )?;

        for (position, evidence) in artifact.evidence.iter().enumerate() {
            tx.execute(
                "INSERT INTO evidence (
                    id, scan_id, position, category, observation, relative_path,
                    line_start, line_end, file_fingerprint, confidence, redacted, rule_id
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    evidence.id.to_string(),
                    artifact.id.to_string(),
                    position as i64,
                    evidence.category,
                    evidence.observation,
                    evidence.relative_path,
                    evidence.line_start.map(i64::from),
                    evidence.line_end.map(i64::from),
                    evidence.file_fingerprint,
                    f64::from(evidence.confidence),
                    i64::from(evidence.redacted),
                    evidence.rule_id
                ],
            )?;
        }

        for (position, finding) in artifact.findings.iter().enumerate() {
            tx.execute(
                "INSERT INTO finding (
                    id, scan_id, position, title, description, claim_type, confidence, rule_id
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    finding.id.to_string(),
                    artifact.id.to_string(),
                    position as i64,
                    finding.title,
                    finding.description,
                    finding.claim_type.as_str(),
                    f64::from(finding.confidence),
                    finding.rule_id
                ],
            )?;
            insert_links(
                &tx,
                "finding_evidence",
                "finding_id",
                &finding.id,
                "evidence_id",
                &finding.evidence_ids,
            )?;
        }

        for (position, capability) in artifact.capabilities.iter().enumerate() {
            tx.execute(
                "INSERT INTO capability (
                    id, scan_id, position, name, description, claim_type, confidence, rule_id
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    capability.id.to_string(),
                    artifact.id.to_string(),
                    position as i64,
                    capability.name,
                    capability.description,
                    capability.claim_type.as_str(),
                    f64::from(capability.confidence),
                    capability.rule_id
                ],
            )?;
            insert_links(
                &tx,
                "capability_evidence",
                "capability_id",
                &capability.id,
                "evidence_id",
                &capability.evidence_ids,
            )?;
        }

        for (position, opportunity) in artifact.opportunities.iter().enumerate() {
            tx.execute(
                "INSERT INTO opportunity (
                    id, scan_id, position, title, description, claim_type,
                    confidence, status, rule_id
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    opportunity.id.to_string(),
                    artifact.id.to_string(),
                    position as i64,
                    opportunity.title,
                    opportunity.description,
                    opportunity.claim_type.as_str(),
                    f64::from(opportunity.confidence),
                    opportunity.status,
                    opportunity.rule_id
                ],
            )?;
            insert_links(
                &tx,
                "opportunity_capability",
                "opportunity_id",
                &opportunity.id,
                "capability_id",
                &opportunity.capability_ids,
            )?;
            insert_links(
                &tx,
                "opportunity_evidence",
                "opportunity_id",
                &opportunity.id,
                "evidence_id",
                &opportunity.evidence_ids,
            )?;
        }

        for (position, resurrection) in artifact.resurrections.iter().enumerate() {
            tx.execute(
                "INSERT INTO resurrection (
                    id, scan_id, position, opportunity_id, title, claim_type, confidence,
                    product_concept, target_customer, problem_statement, value_proposition,
                    existing_assets, missing_pieces, mvp_scope, technical_roadmap,
                    validation_experiment, assumptions, uncertainty, rule_id
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                    ?16, ?17, ?18, ?19
                 )",
                params![
                    resurrection.id.to_string(),
                    artifact.id.to_string(),
                    position as i64,
                    resurrection.opportunity_id.to_string(),
                    resurrection.title,
                    resurrection.claim_type.as_str(),
                    f64::from(resurrection.confidence),
                    resurrection.product_concept,
                    resurrection.target_customer,
                    resurrection.problem_statement,
                    resurrection.value_proposition,
                    join_list(&resurrection.existing_assets),
                    join_list(&resurrection.missing_pieces),
                    join_list(&resurrection.mvp_scope),
                    join_list(&resurrection.technical_roadmap),
                    resurrection.validation_experiment,
                    join_list(&resurrection.assumptions),
                    join_list(&resurrection.uncertainty),
                    resurrection.rule_id
                ],
            )?;
            insert_links(
                &tx,
                "resurrection_finding",
                "resurrection_id",
                &resurrection.id,
                "finding_id",
                &resurrection.finding_ids,
            )?;
            insert_links(
                &tx,
                "resurrection_capability",
                "resurrection_id",
                &resurrection.id,
                "capability_id",
                &resurrection.capability_ids,
            )?;
            insert_links(
                &tx,
                "resurrection_evidence",
                "resurrection_id",
                &resurrection.id,
                "evidence_id",
                &resurrection.evidence_ids,
            )?;
        }

        for (position, node) in artifact.graph.nodes.iter().enumerate() {
            tx.execute(
                "INSERT INTO graph_node (
                    id, scan_id, position, layer, label, claim_type, confidence
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    node.id,
                    artifact.id.to_string(),
                    position as i64,
                    node.layer.as_str(),
                    node.label,
                    node.claim_type.as_str(),
                    f64::from(node.confidence)
                ],
            )?;
            insert_graph_node_evidence(&tx, &artifact.id, &node.id, &node.evidence_ids)?;
        }

        for (position, edge) in artifact.graph.edges.iter().enumerate() {
            tx.execute(
                "INSERT INTO graph_edge (
                    id, scan_id, position, from_node, to_node, relationship,
                    claim_type, confidence
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    edge.id,
                    artifact.id.to_string(),
                    position as i64,
                    edge.from,
                    edge.to,
                    edge.relationship,
                    edge.claim_type.as_str(),
                    f64::from(edge.confidence)
                ],
            )?;
            for (link_position, evidence_id) in edge.evidence_ids.iter().enumerate() {
                tx.execute(
                    "INSERT OR IGNORE INTO graph_edge_evidence (
                        scan_id, edge_id, evidence_id, position
                     ) VALUES (?1, ?2, ?3, ?4)",
                    params![
                        artifact.id.to_string(),
                        edge.id,
                        evidence_id.to_string(),
                        link_position as i64
                    ],
                )?;
            }
        }

        tx.commit()?;
        Ok(())
    }

    pub fn get_artifact(&self, id: &Uuid) -> Result<Option<Artifact>, StoreError> {
        let scan = self
            .conn
            .query_row(
                "SELECT s.id, src.name, s.completed_at, s.status, s.demo
                 FROM scan s JOIN source src ON src.id = s.source_id
                 WHERE s.id = ?1",
                params![id.to_string()],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                },
            )
            .optional()?;

        let Some((scan_id, source_name, scanned_at, status, demo)) = scan else {
            return Ok(None);
        };
        let scan_id = Uuid::parse_str(&scan_id)?;

        let evidence = self.load_evidence(&scan_id)?;
        let findings = self.load_findings(&scan_id)?;
        let capabilities = self.load_capabilities(&scan_id)?;
        let opportunities = self.load_opportunities(&scan_id)?;
        let resurrections = self.load_resurrections(&scan_id)?;
        let graph = self.load_graph(&scan_id)?;

        Ok(Some(Artifact {
            id: scan_id,
            source_name,
            scanned_at,
            status: ScanStatus::from_storage(&status)
                .ok_or_else(|| StoreError::Database("invalid scan status".to_string()))?,
            evidence,
            findings,
            capabilities,
            opportunities,
            graph,
            resurrections,
            demo: demo != 0,
        }))
    }

    pub fn list_artifact_summaries(&self) -> Result<Vec<ArtifactSummary>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT s.id, src.name, s.completed_at, s.status
             FROM scan s JOIN source src ON src.id = s.source_id
             ORDER BY s.completed_at DESC, s.rowid DESC",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?;

        let mut summaries = Vec::new();
        for row in rows {
            let (id, source_name, scanned_at, status) = row?;
            summaries.push(ArtifactSummary {
                id: Uuid::parse_str(&id)?,
                source_name,
                scanned_at,
                status: ScanStatus::from_storage(&status)
                    .ok_or_else(|| StoreError::Database("invalid scan status".to_string()))?,
            });
        }
        Ok(summaries)
    }

    /// Removes one artifact and its source row. Used only to roll back a scan
    /// whose commit completed at the same instant the user cancelled.
    pub fn delete_artifact(&self, id: &Uuid) -> Result<(), StoreError> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM scan WHERE id = ?1", params![id.to_string()])?;
        tx.execute("DELETE FROM source WHERE id = ?1", params![id.to_string()])?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_source(&self, source_id: &Uuid) -> Result<(), StoreError> {
        self.conn.execute(
            "DELETE FROM source WHERE id = ?1",
            params![source_id.to_string()],
        )?;
        Ok(())
    }

    fn validate_privacy(&self, artifact: &Artifact) -> Result<(), StoreError> {
        if !is_safe_source_name(&artifact.source_name) {
            return Err(StoreError::InvalidArtifact(
                "source name must be a plain name, not a path".to_string(),
            ));
        }
        for evidence in &artifact.evidence {
            if !is_safe_relative_path(&evidence.relative_path) {
                return Err(StoreError::InvalidArtifact(
                    "evidence path must be a forward-slash relative path".to_string(),
                ));
            }
            if is_credential_category(&evidence.category) {
                if !evidence.redacted {
                    return Err(StoreError::InvalidArtifact(
                        "credential evidence must be redacted".to_string(),
                    ));
                }
                if evidence.observation != REDACTED_SECRET_OBSERVATION {
                    return Err(StoreError::InvalidArtifact(
                        "credential observation must use the redacted marker".to_string(),
                    ));
                }
            }
        }
        Ok(())
    }

    fn validate_links(&self, artifact: &Artifact) -> Result<(), StoreError> {
        let evidence_ids: HashSet<Uuid> = artifact.evidence.iter().map(|item| item.id).collect();

        for capability in &artifact.capabilities {
            if capability.evidence_ids.is_empty() {
                return Err(StoreError::InvalidArtifact(
                    "capability has no evidence links".to_string(),
                ));
            }
            ensure_links_exist(&evidence_ids, &capability.evidence_ids)?;
        }
        for finding in &artifact.findings {
            if finding.evidence_ids.is_empty() {
                return Err(StoreError::InvalidArtifact(
                    "finding has no evidence links".to_string(),
                ));
            }
            ensure_links_exist(&evidence_ids, &finding.evidence_ids)?;
        }
        for opportunity in &artifact.opportunities {
            if opportunity.evidence_ids.is_empty() {
                return Err(StoreError::InvalidArtifact(
                    "opportunity has no evidence links".to_string(),
                ));
            }
            ensure_links_exist(&evidence_ids, &opportunity.evidence_ids)?;
        }
        for node in &artifact.graph.nodes {
            ensure_links_exist(&evidence_ids, &node.evidence_ids)?;
        }
        for edge in &artifact.graph.edges {
            ensure_links_exist(&evidence_ids, &edge.evidence_ids)?;
        }
        for resurrection in &artifact.resurrections {
            ensure_links_exist(&evidence_ids, &resurrection.evidence_ids)?;
        }
        Ok(())
    }

    fn load_evidence(&self, scan_id: &Uuid) -> Result<Vec<Evidence>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT id, category, observation, relative_path, line_start, line_end,
                    file_fingerprint, confidence, redacted, rule_id
             FROM evidence WHERE scan_id = ?1 ORDER BY position",
        )?;
        let rows = statement.query_map(params![scan_id.to_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<i64>>(4)?,
                row.get::<_, Option<i64>>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, f64>(7)?,
                row.get::<_, i64>(8)?,
                row.get::<_, String>(9)?,
            ))
        })?;

        let mut evidence = Vec::new();
        for row in rows {
            let (
                id,
                category,
                observation,
                relative_path,
                line_start,
                line_end,
                file_fingerprint,
                confidence,
                redacted,
                rule_id,
            ) = row?;
            evidence.push(Evidence {
                id: Uuid::parse_str(&id)?,
                category,
                observation,
                relative_path,
                line_start: line_start.map(|value| value as u32),
                line_end: line_end.map(|value| value as u32),
                file_fingerprint,
                confidence: confidence as f32,
                redacted: redacted != 0,
                rule_id,
            });
        }
        Ok(evidence)
    }

    fn load_findings(&self, scan_id: &Uuid) -> Result<Vec<Finding>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT id, title, description, claim_type, confidence, rule_id
             FROM finding WHERE scan_id = ?1 ORDER BY position",
        )?;
        let rows = statement.query_map(params![scan_id.to_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, f64>(4)?,
                row.get::<_, String>(5)?,
            ))
        })?;

        let mut findings = Vec::new();
        for row in rows {
            let (id, title, description, claim_type, confidence, rule_id) = row?;
            let id = Uuid::parse_str(&id)?;
            findings.push(Finding {
                id,
                title,
                description,
                claim_type: parse_claim_type(&claim_type)?,
                confidence: confidence as f32,
                evidence_ids: self.load_link_ids(
                    "finding_evidence",
                    "finding_id",
                    &id,
                    "evidence_id",
                )?,
                rule_id,
            });
        }
        Ok(findings)
    }

    fn load_capabilities(&self, scan_id: &Uuid) -> Result<Vec<Capability>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT id, name, description, claim_type, confidence, rule_id
             FROM capability WHERE scan_id = ?1 ORDER BY position",
        )?;
        let rows = statement.query_map(params![scan_id.to_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, f64>(4)?,
                row.get::<_, String>(5)?,
            ))
        })?;

        let mut capabilities = Vec::new();
        for row in rows {
            let (id, name, description, claim_type, confidence, rule_id) = row?;
            let id = Uuid::parse_str(&id)?;
            capabilities.push(Capability {
                id,
                name,
                description,
                claim_type: parse_claim_type(&claim_type)?,
                confidence: confidence as f32,
                evidence_ids: self.load_link_ids(
                    "capability_evidence",
                    "capability_id",
                    &id,
                    "evidence_id",
                )?,
                rule_id,
            });
        }
        Ok(capabilities)
    }

    fn load_opportunities(&self, scan_id: &Uuid) -> Result<Vec<Opportunity>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT id, title, description, claim_type, confidence, status, rule_id
             FROM opportunity WHERE scan_id = ?1 ORDER BY position",
        )?;
        let rows = statement.query_map(params![scan_id.to_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, f64>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
            ))
        })?;

        let mut opportunities = Vec::new();
        for row in rows {
            let (id, title, description, claim_type, confidence, status, rule_id) = row?;
            let id = Uuid::parse_str(&id)?;
            opportunities.push(Opportunity {
                id,
                title,
                description,
                claim_type: parse_claim_type(&claim_type)?,
                confidence: confidence as f32,
                capability_ids: self.load_link_ids(
                    "opportunity_capability",
                    "opportunity_id",
                    &id,
                    "capability_id",
                )?,
                evidence_ids: self.load_link_ids(
                    "opportunity_evidence",
                    "opportunity_id",
                    &id,
                    "evidence_id",
                )?,
                status,
                rule_id,
            });
        }
        Ok(opportunities)
    }

    fn load_resurrections(&self, scan_id: &Uuid) -> Result<Vec<Resurrection>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT id, opportunity_id, title, claim_type, confidence, product_concept,
                    target_customer, problem_statement, value_proposition, existing_assets,
                    missing_pieces, mvp_scope, technical_roadmap, validation_experiment,
                    assumptions, uncertainty, rule_id
             FROM resurrection WHERE scan_id = ?1 ORDER BY position",
        )?;
        let rows = statement.query_map(params![scan_id.to_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, f64>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, String>(9)?,
                row.get::<_, String>(10)?,
                row.get::<_, String>(11)?,
                row.get::<_, String>(12)?,
                row.get::<_, String>(13)?,
                row.get::<_, String>(14)?,
                row.get::<_, String>(15)?,
                row.get::<_, String>(16)?,
            ))
        })?;

        let mut resurrections = Vec::new();
        for row in rows {
            let (
                id,
                opportunity_id,
                title,
                claim_type,
                confidence,
                product_concept,
                target_customer,
                problem_statement,
                value_proposition,
                existing_assets,
                missing_pieces,
                mvp_scope,
                technical_roadmap,
                validation_experiment,
                assumptions,
                uncertainty,
                rule_id,
            ) = row?;
            let id = Uuid::parse_str(&id)?;
            resurrections.push(Resurrection {
                id,
                opportunity_id: Uuid::parse_str(&opportunity_id)?,
                title,
                claim_type: parse_claim_type(&claim_type)?,
                confidence: confidence as f32,
                product_concept,
                target_customer,
                problem_statement,
                value_proposition,
                existing_assets: split_list(&existing_assets),
                missing_pieces: split_list(&missing_pieces),
                mvp_scope: split_list(&mvp_scope),
                technical_roadmap: split_list(&technical_roadmap),
                validation_experiment,
                assumptions: split_list(&assumptions),
                uncertainty: split_list(&uncertainty),
                finding_ids: self.load_link_ids(
                    "resurrection_finding",
                    "resurrection_id",
                    &id,
                    "finding_id",
                )?,
                capability_ids: self.load_link_ids(
                    "resurrection_capability",
                    "resurrection_id",
                    &id,
                    "capability_id",
                )?,
                evidence_ids: self.load_link_ids(
                    "resurrection_evidence",
                    "resurrection_id",
                    &id,
                    "evidence_id",
                )?,
                rule_id,
            });
        }
        Ok(resurrections)
    }

    fn load_graph(&self, scan_id: &Uuid) -> Result<OpportunityGraph, StoreError> {
        let node_rows = {
            let mut statement = self.conn.prepare(
                "SELECT id, layer, label, claim_type, confidence
                 FROM graph_node WHERE scan_id = ?1 ORDER BY position",
            )?;
            let rows = statement.query_map(params![scan_id.to_string()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, f64>(4)?,
                ))
            })?;
            let mut nodes = Vec::new();
            for row in rows {
                nodes.push(row?);
            }
            nodes
        };

        let mut nodes = Vec::new();
        for (id, layer, label, claim_type, confidence) in node_rows {
            nodes.push(GraphNode {
                evidence_ids: self.load_graph_node_evidence(scan_id, &id)?,
                id,
                layer: GraphLayer::from_storage(&layer)
                    .ok_or_else(|| StoreError::Database("invalid graph layer".to_string()))?,
                label,
                claim_type: parse_claim_type(&claim_type)?,
                confidence: confidence as f32,
            });
        }

        let edge_rows = {
            let mut statement = self.conn.prepare(
                "SELECT id, from_node, to_node, relationship, claim_type, confidence
                 FROM graph_edge WHERE scan_id = ?1 ORDER BY position",
            )?;
            let rows = statement.query_map(params![scan_id.to_string()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, f64>(5)?,
                ))
            })?;
            let mut edges = Vec::new();
            for row in rows {
                edges.push(row?);
            }
            edges
        };

        let mut edges = Vec::new();
        for (id, from, to, relationship, claim_type, confidence) in edge_rows {
            edges.push(GraphEdge {
                evidence_ids: self.load_graph_edge_evidence(scan_id, &id)?,
                id,
                from,
                to,
                relationship,
                claim_type: parse_claim_type(&claim_type)?,
                confidence: confidence as f32,
            });
        }

        Ok(OpportunityGraph { nodes, edges })
    }

    fn load_graph_node_evidence(
        &self,
        scan_id: &Uuid,
        node_id: &str,
    ) -> Result<Vec<Uuid>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT evidence_id FROM graph_node_evidence
             WHERE scan_id = ?1 AND node_id = ?2 ORDER BY position",
        )?;
        let rows = statement.query_map(params![scan_id.to_string(), node_id], |row| {
            row.get::<_, String>(0)
        })?;
        let mut ids = Vec::new();
        for row in rows {
            ids.push(Uuid::parse_str(&row?)?);
        }
        Ok(ids)
    }

    fn load_graph_edge_evidence(
        &self,
        scan_id: &Uuid,
        edge_id: &str,
    ) -> Result<Vec<Uuid>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT evidence_id FROM graph_edge_evidence
             WHERE scan_id = ?1 AND edge_id = ?2 ORDER BY position",
        )?;
        let rows = statement.query_map(params![scan_id.to_string(), edge_id], |row| {
            row.get::<_, String>(0)
        })?;
        let mut ids = Vec::new();
        for row in rows {
            ids.push(Uuid::parse_str(&row?)?);
        }
        Ok(ids)
    }

    fn load_link_ids(
        &self,
        table: &'static str,
        parent_column: &'static str,
        parent_id: &Uuid,
        child_column: &'static str,
    ) -> Result<Vec<Uuid>, StoreError> {
        let sql = format!(
            "SELECT {child_column} FROM {table} WHERE {parent_column} = ?1 ORDER BY position"
        );
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map(params![parent_id.to_string()], |row| {
            row.get::<_, String>(0)
        })?;
        let mut ids = Vec::new();
        for row in rows {
            ids.push(Uuid::parse_str(&row?)?);
        }
        Ok(ids)
    }

    #[cfg(test)]
    fn count_rows(&self, table: &'static str) -> Result<i64, StoreError> {
        let sql = format!("SELECT COUNT(*) FROM {table}");
        Ok(self.conn.query_row(&sql, [], |row| row.get(0))?)
    }
}

fn is_credential_category(category: &str) -> bool {
    matches!(
        category.to_ascii_lowercase().as_str(),
        "secret" | "secrets" | "credential" | "credentials"
    )
}

fn is_safe_relative_path(value: &str) -> bool {
    !value.is_empty()
        && !value.contains('\\')
        && Path::new(value).components().all(|component| {
            matches!(
                component,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
}

fn is_safe_source_name(value: &str) -> bool {
    !value.is_empty()
        && !value.contains('\\')
        && !value.contains('/')
        && value != ".."
        && value != "."
}

fn insert_links(
    tx: &rusqlite::Transaction<'_>,
    table: &'static str,
    parent_column: &'static str,
    parent_id: &Uuid,
    child_column: &'static str,
    child_ids: &[Uuid],
) -> Result<(), StoreError> {
    let sql = format!(
        "INSERT OR IGNORE INTO {table} ({parent_column}, {child_column}, position) VALUES (?1, ?2, ?3)"
    );
    for (position, child_id) in child_ids.iter().enumerate() {
        tx.execute(
            &sql,
            params![parent_id.to_string(), child_id.to_string(), position as i64],
        )?;
    }
    Ok(())
}

fn insert_graph_node_evidence(
    tx: &rusqlite::Transaction<'_>,
    scan_id: &Uuid,
    node_id: &str,
    evidence_ids: &[Uuid],
) -> Result<(), StoreError> {
    for (position, evidence_id) in evidence_ids.iter().enumerate() {
        tx.execute(
            "INSERT OR IGNORE INTO graph_node_evidence (scan_id, node_id, evidence_id, position)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                scan_id.to_string(),
                node_id,
                evidence_id.to_string(),
                position as i64
            ],
        )?;
    }
    Ok(())
}

fn ensure_links_exist(known: &HashSet<Uuid>, links: &[Uuid]) -> Result<(), StoreError> {
    for link in links {
        if !known.contains(link) {
            return Err(StoreError::InvalidArtifact(format!(
                "evidence link {link} is not present in the artifact"
            )));
        }
    }
    Ok(())
}

fn parse_claim_type(value: &str) -> Result<ClaimType, StoreError> {
    ClaimType::from_storage(value)
        .ok_or_else(|| StoreError::Database("invalid claim type".to_string()))
}

fn join_list(items: &[String]) -> String {
    items.join("\n")
}

fn split_list(value: &str) -> Vec<String> {
    if value.is_empty() {
        Vec::new()
    } else {
        value.split('\n').map(str::to_string).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::model::{GraphLayer, GraphNode};

    #[test]
    fn saves_an_artifact_without_secret_values() {
        let store = SqliteStore::in_memory().unwrap();
        let artifact = Artifact::for_test_with_redacted_secret();
        store.save_artifact(&artifact).unwrap();

        let saved = store.get_artifact(&artifact.id).unwrap().unwrap();
        assert!(saved.evidence[0].redacted);
        assert_eq!(
            saved.evidence[0].observation,
            "Potential credential detected [REDACTED]"
        );
        assert!(!saved.evidence[0].observation.contains("unit_test_value"));
    }

    #[test]
    fn round_trip_preserves_claim_links_and_order() {
        let store = SqliteStore::in_memory().unwrap();
        let mut artifact = Artifact::for_test_with_redacted_secret();
        let reversed: Vec<Uuid> = artifact.capabilities[0]
            .evidence_ids
            .iter()
            .rev()
            .copied()
            .collect();
        artifact.capabilities[0].evidence_ids = reversed.clone();
        let reversed_opportunity: Vec<Uuid> = artifact.opportunities[0]
            .evidence_ids
            .iter()
            .rev()
            .copied()
            .collect();
        artifact.opportunities[0].evidence_ids = reversed_opportunity.clone();
        artifact.resurrections[0].finding_ids = vec![artifact.findings[0].id];

        let finding_evidence = artifact.findings[0].evidence_ids.clone();
        let opportunity_capabilities = artifact.opportunities[0].capability_ids.clone();
        let resurrection_findings = artifact.resurrections[0].finding_ids.clone();
        let resurrection_capabilities = artifact.resurrections[0].capability_ids.clone();
        let resurrection_evidence = artifact.resurrections[0].evidence_ids.clone();

        store.save_artifact(&artifact).unwrap();
        let saved = store.get_artifact(&artifact.id).unwrap().unwrap();

        assert_eq!(saved.capabilities[0].evidence_ids, reversed);
        assert_eq!(saved.findings[0].evidence_ids, finding_evidence);
        assert_eq!(
            saved.opportunities[0].capability_ids,
            opportunity_capabilities
        );
        assert_eq!(saved.opportunities[0].evidence_ids, reversed_opportunity);
        assert_eq!(saved.resurrections[0].finding_ids, resurrection_findings);
        assert_eq!(
            saved.resurrections[0].capability_ids,
            resurrection_capabilities
        );
        assert_eq!(saved.resurrections[0].evidence_ids, resurrection_evidence);
        assert_eq!(saved.findings[0].claim_type, ClaimType::ObservedFact);
        assert_eq!(saved.opportunities[0].claim_type, ClaimType::Hypothesis);
        assert_eq!(saved.resurrections[0].assumptions.len(), 1);
        assert_eq!(
            saved.resurrections[0].existing_assets,
            vec!["RelicClient module"]
        );
        assert_eq!(saved.evidence.len(), 2);
    }

    #[test]
    fn rejects_claims_without_evidence_links() {
        let store = SqliteStore::in_memory().unwrap();
        let mut artifact = Artifact::for_test_with_redacted_secret();
        artifact.capabilities[0].evidence_ids.clear();

        let result = store.save_artifact(&artifact);
        assert!(matches!(result, Err(StoreError::InvalidArtifact(_))));
    }

    #[test]
    fn rejects_links_to_unknown_evidence() {
        let store = SqliteStore::in_memory().unwrap();
        let mut artifact = Artifact::for_test_with_redacted_secret();
        artifact.findings[0].evidence_ids.push(Uuid::new_v4());

        let result = store.save_artifact(&artifact);
        assert!(matches!(result, Err(StoreError::InvalidArtifact(_))));
    }

    #[test]
    fn rejects_duplicate_artifact_ids() {
        let store = SqliteStore::in_memory().unwrap();
        let artifact = Artifact::for_test_with_redacted_secret();
        store.save_artifact(&artifact).unwrap();

        let result = store.save_artifact(&artifact);
        assert!(matches!(result, Err(StoreError::InvalidArtifact(_))));
    }

    #[test]
    fn failed_save_rolls_back_partial_rows() {
        let store = SqliteStore::in_memory().unwrap();
        let first = Artifact::for_test_with_redacted_secret();
        store.save_artifact(&first).unwrap();

        let mut conflicting = Artifact::for_test_with_redacted_secret();
        let original = conflicting.evidence[0].id;
        let replacement = first.evidence[0].id;
        conflicting.evidence[0].id = replacement;
        let remap = |ids: &mut Vec<Uuid>| {
            for id in ids {
                if *id == original {
                    *id = replacement;
                }
            }
        };
        for capability in &mut conflicting.capabilities {
            remap(&mut capability.evidence_ids);
        }
        for finding in &mut conflicting.findings {
            remap(&mut finding.evidence_ids);
        }
        for opportunity in &mut conflicting.opportunities {
            remap(&mut opportunity.evidence_ids);
        }
        for resurrection in &mut conflicting.resurrections {
            remap(&mut resurrection.evidence_ids);
        }

        let result = store.save_artifact(&conflicting);
        assert!(matches!(result, Err(StoreError::Database(_))));
        assert!(store.get_artifact(&conflicting.id).unwrap().is_none());
        assert_eq!(store.count_rows("scan").unwrap(), 1);
        assert_eq!(store.count_rows("source").unwrap(), 1);
    }

    #[test]
    fn delete_source_cascades_to_every_projection() {
        let store = SqliteStore::in_memory().unwrap();
        let mut artifact = Artifact::for_test_with_redacted_secret();
        let evidence_id = artifact.evidence[0].id;
        artifact.resurrections[0].finding_ids = vec![artifact.findings[0].id];
        artifact.graph = OpportunityGraph {
            nodes: vec![
                GraphNode {
                    id: "repository".to_string(),
                    layer: GraphLayer::Repository,
                    label: "relic-mini-repo".to_string(),
                    claim_type: ClaimType::ObservedFact,
                    confidence: 1.0,
                    evidence_ids: vec![evidence_id],
                },
                GraphNode {
                    id: "capability:relicclient".to_string(),
                    layer: GraphLayer::Capability,
                    label: "RelicClient".to_string(),
                    claim_type: ClaimType::InferredInsight,
                    confidence: 0.7,
                    evidence_ids: vec![evidence_id],
                },
            ],
            edges: vec![GraphEdge {
                id: "repository->capability:relicclient".to_string(),
                from: "repository".to_string(),
                to: "capability:relicclient".to_string(),
                relationship: "contains".to_string(),
                claim_type: ClaimType::ObservedFact,
                confidence: 1.0,
                evidence_ids: vec![evidence_id],
            }],
        };
        store.save_artifact(&artifact).unwrap();
        assert!(store.get_artifact(&artifact.id).unwrap().is_some());

        store.delete_source(&artifact.id).unwrap();

        assert!(store.get_artifact(&artifact.id).unwrap().is_none());
        for table in [
            "scan",
            "evidence",
            "finding",
            "finding_evidence",
            "capability",
            "capability_evidence",
            "opportunity",
            "opportunity_capability",
            "opportunity_evidence",
            "resurrection",
            "resurrection_finding",
            "resurrection_capability",
            "resurrection_evidence",
            "graph_node",
            "graph_node_evidence",
            "graph_edge",
            "graph_edge_evidence",
        ] {
            assert_eq!(
                store.count_rows(table).unwrap(),
                0,
                "{table} should be empty"
            );
        }
        assert_eq!(store.count_rows("source").unwrap(), 0);
    }

    #[test]
    fn delete_artifact_removes_every_projection_row() {
        let store = SqliteStore::in_memory().unwrap();
        let artifact = Artifact::for_test_with_redacted_secret();
        store.save_artifact(&artifact).unwrap();

        store.delete_artifact(&artifact.id).unwrap();

        assert!(store.get_artifact(&artifact.id).unwrap().is_none());
        assert_eq!(store.count_rows("scan").unwrap(), 0);
        assert_eq!(store.count_rows("source").unwrap(), 0);
        assert_eq!(store.count_rows("evidence").unwrap(), 0);
    }

    #[test]
    fn list_artifacts_returns_newest_first() {
        let store = SqliteStore::in_memory().unwrap();

        let mut older = Artifact::for_test_with_redacted_secret();
        older.scanned_at = "2026-01-01T00:00:00Z".to_string();
        let mut newer = Artifact::for_test_with_redacted_secret();
        newer.scanned_at = "2026-02-01T00:00:00Z".to_string();

        store.save_artifact(&older).unwrap();
        store.save_artifact(&newer).unwrap();

        let artifacts = store.list_artifact_summaries().unwrap();
        assert_eq!(artifacts.len(), 2);
        assert_eq!(artifacts[0].id, newer.id);
        assert_eq!(artifacts[1].id, older.id);
        assert_eq!(artifacts[0].source_name, newer.source_name);
        assert_eq!(artifacts[0].status, ScanStatus::Complete);
    }

    #[test]
    fn graph_round_trips_with_evidence_links() {
        let store = SqliteStore::in_memory().unwrap();
        let mut artifact = Artifact::for_test_with_redacted_secret();
        let evidence_id = artifact.evidence[0].id;
        artifact.graph = OpportunityGraph {
            nodes: vec![GraphNode {
                id: "repository".to_string(),
                layer: GraphLayer::Repository,
                label: "relic-mini-repo".to_string(),
                claim_type: ClaimType::ObservedFact,
                confidence: 1.0,
                evidence_ids: vec![evidence_id],
            }],
            edges: vec![GraphEdge {
                id: "repository->capability:x".to_string(),
                from: "repository".to_string(),
                to: "capability:x".to_string(),
                relationship: "contains".to_string(),
                claim_type: ClaimType::ObservedFact,
                confidence: 1.0,
                evidence_ids: vec![evidence_id],
            }],
        };

        store.save_artifact(&artifact).unwrap();
        let saved = store.get_artifact(&artifact.id).unwrap().unwrap();

        assert_eq!(saved.graph.nodes.len(), 1);
        assert_eq!(saved.graph.nodes[0].evidence_ids, vec![evidence_id]);
        assert_eq!(saved.graph.edges[0].relationship, "contains");
        assert_eq!(saved.graph.edges[0].evidence_ids, vec![evidence_id]);
    }

    #[test]
    fn rejects_unredacted_or_unmarked_credentials() {
        let store = SqliteStore::in_memory().unwrap();

        let mut artifact = Artifact::for_test_with_redacted_secret();
        artifact.evidence[0].redacted = false;
        artifact.evidence[0].observation = "RELIC_DEMO_API_KEY=example_placeholder".to_string();
        assert!(matches!(
            store.save_artifact(&artifact),
            Err(StoreError::InvalidArtifact(_))
        ));

        let mut artifact = Artifact::for_test_with_redacted_secret();
        artifact.evidence[0].observation = "Detected example_placeholder".to_string();
        assert!(matches!(
            store.save_artifact(&artifact),
            Err(StoreError::InvalidArtifact(_))
        ));
    }

    #[test]
    fn rejects_absolute_or_traversing_paths() {
        let store = SqliteStore::in_memory().unwrap();

        for path in [
            "C:\\Users\\Hp\\.env",
            "../.env",
            "/etc/passwd",
            "src\\client.ts",
        ] {
            let mut artifact = Artifact::for_test_with_redacted_secret();
            artifact.evidence[1].relative_path = path.to_string();
            assert!(
                matches!(
                    store.save_artifact(&artifact),
                    Err(StoreError::InvalidArtifact(_))
                ),
                "{path} should be rejected"
            );
        }

        let mut artifact = Artifact::for_test_with_redacted_secret();
        artifact.source_name = "C:\\Users\\Hp".to_string();
        assert!(matches!(
            store.save_artifact(&artifact),
            Err(StoreError::InvalidArtifact(_))
        ));
    }

    #[test]
    fn redacted_fixture_persists_no_secret_in_evidence_or_resurrection_text() {
        let store = SqliteStore::in_memory().unwrap();
        let artifact = Artifact::for_test_with_redacted_secret();
        store.save_artifact(&artifact).unwrap();

        let hits: i64 = store
            .conn
            .query_row(
                "SELECT COUNT(*) FROM evidence WHERE observation LIKE '%unit_test_value%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(hits, 0);

        let leaked: i64 = store
            .conn
            .query_row(
                "SELECT COUNT(*) FROM resurrection WHERE existing_assets LIKE '%unit_test_value%'
                 OR assumptions LIKE '%unit_test_value%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(leaked, 0);
    }
}
