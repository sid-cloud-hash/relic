//! Bounded per-file measurements shared by the Phase 2 analysis pass.
//!
//! Facts are derived from the same single bounded text read the detectors use,
//! so analysis adds no filesystem traffic. Every measurement that only saw a
//! prefix of a file is flagged with `text_truncated`, and the analysis layer is
//! expected to describe such numbers as lower bounds.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use regex::Regex;

use super::{
    extension_lower, file_fingerprint, file_name_lower, is_conventional_entrypoint,
    is_env_file_name, language_for_extension, DetectorContext, FileKind, MAX_DETECTOR_READ_BYTES,
};

/// Consecutive normalized code lines that count as one duplication window.
const DUPLICATION_WINDOW_LINES: usize = 12;

/// Shortest normalized window worth hashing. Prevents trivial matches such as
/// a run of closing braces from being reported as duplication.
const MIN_WINDOW_CHARS: usize = 80;

/// Per-file cap on retained windows. A very large file contributes a bounded
/// amount to the duplication index.
const MAX_WINDOWS_PER_FILE: usize = 400;

/// Per-file cap on retained import specifiers.
const MAX_IMPORTS_PER_FILE: usize = 200;

/// Per-file cap on retained handler and risk pattern hits.
const MAX_LINE_HITS_PER_FILE: usize = 20;

/// Every measurement is taken from a text read capped at this size, so a
/// larger file yields lower bounds rather than totals.
const TEXT_READ_BYTES: u64 = MAX_DETECTOR_READ_BYTES;

mod lines;
mod risks;

pub(crate) use risks::{
    CORS_CREDENTIALS_LABEL, CORS_LABEL, DEBUG_LABEL, DESERIALIZATION_LABEL, EVAL_LABEL,
    PUBLIC_SECRET_LABEL, SHELL_LABEL, SQL_LABEL,
};

use lines::{
    api_label, comment_style, decision_points, extract_imports, is_comment_only, normalize_line,
    push_hit, window_hashes, CommentStyle,
};
use risks::{risk_label, risk_regex, split_code, RiskPattern};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FactKind {
    Code,
    Test,
    Manifest,
    Lockfile,
    Documentation,
    Config,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ManifestKind {
    Npm,
    Cargo,
    PythonRequirements,
    PyProject,
    GoMod,
    Composer,
    Gemfile,
    NpmLock,
    CargoLock,
}

impl ManifestKind {
    pub(crate) fn ecosystem(self) -> &'static str {
        match self {
            ManifestKind::Npm | ManifestKind::NpmLock => "npm",
            ManifestKind::Cargo | ManifestKind::CargoLock => "cargo",
            ManifestKind::PythonRequirements | ManifestKind::PyProject => "python",
            ManifestKind::GoMod => "go",
            ManifestKind::Composer => "php",
            ManifestKind::Gemfile => "ruby",
        }
    }

    pub(crate) fn is_lockfile(self) -> bool {
        matches!(self, ManifestKind::NpmLock | ManifestKind::CargoLock)
    }
}

/// A pattern match kept for the report: the line number and a fixed label.
/// The matched source text is never retained or persisted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LineHit {
    pub line: u32,
    pub label: &'static str,
}

#[derive(Debug, Clone)]
pub(crate) struct FileFacts {
    pub relative_path: String,
    pub kind: FactKind,
    pub language: Option<&'static str>,
    pub size_bytes: u64,
    pub physical_lines: u32,
    pub logical_lines: u32,
    pub comment_lines: u32,
    pub decision_points: u32,
    pub imports: Vec<String>,
    pub api_declarations: Vec<LineHit>,
    pub risk_hits: Vec<LineHit>,
    pub window_hashes: Vec<(u64, u32)>,
    pub text_truncated: bool,
    pub generated: bool,
    pub fingerprint: String,
    pub manifest: Option<ManifestKind>,
    pub manifest_text: Option<String>,
    /// Bounded text of a `.gitignore`, kept so the analysis can tell whether
    /// an environment file would be committed.
    pub ignore_text: Option<String>,
}

impl FileFacts {
    pub(crate) fn is_code(&self) -> bool {
        matches!(self.kind, FactKind::Code | FactKind::Test)
    }

    pub(crate) fn is_entry_point(&self) -> bool {
        self.is_code() && is_conventional_entrypoint(&self.relative_path)
    }
}

pub(super) fn collect(context: &DetectorContext<'_>) -> FileFacts {
    let file = context.file;
    let name = file_name_lower(file);
    let manifest = manifest_kind(&name, context.kind);
    let text = context.text();
    let text_truncated = file.size_bytes > TEXT_READ_BYTES;
    let generated = is_generated_path(&file.relative_path) || text.is_some_and(declares_generated);

    let kind = match manifest {
        Some(kind) if kind.is_lockfile() => FactKind::Lockfile,
        Some(_) => FactKind::Manifest,
        None => fact_kind(context.kind, &name),
    };

    let mut facts = FileFacts {
        relative_path: file.relative_path.clone(),
        kind,
        language: extension_lower(file)
            .as_deref()
            .and_then(language_for_extension),
        size_bytes: file.size_bytes,
        physical_lines: 0,
        logical_lines: 0,
        comment_lines: 0,
        decision_points: 0,
        imports: Vec::new(),
        api_declarations: Vec::new(),
        risk_hits: Vec::new(),
        window_hashes: Vec::new(),
        text_truncated,
        generated,
        fingerprint: file_fingerprint(file),
        manifest,
        manifest_text: manifest.and_then(|_| text.map(str::to_string)),
        ignore_text: (name == ".gitignore")
            .then(|| text.map(str::to_string))
            .flatten(),
    };

    let Some(text) = text else {
        return facts;
    };

    let env_file = facts.kind == FactKind::Config && is_env_file_name(&name);
    let comment_style = comment_style(&name, facts.language);
    let mut cors_credentials = false;
    // Rust keeps unit tests in a trailing `#[cfg(test)]` module; risk patterns
    // there are test inputs, like those in a separate test file.
    let mut in_rust_tests = false;
    let mut normalized = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        facts.physical_lines = facts.physical_lines.saturating_add(1);
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if is_comment_only(line, comment_style) {
            facts.comment_lines = facts.comment_lines.saturating_add(1);
            continue;
        }
        facts.logical_lines = facts.logical_lines.saturating_add(1);
        if facts.is_code() {
            let line_number = index as u32 + 1;
            facts.decision_points = facts.decision_points.saturating_add(decision_points(line));
            normalized.push((line_number, normalize_line(line)));
            if let Some(label) = api_label(line) {
                push_hit(&mut facts.api_declarations, line_number, label);
            }
            in_rust_tests |= facts.language == Some("Rust") && line == "#[cfg(test)]";
            let (code, masked) = split_code(line, comment_style);
            if in_rust_tests {
                continue;
            }
            if let Some(label) = risk_label(&code, &masked) {
                push_hit(&mut facts.risk_hits, line_number, label);
            }
            cors_credentials |= risk_regex(RiskPattern::CorsCredentials).is_match(&code);
        } else if env_file
            && !line.starts_with('#')
            && risk_regex(RiskPattern::PublicEnvAssignment).is_match(line)
        {
            push_hit(&mut facts.risk_hits, index as u32 + 1, PUBLIC_SECRET_LABEL);
        }
    }
    if cors_credentials {
        for hit in &mut facts.risk_hits {
            if hit.label == CORS_LABEL {
                hit.label = CORS_CREDENTIALS_LABEL;
            }
        }
    }

    if facts.is_code() {
        facts.window_hashes = window_hashes(&normalized);
    }
    if matches!(manifest, Some(ManifestKind::Npm | ManifestKind::Cargo))
        || matches!(
            facts.language,
            Some("TypeScript" | "JavaScript" | "Rust" | "Python")
        )
    {
        facts.imports = extract_imports(text, facts.language);
    }

    facts
}

fn fact_kind(kind: FileKind, name: &str) -> FactKind {
    if is_config_name(name) {
        return FactKind::Config;
    }
    match kind {
        FileKind::Code => FactKind::Code,
        FileKind::Test => FactKind::Test,
        FileKind::Manifest => FactKind::Manifest,
        FileKind::Documentation => FactKind::Documentation,
        _ => FactKind::Other,
    }
}

fn manifest_kind(name: &str, kind: FileKind) -> Option<ManifestKind> {
    let known = match name {
        "package.json" => Some(ManifestKind::Npm),
        "cargo.toml" => Some(ManifestKind::Cargo),
        "pyproject.toml" => Some(ManifestKind::PyProject),
        "go.mod" => Some(ManifestKind::GoMod),
        "composer.json" => Some(ManifestKind::Composer),
        "gemfile" => Some(ManifestKind::Gemfile),
        "package-lock.json" | "npm-shrinkwrap.json" => Some(ManifestKind::NpmLock),
        "cargo.lock" => Some(ManifestKind::CargoLock),
        _ if name.starts_with("requirements") && name.ends_with(".txt") => {
            Some(ManifestKind::PythonRequirements)
        }
        _ => None,
    };
    known.filter(|_| kind != FileKind::Binary)
}

fn is_config_name(name: &str) -> bool {
    name.starts_with(".env")
        || matches!(
            name,
            "dockerfile"
                | "docker-compose.yml"
                | "docker-compose.yaml"
                | "tsconfig.json"
                | "tauri.conf.json"
                | "nginx.conf"
                | ".eslintrc"
                | ".eslintrc.js"
                | ".eslintrc.cjs"
                | ".eslintrc.json"
                | "eslint.config.js"
                | ".prettierrc"
                | ".prettierrc.json"
                | ".gitignore"
                | ".dockerignore"
                | "makefile"
                | "cmakelists.txt"
                | "gradle.build"
                | "build.gradle"
                | "build.gradle.kts"
                | "pom.xml"
        )
        || name.starts_with("dockerfile.")
        || name.starts_with("vite.config.")
        || name.starts_with("webpack.config.")
        || name.starts_with("rollup.config.")
        || name.starts_with("next.config.")
        || name.starts_with("vitest.config.")
}

fn is_generated_path(relative_path: &str) -> bool {
    let lower = relative_path.to_ascii_lowercase();
    let segments = lower.split('/');
    let generated_dir = segments.clone().any(|segment| {
        matches!(
            segment,
            "node_modules"
                | "vendor"
                | "dist"
                | "build"
                | "out"
                | "target"
                | "coverage"
                | ".next"
                | "generated"
                | "__generated__"
        )
    });
    generated_dir
        || lower.ends_with(".min.js")
        || lower.ends_with(".min.css")
        || lower.ends_with(".bundle.js")
        || lower.ends_with(".pb.go")
        || lower.ends_with(".g.dart")
        || lower.ends_with(".designer.cs")
        || lower.ends_with("_pb2.py")
}

fn declares_generated(text: &str) -> bool {
    text.lines().take(5).any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.contains("@generated") || lower.contains("do not edit")
    })
}

#[cfg(test)]
pub(crate) mod test_support;

#[cfg(test)]
mod tests;
