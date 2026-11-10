//! Maintainability signals: file size, exact-window duplication, decision-point
//! density, and modules that nothing in the analyzed import graph references.
//!
//! Decision-point density is a keyword heuristic, not a language-aware
//! cyclomatic-complexity measurement, and every finding says so. Generated and
//! vendored files are excluded from all of it.

use std::collections::{BTreeMap, HashMap};

use super::{claim, evidence_row, file_name, is_internal_specifier, resolve_relative_import};
use crate::detectors::{FactKind, FileFacts};
use crate::domain::model::{ClaimType, Evidence, Finding, Severity};

const LARGE_LOW: u32 = 800;
const LARGE_MEDIUM: u32 = 2_000;
const LARGE_HIGH: u32 = 5_000;
const MAX_LARGE_REPORTS: usize = 10;

const DOCS_MIN_CODE_FILES: usize = 8;

const MAX_DUPLICATION_REPORTS: usize = 10;

const BRANCH_DENSITY: f32 = 0.3;
const BRANCH_MIN_LINES: u32 = 300;
const MAX_BRANCH_REPORTS: usize = 10;

const MAX_DEAD_REPORTS: usize = 8;

pub(crate) fn inspect(facts: &[FileFacts]) -> (Vec<Evidence>, Vec<Finding>) {
    let mut evidence = Vec::new();
    let mut findings = Vec::new();
    findings.extend(large_files(facts, &mut evidence));
    findings.extend(documentation_gap(facts, &mut evidence));
    findings.extend(duplication(facts, &mut evidence));
    findings.extend(branch_density(facts, &mut evidence));
    findings.extend(dead_modules(facts, &mut evidence));
    (evidence, findings)
}

fn large_files(facts: &[FileFacts], evidence: &mut Vec<Evidence>) -> Vec<Finding> {
    let mut flagged: Vec<&FileFacts> = facts
        .iter()
        .filter(|item| item.is_code() && !item.generated && item.physical_lines >= LARGE_LOW)
        .collect();
    if flagged.is_empty() {
        return Vec::new();
    }
    flagged.sort_by_key(|item| std::cmp::Reverse(item.physical_lines));
    let total = flagged.len();

    let mut findings = Vec::new();
    for item in flagged.iter().take(MAX_LARGE_REPORTS) {
        let severity = if item.physical_lines >= LARGE_HIGH {
            Severity::High
        } else if item.physical_lines >= LARGE_MEDIUM {
            Severity::Medium
        } else {
            Severity::Low
        };
        let measurement = if item.text_truncated {
            format!(
                "at least {} lines measured in the first 64 KiB of a {}-byte file",
                item.physical_lines, item.size_bytes
            )
        } else {
            format!("{} lines", item.physical_lines)
        };
        let row = evidence_row(
            "metric",
            format!(
                "{} contains {measurement}, {} of them non-blank and non-comment.",
                item.relative_path, item.logical_lines
            ),
            &item.relative_path,
            None,
            0.95,
            "metric.file-size",
            &item.fingerprint,
        );
        let id = row.id;
        evidence.push(row);
        let mut description = format!(
            "{} holds {measurement}. Large files are harder to review and usually mix several responsibilities; size alone does not prove a defect.",
            item.relative_path
        );
        if total > MAX_LARGE_REPORTS
            && item.physical_lines == flagged[MAX_LARGE_REPORTS - 1].physical_lines
        {
            description.push_str(&format!(
                " {} files in total exceed {LARGE_LOW} lines; the largest {} are listed.",
                total, MAX_LARGE_REPORTS
            ));
        }
        findings.extend(claim(
            "Large source file",
            description,
            ClaimType::ObservedFact,
            0.9,
            severity,
            "Review the file for unrelated responsibilities and extract cohesive units if it keeps growing.",
            vec![id],
            "finding.large-module",
        ));
    }
    findings
}

fn documentation_gap(facts: &[FileFacts], evidence: &mut Vec<Evidence>) -> Vec<Finding> {
    let code: Vec<&FileFacts> = facts
        .iter()
        .filter(|item| item.is_code() && !item.generated)
        .collect();
    if code.len() < DOCS_MIN_CODE_FILES {
        return Vec::new();
    }
    let docs: Vec<&FileFacts> = facts
        .iter()
        .filter(|item| item.kind == FactKind::Documentation && !item.generated)
        .collect();
    let has_readme = docs.iter().any(|item| {
        file_name(&item.relative_path)
            .to_ascii_lowercase()
            .starts_with("readme")
    });
    if has_readme {
        return Vec::new();
    }
    let measurement = if docs.is_empty() {
        format!(
            "{} code files were measured and no documentation files were found in the scanned folder.",
            code.len()
        )
    } else {
        format!(
            "{} code files were measured and {} documentation files were found, but none is named README.",
            code.len(),
            docs.len()
        )
    };
    let anchor = code[0];
    let row = evidence_row(
        "metric",
        measurement.clone(),
        &anchor.relative_path,
        None,
        0.9,
        "metric.documentation",
        &anchor.fingerprint,
    );
    let id = row.id;
    evidence.push(row);
    claim(
        "Documentation gap",
        format!(
            "{measurement} Documentation may live outside the scanned folder, in a wiki, or only in code comments, which this scan cannot see."
        ),
        ClaimType::InferredInsight,
        0.6,
        Severity::Low,
        "Confirm where onboarding and usage notes live; add a short README if none exists.",
        vec![id],
        "finding.documentation",
    )
    .into_iter()
    .collect()
}

fn duplication(facts: &[FileFacts], evidence: &mut Vec<Evidence>) -> Vec<Finding> {
    let mut index: HashMap<u64, Vec<(usize, u32)>> = HashMap::new();
    for (file_index, item) in facts.iter().enumerate() {
        if !item.is_code() || item.generated {
            continue;
        }
        for (hash, line) in &item.window_hashes {
            index.entry(*hash).or_default().push((file_index, *line));
        }
    }

    #[derive(Default)]
    struct Pair {
        left_line: u32,
        right_line: u32,
        windows: usize,
    }
    let mut pairs: BTreeMap<(usize, usize), Pair> = BTreeMap::new();
    for occurrences in index.values() {
        if occurrences.len() < 2 {
            continue;
        }
        let mut by_file: BTreeMap<usize, u32> = BTreeMap::new();
        for (file_index, line) in occurrences {
            by_file.entry(*file_index).or_insert(*line);
        }
        if by_file.len() < 2 {
            continue;
        }
        let mut files = by_file.iter();
        let (Some((left, left_line)), Some((right, right_line))) = (files.next(), files.next())
        else {
            continue;
        };
        let entry = pairs.entry((*left, *right)).or_default();
        if entry.windows == 0 {
            entry.left_line = *left_line;
            entry.right_line = *right_line;
        }
        entry.windows += 1;
    }

    let mut ordered: Vec<((usize, usize), Pair)> = pairs.into_iter().collect();
    ordered.sort_by_key(|(_, pair)| std::cmp::Reverse(pair.windows));

    let mut findings = Vec::new();
    for ((left, right), pair) in ordered.into_iter().take(MAX_DUPLICATION_REPORTS) {
        let left_file = &facts[left];
        let right_file = &facts[right];
        let left_row = evidence_row(
            "metric",
            format!(
                "Duplicated block starts at {}:{} ({} matching 12-line windows).",
                left_file.relative_path, pair.left_line, pair.windows
            ),
            &left_file.relative_path,
            Some(pair.left_line),
            0.8,
            "metric.duplication",
            &left_file.fingerprint,
        );
        let right_row = evidence_row(
            "metric",
            format!(
                "Duplicated block starts at {}:{} (matches {} windows).",
                right_file.relative_path, pair.right_line, pair.windows
            ),
            &right_file.relative_path,
            Some(pair.right_line),
            0.8,
            "metric.duplication",
            &right_file.fingerprint,
        );
        let ids = vec![left_row.id, right_row.id];
        evidence.push(left_row);
        evidence.push(right_row);
        findings.extend(claim(
            "Duplicated code block",
            format!(
                "{} and {} share {} identical 12-line blocks after whitespace normalisation. Identical code is not automatically wrong, but a shared helper usually pays for itself.",
                left_file.relative_path, right_file.relative_path, pair.windows
            ),
            ClaimType::InferredInsight,
            0.75,
            Severity::Low,
            "Compare the two blocks and extract a shared function or module if they must change together.",
            ids,
            "finding.duplicate-code",
        ));
    }
    findings
}

fn branch_density(facts: &[FileFacts], evidence: &mut Vec<Evidence>) -> Vec<Finding> {
    let mut findings = Vec::new();
    for item in facts.iter().filter(|item| {
        item.is_code()
            && !item.generated
            && item.logical_lines >= BRANCH_MIN_LINES
            && item.decision_points as f32 / item.logical_lines as f32 >= BRANCH_DENSITY
    }) {
        if findings.len() >= MAX_BRANCH_REPORTS {
            break;
        }
        let density = item.decision_points as f32 / item.logical_lines as f32;
        let row = evidence_row(
            "metric",
            format!(
                "{} has {} decision-point keywords across {} logical lines (density {:.2}).",
                item.relative_path, item.decision_points, item.logical_lines, density
            ),
            &item.relative_path,
            None,
            0.7,
            "metric.branch-density",
            &item.fingerprint,
        );
        let id = row.id;
        evidence.push(row);
        findings.extend(claim(
            "High decision-point density",
            format!(
                "{} averages {:.2} decision-point keywords per logical line. This is a keyword heuristic, not a language-aware cyclomatic complexity score, so treat it as a prompt to read the file.",
                item.relative_path, density
            ),
            ClaimType::Hypothesis,
            0.5,
            Severity::Low,
            "Read the most branch-heavy functions and consider early returns or a table-driven split.",
            vec![id],
            "finding.branch-density",
        ));
    }
    findings
}

fn dead_modules(facts: &[FileFacts], evidence: &mut Vec<Evidence>) -> Vec<Finding> {
    let eligible: Vec<usize> = facts
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            item.kind == crate::detectors::FactKind::Code
                && !item.generated
                && !item.is_entry_point()
                && matches!(item.language, Some("TypeScript" | "JavaScript" | "Python"))
        })
        .map(|(index, _)| index)
        .collect();
    if eligible.len() <= 2 || eligible.iter().any(|index| facts[*index].text_truncated) {
        return Vec::new();
    }

    let mut lookup: HashMap<String, usize> = HashMap::new();
    for (index, item) in facts.iter().enumerate() {
        if !item.is_code() || item.generated {
            continue;
        }
        for key in module_keys(&item.relative_path) {
            lookup.entry(key).or_insert(index);
        }
    }

    let mut referenced = vec![false; facts.len()];
    for item in facts
        .iter()
        .filter(|item| item.is_code() && !item.generated)
    {
        for specifier in &item.imports {
            if !is_internal_specifier(specifier) {
                continue;
            }
            let Some(target) = resolve_relative_import(&item.relative_path, specifier) else {
                continue;
            };
            if let Some(index) = lookup.get(&normalize_key(&target)) {
                referenced[*index] = true;
            }
        }
    }

    let mut findings = Vec::new();
    for index in eligible {
        if findings.len() >= MAX_DEAD_REPORTS {
            break;
        }
        if referenced[index] {
            continue;
        }
        let item = &facts[index];
        let row = evidence_row(
            "metric",
            format!(
                "No analyzed file imports {} ({} lines).",
                item.relative_path, item.physical_lines
            ),
            &item.relative_path,
            None,
            0.8,
            "metric.unreferenced-module",
            &item.fingerprint,
        );
        let id = row.id;
        evidence.push(row);
        findings.extend(claim(
            "Module may be unused",
            format!(
                "{} is not imported by any analyzed file. It may be dead code, or it may be loaded dynamically, referenced by configuration, or used as a page entry that static imports do not show.",
                file_name(&item.relative_path)
            ),
            ClaimType::Hypothesis,
            0.4,
            Severity::Low,
            "Confirm whether the module is referenced dynamically or by configuration before deleting it.",
            vec![id],
            "finding.possibly-unused-module",
        ));
    }
    findings
}

fn module_keys(relative_path: &str) -> Vec<String> {
    let normalized = normalize_key(relative_path);
    let stem = strip_extension(&normalized);
    let mut keys = vec![stem.clone()];
    if let Some(directory) = stem.strip_suffix("/index") {
        keys.push(directory.to_string());
    }
    if let Some(directory) = stem.strip_suffix("/mod") {
        keys.push(directory.to_string());
    }
    keys
}

fn strip_extension(path: &str) -> String {
    match path.rsplit_once('.') {
        Some((
            stem,
            "ts" | "tsx" | "js" | "jsx" | "mts" | "cts" | "mjs" | "cjs" | "py" | "pyi" | "pyw"
            | "rs" | "go",
        )) => stem.to_string(),
        _ => path.to_string(),
    }
}

fn normalize_key(path: &str) -> String {
    path.trim_start_matches("./").to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detectors::facts::test_support::facts_for;
    use crate::detectors::FactKind;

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
}
