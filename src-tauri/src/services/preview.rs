//! Bounded, read-only evidence preview.
//!
//! The renderer can only ask for evidence that is already stored in an
//! artifact, and only with a live source token it previously received. The
//! reader re-verifies the scan fingerprint, canonical containment, and text
//! bounds before returning a small window. Credential-shaped lines are masked
//! and credential-bearing files are refused outright.

use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Component, Path};
use std::sync::OnceLock;

use regex::Regex;
use serde::Serialize;
use uuid::Uuid;

use crate::detectors::{is_credential_file_name, line_contains_credential};
use crate::discovery::fingerprint_for;
use crate::domain::model::{Artifact, Evidence};
use crate::error::AppError;

const MAX_PREVIEW_LINES: u32 = 80;
const MAX_LINE_CHARS: usize = 240;
const MAX_SCAN_BYTES: u64 = 512 * 1024;
const CONTEXT_LINES: u32 = 3;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewLine {
    pub number: u32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidencePreview {
    pub relative_path: String,
    pub line_start: u32,
    pub line_end: u32,
    pub lines: Vec<PreviewLine>,
    pub truncated: bool,
    pub masked_lines: u32,
}

fn unavailable() -> AppError {
    AppError::new(
        "PreviewUnavailable",
        "A preview is not available for this evidence.",
    )
}

fn is_safe_relative(value: &str) -> bool {
    if value.is_empty()
        || value.starts_with('/')
        || value.starts_with('\\')
        || value.contains('\\')
        || value.contains(':')
        || value.chars().any(char::is_control)
    {
        return false;
    }
    let path = Path::new(value);
    !path.is_absolute()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(segment) if !segment.is_empty()))
}

fn find_evidence(artifact: &Artifact, evidence_id: Uuid) -> Option<&Evidence> {
    artifact
        .evidence
        .iter()
        .find(|evidence| evidence.id == evidence_id)
}

fn clip(line: &str) -> String {
    let trimmed = line.trim_end_matches(['\r', '\n']);
    if trimmed.chars().count() <= MAX_LINE_CHARS {
        return trimmed.to_string();
    }
    let mut clipped: String = trimmed.chars().take(MAX_LINE_CHARS).collect();
    clipped.push('…');
    clipped
}

/// Preview-only patterns for quoted keys and connection-string passwords that
/// the detector's line heuristics do not cover, such as `{"password": "x"}`.
fn preview_secret_regex() -> &'static Regex {
    static PREVIEW_SECRET: OnceLock<Regex> = OnceLock::new();
    PREVIEW_SECRET.get_or_init(|| {
        Regex::new(
            r#"(?i)["']?(password|passwd|pwd|secret|token|api[_-]?key|access[_-]?key|private[_-]?key|client[_-]?secret)["']?\s*[:=]|Password=[^;"\s]+"#,
        )
        .expect("valid preview secret regex")
    })
}

fn private_key_begin_regex() -> &'static Regex {
    static BEGIN: OnceLock<Regex> = OnceLock::new();
    BEGIN.get_or_init(|| {
        Regex::new(r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----").expect("valid key marker regex")
    })
}

/// Reads a small window around one evidence location. `root` must come from
/// the in-memory token registry, never from the renderer.
pub fn read_preview(
    root: &Path,
    artifact: &Artifact,
    evidence_id: Uuid,
) -> Result<EvidencePreview, AppError> {
    let evidence = find_evidence(artifact, evidence_id).ok_or_else(unavailable)?;
    // Any credential finding in the same file withholds the whole file: line
    // masking cannot be trusted to catch every shape a secret takes.
    let file_holds_secret = artifact.evidence.iter().any(|other| {
        other.relative_path == evidence.relative_path
            && (other.redacted || other.category == "secret")
    });
    if artifact.demo || file_holds_secret || is_credential_file_name(&evidence.relative_path) {
        return Err(AppError::new(
            "PreviewWithheld",
            "This evidence refers to a credential-bearing file, so no preview is shown.",
        ));
    }
    if !is_safe_relative(&evidence.relative_path) {
        return Err(unavailable());
    }

    let canonical_root = root.canonicalize().map_err(|_| unavailable())?;
    let candidate = root.join(&evidence.relative_path);
    let metadata = std::fs::symlink_metadata(&candidate).map_err(|_| unavailable())?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(unavailable());
    }
    let canonical_candidate = candidate.canonicalize().map_err(|_| unavailable())?;
    if !canonical_candidate.starts_with(&canonical_root) {
        return Err(unavailable());
    }

    let expected_fingerprint = evidence.file_fingerprint.clone();
    if fingerprint_for(&evidence.relative_path, metadata.len()) != expected_fingerprint {
        return Err(AppError::new(
            "PreviewChanged",
            "This file changed since the scan. Rescan the folder to refresh its evidence.",
        ));
    }

    let file = File::open(&canonical_candidate).map_err(|_| unavailable())?;
    let mut reader = BufReader::new(file.take(MAX_SCAN_BYTES));

    let (start, end) = match evidence.line_start {
        Some(line) => {
            let start = line.saturating_sub(CONTEXT_LINES).max(1);
            let target = evidence
                .line_end
                .unwrap_or(line)
                .saturating_add(CONTEXT_LINES);
            let end = target.min(start.saturating_add(MAX_PREVIEW_LINES - 1));
            (start, end)
        }
        None => (1, 40),
    };

    let mut lines = Vec::new();
    let mut masked_lines = 0u32;
    let mut line_number = 0u32;
    let mut truncated = false;
    let mut buffer = String::new();
    let mut in_private_key = false;

    loop {
        buffer.clear();
        let read = reader.read_line(&mut buffer).map_err(|_| unavailable())?;
        if read == 0 {
            break;
        }
        line_number = line_number.saturating_add(1);
        if buffer.contains('\0') {
            return Err(unavailable());
        }
        // Key state is tracked from line 1 so a window that opens inside a
        // key body still masks it.
        let starts_key = private_key_begin_regex().is_match(&buffer);
        let key_line = in_private_key || starts_key;
        if starts_key {
            in_private_key = true;
        }
        if in_private_key && buffer.contains("-----END") {
            in_private_key = false;
        }
        if line_number < start {
            continue;
        }
        if line_number > end {
            truncated = true;
            break;
        }
        if key_line || line_contains_credential(&buffer) || preview_secret_regex().is_match(&buffer)
        {
            masked_lines = masked_lines.saturating_add(1);
            lines.push(PreviewLine {
                number: line_number,
                text: "[REDACTED LINE]".to_string(),
            });
            continue;
        }
        lines.push(PreviewLine {
            number: line_number,
            text: clip(&buffer),
        });
    }

    if lines.is_empty() {
        return Err(unavailable());
    }

    Ok(EvidencePreview {
        relative_path: evidence.relative_path.clone(),
        line_start: lines.first().map(|line| line.number).unwrap_or(start),
        line_end: lines.last().map(|line| line.number).unwrap_or(end),
        lines,
        truncated,
        masked_lines,
    })
}

#[cfg(test)]
mod tests;
