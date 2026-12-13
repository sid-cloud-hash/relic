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
    if risk_regex(RiskPattern::PythonRoute).is_match(line) {
        return Some("Python HTTP route");
    }
    if risk_regex(RiskPattern::NextRouteHandler).is_match(line) {
        return Some("Next.js route handler");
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
        || line.contains("app.patch(")
        || line.contains("app.delete(")
        || line.contains("router.get(")
        || line.contains("router.post(")
        || line.contains("router.put(")
        || line.contains("router.patch(")
        || line.contains("router.delete(")
    {
        return Some("HTTP route declaration");
    }
    None
}

pub(crate) const PUBLIC_SECRET_LABEL: &str = "Server secret exposed to the browser";
pub(crate) const SQL_LABEL: &str = "SQL query built from strings";
pub(crate) const SHELL_LABEL: &str = "Shell command built from strings";
pub(crate) const DESERIALIZATION_LABEL: &str = "Unsafe deserialization";
pub(crate) const CORS_LABEL: &str = "CORS allows any origin";
pub(crate) const CORS_CREDENTIALS_LABEL: &str = "CORS allows any origin with credentials";
pub(crate) const DEBUG_LABEL: &str = "Debug mode enabled";
pub(crate) const EVAL_LABEL: &str = "Dynamic code evaluation";

#[derive(Clone, Copy)]
enum RiskPattern {
    PublicEnvName,
    PublicEnvAssignment,
    Sql,
    SafeSqlTag,
    ShellCall,
    ShellString,
    LiteralSystemCall,
    Deserialization,
    Cors,
    CorsCredentials,
    Debug,
    Eval,
    PythonRoute,
    NextRouteHandler,
}

fn risk_regex(pattern: RiskPattern) -> &'static Regex {
    use std::sync::OnceLock;
    static SLOTS: [OnceLock<Regex>; 14] = [const { OnceLock::new() }; 14];
    let source = match pattern {
        // A bare `PUBLIC_` (SvelteKit) only counts behind an env accessor, so
        // constants such as `PUBLIC_SECRET_LABEL` do not match.
        RiskPattern::PublicEnvName => concat!(
            r"\b(?:NEXT_PUBLIC_|VITE_|REACT_APP_|EXPO_PUBLIC_)[A-Z0-9_]*(?:SERVICE_ROLE|SECRET|PRIVATE)",
            r"|\benv\W{1,3}PUBLIC_[A-Z0-9_]*(?:SERVICE_ROLE|SECRET|PRIVATE)"
        ),
        RiskPattern::PublicEnvAssignment => {
            r"^\s*(?:export\s+)?(?:NEXT_PUBLIC_|VITE_|REACT_APP_|EXPO_PUBLIC_|PUBLIC_)[A-Z0-9_]*(?:SERVICE_ROLE|SECRET|PRIVATE)[A-Z0-9_]*\s*="
        }
        RiskPattern::Sql => concat!(
            r"(?i)(?:\b(?:select\b[^;\n]*\bfrom|insert\s+into|update\s+[\w.`]+\s+set|delete\s+from)\b",
            r#"[^;\n]*(?:["'`]\s*\+|\$\{|["']\s*%\s*[\w(]|\{[a-z_][\w.]*\}|["']\s*\.\s*format\()"#,
            r#"|\.(?:execute|executemany|query|raw)\(\s*f["'])"#
        ),
        RiskPattern::SafeSqlTag => r"(?i)(?:\bsql|queryRaw|executeRaw)`",
        RiskPattern::ShellCall => r"\bshell\s*=\s*True\b|\bos\.(?:system|popen)\s*\(",
        RiskPattern::ShellString => concat!(
            r"\bexec(?:Sync)?\s*\(\s*`[^`]*\$\{",
            r#"|\bexec(?:Sync)?\s*\(\s*["'][^"']*["']\s*\+"#
        ),
        RiskPattern::LiteralSystemCall => {
            r#"\bos\.(?:system|popen)\s*\(\s*(?:"[^"{}]*"|'[^'{}]*')\s*\)"#
        }
        RiskPattern::Deserialization => {
            r"\bpickle\.loads?\s*\(|\bmarshal\.loads?\s*\(|\byaml\.load\s*\("
        }
        RiskPattern::Cors => concat!(
            r#"allow_origins\s*=\s*\[\s*["']\*"#,
            r#"|Access-Control-Allow-Origin["']?\s*[:,]\s*["']\*"#,
            r#"|\borigin\s*:\s*["']\*"#
        ),
        RiskPattern::CorsCredentials => concat!(
            r"\ballow_credentials\s*=\s*True\b|\bcredentials\s*:\s*true\b",
            r#"|Access-Control-Allow-Credentials["']?\s*[:,]\s*["']true"#
        ),
        RiskPattern::Debug => r"^\s*DEBUG\s*=\s*True\b|\.run\([^)]*\bdebug\s*=\s*True\b",
        RiskPattern::Eval => r"(?:^|[^\w.$])(?:eval|exec)\s*\(|\bnew\s+Function\s*\(",
        RiskPattern::PythonRoute => {
            r"^@\w+\.(?:get|post|put|patch|delete|head|options|route|api_route)\("
        }
        RiskPattern::NextRouteHandler => {
            r"^export\s+(?:async\s+function\s+|function\s+|const\s+)(?:GET|POST|PUT|PATCH|DELETE|HEAD|OPTIONS)\b"
        }
    };
    SLOTS[pattern as usize].get_or_init(|| Regex::new(source).expect("static risk regex"))
}

/// Splits a line into its code part (trailing comment removed, strings kept)
/// and a masked copy where string contents are blanked. Patterns that must
/// not fire on prose, such as `eval(`, run on the masked copy. This is a
/// single-line lexer: a string that spans lines is not tracked.
fn split_code(line: &str, style: CommentStyle) -> (String, String) {
    let mut code = String::with_capacity(line.len());
    let mut masked = String::with_capacity(line.len());
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut chars = line.chars().peekable();
    while let Some(character) = chars.next() {
        if let Some(open) = quote {
            code.push(character);
            if escaped {
                escaped = false;
                masked.push(' ');
            } else if character == '\\' {
                escaped = true;
                masked.push(' ');
            } else if character == open {
                quote = None;
                masked.push(character);
            } else {
                masked.push(' ');
            }
            continue;
        }
        let comment = match style {
            CommentStyle::Slash => character == '/' && chars.peek() == Some(&'/'),
            CommentStyle::Hash => character == '#',
            _ => false,
        };
        if comment {
            break;
        }
        if matches!(character, '"' | '\'' | '`') {
            quote = Some(character);
        }
        code.push(character);
        masked.push(character);
    }
    (code, masked)
}

/// Conservative static risk patterns. A match is a review prompt, never a
/// confirmed vulnerability. `code` has trailing comments removed; `masked`
/// additionally blanks string contents.
fn risk_label(code: &str, masked: &str) -> Option<&'static str> {
    if risk_regex(RiskPattern::PublicEnvName).is_match(code) {
        return Some(PUBLIC_SECRET_LABEL);
    }
    if risk_regex(RiskPattern::Sql).is_match(code)
        && !risk_regex(RiskPattern::SafeSqlTag).is_match(code)
    {
        return Some(SQL_LABEL);
    }
    // `shell=True` must be code, not prose inside a string; the template
    // forms need the string contents to see the interpolation.
    if (risk_regex(RiskPattern::ShellCall).is_match(masked)
        && !risk_regex(RiskPattern::LiteralSystemCall).is_match(code))
        || risk_regex(RiskPattern::ShellString).is_match(code)
    {
        return Some(SHELL_LABEL);
    }
    if risk_regex(RiskPattern::Deserialization).is_match(masked)
        && !code.contains("SafeLoader")
        && !code.contains("CSafeLoader")
    {
        return Some(DESERIALIZATION_LABEL);
    }
    if risk_regex(RiskPattern::Cors).is_match(code) {
        return Some(CORS_LABEL);
    }
    if code.contains("NODE_TLS_REJECT_UNAUTHORIZED") {
        return Some("TLS verification disabled by environment flag");
    }
    if code.contains("rejectUnauthorized: false")
        || code.contains("rejectUnauthorized:false")
        || code.contains("verify=False")
        || code.contains("verify = False")
    {
        return Some("TLS certificate verification disabled");
    }
    if risk_regex(RiskPattern::Debug).is_match(code) {
        return Some(DEBUG_LABEL);
    }
    if code.contains("dangerouslySetInnerHTML") {
        return Some("Unescaped HTML injection surface");
    }
    if risk_regex(RiskPattern::Eval).is_match(masked) {
        return Some(EVAL_LABEL);
    }
    if has_insecure_url(code) {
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
        "Python" => &[
            r"(?m)^\s*from\s+([\w.]+)\s+import",
            r"(?m)^\s*import\s+([\w.]+)",
        ],
        "Rust" => &[
            r"(?m)^\s*(?:pub\s+)?use\s+([A-Za-z_][\w]*)",
            r"(?m)^\s*mod\s+([\w]+)\s*;",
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
            ignore_text: None,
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
        let python = "import os\nfrom app.services.billing import charge\nfrom .mail import send\n";
        assert_eq!(
            extract_imports(python, Some("Python")),
            vec!["app.services.billing", ".mail", "os"]
        );
    }

    fn label(line: &str, style: CommentStyle) -> Option<&'static str> {
        let (code, masked) = split_code(line.trim(), style);
        risk_label(&code, &masked)
    }

    #[test]
    fn eval_ignores_methods_strings_and_comments() {
        let hash = CommentStyle::Hash;
        let slash = CommentStyle::Slash;
        assert_eq!(label("return ast.literal_eval(text)", hash), None);
        assert_eq!(label("model.eval()", hash), None);
        assert_eq!(
            label("const m = \"Never use eval( in production\"", slash),
            None
        );
        assert_eq!(label("x = 1  # eval( is bad", hash), None);
        assert_eq!(
            label("return {\"result\": eval(expr)}", hash),
            Some(EVAL_LABEL)
        );
        assert_eq!(
            label("const f = new Function(body)", slash),
            Some(EVAL_LABEL)
        );
    }

    #[test]
    fn injection_and_configuration_patterns_are_labelled() {
        let hash = CommentStyle::Hash;
        let slash = CommentStyle::Slash;
        for (line, style, expected) in [
            (
                "cur.execute(f\"SELECT * FROM users WHERE name = '{name}'\")",
                hash,
                SQL_LABEL,
            ),
            (
                "conn.execute(\"DELETE FROM users WHERE id = %s\" % uid)",
                hash,
                SQL_LABEL,
            ),
            (
                "pool.query(\"SELECT * FROM users WHERE email = '\" + email + \"'\")",
                slash,
                SQL_LABEL,
            ),
            (
                "db.query(`SELECT * FROM t WHERE id = ${id}`)",
                slash,
                SQL_LABEL,
            ),
            (
                "subprocess.run(f\"ping -c 1 {host}\", shell=True)",
                hash,
                SHELL_LABEL,
            ),
            ("execSync(`git log ${branch}`)", slash, SHELL_LABEL),
            ("return pickle.loads(body)", hash, DESERIALIZATION_LABEL),
            ("return yaml.load(fh)", hash, DESERIALIZATION_LABEL),
            ("allow_origins=[\"*\"],", hash, CORS_LABEL),
            (
                "headers: { 'Access-Control-Allow-Origin': '*' },",
                slash,
                CORS_LABEL,
            ),
            ("DEBUG = True", hash, DEBUG_LABEL),
            ("app.run(host='0.0.0.0', debug=True)", hash, DEBUG_LABEL),
            (
                "createClient(url, import.meta.env.VITE_SUPABASE_SERVICE_ROLE_KEY)",
                slash,
                PUBLIC_SECRET_LABEL,
            ),
        ] {
            assert_eq!(label(line, style), Some(expected), "{line}");
        }
        for (line, style) in [
            ("confirm(\"Delete \" + item.name)", slash),
            (
                "const rows = await sql`SELECT * FROM t WHERE id = ${id}`",
                slash,
            ),
            ("os.system(\"echo starting\")", hash),
            ("data = yaml.load(fh, Loader=yaml.SafeLoader)", hash),
            ("data = yaml.safe_load(fh)", hash),
            (
                "createClient(url, process.env.NEXT_PUBLIC_SUPABASE_ANON_KEY)",
                slash,
            ),
        ] {
            assert_eq!(label(line, style), None, "{line}");
        }
    }

    #[test]
    fn route_handlers_are_api_declarations() {
        assert_eq!(
            api_label("export async function GET(req: Request) {"),
            Some("Next.js route handler")
        );
        assert_eq!(
            api_label("export const POST = handler"),
            Some("Next.js route handler")
        );
        assert_eq!(
            api_label("@app.delete(\"/users/{uid}\")"),
            Some("Python HTTP route")
        );
        assert_eq!(
            api_label("@router.patch(\"/items\")"),
            Some("Python HTTP route")
        );
        assert_eq!(api_label("export function getData() {"), None);
    }
}
