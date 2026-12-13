//! Artifact reads, listing, deletion and source-identity lookups.

use super::*;

impl SqliteStore {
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
}
