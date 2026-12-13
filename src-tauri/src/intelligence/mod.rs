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

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::detectors::{FactKind, FileFacts};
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

/// Path that project-wide summary rows point at: the first manifest, then the
/// first code file, never an environment or Docker file. "." is the root.
pub(crate) fn summary_anchor(facts: &[FileFacts]) -> String {
    [FactKind::Manifest, FactKind::Code]
        .iter()
        .find_map(|kind| {
            facts
                .iter()
                .find(|item| item.kind == *kind && !item.generated)
        })
        .map(|item| item.relative_path.clone())
        .unwrap_or_else(|| ".".to_string())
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

/// Path aliases that conventionally point at the project's own source root
/// (`@/` in Next.js and Vite templates, `~/` in Nuxt and Remix, `#/` in
/// Node subpath imports).
const ALIAS_PREFIXES: &[&str] = &["@/", "~/", "#/"];

pub(crate) fn is_internal_specifier(specifier: &str) -> bool {
    specifier.starts_with('.')
        || specifier.starts_with("crate::")
        || specifier.starts_with("self::")
        || ALIAS_PREFIXES
            .iter()
            .any(|prefix| specifier.starts_with(prefix))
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

/// Maps import specifiers to analyzed code files. Only files that were
/// actually analyzed can be targets, so an alias guess that matches nothing
/// is simply ignored.
pub(crate) struct ModuleIndex {
    lookup: HashMap<String, usize>,
}

impl ModuleIndex {
    pub(crate) fn new(facts: &[FileFacts]) -> Self {
        let mut lookup = HashMap::new();
        for (index, item) in facts.iter().enumerate() {
            if !item.is_code() || item.generated {
                continue;
            }
            for key in module_keys(&item.relative_path) {
                lookup.entry(key).or_insert(index);
            }
        }
        Self { lookup }
    }

    /// Index of the analyzed file `specifier` refers to when imported from
    /// `importer`, if any.
    pub(crate) fn resolve(&self, importer: &FileFacts, specifier: &str) -> Option<usize> {
        import_candidates(importer, specifier)
            .iter()
            .find_map(|candidate| self.lookup.get(&normalize_key(candidate)).copied())
    }
}

fn import_candidates(importer: &FileFacts, specifier: &str) -> Vec<String> {
    let python = importer.language == Some("Python");
    if python && specifier.starts_with('.') {
        // `from ..pkg.mod import x`: one dot is the importer's package.
        let dots = specifier
            .chars()
            .take_while(|character| *character == '.')
            .count();
        let mut parts: Vec<&str> = parent_dir(&importer.relative_path)
            .split('/')
            .filter(|segment| !segment.is_empty())
            .collect();
        for _ in 1..dots {
            parts.pop();
        }
        parts.extend(specifier[dots..].split('.').filter(|part| !part.is_empty()));
        return vec![parts.join("/")];
    }
    if specifier.starts_with('.') {
        return resolve_relative_import(&importer.relative_path, specifier)
            .into_iter()
            .collect();
    }
    let rest = ALIAS_PREFIXES
        .iter()
        .find_map(|prefix| specifier.strip_prefix(prefix))
        .map(str::to_string)
        .or_else(|| {
            // An absolute Python import may name a package of this project.
            (python && !specifier.contains('/')).then(|| specifier.replace('.', "/"))
        });
    let Some(rest) = rest else {
        return Vec::new();
    };
    // The alias root is unknown without reading tsconfig, so try the
    // importer's ancestors and their src/ and app/ folders, innermost first.
    let mut candidates = Vec::new();
    let mut directory = parent_dir(&importer.relative_path);
    loop {
        for base in ["", "src/", "app/"] {
            let prefix = if directory.is_empty() {
                base.to_string()
            } else {
                format!("{directory}/{base}")
            };
            candidates.push(format!("{prefix}{rest}"));
        }
        if directory.is_empty() {
            break;
        }
        directory = parent_dir(directory);
    }
    candidates
}

pub(crate) fn module_keys(relative_path: &str) -> Vec<String> {
    let normalized = normalize_key(relative_path);
    let stem = strip_extension(&normalized);
    let mut keys = vec![stem.clone()];
    for suffix in ["/index", "/mod", "/__init__"] {
        if let Some(directory) = stem.strip_suffix(suffix) {
            keys.push(directory.to_string());
        }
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

    #[test]
    fn file_name_uses_forward_slash_segments() {
        assert_eq!(file_name("src-tauri/src/lib.rs"), "lib.rs");
        assert_eq!(file_name("lib.rs"), "lib.rs");
        assert_eq!(parent_dir("src-tauri/src/lib.rs"), "src-tauri/src");
        assert_eq!(parent_dir("lib.rs"), "");
    }

    #[test]
    fn aliases_and_python_packages_resolve_to_analyzed_files() {
        use crate::detectors::facts::test_support::facts_for;
        let page = facts_for("src/app/page.tsx", FactKind::Code, Some("TypeScript"), 5);
        let header = facts_for(
            "src/components/Header.tsx",
            FactKind::Code,
            Some("TypeScript"),
            5,
        );
        let main = facts_for("pyapp/main.py", FactKind::Code, Some("Python"), 5);
        let billing = facts_for(
            "pyapp/services/billing.py",
            FactKind::Code,
            Some("Python"),
            5,
        );
        let package = facts_for(
            "pyapp/services/__init__.py",
            FactKind::Code,
            Some("Python"),
            1,
        );
        let facts = vec![page, header, main, billing, package];
        let index = ModuleIndex::new(&facts);

        assert_eq!(index.resolve(&facts[0], "@/components/Header"), Some(1));
        assert_eq!(index.resolve(&facts[0], "~/components/Header"), Some(1));
        assert_eq!(index.resolve(&facts[0], "@/missing"), None);
        assert_eq!(index.resolve(&facts[0], "react"), None);
        assert_eq!(index.resolve(&facts[2], "pyapp.services.billing"), Some(3));
        assert_eq!(index.resolve(&facts[2], "pyapp.services"), Some(4));
        assert_eq!(index.resolve(&facts[4], ".billing"), Some(3));
        assert_eq!(index.resolve(&facts[2], "os.path"), None);
    }
}
