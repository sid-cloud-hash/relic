
use super::*;
use crate::detectors::facts::test_support::facts_for;

#[test]
fn profile_counts_only_measured_files() {
    let facts = vec![
        facts_for("src/a.ts", FactKind::Code, Some("TypeScript"), 120),
        facts_for("src/a.test.ts", FactKind::Test, Some("TypeScript"), 80),
        facts_for("README.md", FactKind::Documentation, None, 20),
        facts_for(
            "node_modules/x/index.js",
            FactKind::Code,
            Some("JavaScript"),
            90,
        ),
    ];
    let profile = build(&facts).expect("profile");
    assert_eq!(profile.code_files, 1);
    assert_eq!(profile.test_files, 1);
    assert_eq!(profile.generated_files, 1);
    assert_eq!(profile.total_lines, 200);
    assert_eq!(profile.primary_language, "TypeScript");
    assert!((profile.test_ratio - 0.5).abs() < f32::EPSILON);
}

#[test]
fn package_json_main_counts_as_an_entry_point() {
    let mut manifest = facts_for("package.json", FactKind::Manifest, None, 20);
    manifest.manifest_text = Some("{\n  \"main\": \"src/client.ts\"\n}\n".to_string());
    let facts = vec![
        manifest,
        facts_for("src/client.ts", FactKind::Code, Some("TypeScript"), 40),
        facts_for("src/other.ts", FactKind::Code, Some("TypeScript"), 30),
    ];

    let profile = build(&facts).expect("profile");

    assert_eq!(profile.entry_points, 1);
    assert_eq!(
        entry_point_paths(&facts).into_iter().collect::<Vec<_>>(),
        vec!["src/client.ts".to_string()]
    );
}

#[test]
fn a_manifest_target_that_was_not_scanned_is_not_counted() {
    let mut manifest = facts_for("package.json", FactKind::Manifest, None, 20);
    manifest.manifest_text = Some("{\n  \"main\": \"build/out.js\"\n}\n".to_string());
    let facts = vec![
        manifest,
        facts_for("src/client.ts", FactKind::Code, Some("TypeScript"), 40),
    ];

    let profile = build(&facts).expect("profile");

    assert_eq!(profile.entry_points, 0);
}
