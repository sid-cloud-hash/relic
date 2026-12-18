//! The ten renderer-facing commands and their DTO mapping.
//!
//! Commands contain no business logic: they validate the request, coordinate
//! scan serialization, and map domain values into serializable DTOs.
//!
//! The absolute path chosen in the native folder picker never crosses this
//! boundary. The picker stores it in [`AppState`] and returns a random,
//! bounded-lifetime token; `scan_source` accepts only that token. A renderer
//! that bypassed the picker therefore cannot request an arbitrary directory.
//! Persisted artifacts keep relative paths only, and file contents or secret
//! values never cross the boundary either way.

use std::collections::HashSet;

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use uuid::Uuid;

use crate::app_state::AppState;
use crate::discovery::{ScanOptions, ScanPhase, ScanProgress};
use crate::domain::diff::ArtifactDiff;
use crate::domain::model::{
    Artifact, ArtifactSummary, Capability, ClaimType, Dependency, Evidence, Finding, GraphEdge,
    GraphNode, Opportunity, ProjectProfile, Resurrection, ScanStatus, Severity,
};
use crate::error::AppError;
use crate::services::archaeology::ArchaeologyService;
use crate::services::preferences::Preferences;
use crate::services::preview::EvidencePreview;

mod dto;
mod mapping;

pub use dto::{
    ArtifactDto, ArtifactSummaryDto, CapabilityDto, DependencyDto, EvidenceDto, FindingDto,
    GraphDto, GraphEdgeDto, GraphNodeDto, OpportunityDto, ProfileDto, ResurrectionDto,
    ScanProgressDto,
};

use mapping::{artifact_dto, status_label};

fn with_service<T>(
    state: &State<'_, AppState>,
    action: impl FnOnce(&ArchaeologyService) -> Result<T, AppError>,
) -> Result<T, AppError> {
    action(&state.service)
}

fn not_found() -> AppError {
    AppError::new("NotFound", "The requested artifact was not found.")
}

fn parse_artifact_id(value: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(value).map_err(|_| not_found())
}

/// Opens the native folder picker and returns an opaque handle for the chosen
/// folder. The path itself stays in this process.
// The blocking dialog waits for the desktop event loop. The command must run
// off the main thread, like export_artifact_markdown below.
#[tauri::command(async)]
pub fn select_source_directory(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, AppError> {
    match app.dialog().file().blocking_pick_folder() {
        Some(file_path) => file_path
            .into_path()
            .map(|path| Some(state.register_source(path)))
            .map_err(|_| {
                AppError::new(
                    "UnsupportedSource",
                    "The selected folder could not be used as a scan source.",
                )
            }),
        None => Ok(None),
    }
}

/// A scan reads and hashes many files, so it runs on a blocking worker thread.
/// Waiting for that worker inside an async command keeps the IPC runtime free
/// to answer `cancel_scan` and vault reads while the scan is in progress.
#[tauri::command]
pub async fn scan_source(
    state: State<'_, AppState>,
    source_token: String, // nosemgrep: an in-memory handle for a folder the user picked, not a credential
    exclusions: Option<Vec<String>>,
    on_progress: Channel<ScanProgressDto>,
) -> Result<ArtifactDto, AppError> {
    let root = state.resolve_source(&source_token).ok_or_else(|| {
        AppError::new(
            "InvalidSource",
            "The selected folder is no longer available. Select it again.",
        )
    })?;
    let options = ScanOptions::from_exclusions(exclusions.unwrap_or_default())
        .map_err(|error| AppError::new("InvalidOptions", &error.to_string()))?;
    // Allocate the generation before waiting for the gate so a cancel aimed at
    // a queued request is not lost.
    let cancellation = state.begin_scan();
    let service = std::sync::Arc::clone(&state.service);
    let gate = std::sync::Arc::clone(&state.scan_gate);

    tauri::async_runtime::spawn_blocking(move || {
        // The gate guards no data, so a panic while holding it must not wedge
        // every later scan until restart.
        let _gate = gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut progress = |snapshot: ScanProgress| {
            let _ = on_progress.send(ScanProgressDto::from(snapshot));
        };
        service
            .scan_source_with_options(root, &options, Some(&cancellation), Some(&mut progress))
            .map(|artifact| artifact_dto(&service, &artifact))
    })
    .await
    .map_err(|_| {
        AppError::new(
            "ScanFailed",
            "The scan worker stopped before the scan completed.",
        )
    })?
}

/// Requests cooperative cancellation of the newest scan request. It touches
/// only atomics, so it answers even while a scan is running.
#[tauri::command]
pub fn cancel_scan(state: State<'_, AppState>) {
    state.request_cancel();
}

/// Exchanges a folder dropped onto the window for an opaque source token. The
/// renderer polls this after a drop; the path itself never leaves this process.
#[tauri::command]
pub fn take_dropped_source(state: State<'_, AppState>) -> Option<String> {
    state.take_dropped_source()
}

/// Change summary against the previous scan of the same folder. Comparison
/// happens here, so the renderer never learns how scans are linked.
#[tauri::command(async)]
pub fn compare_artifact(
    state: State<'_, AppState>,
    artifact_id: String,
) -> Result<Option<ArtifactDiff>, AppError> {
    let id = parse_artifact_id(&artifact_id)?;
    with_service(&state, |service| service.compare_artifact(id))
}

/// Bounded, read-only snippet around one evidence row. Requires the live
/// source token, so preview is scoped to folders selected in this session.
#[tauri::command(async)]
pub fn read_evidence_preview(
    state: State<'_, AppState>,
    source_token: String, // nosemgrep: an in-memory handle for a folder the user picked, not a credential
    artifact_id: String,
    evidence_id: String,
) -> Result<EvidencePreview, AppError> {
    let root = state.resolve_source(&source_token).ok_or_else(|| {
        AppError::new(
            "InvalidSource",
            "The selected folder is no longer available. Select it again.",
        )
    })?;
    let artifact_id = parse_artifact_id(&artifact_id)?;
    let evidence_id = parse_artifact_id(&evidence_id)?;
    with_service(&state, |service| {
        service.preview_evidence(&root, artifact_id, evidence_id)
    })
}

#[tauri::command(async)]
pub fn get_artifact(
    state: State<'_, AppState>,
    artifact_id: String,
) -> Result<Option<ArtifactDto>, AppError> {
    let id = parse_artifact_id(&artifact_id)?;
    with_service(&state, |service| {
        service.get_artifact(id).map(|artifact| {
            artifact
                .as_ref()
                .map(|artifact| artifact_dto(service, artifact))
        })
    })
}

/// The vault lists summaries; full artifacts are loaded on demand through
/// `get_artifact`, so the renderer never holds every evidence row at once.
#[tauri::command(async)]
pub fn list_artifacts(state: State<'_, AppState>) -> Result<Vec<ArtifactSummaryDto>, AppError> {
    with_service(&state, |service| {
        service
            .list_artifact_summaries()
            .map(|summaries| summaries.iter().map(ArtifactSummaryDto::from).collect())
    })
}

#[tauri::command(async)]
pub fn load_demo_artifact(state: State<'_, AppState>) -> Result<ArtifactDto, AppError> {
    with_service(&state, |service| {
        Ok(ArtifactDto::from(&service.demo_artifact()))
    })
}

/// Deletes one local artifact and its rows. It never touches the inspected
/// folder, because RE.LIC only ever read from it.
#[tauri::command(async)]
pub fn delete_artifact(state: State<'_, AppState>, artifact_id: String) -> Result<(), AppError> {
    let id = parse_artifact_id(&artifact_id)?;
    with_service(&state, |service| service.delete_artifact(id))
}

#[tauri::command(async)]
pub fn get_preferences(state: State<'_, AppState>) -> Result<Preferences, AppError> {
    with_service(&state, |service| service.get_preferences())
}

#[tauri::command(async)]
pub fn save_preferences(
    state: State<'_, AppState>,
    preferences: Preferences,
) -> Result<(), AppError> {
    with_service(&state, |service| service.save_preferences(&preferences))
}

/// Writes the report to a location chosen in the native save dialog. The
/// renderer only names the artifact; it never supplies the destination path or
/// the report content. Returns the saved file name, or `None` on cancel.
#[tauri::command(async)]
pub fn export_artifact_markdown(
    app: AppHandle,
    state: State<'_, AppState>,
    artifact_id: String,
) -> Result<Option<String>, AppError> {
    let id = parse_artifact_id(&artifact_id)?;
    let artifact =
        with_service(&state, |service| service.get_artifact(id))?.ok_or_else(not_found)?;
    let markdown = crate::export::markdown::render_markdown(&artifact);
    let file_name = crate::export::markdown::default_file_name(&artifact);
    let Some(target) = app
        .dialog()
        .file()
        .add_filter("Markdown", &["md"])
        .set_file_name(&file_name)
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = target
        .into_path()
        .map_err(|_| AppError::new("ExportFailed", "That location cannot be written to."))?;
    std::fs::write(&path, markdown).map_err(|_| {
        AppError::new(
            "ExportFailed",
            "The report could not be written to that location.",
        )
    })?;
    Ok(path
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_string))
}

#[cfg(test)]
mod tests;
