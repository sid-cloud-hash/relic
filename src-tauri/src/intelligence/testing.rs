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
mod tests;
