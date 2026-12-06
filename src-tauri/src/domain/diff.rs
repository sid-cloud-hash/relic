//! Change projection between two scans of the same folder.
//!
//! Findings and dependencies are recreated with fresh ids on every scan, so a
//! diff matches them by stable descriptive keys instead. The projection only
//! uses data the renderer already receives: relative paths, titles, and
//! aggregate measurements.

use serde::Serialize;

use crate::domain::model::{Artifact, Dependency, Finding, Severity};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffFinding {
    pub title: String,
    pub summary: String,
    pub recommendation: String,
    pub severity: Severity,
    pub rule_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffMetric {
    pub label: String,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactDiff {
    pub previous_scanned_at: String,
    pub status_before: String,
    pub status_after: String,
    pub findings_added: Vec<DiffFinding>,
    pub findings_resolved: Vec<DiffFinding>,
    pub dependencies_added: Vec<String>,
    pub dependencies_removed: Vec<String>,
    pub profile_changes: Vec<DiffMetric>,
    pub evidence_before: u32,
    pub evidence_after: u32,
}

fn finding_key(finding: &Finding) -> String {
    format!("{}\u{1f}{}", finding.rule_id, finding.title)
}

fn dependency_key(dependency: &Dependency) -> String {
    format!(
        "{}\u{1f}{}\u{1f}{}\u{1f}{}",
        dependency.ecosystem, dependency.name, dependency.scope, dependency.manifest_path
    )
}

fn diff_finding(finding: &Finding) -> DiffFinding {
    DiffFinding {
        title: finding.title.clone(),
        summary: finding.description.clone(),
        recommendation: finding.recommendation.clone(),
        severity: finding.severity,
        rule_id: finding.rule_id.clone(),
    }
}

fn sorted_findings(findings: Vec<DiffFinding>) -> Vec<DiffFinding> {
    let mut findings = findings;
    findings.sort_by(|left, right| {
        right
            .severity
            .rank()
            .cmp(&left.severity.rank())
            .then_with(|| left.title.cmp(&right.title))
    });
    findings
}

fn profile_metric(label: &str, before: u32, after: u32, changes: &mut Vec<DiffMetric>) {
    if before != after {
        changes.push(DiffMetric {
            label: label.to_string(),
            before: before.to_string(),
            after: after.to_string(),
        });
    }
}

pub fn compare(previous: &Artifact, current: &Artifact) -> ArtifactDiff {
    let previous_keys: std::collections::HashSet<String> =
        previous.findings.iter().map(finding_key).collect();
    let current_keys: std::collections::HashSet<String> =
        current.findings.iter().map(finding_key).collect();

    let findings_added = sorted_findings(
        current
            .findings
            .iter()
            .filter(|finding| !previous_keys.contains(&finding_key(finding)))
            .map(diff_finding)
            .collect(),
    );
    let findings_resolved = sorted_findings(
        previous
            .findings
            .iter()
            .filter(|finding| !current_keys.contains(&finding_key(finding)))
            .map(diff_finding)
            .collect(),
    );

    let previous_dependencies: std::collections::HashSet<String> =
        previous.dependencies.iter().map(dependency_key).collect();
    let current_dependencies: std::collections::HashSet<String> =
        current.dependencies.iter().map(dependency_key).collect();
    let mut dependencies_added: Vec<String> = current
        .dependencies
        .iter()
        .filter(|dependency| !previous_dependencies.contains(&dependency_key(dependency)))
        .map(|dependency| dependency.name.clone())
        .collect();
    let mut dependencies_removed: Vec<String> = previous
        .dependencies
        .iter()
        .filter(|dependency| !current_dependencies.contains(&dependency_key(dependency)))
        .map(|dependency| dependency.name.clone())
        .collect();
    dependencies_added.sort();
    dependencies_added.dedup();
    dependencies_removed.sort();
    dependencies_removed.dedup();

    let mut profile_changes = Vec::new();
    if let (Some(before), Some(after)) = (&previous.profile, &current.profile) {
        profile_metric(
            "Code files",
            before.code_files,
            after.code_files,
            &mut profile_changes,
        );
        profile_metric(
            "Test files",
            before.test_files,
            after.test_files,
            &mut profile_changes,
        );
        profile_metric(
            "Documentation files",
            before.documentation_files,
            after.documentation_files,
            &mut profile_changes,
        );
        profile_metric(
            "Entry points",
            before.entry_points,
            after.entry_points,
            &mut profile_changes,
        );
        profile_metric(
            "Measured lines",
            before.total_lines,
            after.total_lines,
            &mut profile_changes,
        );
        profile_metric(
            "Truncated files",
            before.truncated_files,
            after.truncated_files,
            &mut profile_changes,
        );
    }

    ArtifactDiff {
        previous_scanned_at: previous.scanned_at.clone(),
        status_before: previous.status.as_str().to_string(),
        status_after: current.status.as_str().to_string(),
        findings_added,
        findings_resolved,
        dependencies_added,
        dependencies_removed,
        profile_changes,
        evidence_before: u32::try_from(previous.evidence.len()).unwrap_or(u32::MAX),
        evidence_after: u32::try_from(current.evidence.len()).unwrap_or(u32::MAX),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::model::ClaimType;

    fn finding(rule_id: &str, title: &str, severity: Severity) -> Finding {
        Finding {
            id: uuid::Uuid::new_v4(),
            title: title.to_string(),
            description: format!("{title} description"),
            claim_type: ClaimType::ObservedFact,
            confidence: 0.8,
            severity,
            recommendation: String::new(),
            rule_id: rule_id.to_string(),
            evidence_ids: vec![uuid::Uuid::new_v4()],
        }
    }

    #[test]
    fn finding_identity_is_descriptive_not_per_scan() {
        assert_eq!(
            finding_key(&finding("rule.a", "Same title", Severity::High)),
            finding_key(&finding("rule.a", "Same title", Severity::Low))
        );
        assert_ne!(
            finding_key(&finding("rule.a", "Same title", Severity::High)),
            finding_key(&finding("rule.b", "Same title", Severity::High))
        );
    }

    #[test]
    fn diff_reports_added_and_resolved_findings() {
        let mut previous = Artifact::for_test_with_redacted_secret();
        let mut current = Artifact::for_test_with_redacted_secret();
        previous.findings = vec![finding("rule.old", "Old issue", Severity::Medium)];
        current.findings = vec![finding("rule.new", "New issue", Severity::High)];

        let diff = compare(&previous, &current);
        assert_eq!(diff.findings_added.len(), 1);
        assert_eq!(diff.findings_added[0].title, "New issue");
        assert_eq!(diff.findings_resolved.len(), 1);
        assert_eq!(diff.findings_resolved[0].title, "Old issue");
        assert_eq!(diff.status_before, "complete");
        assert_eq!(diff.status_after, "complete");
    }

    #[test]
    fn unchanged_findings_do_not_appear_in_the_diff() {
        let mut previous = Artifact::for_test_with_redacted_secret();
        let mut current = Artifact::for_test_with_redacted_secret();
        previous.findings = vec![finding("rule.same", "Same", Severity::Low)];
        current.findings = vec![finding("rule.same", "Same", Severity::Low)];

        let diff = compare(&previous, &current);
        assert!(diff.findings_added.is_empty());
        assert!(diff.findings_resolved.is_empty());
    }
}
