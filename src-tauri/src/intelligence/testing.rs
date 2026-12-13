//! Testing maturity from file presence and declared test tooling.
//!
//! A scan never executes tests, so this module measures test files and test
//! frameworks. It does not claim coverage.

use crate::detectors::FileFacts;
use crate::domain::model::{ClaimType, Dependency, Evidence, Finding, Severity};

use super::{claim, evidence_row};

const TEST_FRAMEWORKS: &[(&str, &str)] = &[
    ("vitest", "Vitest"),
    ("jest", "Jest"),
    ("mocha", "Mocha"),
    ("jasmine", "Jasmine"),
    ("@testing-library/react", "Testing Library"),
    ("playwright", "Playwright"),
    ("cypress", "Cypress"),
    ("pytest", "pytest"),
    ("nose", "nose"),
    ("rspec", "RSpec"),
    ("phpunit", "PHPUnit"),
    ("junit", "JUnit"),
    ("testng", "TestNG"),
];

const MIN_CODE_FILES_FOR_RATIO: u32 = 10;
const LOW_RATIO: f32 = 0.1;

pub(crate) fn assess(
    facts: &[FileFacts],
    dependencies: &[Dependency],
) -> (Vec<Evidence>, Vec<Finding>) {
    let measured: Vec<&FileFacts> = facts.iter().filter(|item| !item.generated).collect();
    // Markup, styles and SQL migrations are rarely unit-tested, so they do not
    // count as source files that lack tests.
    let code_files = measured
        .iter()
        .filter(|item| {
            item.kind == crate::detectors::FactKind::Code
                && !matches!(item.language, Some("HTML" | "CSS" | "SQL"))
        })
        .count() as u32;
    let test_files = measured
        .iter()
        .filter(|item| item.kind == crate::detectors::FactKind::Test)
        .count() as u32;
    if code_files == 0 && test_files == 0 {
        return (Vec::new(), Vec::new());
    }

    let mut evidence = Vec::new();
    let total = code_files + test_files;
    let ratio = if total == 0 {
        0.0
    } else {
        test_files as f32 / total as f32
    };

    let anchor = super::summary_anchor(facts);
    let ratio_row = evidence_row(
        "testing",
        format!(
            "{} test files and {} source files were measured (test-file ratio {:.2}).",
            test_files, code_files, ratio
        ),
        &anchor,
        None,
        0.95,
        "testing.ratio",
        &format!("testing:ratio:{test_files}:{code_files}"),
    );

    let frameworks: Vec<&str> = dependencies
        .iter()
        .filter(|item| item.direct)
        .filter_map(|item| {
            TEST_FRAMEWORKS
                .iter()
                .find(|(name, _)| item.name.eq_ignore_ascii_case(name))
                .map(|(_, label)| *label)
        })
        .collect();
    let mut evidence_rows = vec![ratio_row.id];
    let mut framework_row = None;
    if !frameworks.is_empty() {
        let mut unique = frameworks.clone();
        unique.sort_unstable();
        unique.dedup();
        let row = evidence_row(
            "testing",
            format!("Declared test tooling: {}.", unique.join(", ")),
            &anchor,
            None,
            0.85,
            "testing.framework",
            &format!("testing:framework:{}", unique.join(",")),
        );
        evidence_rows.push(row.id);
        framework_row = Some(row);
    }

    evidence.push(ratio_row);
    if let Some(row) = framework_row {
        evidence.push(row);
    }

    let mut findings = Vec::new();
    if test_files == 0 && code_files >= 5 {
        findings.extend(claim(
            "No test files detected",
            format!(
                "{} source files were measured and no test file matched the recognized test patterns. Tests may exist outside the analyzed folder or use naming this scan does not recognize.",
                code_files
            ),
            ClaimType::InferredInsight,
            0.7,
            Severity::Medium,
            "Add tests for the highest-risk modules, starting with the code that changes most often.",
            evidence_rows,
            "finding.tests-missing",
        ));
    } else if code_files >= MIN_CODE_FILES_FOR_RATIO && ratio < LOW_RATIO {
        findings.extend(claim(
            "Low test-to-source ratio",
            format!(
                "{} test files were found for {} source files (ratio {:.2}). File counts are not coverage, but this ratio suggests most modules have no adjacent test.",
                test_files, code_files, ratio
            ),
            ClaimType::InferredInsight,
            0.6,
            Severity::Medium,
            "Prioritize tests for modules with the most evidence of churn or complexity.",
            evidence_rows,
            "finding.test-ratio",
        ));
    }

    (evidence, findings)
}

#[cfg(test)]
mod tests {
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
}
