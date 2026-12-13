//! Serializable DTOs that cross the renderer boundary.

use super::*;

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
