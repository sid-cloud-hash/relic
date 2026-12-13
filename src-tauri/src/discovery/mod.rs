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

mod options;
mod walk;

pub use options::ScanOptionsError;
pub use walk::{discover, discover_with_cancel, discover_with_options};

use options::Exclusion;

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

#[cfg(test)]
mod tests;
