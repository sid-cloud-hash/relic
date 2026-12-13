//! Builds the layered opportunity graph from capabilities, findings and opportunities.

use super::*;

pub fn build_opportunity_graph(
    capabilities: &[Capability],
    findings: &[Finding],
    opportunities: &[Opportunity],
) -> OpportunityGraph {
    if capabilities.is_empty() && findings.is_empty() && opportunities.is_empty() {
        return OpportunityGraph::default();
    }

    let stack = findings
        .iter()
        .find(|finding| finding.rule_id == STACK_RULE);
    let dormancy = findings
        .iter()
        .find(|finding| finding.rule_id == DORMANCY_RULE);

    let repository_evidence = stack
        .map(|finding| finding.evidence_ids.clone())
        .filter(|ids| !ids.is_empty())
        .or_else(|| {
            findings
                .iter()
                .map(|finding| finding.evidence_ids.clone())
                .find(|ids| !ids.is_empty())
        })
        .or_else(|| {
            collect_evidence_ids(
                capabilities
                    .iter()
                    .map(|capability| capability.evidence_ids.as_slice()),
            )
        })
        .or_else(|| {
            collect_evidence_ids(
                opportunities
                    .iter()
                    .map(|opportunity| opportunity.evidence_ids.as_slice()),
            )
        })
        .unwrap_or_default();

    let mut nodes = vec![GraphNode {
        id: "repository".to_string(),
        layer: GraphLayer::Repository,
        label: stack
            .map(|finding| {
                // The first sentence names the project; inferred frameworks
                // follow and would crowd a graph label.
                finding
                    .description
                    .split_once(". ")
                    .map(|(first, _)| format!("{first}."))
                    .unwrap_or_else(|| finding.description.clone())
            })
            .unwrap_or_else(|| "Unknown repository".to_string()),
        claim_type: ClaimType::ObservedFact,
        confidence: 1.0,
        evidence_ids: repository_evidence,
    }];

    for capability in capabilities {
        nodes.push(GraphNode {
            id: capability_node_id(capability.id),
            layer: GraphLayer::Capability,
            label: capability.name.clone(),
            claim_type: capability.claim_type,
            confidence: capability.confidence,
            evidence_ids: capability.evidence_ids.clone(),
        });
    }

    if let Some(finding) = dormancy {
        nodes.push(GraphNode {
            id: "problem:dormancy".to_string(),
            layer: GraphLayer::Problem,
            label: finding.title.clone(),
            claim_type: finding.claim_type,
            confidence: finding.confidence,
            evidence_ids: finding.evidence_ids.clone(),
        });
    }

    for opportunity in opportunities {
        let subject = opportunity_subject(opportunity, capabilities);
        nodes.push(GraphNode {
            id: format!("audience:{}", opportunity.id),
            layer: GraphLayer::Audience,
            label: format!("Audience hypothesis: {subject}"),
            claim_type: ClaimType::Hypothesis,
            confidence: opportunity.confidence,
            evidence_ids: opportunity.evidence_ids.clone(),
        });
    }
    for opportunity in opportunities {
        let subject = opportunity_subject(opportunity, capabilities);
        nodes.push(GraphNode {
            id: format!("product:{}", opportunity.id),
            layer: GraphLayer::Product,
            label: format!("Product concept: {subject}"),
            claim_type: ClaimType::Hypothesis,
            confidence: opportunity.confidence,
            evidence_ids: opportunity.evidence_ids.clone(),
        });
    }
    for opportunity in opportunities {
        let subject = opportunity_subject(opportunity, capabilities);
        nodes.push(GraphNode {
            id: format!("monetization:{}", opportunity.id),
            layer: GraphLayer::Monetization,
            label: format!("Monetization hypothesis: {subject}"),
            claim_type: ClaimType::Hypothesis,
            confidence: opportunity.confidence,
            evidence_ids: opportunity.evidence_ids.clone(),
        });
    }
    for opportunity in opportunities {
        let subject = opportunity_subject(opportunity, capabilities);
        nodes.push(GraphNode {
            id: format!("resurrection:{}", opportunity.id),
            layer: GraphLayer::Resurrection,
            label: format!("Resurrection plan: {subject}"),
            claim_type: ClaimType::Recommendation,
            confidence: opportunity.confidence,
            evidence_ids: opportunity.evidence_ids.clone(),
        });
    }

    let confidences: HashMap<&str, f32> = nodes
        .iter()
        .map(|node| (node.id.as_str(), node.confidence))
        .collect();
    let mut edges = Vec::new();

    for capability in capabilities {
        push_edge(
            &confidences,
            &mut edges,
            "repository",
            &capability_node_id(capability.id),
            "contains",
            capability.evidence_ids.clone(),
        );
    }

    if let Some(finding) = dormancy {
        // Rule 2 capabilities only link source and test evidence, never the
        // marker/Git items that raised the problem. Linking every capability
        // keeps the supported-by relationship meaningful instead of empty.
        for capability in capabilities {
            push_edge(
                &confidences,
                &mut edges,
                &capability_node_id(capability.id),
                "problem:dormancy",
                "supports",
                finding.evidence_ids.clone(),
            );
        }
    }

    for opportunity in opportunities {
        let anchor = if dormancy.is_some() {
            "problem:dormancy".to_string()
        } else {
            opportunity_anchor(opportunity, capabilities)
        };
        let audience = format!("audience:{}", opportunity.id);
        let product = format!("product:{}", opportunity.id);
        let monetization = format!("monetization:{}", opportunity.id);
        let resurrection = format!("resurrection:{}", opportunity.id);

        push_edge(
            &confidences,
            &mut edges,
            &anchor,
            &audience,
            "implies",
            opportunity.evidence_ids.clone(),
        );
        push_edge(
            &confidences,
            &mut edges,
            &audience,
            &product,
            "precedes",
            opportunity.evidence_ids.clone(),
        );
        push_edge(
            &confidences,
            &mut edges,
            &product,
            &monetization,
            "enables",
            opportunity.evidence_ids.clone(),
        );
        push_edge(
            &confidences,
            &mut edges,
            &monetization,
            &resurrection,
            "resurrects",
            opportunity.evidence_ids.clone(),
        );
    }

    OpportunityGraph { nodes, edges }
}

pub(super) fn capability_node_id(id: Uuid) -> String {
    format!("capability:{id}")
}

pub(super) fn opportunity_subject(
    opportunity: &Opportunity,
    capabilities: &[Capability],
) -> String {
    let subject = opportunity
        .capability_ids
        .iter()
        .find_map(|id| {
            capabilities
                .iter()
                .find(|capability| capability.id == *id)
                .map(|capability| capability.name.clone())
        })
        .unwrap_or_else(|| {
            opportunity
                .title
                .strip_prefix("Product direction: ")
                .unwrap_or(&opportunity.title)
                .trim()
                .to_string()
        });
    if subject.is_empty() {
        "untitled opportunity".to_string()
    } else {
        subject
    }
}

pub(super) fn opportunity_anchor(opportunity: &Opportunity, capabilities: &[Capability]) -> String {
    opportunity
        .capability_ids
        .iter()
        .find(|id| capabilities.iter().any(|capability| capability.id == **id))
        .map(|id| capability_node_id(*id))
        .unwrap_or_else(|| "repository".to_string())
}

pub(super) fn collect_evidence_ids<'a>(
    groups: impl Iterator<Item = &'a [Uuid]>,
) -> Option<Vec<Uuid>> {
    let mut ids = Vec::new();
    for group in groups {
        for id in group {
            push_unique(&mut ids, *id);
        }
    }
    if ids.is_empty() {
        None
    } else {
        Some(ids)
    }
}

pub(super) fn push_edge(
    confidences: &HashMap<&str, f32>,
    edges: &mut Vec<GraphEdge>,
    from: &str,
    to: &str,
    relationship: &str,
    evidence_ids: Vec<Uuid>,
) {
    let evidence_ids = dedup_ids(evidence_ids);
    if evidence_ids.is_empty() {
        return;
    }
    let (Some(&from_confidence), Some(&to_confidence)) =
        (confidences.get(from), confidences.get(to))
    else {
        return;
    };

    edges.push(GraphEdge {
        id: format!("{from}->{to}"),
        from: from.to_string(),
        to: to.to_string(),
        relationship: relationship.to_string(),
        claim_type: ClaimType::ObservedFact,
        confidence: from_confidence.min(to_confidence),
        evidence_ids,
    });
}

pub(super) fn dedup_ids(ids: Vec<Uuid>) -> Vec<Uuid> {
    let mut deduped = Vec::with_capacity(ids.len());
    for id in ids {
        push_unique(&mut deduped, id);
    }
    deduped
}

pub(super) fn push_unique(ids: &mut Vec<Uuid>, id: Uuid) {
    if !ids.contains(&id) {
        ids.push(id);
    }
}
