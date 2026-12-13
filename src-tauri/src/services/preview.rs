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

/// Reads a small window around one evidence location. `root` must come from
/// the in-memory token registry, never from the renderer.
pub fn read_preview(
    root: &Path,
    artifact: &Artifact,
    evidence_id: Uuid,
) -> Result<EvidencePreview, AppError> {
    let evidence = find_evidence(artifact, evidence_id).ok_or_else(unavailable)?;
    if artifact.demo
        || evidence.redacted
        || evidence.category == "secret"
        || is_credential_file_name(&evidence.relative_path)
    {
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
        if line_number < start {
            continue;
        }
        if line_number > end {
            truncated = true;
            break;
        }
        if line_contains_credential(&buffer) {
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
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn artifact_for(path: &str, size: u64) -> Artifact {
        let mut artifact = Artifact::for_test_with_redacted_secret();
        artifact.demo = false;
        artifact.evidence = vec![Evidence {
            id: Uuid::new_v4(),
            category: "manifest".to_string(),
            observation: "Manifest observed".to_string(),
            relative_path: path.to_string(),
            line_start: Some(3),
            line_end: Some(3),
            file_fingerprint: fingerprint_for(path, size),
            confidence: 0.9,
            redacted: false,
            rule_id: "manifest.detect".to_string(),
        }];
        artifact
    }

    fn temp_root() -> PathBuf {
        let root = std::env::temp_dir().join(format!("relic-preview-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn returns_a_bounded_window_and_masks_credentials() {
        let root = temp_root();
        let body = "line 1\nline 2\nline 3\napi_key = \"abcdefghijklmnop\"\nline 5\n";
        fs::write(root.join("package.json"), body).unwrap();
        let artifact = artifact_for("package.json", body.len() as u64);

        let preview = read_preview(&root, &artifact, artifact.evidence[0].id).unwrap();
        assert_eq!(preview.line_start, 1);
        assert_eq!(preview.masked_lines, 1);
        assert!(preview
            .lines
            .iter()
            .any(|line| line.text == "[REDACTED LINE]"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn refuses_credential_bearing_files_and_changed_files() {
        let root = temp_root();
        let body = "SECRET=abcdefghijklmnop\n";
        fs::write(root.join(".env"), body).unwrap();
        let mut artifact = artifact_for(".env", body.len() as u64);
        let error = read_preview(&root, &artifact, artifact.evidence[0].id).unwrap_err();
        assert_eq!(error.code, "PreviewWithheld");

        artifact.evidence[0].relative_path = "package.json".to_string();
        fs::write(root.join("package.json"), "changed content\n").unwrap();
        artifact.evidence[0].file_fingerprint = "0000000000000000".to_string();
        let error = read_preview(&root, &artifact, artifact.evidence[0].id).unwrap_err();
        assert_eq!(error.code, "PreviewChanged");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn rejects_parent_traversal_and_absolute_relative_paths() {
        let root = temp_root();
        let artifact = artifact_for("../outside.txt", 1);
        let error = read_preview(&root, &artifact, artifact.evidence[0].id).unwrap_err();
        assert_eq!(error.code, "PreviewUnavailable");
        let _ = fs::remove_dir_all(root);
    }
}
