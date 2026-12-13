//! Opportunity-graph loading and the batched link-row helpers.

use super::*;

impl SqliteStore {
    pub(super) fn load_graph(&self, scan_id: &Uuid) -> Result<OpportunityGraph, StoreError> {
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
    pub(super) fn load_link_map(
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

    pub(super) fn load_graph_evidence_map(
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

    pub(super) fn collect_link_rows(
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
}
