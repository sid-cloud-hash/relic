//! Evidence construction helpers shared by every detector.

use super::*;

/// Where evidence came from: the relative path, fingerprint, optional line
/// range, redaction flag, and rule that produced it.
pub(super) struct EvidenceSite<'a> {
    pub(super) relative_path: String,
    pub(super) fingerprint: String,
    pub(super) line_start: Option<u32>,
    pub(super) line_end: Option<u32>,
    pub(super) redacted: bool,
    pub(super) rule_id: &'a str,
}

impl<'a> EvidenceSite<'a> {
    pub(super) fn of(file: &DiscoveredFile, rule_id: &'a str) -> Self {
        Self {
            relative_path: file.relative_path.clone(),
            fingerprint: file_fingerprint(file),
            line_start: None,
            line_end: None,
            redacted: false,
            rule_id,
        }
    }

    pub(super) fn at_line(file: &DiscoveredFile, line: u32, rule_id: &'a str) -> Self {
        Self {
            line_start: Some(line),
            line_end: Some(line),
            ..Self::of(file, rule_id)
        }
    }

    pub(super) fn synthetic(relative_path: &str, rule_id: &'a str) -> Self {
        Self {
            relative_path: relative_path.to_string(),
            fingerprint: fingerprint_for(relative_path, 0),
            line_start: None,
            line_end: None,
            redacted: false,
            rule_id,
        }
    }

    pub(super) fn redacted(mut self) -> Self {
        self.redacted = true;
        self
    }
}

pub(super) fn make_evidence(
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

pub(super) fn secret_evidence(
    file: &DiscoveredFile,
    line: Option<u32>,
    confidence: f32,
) -> Evidence {
    let site = match line {
        Some(line) => EvidenceSite::at_line(file, line, "secret.detect"),
        None => EvidenceSite::of(file, "secret.detect"),
    };
    make_evidence("secret", SECRET_OBSERVATION, site.redacted(), confidence)
}

pub(super) fn git_evidence(observation: String) -> Evidence {
    make_evidence(
        "git",
        observation,
        EvidenceSite::synthetic(".git", "git.activity"),
        1.0,
    )
}

pub(super) fn fingerprint_for(relative_path: &str, size_bytes: u64) -> String {
    file_fingerprint(&DiscoveredFile {
        relative_path: relative_path.to_string(),
        size_bytes,
        is_symlink: false,
        is_binary: false,
    })
}

pub(super) fn file_name_lower(file: &DiscoveredFile) -> String {
    Path::new(&file.relative_path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub(super) fn extension_lower(file: &DiscoveredFile) -> Option<String> {
    Path::new(&file.relative_path)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase())
}

pub(super) fn parent_relative(relative_path: &str) -> String {
    relative_path
        .rsplit_once('/')
        .map(|(parent, _)| parent.to_string())
        .unwrap_or_default()
}
