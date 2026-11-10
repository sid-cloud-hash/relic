//! Deterministic, offline analysis of the files a scan already discovered.
//!
//! Nothing here reads the filesystem, runs a network request, or executes
//! inspected code. The input is the bounded [`FileFacts`] produced during the
//! detector pass; the output is evidence-linked findings plus a dependency
//! inventory and aggregate measurements. A finding is only emitted when at
//! least one piece of evidence backs it.

pub(crate) mod architecture;
pub(crate) mod debt;
pub(crate) mod dependencies;
pub(crate) mod profile;
pub(crate) mod risk;
pub(crate) mod testing;

use std::collections::HashSet;

use uuid::Uuid;

use crate::detectors::FileFacts;
use crate::domain::model::{ClaimType, Dependency, Evidence, Finding, ProjectProfile, Severity};

/// Upper bound on evidence produced by analysis in one scan. Keeps the
/// intelligence layer from crowding out per-file observations.
const MAX_INTELLIGENCE_EVIDENCE: usize = 1_500;

pub(crate) struct Analysis {
    pub evidence: Vec<Evidence>,
    pub findings: Vec<Finding>,
    pub dependencies: Vec<Dependency>,
    pub profile: Option<ProjectProfile>,
}

pub(crate) fn analyse(facts: &[FileFacts]) -> Analysis {
    let profile = profile::build(facts);
    let (dependency_evidence, dependency_findings, dependencies) = dependencies::inventory(facts);
    let (architecture_evidence, architecture_findings) = architecture::infer(facts, &dependencies);
    let (debt_evidence, debt_findings) = debt::inspect(facts);
    let (testing_evidence, testing_findings) = testing::assess(facts, &dependencies);
    let (risk_evidence, risk_findings) = risk::scan(facts);

    let mut evidence = Vec::new();
    let mut findings = Vec::new();
    for (items, claims) in [
        (dependency_evidence, dependency_findings),
        (architecture_evidence, architecture_findings),
        (debt_evidence, debt_findings),
        (testing_evidence, testing_findings),
        (risk_evidence, risk_findings),
    ] {
        let room = MAX_INTELLIGENCE_EVIDENCE.saturating_sub(evidence.len());
        evidence.extend(items.into_iter().take(room));
        findings.extend(claims);
    }

    // A truncated evidence list must never leave a finding pointing at a row
    // that was not stored: `SqliteStore` rejects dangling links.
    let known: HashSet<Uuid> = evidence.iter().map(|item| item.id).collect();
    findings.retain(|finding| finding.evidence_ids.iter().all(|id| known.contains(id)));

    Analysis {
        evidence,
        findings,
        dependencies,
        profile,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn evidence_row(
    category: &str,
    observation: impl Into<String>,
    relative_path: &str,
    line: Option<u32>,
    confidence: f32,
    rule_id: &str,
    fingerprint: &str,
) -> Evidence {
    Evidence {
        id: Uuid::new_v4(),
        category: category.to_string(),
        observation: observation.into(),
        relative_path: relative_path.to_string(),
        line_start: line,
        line_end: line,
        file_fingerprint: fingerprint.to_string(),
        confidence,
        redacted: false,
        rule_id: rule_id.to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn claim(
    title: impl Into<String>,
    description: impl Into<String>,
    claim_type: ClaimType,
    confidence: f32,
    severity: Severity,
    recommendation: impl Into<String>,
    evidence_ids: Vec<Uuid>,
    rule_id: &str,
) -> Option<Finding> {
    Finding::new(
        title,
        description,
        claim_type,
        confidence,
        evidence_ids,
        rule_id,
    )
    .map(|finding| finding.with_guidance(severity, recommendation))
}

pub(crate) fn file_name(relative_path: &str) -> &str {
    relative_path.rsplit('/').next().unwrap_or(relative_path)
}

pub(crate) fn parent_dir(relative_path: &str) -> &str {
    relative_path
        .rsplit_once('/')
        .map(|(parent, _)| parent)
        .unwrap_or("")
}

pub(crate) fn is_internal_specifier(specifier: &str) -> bool {
    specifier.starts_with('.')
        || specifier.starts_with("crate::")
        || specifier.starts_with("self::")
}

/// Resolves a relative import against the importing file. Returns a
/// forward-slash path without normalising extensions; callers compare against
/// the set of known module keys.
pub(crate) fn resolve_relative_import(importer: &str, specifier: &str) -> Option<String> {
    if !specifier.starts_with('.') {
        return None;
    }
    let mut parts: Vec<&str> = parent_dir(importer)
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    for segment in specifier.split('/') {
        match segment {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_name_uses_forward_slash_segments() {
        assert_eq!(file_name("src-tauri/src/lib.rs"), "lib.rs");
        assert_eq!(file_name("lib.rs"), "lib.rs");
        assert_eq!(parent_dir("src-tauri/src/lib.rs"), "src-tauri/src");
        assert_eq!(parent_dir("lib.rs"), "");
    }
}
