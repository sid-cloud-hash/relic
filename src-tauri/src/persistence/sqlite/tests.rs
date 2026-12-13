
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
