//! Source-folder validation and the opaque identity used to link repeat scans.

use super::*;

/// Stable, non-reversible folder locator. Two FNV passes widen the digest; the
/// path itself is never stored. Windows paths are compared case-insensitively.
pub(super) fn path_locator(canonical: &Path) -> String {
    let raw = canonical.to_string_lossy();
    let normalized = if cfg!(windows) {
        raw.to_lowercase()
    } else {
        raw.to_string()
    };
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut first = FNV_OFFSET;
    let mut second = FNV_OFFSET ^ 0x9e37_79b9_7f4a_7c15;
    for byte in normalized.as_bytes() {
        first ^= u64::from(*byte);
        first = first.wrapping_mul(FNV_PRIME);
        second = second.wrapping_add(u64::from(*byte));
        second = second.wrapping_mul(FNV_PRIME);
    }
    format!("{first:016x}{second:016x}")
}

pub(super) fn source_identity(root: &Path, store: &SqliteStore) -> Option<(String, String)> {
    let canonical = std::fs::canonicalize(root).ok()?;
    let locator = path_locator(&canonical);
    let key = store
        .source_key_for_locator(&locator)
        .ok()
        .flatten()
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    Some((locator, key))
}

pub(super) fn validate_source(root: &Path) -> Result<String, AppError> {
    if !root.is_absolute() {
        return Err(AppError::new(
            INVALID_SOURCE,
            "The selected folder is not an absolute path.",
        ));
    }

    let metadata = match std::fs::metadata(root) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(AppError::new(
                INVALID_SOURCE,
                "The selected folder does not exist.",
            ));
        }
        Err(_) => {
            return Err(AppError::new(
                INACCESSIBLE_SOURCE,
                "The selected folder could not be read.",
            ));
        }
    };

    if !metadata.is_dir() {
        return Err(AppError::new(
            UNSUPPORTED_SOURCE,
            "The selected source is not a folder.",
        ));
    }

    let source_name = root
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            AppError::new(
                UNSUPPORTED_SOURCE,
                "The selected folder cannot be used as a scan source.",
            )
        })?;
    if source_name.chars().count() > 255 || source_name.chars().any(char::is_control) {
        return Err(AppError::new(
            UNSUPPORTED_SOURCE,
            "The selected folder name cannot be stored safely.",
        ));
    }
    Ok(source_name)
}
