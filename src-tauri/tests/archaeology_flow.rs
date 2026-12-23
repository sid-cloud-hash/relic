use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;

use relic::commands::ArtifactDto;
use relic::discovery::{ScanCancellation, ScanLimits, ScanOptions, ScanPhase};
use relic::domain::model::{ClaimType, ScanStatus};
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
fn a_scan_produces_profile_and_dependency_intelligence_from_real_files() {
    let service = test_service();
    let artifact = service.scan_source(fixture_root()).unwrap();

    let profile = artifact.profile.as_ref().expect("measured profile");
    assert_eq!(profile.primary_language, "TypeScript");
    assert_eq!(profile.languages, 1);
    assert_eq!(profile.code_files, 1);
    assert_eq!(profile.test_files, 1);
    assert_eq!(profile.documentation_files, 1);
    assert_eq!(profile.manifest_files, 1);
    assert_eq!(profile.entry_points, 1);
    assert_eq!(profile.test_ratio, 0.5);

    let ky = artifact
        .dependencies
        .iter()
        .find(|dependency| dependency.name == "ky")
        .expect("ky declaration");
    assert!(ky.direct);
    assert_eq!(ky.scope, "runtime");
    assert_eq!(ky.version_req, "^1.2.0");
    assert_eq!(ky.manifest_path, "package.json");
    assert!(ky.line_start.is_some());
    assert!(!artifact
        .dependencies
        .iter()
        .any(|dependency| dependency.name == "react"));

    let evidence_ids: BTreeSet<Uuid> = artifact.evidence.iter().map(|item| item.id).collect();
    for finding in &artifact.findings {
        assert!(!finding.evidence_ids.is_empty());
        for id in &finding.evidence_ids {
            assert!(
                evidence_ids.contains(id),
                "finding {} links missing evidence {id}",
                finding.rule_id
            );
        }
        assert!(
            !finding.title.to_lowercase().contains("vulnerab"),
            "a static scan must not claim a confirmed vulnerability"
        );
    }
    assert!(artifact
        .findings
        .iter()
        .any(|finding| finding.rule_id == "finding.architecture"
            && finding.claim_type == ClaimType::ObservedFact));

    for item in &artifact.evidence {
        assert!(!item.relative_path.starts_with('/'));
        assert!(!item.relative_path.contains(":\\"));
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
fn saved_scan_can_export_the_same_report_after_vault_restarts_without_source() {
    use relic::export::markdown::{default_file_name, render_markdown};
    use std::fs;

    // All paths are disposable, and the scanned fixture is never executed.
    let temp = std::env::temp_dir().join(format!("relic-report-{}", Uuid::new_v4()));
    let source = temp.join("relic-mini-repo");
    let moved_source = temp.join("offline-source");
    let vault = temp.join("vault.sqlite3");
    fs::create_dir_all(source.join("src")).unwrap();
    let files = [
        "README.md",
        "package.json",
        ".env.example",
        "src/client.ts",
        "src/client.test.ts",
    ];
    for file in files {
        fs::copy(fixture_root().join(file), source.join(file)).unwrap();
    }

    let (id, original_markdown, original_name) = {
        let store = SqliteStore::open(&vault).unwrap();
        let service = ArchaeologyService::new(store, ScanLimits::for_test());
        let artifact = service.scan_source(source.clone()).unwrap();
        assert_eq!(artifact.status, ScanStatus::Complete);
        assert_evidence_links_exist(&artifact);
        (
            artifact.id,
            render_markdown(&artifact),
            default_file_name(&artifact),
        )
    };

    for file in files {
        assert_eq!(
            fs::read(source.join(file)).unwrap(),
            fs::read(fixture_root().join(file)).unwrap()
        );
    }
    assert_eq!(
        walkdir::WalkDir::new(&source)
            .into_iter()
            .map(|entry| entry.unwrap())
            .filter(|entry| entry.file_type().is_file())
            .count(),
        files.len()
    );
    fs::rename(&source, &moved_source).unwrap();

    {
        let store = SqliteStore::open(&vault).unwrap();
        let service = ArchaeologyService::new(store, ScanLimits::for_test());
        let summaries = service.list_artifact_summaries().unwrap();
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].id, id);
        let restored = service.get_artifact(id).unwrap().expect("saved scan");
        assert_evidence_links_exist(&restored);
        let markdown = render_markdown(&restored);
        assert_eq!(markdown, original_markdown);
        assert_eq!(default_file_name(&restored), original_name);
        assert!(markdown.contains("relic-mini-repo"));
        assert!(markdown.contains("package.json"));
        assert!(markdown.contains("What this report cannot verify"));
        assert!(!markdown.contains("unit_test_value"));
        assert!(!markdown.contains(source.to_string_lossy().as_ref()));

        // Write outside the inspected folder, as the native export is instructed to.
        let export = temp.join(original_name);
        fs::write(&export, &markdown).unwrap();
        assert_eq!(fs::read_to_string(export).unwrap(), original_markdown);
    }

    fs::remove_dir_all(temp).unwrap();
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
    let cancelled_through = std::sync::Arc::new(AtomicU64::new(1));
    let cancellation = ScanCancellation::new(1, cancelled_through);

    let error = service
        .scan_source_cancellable(fixture_root(), Some(&cancellation))
        .unwrap_err();

    assert_eq!(error.code, "ScanCancelled");
    assert!(service.list_artifact_summaries().unwrap().is_empty());
}

#[test]
fn a_scan_started_after_a_cancel_still_runs() {
    let service = test_service();
    let cancelled_through = std::sync::Arc::new(AtomicU64::new(1));
    let later = ScanCancellation::new(2, cancelled_through);

    let artifact = service
        .scan_source_cancellable(fixture_root(), Some(&later))
        .unwrap();

    assert_eq!(artifact.status, ScanStatus::Complete);
}

#[test]
fn scan_exclusions_remove_matching_paths_without_marking_the_scan_partial() {
    let service = test_service();
    let options = ScanOptions::from_exclusions(vec!["src".to_string()]).unwrap();

    let artifact = service
        .scan_source_with_options(fixture_root(), &options, None, None)
        .unwrap();

    assert!(artifact
        .evidence
        .iter()
        .all(|item| !item.relative_path.starts_with("src/")));
    assert_ne!(artifact.status, ScanStatus::Partial);
}

#[test]
fn scan_progress_is_path_free_and_reaches_the_discovered_total() {
    let service = test_service();
    let mut events = Vec::new();

    let artifact = service
        .scan_source_with_options(
            fixture_root(),
            &ScanOptions::default(),
            None,
            Some(&mut |progress| events.push(progress)),
        )
        .unwrap();

    assert!(events
        .iter()
        .any(|event| event.phase == ScanPhase::Discovering));
    assert!(events
        .iter()
        .any(|event| event.phase == ScanPhase::Analyzing));

    let discovered = relic::discovery::discover(&fixture_root(), ScanLimits::for_test())
        .unwrap()
        .files
        .len();
    let final_event = events.last().expect("progress events");
    assert_eq!(final_event.phase, ScanPhase::Analyzing);
    assert_eq!(final_event.total_files, discovered);
    assert_eq!(final_event.files_found, discovered);

    let rendered = format!("{events:?}");
    assert!(!rendered.contains("relic-mini-repo"));
    assert!(!rendered.contains("src/"));
    assert_ne!(artifact.status, ScanStatus::Empty);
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

#[test]
fn concurrent_scans_and_preference_writes_serialize_through_the_store() {
    use std::sync::Arc;

    use relic::services::preferences::Preferences;

    let service = Arc::new(test_service());
    let doomed = service.scan_source(fixture_root()).unwrap().id;
    let delete_handle = {
        let service = Arc::clone(&service);
        std::thread::spawn(move || service.delete_artifact(doomed))
    };
    let mut scans = Vec::new();
    for _ in 0..4 {
        let service = Arc::clone(&service);
        scans.push(std::thread::spawn(move || {
            service
                .scan_source(fixture_root())
                .map(|artifact| artifact.id)
        }));
    }
    let mut writes = Vec::new();
    for index in 0..4 {
        let service = Arc::clone(&service);
        writes.push(std::thread::spawn(move || {
            service.save_preferences(&Preferences {
                default_exclusions: vec![format!("dist-{index}")],
                reduce_motion: index % 2 == 0,
                theme: "system".to_string(),
            })
        }));
    }

    let scanned: Vec<Uuid> = scans
        .into_iter()
        .map(|handle| handle.join().unwrap().unwrap())
        .collect();
    for handle in writes {
        handle.join().unwrap().unwrap();
    }
    delete_handle.join().unwrap().unwrap();

    let summaries = service.list_artifact_summaries().unwrap();
    assert_eq!(summaries.len(), scanned.len());
    for id in scanned {
        assert!(service.get_artifact(id).unwrap().is_some());
    }
    assert!(service.get_artifact(doomed).unwrap().is_none());

    let final_preferences = Preferences {
        default_exclusions: vec!["target".to_string()],
        reduce_motion: true,
        theme: "system".to_string(),
    };
    service.save_preferences(&final_preferences).unwrap();
    assert_eq!(service.get_preferences().unwrap(), final_preferences);
}

#[test]
fn a_preview_is_refused_for_a_folder_other_than_the_scanned_one() {
    let service = test_service();
    let artifact = service.scan_source(fixture_root()).unwrap();
    let evidence = artifact
        .evidence
        .iter()
        .find(|item| item.relative_path == "package.json")
        .expect("package.json evidence");

    let preview = service
        .preview_evidence(&fixture_root(), artifact.id, evidence.id)
        .expect("preview for the scanned folder");
    assert_eq!(preview.relative_path, "package.json");

    // Same path and size, so only the folder check can tell them apart.
    let other = std::env::temp_dir().join(format!("relic-other-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&other).unwrap();
    std::fs::copy(
        fixture_root().join("package.json"),
        other.join("package.json"),
    )
    .unwrap();
    let error = service
        .preview_evidence(&other, artifact.id, evidence.id)
        .unwrap_err();
    assert_eq!(error.code, "PreviewUnavailable");
    std::fs::remove_dir_all(&other).ok();
}

#[test]
fn ai_built_app_risks_become_stored_findings_without_values() {
    let root = std::env::temp_dir().join(format!("relic-ai-app-{}", Uuid::new_v4()));
    let files = [
        (".gitignore", "node_modules\n.next\n"),
        (".env.local", "SUPABASE_SERVICE_ROLE_KEY=eyJhbGciOiJIUzI1NiJ9.eyJyb2xlIjoic2VydmljZSJ9.c2lnbmF0dXJlLXZhbHVl\n"),
        (".env.example", "STRIPE_SECRET_KEY=sk_test_...\n"),
        ("package.json", "{\"name\":\"ai-app\",\"dependencies\":{\"next\":\"14.2.3\",\"react\":\"18.3.1\"}}\n"),
        (
            "src/app/page.tsx",
            "import Header from '@/components/Header'\nimport { helper } from '@/lib/helper'\nexport default function Page() { return Header(helper()) }\n",
        ),
        ("src/components/Header.tsx", "export default function Header(t: string) { return t }\n"),
        ("src/lib/helper.ts", "export const helper = () => 'hi'\n"),
        ("src/lib/other.ts", "export const other = 1\n"),
        (
            "src/app/api/users/route.ts",
            "export async function GET(req: Request) {\n  return pool.query(\"SELECT * FROM users WHERE email = '\" + email + \"'\")\n}\n",
        ),
    ];
    for (path, content) in files {
        let target = root.join(path);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(target, content).unwrap();
    }

    let service = test_service();
    let scanned = service.scan_source(root.clone()).unwrap();
    let artifact = service.get_artifact(scanned.id).unwrap().expect("stored");
    assert_evidence_links_exist(&artifact);

    let high: Vec<&str> = artifact
        .findings
        .iter()
        .filter(|finding| finding.severity == relic::domain::model::Severity::High)
        .map(|finding| finding.title.as_str())
        .collect();
    assert!(
        high.contains(&"Possible hardcoded credential in .env.local (1 line)"),
        "{high:?}"
    );
    assert!(
        high.contains(&"Environment file is not ignored by git: .env.local"),
        "{high:?}"
    );
    assert!(
        high.contains(
            &"Possible SQL injection: query built from strings in src/app/api/users/route.ts"
        ),
        "{high:?}"
    );
    assert!(artifact
        .evidence
        .iter()
        .all(|item| !(item.category == "secret" && item.relative_path == ".env.example")));
    let unused: Vec<&str> = artifact
        .evidence
        .iter()
        .filter(|item| item.rule_id == "metric.unreferenced-module")
        .map(|item| item.relative_path.as_str())
        .collect();
    assert_eq!(unused, vec!["src/lib/other.ts"]);

    let debug = format!("{:?}", ArtifactDto::from(&artifact));
    assert!(!debug.contains("c2lnbmF0dXJl"));
    assert!(!debug.contains("eyJyb2xl"));

    std::fs::remove_dir_all(&root).ok();
}
