
use super::*;
use crate::detectors::facts::test_support::facts_for;
use crate::detectors::FactKind;

fn dependency(name: &str, direct: bool) -> Dependency {
    Dependency {
        id: uuid::Uuid::new_v4(),
        ecosystem: "npm".to_string(),
        name: name.to_string(),
        version_req: "^1".to_string(),
        resolved_version: None,
        scope: if direct { "development" } else { "runtime" }.to_string(),
        direct,
        manifest_path: "package.json".to_string(),
        line_start: Some(1),
    }
}

fn code_files(count: usize) -> Vec<FileFacts> {
    (0..count)
        .map(|index| {
            facts_for(
                &format!("src/module_{index}.ts"),
                FactKind::Code,
                Some("TypeScript"),
                40,
            )
        })
        .collect()
}

#[test]
fn a_test_file_is_measured_against_source_files() {
    let mut facts = code_files(3);
    facts.push(facts_for(
        "src/a.test.ts",
        FactKind::Test,
        Some("TypeScript"),
        20,
    ));

    let (evidence, findings) = assess(&facts, &[]);

    let ratio = evidence
        .iter()
        .find(|row| row.rule_id == "testing.ratio")
        .expect("ratio evidence");
    assert!(ratio
        .observation
        .contains("1 test files and 3 source files"));
    assert!(findings.is_empty());
}

#[test]
fn no_test_files_is_an_inferred_insight_with_guidance() {
    let (_, findings) = assess(&code_files(6), &[]);

    let finding = findings
        .iter()
        .find(|finding| finding.rule_id == "finding.tests-missing")
        .expect("missing-test finding");
    assert_eq!(finding.claim_type, ClaimType::InferredInsight);
    assert_eq!(finding.severity, Severity::Medium);
    assert!(!finding.recommendation.is_empty());
    assert!(finding.description.contains("Tests may exist outside"));
}

#[test]
fn a_small_project_is_not_flagged_for_a_low_ratio() {
    let mut facts = code_files(4);
    facts.push(facts_for(
        "src/a.test.ts",
        FactKind::Test,
        Some("TypeScript"),
        20,
    ));

    let (_, findings) = assess(&facts, &[]);

    assert!(findings.is_empty());
}

#[test]
fn a_low_ratio_on_a_larger_project_is_a_separate_finding() {
    let mut facts = code_files(12);
    facts.push(facts_for(
        "src/a.test.ts",
        FactKind::Test,
        Some("TypeScript"),
        20,
    ));

    let (_, findings) = assess(&facts, &[]);

    assert!(findings.iter().any(|finding| {
        finding.rule_id == "finding.test-ratio" && finding.description.contains("ratio 0.08")
    }));
}

#[test]
fn only_direct_declared_tooling_is_reported() {
    let facts = vec![facts_for(
        "src/a.ts",
        FactKind::Code,
        Some("TypeScript"),
        40,
    )];

    let (evidence, _) = assess(
        &facts,
        &[dependency("vitest", true), dependency("jest", false)],
    );

    let tooling = evidence
        .iter()
        .find(|row| row.rule_id == "testing.framework")
        .expect("tooling evidence");
    assert_eq!(tooling.observation, "Declared test tooling: Vitest.");
}

#[test]
fn generated_test_files_are_not_counted() {
    let mut facts = code_files(6);
    let mut generated = facts_for("src/a.test.ts", FactKind::Test, Some("TypeScript"), 20);
    generated.generated = true;
    facts.push(generated);

    let (_, findings) = assess(&facts, &[]);

    assert!(findings
        .iter()
        .any(|finding| finding.rule_id == "finding.tests-missing"));
}

#[test]
fn markup_styles_and_migrations_are_not_source_files() {
    let mut facts = code_files(2);
    facts.push(facts_for("index.html", FactKind::Code, Some("HTML"), 5));
    facts.push(facts_for("src/app.css", FactKind::Code, Some("CSS"), 5));
    facts.push(facts_for(
        "db/0001_init.sql",
        FactKind::Code,
        Some("SQL"),
        5,
    ));
    facts.insert(0, facts_for(".env", FactKind::Config, None, 2));
    facts.push(facts_for("package.json", FactKind::Manifest, None, 5));

    let (evidence, _) = assess(&facts, &[]);
    let ratio = evidence
        .iter()
        .find(|row| row.rule_id == "testing.ratio")
        .expect("ratio evidence");
    assert!(ratio
        .observation
        .contains("0 test files and 2 source files"));
    assert_eq!(ratio.relative_path, "package.json");
}
