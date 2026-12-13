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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceDto {
    pub id: String,
    pub category: String,
    pub observation: String,
    pub relative_path: String,
    pub line_start: Option<u32>,
    pub line_end: Option<u32>,
    pub confidence: f32,
    pub redacted: bool,
    pub rule_id: String,
    pub file_fingerprint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FindingDto {
    pub id: String,
    pub claim_type: ClaimType,
    pub confidence: f32,
    pub severity: Severity,
    pub recommendation: String,
    pub evidence_ids: Vec<String>,
    pub title: String,
    pub summary: String,
    pub rule_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyDto {
    pub id: String,
    pub ecosystem: String,
    pub name: String,
    pub version_req: String,
    pub resolved_version: Option<String>,
    pub scope: String,
    pub direct: bool,
    pub manifest_path: String,
    pub line_start: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileDto {
    pub primary_language: String,
    pub languages: u32,
    pub code_files: u32,
    pub test_files: u32,
    pub documentation_files: u32,
    pub config_files: u32,
    pub manifest_files: u32,
    pub entry_points: u32,
    pub total_lines: u32,
    pub measured_code_files: u32,
    pub truncated_files: u32,
    pub test_ratio: f32,
    pub generated_files: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityDto {
    pub id: String,
    pub claim_type: ClaimType,
    pub confidence: f32,
    pub evidence_ids: Vec<String>,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpportunityDto {
    pub id: String,
    pub claim_type: ClaimType,
    pub confidence: f32,
    pub evidence_ids: Vec<String>,
    pub title: String,
    pub rationale: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphNodeDto {
    pub id: String,
    pub claim_type: ClaimType,
    pub confidence: f32,
    pub evidence_ids: Vec<String>,
    pub label: String,
    pub kind: String,
    pub finding_ids: Vec<String>,
    pub opportunity_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphEdgeDto {
    pub id: String,
    pub claim_type: ClaimType,
    pub confidence: f32,
    pub evidence_ids: Vec<String>,
    pub source_id: String,
    pub target_id: String,
    pub relationship: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphDto {
    pub nodes: Vec<GraphNodeDto>,
    pub edges: Vec<GraphEdgeDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResurrectionDto {
    pub id: String,
    pub opportunity_id: String,
    pub claim_type: ClaimType,
    pub confidence: f32,
    pub evidence_ids: Vec<String>,
    pub title: String,
    pub finding_ids: Vec<String>,
    pub capability_ids: Vec<String>,
    pub product_concept: String,
    pub target_customer: String,
    pub problem_statement: String,
    pub value_proposition: String,
    pub existing_assets: Vec<String>,
    pub missing_pieces: Vec<String>,
    pub mvp_scope: Vec<String>,
    pub technical_roadmap: Vec<String>,
    pub validation_experiment: String,
    pub assumptions: Vec<String>,
    pub uncertainty: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactSummaryDto {
    pub id: String,
    pub source_name: String,
    pub scanned_at: String,
    pub status: String,
    pub finding_count: u32,
    pub high_severity_count: u32,
    pub has_previous_scan: bool,
}

impl From<&ArtifactSummary> for ArtifactSummaryDto {
    fn from(summary: &ArtifactSummary) -> Self {
        Self {
            id: summary.id.to_string(),
            source_name: summary.source_name.clone(),
            scanned_at: summary.scanned_at.clone(),
            status: status_label(summary.status),
            finding_count: summary.finding_count,
            high_severity_count: summary.high_severity_count,
            has_previous_scan: summary.has_previous_scan,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactDto {
    pub id: String,
    pub source_name: String,
    pub scanned_at: String,
    pub status: String,
    pub findings: Vec<FindingDto>,
    pub capabilities: Vec<CapabilityDto>,
    pub evidence: Vec<EvidenceDto>,
    pub opportunities: Vec<OpportunityDto>,
    pub graph: GraphDto,
    pub resurrections: Vec<ResurrectionDto>,
    pub dependencies: Vec<DependencyDto>,
    pub profile: Option<ProfileDto>,
    pub demo: bool,
    pub has_previous_scan: bool,
}

impl From<&Evidence> for EvidenceDto {
    fn from(evidence: &Evidence) -> Self {
        Self {
            id: evidence.id.to_string(),
            category: evidence.category.clone(),
            observation: evidence.observation.clone(),
            relative_path: evidence.relative_path.clone(),
            line_start: evidence.line_start,
            line_end: evidence.line_end,
            confidence: evidence.confidence,
            redacted: evidence.redacted,
            rule_id: evidence.rule_id.clone(),
            file_fingerprint: evidence.file_fingerprint.clone(),
        }
    }
}

impl From<&Finding> for FindingDto {
    fn from(finding: &Finding) -> Self {
        Self {
            id: finding.id.to_string(),
            claim_type: finding.claim_type,
            confidence: finding.confidence,
            severity: finding.severity,
            recommendation: finding.recommendation.clone(),
            evidence_ids: string_ids(&finding.evidence_ids),
            title: finding.title.clone(),
            summary: finding.description.clone(),
            rule_id: finding.rule_id.clone(),
        }
    }
}

impl From<&Dependency> for DependencyDto {
    fn from(dependency: &Dependency) -> Self {
        Self {
            id: dependency.id.to_string(),
            ecosystem: dependency.ecosystem.clone(),
            name: dependency.name.clone(),
            version_req: dependency.version_req.clone(),
            resolved_version: dependency.resolved_version.clone(),
            scope: dependency.scope.clone(),
            direct: dependency.direct,
            manifest_path: dependency.manifest_path.clone(),
            line_start: dependency.line_start,
        }
    }
}

impl From<&ProjectProfile> for ProfileDto {
    fn from(profile: &ProjectProfile) -> Self {
        Self {
            primary_language: profile.primary_language.clone(),
            languages: profile.languages,
            code_files: profile.code_files,
            test_files: profile.test_files,
            documentation_files: profile.documentation_files,
            config_files: profile.config_files,
            manifest_files: profile.manifest_files,
            entry_points: profile.entry_points,
            total_lines: profile.total_lines,
            measured_code_files: profile.measured_code_files,
            truncated_files: profile.truncated_files,
            test_ratio: profile.test_ratio,
            generated_files: profile.generated_files,
        }
    }
}

impl From<&Capability> for CapabilityDto {
    fn from(capability: &Capability) -> Self {
        Self {
            id: capability.id.to_string(),
            claim_type: capability.claim_type,
            confidence: capability.confidence,
            evidence_ids: string_ids(&capability.evidence_ids),
            name: capability.name.clone(),
            description: capability.description.clone(),
        }
    }
}

impl From<&Opportunity> for OpportunityDto {
    fn from(opportunity: &Opportunity) -> Self {
        Self {
            id: opportunity.id.to_string(),
            claim_type: opportunity.claim_type,
            confidence: opportunity.confidence,
            evidence_ids: string_ids(&opportunity.evidence_ids),
            title: opportunity.title.clone(),
            rationale: opportunity.description.clone(),
        }
    }
}

impl From<&GraphNode> for GraphNodeDto {
    fn from(node: &GraphNode) -> Self {
        Self::with_links(node, Vec::new(), Vec::new())
    }
}

impl GraphNodeDto {
    fn with_links(
        node: &GraphNode,
        finding_ids: Vec<String>,
        opportunity_ids: Vec<String>,
    ) -> Self {
        Self {
            id: node.id.clone(),
            claim_type: node.claim_type,
            confidence: node.confidence,
            evidence_ids: string_ids(&node.evidence_ids),
            label: node.label.clone(),
            kind: node.layer.as_str().to_string(),
            finding_ids,
            opportunity_ids,
        }
    }
}

/// A graph node links to findings and opportunities that share at least one
/// evidence row. This keeps the drawer grounded in stored evidence instead of
/// guessing from node-id conventions.
fn graph_nodes(artifact: &Artifact) -> Vec<GraphNodeDto> {
    artifact
        .graph
        .nodes
        .iter()
        .map(|node| {
            let evidence: HashSet<Uuid> = node.evidence_ids.iter().copied().collect();
            let finding_ids = artifact
                .findings
                .iter()
                .filter(|finding| {
                    !evidence.is_empty()
                        && finding.evidence_ids.iter().any(|id| evidence.contains(id))
                })
                .map(|finding| finding.id.to_string())
                .collect();
            let opportunity_ids = artifact
                .opportunities
                .iter()
                .filter(|opportunity| {
                    !evidence.is_empty()
                        && opportunity
                            .evidence_ids
                            .iter()
                            .any(|id| evidence.contains(id))
                })
                .map(|opportunity| opportunity.id.to_string())
                .collect();
            GraphNodeDto::with_links(node, finding_ids, opportunity_ids)
        })
        .collect()
}

impl From<&GraphEdge> for GraphEdgeDto {
    fn from(edge: &GraphEdge) -> Self {
        Self {
            id: edge.id.clone(),
            claim_type: edge.claim_type,
            confidence: edge.confidence,
            evidence_ids: string_ids(&edge.evidence_ids),
            source_id: edge.from.clone(),
            target_id: edge.to.clone(),
            relationship: edge.relationship.clone(),
        }
    }
}

impl From<&Resurrection> for ResurrectionDto {
    fn from(resurrection: &Resurrection) -> Self {
        Self {
            id: resurrection.id.to_string(),
            opportunity_id: resurrection.opportunity_id.to_string(),
            claim_type: resurrection.claim_type,
            confidence: resurrection.confidence,
            evidence_ids: string_ids(&resurrection.evidence_ids),
            title: resurrection.title.clone(),
            finding_ids: string_ids(&resurrection.finding_ids),
            capability_ids: string_ids(&resurrection.capability_ids),
            product_concept: resurrection.product_concept.clone(),
            target_customer: resurrection.target_customer.clone(),
            problem_statement: resurrection.problem_statement.clone(),
            value_proposition: resurrection.value_proposition.clone(),
            existing_assets: resurrection.existing_assets.clone(),
            missing_pieces: resurrection.missing_pieces.clone(),
            mvp_scope: resurrection.mvp_scope.clone(),
            technical_roadmap: resurrection.technical_roadmap.clone(),
            validation_experiment: resurrection.validation_experiment.clone(),
            assumptions: resurrection.assumptions.clone(),
            uncertainty: resurrection.uncertainty.clone(),
        }
    }
}

impl From<&Artifact> for ArtifactDto {
    fn from(artifact: &Artifact) -> Self {
        Self {
            id: artifact.id.to_string(),
            source_name: artifact.source_name.clone(),
            scanned_at: artifact.scanned_at.clone(),
            status: status_label(artifact.status),
            findings: artifact.findings.iter().map(FindingDto::from).collect(),
            capabilities: artifact
                .capabilities
                .iter()
                .map(CapabilityDto::from)
                .collect(),
            evidence: artifact.evidence.iter().map(EvidenceDto::from).collect(),
            opportunities: artifact
                .opportunities
                .iter()
                .map(OpportunityDto::from)
                .collect(),
            graph: GraphDto {
                nodes: graph_nodes(artifact),
                edges: artifact
                    .graph
                    .edges
                    .iter()
                    .map(GraphEdgeDto::from)
                    .collect(),
            },
            resurrections: artifact
                .resurrections
                .iter()
                .map(ResurrectionDto::from)
                .collect(),
            dependencies: artifact
                .dependencies
                .iter()
                .map(DependencyDto::from)
                .collect(),
            profile: artifact.profile.as_ref().map(ProfileDto::from),
            demo: artifact.demo,
            has_previous_scan: false,
        }
    }
}

/// Adds vault history to the artifact DTO. Kept out of `From` because it needs
/// the store; a failed lookup only loses the "previous scan" hint.
fn artifact_dto(service: &ArchaeologyService, artifact: &Artifact) -> ArtifactDto {
    let mut dto = ArtifactDto::from(artifact);
    dto.has_previous_scan = service.has_previous_scan(artifact.id).unwrap_or(false);
    dto
}

fn status_label(status: ScanStatus) -> String {
    status.as_str().to_string()
}

fn string_ids(ids: &[Uuid]) -> Vec<String> {
    ids.iter().map(Uuid::to_string).collect()
}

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
#[tauri::command]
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

/// Path-free progress sent to the renderer while a scan runs. Counts and
/// elapsed time only: no file names, paths, or text.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgressDto {
    pub phase: &'static str,
    pub files_found: usize,
    pub total_files: usize,
    pub bytes_found: u64,
    pub elapsed_ms: u64,
}

impl From<ScanProgress> for ScanProgressDto {
    fn from(snapshot: ScanProgress) -> Self {
        Self {
            phase: match snapshot.phase {
                ScanPhase::Discovering => "discovering",
                ScanPhase::Analyzing => "analyzing",
            },
            files_found: snapshot.files_found,
            total_files: snapshot.total_files,
            bytes_found: snapshot.bytes_found,
            elapsed_ms: u64::try_from(snapshot.elapsed.as_millis()).unwrap_or(u64::MAX),
        }
    }
}

/// A scan reads and hashes many files, so it runs on a blocking worker thread.
/// Waiting for that worker inside an async command keeps the IPC runtime free
/// to answer `cancel_scan` and vault reads while the scan is in progress.
#[tauri::command]
pub async fn scan_source(
    state: State<'_, AppState>,
    source_token: String,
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
    source_token: String,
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
mod tests {
    use super::*;

    #[test]
    fn artifact_ids_are_validated_before_storage_lookup() {
        let invalid = parse_artifact_id("not-a-uuid").unwrap_err();
        assert_eq!(invalid.code, "NotFound");
        assert!(!invalid.message.contains("not-a-uuid"));

        let valid = Uuid::new_v4();
        assert_eq!(parse_artifact_id(&valid.to_string()).unwrap(), valid);
    }
}
