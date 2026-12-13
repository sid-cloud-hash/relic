//! SQLite persistence for RE.LIC scan projections.
//!
//! `SqliteStore` is the single write path for scan artifacts. Every save runs in
//! one transaction; link rows are position-ordered so evidence trails round-trip
//! exactly. Only redacted observations ever reach the database.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::fmt;
use std::path::Path;
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::domain::model::{
    Artifact, ArtifactSummary, Capability, ClaimType, Dependency, Evidence, Finding, GraphEdge,
    GraphLayer, GraphNode, Opportunity, OpportunityGraph, ProjectProfile, Resurrection, ScanStatus,
    Severity,
};

const MIGRATION_SQL: &str = include_str!("../../migrations/0001_initial.sql");
const MIGRATION_2_SQL: &str = include_str!("../../migrations/0002_indexes.sql");
const MIGRATION_3_SQL: &str = include_str!("../../migrations/0003_intelligence.sql");
const MIGRATION_4_SQL: &str = include_str!("../../migrations/0004_source_history.sql");
const LATEST_SCHEMA_VERSION: i64 = 4;
const REDACTED_SECRET_OBSERVATION: &str = "Potential credential detected [REDACTED]";

#[derive(Debug)]
pub enum StoreError {
    Database(String),
    InvalidArtifact(String),
    NotFound,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Database(message) => write!(f, "storage failure: {message}"),
            StoreError::InvalidArtifact(message) => write!(f, "invalid artifact: {message}"),
            StoreError::NotFound => write!(f, "artifact not found"),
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

/// Owner-only access on Unix. Windows inherits the ACL of the per-user
/// `AppData` directory, which already excludes other standard users, so no
/// broader change is attempted there.
fn restrict_database_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let mut sidecars = vec![path.to_path_buf()];
        for suffix in ["-wal", "-shm"] {
            let mut sidecar = path.as_os_str().to_os_string();
            sidecar.push(suffix);
            sidecars.push(std::path::PathBuf::from(sidecar));
        }
        for candidate in sidecars {
            let Ok(metadata) = candidate.metadata() else {
                continue;
            };
            let mut permissions = metadata.permissions();
            permissions.set_mode(0o600);
            let _ = std::fs::set_permissions(&candidate, permissions);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

impl SqliteStore {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let conn = Connection::open(path)?;
        let store = Self::from_connection(conn)?;
        // Best effort: SQLite may create the WAL sidecars lazily, so this
        // narrows the main file immediately and any sidecar already present.
        restrict_database_permissions(path);
        Ok(store)
    }

    pub fn in_memory() -> Result<Self, StoreError> {
        let conn = Connection::open_in_memory()?;
        Self::from_connection(conn)
    }

    pub fn get_preference(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM preference WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn set_preferences(&mut self, entries: &[(&str, &str)]) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        for (key, value) in entries {
            tx.execute(
                "INSERT INTO preference (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn from_connection(mut conn: Connection) -> Result<Self, StoreError> {
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        // A scan and a vault read can race for the write lock. Waiting briefly
        // converts that contention into a short block instead of SQLITE_BUSY.
        conn.busy_timeout(Duration::from_secs(5))?;
        // WAL keeps readers from blocking the scan writer. An in-memory vault
        // reports "memory", and a filesystem that cannot host WAL falls back to
        // the existing journal, so this stays a performance preference rather
        // than a condition for opening the vault.
        let _ = conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()));

        let mut version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version > LATEST_SCHEMA_VERSION {
            return Err(StoreError::Database(format!(
                "database schema version {version} is newer than this application supports"
            )));
        }
        while version < LATEST_SCHEMA_VERSION {
            let (next_version, migration) = match version {
                0 => (1, MIGRATION_SQL),
                1 => (2, MIGRATION_2_SQL),
                2 => (3, MIGRATION_3_SQL),
                3 => (4, MIGRATION_4_SQL),
                _ => {
                    return Err(StoreError::Database(format!(
                        "no migration path from schema version {version}"
                    )))
                }
            };
            // Each step is its own transaction, so a failure part-way leaves the
            // vault at the last version that committed and a retry resumes there.
            let tx = conn.transaction()?;
            tx.execute_batch(migration)?;
            tx.pragma_update(None, "user_version", next_version)?;
            tx.commit()?;
            version = next_version;
        }
        Ok(Self { conn })
    }

    /// Stores one immutable artifact in a single transaction.
    ///
    /// The source row is owned by this artifact (`source.id == artifact.id`);
    /// its absolute path is never stored. Returns `InvalidArtifact` if any
    /// capability, finding, or opportunity has no evidence link, if a link
    /// points outside the artifact's evidence set, or if the id already exists.
    pub fn save_artifact(&mut self, artifact: &Artifact) -> Result<(), StoreError> {
        self.save_artifact_with_source_key(artifact, None)
    }

    /// Stores the artifact together with an opaque, random source key that is
    /// shared by repeated scans of the same folder. Paths are never stored.
    pub fn save_artifact_with_source_key(
        &mut self,
        artifact: &Artifact,
        source_key: Option<&str>,
    ) -> Result<(), StoreError> {
        self.validate_privacy(artifact)?;
        self.validate_links(artifact)?;

        let already_exists: bool = self.conn.query_row(
            "SELECT EXISTS(
                 SELECT 1 FROM scan WHERE id = ?1
                 UNION ALL
                 SELECT 1 FROM source WHERE id = ?1
             )",
            params![artifact.id.to_string()],
            |row| row.get(0),
        )?;
        if already_exists {
            return Err(StoreError::InvalidArtifact(
                "an artifact with this id is already stored".to_string(),
            ));
        }

        let tx = self.conn.transaction()?;

        tx.execute(
            "INSERT INTO source (id, name, created_at) VALUES (?1, ?2, ?3)",
            params![
                artifact.id.to_string(),
                artifact.source_name,
                artifact.scanned_at
            ],
        )?;
        tx.execute(
            "INSERT INTO scan (id, source_id, status, completed_at, demo, source_key)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                artifact.id.to_string(),
                artifact.id.to_string(),
                artifact.status.as_str(),
                artifact.scanned_at,
                i64::from(artifact.demo),
                source_key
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
                    id, scan_id, position, title, description, claim_type, confidence,
                    severity, recommendation, rule_id
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    finding.id.to_string(),
                    artifact.id.to_string(),
                    position as i64,
                    finding.title,
                    finding.description,
                    finding.claim_type.as_str(),
                    f64::from(finding.confidence),
                    finding.severity.as_str(),
                    finding.recommendation,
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

        for (position, dependency) in artifact.dependencies.iter().enumerate() {
            tx.execute(
                "INSERT INTO dependency (
                    id, scan_id, position, ecosystem, name, version_req,
                    resolved_version, scope, direct, manifest_path, line_start
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    dependency.id.to_string(),
                    artifact.id.to_string(),
                    position as i64,
                    dependency.ecosystem,
                    dependency.name,
                    dependency.version_req,
                    dependency.resolved_version,
                    dependency.scope,
                    i64::from(dependency.direct),
                    dependency.manifest_path,
                    dependency.line_start.map(i64::from)
                ],
            )?;
        }

        if let Some(profile) = &artifact.profile {
            tx.execute(
                "INSERT INTO project_profile (
                    scan_id, primary_language, languages, code_files, test_files,
                    documentation_files, config_files, manifest_files, entry_points,
                    total_lines, measured_code_files, truncated_files, test_ratio,
                    generated_files
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                params![
                    artifact.id.to_string(),
                    profile.primary_language,
                    i64::from(profile.languages),
                    i64::from(profile.code_files),
                    i64::from(profile.test_files),
                    i64::from(profile.documentation_files),
                    i64::from(profile.config_files),
                    i64::from(profile.manifest_files),
                    i64::from(profile.entry_points),
                    i64::from(profile.total_lines),
                    i64::from(profile.measured_code_files),
                    i64::from(profile.truncated_files),
                    f64::from(profile.test_ratio),
                    i64::from(profile.generated_files)
                ],
            )?;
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
        let dependencies = self.load_dependencies(&scan_id)?;
        let profile = self.load_profile(&scan_id)?;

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
            dependencies,
            profile,
            demo: demo != 0,
        }))
    }

    pub fn list_artifact_summaries(&self) -> Result<Vec<ArtifactSummary>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT s.id, src.name, s.completed_at, s.status,
                    (SELECT COUNT(*) FROM finding f WHERE f.scan_id = s.id),
                    (SELECT COUNT(*) FROM finding f WHERE f.scan_id = s.id AND f.severity = 'high'),
                    EXISTS(
                        SELECT 1 FROM scan p
                        WHERE p.source_key IS NOT NULL
                          AND p.source_key = s.source_key
                          AND (p.completed_at < s.completed_at
                               OR (p.completed_at = s.completed_at AND p.rowid < s.rowid))
                    )
             FROM scan s JOIN source src ON src.id = s.source_id
             ORDER BY s.completed_at DESC, s.rowid DESC",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, i64>(6)?,
            ))
        })?;

        let mut summaries = Vec::new();
        for row in rows {
            let (
                id,
                source_name,
                scanned_at,
                status,
                finding_count,
                high_severity_count,
                has_previous_scan,
            ) = row?;
            summaries.push(ArtifactSummary {
                id: Uuid::parse_str(&id)?,
                source_name,
                scanned_at,
                status: ScanStatus::from_storage(&status)
                    .ok_or_else(|| StoreError::Database("invalid scan status".to_string()))?,
                finding_count: u32::try_from(finding_count)
                    .map_err(|_| StoreError::Database("invalid finding count".to_string()))?,
                high_severity_count: u32::try_from(high_severity_count)
                    .map_err(|_| StoreError::Database("invalid finding count".to_string()))?,
                has_previous_scan: has_previous_scan != 0,
            });
        }
        Ok(summaries)
    }

    /// Removes one artifact and its source row. Used by the vault delete action
    /// and to roll back a scan whose commit completed at the same instant the
    /// user cancelled.
    pub fn delete_artifact(&mut self, id: &Uuid) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM scan WHERE id = ?1", params![id.to_string()])?;
        let deleted = tx.execute("DELETE FROM source WHERE id = ?1", params![id.to_string()])?;
        if deleted == 0 {
            // Dropping the transaction rolls back the scan deletion.
            return Err(StoreError::NotFound);
        }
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

    /// Looks up the random key previously assigned to this folder locator. The
    /// locator is a non-reversible digest; no path is read back.
    pub fn source_key_for_locator(&self, locator: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT source_key FROM source_identity WHERE locator = ?1",
                params![locator],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn remember_source_identity(
        &self,
        locator: &str,
        source_key: &str,
        used_at: &str,
    ) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO source_identity (locator, source_key, last_used_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(locator) DO UPDATE SET
                 source_key = excluded.source_key,
                 last_used_at = excluded.last_used_at",
            params![locator, source_key, used_at],
        )?;
        Ok(())
    }

    /// The opaque source key recorded with one scan, if any.
    pub fn source_key_for_artifact(&self, id: &Uuid) -> Result<Option<String>, StoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT source_key FROM scan WHERE id = ?1",
                params![id.to_string()],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten())
    }

    /// Returns the immediately older stored scan that shares this scan's opaque
    /// source key. `None` for the first scan, demo artifacts, or artifacts
    /// stored before rescan history existed.
    pub fn previous_artifact_id(&self, id: &Uuid) -> Result<Option<Uuid>, StoreError> {
        let scan: Option<(Option<String>, i64)> = self
            .conn
            .query_row(
                "SELECT source_key, rowid FROM scan WHERE id = ?1",
                params![id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((Some(source_key), rowid)) = scan else {
            return Ok(None);
        };
        let previous: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM scan
                 WHERE source_key = ?1 AND rowid < ?2
                 ORDER BY completed_at DESC, rowid DESC
                 LIMIT 1",
                params![source_key, rowid],
                |row| row.get(0),
            )
            .optional()?;
        previous
            .map(|value| Uuid::parse_str(&value).map_err(StoreError::from))
            .transpose()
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
        for dependency in &artifact.dependencies {
            if !is_safe_relative_path(&dependency.manifest_path) {
                return Err(StoreError::InvalidArtifact(
                    "dependency manifest path must be a forward-slash relative path".to_string(),
                ));
            }
            let fields = [
                Some(dependency.name.as_str()),
                Some(dependency.version_req.as_str()),
                dependency.resolved_version.as_deref(),
            ];
            if fields
                .into_iter()
                .flatten()
                .any(crate::intelligence::dependencies::dependency_text_is_sensitive)
            {
                return Err(StoreError::InvalidArtifact(
                    "dependency text must not carry credentials".to_string(),
                ));
            }
        }
        Ok(())
    }

    fn validate_links(&self, artifact: &Artifact) -> Result<(), StoreError> {
        let evidence_ids: HashSet<Uuid> = artifact.evidence.iter().map(|item| item.id).collect();
        let capability_ids: HashSet<Uuid> =
            artifact.capabilities.iter().map(|item| item.id).collect();
        let finding_ids: HashSet<Uuid> = artifact.findings.iter().map(|item| item.id).collect();
        let opportunity_ids: HashSet<Uuid> =
            artifact.opportunities.iter().map(|item| item.id).collect();
        let node_ids: HashSet<&str> = artifact
            .graph
            .nodes
            .iter()
            .map(|node| node.id.as_str())
            .collect();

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
            ensure_links_exist(&capability_ids, &opportunity.capability_ids)?;
        }
        for node in &artifact.graph.nodes {
            if node.evidence_ids.is_empty() {
                return Err(StoreError::InvalidArtifact(
                    "graph node has no evidence links".to_string(),
                ));
            }
            ensure_links_exist(&evidence_ids, &node.evidence_ids)?;
        }
        for edge in &artifact.graph.edges {
            if edge.evidence_ids.is_empty() {
                return Err(StoreError::InvalidArtifact(
                    "graph edge has no evidence links".to_string(),
                ));
            }
            if !node_ids.contains(edge.from.as_str()) || !node_ids.contains(edge.to.as_str()) {
                return Err(StoreError::InvalidArtifact(
                    "graph edge references a node that is not in the artifact".to_string(),
                ));
            }
            ensure_links_exist(&evidence_ids, &edge.evidence_ids)?;
        }
        for resurrection in &artifact.resurrections {
            if resurrection.evidence_ids.is_empty() {
                return Err(StoreError::InvalidArtifact(
                    "resurrection has no evidence links".to_string(),
                ));
            }
            if !opportunity_ids.contains(&resurrection.opportunity_id) {
                return Err(StoreError::InvalidArtifact(
                    "resurrection references an opportunity that is not in the artifact"
                        .to_string(),
                ));
            }
            ensure_links_exist(&evidence_ids, &resurrection.evidence_ids)?;
            ensure_links_exist(&capability_ids, &resurrection.capability_ids)?;
            ensure_links_exist(&finding_ids, &resurrection.finding_ids)?;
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
            "SELECT id, title, description, claim_type, confidence, rule_id,
                    severity, recommendation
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
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
            ))
        })?;

        let mut links = self.load_link_map(
            "finding_evidence",
            "finding",
            "finding_id",
            "evidence_id",
            scan_id,
        )?;

        let mut findings = Vec::new();
        for row in rows {
            let (id, title, description, claim_type, confidence, rule_id, severity, recommendation) =
                row?;
            let id = Uuid::parse_str(&id)?;
            findings.push(Finding {
                evidence_ids: links.remove(&id.to_string()).unwrap_or_default(),
                id,
                title,
                description,
                claim_type: parse_claim_type(&claim_type)?,
                confidence: confidence as f32,
                severity: Severity::from_storage(&severity).unwrap_or_default(),
                recommendation,
                rule_id,
            });
        }
        Ok(findings)
    }

    fn load_dependencies(&self, scan_id: &Uuid) -> Result<Vec<Dependency>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT id, ecosystem, name, version_req, resolved_version, scope,
                    direct, manifest_path, line_start
             FROM dependency WHERE scan_id = ?1 ORDER BY position",
        )?;
        let rows = statement.query_map(params![scan_id.to_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, Option<i64>>(8)?,
            ))
        })?;

        let mut dependencies = Vec::new();
        for row in rows {
            let (
                id,
                ecosystem,
                name,
                version_req,
                resolved_version,
                scope,
                direct,
                manifest_path,
                line_start,
            ) = row?;
            dependencies.push(Dependency {
                id: Uuid::parse_str(&id)?,
                ecosystem,
                name,
                version_req,
                resolved_version,
                scope,
                direct: direct != 0,
                manifest_path,
                line_start: line_start.map(|value| value as u32),
            });
        }
        Ok(dependencies)
    }

    fn load_profile(&self, scan_id: &Uuid) -> Result<Option<ProjectProfile>, StoreError> {
        self.conn
            .query_row(
                "SELECT primary_language, languages, code_files, test_files,
                        documentation_files, config_files, manifest_files, entry_points,
                        total_lines, measured_code_files, truncated_files, test_ratio,
                        generated_files
                 FROM project_profile WHERE scan_id = ?1",
                params![scan_id.to_string()],
                |row| {
                    Ok(ProjectProfile {
                        primary_language: row.get(0)?,
                        languages: row.get::<_, i64>(1)? as u32,
                        code_files: row.get::<_, i64>(2)? as u32,
                        test_files: row.get::<_, i64>(3)? as u32,
                        documentation_files: row.get::<_, i64>(4)? as u32,
                        config_files: row.get::<_, i64>(5)? as u32,
                        manifest_files: row.get::<_, i64>(6)? as u32,
                        entry_points: row.get::<_, i64>(7)? as u32,
                        total_lines: row.get::<_, i64>(8)? as u32,
                        measured_code_files: row.get::<_, i64>(9)? as u32,
                        truncated_files: row.get::<_, i64>(10)? as u32,
                        test_ratio: row.get::<_, f64>(11)? as f32,
                        generated_files: row.get::<_, i64>(12)? as u32,
                    })
                },
            )
            .optional()
            .map_err(StoreError::from)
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

        let mut links = self.load_link_map(
            "capability_evidence",
            "capability",
            "capability_id",
            "evidence_id",
            scan_id,
        )?;

        let mut capabilities = Vec::new();
        for row in rows {
            let (id, name, description, claim_type, confidence, rule_id) = row?;
            let id = Uuid::parse_str(&id)?;
            capabilities.push(Capability {
                evidence_ids: links.remove(&id.to_string()).unwrap_or_default(),
                id,
                name,
                description,
                claim_type: parse_claim_type(&claim_type)?,
                confidence: confidence as f32,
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

        let mut capability_links = self.load_link_map(
            "opportunity_capability",
            "opportunity",
            "opportunity_id",
            "capability_id",
            scan_id,
        )?;
        let mut evidence_links = self.load_link_map(
            "opportunity_evidence",
            "opportunity",
            "opportunity_id",
            "evidence_id",
            scan_id,
        )?;

        let mut opportunities = Vec::new();
        for row in rows {
            let (id, title, description, claim_type, confidence, status, rule_id) = row?;
            let id = Uuid::parse_str(&id)?;
            let key = id.to_string();
            opportunities.push(Opportunity {
                capability_ids: capability_links.remove(&key).unwrap_or_default(),
                evidence_ids: evidence_links.remove(&key).unwrap_or_default(),
                id,
                title,
                description,
                claim_type: parse_claim_type(&claim_type)?,
                confidence: confidence as f32,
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

        let mut finding_links = self.load_link_map(
            "resurrection_finding",
            "resurrection",
            "resurrection_id",
            "finding_id",
            scan_id,
        )?;
        let mut capability_links = self.load_link_map(
            "resurrection_capability",
            "resurrection",
            "resurrection_id",
            "capability_id",
            scan_id,
        )?;
        let mut evidence_links = self.load_link_map(
            "resurrection_evidence",
            "resurrection",
            "resurrection_id",
            "evidence_id",
            scan_id,
        )?;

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
            let key = id.to_string();
            resurrections.push(Resurrection {
                finding_ids: finding_links.remove(&key).unwrap_or_default(),
                capability_ids: capability_links.remove(&key).unwrap_or_default(),
                evidence_ids: evidence_links.remove(&key).unwrap_or_default(),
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

        let mut node_evidence =
            self.load_graph_evidence_map("graph_node_evidence", "node_id", scan_id)?;

        let mut nodes = Vec::new();
        for (id, layer, label, claim_type, confidence) in node_rows {
            nodes.push(GraphNode {
                evidence_ids: node_evidence.remove(&id).unwrap_or_default(),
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

        let mut edge_evidence =
            self.load_graph_evidence_map("graph_edge_evidence", "edge_id", scan_id)?;

        let mut edges = Vec::new();
        for (id, from, to, relationship, claim_type, confidence) in edge_rows {
            edges.push(GraphEdge {
                evidence_ids: edge_evidence.remove(&id).unwrap_or_default(),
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

    /// Reads every link row for one scan in a single query and groups it by
    /// parent. This replaces a per-parent query so a scan with many findings,
    /// capabilities, or opportunities costs a constant number of statements.
    fn load_link_map(
        &self,
        table: &'static str,
        parent_table: &'static str,
        parent_column: &'static str,
        child_column: &'static str,
        scan_id: &Uuid,
    ) -> Result<HashMap<String, Vec<Uuid>>, StoreError> {
        let sql = format!(
            "SELECT link.{parent_column}, link.{child_column}
             FROM {table} link
             JOIN {parent_table} parent ON parent.id = link.{parent_column}
             WHERE parent.scan_id = ?1
             ORDER BY link.{parent_column}, link.position"
        );
        self.collect_link_rows(&sql, scan_id)
    }

    fn load_graph_evidence_map(
        &self,
        table: &'static str,
        parent_column: &'static str,
        scan_id: &Uuid,
    ) -> Result<HashMap<String, Vec<Uuid>>, StoreError> {
        let sql = format!(
            "SELECT {parent_column}, evidence_id FROM {table}
             WHERE scan_id = ?1 ORDER BY {parent_column}, position"
        );
        self.collect_link_rows(&sql, scan_id)
    }

    fn collect_link_rows(
        &self,
        sql: &str,
        scan_id: &Uuid,
    ) -> Result<HashMap<String, Vec<Uuid>>, StoreError> {
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map(params![scan_id.to_string()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut links: HashMap<String, Vec<Uuid>> = HashMap::new();
        for row in rows {
            let (parent_id, child_id) = row?;
            links
                .entry(parent_id)
                .or_default()
                .push(Uuid::parse_str(&child_id)?);
        }
        Ok(links)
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
        && value.chars().count() <= 4096
        && !value.contains('\\')
        && !value.chars().any(char::is_control)
        && Path::new(value).components().all(|component| {
            matches!(
                component,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
}

fn is_safe_source_name(value: &str) -> bool {
    !value.is_empty()
        && value.chars().count() <= 255
        && !value.contains('\\')
        && !value.contains('/')
        && !value.chars().any(char::is_control)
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
        let mut store = SqliteStore::in_memory().unwrap();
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
    fn rejects_a_database_from_a_newer_schema() {
        let conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", LATEST_SCHEMA_VERSION + 1)
            .unwrap();

        let result = SqliteStore::from_connection(conn);
        assert!(matches!(result, Err(StoreError::Database(_))));
    }

    fn temp_vault_path() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("relic-vault-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("relic.sqlite3")
    }

    #[test]
    fn upgrading_a_version_one_vault_keeps_its_rows_and_adds_indexes() {
        let path = temp_vault_path();
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(MIGRATION_SQL).unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
            conn.execute(
                "INSERT INTO source (id, name, created_at) VALUES ('legacy', 'legacy-repo', '2026-01-01T00:00:00Z')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO scan (id, source_id, status, completed_at, demo)
                 VALUES ('legacy', 'legacy', 'complete', '2026-01-01T00:00:00Z', 0)",
                [],
            )
            .unwrap();
        }

        let store = SqliteStore::open(&path).unwrap();
        let version: i64 = store
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, LATEST_SCHEMA_VERSION);
        assert_eq!(store.count_rows("source").unwrap(), 1);
        assert_eq!(store.count_rows("scan").unwrap(), 1);
        let index: i64 = store
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'index' AND name = 'idx_finding_evidence_evidence'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(index, 1);
        drop(store);

        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn artifacts_survive_reopening_a_file_backed_vault() {
        let path = temp_vault_path();
        let artifact = Artifact::for_test_with_redacted_secret();
        {
            let mut store = SqliteStore::open(&path).unwrap();
            store.save_artifact(&artifact).unwrap();
        }

        let store = SqliteStore::open(&path).unwrap();
        let saved = store.get_artifact(&artifact.id).unwrap().unwrap();
        assert_eq!(saved.source_name, artifact.source_name);
        assert_eq!(saved.evidence.len(), artifact.evidence.len());
        assert_eq!(
            saved.resurrections[0].evidence_ids,
            artifact.resurrections[0].evidence_ids
        );
        drop(store);

        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn rejects_a_reused_id_even_when_only_the_source_row_exists() {
        let mut store = SqliteStore::in_memory().unwrap();
        let artifact = Artifact::for_test_with_redacted_secret();
        store
            .conn
            .execute(
                "INSERT INTO source (id, name, created_at) VALUES (?1, 'orphan', '2026-01-01T00:00:00Z')",
                params![artifact.id.to_string()],
            )
            .unwrap();

        assert!(matches!(
            store.save_artifact(&artifact),
            Err(StoreError::InvalidArtifact(_))
        ));
        assert_eq!(store.count_rows("scan").unwrap(), 0);
    }

    #[test]
    fn round_trip_preserves_claim_links_and_order() {
        let mut store = SqliteStore::in_memory().unwrap();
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
        let mut store = SqliteStore::in_memory().unwrap();
        let mut artifact = Artifact::for_test_with_redacted_secret();
        artifact.capabilities[0].evidence_ids.clear();

        let result = store.save_artifact(&artifact);
        assert!(matches!(result, Err(StoreError::InvalidArtifact(_))));
    }

    #[test]
    fn rejects_links_to_unknown_evidence() {
        let mut store = SqliteStore::in_memory().unwrap();
        let mut artifact = Artifact::for_test_with_redacted_secret();
        artifact.findings[0].evidence_ids.push(Uuid::new_v4());

        let result = store.save_artifact(&artifact);
        assert!(matches!(result, Err(StoreError::InvalidArtifact(_))));
    }

    #[test]
    fn rejects_duplicate_artifact_ids() {
        let mut store = SqliteStore::in_memory().unwrap();
        let artifact = Artifact::for_test_with_redacted_secret();
        store.save_artifact(&artifact).unwrap();

        let result = store.save_artifact(&artifact);
        assert!(matches!(result, Err(StoreError::InvalidArtifact(_))));
    }

    #[test]
    fn failed_save_rolls_back_partial_rows() {
        let mut store = SqliteStore::in_memory().unwrap();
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
        let mut store = SqliteStore::in_memory().unwrap();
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
        let mut store = SqliteStore::in_memory().unwrap();
        let artifact = Artifact::for_test_with_redacted_secret();
        store.save_artifact(&artifact).unwrap();

        store.delete_artifact(&artifact.id).unwrap();

        assert!(store.get_artifact(&artifact.id).unwrap().is_none());
        assert_eq!(store.count_rows("scan").unwrap(), 0);
        assert_eq!(store.count_rows("source").unwrap(), 0);
        assert_eq!(store.count_rows("evidence").unwrap(), 0);
    }

    #[test]
    fn deleting_an_unknown_artifact_reports_not_found() {
        let mut store = SqliteStore::in_memory().unwrap();
        assert!(matches!(
            store.delete_artifact(&Uuid::new_v4()),
            Err(StoreError::NotFound)
        ));
    }

    #[test]
    fn list_artifacts_returns_newest_first() {
        let mut store = SqliteStore::in_memory().unwrap();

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
        assert_eq!(artifacts[0].finding_count, 1);
        assert_eq!(artifacts[0].high_severity_count, 0);
    }

    #[test]
    fn list_artifact_summaries_reports_finding_counts() {
        let mut store = SqliteStore::in_memory().unwrap();
        let mut artifact = Artifact::for_test_with_redacted_secret();
        artifact.findings[0].severity = Severity::High;
        store.save_artifact(&artifact).unwrap();

        let summaries = store.list_artifact_summaries().unwrap();
        assert_eq!(summaries[0].finding_count, 1);
        assert_eq!(summaries[0].high_severity_count, 1);
    }

    #[test]
    fn graph_round_trips_with_evidence_links() {
        let mut store = SqliteStore::in_memory().unwrap();
        let mut artifact = Artifact::for_test_with_redacted_secret();
        let evidence_id = artifact.evidence[0].id;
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
                    id: "capability:x".to_string(),
                    layer: GraphLayer::Capability,
                    label: "X".to_string(),
                    claim_type: ClaimType::InferredInsight,
                    confidence: 0.7,
                    evidence_ids: vec![evidence_id],
                },
            ],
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

        assert_eq!(saved.graph.nodes.len(), 2);
        assert_eq!(saved.graph.nodes[0].evidence_ids, vec![evidence_id]);
        assert_eq!(saved.graph.edges[0].relationship, "contains");
        assert_eq!(saved.graph.edges[0].evidence_ids, vec![evidence_id]);
    }

    #[test]
    fn rejects_unredacted_or_unmarked_credentials() {
        let mut store = SqliteStore::in_memory().unwrap();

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
    fn rejects_dependencies_that_carry_credentials() {
        let mut store = SqliteStore::in_memory().unwrap();
        let dependency = |version_req: &str, resolved: Option<&str>| Dependency {
            id: Uuid::new_v4(),
            ecosystem: "npm".to_string(),
            name: "private-lib".to_string(),
            version_req: version_req.to_string(),
            resolved_version: resolved.map(str::to_string),
            scope: "runtime".to_string(),
            direct: true,
            manifest_path: "package.json".to_string(),
            line_start: None,
        };

        for (version_req, resolved) in [
            ("git+https://x-access-token:abc123@github.com/o/r.git", None),
            ("git+https://abc123@github.com/o/r.git", None),
            ("^1.0.0", Some("https://user:pass@registry.example/r.tgz")),
        ] {
            let mut artifact = Artifact::for_test_with_redacted_secret();
            artifact.dependencies = vec![dependency(version_req, resolved)];
            assert!(
                matches!(
                    store.save_artifact(&artifact),
                    Err(StoreError::InvalidArtifact(_))
                ),
                "{version_req} / {resolved:?} should be rejected"
            );
        }

        let mut artifact = Artifact::for_test_with_redacted_secret();
        artifact.dependencies = vec![dependency(
            "git+https://[REDACTED]@github.com/o/r.git",
            Some("1.0.0"),
        )];
        store.save_artifact(&artifact).unwrap();
    }

    #[test]
    fn rejects_absolute_or_traversing_paths() {
        let mut store = SqliteStore::in_memory().unwrap();

        for path in [
            "C:\\Users\\example\\.env",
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
        artifact.source_name = "C:\\Users\\example".to_string();
        assert!(matches!(
            store.save_artifact(&artifact),
            Err(StoreError::InvalidArtifact(_))
        ));
    }

    #[test]
    fn injection_shaped_source_names_are_stored_as_data() {
        let mut store = SqliteStore::in_memory().unwrap();
        let mut artifact = Artifact::for_test_with_redacted_secret();
        artifact.source_name = "'; DROP TABLE scan; --".to_string();

        store.save_artifact(&artifact).unwrap();

        let count: i64 = store
            .conn
            .query_row("SELECT COUNT(*) FROM scan", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
        let saved = store
            .get_artifact(&artifact.id)
            .unwrap()
            .expect("artifact persisted");
        assert_eq!(saved.source_name, "'; DROP TABLE scan; --");
    }

    #[test]
    fn redacted_fixture_persists_no_secret_in_evidence_or_resurrection_text() {
        let mut store = SqliteStore::in_memory().unwrap();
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

    #[test]
    fn rejects_resurrection_without_evidence_links() {
        let mut store = SqliteStore::in_memory().unwrap();
        let mut artifact = Artifact::for_test_with_redacted_secret();
        artifact.resurrections[0].evidence_ids.clear();

        assert!(matches!(
            store.save_artifact(&artifact),
            Err(StoreError::InvalidArtifact(_))
        ));
    }

    #[test]
    fn rejects_resurrection_that_references_an_unknown_opportunity() {
        let mut store = SqliteStore::in_memory().unwrap();
        let mut artifact = Artifact::for_test_with_redacted_secret();
        artifact.resurrections[0].opportunity_id = Uuid::new_v4();

        assert!(matches!(
            store.save_artifact(&artifact),
            Err(StoreError::InvalidArtifact(_))
        ));
    }

    #[test]
    fn rejects_graph_nodes_without_evidence() {
        let mut store = SqliteStore::in_memory().unwrap();
        let mut artifact = Artifact::for_test_with_redacted_secret();
        artifact.graph = OpportunityGraph {
            nodes: vec![GraphNode {
                id: "repository".to_string(),
                layer: GraphLayer::Repository,
                label: "relic-mini-repo".to_string(),
                claim_type: ClaimType::ObservedFact,
                confidence: 1.0,
                evidence_ids: Vec::new(),
            }],
            edges: Vec::new(),
        };

        assert!(matches!(
            store.save_artifact(&artifact),
            Err(StoreError::InvalidArtifact(_))
        ));
    }

    #[test]
    fn rejects_graph_edges_to_unknown_nodes() {
        let mut store = SqliteStore::in_memory().unwrap();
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
                id: "repository->missing".to_string(),
                from: "repository".to_string(),
                to: "missing".to_string(),
                relationship: "contains".to_string(),
                claim_type: ClaimType::ObservedFact,
                confidence: 1.0,
                evidence_ids: vec![evidence_id],
            }],
        };

        assert!(matches!(
            store.save_artifact(&artifact),
            Err(StoreError::InvalidArtifact(_))
        ));
    }

    #[test]
    fn rejects_unsafe_source_names_and_empty_or_control_paths() {
        assert!(is_safe_source_name("relic-mini-repo"));
        assert!(!is_safe_source_name("bad\nname"));
        assert!(!is_safe_source_name(&"a".repeat(256)));
        assert!(!is_safe_source_name("C:\\Users\\example"));

        assert!(is_safe_relative_path("src/client.ts"));
        assert!(!is_safe_relative_path("src/\u{7}client.ts"));
        assert!(!is_safe_relative_path(&"a".repeat(4097)));
    }
}
