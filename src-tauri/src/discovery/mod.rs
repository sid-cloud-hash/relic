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
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use walkdir::{DirEntry, WalkDir};

/// Prefix size used for binary sniffing. It is intentionally small so a scan
/// never reads more than 8 KiB simply to classify a file.
const BINARY_SNIFF_BYTES: u64 = 8 * 1024;

/// Dependency, VCS, and build-output directories skipped at every depth.
const SKIPPED_DIRECTORIES: &[&str] = &[".git", "node_modules", "target", "dist", "build", ".next"];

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

/// A regular file discovered below the scan root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredFile {
    /// Forward-slash path relative to the scan root.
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
}

/// Safe, path-free scan errors for command/DTO boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanError {
    InvalidRoot,
    InaccessibleRoot,
    NotADirectory,
    Cancelled,
}

impl fmt::Display for ScanError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScanError::InvalidRoot => formatter.write_str("The scan root is invalid."),
            ScanError::InaccessibleRoot => {
                formatter.write_str("The scan root could not be accessed.")
            }
            ScanError::NotADirectory => formatter.write_str("The scan root is not a directory."),
            ScanError::Cancelled => formatter.write_str("The scan was cancelled."),
        }
    }
}

impl std::error::Error for ScanError {}

/// A request's view of scan cancellation. Generations are monotonic, so a
/// cancel aimed at an earlier request cannot stop a later one, and a cancel
/// that lands while a request waits for the service is never lost.
pub struct ScanCancellation<'a> {
    generation: u64,
    cancelled_through: &'a AtomicU64,
}

impl<'a> ScanCancellation<'a> {
    pub fn new(generation: u64, cancelled_through: &'a AtomicU64) -> Self {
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
    discover_with_cancel(root, limits, None)
}

/// Walk `root` and stop as soon as `cancelled` is set.
pub fn discover_with_cancel(
    root: &Path,
    limits: ScanLimits,
    cancelled: Option<&ScanCancellation<'_>>,
) -> Result<DiscoveryResult, ScanError> {
    let root_metadata = fs::symlink_metadata(root).map_err(map_root_error)?;

    if root_metadata.file_type().is_symlink() || is_reparse_point(&root_metadata) {
        return Err(ScanError::InvalidRoot);
    }
    if !root_metadata.is_dir() {
        return Err(ScanError::NotADirectory);
    }

    let canonical_root = fs::canonicalize(root).map_err(map_root_error)?;
    let canonical_metadata = fs::metadata(&canonical_root).map_err(map_root_error)?;
    if !canonical_metadata.is_dir() {
        return Err(ScanError::NotADirectory);
    }

    let mut files = Vec::new();
    let mut partial = false;
    let mut total_bytes = 0u64;
    let mut visited_entries = 0usize;
    let started = Instant::now();
    let depth_exceeded = Cell::new(false);

    let walker = WalkDir::new(&canonical_root)
        .follow_links(false)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|entry| {
            if entry.depth() > limits.max_depth {
                depth_exceeded.set(true);
                return false;
            }
            if let Ok(metadata) = fs::symlink_metadata(entry.path()) {
                if metadata.file_type().is_symlink() || is_reparse_point(&metadata) {
                    return false;
                }
            }
            // A linked worktree stores `.git` as a pointer file, so the skip
            // check must not depend on the entry being a directory.
            if is_skipped_entry(entry) {
                return false;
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
            Err(error) if error.depth() == 0 => return Err(ScanError::InaccessibleRoot),
            Err(_) => {
                partial = true;
                continue;
            }
        };
        visited_entries += 1;

        let raw_metadata = match fs::symlink_metadata(entry.path()) {
            Ok(metadata) => metadata,
            Err(_) => {
                partial = true;
                continue;
            }
        };
        let file_type = raw_metadata.file_type();
        if file_type.is_symlink() || is_reparse_point(&raw_metadata) || !file_type.is_file() {
            continue;
        }

        if files.len() >= limits.max_files {
            partial = true;
            break;
        }

        let size_bytes = raw_metadata.len();

        if size_bytes > limits.max_file_bytes {
            // The detector layer may only read up to `max_file_bytes`, so an
            // oversized file cannot be observed completely.
            partial = true;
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
                continue;
            }
        };

        total_bytes = total_bytes.saturating_add(size_bytes);
        files.push(DiscoveredFile {
            relative_path: relative_forward_slash(entry.path(), &canonical_root),
            size_bytes,
            is_symlink: false,
            is_binary,
        });
    }

    if depth_exceeded.get() {
        partial = true;
    }

    files.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));

    Ok(DiscoveryResult {
        files,
        partial,
        limits,
    })
}

/// Stable, non-reversible fingerprint for evidence rows. It deliberately uses
/// only the relative path and size, never file content or a secret value.
pub fn file_fingerprint(file: &DiscoveredFile) -> String {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

    let mut hash = FNV_OFFSET;
    for byte in file
        .relative_path
        .as_bytes()
        .iter()
        .copied()
        .chain(file.size_bytes.to_le_bytes().iter().copied())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    format!("{hash:016x}")
}

fn map_root_error(error: io::Error) -> ScanError {
    match error.kind() {
        io::ErrorKind::PermissionDenied => ScanError::InaccessibleRoot,
        io::ErrorKind::NotFound | io::ErrorKind::InvalidInput => ScanError::InvalidRoot,
        _ => ScanError::InvalidRoot,
    }
}

fn is_skipped_entry(entry: &DirEntry) -> bool {
    let name = entry.file_name().to_string_lossy();
    if name.eq_ignore_ascii_case(".git") {
        return true;
    }
    entry.file_type().is_dir()
        && SKIPPED_DIRECTORIES
            .iter()
            .any(|skipped| name.eq_ignore_ascii_case(skipped))
}

fn sniff_binary(path: &Path, max_file_bytes: u64) -> io::Result<bool> {
    let mut prefix = Vec::new();
    let read_cap = max_file_bytes.min(BINARY_SNIFF_BYTES);
    File::open(path)?.take(read_cap).read_to_end(&mut prefix)?;
    Ok(prefix.contains(&0))
}

fn relative_forward_slash(path: &Path, root: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    relative
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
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
            Err(ScanError::InvalidRoot)
        ));

        let file = fixture_root().join("package.json");
        assert!(matches!(
            discover(&file, ScanLimits::for_test()),
            Err(ScanError::NotADirectory)
        ));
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
        fs::create_dir_all(root.join("assets")).unwrap();

        fs::write(root.join("node_modules/pkg/index.js"), "ignore me").unwrap();
        fs::write(root.join("target/debug/app.exe"), "ignore me").unwrap();
        fs::write(root.join("dist/out.js"), "ignore me").unwrap();
        fs::write(root.join("build/out.js"), "ignore me").unwrap();
        fs::write(root.join(".next/cache/data"), "ignore me").unwrap();
        fs::write(root.join(".git/config"), "ignore me").unwrap();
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
        let cancelled_through = AtomicU64::new(1);
        let cancellation = ScanCancellation::new(1, &cancelled_through);

        let error =
            discover_with_cancel(&fixture_root(), ScanLimits::for_test(), Some(&cancellation))
                .unwrap_err();

        assert_eq!(error, ScanError::Cancelled);
        assert!(!format!("{error:?}").contains(":\\"));
    }

    #[test]
    fn a_later_generation_is_not_cancelled_by_an_earlier_request() {
        let cancelled_through = AtomicU64::new(1);

        assert!(ScanCancellation::new(1, &cancelled_through).is_cancelled());
        assert!(!ScanCancellation::new(2, &cancelled_through).is_cancelled());
    }
}
