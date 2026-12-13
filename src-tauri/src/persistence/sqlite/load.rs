//! Row loaders that rebuild an artifact's evidence, findings and claims.

use super::*;

impl SqliteStore {
    pub(super) fn load_evidence(&self, scan_id: &Uuid) -> Result<Vec<Evidence>, StoreError> {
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

    pub(super) fn load_findings(&self, scan_id: &Uuid) -> Result<Vec<Finding>, StoreError> {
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

    pub(super) fn load_dependencies(&self, scan_id: &Uuid) -> Result<Vec<Dependency>, StoreError> {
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

    pub(super) fn load_profile(
        &self,
        scan_id: &Uuid,
    ) -> Result<Option<ProjectProfile>, StoreError> {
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

    pub(super) fn load_capabilities(&self, scan_id: &Uuid) -> Result<Vec<Capability>, StoreError> {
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

    pub(super) fn load_opportunities(
        &self,
        scan_id: &Uuid,
    ) -> Result<Vec<Opportunity>, StoreError> {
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

    pub(super) fn load_resurrections(
        &self,
        scan_id: &Uuid,
    ) -> Result<Vec<Resurrection>, StoreError> {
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
}
