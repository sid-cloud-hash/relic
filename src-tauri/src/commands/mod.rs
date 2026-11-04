//! The five renderer-facing commands and their DTO mapping.
//!
//! Commands contain no business logic: they validate the request, take the
//! service lock for the call, and map domain values into serializable DTOs.
//! No absolute paths, file contents, or secret values cross this boundary.

use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use uuid::Uuid;

use crate::app_state::AppState;
use crate::domain::model::{
    Artifact, ArtifactSummary, Capability, ClaimType, Evidence, Finding, GraphEdge, GraphNode,
    Opportunity, Resurrection, ScanStatus,
};
use crate::error::AppError;
use crate::services::archaeology::ArchaeologyService;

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
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FindingDto {
    pub id: String,
    pub claim_type: ClaimType,
    pub confidence: f32,
    pub evidence_ids: Vec<String>,
    pub title: String,
    pub summary: String,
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
    pub opportunity_ids: Vec<String>,
    pub claim_type: ClaimType,
    pub confidence: f32,
    pub evidence_ids: Vec<String>,
    pub title: String,
    pub narrative: String,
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
}

impl From<&ArtifactSummary> for ArtifactSummaryDto {
    fn from(summary: &ArtifactSummary) -> Self {
        Self {
            id: summary.id.to_string(),
            source_name: summary.source_name.clone(),
            scanned_at: summary.scanned_at.clone(),
            status: status_label(summary.status),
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
    pub demo: bool,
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
        }
    }
}

impl From<&Finding> for FindingDto {
    fn from(finding: &Finding) -> Self {
        Self {
            id: finding.id.to_string(),
            claim_type: finding.claim_type,
            confidence: finding.confidence,
            evidence_ids: string_ids(&finding.evidence_ids),
            title: finding.title.clone(),
            summary: finding.description.clone(),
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
        Self {
            id: node.id.clone(),
            claim_type: node.claim_type,
            confidence: node.confidence,
            evidence_ids: string_ids(&node.evidence_ids),
            label: node.label.clone(),
            kind: node.layer.as_str().to_string(),
        }
    }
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
        let opportunity_id = resurrection.opportunity_id.to_string();
        Self {
            id: resurrection.id.to_string(),
            opportunity_id: opportunity_id.clone(),
            opportunity_ids: vec![opportunity_id],
            claim_type: resurrection.claim_type,
            confidence: resurrection.confidence,
            evidence_ids: string_ids(&resurrection.evidence_ids),
            title: resurrection.title.clone(),
            narrative: resurrection.value_proposition.clone(),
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
                nodes: artifact
                    .graph
                    .nodes
                    .iter()
                    .map(GraphNodeDto::from)
                    .collect(),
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
            demo: artifact.demo,
        }
    }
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
    let guard = state.service.lock().map_err(|_| {
        AppError::new(
            "StorageFailure",
            "The scan service is currently unavailable.",
        )
    })?;
    action(&guard)
}

fn not_found() -> AppError {
    AppError::new("InvalidSource", "The requested artifact was not found.")
}

fn parse_artifact_id(value: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(value).map_err(|_| not_found())
}

#[tauri::command]
pub fn select_source_directory(app: AppHandle) -> Result<Option<String>, AppError> {
    match app.dialog().file().blocking_pick_folder() {
        Some(file_path) => file_path
            .into_path()
            .map(|path| Some(path.to_string_lossy().into_owned()))
            .map_err(|_| {
                AppError::new(
                    "UnsupportedSource",
                    "The selected folder could not be used as a scan source.",
                )
            }),
        None => Ok(None),
    }
}

/// A scan reads and hashes many files, so it is dispatched off the main
/// thread; otherwise the window would stop repainting for the scan duration.
#[tauri::command(async)]
pub fn scan_source(state: State<'_, AppState>, root_path: String) -> Result<ArtifactDto, AppError> {
    let cancellation = state.begin_scan();
    with_service(&state, |service| {
        service
            .scan_source_cancellable(PathBuf::from(root_path), Some(&cancellation))
            .map(|artifact| ArtifactDto::from(&artifact))
    })
}

/// Requests cooperative cancellation of the newest scan request. It touches
/// only atomics, so it answers even while the scan holds the service lock.
#[tauri::command]
pub fn cancel_scan(state: State<'_, AppState>) {
    state.request_cancel();
}

#[tauri::command(async)]
pub fn get_artifact(
    state: State<'_, AppState>,
    artifact_id: String,
) -> Result<Option<ArtifactDto>, AppError> {
    let id = parse_artifact_id(&artifact_id)?;
    with_service(&state, |service| {
        service
            .get_artifact(id)
            .map(|artifact| artifact.as_ref().map(ArtifactDto::from))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artifact_ids_are_validated_before_storage_lookup() {
        let invalid = parse_artifact_id("not-a-uuid").unwrap_err();
        assert_eq!(invalid.code, "InvalidSource");
        assert!(!invalid.message.contains("not-a-uuid"));

        let valid = Uuid::new_v4();
        assert_eq!(parse_artifact_id(&valid.to_string()).unwrap(), valid);
    }
}
