use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;

use relic::commands::ArtifactDto;
use relic::discovery::{ScanCancellation, ScanLimits};
use relic::domain::model::ScanStatus;
use relic::persistence::sqlite::SqliteStore;
use relic::services::archaeology::ArchaeologyService;
use uuid::Uuid;

fn test_service() -> ArchaeologyService {
    ArchaeologyService::new(
        SqliteStore::in_memory().expect("in-memory store"),
        ScanLimits::for_test(),
    )
}

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/relic-mini-repo")
}

fn assert_evidence_links_exist(artifact: &relic::domain::model::Artifact) {
    let known: BTreeSet<Uuid> = artifact.evidence.iter().map(|item| item.id).collect();
    for (label, ids) in artifact
        .findings
        .iter()
        .map(|finding| ("finding", &finding.evidence_ids))
        .chain(
            artifact
                .capabilities
                .iter()
                .map(|capability| ("capability", &capability.evidence_ids)),
        )
        .chain(
            artifact
                .opportunities
                .iter()
                .map(|opportunity| ("opportunity", &opportunity.evidence_ids)),
        )
    {
        assert!(!ids.is_empty(), "{label} has no evidence links");
        for id in ids {
            assert!(known.contains(id), "{label} links missing evidence {id}");
        }
    }
    for node in &artifact.graph.nodes {
        assert!(
            !node.evidence_ids.is_empty(),
            "node {} has no evidence",
            node.id
        );
        for id in &node.evidence_ids {
            assert!(
                known.contains(id),
                "node {} links missing evidence {id}",
                node.id
            );
        }
    }
}

#[test]
fn scan_creates_a_traceable_local_artifact() {
    let service = test_service();
    let artifact = service.scan_source(fixture_root()).unwrap();

    assert_eq!(artifact.status, ScanStatus::Complete);
    assert!(!artifact.evidence.is_empty());
    assert!(!artifact.findings.is_empty());
    assert!(!artifact.capabilities.is_empty());
    assert!(!artifact.opportunities.is_empty());
    assert_evidence_links_exist(&artifact);
    assert_eq!(service.list_artifact_summaries().unwrap().len(), 1);
}

#[test]
fn empty_folders_have_an_explicit_empty_state() {
    let root = std::env::temp_dir().join(format!("relic-empty-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let service = test_service();

    let artifact = service.scan_source(root.clone()).unwrap();
    assert_eq!(artifact.status, ScanStatus::Empty);
    assert!(artifact.evidence.is_empty());
    assert!(artifact.graph.nodes.is_empty());

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn missing_artifacts_return_none_instead_of_a_phantom_record() {
    let service = test_service();

    assert!(service.get_artifact(Uuid::new_v4()).unwrap().is_none());
}

#[test]
fn scan_of_missing_root_is_a_safe_error() {
    let service = test_service();
    let missing = fixture_root().join("does-not-exist");
    let error = service.scan_source(missing).unwrap_err();

    assert_eq!(error.code, "InvalidSource");
    assert!(!error.message.contains(":\\"));
    assert!(!error.message.contains("/Users/"));

    let display = format!("{error}");
    let debug = format!("{error:?}");
    assert!(!display.contains(":\\"));
    assert!(!debug.contains(":\\"));
    assert!(!debug.contains("/Users/"));
}

#[test]
fn dto_contains_no_absolute_paths_or_secret_values() {
    let service = test_service();
    let artifact = service.scan_source(fixture_root()).unwrap();
    let dto = ArtifactDto::from(&artifact);

    for evidence in &dto.evidence {
        assert!(!evidence.relative_path.starts_with('/'));
        assert!(!evidence.relative_path.contains(":\\"));
        assert!(!evidence.observation.contains("unit_test_value"));
    }

    let secret = dto
        .evidence
        .iter()
        .find(|item| item.category == "secret")
        .expect("fixture secret evidence");
    assert!(secret.redacted);
    assert_eq!(
        secret.observation,
        "Potential credential detected [REDACTED]"
    );

    let debug = format!("{dto:?}");
    assert!(!debug.contains("unit_test_value"));
}

#[test]
fn list_artifacts_returns_newest_first() {
    let service = test_service();
    let first = service.scan_source(fixture_root()).unwrap();
    let second = service.scan_source(fixture_root()).unwrap();

    let artifacts = service.list_artifact_summaries().unwrap();
    assert_eq!(artifacts.len(), 2);
    assert!(artifacts[0].scanned_at >= artifacts[1].scanned_at);
    assert_eq!(artifacts[0].id, second.id);
    assert_eq!(artifacts[1].id, first.id);
}

#[test]
fn a_cancelled_scan_persists_nothing() {
    let service = test_service();
    let cancelled_through = AtomicU64::new(1);
    let cancellation = ScanCancellation::new(1, &cancelled_through);

    let error = service
        .scan_source_cancellable(fixture_root(), Some(&cancellation))
        .unwrap_err();

    assert_eq!(error.code, "ScanCancelled");
    assert!(service.list_artifact_summaries().unwrap().is_empty());
}

#[test]
fn a_scan_started_after_a_cancel_still_runs() {
    let service = test_service();
    let cancelled_through = AtomicU64::new(1);
    let later = ScanCancellation::new(2, &cancelled_through);

    let artifact = service
        .scan_source_cancellable(fixture_root(), Some(&later))
        .unwrap();

    assert_eq!(artifact.status, ScanStatus::Complete);
}

#[test]
fn demo_artifact_is_labeled_and_never_persisted() {
    let service = test_service();
    let demo = service.demo_artifact();

    assert!(demo.demo);
    assert_eq!(demo.source_name, "Demo Notes CLI");
    assert_eq!(demo.status, ScanStatus::Complete);
    assert!(!demo.evidence.is_empty());
    assert!(!demo.findings.is_empty());
    assert!(!demo.capabilities.is_empty());
    assert!(!demo.opportunities.is_empty());
    assert!(demo
        .evidence
        .iter()
        .all(|item| item.relative_path.starts_with("demo/")));
    assert!(service.list_artifact_summaries().unwrap().is_empty());
}

#[test]
fn fixture_scan_produces_graph_and_resurrection() {
    let service = test_service();
    let artifact = service.scan_source(fixture_root()).unwrap();
    let dto = ArtifactDto::from(&artifact);

    assert!(!dto.graph.nodes.is_empty());
    assert!(!dto.graph.edges.is_empty());
    assert!(dto
        .graph
        .edges
        .iter()
        .all(|edge| !edge.evidence_ids.is_empty()));
    assert_eq!(dto.resurrections.len(), dto.opportunities.len());

    for resurrection in &dto.resurrections {
        assert!(!resurrection.opportunity_id.is_empty());
        assert!(dto
            .opportunities
            .iter()
            .any(|opportunity| opportunity.id == resurrection.opportunity_id));
    }

    assert!(!dto.demo);
}
