//! Privacy and link-integrity checks run before an artifact is written.

use super::*;

impl SqliteStore {
    pub(super) fn validate_privacy(&self, artifact: &Artifact) -> Result<(), StoreError> {
        if !is_safe_source_name(&artifact.source_name) {
            return Err(StoreError::InvalidArtifact(
                "source name must be a plain name, not a path".to_string(),
            ));
        }
        for evidence in &artifact.evidence {
            if !is_safe_relative_path(&evidence.relative_path) {
                return Err(StoreError::InvalidArtifact(
                    "evidence path must be a forward-slash relative path".to_string(),
                ));
            }
            if is_credential_category(&evidence.category) {
                if !evidence.redacted {
                    return Err(StoreError::InvalidArtifact(
                        "credential evidence must be redacted".to_string(),
                    ));
                }
                if evidence.observation != REDACTED_SECRET_OBSERVATION {
                    return Err(StoreError::InvalidArtifact(
                        "credential observation must use the redacted marker".to_string(),
                    ));
                }
            }
        }
        for dependency in &artifact.dependencies {
            if !is_safe_relative_path(&dependency.manifest_path) {
                return Err(StoreError::InvalidArtifact(
                    "dependency manifest path must be a forward-slash relative path".to_string(),
                ));
            }
            let fields = [
                Some(dependency.name.as_str()),
                Some(dependency.version_req.as_str()),
                dependency.resolved_version.as_deref(),
            ];
            if fields
                .into_iter()
                .flatten()
                .any(crate::intelligence::dependencies::dependency_text_is_sensitive)
            {
                return Err(StoreError::InvalidArtifact(
                    "dependency text must not carry credentials".to_string(),
                ));
            }
        }
        Ok(())
    }

    pub(super) fn validate_links(&self, artifact: &Artifact) -> Result<(), StoreError> {
        let evidence_ids: HashSet<Uuid> = artifact.evidence.iter().map(|item| item.id).collect();
        let capability_ids: HashSet<Uuid> =
            artifact.capabilities.iter().map(|item| item.id).collect();
        let finding_ids: HashSet<Uuid> = artifact.findings.iter().map(|item| item.id).collect();
        let opportunity_ids: HashSet<Uuid> =
            artifact.opportunities.iter().map(|item| item.id).collect();
        let node_ids: HashSet<&str> = artifact
            .graph
            .nodes
            .iter()
            .map(|node| node.id.as_str())
            .collect();

        for capability in &artifact.capabilities {
            if capability.evidence_ids.is_empty() {
                return Err(StoreError::InvalidArtifact(
                    "capability has no evidence links".to_string(),
                ));
            }
            ensure_links_exist(&evidence_ids, &capability.evidence_ids)?;
        }
        for finding in &artifact.findings {
            if finding.evidence_ids.is_empty() {
                return Err(StoreError::InvalidArtifact(
                    "finding has no evidence links".to_string(),
                ));
            }
            ensure_links_exist(&evidence_ids, &finding.evidence_ids)?;
        }
        for opportunity in &artifact.opportunities {
            if opportunity.evidence_ids.is_empty() {
                return Err(StoreError::InvalidArtifact(
                    "opportunity has no evidence links".to_string(),
                ));
            }
            ensure_links_exist(&evidence_ids, &opportunity.evidence_ids)?;
            ensure_links_exist(&capability_ids, &opportunity.capability_ids)?;
        }
        for node in &artifact.graph.nodes {
            if node.evidence_ids.is_empty() {
                return Err(StoreError::InvalidArtifact(
                    "graph node has no evidence links".to_string(),
                ));
            }
            ensure_links_exist(&evidence_ids, &node.evidence_ids)?;
        }
        for edge in &artifact.graph.edges {
            if edge.evidence_ids.is_empty() {
                return Err(StoreError::InvalidArtifact(
                    "graph edge has no evidence links".to_string(),
                ));
            }
            if !node_ids.contains(edge.from.as_str()) || !node_ids.contains(edge.to.as_str()) {
                return Err(StoreError::InvalidArtifact(
                    "graph edge references a node that is not in the artifact".to_string(),
                ));
            }
            ensure_links_exist(&evidence_ids, &edge.evidence_ids)?;
        }
        for resurrection in &artifact.resurrections {
            if resurrection.evidence_ids.is_empty() {
                return Err(StoreError::InvalidArtifact(
                    "resurrection has no evidence links".to_string(),
                ));
            }
            if !opportunity_ids.contains(&resurrection.opportunity_id) {
                return Err(StoreError::InvalidArtifact(
                    "resurrection references an opportunity that is not in the artifact"
                        .to_string(),
                ));
            }
            ensure_links_exist(&evidence_ids, &resurrection.evidence_ids)?;
            ensure_links_exist(&capability_ids, &resurrection.capability_ids)?;
            ensure_links_exist(&finding_ids, &resurrection.finding_ids)?;
        }
        Ok(())
    }
}

pub(super) fn is_credential_category(category: &str) -> bool {
    matches!(
        category.to_ascii_lowercase().as_str(),
        "secret" | "secrets" | "credential" | "credentials"
    )
}

pub(super) fn ensure_links_exist(known: &HashSet<Uuid>, links: &[Uuid]) -> Result<(), StoreError> {
    for link in links {
        if !known.contains(link) {
            return Err(StoreError::InvalidArtifact(format!(
                "evidence link {link} is not present in the artifact"
            )));
        }
    }
    Ok(())
}
