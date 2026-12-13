//! Scan orchestration: discovery → detectors → rules → immutable artifact.
//!
//! The service reads exactly two things: the user-selected directory and the
//! app-local SQLite store. Repository code, scripts, hooks, and network
//! requests are never executed.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use chrono::{SecondsFormat, Utc};
use uuid::Uuid;

use crate::detectors::{detect_all_with_facts, detect_git_activity, FileFacts};
use crate::discovery::{
    discover_with_options, ScanCancellation, ScanError, ScanLimits, ScanOptions, ScanPhase,
    ScanProgress,
};
use crate::domain::diff::{self, ArtifactDiff};
use crate::domain::model::{
    Artifact, ArtifactSummary, Dependency, Evidence, Finding, ProjectProfile, ScanStatus,
};
use crate::domain::rules;
use crate::error::AppError;
use crate::intelligence;
use crate::persistence::sqlite::{SqliteStore, StoreError};
use crate::services::preferences::{
    load_preferences, save_preferences, validate_preferences, Preferences,
};
use crate::services::preview::{self, EvidencePreview};

const INVALID_SOURCE: &str = "InvalidSource";
const INACCESSIBLE_SOURCE: &str = "InaccessibleSource";
const UNSUPPORTED_SOURCE: &str = "UnsupportedSource";
const INVALID_OPTIONS: &str = "InvalidOptions";
const STORAGE_FAILURE: &str = "StorageFailure";
const SCAN_CANCELLED: &str = "ScanCancelled";
const ANALYSIS_PROGRESS_INTERVAL: Duration = Duration::from_millis(200);

/// Upper bound on evidence stored in one artifact. Per-file caps keep any one
/// file small; this cap bounds a repository that spreads marker lines across
/// thousands of files.
const MAX_EVIDENCE_PER_SCAN: usize = 5_000;

const REDACTED_SECRET_OBSERVATION: &str = "Potential credential detected [REDACTED]";

pub struct ArchaeologyService {
    store: Mutex<SqliteStore>,
    pub limits: ScanLimits,
}

impl ArchaeologyService {
    pub fn new(store: SqliteStore, limits: ScanLimits) -> Self {
        Self {
            store: Mutex::new(store),
            limits,
        }
    }

    /// Analysis runs without the store lock; only the final save and the
    /// post-cancel cleanup hold it. Vault reads therefore never wait for a
    /// scan to finish.
    fn store(&self) -> Result<MutexGuard<'_, SqliteStore>, AppError> {
        self.store.lock().map_err(|_| storage_failure())
    }

    pub fn scan_source(&self, root: PathBuf) -> Result<Artifact, AppError> {
        self.scan_source_with_options(root, &ScanOptions::default(), None, None)
    }

    /// Runs the pipeline, observing `cancelled` between files and around the
    /// commit.
    ///
    /// Cancellation is cooperative. A cancel processed before the command
    /// allocates its scan generation cannot stop that scan, and a cancel that
    /// arrives after the post-commit check leaves the finished artifact in the
    /// vault. The save, check, and cleanup share one store guard so no vault
    /// read can observe the artifact between the save and its removal.
    pub fn scan_source_cancellable(
        &self,
        root: PathBuf,
        cancelled: Option<&ScanCancellation>,
    ) -> Result<Artifact, AppError> {
        self.scan_source_with_options(root, &ScanOptions::default(), cancelled, None)
    }

    /// Runs the pipeline with user exclusions and an optional progress
    /// observer. The callback receives counts only, never paths or file text.
    pub fn scan_source_with_options(
        &self,
        root: PathBuf,
        options: &ScanOptions,
        cancelled: Option<&ScanCancellation>,
        mut progress: Option<&mut dyn FnMut(ScanProgress)>,
    ) -> Result<Artifact, AppError> {
        let started = Instant::now();
        let source_name = validate_source(&root)?;
        check_cancelled(cancelled)?;
        let discovery = {
            // A forwarding closure keeps the reborrow of `progress` confined to
            // the discovery call, so the same observer is available later.
            let mut forward = |snapshot: ScanProgress| {
                if let Some(callback) = progress.as_mut() {
                    callback(snapshot);
                }
            };
            discover_with_options(&root, self.limits, options, cancelled, Some(&mut forward))
                .map_err(map_scan_error)?
        };

        let total_files = discovery.files.len();
        let mut truncated = discovery.partial;
        let mut evidence = Vec::new();
        let mut facts: Vec<FileFacts> = Vec::new();
        let mut analyzed_files = 0usize;
        let mut analyzed_bytes = 0u64;
        let mut last_progress = Instant::now();

        emit_analysis_progress(
            &mut progress,
            discovery.stats.entries_seen,
            analyzed_files,
            analyzed_bytes,
            total_files,
            started.elapsed(),
        );

        for file in &discovery.files {
            check_cancelled(cancelled)?;
            if evidence.len() >= MAX_EVIDENCE_PER_SCAN {
                truncated = true;
                break;
            }
            let (items, file_truncated, file_facts) = detect_all_with_facts(file, &root);
            truncated |= file_truncated;
            // A manifest can reference a file the user excluded (for example a
            // package.json `main` target). Reporting it would surface a path the
            // scan was told not to analyze.
            let items: Vec<Evidence> = items
                .into_iter()
                .filter(|item| !options.excludes(&item.relative_path))
                .collect();
            let remaining = MAX_EVIDENCE_PER_SCAN - evidence.len();
            if items.len() > remaining {
                evidence.extend(items.into_iter().take(remaining));
                truncated = true;
                break;
            }
            evidence.extend(items);
            facts.push(file_facts);

            analyzed_files += 1;
            analyzed_bytes = analyzed_bytes.saturating_add(file.size_bytes);
            if last_progress.elapsed() >= ANALYSIS_PROGRESS_INTERVAL {
                emit_analysis_progress(
                    &mut progress,
                    discovery.stats.entries_seen,
                    analyzed_files,
                    analyzed_bytes,
                    total_files,
                    started.elapsed(),
                );
                last_progress = Instant::now();
            }
        }

        emit_analysis_progress(
            &mut progress,
            discovery.stats.entries_seen,
            analyzed_files,
            analyzed_bytes,
            total_files,
            started.elapsed(),
        );

        check_cancelled(cancelled)?;
        let git_evidence: Vec<Evidence> = detect_git_activity(&root)
            .into_iter()
            .filter(|item| !options.excludes(&item.relative_path))
            .collect();
        let remaining = MAX_EVIDENCE_PER_SCAN.saturating_sub(evidence.len());
        if git_evidence.len() > remaining {
            evidence.extend(git_evidence.into_iter().take(remaining));
            truncated = true;
        } else {
            evidence.extend(git_evidence);
        }

        let analysis = intelligence::analyse(&facts);
        let remaining = MAX_EVIDENCE_PER_SCAN.saturating_sub(evidence.len());
        let mut analysis_evidence: Vec<Evidence> = analysis
            .evidence
            .into_iter()
            .filter(|item| !options.excludes(&item.relative_path))
            .collect();
        if analysis_evidence.len() > remaining {
            analysis_evidence.truncate(remaining);
            truncated = true;
        }
        // Analysis findings were reconciled against its own evidence list; a
        // scan-level truncation may have dropped rows again, so reconcile once
        // more. `SqliteStore` rejects findings that point at missing rows.
        let stored: HashSet<Uuid> = analysis_evidence.iter().map(|item| item.id).collect();
        let analysis_findings: Vec<Finding> = analysis
            .findings
            .into_iter()
            .filter(|finding| finding.evidence_ids.iter().all(|id| stored.contains(id)))
            .collect();
        evidence.extend(analysis_evidence);

        let status = if discovery.files.is_empty() && !truncated {
            ScanStatus::Empty
        } else if truncated {
            ScanStatus::Partial
        } else {
            ScanStatus::Complete
        };

        let artifact = assemble_artifact(
            source_name,
            status,
            evidence,
            analysis_findings,
            analysis.dependencies,
            analysis.profile,
            false,
        );

        check_cancelled(cancelled)?;
        let mut store = self.store()?;
        let identity = source_identity(&root, &store);
        if let Some((locator, key)) = &identity {
            let used_at = now_rfc3339();
            store
                .remember_source_identity(locator, key, &used_at)
                .map_err(|_| storage_failure())?;
        }
        store
            .save_artifact_with_source_key(
                &artifact,
                identity.as_ref().map(|(_, key)| key.as_str()),
            )
            .map_err(|_| storage_failure())?;
        if cancelled.is_some_and(ScanCancellation::is_cancelled) {
            store
                .delete_artifact(&artifact.id)
                .map_err(|_| storage_failure())?;
            return Err(cancelled_error());
        }
        Ok(artifact)
    }

    pub fn get_artifact(&self, id: Uuid) -> Result<Option<Artifact>, AppError> {
        self.store()?
            .get_artifact(&id)
            .map_err(|_| storage_failure())
    }

    /// Compares one stored scan with the immediately older scan of the same
    /// folder. The link uses the random source key, so no path is persisted or
    /// returned.
    pub fn has_previous_scan(&self, id: Uuid) -> Result<bool, AppError> {
        self.store()?
            .previous_artifact_id(&id)
            .map(|previous| previous.is_some())
            .map_err(|_| storage_failure())
    }

    pub fn compare_artifact(&self, id: Uuid) -> Result<Option<ArtifactDiff>, AppError> {
        let store = self.store()?;
        let Some(current) = store.get_artifact(&id).map_err(|_| storage_failure())? else {
            return Err(AppError::new(
                "NotFound",
                "The requested artifact was not found.",
            ));
        };
        let Some(previous_id) = store
            .previous_artifact_id(&id)
            .map_err(|_| storage_failure())?
        else {
            return Ok(None);
        };
        let Some(previous) = store
            .get_artifact(&previous_id)
            .map_err(|_| storage_failure())?
        else {
            return Ok(None);
        };
        Ok(Some(diff::compare(&previous, &current)))
    }

    pub fn preview_evidence(
        &self,
        root: &Path,
        artifact_id: Uuid,
        evidence_id: Uuid,
    ) -> Result<EvidencePreview, AppError> {
        let store = self.store()?;
        let artifact = store
            .get_artifact(&artifact_id)
            .map_err(|_| storage_failure())?
            .ok_or_else(|| AppError::new("NotFound", "The requested artifact was not found."))?;
        // The token's folder must be the folder this artifact was scanned
        // from, matched the same way the scan recorded it.
        let scanned_from = store
            .source_key_for_artifact(&artifact_id)
            .map_err(|_| storage_failure())?;
        let token_source = std::fs::canonicalize(root)
            .ok()
            .and_then(|canonical| store.source_key_for_locator(&path_locator(&canonical)).ok())
            .flatten();
        if scanned_from.is_none() || scanned_from != token_source {
            return Err(AppError::new(
                "PreviewUnavailable",
                "A preview is not available for this evidence.",
            ));
        }
        drop(store);
        preview::read_preview(root, &artifact, evidence_id)
    }

    pub fn list_artifact_summaries(&self) -> Result<Vec<ArtifactSummary>, AppError> {
        self.store()?
            .list_artifact_summaries()
            .map_err(|_| storage_failure())
    }

    /// Removes one artifact and its source row. The inspected folder is not
    /// modified: RE.LIC only ever read from it.
    pub fn delete_artifact(&self, id: Uuid) -> Result<(), AppError> {
        let mut store = self.store()?;
        match store.delete_artifact(&id) {
            Ok(()) => Ok(()),
            Err(StoreError::NotFound) => Err(AppError::new(
                "NotFound",
                "That artifact is no longer in the local vault.",
            )),
            Err(_) => Err(storage_failure()),
        }
    }

    pub fn get_preferences(&self) -> Result<Preferences, AppError> {
        let store = self.store()?;
        load_preferences(&store)
            .map_err(|_| AppError::new("StorageFailure", "Preferences could not be read."))
    }

    pub fn save_preferences(&self, preferences: &Preferences) -> Result<(), AppError> {
        validate_preferences(preferences)
            .map_err(|message| AppError::new("InvalidPreferences", &message))?;
        let mut store = self.store()?;
        save_preferences(&mut store, preferences)
            .map_err(|_| AppError::new("StorageFailure", "Preferences could not be saved."))
    }

    /// Built-in demonstration artifact. Performs no filesystem or database I/O
    /// and is never persisted.
    pub fn demo_artifact(&self) -> Artifact {
        assemble_artifact(
            "Demo Notes CLI".to_string(),
            ScanStatus::Complete,
            demo_evidence(),
            Vec::new(),
            Vec::new(),
            None,
            true,
        )
    }
}

/// Stable, non-reversible folder locator. Two FNV passes widen the digest; the
/// path itself is never stored. Windows paths are compared case-insensitively.
fn path_locator(canonical: &Path) -> String {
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

fn source_identity(root: &Path, store: &SqliteStore) -> Option<(String, String)> {
    let canonical = std::fs::canonicalize(root).ok()?;
    let locator = path_locator(&canonical);
    let key = store
        .source_key_for_locator(&locator)
        .ok()
        .flatten()
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    Some((locator, key))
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

fn map_scan_error(error: ScanError) -> AppError {
    match error {
        ScanError::RootNotAbsolute => AppError::new(
            INVALID_SOURCE,
            "The selected folder is not an absolute path.",
        ),
        ScanError::RootNotFound => {
            AppError::new(INVALID_SOURCE, "The selected folder does not exist.")
        }
        ScanError::RootInaccessible => AppError::new(
            INACCESSIBLE_SOURCE,
            "The selected folder could not be read.",
        ),
        ScanError::RootNotDirectory => {
            AppError::new(UNSUPPORTED_SOURCE, "The selected source is not a folder.")
        }
        ScanError::RootIsLink => AppError::new(
            UNSUPPORTED_SOURCE,
            "A symbolic link cannot be selected as a scan source.",
        ),
        ScanError::InvalidOptions(_) => {
            AppError::new(INVALID_OPTIONS, "The scan exclusions are not valid.")
        }
        ScanError::Cancelled => cancelled_error(),
    }
}

fn emit_analysis_progress(
    progress: &mut Option<&mut dyn FnMut(ScanProgress)>,
    entries_seen: usize,
    files_analyzed: usize,
    bytes_analyzed: u64,
    total_files: usize,
    elapsed: Duration,
) {
    if let Some(callback) = progress.as_mut() {
        callback(ScanProgress {
            phase: ScanPhase::Analyzing,
            entries_seen,
            files_found: files_analyzed,
            total_files,
            bytes_found: bytes_analyzed,
            elapsed,
        });
    }
}

fn check_cancelled(cancelled: Option<&ScanCancellation>) -> Result<(), AppError> {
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

#[allow(clippy::too_many_arguments)]
fn assemble_artifact(
    source_name: String,
    status: ScanStatus,
    evidence: Vec<Evidence>,
    analysis_findings: Vec<Finding>,
    dependencies: Vec<Dependency>,
    profile: Option<ProjectProfile>,
    demo: bool,
) -> Artifact {
    let capabilities = rules::derive_capabilities(&evidence);
    let mut findings = rules::derive_findings(&evidence);
    findings.extend(analysis_findings);
    // The report is prioritised: impact first, then how well the claim is
    // supported. Sorting here keeps every projection (DTO, export, tests)
    // consistent.
    findings.sort_by(|left, right| {
        right
            .severity
            .rank()
            .cmp(&left.severity.rank())
            .then_with(|| right.confidence.total_cmp(&left.confidence))
    });
    let opportunities = rules::derive_opportunities(&capabilities, &evidence);
    let graph = rules::build_opportunity_graph(&capabilities, &findings, &opportunities);
    let resurrections = opportunities
        .iter()
        .map(|opportunity| {
            rules::build_resurrection(opportunity, &capabilities, &findings, &evidence)
        })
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
        dependencies,
        profile,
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
