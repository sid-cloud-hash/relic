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

mod evidence;
mod git;
mod language;
mod manifests;
mod secrets;
mod structure;

pub use git::detect_git_activity;
pub(crate) use manifests::package_json_string_field;
pub(crate) use secrets::{is_credential_file_name, is_env_file_name, line_contains_credential};

use evidence::{
    extension_lower, file_name_lower, fingerprint_for, git_evidence, make_evidence,
    parent_relative, secret_evidence, EvidenceSite,
};
use language::{language_for_extension, LanguageDetector};
use manifests::{resolve_manifest_target, ManifestDetector};
use secrets::SecretDetector;
use structure::{
    is_conventional_entrypoint, is_generated_text, is_test_file, DocsDetector, EntrypointDetector,
    MarkerDetector, TestFileDetector,
};

#[cfg(test)]
use git::{git_pointer_target, read_bounded_tail, reflog_timestamp};
#[cfg(test)]
use secrets::secret_assignment_regex;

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

#[cfg(test)]
mod tests;
