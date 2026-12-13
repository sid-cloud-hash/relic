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

fn parse_manifest(kind: ManifestKind, text: &str) -> Result<Vec<RawDep>, String> {
    match kind {
        ManifestKind::Npm => parse_json_manifest(
            text,
            &[
                ("dependencies", "runtime"),
                ("devDependencies", "dev"),
                ("peerDependencies", "peer"),
                ("optionalDependencies", "runtime"),
            ],
        ),
        ManifestKind::Composer => {
            parse_json_manifest(text, &[("require", "runtime"), ("require-dev", "dev")])
        }
        ManifestKind::Cargo => parse_cargo(text),
        ManifestKind::PythonRequirements => parse_requirements(text),
        ManifestKind::PyProject => parse_pyproject(text),
        ManifestKind::GoMod => parse_go_mod(text),
        ManifestKind::Gemfile => parse_gemfile(text),
        ManifestKind::NpmLock | ManifestKind::CargoLock => {
            Err("a lockfile is not a manifest".to_string())
        }
    }
}

/// `requirements-dev.txt`, `requirements/test.txt` and similar files declare
/// development tooling even though the format has no scope field.
fn development_requirements(kind: ManifestKind, path: &str, mut deps: Vec<RawDep>) -> Vec<RawDep> {
    let lower = path.to_ascii_lowercase();
    let development = kind == ManifestKind::PythonRequirements
        && lower
            .split(|character: char| !character.is_ascii_alphanumeric())
            .skip_while(|word| *word != "requirements")
            .any(|word| {
                matches!(
                    word,
                    "dev"
                        | "develop"
                        | "development"
                        | "test"
                        | "tests"
                        | "testing"
                        | "lint"
                        | "docs"
                )
            });
    if development {
        for dep in &mut deps {
            dep.scope = "dev";
        }
    }
    deps
}

fn parse_json_manifest(
    text: &str,
    sections: &[(&str, &'static str)],
) -> Result<Vec<RawDep>, String> {
    let value: JsonValue =
        serde_json::from_str(text).map_err(|_| "invalid or truncated JSON".to_string())?;
    let mut deps = Vec::new();
    for (section, scope) in sections {
        let Some(map) = value.get(*section).and_then(JsonValue::as_object) else {
            continue;
        };
        for (name, requirement) in map {
            let version_req = requirement.as_str().unwrap_or("").to_string();
            deps.push(RawDep {
                name: name.clone(),
                version_req,
                scope,
                line: json_section_line(text, section, name),
            });
        }
    }
    Ok(deps)
}

fn parse_cargo(text: &str) -> Result<Vec<RawDep>, String> {
    let value: TomlValue = text
        .parse()
        .map_err(|_| "invalid or truncated TOML".to_string())?;
    let mut deps = Vec::new();
    for (section, scope) in [
        ("dependencies", "runtime"),
        ("dev-dependencies", "dev"),
        ("build-dependencies", "build"),
    ] {
        collect_cargo_table(value.get(section), section, scope, text, &mut deps);
    }
    if let Some(workspace) = value
        .get("workspace")
        .and_then(|item| item.get("dependencies"))
    {
        collect_cargo_table(
            Some(workspace),
            "workspace.dependencies",
            "runtime",
            text,
            &mut deps,
        );
    }
    if let Some(targets) = value.get("target").and_then(TomlValue::as_table) {
        for (target, table) in targets {
            let Some(inner) = table.get("dependencies") else {
                continue;
            };
            let section = format!("target.{target}.dependencies");
            collect_cargo_table(Some(inner), &section, "runtime", text, &mut deps);
        }
    }
    Ok(deps)
}

fn collect_cargo_table(
    table: Option<&TomlValue>,
    section: &str,
    scope: &'static str,
    text: &str,
    out: &mut Vec<RawDep>,
) {
    let Some(table) = table.and_then(TomlValue::as_table) else {
        return;
    };
    for (name, spec) in table {
        let version_req = match spec {
            TomlValue::String(value) => value.clone(),
            TomlValue::Table(inner) => {
                if let Some(version) = inner.get("version").and_then(TomlValue::as_str) {
                    version.to_string()
                } else if inner.contains_key("path") {
                    "path".to_string()
                } else if inner.contains_key("git") {
                    "git".to_string()
                } else if inner.get("workspace").and_then(TomlValue::as_bool) == Some(true) {
                    "workspace".to_string()
                } else {
                    String::new()
                }
            }
            _ => String::new(),
        };
        let line = toml_section_line(text, section, name).or_else(|| toml_any_line(text, name));
        out.push(RawDep {
            name: name.clone(),
            version_req,
            scope,
            line,
        });
    }
}

fn parse_requirements(text: &str) -> Result<Vec<RawDep>, String> {
    let mut deps = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('-') || line.contains("://") || line.contains(" @ ")
        {
            continue;
        }
        let (name, version_req) = split_requirement(line);
        if name.is_empty() {
            continue;
        }
        deps.push(RawDep {
            name,
            version_req,
            scope: "runtime",
            line: Some(index as u32 + 1),
        });
    }
    Ok(deps)
}

fn parse_pyproject(text: &str) -> Result<Vec<RawDep>, String> {
    let value: TomlValue = text
        .parse()
        .map_err(|_| "invalid or truncated TOML".to_string())?;
    let mut deps = Vec::new();
    if let Some(items) = value
        .get("project")
        .and_then(|project| project.get("dependencies"))
        .and_then(TomlValue::as_array)
    {
        for item in items {
            let Some(spec) = item.as_str() else { continue };
            let (name, version_req) = split_requirement(spec);
            if name.is_empty() {
                continue;
            }
            let line = toml_any_line(text, &name);
            deps.push(RawDep {
                name,
                version_req,
                scope: "runtime",
                line,
            });
        }
    }
    for (section, scope) in [
        ("tool.poetry.dependencies", "runtime"),
        ("tool.poetry.dev-dependencies", "dev"),
    ] {
        let Some(table) = toml_path(&value, section).and_then(TomlValue::as_table) else {
            continue;
        };
        for (name, spec) in table {
            if name == "python" {
                continue;
            }
            let version_req = spec.as_str().map(str::to_string).unwrap_or_default();
            let line = toml_section_line(text, section, name).or_else(|| toml_any_line(text, name));
            deps.push(RawDep {
                name: name.clone(),
                version_req,
                scope,
                line,
            });
        }
    }
    Ok(deps)
}

fn parse_go_mod(text: &str) -> Result<Vec<RawDep>, String> {
    let mut deps = Vec::new();
    let mut in_block = false;
    for (index, raw) in text.lines().enumerate() {
        let line = raw.split("//").next().unwrap_or("").trim();
        if line == "require (" {
            in_block = true;
            continue;
        }
        if in_block && line == ")" {
            in_block = false;
            continue;
        }
        let entry = if in_block {
            line
        } else if let Some(rest) = line.strip_prefix("require ") {
            rest.trim()
        } else {
            continue;
        };
        let mut parts = entry.split_whitespace();
        let Some(name) = parts.next() else { continue };
        let version = parts.next().unwrap_or("");
        if name.is_empty() {
            continue;
        }
        let indirect = raw.contains("// indirect");
        deps.push(RawDep {
            name: name.to_string(),
            version_req: version.to_string(),
            scope: if indirect { "indirect" } else { "runtime" },
            line: Some(index as u32 + 1),
        });
    }
    Ok(deps)
}

fn parse_gemfile(text: &str) -> Result<Vec<RawDep>, String> {
    let mut deps = Vec::new();
    let mut groups: Vec<bool> = Vec::new();
    let mut in_dependency = false;
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.ends_with(" do") && line.starts_with("group ") {
            let development = line.contains(":development") || line.contains(":test");
            groups.push(development);
            continue;
        }
        if line == "end" {
            if in_dependency {
                in_dependency = false;
            } else {
                groups.pop();
            }
            continue;
        }
        let Some(rest) = line.strip_prefix("gem ") else {
            continue;
        };
        let Some((name, remainder)) = first_quoted(rest) else {
            continue;
        };
        let version = first_quoted(&remainder)
            .map(|(value, _)| value)
            .unwrap_or_default();
        let development = groups.last().copied().unwrap_or(false);
        deps.push(RawDep {
            name,
            version_req: version,
            scope: if development { "dev" } else { "runtime" },
            line: Some(index as u32 + 1),
        });
        in_dependency = true;
    }
    Ok(deps)
}

fn collect_resolutions(
    facts: &[FileFacts],
    evidence: &mut Vec<Evidence>,
) -> HashMap<(String, String), String> {
    let mut resolutions = HashMap::new();
    for item in facts.iter().filter(|item| !item.generated) {
        let Some(kind) = item.manifest else { continue };
        if !kind.is_lockfile() {
            continue;
        }
        let Some(text) = &item.manifest_text else {
            continue;
        };
        let Ok(entries) = parse_lockfile(kind, text) else {
            continue;
        };
        if entries.is_empty() {
            continue;
        }
        let ecosystem = kind.ecosystem().to_string();
        for entry in &entries {
            resolutions
                .entry((ecosystem.clone(), entry.name.clone()))
                .or_insert_with(|| entry.version.clone());
        }
        evidence.push(evidence_row(
            "dependency-inventory",
            format!(
                "Lockfile {} resolves {} package versions; {} resolved packages are listed.",
                file_name(&item.relative_path),
                entries.len(),
                ecosystem
            ),
            &item.relative_path,
            None,
            1.0,
            "dependency.lockfile",
            &item.fingerprint,
        ));
    }
    resolutions
}

fn parse_lockfile(kind: ManifestKind, text: &str) -> Result<Vec<LockEntry>, String> {
    match kind {
        ManifestKind::NpmLock => {
            let value: JsonValue = serde_json::from_str(text)
                .map_err(|_| "invalid or truncated lockfile".to_string())?;
            let mut entries = Vec::new();
            if let Some(packages) = value.get("packages").and_then(JsonValue::as_object) {
                for (key, meta) in packages {
                    if key.is_empty() {
                        continue;
                    }
                    let Some(name) = npm_package_name(key) else {
                        continue;
                    };
                    let Some(version) = meta.get("version").and_then(JsonValue::as_str) else {
                        continue;
                    };
                    if entries.len() >= MAX_LOCK_ENTRIES_PER_FILE {
                        break;
                    }
                    entries.push(LockEntry {
                        name,
                        version: version.to_string(),
                    });
                }
            } else if let Some(dependencies) =
                value.get("dependencies").and_then(JsonValue::as_object)
            {
                for (name, meta) in dependencies {
                    let Some(version) = meta.get("version").and_then(JsonValue::as_str) else {
                        continue;
                    };
                    if entries.len() >= MAX_LOCK_ENTRIES_PER_FILE {
                        break;
                    }
                    entries.push(LockEntry {
                        name: name.clone(),
                        version: version.to_string(),
                    });
                }
            }
            Ok(entries)
        }
        ManifestKind::CargoLock => {
            let value: TomlValue = text
                .parse()
                .map_err(|_| "invalid or truncated lockfile".to_string())?;
            let mut entries = Vec::new();
            let Some(packages) = value.get("package").and_then(TomlValue::as_array) else {
                return Ok(entries);
            };
            for package in packages {
                let Some(name) = package.get("name").and_then(TomlValue::as_str) else {
                    continue;
                };
                let Some(version) = package.get("version").and_then(TomlValue::as_str) else {
                    continue;
                };
                if entries.len() >= MAX_LOCK_ENTRIES_PER_FILE {
                    break;
                }
                entries.push(LockEntry {
                    name: name.to_string(),
                    version: version.to_string(),
                });
            }
            Ok(entries)
        }
        _ => Ok(Vec::new()),
    }
}

fn npm_package_name(key: &str) -> Option<String> {
    let trimmed = key.trim_end_matches('/');
    let tail = trimmed.rsplit("node_modules/").next()?;
    if tail.is_empty() {
        return None;
    }
    Some(tail.to_string())
}

fn lockfile_path(facts: &[FileFacts], ecosystem: &str) -> Option<String> {
    facts
        .iter()
        .find(|item| {
            item.manifest
                .is_some_and(|kind| kind.is_lockfile() && kind.ecosystem() == ecosystem)
        })
        .map(|item| item.relative_path.clone())
}

fn loose_pin_findings(entries: &[Dependency], evidence: &mut Vec<Evidence>) -> Vec<Finding> {
    let loose: Vec<&Dependency> = entries
        .iter()
        .filter(|item| item.direct && is_loose(&item.version_req))
        .collect();
    if loose.is_empty() {
        return Vec::new();
    }
    let mut ids = Vec::new();
    let mut names = Vec::new();
    for item in loose.iter().take(MAX_ISSUE_EVIDENCE) {
        ids.push(push_dependency_evidence(
            evidence,
            item,
            format!(
                "Dependency {} is declared as \"{}\" in {}.",
                item.name,
                display_requirement(&item.version_req),
                file_name(&item.manifest_path)
            ),
        ));
        names.push(item.name.as_str());
    }
    // Lockfiles usually pin the resolved versions; an open range is a
    // reproducibility note, not a security issue.
    let severity = Severity::Low;
    let mut description = format!(
        "{} declarations use an empty, wildcard, or open-ended version range (for example {}).",
        loose.len(),
        names.join(", ")
    );
    if loose.len() > MAX_ISSUE_EVIDENCE {
        description.push_str(" Additional declarations are not listed.");
    }
    vec![claim(
        "Unpinned dependency declarations",
        description,
        ClaimType::ObservedFact,
        0.95,
        severity,
        "Pin runtime dependencies to a reviewed range so installs are reproducible.",
        ids,
        "dependency.loose-pin",
    )]
    .into_iter()
    .flatten()
    .collect()
}

fn duplicate_findings(entries: &[Dependency], evidence: &mut Vec<Evidence>) -> Vec<Finding> {
    let mut groups: BTreeMap<(String, String), Vec<&Dependency>> = BTreeMap::new();
    for item in entries.iter().filter(|item| item.direct) {
        groups
            .entry((item.ecosystem.clone(), item.name.clone()))
            .or_default()
            .push(item);
    }

    let mut duplicated = Vec::new();
    for ((_, name), items) in groups {
        if items.len() < 2 {
            continue;
        }
        let paths: HashSet<&str> = items
            .iter()
            .map(|item| item.manifest_path.as_str())
            .collect();
        let scopes: HashSet<&str> = items.iter().map(|item| item.scope.as_str()).collect();
        if paths.len() < 2 && scopes.len() < 2 {
            continue;
        }
        duplicated.push((name, items));
    }
    if duplicated.is_empty() {
        return Vec::new();
    }

    let mut ids = Vec::new();
    let mut details = Vec::new();
    for (name, items) in duplicated.iter().take(10) {
        details.push(format!(
            "{} in {}",
            name,
            items
                .iter()
                .map(|item| format!("{} ({})", item.manifest_path, item.scope))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        for item in items.iter().take(2) {
            if ids.len() >= MAX_ISSUE_EVIDENCE {
                break;
            }
            ids.push(push_dependency_evidence(
                evidence,
                item,
                format!(
                    "Dependency {} is declared more than once ({} scope in {}).",
                    item.name,
                    item.scope,
                    file_name(&item.manifest_path)
                ),
            ));
        }
    }

    vec![claim(
        "Duplicated dependency declarations",
        format!(
            "{} packages are declared in more than one place: {}.",
            duplicated.len(),
            details.join("; ")
        ),
        ClaimType::ObservedFact,
        0.95,
        Severity::Low,
        "Declare each package once per manifest, or centralise shared versions in a workspace.",
        ids,
        "dependency.duplicate",
    )]
    .into_iter()
    .flatten()
    .collect()
}

fn unused_npm_findings(
    facts: &[FileFacts],
    entries: &[Dependency],
    evidence: &mut Vec<Evidence>,
) -> Vec<Finding> {
    let code: Vec<&FileFacts> = facts.iter().filter(|item| item.is_code()).collect();
    // An unused claim is only meaningful when every code file was read in full
    // and imports were actually extracted.
    if code.is_empty() || code.iter().any(|item| item.text_truncated) {
        return Vec::new();
    }
    let has_javascript = code
        .iter()
        .any(|item| matches!(item.language, Some("TypeScript" | "JavaScript")));
    if !has_javascript {
        return Vec::new();
    }
    let imports: HashSet<&str> = code
        .iter()
        .flat_map(|item| item.imports.iter().map(String::as_str))
        .collect();

    let mut candidates = Vec::new();
    for item in entries
        .iter()
        .filter(|item| item.direct && item.ecosystem == "npm" && item.scope == "runtime")
    {
        if is_implicitly_used(&item.name) {
            continue;
        }
        let used = imports.iter().any(|specifier| {
            *specifier == item.name
                || specifier
                    .strip_prefix(item.name.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        });
        if !used {
            candidates.push(item);
        }
    }
    if candidates.is_empty() {
        return Vec::new();
    }

    let mut ids = Vec::new();
    for item in candidates.iter().take(MAX_UNUSED_REPORTS) {
        ids.push(push_dependency_evidence(
            evidence,
            item,
            format!(
                "No analyzed file imports {}; it is declared in {}.",
                item.name,
                file_name(&item.manifest_path)
            ),
        ));
    }
    let names = candidates
        .iter()
        .take(MAX_UNUSED_REPORTS)
        .map(|item| item.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");

    vec![claim(
        "Possibly unused npm dependencies",
        format!(
            "{} runtime declarations were never imported by an analyzed file: {}. The package may be used by build scripts, configuration, or dynamic imports that static analysis cannot see.",
            candidates.len(),
            names
        ),
        ClaimType::Hypothesis,
        0.45,
        Severity::Low,
        "Confirm usage in scripts and dynamic imports before removing a declaration.",
        ids,
        "dependency.possibly-unused",
    )]
    .into_iter()
    .flatten()
    .collect()
}

/// Packages a framework, compiler or tool loads without an `import` in source:
/// `next` runs from package scripts, `react-dom` is used by Next.js itself,
/// type packages and linters are read by tooling.
fn is_implicitly_used(name: &str) -> bool {
    matches!(
        name,
        "next"
            | "react"
            | "react-dom"
            | "typescript"
            | "prettier"
            | "tailwindcss"
            | "postcss"
            | "autoprefixer"
            | "vite"
            | "vitest"
            | "jest"
            | "ts-node"
            | "nodemon"
            | "sharp"
    ) || name.starts_with("@types/")
        || name.starts_with("eslint")
        || name.starts_with("@vitejs/")
        || name.starts_with("@tailwindcss/")
}

fn push_dependency_evidence(
    evidence: &mut Vec<Evidence>,
    item: &Dependency,
    observation: String,
) -> Uuid {
    let row = evidence_row(
        "dependency",
        observation,
        &item.manifest_path,
        item.line_start,
        0.9,
        "dependency.declaration",
        &format!("dependency:{}:{}", item.ecosystem, item.name),
    );
    let id = row.id;
    evidence.push(row);
    id
}

fn is_loose(requirement: &str) -> bool {
    let trimmed = requirement.trim();
    trimmed.is_empty()
        || trimmed == "*"
        || trimmed.eq_ignore_ascii_case("latest")
        || trimmed.starts_with(">=")
        || trimmed.contains('*')
        || trimmed.ends_with(".x")
        || trimmed.ends_with(".X")
}

fn display_requirement(requirement: &str) -> &str {
    if requirement.trim().is_empty() {
        "(any version)"
    } else {
        requirement
    }
}

fn split_requirement(specification: &str) -> (String, String) {
    let trimmed = specification.trim();
    if let Some((name, rest)) = trimmed.split_once(" @ ") {
        return (name.trim().to_string(), format!("@ {}", rest.trim()));
    }
    let name_end = trimmed
        .find(['<', '>', '=', '!', '~', '[', ';', ' '])
        .unwrap_or(trimmed.len());
    let name = trimmed[..name_end].trim().to_string();
    let requirement = trimmed[name_end..].trim().to_string();
    (name, requirement)
}

fn first_quoted(line: &str) -> Option<(String, String)> {
    let start = line.find(['"', '\''])?;
    let quote = line.as_bytes()[start] as char;
    let rest = &line[start + 1..];
    let end = rest.find(quote)?;
    Some((rest[..end].to_string(), rest[end + 1..].to_string()))
}

fn json_section_line(text: &str, section: &str, name: &str) -> Option<u32> {
    let lines: Vec<&str> = text.lines().collect();
    let header = format!("\"{section}\"");
    let start = lines
        .iter()
        .position(|line| line.trim_start().starts_with(&header))?;
    let base_indent = indent_of(lines[start]);
    let needle = format!("\"{name}\"");
    for (index, line) in lines.iter().enumerate().skip(start + 1) {
        if line.trim().is_empty() {
            continue;
        }
        if indent_of(line) <= base_indent {
            break;
        }
        if line.contains(&needle) {
            return Some(index as u32 + 1);
        }
    }
    None
}

fn toml_section_line(text: &str, section: &str, name: &str) -> Option<u32> {
    let header = format!("[{section}]");
    let mut active = false;
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            active = trimmed == header;
            continue;
        }
        if !active || trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let key = trimmed.split('=').next().unwrap_or("").trim();
        if key == name || key == format!("\"{name}\"") {
            return Some(index as u32 + 1);
        }
    }
    None
}

fn toml_any_line(text: &str, name: &str) -> Option<u32> {
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        let key = trimmed.split('=').next().unwrap_or("").trim();
        if key == name || key == format!("\"{name}\"") || key == format!("{name}.workspace") {
            return Some(index as u32 + 1);
        }
        if trimmed.starts_with(&format!("\"{name}\"")) || trimmed.starts_with(&format!("'{name}'"))
        {
            return Some(index as u32 + 1);
        }
    }
    None
}

fn toml_path<'a>(value: &'a TomlValue, path: &str) -> Option<&'a TomlValue> {
    let mut current = value;
    for segment in path.split('.') {
        current = current.get(segment)?;
    }
    Some(current)
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detectors::facts::test_support::facts_for;
    use crate::detectors::{FactKind, ManifestKind};

    fn manifest_facts(path: &str, kind: ManifestKind, text: &str) -> FileFacts {
        let mut facts = facts_for(path, FactKind::Manifest, None, 10);
        facts.manifest = Some(kind);
        facts.manifest_text = Some(text.to_string());
        facts
    }

    #[test]
    fn dependency_urls_never_keep_their_credentials() {
        let npm = manifest_facts(
            "package.json",
            ManifestKind::Npm,
            r#"{"dependencies": {
  "private-lib": "git+https://x-access-token:s3cr3tvalue@github.com/o/r.git",
  "token-lib": "git+https://ghp_abcdefghijklmnopqrstuvwxyz0123456789@github.com/o/t.git",
  "react": "^19.0.0"
}}"#,
        );
        let pyproject = manifest_facts(
            "pyproject.toml",
            ManifestKind::PyProject,
            "[project]\nname = \"demo\"\ndependencies = [\"lib @ git+https://user:tok3n@example.com/lib.git\"]\n",
        );
        let (evidence, findings, deps) = inventory(&[npm, pyproject]);

        let mut all_text: Vec<String> = Vec::new();
        for item in &deps {
            all_text.push(item.name.clone());
            all_text.push(item.version_req.clone());
            all_text.extend(item.resolved_version.clone());
        }
        all_text.extend(evidence.iter().map(|item| item.observation.clone()));
        all_text.extend(findings.iter().map(|item| item.description.clone()));
        for text in &all_text {
            for secret in ["s3cr3tvalue", "ghp_abcdefghij", "tok3n", "x-access-token:"] {
                assert!(!text.contains(secret), "{text} leaks {secret}");
            }
            assert!(!dependency_text_is_sensitive(text), "{text}");
        }
        let private = deps.iter().find(|item| item.name == "private-lib").unwrap();
        assert!(
            private
                .version_req
                .contains("[REDACTED]@github.com/o/r.git")
                || private.version_req == "[REDACTED]"
        );
        let lib = deps.iter().find(|item| item.name == "lib").unwrap();
        assert!(lib.version_req.contains("[REDACTED]"));
        let react = deps.iter().find(|item| item.name == "react").unwrap();
        assert_eq!(react.version_req, "^19.0.0");
    }

    #[test]
    fn npm_manifest_is_parsed_with_scopes_and_lines() {
        let text = r#"{
  "name": "demo",
  "dependencies": {
    "react": "^19.0.0"
  },
  "devDependencies": {
    "vitest": "^3.0.0"
  }
}"#;
        let deps = parse_manifest(ManifestKind::Npm, text).unwrap();
        assert_eq!(deps.len(), 2);
        let react = deps.iter().find(|item| item.name == "react").unwrap();
        assert_eq!(react.scope, "runtime");
        assert_eq!(react.line, Some(4));
        let vitest = deps.iter().find(|item| item.name == "vitest").unwrap();
        assert_eq!(vitest.scope, "dev");
        assert_eq!(vitest.line, Some(7));
    }

    #[test]
    fn cargo_tables_and_inline_tables_are_parsed() {
        let text = r#"[package]
name = "demo"

[dependencies]
serde = { version = "1", features = ["derive"] }
walkdir = "2"

[dev-dependencies]
tempfile = "3"
"#;
        let deps = parse_manifest(ManifestKind::Cargo, text).unwrap();
        assert_eq!(deps.len(), 3);
        let serde = deps.iter().find(|item| item.name == "serde").unwrap();
        assert_eq!(serde.version_req, "1");
        assert_eq!(serde.line, Some(5));
        assert_eq!(
            deps.iter()
                .find(|item| item.name == "tempfile")
                .unwrap()
                .scope,
            "dev"
        );
    }

    #[test]
    fn requirements_ignore_flags_and_comments() {
        let text = "# runtime\n-r other.txt\nflask>=3.0\nrequests==2.32.0  # pinned\n";
        let deps = parse_requirements(text).unwrap();
        assert_eq!(deps.len(), 2);
        assert_eq!(deps[0].name, "flask");
        assert_eq!(deps[0].line, Some(3));
        assert_eq!(deps[1].version_req, "==2.32.0");
    }

    #[test]
    fn go_mod_block_and_indirect_entries_are_distinguished() {
        let text = "module demo\n\nrequire (\n\tgithub.com/a/b v1.2.3\n\tgithub.com/c/d v0.4.0 // indirect\n)\n";
        let deps = parse_go_mod(text).unwrap();
        assert_eq!(deps.len(), 2);
        assert_eq!(deps[0].scope, "runtime");
        assert_eq!(deps[1].scope, "indirect");
    }

    #[test]
    fn gemfile_groups_mark_development_only_gems() {
        let text = "source \"https://rubygems.org\"\ngem \"rails\", \"~> 7.1\"\ngroup :development, :test do\n  gem \"rspec\", \"~> 3.13\"\nend\n";
        let deps = parse_gemfile(text).unwrap();
        assert_eq!(deps.len(), 2);
        assert_eq!(deps[0].scope, "runtime");
        assert_eq!(deps[1].scope, "dev");
    }

    #[test]
    fn loose_requirements_are_recognised() {
        assert!(is_loose(""));
        assert!(is_loose("*"));
        assert!(is_loose("latest"));
        assert!(is_loose(">=1.0"));
        assert!(is_loose("1.x"));
        assert!(!is_loose("^1.2.3"));
        assert!(!is_loose("==2.0.0"));
    }

    #[test]
    fn duplicate_declarations_across_manifests_are_reported() {
        let facts = vec![
            manifest_facts(
                "package.json",
                ManifestKind::Npm,
                r#"{"dependencies": {"react": "^19.0.0"}}"#,
            ),
            manifest_facts(
                "web/package.json",
                ManifestKind::Npm,
                r#"{"dependencies": {"react": "^18.0.0"}}"#,
            ),
        ];
        let (_, findings, entries) = inventory(&facts);
        assert_eq!(entries.len(), 2);
        assert!(findings
            .iter()
            .any(|finding| finding.rule_id == "dependency.duplicate"));
    }

    #[test]
    fn lockfile_resolution_marks_indirect_packages() {
        let facts = vec![
            manifest_facts(
                "package.json",
                ManifestKind::Npm,
                r#"{"dependencies": {"react": "^19.0.0"}}"#,
            ),
            manifest_facts(
                "package-lock.json",
                ManifestKind::NpmLock,
                r#"{"packages": {"": {"name": "demo"}, "node_modules/react": {"version": "19.0.0"}, "node_modules/scheduler": {"version": "0.25.0"}}}"#,
            ),
        ];
        let (_, _, entries) = inventory(&facts);
        let react = entries.iter().find(|item| item.name == "react").unwrap();
        assert_eq!(react.resolved_version.as_deref(), Some("19.0.0"));
        let scheduler = entries
            .iter()
            .find(|item| item.name == "scheduler")
            .unwrap();
        assert!(!scheduler.direct);
        assert_eq!(scheduler.scope, "indirect");
    }

    #[test]
    fn generated_manifests_contribute_no_dependencies() {
        let mut facts = manifest_facts(
            "vendor/package.json",
            ManifestKind::Npm,
            r#"{"dependencies": {"react": "^19.0.0"}}"#,
        );
        facts.generated = true;
        let (evidence, findings, entries) = inventory(&[facts]);
        assert!(entries.is_empty());
        assert!(evidence.is_empty());
        assert!(findings.is_empty());
    }

    #[test]
    fn generated_lockfiles_do_not_resolve_versions() {
        let mut facts = manifest_facts(
            "Cargo.lock",
            ManifestKind::CargoLock,
            "[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n",
        );
        facts.generated = true;
        let mut evidence = Vec::new();
        let resolutions = collect_resolutions(&[facts], &mut evidence);
        assert!(resolutions.is_empty());
        assert!(evidence.is_empty());
    }

    #[test]
    fn implicit_packages_are_not_reported_unused_and_open_ranges_are_low() {
        let text = r#"{
  "dependencies": {
    "next": "14.2.3",
    "react": "18.3.1",
    "react-dom": "18.3.1",
    "zod": "*"
  },
  "devDependencies": { "@types/node": "^20", "eslint-config-next": "14" }
}"#;
        let manifest = manifest_facts("package.json", ManifestKind::Npm, text);
        let mut page = facts_for("app/page.tsx", FactKind::Code, Some("TypeScript"), 5);
        page.imports = vec!["next/link".to_string()];
        let (evidence, findings, _) = inventory(&[manifest, page]);
        let unused = findings
            .iter()
            .find(|finding| finding.rule_id == "dependency.possibly-unused")
            .expect("zod is unused");
        assert!(unused.description.contains("1 runtime declarations"));
        assert!(evidence
            .iter()
            .all(|row| !row.observation.contains("imports react")));
        let loose = findings
            .iter()
            .find(|finding| finding.rule_id == "dependency.loose-pin")
            .expect("zod is unpinned");
        assert_eq!(loose.severity, Severity::Low);
    }

    #[test]
    fn requirements_named_for_development_are_dev_scope() {
        let text = "pytest==8.2.0\nruff\n";
        for (path, scope) in [
            ("requirements-dev.txt", "dev"),
            ("requirements/test.txt", "dev"),
            ("requirements.txt", "runtime"),
            ("requirements-latest.txt", "runtime"),
        ] {
            let facts = manifest_facts(path, ManifestKind::PythonRequirements, text);
            let (_, _, deps) = inventory(&[facts]);
            assert!(deps.iter().all(|dep| dep.scope == scope), "{path}");
        }
    }
}
