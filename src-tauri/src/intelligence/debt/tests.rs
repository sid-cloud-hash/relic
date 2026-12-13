
use super::*;
use crate::detectors::facts::test_support::facts_for;
use crate::detectors::FactKind;
use crate::intelligence::module_keys;

#[test]
fn large_file_severity_follows_measured_size() {
    let facts = vec![facts_for(
        "src/big.ts",
        FactKind::Code,
        Some("TypeScript"),
        2_400,
    )];
    let (evidence, findings) = inspect(&facts);
    assert_eq!(evidence.len(), 1);
    let finding = &findings[0];
    assert!(finding.description.contains("2400 lines"));
    assert_eq!(finding.severity, Severity::Medium);
}

#[test]
fn generated_files_are_never_flagged() {
    let facts = vec![facts_for(
        "node_modules/x/index.js",
        FactKind::Code,
        Some("JavaScript"),
        9_000,
    )];
    let (evidence, findings) = inspect(&facts);
    assert!(evidence.is_empty());
    assert!(findings.is_empty());
}

#[test]
fn module_keys_include_index_and_mod_aliases() {
    assert_eq!(
        module_keys("src/components/index.ts"),
        vec!["src/components/index", "src/components"]
    );
    assert_eq!(
        module_keys("src/app/mod.rs"),
        vec!["src/app/mod", "src/app"]
    );
    assert_eq!(
        module_keys("pkg/services/__init__.py"),
        vec!["pkg/services/__init__", "pkg/services"]
    );
}

#[test]
fn unreferenced_module_is_only_a_hypothesis() {
    let mut a = facts_for("src/a.ts", FactKind::Code, Some("TypeScript"), 120);
    a.imports = vec!["./b".to_string()];
    let mut b = facts_for("src/b.ts", FactKind::Code, Some("TypeScript"), 120);
    b.imports = vec!["react".to_string()];
    let c = facts_for("src/c.ts", FactKind::Code, Some("TypeScript"), 120);
    let facts = vec![a, b, c];
    let (_, findings) = inspect(&facts);
    let dead = findings
        .iter()
        .find(|finding| {
            finding.rule_id == "finding.possibly-unused-module"
                && finding.description.contains("c.ts")
        })
        .expect("unreferenced module");
    assert_eq!(dead.claim_type, ClaimType::Hypothesis);
}

#[test]
fn imported_modules_are_not_reported_as_unused() {
    let mut a = facts_for("src/a.ts", FactKind::Code, Some("TypeScript"), 120);
    a.imports = vec!["./b".to_string()];
    let b = facts_for("src/b.ts", FactKind::Code, Some("TypeScript"), 120);
    let c = facts_for("src/c.ts", FactKind::Code, Some("TypeScript"), 120);
    let facts = vec![a, b, c];
    let (_, findings) = inspect(&facts);
    assert!(findings
        .iter()
        .all(|finding| !finding.description.contains("b.ts")));
}

#[test]
fn code_files_without_documentation_are_reported() {
    let facts: Vec<_> = (0..DOCS_MIN_CODE_FILES)
        .map(|index| {
            facts_for(
                &format!("src/file{index}.ts"),
                FactKind::Code,
                Some("TypeScript"),
                120,
            )
        })
        .collect();
    let (_, findings) = inspect(&facts);
    let gap = findings
        .iter()
        .find(|finding| finding.rule_id == "finding.documentation")
        .expect("documentation gap");
    assert_eq!(gap.claim_type, ClaimType::InferredInsight);
    assert_eq!(gap.severity, Severity::Low);
    assert!(gap.description.contains("no documentation files"));
    assert!(gap.recommendation.contains("README"));
}

#[test]
fn a_readme_satisfies_the_documentation_check() {
    let mut facts: Vec<_> = (0..DOCS_MIN_CODE_FILES)
        .map(|index| {
            facts_for(
                &format!("src/file{index}.ts"),
                FactKind::Code,
                Some("TypeScript"),
                120,
            )
        })
        .collect();
    facts.push(facts_for(
        "README.md",
        FactKind::Documentation,
        Some("Markdown"),
        40,
    ));
    let (_, findings) = inspect(&facts);
    assert!(findings
        .iter()
        .all(|finding| finding.rule_id != "finding.documentation"));
}

#[test]
fn small_projects_are_not_flagged_for_documentation() {
    let facts = vec![facts_for(
        "src/main.ts",
        FactKind::Code,
        Some("TypeScript"),
        120,
    )];
    let (_, findings) = inspect(&facts);
    assert!(findings
        .iter()
        .all(|finding| finding.rule_id != "finding.documentation"));
}
