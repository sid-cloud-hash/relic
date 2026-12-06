//! Immutable domain model for RE.LIC scan projections.
//!
//! `Capability`, `Finding`, and `Opportunity` carry a documented invariant:
//! `evidence_ids` must never be empty. Use the `new` constructors to enforce it
//! at construction time, and `SqliteStore::save_artifact` re-validates it at the
//! persistence boundary (returning `StoreError::InvalidArtifact` rather than
//! storing an unsupported claim).

use serde::Serialize;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ClaimType {
    ObservedFact,
    InferredInsight,
    Hypothesis,
    Recommendation,
}

impl ClaimType {
    pub fn as_str(self) -> &'static str {
        match self {
            ClaimType::ObservedFact => "ObservedFact",
            ClaimType::InferredInsight => "InferredInsight",
            ClaimType::Hypothesis => "Hypothesis",
            ClaimType::Recommendation => "Recommendation",
        }
    }

    pub fn from_storage(value: &str) -> Option<Self> {
        match value {
            "ObservedFact" => Some(ClaimType::ObservedFact),
            "InferredInsight" => Some(ClaimType::InferredInsight),
            "Hypothesis" => Some(ClaimType::Hypothesis),
            "Recommendation" => Some(ClaimType::Recommendation),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Evidence {
    pub id: Uuid,
    pub category: String,
    pub observation: String,
    pub relative_path: String,
    pub line_start: Option<u32>,
    pub line_end: Option<u32>,
    pub file_fingerprint: String,
    pub confidence: f32,
    pub redacted: bool,
    pub rule_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EvidenceLink {
    pub evidence_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Capability {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub claim_type: ClaimType,
    pub confidence: f32,
    pub evidence_ids: Vec<Uuid>,
    pub rule_id: String,
}

impl Capability {
    /// Invariant: `evidence_ids` is non-empty. Returns `None` otherwise.
    pub fn new(
        name: impl Into<String>,
        description: impl Into<String>,
        claim_type: ClaimType,
        confidence: f32,
        evidence_ids: Vec<Uuid>,
        rule_id: impl Into<String>,
    ) -> Option<Self> {
        if evidence_ids.is_empty() {
            return None;
        }
        Some(Self {
            id: Uuid::new_v4(),
            name: name.into(),
            description: description.into(),
            claim_type,
            confidence,
            evidence_ids,
            rule_id: rule_id.into(),
        })
    }
}

/// Impact of a finding if it is accurate. Severity never implies certainty:
/// an uncertain hypothesis can be high impact, and the claim type still says
/// how well the finding is supported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    #[default]
    Info,
    Low,
    Medium,
    High,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Low => "low",
            Severity::Medium => "medium",
            Severity::High => "high",
        }
    }

    pub fn from_storage(value: &str) -> Option<Self> {
        match value {
            "info" => Some(Severity::Info),
            "low" => Some(Severity::Low),
            "medium" => Some(Severity::Medium),
            "high" => Some(Severity::High),
            _ => None,
        }
    }

    pub fn rank(self) -> u8 {
        match self {
            Severity::Info => 0,
            Severity::Low => 1,
            Severity::Medium => 2,
            Severity::High => 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    pub id: Uuid,
    pub title: String,
    pub description: String,
    pub claim_type: ClaimType,
    pub confidence: f32,
    pub severity: Severity,
    pub recommendation: String,
    pub evidence_ids: Vec<Uuid>,
    pub rule_id: String,
}

impl Finding {
    /// Invariant: `evidence_ids` is non-empty. Returns `None` otherwise.
    /// New findings default to informational impact and no recommendation;
    /// use [`Finding::with_guidance`] to attach both.
    pub fn new(
        title: impl Into<String>,
        description: impl Into<String>,
        claim_type: ClaimType,
        confidence: f32,
        evidence_ids: Vec<Uuid>,
        rule_id: impl Into<String>,
    ) -> Option<Self> {
        if evidence_ids.is_empty() {
            return None;
        }
        Some(Self {
            id: Uuid::new_v4(),
            title: title.into(),
            description: description.into(),
            claim_type,
            confidence,
            severity: Severity::Info,
            recommendation: String::new(),
            evidence_ids,
            rule_id: rule_id.into(),
        })
    }

    pub fn with_guidance(mut self, severity: Severity, recommendation: impl Into<String>) -> Self {
        self.severity = severity;
        self.recommendation = recommendation.into();
        self
    }
}

/// One declared dependency, parsed from a manifest or a lockfile. Indirect
/// entries only exist when a lockfile was present and readable.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Dependency {
    pub id: Uuid,
    pub ecosystem: String,
    pub name: String,
    pub version_req: String,
    pub resolved_version: Option<String>,
    pub scope: String,
    pub direct: bool,
    pub manifest_path: String,
    pub line_start: Option<u32>,
}

/// Aggregate measurements for one artifact. Present only when at least one
/// file was actually measured, so a demo or empty artifact never displays
/// zeros as if they were observed.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct ProjectProfile {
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

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Opportunity {
    pub id: Uuid,
    pub title: String,
    pub description: String,
    pub claim_type: ClaimType,
    pub confidence: f32,
    pub capability_ids: Vec<Uuid>,
    pub evidence_ids: Vec<Uuid>,
    pub status: String,
    pub rule_id: String,
}

impl Opportunity {
    /// Invariant: `evidence_ids` is non-empty. Returns `None` otherwise.
    pub fn new(
        title: impl Into<String>,
        description: impl Into<String>,
        claim_type: ClaimType,
        confidence: f32,
        capability_ids: Vec<Uuid>,
        evidence_ids: Vec<Uuid>,
        rule_id: impl Into<String>,
    ) -> Option<Self> {
        if evidence_ids.is_empty() {
            return None;
        }
        Some(Self {
            id: Uuid::new_v4(),
            title: title.into(),
            description: description.into(),
            claim_type,
            confidence,
            capability_ids,
            evidence_ids,
            status: "open".to_string(),
            rule_id: rule_id.into(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum GraphLayer {
    Repository,
    Capability,
    Problem,
    Audience,
    Product,
    Monetization,
    Resurrection,
}

impl GraphLayer {
    pub fn as_str(self) -> &'static str {
        match self {
            GraphLayer::Repository => "repository",
            GraphLayer::Capability => "capability",
            GraphLayer::Problem => "problem",
            GraphLayer::Audience => "audience",
            GraphLayer::Product => "product",
            GraphLayer::Monetization => "monetization",
            GraphLayer::Resurrection => "resurrection",
        }
    }

    pub fn from_storage(value: &str) -> Option<Self> {
        match value {
            "repository" => Some(GraphLayer::Repository),
            "capability" => Some(GraphLayer::Capability),
            "problem" => Some(GraphLayer::Problem),
            "audience" => Some(GraphLayer::Audience),
            "product" => Some(GraphLayer::Product),
            "monetization" => Some(GraphLayer::Monetization),
            "resurrection" => Some(GraphLayer::Resurrection),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GraphNode {
    pub id: String,
    pub layer: GraphLayer,
    pub label: String,
    pub claim_type: ClaimType,
    pub confidence: f32,
    pub evidence_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GraphEdge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub relationship: String,
    pub claim_type: ClaimType,
    pub confidence: f32,
    pub evidence_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct OpportunityGraph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Resurrection {
    pub id: Uuid,
    pub opportunity_id: Uuid,
    pub title: String,
    pub claim_type: ClaimType,
    pub confidence: f32,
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
    pub finding_ids: Vec<Uuid>,
    pub capability_ids: Vec<Uuid>,
    pub evidence_ids: Vec<Uuid>,
    pub rule_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ScanStatus {
    Complete,
    Partial,
    Empty,
}

impl ScanStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ScanStatus::Complete => "complete",
            ScanStatus::Partial => "partial",
            ScanStatus::Empty => "empty",
        }
    }

    pub fn from_storage(value: &str) -> Option<Self> {
        match value {
            "complete" => Some(ScanStatus::Complete),
            "partial" => Some(ScanStatus::Partial),
            "empty" => Some(ScanStatus::Empty),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Artifact {
    pub id: Uuid,
    pub source_name: String,
    pub scanned_at: String,
    pub status: ScanStatus,
    pub evidence: Vec<Evidence>,
    pub findings: Vec<Finding>,
    pub capabilities: Vec<Capability>,
    pub opportunities: Vec<Opportunity>,
    pub graph: OpportunityGraph,
    pub resurrections: Vec<Resurrection>,
    pub dependencies: Vec<Dependency>,
    pub profile: Option<ProjectProfile>,
    pub demo: bool,
}

/// Projection of a stored artifact for vault listing. It deliberately omits
/// evidence, findings, and graph so listing many artifacts stays small.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ArtifactSummary {
    pub id: Uuid,
    pub source_name: String,
    pub scanned_at: String,
    pub status: ScanStatus,
    pub finding_count: u32,
    pub high_severity_count: u32,
    pub has_previous_scan: bool,
}

impl Artifact {
    /// Test-only constructor: one redacted secret evidence item first, then a
    /// manifest observation. The raw fixture value never enters the artifact.
    pub fn for_test_with_redacted_secret() -> Self {
        let secret_id = Uuid::new_v4();
        let manifest_id = Uuid::new_v4();
        let capability_id = Uuid::new_v4();
        let opportunity_id = Uuid::new_v4();

        let evidence = vec![
            Evidence {
                id: secret_id,
                category: "secret".to_string(),
                observation: "Potential credential detected [REDACTED]".to_string(),
                relative_path: ".env.example".to_string(),
                line_start: Some(1),
                line_end: Some(1),
                file_fingerprint: "fingerprint-secret".to_string(),
                confidence: 0.9,
                redacted: true,
                rule_id: "secret.detect".to_string(),
            },
            Evidence {
                id: manifest_id,
                category: "manifest".to_string(),
                observation: "Detected manifest for relic-mini-repo".to_string(),
                relative_path: "package.json".to_string(),
                line_start: None,
                line_end: None,
                file_fingerprint: "fingerprint-manifest".to_string(),
                confidence: 1.0,
                redacted: false,
                rule_id: "manifest.detect".to_string(),
            },
        ];

        let capability = Capability {
            id: capability_id,
            name: "RelicClient".to_string(),
            description: "Reusable HTTP client module with an associated test".to_string(),
            claim_type: ClaimType::InferredInsight,
            confidence: 0.7,
            evidence_ids: vec![secret_id, manifest_id],
            rule_id: "capability.tested-module".to_string(),
        };

        let finding = Finding {
            id: Uuid::new_v4(),
            title: "Detected technology stack".to_string(),
            description: "TypeScript project with a package manifest".to_string(),
            claim_type: ClaimType::ObservedFact,
            confidence: 0.9,
            severity: Severity::Info,
            recommendation: String::new(),
            evidence_ids: vec![manifest_id],
            rule_id: "stack.manifest".to_string(),
        };

        let opportunity = Opportunity {
            id: opportunity_id,
            title: "Product direction: RelicClient".to_string(),
            description: "Reuse the tested client as a product foundation".to_string(),
            claim_type: ClaimType::Hypothesis,
            confidence: 0.5,
            capability_ids: vec![capability_id],
            evidence_ids: vec![secret_id, manifest_id],
            status: "open".to_string(),
            rule_id: "opportunity.product-direction".to_string(),
        };

        let resurrection = Resurrection {
            id: Uuid::new_v4(),
            opportunity_id,
            title: "Resurrection plan: RelicClient".to_string(),
            claim_type: ClaimType::Recommendation,
            confidence: 0.5,
            product_concept: "A focused client library".to_string(),
            target_customer: "Teams integrating the same HTTP client".to_string(),
            problem_statement: "The tested client is dormant".to_string(),
            value_proposition: "Reuse proven client code instead of rewriting it".to_string(),
            existing_assets: vec!["RelicClient module".to_string()],
            missing_pieces: vec!["Packaging and documentation".to_string()],
            mvp_scope: vec![
                "Package the client".to_string(),
                "Publish usage docs".to_string(),
            ],
            technical_roadmap: vec![
                "Harden retries".to_string(),
                "Add release automation".to_string(),
            ],
            validation_experiment: "Ship the package to five internal consumers".to_string(),
            assumptions: vec!["Demand for the client is unverified".to_string()],
            uncertainty: vec!["No market data was collected".to_string()],
            finding_ids: vec![],
            capability_ids: vec![capability_id],
            evidence_ids: vec![secret_id, manifest_id],
            rule_id: "resurrection.scope".to_string(),
        };

        let graph = OpportunityGraph::default();

        Artifact {
            id: Uuid::new_v4(),
            source_name: "relic-mini-repo".to_string(),
            scanned_at: "2026-09-23T10:00:00Z".to_string(),
            status: ScanStatus::Complete,
            evidence,
            findings: vec![finding],
            capabilities: vec![capability],
            opportunities: vec![opportunity],
            graph,
            resurrections: vec![resurrection],
            dependencies: Vec::new(),
            profile: None,
            demo: false,
        }
    }
}
