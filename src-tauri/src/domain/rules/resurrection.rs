//! Scopes a resurrection plan for one opportunity.

use super::*;

pub fn build_resurrection(
    opportunity: &Opportunity,
    capabilities: &[Capability],
    findings: &[Finding],
    evidence: &[Evidence],
) -> Resurrection {
    let linked: Vec<&Capability> = capabilities
        .iter()
        .filter(|capability| opportunity.capability_ids.contains(&capability.id))
        .collect();
    let subject = linked
        .first()
        .map(|capability| capability.name.clone())
        .or_else(|| {
            opportunity
                .title
                .strip_prefix("Product direction: ")
                .map(|name| name.trim().to_string())
                .filter(|name| !name.is_empty())
        })
        .unwrap_or_else(|| "untitled opportunity".to_string());

    let evidence_by_id: HashMap<Uuid, &Evidence> =
        evidence.iter().map(|item| (item.id, item)).collect();
    let mut asset_paths = BTreeSet::new();
    for capability in &linked {
        for evidence_id in &capability.evidence_ids {
            if let Some(item) = evidence_by_id.get(evidence_id) {
                if let Some(path) = safe_relative_path(&item.relative_path) {
                    asset_paths.insert(path.to_string());
                }
            }
        }
    }
    for evidence_id in &opportunity.evidence_ids {
        if let Some(item) = evidence_by_id.get(evidence_id) {
            if let Some(path) = safe_relative_path(&item.relative_path) {
                asset_paths.insert(path.to_string());
            }
        }
    }

    let mut existing_assets: Vec<String> = linked
        .iter()
        .map(|capability| format!("Tested capability: {}", capability.name))
        .collect();
    existing_assets.extend(
        asset_paths
            .iter()
            .map(|path| format!("Evidence path: {path}")),
    );
    if existing_assets.is_empty() {
        existing_assets.push("Repository evidence captured in this scan".to_string());
    }

    let assumptions = vec![
        "The existing tests indicate the module is usable, but coverage and production readiness remain unverified."
            .to_string(),
        "The target audience and its willingness to adopt the product are assumptions, not findings."
            .to_string(),
        "No market-demand data was collected for this direction.".to_string(),
    ];
    let mut uncertainty = vec![
        "No demand research was performed; adoption remains unverified.".to_string(),
        "No security review was performed.".to_string(),
        "No licensing review was performed.".to_string(),
        "No revenue projection is made or implied.".to_string(),
    ];
    if opportunity.claim_type != ClaimType::Hypothesis {
        uncertainty.push(
            "The source opportunity is not a hypothesis, so this plan is provisional.".to_string(),
        );
    }

    let mut relevant_findings: Vec<&Finding> = findings.iter().collect();
    relevant_findings.sort_by(|left, right| {
        right
            .severity
            .rank()
            .cmp(&left.severity.rank())
            .then_with(|| right.confidence.total_cmp(&left.confidence))
    });
    relevant_findings.truncate(5);
    let finding_ids: Vec<Uuid> = relevant_findings.iter().map(|finding| finding.id).collect();
    let finding_actions: Vec<String> = relevant_findings
        .iter()
        .map(|finding| {
            let action = if finding.recommendation.trim().is_empty() {
                format!(
                    "Review the {} finding: {}",
                    finding.severity.as_str(),
                    finding.title
                )
            } else {
                format!(
                    "Resolve the {} finding: {}",
                    finding.severity.as_str(),
                    finding.recommendation.trim()
                )
            };
            action
        })
        .collect();

    let mut missing_pieces = vec![
        "Standalone packaging and a minimal public API".to_string(),
        "Usage documentation and one runnable example".to_string(),
        "A defined target segment and a validation plan".to_string(),
        "Security and licensing review before any wider distribution".to_string(),
    ];
    for action in &finding_actions {
        push_unique_text(&mut missing_pieces, action.clone());
    }

    let mut mvp_scope = Vec::new();
    if let Some(finding) = relevant_findings.first() {
        mvp_scope.push(format!(
            "Resolve the highest-severity measured finding: {}.",
            finding.title
        ));
    }
    mvp_scope.extend([
        format!("Package the {subject} module behind a minimal public API."),
        "Publish one usage example derived from the existing tests.".to_string(),
        "Add a smoke test that exercises the packaged API end to end.".to_string(),
        "Run a two-week pilot with three internal teams and record integration blockers."
            .to_string(),
    ]);

    let mut technical_roadmap = vec![
        "Extract the module into its own package with a version and changelog.".to_string(),
        "Run the existing test suite in CI for every change.".to_string(),
        "Write a short usage guide and one integration example.".to_string(),
        "Define a release checklist before the first candidate.".to_string(),
    ];
    if let Some(action) = finding_actions.first() {
        technical_roadmap.insert(0, action.clone());
    }

    Resurrection {
        id: Uuid::new_v4(),
        opportunity_id: opportunity.id,
        title: format!("Resurrection plan: {subject}"),
        claim_type: ClaimType::Recommendation,
        confidence: opportunity.confidence,
        product_concept: format!(
            "A narrow, standalone product built on the tested {subject} module."
        ),
        target_customer: format!(
            "Maintainers who need a tested {subject} implementation; this audience remains unverified."
        ),
        problem_statement: format!(
            "The {subject} module is tested but not packaged as a standalone product; its audience and demand remain unverified."
        ),
        value_proposition:
            "Reuse an existing tested module to shorten a narrow product experiment, subject to validation."
                .to_string(),
        existing_assets,
        missing_pieces,
        mvp_scope,
        technical_roadmap,
        validation_experiment:
            "Recruit three internal teams to integrate the packaged module for two weeks, then record time-to-first-success and blockers as directional evidence only."
                .to_string(),
        assumptions,
        uncertainty,
        finding_ids,
        capability_ids: opportunity.capability_ids.clone(),
        evidence_ids: dedup_ids(opportunity.evidence_ids.clone()),
        rule_id: RESURRECTION_RULE.to_string(),
    }
}

pub(super) fn push_unique_text(items: &mut Vec<String>, value: String) {
    if !items.iter().any(|item| item == &value) {
        items.push(value);
    }
}
