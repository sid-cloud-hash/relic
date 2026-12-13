//! Bounded, read-only git metadata inspection (HEAD and reflog activity).

use super::*;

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
pub(super) fn reflog_timestamp(line: &str) -> Option<i64> {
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

pub(super) fn is_object_name(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(super) fn valid_head(value: &str) -> bool {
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

pub(super) fn resolve_git_dir(root: &Path) -> Option<PathBuf> {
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
pub(super) fn git_pointer_target(root: &Path, path: &str) -> Option<PathBuf> {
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

pub(super) fn validate_git_dir(git_dir: &Path) -> Option<PathBuf> {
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

pub(super) fn read_bounded_prefix(path: &Path, max_bytes: u64) -> Option<String> {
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
pub(super) fn read_bounded_tail(path: &Path, max_bytes: u64) -> Option<String> {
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

pub(super) fn format_utc_date(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

pub(super) fn civil_from_days(days: i64) -> (i64, u32, u32) {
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
