//! Mapping from domain values into renderer DTOs.

use super::*;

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
    pub(super) fn with_links(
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
pub(super) fn graph_nodes(artifact: &Artifact) -> Vec<GraphNodeDto> {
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
pub(super) fn artifact_dto(service: &ArchaeologyService, artifact: &Artifact) -> ArtifactDto {
    let mut dto = ArtifactDto::from(artifact);
    dto.has_previous_scan = service.has_previous_scan(artifact.id).unwrap_or(false);
    dto
}

pub(super) fn status_label(status: ScanStatus) -> String {
    status.as_str().to_string()
}

pub(super) fn string_ids(ids: &[Uuid]) -> Vec<String> {
    ids.iter().map(Uuid::to_string).collect()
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
