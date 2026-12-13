//! Scan-pipeline helpers: error mapping, progress, cancellation and artifact assembly.

use super::*;

pub(super) fn map_scan_error(error: ScanError) -> AppError {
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

pub(super) fn emit_analysis_progress(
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

pub(super) fn check_cancelled(cancelled: Option<&ScanCancellation>) -> Result<(), AppError> {
    if cancelled.is_some_and(ScanCancellation::is_cancelled) {
        return Err(cancelled_error());
    }
    Ok(())
}

pub(super) fn cancelled_error() -> AppError {
    AppError::new(SCAN_CANCELLED, "The scan was cancelled.")
}

pub(super) fn storage_failure() -> AppError {
    AppError::new(
        STORAGE_FAILURE,
        "The local artifact store could not complete the request.",
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn assemble_artifact(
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

pub(super) fn now_rfc3339() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}
