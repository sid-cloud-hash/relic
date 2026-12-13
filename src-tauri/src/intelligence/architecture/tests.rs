
use super::*;
use crate::detectors::facts::test_support::facts_for;
use crate::detectors::FactKind;

#[test]
fn module_keys_group_by_two_levels() {
    assert_eq!(module_key("src/App.tsx"), "src");
    assert_eq!(
        module_key("src/features/artifact/ArtifactReport.tsx"),
        "src/features"
    );
    assert_eq!(module_key("index.ts"), ".");
}

#[test]
fn relative_imports_resolve_against_the_importer() {
    assert_eq!(
        resolve_relative_import("src/features/a/View.tsx", "../b/helpers").as_deref(),
        Some("src/features/b/helpers")
    );
    assert_eq!(
        resolve_relative_import("src/App.tsx", "./app/model").as_deref(),
        Some("src/app/model")
    );
    assert_eq!(resolve_relative_import("src/App.tsx", "react"), None);
}

#[test]
fn generated_manifests_are_not_reported_as_build_configuration() {
    let mut facts = facts_for("package.json", FactKind::Manifest, None, 10);
    facts.manifest = Some(ManifestKind::Npm);
    facts.generated = true;
    let mut evidence = Vec::new();
    let ids = build_rows(&[facts], &mut evidence);
    assert!(ids.is_empty());
    assert!(evidence.is_empty());
}

#[test]
fn framework_inference_uses_direct_declarations() {
    let mut facts = facts_for("package.json", FactKind::Manifest, None, 10);
    facts.manifest = Some(ManifestKind::Npm);
    let dependency = Dependency {
        id: Uuid::new_v4(),
        ecosystem: "npm".to_string(),
        name: "react".to_string(),
        version_req: "^19".to_string(),
        resolved_version: None,
        scope: "runtime".to_string(),
        direct: true,
        manifest_path: "package.json".to_string(),
        line_start: Some(4),
    };
    let (evidence, findings) = infer(&[facts], &[dependency]);
    assert!(evidence
        .iter()
        .any(|row| row.observation.contains("Framework: React")));
    // The stack summary is emitted once, by the domain rules.
    assert!(findings
        .iter()
        .all(|finding| finding.rule_id != "finding.technology-stack"));
}
