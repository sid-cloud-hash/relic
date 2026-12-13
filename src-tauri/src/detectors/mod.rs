//! Deterministic detectors that turn discovered files into `Evidence` only.
//!
//! Detectors never emit claims and never persist file bodies. Text reads are
//! bounded to [`MAX_DETECTOR_READ_BYTES`] and the size recorded by discovery.
//! Secret matches are reduced to a fixed redacted observation plus a line
//! number: the matched value never enters an observation, Debug output, log,
//! error, or fingerprint.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;

use crate::discovery::{file_fingerprint, DiscoveredFile};
use crate::domain::model::Evidence;

pub(crate) mod facts;

pub(crate) use facts::{FactKind, FileFacts, LineHit, ManifestKind};

/// Upper bound for any detector text read. Discovery additionally excludes
/// files larger than the scan's per-file limit.
const MAX_DETECTOR_READ_BYTES: u64 = 64 * 1024;

/// Upper bound for repository-level Git reads. A repository controls the size
/// of its reflog, so only a bounded tail is ever read.
const MAX_GIT_READ_BYTES: u64 = 1024 * 1024;

/// A `.git` pointer file is a single `gitdir:` line.
const MAX_GIT_POINTER_BYTES: u64 = 4 * 1024;

/// `.git/HEAD` is either a symbolic ref or one object name.
const MAX_GIT_HEAD_BYTES: u64 = 8 * 1024;

/// Bounds one pathological file's contribution to the artifact. Line-level
/// marker and credential evidence still exists, but a file made of marker
/// lines cannot produce an unbounded record set.
const MAX_EVIDENCE_PER_FILE: usize = 64;

/// Longest manifest label copied into an observation.
const MAX_MANIFEST_LABEL_CHARS: usize = 96;

const SECRET_OBSERVATION: &str = "Potential credential detected [REDACTED]";

/// Confidence of a line or file that looks like a working credential.
pub(crate) const SECRET_CONFIDENCE: f32 = 0.9;

/// Confidence of a line whose only match is a Stripe test-mode key. Test keys
/// cannot move money but still belong outside source control.
pub(crate) const TEST_KEY_CONFIDENCE: f32 = 0.6;
/// Confidence for a credential-shaped value inside a Rust `#[cfg(test)]`
/// module: unit tests keep sample keys next to the code they test, so the
/// finding layer treats these like a test file rather than shipped code.
pub(crate) const TEST_CODE_CONFIDENCE: f32 = 0.65;

/// Coarse classification of a discovered file. It decides which text
/// heuristics are worth running, so an unknown extension is treated as opaque
/// rather than assumed to be source code. This is a filename-level judgment,
/// not language parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileKind {
    Code,
    Documentation,
    Manifest,
    Test,
    Data,
    Asset,
    Binary,
    Other,
}

const CODE_EXTENSIONS: &[&str] = &[
    "ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "rs", "py", "pyi", "pyw", "go", "java",
    "kt", "kts", "c", "h", "cc", "cpp", "cxx", "hpp", "hxx", "cs", "rb", "php", "swift", "scala",
    "sc", "hs", "lua", "sh", "bash", "zsh", "ps1", "psm1", "sql", "html", "htm", "css", "scss",
    "sass", "less", "vue", "svelte", "dart", "ex", "exs", "erl", "clj", "fs", "fsx", "pl", "r",
];

const DOC_EXTENSIONS: &[&str] = &["md", "mdx", "rst", "adoc", "asciidoc", "txt", "org"];

const DATA_EXTENSIONS: &[&str] = &[
    "json", "jsonc", "json5", "yaml", "yml", "toml", "csv", "tsv", "xml", "lock", "map", "ndjson",
];

const ASSET_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "ico", "svg", "woff", "woff2",
    "ttf", "otf", "eot", "mp3", "wav", "ogg", "flac", "mp4", "webm", "mov", "avi", "pdf", "zip",
    "gz", "tgz", "tar", "7z", "rar", "jar", "exe", "dll", "so", "dylib", "node", "wasm", "class",
];

const MANIFEST_NAMES: &[&str] = &[
    "package.json",
    "cargo.toml",
    "pyproject.toml",
    "requirements.txt",
    "go.mod",
    "pom.xml",
    "composer.json",
    "gemfile",
    "cmakelists.txt",
    "makefile",
];

/// A detector inspects one discovered file and emits evidence only.
trait Detector {
    fn detect(&self, context: &DetectorContext<'_>) -> Vec<Evidence>;
}

/// Per-file detector input: the discovered file, the scan root, and a bounded
/// text prefix read at most once even when several detectors want it.
struct DetectorContext<'a> {
    file: &'a DiscoveredFile,
    root: &'a Path,
    kind: FileKind,
    text: OnceLock<Option<String>>,
}

impl<'a> DetectorContext<'a> {
    fn new(file: &'a DiscoveredFile, root: &'a Path) -> Self {
        Self {
            file,
            root,
            kind: classify(file),
            text: OnceLock::new(),
        }
    }

    /// Returns the bounded text prefix, reading it on first use. Assets and
    /// binary files never produce text, so no image or archive body is read.
    fn text(&self) -> Option<&str> {
        if matches!(self.kind, FileKind::Binary | FileKind::Asset) {
            return None;
        }
        self.text
            .get_or_init(|| read_text(self.root, self.file))
            .as_deref()
    }
}

/// Run every deterministic detector for one file.
pub fn detect_all(file: &DiscoveredFile, root: &Path) -> Vec<Evidence> {
    detect_all_bounded(file, root).0
}

/// Run every detector and report whether the per-file evidence cap truncated
/// the result. The scan service uses the flag to mark the artifact partial.
pub fn detect_all_bounded(file: &DiscoveredFile, root: &Path) -> (Vec<Evidence>, bool) {
    let (evidence, truncated, _) = detect_all_with_facts(file, root);
    (evidence, truncated)
}

/// Runs every detector once and also returns the bounded measurements the
/// analysis pass needs. The file text is read at most once per file.
pub(crate) fn detect_all_with_facts(
    file: &DiscoveredFile,
    root: &Path,
) -> (Vec<Evidence>, bool, FileFacts) {
    static LANGUAGE: LanguageDetector = LanguageDetector;
    static MANIFEST: ManifestDetector = ManifestDetector;
    static DOCS: DocsDetector = DocsDetector;
    static TEST_FILES: TestFileDetector = TestFileDetector;
    static ENTRY_POINTS: EntrypointDetector = EntrypointDetector;
    static MARKERS: MarkerDetector = MarkerDetector;
    static SECRETS: SecretDetector = SecretDetector;

    let detectors: [&dyn Detector; 7] = [
        &LANGUAGE,
        &MANIFEST,
        &DOCS,
        &TEST_FILES,
        &ENTRY_POINTS,
        &MARKERS,
        &SECRETS,
    ];

    let context = DetectorContext::new(file, root);
    // A path that escapes the root must not produce evidence at all: even a
    // name-only manifest observation would claim a file outside the scan.
    if resolved_path(root, &file.relative_path).is_none() {
        return (Vec::new(), false, facts::collect(&context));
    }
    let mut evidence = Vec::new();
    for detector in detectors {
        evidence.extend(detector.detect(&context));
    }
    let truncated = evidence.len() > MAX_EVIDENCE_PER_FILE;
    if truncated {
        // Credential rows are security-relevant and must survive the per-file
        // cap: a file full of TODO markers cannot be allowed to hide them.
        let secret_count = evidence
            .iter()
            .filter(|item| item.category == "secret")
            .count();
        let mut other_budget = MAX_EVIDENCE_PER_FILE.saturating_sub(secret_count);
        evidence.retain(|item| {
            if item.category == "secret" {
                return true;
            }
            if other_budget == 0 {
                return false;
            }
            other_budget -= 1;
            true
        });
        evidence.truncate(MAX_EVIDENCE_PER_FILE);
    }
    let file_facts = facts::collect(&context);
    (evidence, truncated, file_facts)
}

fn classify(file: &DiscoveredFile) -> FileKind {
    if file.is_binary {
        return FileKind::Binary;
    }
    let name = file_name_lower(file);
    if MANIFEST_NAMES.contains(&name.as_str()) {
        return FileKind::Manifest;
    }
    let Some(extension) = extension_lower(file) else {
        if name.starts_with("readme")
            || name.starts_with("license")
            || name.starts_with("changelog")
        {
            return FileKind::Documentation;
        }
        return FileKind::Other;
    };
    if DOC_EXTENSIONS.contains(&extension.as_str()) {
        return FileKind::Documentation;
    }
    if DATA_EXTENSIONS.contains(&extension.as_str()) {
        return FileKind::Data;
    }
    if ASSET_EXTENSIONS.contains(&extension.as_str()) {
        return FileKind::Asset;
    }
    if CODE_EXTENSIONS.contains(&extension.as_str()) {
        return if is_test_file(file) {
            FileKind::Test
        } else {
            FileKind::Code
        };
    }
    FileKind::Other
}

struct LanguageDetector;

impl Detector for LanguageDetector {
    fn detect(&self, context: &DetectorContext<'_>) -> Vec<Evidence> {
        let file = context.file;
        if matches!(context.kind, FileKind::Binary | FileKind::Asset) {
            return Vec::new();
        }

        if let Some(extension) = extension_lower(file) {
            if let Some(language) = language_for_extension(&extension) {
                return vec![make_evidence(
                    "language",
                    format!("Detected {language} from file extension .{extension}"),
                    EvidenceSite::of(file, "language.detect"),
                    1.0,
                )];
            }
        }

        // Extensionless scripts declare their language on the first line.
        let Some(language) = context.text().and_then(shebang_language) else {
            return Vec::new();
        };
        vec![make_evidence(
            "language",
            format!("Detected {language} from interpreter directive"),
            EvidenceSite::of(file, "language.detect"),
            0.9,
        )]
    }
}

fn language_for_extension(extension: &str) -> Option<&'static str> {
    Some(match extension {
        "ts" | "tsx" | "mts" | "cts" => "TypeScript",
        "js" | "jsx" | "mjs" | "cjs" => "JavaScript",
        "rs" => "Rust",
        "py" | "pyi" | "pyw" => "Python",
        "go" => "Go",
        "java" => "Java",
        "kt" | "kts" => "Kotlin",
        "c" | "h" => "C",
        "cc" | "cpp" | "cxx" | "hpp" | "hxx" => "C++",
        "cs" => "C#",
        "rb" => "Ruby",
        "php" => "PHP",
        "swift" => "Swift",
        "scala" | "sc" => "Scala",
        "hs" => "Haskell",
        "lua" => "Lua",
        "sh" | "bash" | "zsh" => "Shell",
        "ps1" | "psm1" => "PowerShell",
        "sql" => "SQL",
        "html" | "htm" => "HTML",
        "css" | "scss" | "sass" | "less" => "CSS",
        "vue" => "Vue",
        "svelte" => "Svelte",
        "md" | "mdx" => "Markdown",
        "dart" => "Dart",
        "ex" | "exs" => "Elixir",
        "erl" => "Erlang",
        "clj" => "Clojure",
        "fs" | "fsx" => "F#",
        "pl" => "Perl",
        "r" => "R",
        _ => return None,
    })
}

fn shebang_language(text: &str) -> Option<&'static str> {
    let directive = text.lines().next()?.trim_start().strip_prefix("#!")?;
    if directive.contains("python") {
        Some("Python")
    } else if ["node", "deno", "bun", "ts-node"]
        .iter()
        .any(|name| directive.contains(name))
    {
        Some("JavaScript")
    } else if directive.contains("ruby") {
        Some("Ruby")
    } else if directive.contains("perl") {
        Some("Perl")
    } else if directive.contains("bash") || directive.contains("/sh") {
        Some("Shell")
    } else {
        None
    }
}

struct ManifestDetector;

impl Detector for ManifestDetector {
    fn detect(&self, context: &DetectorContext<'_>) -> Vec<Evidence> {
        let file = context.file;
        let name = file_name_lower(file);
        if !MANIFEST_NAMES.contains(&name.as_str()) {
            return Vec::new();
        }

        let (observation, confidence): (String, f32) = match name.as_str() {
            "package.json" => match context
                .text()
                .and_then(|text| package_json_string_field(text, "name"))
                .and_then(|value| manifest_label(&value))
            {
                Some(package) => (format!("Detected npm package manifest for {package}"), 1.0),
                None => ("Detected npm package manifest".to_string(), 0.9),
            },
            "cargo.toml" => match context
                .text()
                .and_then(|text| toml_section_name(text, &["package"]))
                .and_then(|value| manifest_label(&value))
            {
                Some(package) => (
                    format!("Detected Cargo package manifest for {package}"),
                    1.0,
                ),
                None => ("Detected Cargo package manifest".to_string(), 0.9),
            },
            "pyproject.toml" => match context
                .text()
                .and_then(|text| toml_section_name(text, &["project", "tool.poetry"]))
                .and_then(|value| manifest_label(&value))
            {
                Some(package) => (
                    format!("Detected Python project manifest for {package}"),
                    1.0,
                ),
                None => ("Detected Python project manifest".to_string(), 0.9),
            },
            "requirements.txt" => {
                let count = context.text().map(requirements_count).unwrap_or(0);
                (
                    format!(
                        "Detected Python requirements manifest with {count} requirement entries"
                    ),
                    1.0,
                )
            }
            "go.mod" => ("Detected Go module manifest".to_string(), 1.0),
            "pom.xml" => ("Detected Maven project manifest".to_string(), 1.0),
            "composer.json" => ("Detected Composer package manifest".to_string(), 1.0),
            "gemfile" => ("Detected Bundler dependency manifest".to_string(), 1.0),
            "cmakelists.txt" => ("Detected CMake build manifest".to_string(), 1.0),
            "makefile" => ("Detected Make build manifest".to_string(), 1.0),
            _ => return Vec::new(),
        };

        vec![make_evidence(
            "manifest",
            observation,
            EvidenceSite::of(file, "manifest.detect"),
            confidence,
        )]
    }
}

struct DocsDetector;

impl Detector for DocsDetector {
    fn detect(&self, context: &DetectorContext<'_>) -> Vec<Evidence> {
        let file = context.file;
        let name = file_name_lower(file);
        let first_segment = file.relative_path.split('/').next().unwrap_or("");
        let in_docs = first_segment.eq_ignore_ascii_case("docs");

        let observation = if name.starts_with("readme") {
            "README documentation detected"
        } else if in_docs {
            "Documentation file detected under docs/"
        } else {
            return Vec::new();
        };

        vec![make_evidence(
            "docs",
            observation,
            EvidenceSite::of(file, "docs.detect"),
            1.0,
        )]
    }
}

struct TestFileDetector;

impl Detector for TestFileDetector {
    fn detect(&self, context: &DetectorContext<'_>) -> Vec<Evidence> {
        let file = context.file;
        if !is_test_file(file) {
            return Vec::new();
        }

        vec![make_evidence(
            "test",
            "Test file detected",
            EvidenceSite::of(file, "test.detect"),
            0.9,
        )]
    }
}

fn is_test_file(file: &DiscoveredFile) -> bool {
    let name = file_name_lower(file);
    let segments: Vec<&str> = file.relative_path.split('/').collect();
    let in_test_directory = segments
        .iter()
        .take(segments.len().saturating_sub(1))
        .any(|segment| {
            segment.eq_ignore_ascii_case("tests")
                || segment.eq_ignore_ascii_case("__tests__")
                || segment.eq_ignore_ascii_case("test")
        });
    let named_test = name.contains(".test.")
        || name.contains(".spec.")
        || name.starts_with("test_")
        || name.ends_with("_test.go")
        || name.ends_with("_test.rs");

    named_test || in_test_directory
}

struct EntrypointDetector;

impl Detector for EntrypointDetector {
    fn detect(&self, context: &DetectorContext<'_>) -> Vec<Evidence> {
        let file = context.file;
        let root = context.root;
        let mut evidence = Vec::new();
        let relative = file.relative_path.as_str();

        if is_conventional_entrypoint(relative) {
            evidence.push(make_evidence(
                "entrypoint",
                format!("Conventional entry point: {relative}"),
                EvidenceSite::of(file, "entrypoint.detect"),
                1.0,
            ));
        }

        if file_name_lower(file) != "package.json" {
            return evidence;
        }

        let Some(text) = context.text() else {
            return evidence;
        };
        let base = parent_relative(relative);

        for field in ["main", "module"] {
            let Some(target) = package_json_string_field(text, field) else {
                continue;
            };
            let Some((target_relative, target_size)) =
                resolve_manifest_target(root, &base, &target)
            else {
                continue;
            };
            let target_fingerprint = fingerprint_for(&target_relative, target_size);
            evidence.push(make_evidence(
                "entrypoint",
                format!("package.json {field} entry point: {target_relative}"),
                EvidenceSite {
                    relative_path: target_relative,
                    fingerprint: target_fingerprint,
                    ..EvidenceSite::of(file, "entrypoint.detect")
                },
                1.0,
            ));
        }

        evidence
    }
}

struct MarkerDetector;

impl Detector for MarkerDetector {
    fn detect(&self, context: &DetectorContext<'_>) -> Vec<Evidence> {
        let file = context.file;
        // Marker text in assets, data dumps, lock files, and generated bundles
        // is noise, not a maintenance signal.
        if matches!(
            context.kind,
            FileKind::Binary | FileKind::Asset | FileKind::Data
        ) || is_generated_text(file)
        {
            return Vec::new();
        }
        let Some(text) = context.text() else {
            return Vec::new();
        };

        let mut evidence = Vec::new();
        for (index, line) in text.lines().take(MAX_EVIDENCE_PER_FILE + 1).enumerate() {
            let Some(captures) = marker_regex().captures(line) else {
                continue;
            };
            let Some(marker) = captures.get(1) else {
                continue;
            };
            let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            evidence.push(make_evidence(
                "marker",
                format!("{} marker found", marker.as_str()),
                EvidenceSite::at_line(file, line_number, "marker.detect"),
                1.0,
            ));
        }
        evidence
    }
}

/// A generated or minified file is machine output; its markers are not
/// actionable and it can carry many of them.
fn is_generated_text(file: &DiscoveredFile) -> bool {
    let name = file_name_lower(file);
    name.contains(".min.")
        || name.contains(".bundle.")
        || name.contains(".generated.")
        || name.ends_with(".map")
        || name.ends_with(".lock")
        || name == "package-lock.json"
}

/// File names that are credential-bearing by convention. Preview never reads
/// these because a bounded snippet could still disclose a working secret.
pub(crate) fn is_credential_file_name(relative_path: &str) -> bool {
    let name = relative_path
        .rsplit('/')
        .next()
        .unwrap_or(relative_path)
        .to_lowercase();
    is_secret_key_file_name(&name)
        || name == ".env"
        || name.starts_with(".env.")
        || name.ends_with(".env")
        || name.contains(".env.")
}

fn is_secret_key_file_name(name: &str) -> bool {
    name.ends_with(".pem")
        || name.ends_with(".key")
        || name.ends_with(".p12")
        || name.ends_with(".pfx")
        || matches!(
            name,
            "id_rsa"
                | "id_ed25519"
                | "id_ecdsa"
                | ".npmrc"
                | ".pypirc"
                | ".netrc"
                | ".pgpass"
                | ".git-credentials"
                | ".htpasswd"
                | "credentials"
                | "secrets.yaml"
                | "secrets.yml"
                | "service-account.json"
        )
}

/// True when the detector's credential heuristics would flag this line. The
/// preview reader uses it to mask the whole line rather than risk copying a
/// value that another pattern does not happen to match.
pub(crate) fn line_contains_credential(line: &str) -> bool {
    embedded_secret_regex().is_match(line)
        || stripe_test_key_regex().is_match(line)
        || literal_secret_assignment(line)
        || unquoted_secret_assignment(line)
        || connection_string_password(line)
        || secret_assignment_regex().is_match(line)
}

/// Line-level credential confidence. Provider-shaped keys and plausible
/// assignments report [`SECRET_CONFIDENCE`]; a line whose only match is a
/// Stripe test-mode key reports [`TEST_KEY_CONFIDENCE`] so the finding layer
/// can rank it lower. The matched value never leaves this function.
fn line_secret_confidence(line: &str, env_file: bool, documentation: bool) -> Option<f32> {
    let plausible_match = |regex: &Regex| {
        regex
            .find_iter(line)
            .any(|found| is_plausible_secret_value(found.as_str()))
    };
    if plausible_match(embedded_secret_regex()) {
        return Some(SECRET_CONFIDENCE);
    }
    if plausible_match(stripe_test_key_regex()) {
        return Some(TEST_KEY_CONFIDENCE);
    }
    let assignment = (env_file && env_assignment_is_plausible(line, false))
        || (!env_file && !documentation && env_assignment_is_plausible(line, true))
        || literal_secret_assignment(line)
        || unquoted_secret_assignment(line)
        || connection_string_password(line);
    assignment.then_some(SECRET_CONFIDENCE)
}

/// A real environment file. Templates such as `.env.example` are committed on
/// purpose and are scanned as ordinary text with placeholder filtering.
pub(crate) fn is_env_file_name(name: &str) -> bool {
    let env_shaped = name == ".env"
        || name.starts_with(".env.")
        || name.ends_with(".env")
        || name.contains(".env.");
    env_shaped
        && !name
            .split('.')
            .any(|part| matches!(part, "example" | "sample" | "template" | "dist" | "tpl"))
}

struct SecretDetector;

impl Detector for SecretDetector {
    fn detect(&self, context: &DetectorContext<'_>) -> Vec<Evidence> {
        let file = context.file;
        let name = file_name_lower(file);
        let is_key_file = is_secret_key_file_name(&name);
        let is_env_file = is_env_file_name(&name);
        let documentation = context.kind == FileKind::Documentation;

        if is_key_file {
            return vec![secret_evidence(file, None, SECRET_CONFIDENCE)];
        }

        let Some(text) = context.text() else {
            return if is_env_file {
                vec![secret_evidence(file, None, SECRET_CONFIDENCE)]
            } else {
                Vec::new()
            };
        };

        // Generated and minified output repeats machine data and is not a
        // place a developer stores a working credential.
        if !is_env_file && is_generated_text(file) {
            return Vec::new();
        }

        let rust = file.relative_path.ends_with(".rs");
        let mut in_rust_tests = false;
        let mut evidence = Vec::new();
        for (index, line) in text.lines().enumerate() {
            in_rust_tests |= rust && line.trim() == "#[cfg(test)]";
            let Some(mut confidence) = line_secret_confidence(line, is_env_file, documentation)
            else {
                continue;
            };
            if in_rust_tests {
                confidence = confidence.min(TEST_CODE_CONFIDENCE);
            }
            let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            evidence.push(secret_evidence(file, Some(line_number), confidence));
            if evidence.len() >= MAX_EVIDENCE_PER_FILE {
                break;
            }
        }

        if evidence.is_empty() && is_env_file {
            // A .env file is itself a credential-bearing artifact even when no
            // line matches a known pattern.
            evidence.push(secret_evidence(file, None, SECRET_CONFIDENCE));
        }

        evidence
    }
}

/// Reads repository-level Git activity once per scan from `.git/logs/HEAD`.
///
/// This is repository-scoped, not file-scoped, so it is deliberately not part
/// of [`detect_all`]. Only filesystem reads are performed; a missing or
/// malformed repository yields no evidence and never fails the scan.
pub fn detect_git_activity(root: &Path) -> Vec<Evidence> {
    let Some(git_dir) = resolve_git_dir(root) else {
        return Vec::new();
    };
    let Some(log) = read_bounded_tail(&git_dir.join("logs").join("HEAD"), MAX_GIT_READ_BYTES)
    else {
        return Vec::new();
    };

    let mut count = 0usize;
    let mut latest: Option<i64> = None;
    for line in log.lines() {
        let Some(timestamp) = reflog_timestamp(line) else {
            continue;
        };
        count += 1;
        latest = Some(latest.map_or(timestamp, |previous| previous.max(timestamp)));
    }
    let Some(latest) = latest else {
        return Vec::new();
    };

    vec![
        git_evidence(format!("Git activity count: {count}")),
        git_evidence(format!("Last activity date: {}", format_utc_date(latest))),
    ]
}

/// Parses one reflog record, accepting only the `<old> <new> <ident> <ts> <tz>`
/// shape. A malformed or unrelated file mixed into `.git/logs` stays silent.
fn reflog_timestamp(line: &str) -> Option<i64> {
    let meta = line.split_once('\t').map(|(meta, _)| meta).unwrap_or(line);
    let fields: Vec<&str> = meta.split_whitespace().collect();
    if fields.len() < 6 || !is_object_name(fields[0]) || !is_object_name(fields[1]) {
        return None;
    }
    let ident = &fields[2..fields.len() - 2];
    let ident_valid = ident
        .iter()
        .any(|field| field.starts_with('<') && field.ends_with('>'));
    if !ident_valid {
        return None;
    }
    let timestamp = fields[fields.len() - 2].parse::<i64>().ok()?;
    let zone = fields[fields.len() - 1].as_bytes();
    let zone_valid = zone.len() == 5
        && (zone[0] == b'+' || zone[0] == b'-')
        && zone[1..].iter().all(u8::is_ascii_digit);
    zone_valid.then_some(timestamp)
}

fn is_object_name(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn valid_head(value: &str) -> bool {
    let value = value.trim();
    if let Some(reference) = value.strip_prefix("ref: ") {
        let reference = reference.trim();
        return reference.starts_with("refs/")
            && reference.len() <= 512
            && reference.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.')
            });
    }
    is_object_name(value)
}

fn resolve_git_dir(root: &Path) -> Option<PathBuf> {
    let dot_git = root.join(".git");
    let metadata = fs::symlink_metadata(&dot_git).ok()?;
    if is_link_metadata(&metadata) {
        return None;
    }
    if metadata.is_dir() {
        return validate_git_dir(&dot_git);
    }
    if !metadata.is_file() {
        return None;
    }

    let pointer = read_bounded_prefix(&dot_git, MAX_GIT_POINTER_BYTES)?;
    let path = pointer.strip_prefix("gitdir:")?.trim();
    let resolved = git_pointer_target(root, path)?;
    // A link inside the root could still lead canonicalize to a share.
    let mut current = root.to_path_buf();
    for component in Path::new(path).components() {
        current.push(component);
        if is_link_metadata(&fs::symlink_metadata(&current).ok()?) {
            return None;
        }
    }
    let root_canonical = fs::canonicalize(root).ok()?;
    let canonical = fs::canonicalize(resolved).ok()?;
    // A scan reads only the selected folder. Linked worktrees commonly keep
    // their metadata elsewhere, so such a pointer is ignored rather than
    // followed outside the root.
    if !canonical.starts_with(&root_canonical) {
        return None;
    }
    validate_git_dir(&canonical)
}

/// Decides whether a `.git` pointer may be followed without touching the
/// filesystem: canonicalizing a UNC pointer would make Windows connect to that
/// share and offer the user's credentials. Only a plain relative path is kept.
fn git_pointer_target(root: &Path, path: &str) -> Option<PathBuf> {
    // Judged on the text with both separators so the rule is the same on every
    // platform: no UNC or rooted path, no drive or stream colon, no `..`.
    if path.is_empty()
        || path.starts_with(['/', '\\'])
        || path.contains(':')
        || path.split(['/', '\\']).any(|part| part == "..")
    {
        return None;
    }
    resolved_path(root, path)
}

fn validate_git_dir(git_dir: &Path) -> Option<PathBuf> {
    let metadata = fs::symlink_metadata(git_dir).ok()?;
    if is_link_metadata(&metadata) || !metadata.is_dir() {
        return None;
    }

    let head_path = git_dir.join("HEAD");
    let head_metadata = fs::symlink_metadata(&head_path).ok()?;
    if is_link_metadata(&head_metadata) || !head_metadata.is_file() {
        return None;
    }
    let head = read_bounded_prefix(&head_path, MAX_GIT_HEAD_BYTES)?;
    if !valid_head(&head) {
        return None;
    }

    let logs_path = git_dir.join("logs");
    let logs_metadata = fs::symlink_metadata(&logs_path).ok()?;
    if is_link_metadata(&logs_metadata) || !logs_metadata.is_dir() {
        return None;
    }
    let log_path = logs_path.join("HEAD");
    let log_metadata = fs::symlink_metadata(&log_path).ok()?;
    if is_link_metadata(&log_metadata) || !log_metadata.is_file() {
        return None;
    }

    Some(git_dir.to_path_buf())
}

fn read_bounded_prefix(path: &Path, max_bytes: u64) -> Option<String> {
    if is_link(path) {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(max_bytes)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Reads at most `max_bytes` from the end of a text file. Truncating a reflog
/// from the front keeps the newest activity, which is what the scan reports.
fn read_bounded_tail(path: &Path, max_bytes: u64) -> Option<String> {
    if is_link(path) {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let truncated = length > max_bytes;
    if truncated {
        file.seek(SeekFrom::End(-(max_bytes as i64))).ok()?;
    }
    let mut bytes = Vec::new();
    file.take(max_bytes).read_to_end(&mut bytes).ok()?;
    if truncated {
        let newline = bytes.iter().position(|byte| *byte == b'\n')?;
        bytes.drain(..=newline);
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Where evidence came from: the relative path, fingerprint, optional line
/// range, redaction flag, and rule that produced it.
struct EvidenceSite<'a> {
    relative_path: String,
    fingerprint: String,
    line_start: Option<u32>,
    line_end: Option<u32>,
    redacted: bool,
    rule_id: &'a str,
}

impl<'a> EvidenceSite<'a> {
    fn of(file: &DiscoveredFile, rule_id: &'a str) -> Self {
        Self {
            relative_path: file.relative_path.clone(),
            fingerprint: file_fingerprint(file),
            line_start: None,
            line_end: None,
            redacted: false,
            rule_id,
        }
    }

    fn at_line(file: &DiscoveredFile, line: u32, rule_id: &'a str) -> Self {
        Self {
            line_start: Some(line),
            line_end: Some(line),
            ..Self::of(file, rule_id)
        }
    }

    fn synthetic(relative_path: &str, rule_id: &'a str) -> Self {
        Self {
            relative_path: relative_path.to_string(),
            fingerprint: fingerprint_for(relative_path, 0),
            line_start: None,
            line_end: None,
            redacted: false,
            rule_id,
        }
    }

    fn redacted(mut self) -> Self {
        self.redacted = true;
        self
    }
}

fn make_evidence(
    category: &str,
    observation: impl Into<String>,
    site: EvidenceSite<'_>,
    confidence: f32,
) -> Evidence {
    Evidence {
        id: uuid::Uuid::new_v4(),
        category: category.to_string(),
        observation: observation.into(),
        relative_path: site.relative_path,
        line_start: site.line_start,
        line_end: site.line_end,
        file_fingerprint: site.fingerprint,
        confidence,
        redacted: site.redacted,
        rule_id: site.rule_id.to_string(),
    }
}

fn secret_evidence(file: &DiscoveredFile, line: Option<u32>, confidence: f32) -> Evidence {
    let site = match line {
        Some(line) => EvidenceSite::at_line(file, line, "secret.detect"),
        None => EvidenceSite::of(file, "secret.detect"),
    };
    make_evidence("secret", SECRET_OBSERVATION, site.redacted(), confidence)
}

fn git_evidence(observation: String) -> Evidence {
    make_evidence(
        "git",
        observation,
        EvidenceSite::synthetic(".git", "git.activity"),
        1.0,
    )
}

fn fingerprint_for(relative_path: &str, size_bytes: u64) -> String {
    file_fingerprint(&DiscoveredFile {
        relative_path: relative_path.to_string(),
        size_bytes,
        is_symlink: false,
        is_binary: false,
    })
}

fn file_name_lower(file: &DiscoveredFile) -> String {
    Path::new(&file.relative_path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn extension_lower(file: &DiscoveredFile) -> Option<String> {
    Path::new(&file.relative_path)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase())
}

fn parent_relative(relative_path: &str) -> String {
    relative_path
        .rsplit_once('/')
        .map(|(parent, _)| parent.to_string())
        .unwrap_or_default()
}

/// Files a runtime or framework loads by convention rather than through an
/// import: `src/main.tsx`, Next.js `app/**/page.tsx`, SvelteKit `+page`,
/// Remix `app/routes/**`, Expo Router `_layout`, and similar.
fn is_conventional_entrypoint(relative_path: &str) -> bool {
    if matches!(
        relative_path,
        "main.rs"
            | "src/main.rs"
            | "index.ts"
            | "index.tsx"
            | "index.js"
            | "index.jsx"
            | "src/index.ts"
            | "src/index.tsx"
            | "src/index.js"
            | "src/index.jsx"
            | "src/main.ts"
            | "src/main.tsx"
            | "src/main.js"
            | "src/main.jsx"
            | "app.py"
            | "src/app.py"
            | "main.py"
            | "src/main.py"
            | "app/main.py"
            | "manage.py"
            | "wsgi.py"
            | "asgi.py"
            | "main.go"
            | "cmd/main.go"
    ) {
        return true;
    }
    let lower = relative_path.to_ascii_lowercase();
    let segments: Vec<&str> = lower.split('/').collect();
    let Some((file_name, directories)) = segments.split_last() else {
        return false;
    };
    let Some((stem, extension)) = file_name.rsplit_once('.') else {
        return false;
    };
    // Python and Go programs start from these names at any depth.
    if matches!(
        *file_name,
        "main.py" | "__main__.py" | "manage.py" | "wsgi.py" | "asgi.py" | "main.go"
    ) {
        return true;
    }
    if !matches!(
        extension,
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "mts" | "svelte" | "vue"
    ) {
        return false;
    }
    let under = |name: &str| directories.contains(&name);
    // SvelteKit route files, wherever the routes folder lives.
    if stem.starts_with("+page") || stem.starts_with("+layout") || stem.starts_with("+server") {
        return true;
    }
    // Expo Router and React Navigation layout files.
    if stem == "_layout" || stem == "+html" || stem == "+not-found" {
        return true;
    }
    // Next.js middleware and instrumentation live at the project or src root.
    if matches!(stem, "middleware" | "instrumentation")
        && (directories.is_empty() || directories == ["src"])
    {
        return true;
    }
    // Next.js App Router special files.
    if under("app")
        && matches!(
            stem,
            "page"
                | "layout"
                | "route"
                | "loading"
                | "error"
                | "global-error"
                | "not-found"
                | "template"
                | "default"
                | "opengraph-image"
                | "sitemap"
                | "robots"
        )
    {
        return true;
    }
    // Next.js Pages Router, Nuxt pages and Remix routes: every file is a route.
    if under("pages") || (under("app") && under("routes")) {
        return true;
    }
    // Remix and React Router framework entry files.
    matches!(stem, "root" | "entry.client" | "entry.server") && directories.last() == Some(&"app")
}

fn read_text(root: &Path, file: &DiscoveredFile) -> Option<String> {
    if file.is_binary {
        return None;
    }
    let path = resolved_path(root, &file.relative_path)?;
    if is_link(&path) {
        return None;
    }
    let read_limit = file.size_bytes.min(MAX_DETECTOR_READ_BYTES);
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(read_limit)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// A path that became a link after discovery must not be opened: its target
/// could sit outside the selected root.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|metadata| is_link_metadata(&metadata))
        .unwrap_or(true)
}

fn is_link_metadata(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;

        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

fn resolved_path(root: &Path, relative_path: &str) -> Option<PathBuf> {
    let relative = Path::new(relative_path);
    if relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return None;
    }
    Some(root.join(relative))
}

pub(crate) fn package_json_string_field(text: &str, field: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim_start();
        let Some(rest) = trimmed.strip_prefix('"') else {
            continue;
        };
        let Some((key, rest)) = rest.split_once('"') else {
            continue;
        };
        if key != field {
            continue;
        }
        let rest = rest.trim_start();
        let Some(rest) = rest.strip_prefix(':') else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(rest) = rest.strip_prefix('"') else {
            continue;
        };
        let value = rest.split('"').next().unwrap_or("");
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    None
}

fn toml_section_name(text: &str, sections: &[&str]) -> Option<String> {
    let mut active = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(section) = trimmed
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            active = sections
                .iter()
                .any(|candidate| section.trim().eq_ignore_ascii_case(candidate));
            continue;
        }
        if !active || trimmed.starts_with('#') {
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("name") else {
            continue;
        };
        if !(rest.starts_with(' ') || rest.starts_with('\t') || rest.starts_with('=')) {
            continue;
        }
        let Some(rest) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        let value = rest.trim_start();
        if value.starts_with('{') {
            // An inline table (for example a workspace-inherited name) is not
            // a plain package name.
            return None;
        }
        let value = if let Some(value) = value.strip_prefix('"') {
            value.split('"').next()
        } else if let Some(value) = value.strip_prefix('\'') {
            value.split('\'').next()
        } else {
            value.split_whitespace().next()
        };
        let Some(value) = value else {
            continue;
        };
        let value = value.trim();
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    None
}

fn requirements_count(text: &str) -> usize {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .count()
}

fn resolve_manifest_target(root: &Path, base: &str, target: &str) -> Option<(String, u64)> {
    let target_path = Path::new(target);
    if target_path.is_absolute() {
        return None;
    }

    let mut parts: Vec<String> = base
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(str::to_string)
        .collect();

    for component in target_path.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop()?;
            }
            _ => return None,
        }
    }

    if parts.is_empty() {
        return None;
    }

    let relative = parts.join("/");
    let full_path = root.join(&relative);
    if is_link(&full_path) {
        return None;
    }
    let metadata = fs::metadata(full_path).ok()?;
    if !metadata.is_file() {
        return None;
    }
    Some((relative, metadata.len()))
}

fn marker_regex() -> &'static Regex {
    static MARKER: OnceLock<Regex> = OnceLock::new();
    MARKER.get_or_init(|| Regex::new(r"\b(TODO|FIXME|HACK)\b").expect("valid marker regex"))
}

fn secret_assignment_regex() -> &'static Regex {
    static SECRET: OnceLock<Regex> = OnceLock::new();
    SECRET.get_or_init(|| {
        Regex::new(
            r"^\s*(?:(?:export|ENV|ARG)\s+)?[A-Z0-9_]*(?:KEY|SECRET|TOKEN|PASSWORD)[A-Z0-9_]*\s*=",
        )
        .expect("valid secret assignment regex")
    })
}

/// An `.env` line is only a line-level credential when its value is a
/// plausible literal. The file itself remains credential-bearing even when
/// every value is a placeholder, so the file-level fallback still applies.
///
/// `strict` is used outside environment files, where an uppercase constant is
/// often a limit, a URL or a call (`MAX_TOKENS = 4096`, `os.getenv(...)`).
fn env_assignment_is_plausible(line: &str, strict: bool) -> bool {
    if !secret_assignment_regex().is_match(line) {
        return false;
    }
    let Some((_, value)) = line.split_once('=') else {
        return false;
    };
    let raw = value.split('#').next().unwrap_or_default().trim();
    let quoted = raw.len() >= 2
        && (raw.starts_with('"') && raw.ends_with('"')
            || raw.starts_with('\'') && raw.ends_with('\''));
    let value = raw.trim_matches(|character| character == '"' || character == '\'');
    if value.is_empty() || !is_plausible_secret_value(value) {
        return false;
    }
    if !strict {
        return true;
    }
    let lower = value.to_ascii_lowercase();
    value.chars().count() >= 8
        && !value.chars().all(|character| character.is_ascii_digit())
        && !lower.starts_with("http://")
        && !lower.starts_with("https://")
        && !value.starts_with('/')
        && !value.starts_with("./")
        && !matches!(lower.as_str(), "true" | "false" | "null" | "none")
        && (quoted || !value.contains(['(', '[', '{', ' ']))
}

/// High-signal credential shapes that are recognisable without an assignment.
/// Every branch is a synthetic-testable prefix from a public provider format,
/// not a guess at entropy.
fn embedded_secret_regex() -> &'static Regex {
    static EMBEDDED: OnceLock<Regex> = OnceLock::new();
    EMBEDDED.get_or_init(|| {
        Regex::new(concat!(
            r"(?:AKIA|ASIA)[0-9A-Z]{16}",
            r"|gh[pousr]_[A-Za-z0-9]{20,}",
            r"|github_pat_[A-Za-z0-9_]{20,}",
            r"|xox[abprse]-[A-Za-z0-9-]{10,}",
            r"|xapp-[A-Za-z0-9-]{10,}",
            r"|(?:sk|rk)_live_[0-9A-Za-z]{16,}",
            r"|sk-ant-api\d\d-[A-Za-z0-9_-]{32,}",
            r"|sk-(?:proj-|svcacct-)?[A-Za-z0-9_-]{32,}",
            r"|sbp_[0-9a-f]{40}",
            r"|sb_secret_[A-Za-z0-9_-]{20,}",
            r"|AIza[0-9A-Za-z_-]{35}",
            r"|GOCSPX-[A-Za-z0-9_-]{20,}",
            r"|SG\.[A-Za-z0-9_-]{16,}\.[A-Za-z0-9_-]{16,}",
            r"|npm_[A-Za-z0-9]{36}",
            r"|eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}",
            r"|-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----",
            r"|(?:AccountKey|SharedAccessKey)=[A-Za-z0-9+/=]{30,}",
            r"|(?i:postgres(?:ql)?|mysql|mongodb(?:\+srv)?|redis|amqp|mssql)://[^:@/\s]*:[^@\s/]+@"
        ))
        .expect("valid embedded secret regex")
    })
}

/// Stripe test-mode keys. Reported separately so they rank below live keys.
fn stripe_test_key_regex() -> &'static Regex {
    static TEST_KEY: OnceLock<Regex> = OnceLock::new();
    TEST_KEY.get_or_init(|| {
        Regex::new(r"(?:sk|rk)_test_[0-9A-Za-z]{16,}").expect("valid stripe test key regex")
    })
}

/// `Password=...;` inside an ADO.NET or ODBC style connection string.
fn connection_string_password(line: &str) -> bool {
    static PASSWORD: OnceLock<Regex> = OnceLock::new();
    let regex = PASSWORD.get_or_init(|| {
        Regex::new(r#"(?i)(?:^|[;"'\s])(?:password|pwd)\s*=\s*(?P<value>[^;"'\s]+)\s*;"#)
            .expect("valid connection string regex")
    });
    regex.captures_iter(line).any(|captures| {
        captures
            .name("value")
            .is_some_and(|value| is_plausible_secret_value(value.as_str()))
    })
}

/// A quoted literal assigned to a credential-like name. The value itself is
/// never captured into evidence; it only decides whether the line is reported.
/// The name may itself be quoted, as in a JSON object or a Python dict.
fn literal_secret_assignment(line: &str) -> bool {
    static ASSIGNMENT: OnceLock<Regex> = OnceLock::new();
    let regex = ASSIGNMENT.get_or_init(|| {
        Regex::new(concat!(
            r#"(?i)(?:api[_-]?key|secret|token|password|passwd|pwd|access[_-]?key"#,
            r#"|client[_-]?secret|private[_-]?key)(?:[_-]?(?:key|base))?["']?\s*[:=]\s*"#,
            r#"(?P<value>"[^"\r\n]{8,}"|'[^'\r\n]{8,}')"#
        ))
        .expect("valid literal secret regex")
    });
    regex.captures_iter(line).any(|captures| {
        captures.name("value").is_some_and(|value| {
            is_plausible_secret_value(
                value
                    .as_str()
                    .trim_matches(|character| character == '"' || character == '\''),
            )
        })
    })
}

/// Unquoted YAML/TOML/`.ini` style assignments, such as `db_password: hunter2`.
/// Quoted values are handled by the literal matcher, which filters placeholders
/// more precisely.
fn unquoted_secret_assignment(line: &str) -> bool {
    static ASSIGNMENT: OnceLock<Regex> = OnceLock::new();
    let regex = ASSIGNMENT.get_or_init(|| {
        Regex::new(concat!(
            r#"(?i)^\s*(?:export\s+)?(?:[a-z0-9]+[_-])*(?:api[_-]?key|access[_-]?key"#,
            r#"|secret|token|password|passwd|pwd|client[_-]?secret|private[_-]?key)\s*[:=]\s*(?P<value>[^\s#'"]+)"#
        ))
        .expect("valid unquoted secret regex")
    });
    let Some(captures) = regex.captures(line) else {
        return false;
    };
    captures
        .name("value")
        .map(|value| is_plausible_secret_value(value.as_str().trim_end_matches([',', ';'])))
        .unwrap_or(false)
}

/// Rejects interpolation, documentation placeholders, and trivial values so a
/// template does not become an endless false positive. This is a noise filter,
/// not the redaction boundary: the matched value never leaves this function.
fn is_plausible_secret_value(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    const PLACEHOLDERS: &[&str] = &[
        "${",
        "{{",
        "<",
        "process.env",
        "os.environ",
        "changeme",
        "placeholder",
        "your_",
        "your-",
        "example",
        "dummy",
        "xxxx",
        "redacted",
        "****",
        "...",
        "replace_me",
        "replace-me",
    ];
    if PLACEHOLDERS.iter().any(|marker| lower.contains(marker)) {
        return false;
    }
    if matches!(value.chars().next(), Some('$' | '%' | '!' | '{')) {
        return false;
    }
    value.chars().count() >= 12
        || value.chars().any(|character| character.is_ascii_digit())
        || value
            .chars()
            .any(|character| !character.is_ascii_alphanumeric())
}

/// Manifest names are repository-controlled. Only a short package-identifier
/// shape is copied into an observation so a crafted name cannot resemble an
/// absolute path, a credential, or a multi-line payload.
fn manifest_label(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > MAX_MANIFEST_LABEL_CHARS {
        return None;
    }
    if !value.chars().all(|character| {
        character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | '@' | '/')
    }) {
        return None;
    }
    if value.starts_with('/')
        || value
            .split('/')
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return None;
    }
    Some(value.to_string())
}

fn format_utc_date(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    let year = year + if month <= 2 { 1 } else { 0 };
    (year, month as u32, day as u32)
}

#[cfg(test)]
mod tests;
