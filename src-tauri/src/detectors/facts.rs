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
    language_for_extension, DetectorContext, FileKind, MAX_DETECTOR_READ_BYTES,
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
    };

    let Some(text) = text else {
        return facts;
    };

    let comment_style = comment_style(&name, facts.language);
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
            if let Some(label) = risk_label(line) {
                push_hit(&mut facts.risk_hits, line_number, label);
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum CommentStyle {
    Slash,
    Hash,
    Dash,
    Markup,
    None,
}

fn comment_style(name: &str, language: Option<&str>) -> CommentStyle {
    if name.ends_with(".html") || name.ends_with(".htm") || name.ends_with(".md") {
        return CommentStyle::Markup;
    }
    match language {
        Some("Python" | "Ruby" | "Shell" | "Perl" | "R" | "Elixir" | "PowerShell") => {
            CommentStyle::Hash
        }
        Some("SQL" | "Lua" | "Haskell") => CommentStyle::Dash,
        Some(_) => CommentStyle::Slash,
        None => CommentStyle::None,
    }
}

fn is_comment_only(line: &str, style: CommentStyle) -> bool {
    match style {
        CommentStyle::Slash => {
            line.starts_with("//") || line.starts_with("/*") || line.starts_with('*')
        }
        CommentStyle::Hash => line.starts_with('#'),
        CommentStyle::Dash => line.starts_with("--"),
        CommentStyle::Markup => line.starts_with("<!--"),
        CommentStyle::None => false,
    }
}

fn decision_points(line: &str) -> u32 {
    let else_if = keyword_regex("else\\s+if").find_iter(line).count() as u32;
    let mut count = else_if;
    for keyword in ["if", "for", "while", "case", "catch", "match"] {
        let found = keyword_regex(keyword).find_iter(line).count() as u32;
        // "else if" is counted once, by its own pattern.
        count += if keyword == "if" {
            found.saturating_sub(else_if)
        } else {
            found
        };
    }
    count + line.matches("&&").count() as u32 + line.matches("||").count() as u32
}

fn keyword_regex(pattern: &str) -> &'static Regex {
    // A small fixed set of keyword patterns, compiled once.
    static IF: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static FOR: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static WHILE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static CASE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static CATCH: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static MATCH: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static ELSE_IF: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let slot = match pattern {
        "if" => &IF,
        "for" => &FOR,
        "while" => &WHILE,
        "case" => &CASE,
        "catch" => &CATCH,
        "match" => &MATCH,
        _ => &ELSE_IF,
    };
    slot.get_or_init(|| Regex::new(&format!(r"\b{pattern}\b")).expect("static keyword regex"))
}

fn push_hit(hits: &mut Vec<LineHit>, line: u32, label: &'static str) {
    if hits.len() < MAX_LINE_HITS_PER_FILE {
        hits.push(LineHit { line, label });
    }
}

/// Handler declarations that are specific enough to name in a report. Each
/// match is a declaration site, not proof that the route is reachable.
fn api_label(line: &str) -> Option<&'static str> {
    if line.contains("#[tauri::command]") {
        return Some("Tauri command handler");
    }
    if line.contains("@app.route(") || line.contains("@app.get(") || line.contains("@app.post(") {
        return Some("Python HTTP route");
    }
    if line.contains("@router.get(")
        || line.contains("@router.post(")
        || line.contains("@router.put(")
        || line.contains("@router.delete(")
    {
        return Some("Python HTTP route");
    }
    if line.contains("urlpatterns") {
        return Some("Django URL configuration");
    }
    if line.contains("http.HandleFunc(") || line.contains(".HandleFunc(") {
        return Some("Go HTTP handler");
    }
    if line.contains("Router::new()") || line.contains("axum::routing") {
        return Some("Axum router");
    }
    if line.contains("@GetMapping")
        || line.contains("@PostMapping")
        || line.contains("@PutMapping")
        || line.contains("@DeleteMapping")
        || line.contains("@RestController")
    {
        return Some("Spring HTTP route");
    }
    if line.contains("app.get(")
        || line.contains("app.post(")
        || line.contains("app.put(")
        || line.contains("app.delete(")
        || line.contains("router.get(")
        || line.contains("router.post(")
    {
        return Some("HTTP route declaration");
    }
    None
}

/// Conservative static risk patterns. A match is a review prompt, never a
/// confirmed vulnerability.
fn risk_label(line: &str) -> Option<&'static str> {
    if line.contains("NODE_TLS_REJECT_UNAUTHORIZED") {
        return Some("TLS verification disabled by environment flag");
    }
    if line.contains("rejectUnauthorized: false") || line.contains("rejectUnauthorized:false") {
        return Some("TLS certificate verification disabled");
    }
    if line.contains("verify=False") || line.contains("verify=false") {
        return Some("TLS certificate verification disabled");
    }
    if line.contains("dangerouslySetInnerHTML") {
        return Some("Unescaped HTML injection surface");
    }
    if line.contains("eval(") || line.contains("new Function(") {
        return Some("Dynamic code evaluation");
    }
    if has_insecure_url(line) {
        return Some("Unencrypted http:// endpoint");
    }
    None
}

fn has_insecure_url(line: &str) -> bool {
    let Some(start) = line.find("http://") else {
        return false;
    };
    let rest = &line[start + "http://".len()..];
    let host: String = rest
        .chars()
        .take_while(|character| {
            !matches!(character, '/' | '"' | '\'' | ' ' | ')' | ']' | ',' | ';')
        })
        .collect();
    if host.is_empty() {
        return false;
    }
    const SAFE: &[&str] = &[
        "localhost",
        "127.0.0.1",
        "0.0.0.0",
        "[::1]",
        "w3.org",
        "schema",
        "example.",
        "json-schema.org",
        "apache.org",
        "purl.org",
        "opensource.org",
        "creativecommons.org",
    ];
    !SAFE.iter().any(|allowed| host.contains(allowed))
}

fn normalize_line(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn window_hashes(lines: &[(u32, String)]) -> Vec<(u64, u32)> {
    if lines.len() < DUPLICATION_WINDOW_LINES {
        return Vec::new();
    }
    let mut hashes = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for window in lines.windows(DUPLICATION_WINDOW_LINES) {
        let combined = window
            .iter()
            .map(|(_, line)| line.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if combined.chars().count() < MIN_WINDOW_CHARS {
            continue;
        }
        let mut hasher = DefaultHasher::new();
        combined.hash(&mut hasher);
        let hash = hasher.finish();
        if seen.insert(hash) {
            hashes.push((hash, window[0].0));
            if hashes.len() >= MAX_WINDOWS_PER_FILE {
                break;
            }
        }
    }
    hashes
}

fn extract_imports(text: &str, language: Option<&str>) -> Vec<String> {
    let Some(language) = language else {
        return Vec::new();
    };
    let patterns: &[&str] = match language {
        "TypeScript" | "JavaScript" => &[
            r#"(?:from|import)\s*\(?\s*["']([^"']+)["']"#,
            r#"require\(\s*["']([^"']+)["']\s*\)"#,
        ],
        "Python" => &[r"^\s*from\s+([\w.]+)\s+import", r"^\s*import\s+([\w.]+)"],
        "Rust" => &[
            r"^\s*(?:pub\s+)?use\s+([A-Za-z_][\w]*)",
            r"^\s*mod\s+([\w]+)\s*;",
        ],
        _ => &[],
    };
    let mut imports = Vec::new();
    for pattern in patterns {
        let Ok(regex) = Regex::new(pattern) else {
            continue;
        };
        for capture in regex.captures_iter(text) {
            let Some(value) = capture.get(1) else {
                continue;
            };
            let specifier = value.as_str().to_string();
            if specifier.is_empty() || imports.contains(&specifier) {
                continue;
            }
            imports.push(specifier);
            if imports.len() >= MAX_IMPORTS_PER_FILE {
                return imports;
            }
        }
    }
    imports
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    pub(crate) fn facts_for(
        relative_path: &str,
        kind: FactKind,
        language: Option<&'static str>,
        physical_lines: u32,
    ) -> FileFacts {
        FileFacts {
            relative_path: relative_path.to_string(),
            kind,
            language,
            size_bytes: u64::from(physical_lines) * 20,
            physical_lines,
            logical_lines: physical_lines,
            comment_lines: 0,
            decision_points: 0,
            imports: Vec::new(),
            api_declarations: Vec::new(),
            risk_hits: Vec::new(),
            window_hashes: Vec::new(),
            text_truncated: false,
            generated: is_generated_path(relative_path),
            fingerprint: format!("test:{relative_path}"),
            manifest: None,
            manifest_text: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_points_ignore_words_inside_identifiers() {
        assert_eq!(decision_points("let shift = 1;"), 0);
        assert_eq!(decision_points("if (a && b) {"), 2);
        assert_eq!(decision_points("} else if (ready) {"), 1);
    }

    #[test]
    fn normalized_windows_require_enough_substance() {
        let lines: Vec<(u32, String)> = (0..20)
            .map(|index| (index + 1, format!("let value_{index} = compute({index});")))
            .collect();
        assert!(!window_hashes(&lines).is_empty());
        let trivial: Vec<(u32, String)> =
            (0..20).map(|index| (index + 1, "}".to_string())).collect();
        assert!(window_hashes(&trivial).is_empty());
    }

    #[test]
    fn generated_markers_are_detected() {
        assert!(declares_generated("// @generated by tool\nfn x() {}"));
        assert!(!declares_generated("// normal header\nfn x() {}"));
        assert!(is_generated_path("web/node_modules/pkg/index.js"));
        assert!(!is_generated_path("src/index.ts"));
    }

    #[test]
    fn imports_are_extracted_for_supported_languages() {
        let text = "import { a } from \"./alpha\";\nconst b = require(\"beta\");\n";
        let imports = extract_imports(text, Some("TypeScript"));
        assert_eq!(imports, vec!["./alpha", "beta"]);
    }
}
