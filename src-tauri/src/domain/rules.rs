//! Deterministic rules that turn evidence into typed claims.
//!
//! Every function here is pure over the in-memory evidence slice: no
//! filesystem, network, process, or repository content is read. The single
//! external input is the system clock used by `finding.dormancy` to age Git
//! activity. Claims carry stable rule IDs and never copy absolute paths or
//! credential values.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use uuid::Uuid;

use super::model::{
    Capability, ClaimType, Evidence, Finding, GraphEdge, GraphLayer, GraphNode, Opportunity,
    OpportunityGraph, Resurrection, Severity,
};

const STACK_RULE: &str = "stack.manifest";
const CAPABILITY_RULE: &str = "capability.tested-module";
const DORMANCY_RULE: &str = "finding.dormancy";
const SECRET_RULE: &str = "finding.secret";

/// Line-level credential evidence below this confidence only matched a
/// test-mode key (see the detector's `TEST_KEY_CONFIDENCE`).
const TEST_KEY_CONFIDENCE_CEILING: f32 = 0.7;
/// Values at or above this (but under the ceiling) came from test code rather
/// than a test-mode key (see the detector's `TEST_CODE_CONFIDENCE`).
const TEST_CODE_CONFIDENCE_FLOOR: f32 = 0.62;
const OPPORTUNITY_RULE: &str = "opportunity.product-direction";
const RESURRECTION_RULE: &str = "resurrection.scope";

const DORMANCY_DAYS: i64 = 180;
const DORMANCY_MARKER_THRESHOLD: usize = 5;

mod findings;
mod graph;
mod resurrection;

pub use graph::build_opportunity_graph;
pub use resurrection::build_resurrection;

use findings::{credential_findings, dormancy_finding, stack_finding};
use graph::{dedup_ids, push_unique};

#[cfg(test)]
use findings::parse_iso_date_days;

pub fn derive_capabilities(evidence: &[Evidence]) -> Vec<Capability> {
    #[derive(Default)]
    struct ModuleEvidence {
        source_ids: Vec<Uuid>,
        source_paths: BTreeSet<String>,
        test_ids: Vec<Uuid>,
        test_paths: BTreeSet<String>,
    }

    let mut modules: BTreeMap<String, ModuleEvidence> = BTreeMap::new();
    for item in evidence {
        if item.redacted || is_secret_or_marker(item) {
            continue;
        }
        if is_test_evidence(item) {
            if let Some(stem) = test_stem(&item.relative_path) {
                let module = modules.entry(stem).or_default();
                push_unique(&mut module.test_ids, item.id);
                if let Some(path) = safe_relative_path(&item.relative_path) {
                    module.test_paths.insert(path.to_string());
                }
            }
            continue;
        }
        if is_source_evidence(item) {
            if let Some(stem) = source_stem(&item.relative_path) {
                let module = modules.entry(stem).or_default();
                push_unique(&mut module.source_ids, item.id);
                if let Some(path) = safe_relative_path(&item.relative_path) {
                    module.source_paths.insert(path.to_string());
                }
            }
        }
    }

    modules
        .into_iter()
        .filter_map(|(stem, module)| {
            if module.source_ids.is_empty() || module.test_ids.is_empty() {
                return None;
            }
            let mut evidence_ids = module.source_ids;
            evidence_ids.extend(module.test_ids);
            Capability::new(
                capability_name(&stem),
                capability_description(&module.source_paths, &module.test_paths),
                ClaimType::InferredInsight,
                0.7,
                evidence_ids,
                CAPABILITY_RULE,
            )
        })
        .collect()
}

pub fn derive_findings(evidence: &[Evidence]) -> Vec<Finding> {
    let mut findings = Vec::new();
    if let Some(finding) = stack_finding(evidence) {
        findings.push(finding);
    }
    if let Some(finding) = dormancy_finding(evidence) {
        findings.push(finding);
    }
    findings.extend(credential_findings(evidence));
    findings
}

pub fn derive_opportunities(
    capabilities: &[Capability],
    evidence: &[Evidence],
) -> Vec<Opportunity> {
    let known_evidence: BTreeSet<Uuid> = evidence.iter().map(|item| item.id).collect();
    capabilities
        .iter()
        .filter(|capability| {
            capability.rule_id == CAPABILITY_RULE
                && !capability.evidence_ids.is_empty()
                && capability
                    .evidence_ids
                    .iter()
                    .all(|evidence_id| known_evidence.contains(evidence_id))
        })
        .filter_map(|capability| {
            Opportunity::new(
                format!("Product direction: {}", capability.name),
                format!(
                    "The tested {} module could anchor a scoped product direction. This is a hypothesis for validation; demand and revenue remain unverified.",
                    capability.name
                ),
                ClaimType::Hypothesis,
                0.5,
                vec![capability.id],
                capability.evidence_ids.clone(),
                OPPORTUNITY_RULE,
            )
        })
        .collect()
}

fn is_secret_or_marker(item: &Evidence) -> bool {
    matches!(
        item.category.to_ascii_lowercase().as_str(),
        "secret" | "secrets" | "credential" | "credentials" | "marker"
    ) || item.rule_id == "secret.detect"
        || item.rule_id == "marker.detect"
}

fn is_test_evidence(item: &Evidence) -> bool {
    item.rule_id == "test.detect" || item.category.eq_ignore_ascii_case("test")
}

fn is_source_evidence(item: &Evidence) -> bool {
    matches!(
        item.category.to_ascii_lowercase().as_str(),
        "language" | "entrypoint" | "dependency"
    )
}

fn source_stem(relative_path: &str) -> Option<String> {
    let path = Path::new(relative_path);
    let stem = path.file_stem()?.to_str()?;
    Some(join_stem(path.parent(), stem))
}

fn test_stem(relative_path: &str) -> Option<String> {
    let path = Path::new(relative_path);
    let file_stem = path.file_stem()?.to_str()?;
    let stem = file_stem
        .strip_suffix(".test")
        .or_else(|| file_stem.strip_suffix(".spec"))?;
    Some(join_stem(path.parent(), stem))
}

fn join_stem(parent: Option<&Path>, stem: &str) -> String {
    match parent.filter(|parent| !parent.as_os_str().is_empty()) {
        Some(parent) => format!("{}/{}", parent.to_string_lossy().replace('\\', "/"), stem),
        None => stem.to_string(),
    }
}

fn capability_name(stem: &str) -> String {
    let base = stem.rsplit('/').next().unwrap_or(stem);
    let mut words = Vec::new();
    for part in base.split(['-', '_', ' ']).filter(|part| !part.is_empty()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            let mut word = first.to_uppercase().collect::<String>();
            word.push_str(chars.as_str());
            words.push(word);
        }
    }
    let name = words.join(" ").chars().take(60).collect::<String>();
    if name.trim().is_empty() {
        "Module".to_string()
    } else {
        name
    }
}

fn capability_description(sources: &BTreeSet<String>, tests: &BTreeSet<String>) -> String {
    format!(
        "Reusable module at {} with associated test evidence at {}.",
        join_or(sources, "the scanned source tree"),
        join_or(tests, "the scanned test files")
    )
}

fn join_or(paths: &BTreeSet<String>, fallback: &str) -> String {
    if paths.is_empty() {
        fallback.to_string()
    } else {
        paths.iter().cloned().collect::<Vec<_>>().join(", ")
    }
}

fn manifest_label(item: &Evidence) -> Option<String> {
    item.observation
        .split_once(" for ")
        .map(|(_, name)| name)
        .and_then(safe_text)
        .or_else(|| safe_relative_path(&item.relative_path).map(str::to_string))
}

fn language_label(item: &Evidence) -> Option<String> {
    let label = item
        .observation
        .strip_prefix("Detected ")
        .and_then(|rest| rest.split(" from ").next())
        .unwrap_or(item.observation.as_str());
    safe_text(label)
}

fn safe_text(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 120 {
        return None;
    }
    if trimmed.contains('\\') || trimmed.contains(':') || trimmed.starts_with('/') {
        return None;
    }
    if trimmed.chars().any(char::is_control) {
        return None;
    }
    Some(trimmed.to_string())
}

fn safe_relative_path(path: &str) -> Option<&str> {
    if path.is_empty() || path.contains('\\') || path.contains(':') || path.starts_with('/') {
        return None;
    }
    if path.split('/').any(|segment| segment == "..") {
        return None;
    }
    Some(path)
}

#[cfg(test)]
mod tests;
