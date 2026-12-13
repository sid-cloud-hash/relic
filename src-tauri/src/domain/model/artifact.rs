//! The scan artifact: status, the full immutable projection, and its summary row.

use super::*;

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
