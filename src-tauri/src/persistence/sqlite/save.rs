//! Transactional artifact writes: the single write path into the vault.

use super::*;

impl SqliteStore {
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
}

pub(super) fn insert_links(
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

pub(super) fn insert_graph_node_evidence(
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
