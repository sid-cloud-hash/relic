//! Dependency hygiene findings: loose pins, duplicates and unused npm packages.

use super::*;

pub(super) fn loose_pin_findings(
    entries: &[Dependency],
    evidence: &mut Vec<Evidence>,
) -> Vec<Finding> {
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

pub(super) fn duplicate_findings(
    entries: &[Dependency],
    evidence: &mut Vec<Evidence>,
) -> Vec<Finding> {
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

pub(super) fn unused_npm_findings(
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
pub(super) fn is_implicitly_used(name: &str) -> bool {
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

pub(super) fn push_dependency_evidence(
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

pub(super) fn is_loose(requirement: &str) -> bool {
    let trimmed = requirement.trim();
    trimmed.is_empty()
        || trimmed == "*"
        || trimmed.eq_ignore_ascii_case("latest")
        || trimmed.starts_with(">=")
        || trimmed.contains('*')
        || trimmed.ends_with(".x")
        || trimmed.ends_with(".X")
}

pub(super) fn display_requirement(requirement: &str) -> &str {
    if requirement.trim().is_empty() {
        "(any version)"
    } else {
        requirement
    }
}
