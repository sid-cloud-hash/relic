//! Bounded local filesystem discovery for RE.LIC scans.
//!
//! The walker only reads directory metadata plus a small prefix of each file
//! (for binary sniffing). It never executes repository code, package scripts,
//! Git hooks, or network requests. Dependency and build-output directories are
//! skipped by an explicit list so a scan cannot wander into installed packages
//! or compiled artifacts.
//!
//! `.gitignore` semantics are intentionally not composed here: the explicit
//! skip list covers the dependency/output directories required by the scan
//! contract, while full gitignore negation handling would add a second walker
//! with different hidden-file defaults (and would hide `.env.example`, which
//! the detector fixture must observe).

use std::cell::Cell;
use std::collections::HashSet;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use walkdir::{DirEntry, WalkDir};

/// Prefix size used for binary sniffing. It is intentionally small so a scan
/// never reads more than 8 KiB simply to classify a file.
const BINARY_SNIFF_BYTES: u64 = 8 * 1024;

const MAX_EXCLUSIONS: usize = 32;
const MAX_EXCLUSION_CHARS: usize = 128;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(150);

/// Dependency, VCS, and build-output directories skipped at every depth.
const SKIPPED_DIRECTORIES: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".next",
    ".nuxt",
    ".svelte-kit",
    "coverage",
    ".venv",
    "venv",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".gradle",
    ".turbo",
    ".cache",
    "vendor",
];

/// Operating-system metadata files that carry no project meaning.
const SKIPPED_FILES: &[&str] = &[".ds_store", "thumbs.db", "desktop.ini"];

/// Hard bounds applied to one local scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanLimits {
    pub max_files: usize,
    pub max_file_bytes: u64,
    pub max_total_bytes: u64,
    pub max_depth: usize,
    pub max_entries: usize,
    pub max_elapsed: Duration,
}

impl ScanLimits {
    /// Small limits suitable for the miniature fixture repository.
    pub fn for_test() -> Self {
        Self {
            max_files: 64,
            max_file_bytes: 64 * 1024,
            max_total_bytes: 1024 * 1024,
            max_depth: 8,
            max_entries: 4_096,
            max_elapsed: Duration::from_secs(5),
        }
    }
}

impl Default for ScanLimits {
    fn default() -> Self {
        Self {
            max_files: 5_000,
            max_file_bytes: 1024 * 1024,
            max_total_bytes: 64 * 1024 * 1024,
            max_depth: 32,
            max_entries: 50_000,
            max_elapsed: Duration::from_secs(30),
        }
    }
}

/// User-selected scan refinements. Built-in dependency and build-output
/// exclusions always apply; entries here are additive.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScanOptions {
    exclusions: Vec<Exclusion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Exclusion {
    /// Lowercased path segments. Matching is case-insensitive so a Windows
    /// scan behaves the same as it does on a case-sensitive filesystem.
    segments: Vec<String>,
}

impl ScanOptions {
    /// Build options from user-provided names or root-relative paths.
    ///
    /// A single segment (`generated`) matches that name at any depth. A
    /// multi-segment entry (`docs/generated`) matches from the scan root.
    /// Entries are names only: globs and separators other than `/` are not
    /// interpreted.
    pub fn from_exclusions(entries: Vec<String>) -> Result<Self, ScanOptionsError> {
        if entries.len() > MAX_EXCLUSIONS {
            return Err(ScanOptionsError::TooManyExclusions);
        }

        let mut exclusions = Vec::new();
        let mut seen = HashSet::new();
        for entry in entries {
            let trimmed = entry.trim();
            if trimmed.is_empty() {
                return Err(ScanOptionsError::EmptyExclusion);
            }
            if trimmed.chars().count() > MAX_EXCLUSION_CHARS {
                return Err(ScanOptionsError::ExclusionTooLong);
            }
            if trimmed.contains('\\') || trimmed.contains(':') {
                return Err(ScanOptionsError::UnsupportedCharacter);
            }
            if trimmed.chars().any(char::is_control) {
                return Err(ScanOptionsError::UnsupportedCharacter);
            }
            if trimmed.starts_with('/') || Path::new(trimmed).is_absolute() {
                return Err(ScanOptionsError::AbsoluteExclusion);
            }

            let mut segments = Vec::new();
            for segment in trimmed.split('/') {
                if segment.is_empty() || segment == "." || segment == ".." {
                    return Err(ScanOptionsError::InvalidSegment);
                }
                segments.push(segment.to_lowercase());
            }
            if seen.insert(segments.join("/")) {
                exclusions.push(Exclusion { segments });
            }
        }

        Ok(Self { exclusions })
    }

    pub(crate) fn excludes(&self, relative_path: &str) -> bool {
        if self.exclusions.is_empty() {
            return false;
        }
        let lower = relative_path.to_lowercase();
        let components: Vec<&str> = lower.split('/').collect();
        self.exclusions.iter().any(|exclusion| {
            if exclusion.segments.len() == 1 {
                return components
                    .iter()
                    .any(|component| *component == exclusion.segments[0].as_str());
            }
            components.len() >= exclusion.segments.len()
                && components
                    .iter()
                    .zip(exclusion.segments.iter())
                    .all(|(component, segment)| *component == segment.as_str())
        })
    }
}

/// Path-free validation failures for `ScanOptions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanOptionsError {
    TooManyExclusions,
    EmptyExclusion,
    ExclusionTooLong,
    AbsoluteExclusion,
    UnsupportedCharacter,
    InvalidSegment,
}

impl fmt::Display for ScanOptionsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScanOptionsError::TooManyExclusions => {
                formatter.write_str("At most 32 exclusions can be applied to one scan.")
            }
            ScanOptionsError::EmptyExclusion => {
                formatter.write_str("An exclusion cannot be empty.")
            }
            ScanOptionsError::ExclusionTooLong => {
                formatter.write_str("An exclusion is longer than 128 characters.")
            }
            ScanOptionsError::AbsoluteExclusion => {
                formatter.write_str("Exclusions must be relative to the selected folder.")
            }
            ScanOptionsError::UnsupportedCharacter => {
                formatter.write_str("An exclusion contains an unsupported character.")
            }
            ScanOptionsError::InvalidSegment => {
                formatter.write_str("An exclusion contains an empty or dot path segment.")
            }
        }
    }
}

impl std::error::Error for ScanOptionsError {}

/// Phase of a scan visible to progress observers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanPhase {
    Discovering,
    Analyzing,
}

/// Path-free progress snapshot. Counts describe work completed so far; they
/// never contain file names or absolute paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanProgress {
    pub phase: ScanPhase,
    pub entries_seen: usize,
    pub files_found: usize,
    /// Total files to analyze, or 0 while discovery has not finished.
    pub total_files: usize,
    pub bytes_found: u64,
    pub elapsed: Duration,
}

/// Counters describing what discovery included and deliberately skipped.
/// Exclusions requested by the user are not truncation and do not make a
/// result partial.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiscoveryStats {
    pub entries_seen: usize,
    pub files_found: usize,
    pub files_included: usize,
    pub files_skipped_large: usize,
    pub files_skipped_excluded: usize,
    pub directories_excluded: usize,
    pub links_skipped: usize,
    pub unreadable_entries: usize,
    pub paths_skipped_non_utf8: usize,
    pub paths_skipped_control: usize,
    pub duplicate_paths_skipped: usize,
    pub bytes_included: u64,
}

/// A regular file discovered below the scan root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredFile {
    /// Forward-slash path relative to the scan root, always valid UTF-8.
    pub relative_path: String,
    pub size_bytes: u64,
    pub is_symlink: bool,
    pub is_binary: bool,
}

/// Bounded discovery output. `partial` is true when the scan stopped early or
/// skipped content because a limit (or an unreadable entry) was encountered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryResult {
    pub files: Vec<DiscoveredFile>,
    pub partial: bool,
    pub limits: ScanLimits,
    pub stats: DiscoveryStats,
}

/// Safe, path-free scan errors for command/DTO boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanError {
    RootNotAbsolute,
    RootNotFound,
    RootInaccessible,
    RootNotDirectory,
    RootIsLink,
    InvalidOptions(ScanOptionsError),
    Cancelled,
}

impl fmt::Display for ScanError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScanError::RootNotAbsolute => {
                formatter.write_str("The scan root is not an absolute path.")
            }
            ScanError::RootNotFound => formatter.write_str("The scan root does not exist."),
            ScanError::RootInaccessible => {
                formatter.write_str("The scan root could not be accessed.")
            }
            ScanError::RootNotDirectory => formatter.write_str("The scan root is not a directory."),
            ScanError::RootIsLink => {
                formatter.write_str("The scan root is a symbolic link, which is not supported.")
            }
            ScanError::InvalidOptions(error) => write!(formatter, "{error}"),
            ScanError::Cancelled => formatter.write_str("The scan was cancelled."),
        }
    }
}

impl std::error::Error for ScanError {}

/// A request's view of scan cancellation. Generations are monotonic, so a
/// cancel aimed at an earlier request cannot stop a later one, and a cancel
/// that lands while a request waits for the service is never lost. The counter
/// is shared through an `Arc` so this handle can move onto a worker thread.
pub struct ScanCancellation {
    generation: u64,
    cancelled_through: Arc<AtomicU64>,
}

impl ScanCancellation {
    pub fn new(generation: u64, cancelled_through: Arc<AtomicU64>) -> Self {
        Self {
            generation,
            cancelled_through,
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled_through.load(Ordering::Relaxed) >= self.generation
    }
}

/// Walk `root` without following links, returning deterministic file metadata.
pub fn discover(root: &Path, limits: ScanLimits) -> Result<DiscoveryResult, ScanError> {
    discover_with_options(root, limits, &ScanOptions::default(), None, None)
}

/// Walk `root` and stop as soon as `cancelled` is set.
pub fn discover_with_cancel(
    root: &Path,
    limits: ScanLimits,
    cancelled: Option<&ScanCancellation>,
) -> Result<DiscoveryResult, ScanError> {
    discover_with_options(root, limits, &ScanOptions::default(), cancelled, None)
}

/// Walk `root` with explicit exclusions, cooperative cancellation, and an
/// optional progress observer.
///
/// The root itself must be an absolute path, a real directory, and not a
/// symbolic link. Every path placed in the result is valid UTF-8 and relative
/// to the canonicalized root, so no artifact can carry a host path.
pub fn discover_with_options(
    root: &Path,
    limits: ScanLimits,
    options: &ScanOptions,
    cancelled: Option<&ScanCancellation>,
    mut progress: Option<&mut dyn FnMut(ScanProgress)>,
) -> Result<DiscoveryResult, ScanError> {
    if !root.is_absolute() {
        return Err(ScanError::RootNotAbsolute);
    }

    let root_metadata = fs::symlink_metadata(root).map_err(map_root_error)?;
    if root_metadata.file_type().is_symlink() || is_reparse_point(&root_metadata) {
        return Err(ScanError::RootIsLink);
    }
    if !root_metadata.is_dir() {
        return Err(ScanError::RootNotDirectory);
    }

    let canonical_root = fs::canonicalize(root).map_err(map_root_error)?;
    let canonical_metadata = fs::metadata(&canonical_root).map_err(map_root_error)?;
    if !canonical_metadata.is_dir() {
        return Err(ScanError::RootNotDirectory);
    }

    let mut files = Vec::new();
    let mut stats = DiscoveryStats::default();
    let mut partial = false;
    let mut total_bytes = 0u64;
    let mut visited_entries = 0usize;
    let mut seen_paths = HashSet::new();
    let started = Instant::now();
    let mut last_progress = started;
    let depth_exceeded = Cell::new(false);
    let forced_partial = Cell::new(false);
    let links_pruned = Cell::new(0usize);
    let excluded_directories = Cell::new(0usize);
    let non_utf8_directories = Cell::new(0usize);
    let unreadable_directories = Cell::new(0usize);
    let filtered_entries = Cell::new(0usize);

    emit_progress(
        &mut progress,
        ScanPhase::Discovering,
        &stats,
        started.elapsed(),
    );

    // No walkdir sort: it reads a whole directory into memory before yielding,
    // so the budgets below could not stop inside one huge directory. Results
    // are sorted after the walk. shortcut: when a limit truncates the walk,
    // which files made it in follows the OS listing order; sort per directory
    // in bounded batches if partial scans must be reproducible across machines.
    let walker = WalkDir::new(&canonical_root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            // Pruned entries never reach the loop below, so the budgets are
            // applied here as well.
            filtered_entries.set(filtered_entries.get() + 1);
            if entry.depth() > 0
                && (filtered_entries.get() > limits.max_entries
                    || started.elapsed() >= limits.max_elapsed
                    || cancelled.is_some_and(ScanCancellation::is_cancelled))
            {
                forced_partial.set(true);
                return false;
            }
            if entry.depth() > limits.max_depth {
                depth_exceeded.set(true);
                return false;
            }
            if entry.depth() == 0 {
                return true;
            }
            let metadata = match fs::symlink_metadata(entry.path()) {
                Ok(metadata) => metadata,
                Err(_) => {
                    unreadable_directories.set(unreadable_directories.get() + 1);
                    forced_partial.set(true);
                    return false;
                }
            };
            if metadata.file_type().is_symlink() || is_reparse_point(&metadata) {
                links_pruned.set(links_pruned.get() + 1);
                return false;
            }
            // A linked worktree stores `.git` as a pointer file, so the skip
            // check must not depend on the entry being a directory.
            if is_skipped_entry(entry) {
                return false;
            }
            if metadata.is_dir() {
                let Some(relative) = relative_forward_slash(entry.path(), &canonical_root) else {
                    forced_partial.set(true);
                    non_utf8_directories.set(non_utf8_directories.get() + 1);
                    return false;
                };
                if options.excludes(&relative) {
                    excluded_directories.set(excluded_directories.get() + 1);
                    return false;
                }
            }
            true
        });

    for item in walker {
        if cancelled.is_some_and(ScanCancellation::is_cancelled) {
            return Err(ScanError::Cancelled);
        }
        if started.elapsed() >= limits.max_elapsed {
            partial = true;
            break;
        }
        if visited_entries >= limits.max_entries {
            partial = true;
            break;
        }

        let entry = match item {
            Ok(entry) => entry,
            // A failure at depth 0 means the selected root itself could not be
            // listed; an empty "partial" artifact would misrepresent that.
            Err(error) if error.depth() == 0 => return Err(ScanError::RootInaccessible),
            Err(_) => {
                partial = true;
                stats.unreadable_entries += 1;
                continue;
            }
        };
        visited_entries += 1;
        stats.entries_seen = visited_entries;

        let raw_metadata = match fs::symlink_metadata(entry.path()) {
            Ok(metadata) => metadata,
            Err(_) => {
                partial = true;
                stats.unreadable_entries += 1;
                continue;
            }
        };
        let file_type = raw_metadata.file_type();
        if file_type.is_symlink() || is_reparse_point(&raw_metadata) {
            stats.links_skipped += 1;
            continue;
        }
        if !file_type.is_file() {
            continue;
        }

        stats.files_found += 1;

        if files.len() >= limits.max_files {
            partial = true;
            break;
        }

        let Some(relative_path) = relative_forward_slash(entry.path(), &canonical_root) else {
            partial = true;
            stats.paths_skipped_non_utf8 += 1;
            continue;
        };
        if options.excludes(&relative_path) {
            stats.files_skipped_excluded += 1;
            continue;
        }
        // Evidence paths are persisted and displayed; a control character in a
        // repository-controlled name is not representable safely, and one such
        // file must not make the whole artifact fail privacy validation.
        if relative_path.chars().any(char::is_control) {
            partial = true;
            stats.paths_skipped_control += 1;
            continue;
        }
        if !seen_paths.insert(relative_path.clone()) {
            stats.duplicate_paths_skipped += 1;
            continue;
        }

        let size_bytes = raw_metadata.len();

        if size_bytes > limits.max_file_bytes {
            // The detector layer may only read up to `max_file_bytes`, so an
            // oversized file cannot be observed completely.
            partial = true;
            stats.files_skipped_large += 1;
            continue;
        }

        if total_bytes.saturating_add(size_bytes) > limits.max_total_bytes {
            partial = true;
            break;
        }

        let is_binary = match sniff_binary(entry.path(), limits.max_file_bytes) {
            Ok(is_binary) => is_binary,
            Err(_) => {
                partial = true;
                stats.unreadable_entries += 1;
                continue;
            }
        };

        total_bytes = total_bytes.saturating_add(size_bytes);
        stats.files_included += 1;
        stats.bytes_included = total_bytes;
        files.push(DiscoveredFile {
            relative_path,
            size_bytes,
            is_symlink: false,
            is_binary,
        });

        if last_progress.elapsed() >= PROGRESS_INTERVAL {
            emit_progress(
                &mut progress,
                ScanPhase::Discovering,
                &stats,
                started.elapsed(),
            );
            last_progress = Instant::now();
        }
    }

    if cancelled.is_some_and(ScanCancellation::is_cancelled) {
        return Err(ScanError::Cancelled);
    }
    if depth_exceeded.get() {
        partial = true;
    }
    if forced_partial.get() {
        partial = true;
    }
    stats.links_skipped += links_pruned.get();
    stats.directories_excluded += excluded_directories.get();
    stats.paths_skipped_non_utf8 += non_utf8_directories.get();
    stats.unreadable_entries += unreadable_directories.get();

    files.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));

    emit_progress(
        &mut progress,
        ScanPhase::Discovering,
        &stats,
        started.elapsed(),
    );

    Ok(DiscoveryResult {
        files,
        partial,
        limits,
        stats,
    })
}

fn emit_progress(
    progress: &mut Option<&mut dyn FnMut(ScanProgress)>,
    phase: ScanPhase,
    stats: &DiscoveryStats,
    elapsed: Duration,
) {
    if let Some(callback) = progress.as_mut() {
        callback(ScanProgress {
            phase,
            entries_seen: stats.entries_seen,
            files_found: stats.files_included,
            total_files: 0,
            bytes_found: stats.bytes_included,
            elapsed,
        });
    }
}

/// Stable, non-reversible fingerprint for evidence rows. It deliberately uses
/// only the relative path and size, never file content or a secret value.
pub fn file_fingerprint(file: &DiscoveredFile) -> String {
    fingerprint_for(&file.relative_path, file.size_bytes)
}

/// Same fingerprint derivation for callers that only know a relative path and
/// a current size, such as the bounded preview reader verifying that the file
/// has not changed since the scan.
pub fn fingerprint_for(relative_path: &str, size_bytes: u64) -> String {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

    let mut hash = FNV_OFFSET;
    for byte in relative_path
        .as_bytes()
        .iter()
        .copied()
        .chain(size_bytes.to_le_bytes().iter().copied())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    format!("{hash:016x}")
}

fn map_root_error(error: io::Error) -> ScanError {
    match error.kind() {
        io::ErrorKind::NotFound => ScanError::RootNotFound,
        io::ErrorKind::PermissionDenied => ScanError::RootInaccessible,
        io::ErrorKind::NotADirectory => ScanError::RootNotDirectory,
        _ => ScanError::RootInaccessible,
    }
}

fn is_skipped_entry(entry: &DirEntry) -> bool {
    let Some(name) = entry.file_name().to_str() else {
        return false;
    };
    if name.eq_ignore_ascii_case(".git") {
        return true;
    }
    if entry.file_type().is_dir() {
        return SKIPPED_DIRECTORIES
            .iter()
            .any(|skipped| name.eq_ignore_ascii_case(skipped));
    }
    entry.file_type().is_file()
        && SKIPPED_FILES
            .iter()
            .any(|skipped| name.eq_ignore_ascii_case(skipped))
}

fn sniff_binary(path: &Path, max_file_bytes: u64) -> io::Result<bool> {
    let mut prefix = Vec::new();
    let read_cap = max_file_bytes.min(BINARY_SNIFF_BYTES);
    File::open(path)?.take(read_cap).read_to_end(&mut prefix)?;
    Ok(prefix.contains(&0))
}

/// Convert a discovered path to a root-relative forward-slash string.
///
/// Returns `None` when any component is not valid UTF-8. Falling back to a
/// lossy conversion would let two different names collapse to one evidence
/// path and would produce a path the scanner cannot reopen safely.
fn relative_forward_slash(path: &Path, root: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    let mut segments = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(part) => segments.push(part.to_str()?.to_string()),
            _ => return None,
        }
    }
    if segments.is_empty() {
        return None;
    }
    Some(segments.join("/"))
}

#[cfg(windows)]
fn is_reparse_point(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_reparse_point(_metadata: &fs::Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};
    use uuid::Uuid;

    fn fixture_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/relic-mini-repo")
    }

    fn temp_root(label: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("relic-discovery-{label}-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).expect("create temp scan root");
        root
    }

    #[test]
    fn discovery_skips_dependency_output_and_does_not_follow_symlinks() {
        let result = discover(&fixture_root(), ScanLimits::for_test()).unwrap();
        assert!(result
            .files
            .iter()
            .all(|file| !file.relative_path.starts_with("node_modules/")));
        assert!(result.files.iter().all(|file| !file.is_symlink));
    }

    #[test]
    fn discovery_lists_fixture_files_with_relative_forward_slash_paths() {
        let result = discover(&fixture_root(), ScanLimits::for_test()).unwrap();
        let paths: Vec<&str> = result
            .files
            .iter()
            .map(|file| file.relative_path.as_str())
            .collect();

        for expected in [
            "package.json",
            "README.md",
            "src/client.ts",
            "src/client.test.ts",
            ".env.example",
        ] {
            assert!(paths.contains(&expected), "missing {expected} in {paths:?}");
        }
        assert!(!result.partial);
        assert_eq!(result.limits, ScanLimits::for_test());
        assert_eq!(result.stats.files_included, result.files.len());
        assert!(result.stats.files_found >= result.stats.files_included);
        assert!(result.stats.bytes_included > 0);
        assert_eq!(result.stats.paths_skipped_non_utf8, 0);
        assert!(result
            .files
            .iter()
            .all(|file| !file.relative_path.contains('\\')));
        assert!(result
            .files
            .iter()
            .all(|file| !file.relative_path.starts_with('/')));
        assert!(result
            .files
            .iter()
            .all(|file| !file.relative_path.contains(":/")));
    }

    #[test]
    fn discovery_marks_partial_when_the_file_limit_is_hit() {
        let limits = ScanLimits {
            max_files: 1,
            ..ScanLimits::for_test()
        };
        let result = discover(&fixture_root(), limits).unwrap();

        assert!(result.partial);
        assert_eq!(result.files.len(), 1);
    }

    #[test]
    fn discovery_marks_partial_when_the_byte_limit_is_hit() {
        let limits = ScanLimits {
            max_total_bytes: 1,
            ..ScanLimits::for_test()
        };
        let result = discover(&fixture_root(), limits).unwrap();

        assert!(result.partial);
        assert!(result.files.is_empty());
    }

    #[test]
    fn discovery_marks_partial_when_the_entry_budget_is_hit() {
        let root = temp_root("entries");
        for index in 0..20 {
            fs::create_dir_all(root.join(format!("empty-{index}"))).unwrap();
        }
        let limits = ScanLimits {
            max_entries: 5,
            ..ScanLimits::for_test()
        };

        let result = discover(&root, limits).unwrap();
        assert!(result.partial);
        assert!(result.files.is_empty());

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn pruned_entries_count_against_the_entry_budget() {
        let root = temp_root("pruned-entries");
        for name in ["node_modules", "target", "dist", "build", ".next", ".nuxt"] {
            fs::create_dir_all(root.join(name)).unwrap();
        }
        fs::write(root.join("main.ts"), "export const a = 1;\n").unwrap();
        let limits = ScanLimits {
            max_entries: 4,
            ..ScanLimits::for_test()
        };

        let result = discover(&root, limits).unwrap();
        assert!(result.partial);
        assert!(result.stats.entries_seen <= 4);

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn discovery_marks_partial_when_the_time_budget_is_already_spent() {
        let limits = ScanLimits {
            max_elapsed: Duration::ZERO,
            ..ScanLimits::for_test()
        };
        let result = discover(&fixture_root(), limits).unwrap();

        assert!(result.partial);
        assert!(result.files.is_empty());
    }

    #[test]
    fn discovery_keeps_a_regular_file_named_like_a_skipped_directory() {
        let root = temp_root("named-target");
        fs::write(root.join("target"), "a source file\n").unwrap();
        fs::write(root.join("README.md"), "# hi\n").unwrap();

        let result = discover(&root, ScanLimits::for_test()).unwrap();
        let paths: Vec<&str> = result
            .files
            .iter()
            .map(|file| file.relative_path.as_str())
            .collect();
        assert!(paths.contains(&"target"));

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn discovery_skips_linked_files_and_directories_when_links_can_be_created() {
        let root = temp_root("links");
        let outside = temp_root("links-outside");
        fs::write(outside.join("secret.txt"), "outside content\n").unwrap();
        fs::write(root.join("local.txt"), "local content\n").unwrap();
        let linked_file = root.join("linked-file.txt");
        let linked_dir = root.join("linked-dir");

        #[cfg(windows)]
        {
            use std::os::windows::fs::{symlink_dir, symlink_file};
            if symlink_file(outside.join("secret.txt"), &linked_file).is_err()
                || symlink_dir(&outside, &linked_dir).is_err()
            {
                fs::remove_dir_all(&root).ok();
                fs::remove_dir_all(&outside).ok();
                return;
            }
        }
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::symlink;
            if symlink(outside.join("secret.txt"), &linked_file).is_err()
                || symlink(&outside, &linked_dir).is_err()
            {
                fs::remove_dir_all(&root).ok();
                fs::remove_dir_all(&outside).ok();
                return;
            }
        }

        let result = discover(&root, ScanLimits::for_test()).unwrap();
        let paths: Vec<&str> = result
            .files
            .iter()
            .map(|file| file.relative_path.as_str())
            .collect();
        assert_eq!(paths, vec!["local.txt"]);

        fs::remove_dir_all(&root).ok();
        fs::remove_dir_all(&outside).ok();
    }

    #[test]
    fn discovery_marks_partial_and_prunes_below_the_depth_limit() {
        let limits = ScanLimits {
            max_depth: 1,
            ..ScanLimits::for_test()
        };
        let result = discover(&fixture_root(), limits).unwrap();

        assert!(result.partial);
        assert!(result
            .files
            .iter()
            .all(|file| !file.relative_path.starts_with("src/")));
        assert!(result
            .files
            .iter()
            .any(|file| file.relative_path == "README.md"));
    }

    #[test]
    fn discovery_rejects_missing_roots_and_non_directories() {
        let missing = fixture_root().join("does-not-exist");
        assert!(matches!(
            discover(&missing, ScanLimits::for_test()),
            Err(ScanError::RootNotFound)
        ));

        let file = fixture_root().join("package.json");
        assert!(matches!(
            discover(&file, ScanLimits::for_test()),
            Err(ScanError::RootNotDirectory)
        ));

        assert!(matches!(
            discover(Path::new("relative-root"), ScanLimits::for_test()),
            Err(ScanError::RootNotAbsolute)
        ));
    }

    #[test]
    fn discovery_rejects_a_linked_root_when_links_can_be_created() {
        let outside = temp_root("linked-root-target");
        fs::write(outside.join("README.md"), "# hi\n").unwrap();
        let linked_root =
            std::env::temp_dir().join(format!("relic-discovery-linked-root-{}", Uuid::new_v4()));

        #[cfg(windows)]
        let created = std::os::windows::fs::symlink_dir(&outside, &linked_root).is_ok();
        #[cfg(not(windows))]
        let created = std::os::unix::fs::symlink(&outside, &linked_root).is_ok();

        if created {
            assert!(matches!(
                discover(&linked_root, ScanLimits::for_test()),
                Err(ScanError::RootIsLink)
            ));
            fs::remove_file(&linked_root).ok();
        }

        fs::remove_dir_all(&outside).ok();
    }

    #[test]
    fn discovery_skips_build_outputs_and_flags_binary_files() {
        let root = temp_root("skip");
        fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
        fs::create_dir_all(root.join("target/debug")).unwrap();
        fs::create_dir_all(root.join("dist")).unwrap();
        fs::create_dir_all(root.join("build")).unwrap();
        fs::create_dir_all(root.join(".next/cache")).unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(root.join(".venv/lib")).unwrap();
        fs::create_dir_all(root.join("__pycache__")).unwrap();
        fs::create_dir_all(root.join("coverage")).unwrap();
        fs::create_dir_all(root.join("vendor/pkg")).unwrap();
        fs::create_dir_all(root.join("assets")).unwrap();

        fs::write(root.join("node_modules/pkg/index.js"), "ignore me").unwrap();
        fs::write(root.join("target/debug/app.exe"), "ignore me").unwrap();
        fs::write(root.join("dist/out.js"), "ignore me").unwrap();
        fs::write(root.join("build/out.js"), "ignore me").unwrap();
        fs::write(root.join(".next/cache/data"), "ignore me").unwrap();
        fs::write(root.join(".git/config"), "ignore me").unwrap();
        fs::write(root.join(".venv/lib/site.py"), "ignore me").unwrap();
        fs::write(root.join("__pycache__/mod.pyc"), "ignore me").unwrap();
        fs::write(root.join("coverage/report.html"), "ignore me").unwrap();
        fs::write(root.join("vendor/pkg/lib.rs"), "ignore me").unwrap();
        fs::write(root.join(".DS_Store"), "ignore me").unwrap();
        fs::write(root.join("assets/logo.bin"), [0u8, 159, 146, 150]).unwrap();
        fs::write(root.join("src_main.rs"), "fn main() {}\n").unwrap();

        let result = discover(&root, ScanLimits::for_test()).unwrap();
        let paths: Vec<&str> = result
            .files
            .iter()
            .map(|file| file.relative_path.as_str())
            .collect();

        assert_eq!(paths, vec!["assets/logo.bin", "src_main.rs"]);
        assert!(result.files[0].is_binary);
        assert!(!result.files[1].is_binary);
        assert!(!result.partial);

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn discovery_skips_a_git_pointer_file() {
        let root = temp_root("git-file");
        fs::write(root.join(".git"), "gitdir: ../actual-git-dir\n").unwrap();
        fs::write(root.join("README.md"), "# hi\n").unwrap();

        let result = discover(&root, ScanLimits::for_test()).unwrap();
        assert!(result.files.iter().all(|file| file.relative_path != ".git"));
        assert_eq!(result.files.len(), 1);

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn discovery_never_reads_more_than_the_per_file_limit() {
        let root = temp_root("oversized");
        fs::write(root.join("small.txt"), b"abc").unwrap();
        fs::write(root.join("large.txt"), vec![b'a'; 128]).unwrap();

        let limits = ScanLimits {
            max_file_bytes: 16,
            max_total_bytes: 4096,
            ..ScanLimits::for_test()
        };
        let result = discover(&root, limits).unwrap();

        assert!(result.partial);
        assert!(result
            .files
            .iter()
            .all(|file| file.relative_path != "large.txt"));
        assert!(result.files.iter().all(|file| file.size_bytes <= 16));

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn scan_error_display_is_safe_and_has_no_root_path() {
        let error = discover(Path::new("relic-missing-root"), ScanLimits::for_test()).unwrap_err();
        let text = format!("{error} {error:?}");
        assert!(!text.contains("relic-missing-root"));
        assert!(!text.contains(":\\"));
    }

    #[test]
    fn a_cancelled_discovery_stops_without_partial_output() {
        let cancelled_through = Arc::new(AtomicU64::new(1));
        let cancellation = ScanCancellation::new(1, Arc::clone(&cancelled_through));

        let error =
            discover_with_cancel(&fixture_root(), ScanLimits::for_test(), Some(&cancellation))
                .unwrap_err();

        assert_eq!(error, ScanError::Cancelled);
        assert!(!format!("{error:?}").contains(":\\"));
    }

    #[test]
    fn a_later_generation_is_not_cancelled_by_an_earlier_request() {
        let cancelled_through = Arc::new(AtomicU64::new(1));

        assert!(ScanCancellation::new(1, Arc::clone(&cancelled_through)).is_cancelled());
        assert!(!ScanCancellation::new(2, cancelled_through).is_cancelled());
    }

    #[test]
    fn exclusions_prune_matching_directories_and_files_case_insensitively() {
        let root = temp_root("exclusions");
        fs::create_dir_all(root.join("src/generated")).unwrap();
        fs::create_dir_all(root.join("docs")).unwrap();
        fs::create_dir_all(root.join("docs/generated")).unwrap();
        fs::write(root.join("src/main.ts"), "export const a = 1;\n").unwrap();
        fs::write(root.join("src/generated/types.ts"), "export type A = 1;\n").unwrap();
        fs::write(root.join("docs/guide.md"), "# Guide\n").unwrap();
        fs::write(root.join("docs/generated/api.md"), "# API\n").unwrap();
        fs::write(root.join("README.md"), "# Readme\n").unwrap();

        let options = ScanOptions::from_exclusions(vec![
            "GENERATED".to_string(),
            "docs/generated".to_string(),
            "readme.md".to_string(),
        ])
        .unwrap();
        let result =
            discover_with_options(&root, ScanLimits::for_test(), &options, None, None).unwrap();
        let paths: Vec<&str> = result
            .files
            .iter()
            .map(|file| file.relative_path.as_str())
            .collect();

        assert_eq!(paths, vec!["docs/guide.md", "src/main.ts"]);
        assert_eq!(result.stats.directories_excluded, 2);
        assert_eq!(result.stats.files_skipped_excluded, 1);
        assert!(!result.partial);
        assert_eq!(result.stats.files_included, result.files.len());

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn scan_options_reject_unsafe_or_ambiguous_exclusions() {
        for entries in [
            vec![String::new()],
            vec!["/etc".to_string()],
            vec!["..".to_string()],
            vec!["docs/../private".to_string()],
            vec!["docs//private".to_string()],
            vec!["docs\\private".to_string()],
            vec!["C:private".to_string()],
            vec!["bad\nname".to_string()],
            vec!["a".repeat(MAX_EXCLUSION_CHARS + 1)],
            (0..=MAX_EXCLUSIONS)
                .map(|index| format!("entry-{index}"))
                .collect(),
        ] {
            assert!(
                ScanOptions::from_exclusions(entries.clone()).is_err(),
                "expected rejection of {entries:?}"
            );
        }

        assert_eq!(
            ScanOptions::from_exclusions(vec![String::new()]),
            Err(ScanOptionsError::EmptyExclusion)
        );
        assert_eq!(
            ScanOptions::from_exclusions(vec!["docs/../private".to_string()]),
            Err(ScanOptionsError::InvalidSegment)
        );
        assert_eq!(
            ScanOptions::from_exclusions(vec!["/etc".to_string()]),
            Err(ScanOptionsError::AbsoluteExclusion)
        );
    }

    #[test]
    fn duplicate_exclusions_collapse_to_one_entry() {
        let options = ScanOptions::from_exclusions(vec![
            "SRC".to_string(),
            "src".to_string(),
            " assets ".to_string(),
        ])
        .unwrap();

        assert_eq!(options.exclusions.len(), 2);
    }

    #[test]
    fn discovery_preserves_unusual_but_valid_unicode_names() {
        let root = temp_root("unicode-names");
        for name in ["space name.txt", "emoji-🙂.md", "hash#file$.ts"] {
            fs::write(root.join(name), "content\n").unwrap();
        }

        let result = discover(&root, ScanLimits::for_test()).unwrap();
        let paths: Vec<&str> = result
            .files
            .iter()
            .map(|file| file.relative_path.as_str())
            .collect();

        assert_eq!(
            paths,
            vec!["emoji-🙂.md", "hash#file$.ts", "space name.txt"]
        );
        assert_eq!(result.stats.paths_skipped_non_utf8, 0);

        fs::remove_dir_all(&root).ok();
    }

    #[cfg(unix)]
    #[test]
    fn discovery_skips_non_utf8_names_instead_of_collapsing_them() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let root = temp_root("non-utf8");
        let invalid = OsString::from_vec(vec![b'n', b'o', b'n', 0x80, b'.', b't', b'x', b't']);
        fs::write(root.join(&invalid), "content\n").unwrap();
        fs::write(root.join("valid.txt"), "content\n").unwrap();

        let result = discover(&root, ScanLimits::for_test()).unwrap();
        let paths: Vec<&str> = result
            .files
            .iter()
            .map(|file| file.relative_path.as_str())
            .collect();

        assert_eq!(paths, vec!["valid.txt"]);
        assert_eq!(result.stats.paths_skipped_non_utf8, 1);
        assert!(result.partial);

        fs::remove_dir_all(&root).ok();
    }

    #[cfg(unix)]
    #[test]
    fn discovery_skips_control_characters_in_names_without_failing_the_scan() {
        let root = temp_root("control-name");
        fs::write(root.join("odd\nname.txt"), "content\n").unwrap();
        fs::write(root.join("valid.txt"), "content\n").unwrap();

        let result = discover(&root, ScanLimits::for_test()).unwrap();
        let paths: Vec<&str> = result
            .files
            .iter()
            .map(|file| file.relative_path.as_str())
            .collect();

        assert_eq!(paths, vec!["valid.txt"]);
        assert_eq!(result.stats.paths_skipped_control, 1);
        assert!(result.partial);

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn same_file_name_in_different_directories_is_not_deduplicated() {
        let root = temp_root("same-names");
        fs::create_dir_all(root.join("a")).unwrap();
        fs::create_dir_all(root.join("b")).unwrap();
        fs::write(root.join("a/index.ts"), "export {};\n").unwrap();
        fs::write(root.join("b/index.ts"), "export {};\n").unwrap();

        let result = discover(&root, ScanLimits::for_test()).unwrap();
        let paths: Vec<&str> = result
            .files
            .iter()
            .map(|file| file.relative_path.as_str())
            .collect();

        assert_eq!(paths, vec!["a/index.ts", "b/index.ts"]);
        assert_eq!(result.stats.duplicate_paths_skipped, 0);

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn discovery_emits_path_free_progress_for_the_walk() {
        let mut events = Vec::new();
        let result = discover_with_options(
            &fixture_root(),
            ScanLimits::for_test(),
            &ScanOptions::default(),
            None,
            Some(&mut |progress| events.push(progress)),
        )
        .unwrap();

        assert!(!events.is_empty());
        assert!(events
            .iter()
            .all(|event| event.phase == ScanPhase::Discovering));
        let last = events.last().unwrap();
        assert_eq!(last.files_found, result.files.len());
        assert_eq!(last.bytes_found, result.stats.bytes_included);
        assert!(last.entries_seen >= last.files_found);
    }
}
