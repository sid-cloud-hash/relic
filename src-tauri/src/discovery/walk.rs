//! The bounded, cancellable directory walk and its file-level checks.

use super::*;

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

pub(super) fn emit_progress(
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

pub(super) fn map_root_error(error: io::Error) -> ScanError {
    match error.kind() {
        io::ErrorKind::NotFound => ScanError::RootNotFound,
        io::ErrorKind::PermissionDenied => ScanError::RootInaccessible,
        io::ErrorKind::NotADirectory => ScanError::RootNotDirectory,
        _ => ScanError::RootInaccessible,
    }
}

pub(super) fn is_skipped_entry(entry: &DirEntry) -> bool {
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

pub(super) fn sniff_binary(path: &Path, max_file_bytes: u64) -> io::Result<bool> {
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
pub(super) fn relative_forward_slash(path: &Path, root: &Path) -> Option<String> {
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
pub(super) fn is_reparse_point(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
pub(super) fn is_reparse_point(_metadata: &fs::Metadata) -> bool {
    false
}
