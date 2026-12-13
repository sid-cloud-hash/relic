//! Dependency declarations and lockfile resolutions.
//!
//! This module reports what a manifest literally declares. It never claims a
//! package is outdated or vulnerable: freshness and advisory data need a
//! trusted external source that is not configured, so those claims are absent
//! by design rather than guessed.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

use regex::Regex;

use serde_json::Value as JsonValue;
use toml::Value as TomlValue;
use uuid::Uuid;

use super::{claim, evidence_row, file_name};
use crate::detectors::{FileFacts, ManifestKind};
use crate::domain::model::{ClaimType, Dependency, Evidence, Finding, Severity};

const MAX_LOCK_ENTRIES_PER_FILE: usize = 1_000;
const MAX_TOTAL_DEPENDENCIES: usize = 2_000;
const MAX_ISSUE_EVIDENCE: usize = 20;
const MAX_UNUSED_REPORTS: usize = 15;

mod checks;
mod lockfiles;
mod manifests;

use checks::{duplicate_findings, loose_pin_findings, unused_npm_findings};
use lockfiles::{collect_resolutions, lockfile_path};
use manifests::{development_requirements, parse_manifest};

#[cfg(test)]
use checks::is_loose;
#[cfg(test)]
use manifests::{parse_gemfile, parse_go_mod, parse_requirements};

struct RawDep {
    name: String,
    version_req: String,
    scope: &'static str,
    line: Option<u32>,
}

struct LockEntry {
    name: String,
    version: String,
}

pub(crate) fn inventory(facts: &[FileFacts]) -> (Vec<Evidence>, Vec<Finding>, Vec<Dependency>) {
    let mut evidence = Vec::new();
    let mut findings = Vec::new();
    let mut entries: Vec<Dependency> = Vec::new();

    for facts in facts.iter().filter(|item| !item.generated) {
        let Some(kind) = facts.manifest else { continue };
        if kind.is_lockfile() {
            continue;
        }
        let Some(text) = &facts.manifest_text else {
            continue;
        };
        match parse_manifest(kind, text)
            .map(|deps| development_requirements(kind, &facts.relative_path, deps))
        {
            Err(reason) => {
                evidence.push(evidence_row(
                    "dependency-inventory",
                    format!(
                        "Could not read dependency declarations from {}: {reason}.",
                        file_name(&facts.relative_path)
                    ),
                    &facts.relative_path,
                    None,
                    0.9,
                    "dependency.manifest-unreadable",
                    &facts.fingerprint,
                ));
            }
            Ok(parsed) if parsed.is_empty() => {}
            Ok(parsed) => {
                let mut runtime = 0;
                let mut development = 0;
                for item in &parsed {
                    match item.scope {
                        "runtime" => runtime += 1,
                        "dev" => development += 1,
                        _ => {}
                    }
                }
                evidence.push(evidence_row(
                    "dependency-inventory",
                    format!(
                        "{} declares {} direct {} dependencies ({} runtime, {} development).",
                        file_name(&facts.relative_path),
                        parsed.len(),
                        kind.ecosystem(),
                        runtime,
                        development
                    ),
                    &facts.relative_path,
                    None,
                    1.0,
                    "dependency.inventory",
                    &facts.fingerprint,
                ));
                for item in parsed {
                    if entries.len() >= MAX_TOTAL_DEPENDENCIES {
                        break;
                    }
                    entries.push(Dependency {
                        id: Uuid::new_v4(),
                        ecosystem: kind.ecosystem().to_string(),
                        name: item.name,
                        version_req: item.version_req,
                        resolved_version: None,
                        scope: item.scope.to_string(),
                        direct: true,
                        manifest_path: facts.relative_path.clone(),
                        line_start: item.line,
                    });
                }
            }
        }
    }

    let resolutions = collect_resolutions(facts, &mut evidence);
    let direct: HashSet<(String, String)> = entries
        .iter()
        .map(|item| (item.ecosystem.clone(), item.name.clone()))
        .collect();

    for item in &mut entries {
        if let Some(version) = resolutions.get(&(item.ecosystem.clone(), item.name.clone())) {
            item.resolved_version = Some(version.clone());
        }
    }

    let mut indirect: Vec<Dependency> = Vec::new();
    for ((ecosystem, name), version) in &resolutions {
        if direct.contains(&(ecosystem.clone(), name.clone())) {
            continue;
        }
        if entries.len() + indirect.len() >= MAX_TOTAL_DEPENDENCIES {
            break;
        }
        indirect.push(Dependency {
            id: Uuid::new_v4(),
            ecosystem: ecosystem.clone(),
            name: name.clone(),
            version_req: String::new(),
            resolved_version: Some(version.clone()),
            scope: "indirect".to_string(),
            direct: false,
            manifest_path: lockfile_path(facts, ecosystem).unwrap_or_default(),
            line_start: None,
        });
    }
    indirect.sort_by(|left, right| left.name.cmp(&right.name));
    entries.extend(indirect);
    for item in &mut entries {
        redact_dependency(item);
    }

    findings.extend(loose_pin_findings(&entries, &mut evidence));
    findings.extend(duplicate_findings(&entries, &mut evidence));
    findings.extend(unused_npm_findings(facts, &entries, &mut evidence));

    findings.sort_by(|left, right| {
        right
            .severity
            .rank()
            .cmp(&left.severity.rank())
            .then(left.title.cmp(&right.title))
    });

    (evidence, findings, entries)
}

const REDACTED: &str = "[REDACTED]";

/// Manifests and lockfiles may pin a private source by URL, and that URL can
/// carry a token. Every dependency string passes through here before it is
/// stored, rendered or exported.
fn redact_dependency(item: &mut Dependency) {
    item.name = redact_dependency_text(&item.name);
    item.version_req = redact_dependency_text(&item.version_req);
    item.resolved_version = item.resolved_version.as_deref().map(redact_dependency_text);
}

fn url_userinfo_regex() -> &'static Regex {
    static USERINFO: OnceLock<Regex> = OnceLock::new();
    USERINFO.get_or_init(|| {
        Regex::new(r"(?i)([a-z][a-z0-9+.-]*://)([^/?#\s]+)@").expect("valid userinfo regex")
    })
}

pub(crate) fn redact_dependency_text(value: &str) -> String {
    if crate::detectors::line_contains_credential(value) {
        return REDACTED.to_string();
    }
    url_userinfo_regex()
        .replace_all(value, format!("${{1}}{REDACTED}@").as_str())
        .into_owned()
}

/// True when a dependency string still holds URL credentials or a value the
/// secret heuristics flag. The store refuses such rows.
pub(crate) fn dependency_text_is_sensitive(value: &str) -> bool {
    crate::detectors::line_contains_credential(value)
        || url_userinfo_regex()
            .captures_iter(value)
            .any(|captures| &captures[2] != REDACTED)
}

#[cfg(test)]
mod tests;
