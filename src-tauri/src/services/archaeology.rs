//! Scan orchestration: discovery → detectors → rules → immutable artifact.
//!
//! The service reads exactly two things: the user-selected directory and the
//! app-local SQLite store. Repository code, scripts, hooks, and network
//! requests are never executed.

use std::path::{Path, PathBuf};

use chrono::{SecondsFormat, Utc};
use uuid::Uuid;

use crate::detectors::{detect_all_bounded, detect_git_activity};
use crate::discovery::{discover_with_cancel, ScanCancellation, ScanError, ScanLimits};
use crate::domain::model::{Artifact, ArtifactSummary, Evidence, ScanStatus};
use crate::domain::rules;
use crate::error::AppError;
use crate::persistence::sqlite::SqliteStore;

const INVALID_SOURCE: &str = "InvalidSource";
const INACCESSIBLE_SOURCE: &str = "InaccessibleSource";
const UNSUPPORTED_SOURCE: &str = "UnsupportedSource";
const STORAGE_FAILURE: &str = "StorageFailure";
const SCAN_CANCELLED: &str = "ScanCancelled";

/// Upper bound on evidence stored in one artifact. Per-file caps keep any one
/// file small; this cap bounds a repository that spreads marker lines across
/// thousands of files.
const MAX_EVIDENCE_PER_SCAN: usize = 5_000;

const REDACTED_SECRET_OBSERVATION: &str = "Potential credential detected [REDACTED]";

pub struct ArchaeologyService {
    pub store: SqliteStore,
    pub limits: ScanLimits,
}

impl ArchaeologyService {
    pub fn new(store: SqliteStore, limits: ScanLimits) -> Self {
        Self { store, limits }
    }

    pub fn scan_source(&self, root: PathBuf) -> Result<Artifact, AppError> {
        self.scan_source_cancellable(root, None)
    }

    /// Runs the pipeline, observing `cancelled` between files and around the
    /// commit. A cancel that lands during the commit removes the just-written
    /// artifact, so a cancelled scan never appears in the vault.
    pub fn scan_source_cancellable(
        &self,
        root: PathBuf,
        cancelled: Option<&ScanCancellation<'_>>,
    ) -> Result<Artifact, AppError> {
        let source_name = validate_source(&root)?;
        check_cancelled(cancelled)?;
        let discovery =
            discover_with_cancel(&root, self.limits, cancelled).map_err(map_scan_error)?;

        let mut truncated = discovery.partial;
        let mut evidence = Vec::new();
        for file in &discovery.files {
            check_cancelled(cancelled)?;
            if evidence.len() >= MAX_EVIDENCE_PER_SCAN {
                truncated = true;
                break;
            }
            let (items, file_truncated) = detect_all_bounded(file, &root);
            truncated |= file_truncated;
            let remaining = MAX_EVIDENCE_PER_SCAN - evidence.len();
            if items.len() > remaining {
                evidence.extend(items.into_iter().take(remaining));
                truncated = true;
                break;
            }
            evidence.extend(items);
        }

        check_cancelled(cancelled)?;
        let git_evidence = detect_git_activity(&root);
        let remaining = MAX_EVIDENCE_PER_SCAN.saturating_sub(evidence.len());
        if git_evidence.len() > remaining {
            evidence.extend(git_evidence.into_iter().take(remaining));
            truncated = true;
        } else {
            evidence.extend(git_evidence);
        }

        let status = if discovery.files.is_empty() && !truncated {
            ScanStatus::Empty
        } else if truncated {
            ScanStatus::Partial
        } else {
            ScanStatus::Complete
        };

        let artifact = assemble_artifact(source_name, status, evidence, false);

        check_cancelled(cancelled)?;
        self.store
            .save_artifact(&artifact)
            .map_err(|_| storage_failure())?;
        if cancelled.is_some_and(ScanCancellation::is_cancelled) {
            self.store
                .delete_artifact(&artifact.id)
                .map_err(|_| storage_failure())?;
            return Err(cancelled_error());
        }
        Ok(artifact)
    }

    pub fn get_artifact(&self, id: Uuid) -> Result<Option<Artifact>, AppError> {
        self.store.get_artifact(&id).map_err(|_| storage_failure())
    }

    pub fn list_artifact_summaries(&self) -> Result<Vec<ArtifactSummary>, AppError> {
        self.store
            .list_artifact_summaries()
            .map_err(|_| storage_failure())
    }

    /// Built-in demonstration artifact. Performs no filesystem or database I/O
    /// and is never persisted.
    pub fn demo_artifact(&self) -> Artifact {
        assemble_artifact(
            "Demo Notes CLI".to_string(),
            ScanStatus::Complete,
            demo_evidence(),
            true,
        )
    }
}

fn validate_source(root: &Path) -> Result<String, AppError> {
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

    root.file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            AppError::new(
                UNSUPPORTED_SOURCE,
                "The selected folder cannot be used as a scan source.",
            )
        })
}

fn map_scan_error(error: ScanError) -> AppError {
    match error {
        ScanError::InvalidRoot => {
            AppError::new(INVALID_SOURCE, "The selected folder is not valid.")
        }
        ScanError::InaccessibleRoot => AppError::new(
            INACCESSIBLE_SOURCE,
            "The selected folder could not be read.",
        ),
        ScanError::NotADirectory => {
            AppError::new(UNSUPPORTED_SOURCE, "The selected source is not a folder.")
        }
        ScanError::Cancelled => cancelled_error(),
    }
}

fn check_cancelled(cancelled: Option<&ScanCancellation<'_>>) -> Result<(), AppError> {
    if cancelled.is_some_and(ScanCancellation::is_cancelled) {
        return Err(cancelled_error());
    }
    Ok(())
}

fn cancelled_error() -> AppError {
    AppError::new(SCAN_CANCELLED, "The scan was cancelled.")
}

fn storage_failure() -> AppError {
    AppError::new(
        STORAGE_FAILURE,
        "The local artifact store could not complete the request.",
    )
}

fn assemble_artifact(
    source_name: String,
    status: ScanStatus,
    evidence: Vec<Evidence>,
    demo: bool,
) -> Artifact {
    let capabilities = rules::derive_capabilities(&evidence);
    let findings = rules::derive_findings(&evidence);
    let opportunities = rules::derive_opportunities(&capabilities, &evidence);
    let graph = rules::build_opportunity_graph(&capabilities, &findings, &opportunities);
    let resurrections = opportunities
        .iter()
        .map(|opportunity| rules::build_resurrection(opportunity, &capabilities, &evidence))
        .collect();

    Artifact {
        id: Uuid::new_v4(),
        source_name,
        scanned_at: now_rfc3339(),
        status,
        evidence,
        findings,
        capabilities,
        opportunities,
        graph,
        resurrections,
        demo,
    }
}

fn now_rfc3339() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn demo_evidence() -> Vec<Evidence> {
    let mut items = vec![
        demo_evidence_item(
            "manifest",
            "Detected npm package manifest for demo-notes-cli",
            "demo/package.json",
            None,
            1.0,
            false,
            "manifest.detect",
        ),
        demo_evidence_item(
            "language",
            "Detected TypeScript from file extension .ts",
            "demo/src/notes.ts",
            None,
            1.0,
            false,
            "language.detect",
        ),
        demo_evidence_item(
            "entrypoint",
            "Conventional entry point: demo/src/notes.ts",
            "demo/src/notes.ts",
            None,
            1.0,
            false,
            "entrypoint.detect",
        ),
        demo_evidence_item(
            "test",
            "Test file detected",
            "demo/src/notes.test.ts",
            None,
            0.9,
            false,
            "test.detect",
        ),
        demo_evidence_item(
            "docs",
            "README documentation detected",
            "demo/README.md",
            None,
            1.0,
            false,
            "docs.detect",
        ),
        demo_evidence_item(
            "secret",
            REDACTED_SECRET_OBSERVATION,
            "demo/.env.example",
            Some(1),
            0.9,
            true,
            "secret.detect",
        ),
        demo_evidence_item(
            "git",
            "Git activity count: 4",
            "demo/.git",
            None,
            1.0,
            false,
            "git.activity",
        ),
        demo_evidence_item(
            "git",
            "Last activity date: 2023-02-10",
            "demo/.git",
            None,
            1.0,
            false,
            "git.activity",
        ),
    ];

    for line in 3..=7 {
        items.push(demo_evidence_item(
            "marker",
            "TODO marker found",
            "demo/src/notes.ts",
            Some(line),
            1.0,
            false,
            "marker.detect",
        ));
    }

    items
}

#[allow(clippy::too_many_arguments)]
fn demo_evidence_item(
    category: &str,
    observation: &str,
    relative_path: &str,
    line: Option<u32>,
    confidence: f32,
    redacted: bool,
    rule_id: &str,
) -> Evidence {
    Evidence {
        id: Uuid::new_v4(),
        category: category.to_string(),
        observation: observation.to_string(),
        relative_path: relative_path.to_string(),
        line_start: line,
        line_end: line,
        file_fingerprint: format!("demo:{relative_path}"),
        confidence,
        redacted,
        rule_id: rule_id.to_string(),
    }
}
