
use super::*;

fn fixture_evidence(
    category: &str,
    observation: &str,
    relative_path: &str,
    rule_id: &str,
    redacted: bool,
) -> Evidence {
    Evidence {
        id: Uuid::new_v4(),
        category: category.to_string(),
        observation: observation.to_string(),
        relative_path: relative_path.to_string(),
        line_start: None,
        line_end: None,
        file_fingerprint: format!("fp:{relative_path}"),
        confidence: 1.0,
        redacted,
        rule_id: rule_id.to_string(),
    }
}

fn fixture_evidence_for_tested_http_client() -> Vec<Evidence> {
    vec![
        fixture_evidence(
            "manifest",
            "Detected npm package manifest for relic-mini-repo",
            "package.json",
            "manifest.detect",
            false,
        ),
        fixture_evidence(
            "language",
            "Detected TypeScript from file extension .ts",
            "src/client.ts",
            "language.detect",
            false,
        ),
        fixture_evidence(
            "dependency",
            "Detected dependency ky in src/client.ts",
            "src/client.ts",
            "dependency.detect",
            false,
        ),
        fixture_evidence(
            "test",
            "Test file detected",
            "src/client.test.ts",
            "test.detect",
            false,
        ),
    ]
}

fn git_evidence(observation: &str) -> Evidence {
    fixture_evidence("git", observation, ".git", "git.activity", false)
}

fn marker_evidence() -> Evidence {
    fixture_evidence(
        "marker",
        "TODO marker found",
        "src/client.ts",
        "marker.detect",
        false,
    )
}

fn finding_with_rule<'a>(findings: &'a [Finding], rule_id: &str) -> &'a Finding {
    findings
        .iter()
        .find(|finding| finding.rule_id == rule_id)
        .unwrap_or_else(|| panic!("missing finding with rule {rule_id}: {findings:?}"))
}

fn layer_index(layer: GraphLayer) -> usize {
    match layer {
        GraphLayer::Repository => 0,
        GraphLayer::Capability => 1,
        GraphLayer::Problem => 2,
        GraphLayer::Audience => 3,
        GraphLayer::Product => 4,
        GraphLayer::Monetization => 5,
        GraphLayer::Resurrection => 6,
    }
}

fn resurrection_text(item: &Resurrection) -> String {
    let mut parts = vec![
        item.title.clone(),
        item.product_concept.clone(),
        item.target_customer.clone(),
        item.problem_statement.clone(),
        item.value_proposition.clone(),
        item.validation_experiment.clone(),
    ];
    parts.extend(item.existing_assets.iter().cloned());
    parts.extend(item.missing_pieces.iter().cloned());
    parts.extend(item.mvp_scope.iter().cloned());
    parts.extend(item.technical_roadmap.iter().cloned());
    parts.extend(item.assumptions.iter().cloned());
    parts.extend(item.uncertainty.iter().cloned());
    parts.join("\n")
}

#[test]
fn opportunity_requires_capability_and_evidence_links() {
    let evidence = fixture_evidence_for_tested_http_client();
    let capabilities = derive_capabilities(&evidence);
    let opportunities = derive_opportunities(&capabilities, &evidence);

    assert_eq!(opportunities.len(), 1);
    assert_eq!(opportunities[0].claim_type, ClaimType::Hypothesis);
    assert!(!opportunities[0].capability_ids.is_empty());
    assert!(!opportunities[0].evidence_ids.is_empty());
    assert_eq!(opportunities[0].capability_ids, vec![capabilities[0].id]);
    assert_eq!(opportunities[0].evidence_ids, capabilities[0].evidence_ids);
    assert_eq!(opportunities[0].status, "open");
    assert_eq!(opportunities[0].rule_id, OPPORTUNITY_RULE);
    assert_eq!(opportunities[0].title, "Product direction: Client");
}

#[test]
fn tested_module_capability_pairs_source_and_test_stems() {
    let evidence = fixture_evidence_for_tested_http_client();
    let capabilities = derive_capabilities(&evidence);

    assert_eq!(capabilities.len(), 1);
    assert_eq!(capabilities[0].claim_type, ClaimType::InferredInsight);
    assert_eq!(capabilities[0].confidence, 0.7);
    assert_eq!(capabilities[0].name, "Client");
    assert_eq!(capabilities[0].rule_id, CAPABILITY_RULE);
    assert!(capabilities[0].description.contains("src/client.ts"));
    assert!(capabilities[0].description.contains("src/client.test.ts"));
    assert_eq!(capabilities[0].evidence_ids.len(), 3);
}

#[test]
fn capability_requires_a_matching_test_stem() {
    let unmatched = vec![
        fixture_evidence(
            "language",
            "Detected TypeScript from file extension .ts",
            "src/client.ts",
            "language.detect",
            false,
        ),
        fixture_evidence(
            "test",
            "Test file detected",
            "src/other.test.ts",
            "test.detect",
            false,
        ),
    ];
    assert!(derive_capabilities(&unmatched).is_empty());

    let source_only = vec![fixture_evidence(
        "manifest",
        "Detected npm package manifest for relic-mini-repo",
        "package.json",
        "manifest.detect",
        false,
    )];
    assert!(derive_capabilities(&source_only).is_empty());
}

#[test]
fn capability_ignores_secret_evidence_and_unsafe_paths() {
    let mut evidence = fixture_evidence_for_tested_http_client();
    let secret = fixture_evidence(
        "secret",
        "Potential credential detected [REDACTED]",
        "src/client.ts",
        "secret.detect",
        true,
    );
    evidence.push(secret.clone());

    let capabilities = derive_capabilities(&evidence);
    assert_eq!(capabilities.len(), 1);
    assert!(!capabilities[0].evidence_ids.contains(&secret.id));

    let unsafe_pair = vec![
        fixture_evidence(
            "language",
            "Detected TypeScript from file extension .ts",
            "../outside/client.ts",
            "language.detect",
            false,
        ),
        fixture_evidence(
            "test",
            "Test file detected",
            "../outside/client.test.ts",
            "test.detect",
            false,
        ),
    ];
    let capabilities = derive_capabilities(&unsafe_pair);
    assert_eq!(capabilities.len(), 1);
    assert!(!capabilities[0].description.contains(".."));
}

#[test]
fn rule_without_required_evidence_emits_nothing() {
    assert!(derive_capabilities(&[]).is_empty());
    assert!(derive_findings(&[]).is_empty());
    assert!(derive_opportunities(&[], &[]).is_empty());

    let graph = build_opportunity_graph(&[], &[], &[]);
    assert!(graph.nodes.is_empty());
    assert!(graph.edges.is_empty());
}

#[test]
fn stack_fact_is_observed_and_links_evidence() {
    let evidence = fixture_evidence_for_tested_http_client();
    let findings = derive_findings(&evidence);
    let stack = finding_with_rule(&findings, STACK_RULE);

    assert_eq!(stack.claim_type, ClaimType::ObservedFact);
    assert_eq!(stack.title, "Detected technology stack");
    assert!(stack.description.contains("relic-mini-repo"));
    assert!(stack.description.contains("TypeScript"));

    let manifest_id = evidence
        .iter()
        .find(|item| item.rule_id == "manifest.detect")
        .map(|item| item.id)
        .unwrap();
    let language_id = evidence
        .iter()
        .find(|item| item.rule_id == "language.detect")
        .map(|item| item.id)
        .unwrap();
    assert!(stack.evidence_ids.contains(&manifest_id));
    assert!(stack.evidence_ids.contains(&language_id));
}

#[test]
fn stack_requires_both_manifest_and_language() {
    let manifest_only = vec![fixture_evidence(
        "manifest",
        "Detected npm package manifest for relic-mini-repo",
        "package.json",
        "manifest.detect",
        false,
    )];
    let language_only = vec![fixture_evidence(
        "language",
        "Detected TypeScript from file extension .ts",
        "src/client.ts",
        "language.detect",
        false,
    )];

    assert!(derive_findings(&manifest_only).is_empty());
    assert!(derive_findings(&language_only).is_empty());
}

#[test]
fn dormancy_detects_stale_git_activity_or_five_markers() {
    let stale_git = vec![
        git_evidence("Git activity count: 3"),
        git_evidence("Last activity date: 2000-01-01"),
    ];
    let findings = derive_findings(&stale_git);
    let dormancy = finding_with_rule(&findings, DORMANCY_RULE);
    assert_eq!(dormancy.claim_type, ClaimType::InferredInsight);
    assert_eq!(dormancy.confidence, 0.6);
    assert_eq!(dormancy.title, "Signs of dormancy");
    assert_eq!(dormancy.evidence_ids.len(), 2);

    let markers: Vec<Evidence> = (0..DORMANCY_MARKER_THRESHOLD)
        .map(|_| marker_evidence())
        .collect();
    let findings = derive_findings(&markers);
    assert!(findings.iter().any(|item| item.rule_id == DORMANCY_RULE));

    let too_few: Vec<Evidence> = (0..DORMANCY_MARKER_THRESHOLD - 1)
        .map(|_| marker_evidence())
        .collect();
    assert!(derive_findings(&too_few).is_empty());
}

#[test]
fn dormancy_ignores_recent_git_activity() {
    let recent = vec![
        git_evidence("Git activity count: 2"),
        git_evidence("Last activity date: 9999-12-31"),
    ];
    assert!(derive_findings(&recent).is_empty());

    let unparsed = vec![git_evidence("Last activity date: unknown")];
    assert!(derive_findings(&unparsed).is_empty());
}

#[test]
fn iso_dates_convert_to_epoch_days() {
    assert_eq!(parse_iso_date_days("1970-01-01"), Some(0));
    assert_eq!(parse_iso_date_days("1970-01-02"), Some(1));
    assert_eq!(parse_iso_date_days("1969-12-31"), Some(-1));
    assert_eq!(parse_iso_date_days("not-a-date"), None);
    assert_eq!(parse_iso_date_days("2026-13-01"), None);
}

#[test]
fn opportunity_requires_a_tested_capability() {
    let evidence = fixture_evidence_for_tested_http_client();
    let mut capabilities = derive_capabilities(&evidence);
    capabilities[0].rule_id = "capability.manual".to_string();

    assert!(derive_opportunities(&capabilities, &evidence).is_empty());
}

#[test]
fn opportunity_requires_evidence_that_exists_in_the_scan() {
    let evidence = fixture_evidence_for_tested_http_client();
    let capabilities = derive_capabilities(&evidence);

    assert!(derive_opportunities(&capabilities, &[]).is_empty());
}

#[test]
fn graph_edges_carry_evidence_and_layers_are_ordered() {
    let evidence = fixture_evidence_for_tested_http_client();
    let capabilities = derive_capabilities(&evidence);
    let findings = derive_findings(&evidence);
    let opportunities = derive_opportunities(&capabilities, &evidence);
    let graph = build_opportunity_graph(&capabilities, &findings, &opportunities);

    assert!(!graph.nodes.is_empty());
    let layers: Vec<usize> = graph
        .nodes
        .iter()
        .map(|node| layer_index(node.layer))
        .collect();
    assert!(
        layers.windows(2).all(|pair| pair[0] <= pair[1]),
        "layers out of order: {layers:?}"
    );

    for edge in &graph.edges {
        assert!(
            !edge.evidence_ids.is_empty(),
            "edge {} carries no evidence",
            edge.id
        );
        assert_eq!(edge.id, format!("{}->{}", edge.from, edge.to));
        assert_eq!(edge.claim_type, ClaimType::ObservedFact);
    }

    assert!(graph.nodes.iter().any(|node| node.id == "repository"));
    assert!(graph
        .nodes
        .iter()
        .any(|node| node.id == format!("capability:{}", capabilities[0].id)));
    assert!(graph
        .nodes
        .iter()
        .any(|node| node.id == format!("resurrection:{}", opportunities[0].id)));

    let relationships: Vec<&str> = graph
        .edges
        .iter()
        .map(|edge| edge.relationship.as_str())
        .collect();
    for expected in ["contains", "implies", "precedes", "enables", "resurrects"] {
        assert!(
            relationships.contains(&expected),
            "missing relationship {expected}: {relationships:?}"
        );
    }
}

#[test]
fn graph_problem_node_links_every_capability() {
    let mut evidence = fixture_evidence_for_tested_http_client();
    evidence.push(git_evidence("Last activity date: 2000-01-01"));

    let capabilities = derive_capabilities(&evidence);
    let findings = derive_findings(&evidence);
    let opportunities = derive_opportunities(&capabilities, &evidence);
    let graph = build_opportunity_graph(&capabilities, &findings, &opportunities);

    assert!(graph
        .nodes
        .iter()
        .any(|node| node.id == "problem:dormancy" && node.layer == GraphLayer::Problem));

    let supports: Vec<&GraphEdge> = graph
        .edges
        .iter()
        .filter(|edge| edge.relationship == "supports")
        .collect();
    assert_eq!(supports.len(), capabilities.len());
    for edge in supports {
        assert_eq!(edge.to, "problem:dormancy");
        assert!(!edge.evidence_ids.is_empty());
    }
    assert!(graph
        .edges
        .iter()
        .any(|edge| edge.from == "problem:dormancy" && edge.relationship == "implies"));
}

#[test]
fn graph_edge_confidence_uses_the_weakest_endpoint() {
    let evidence = fixture_evidence_for_tested_http_client();
    let capabilities = derive_capabilities(&evidence);
    let findings = derive_findings(&evidence);
    let opportunities = derive_opportunities(&capabilities, &evidence);
    let graph = build_opportunity_graph(&capabilities, &findings, &opportunities);

    let confidences: HashMap<&str, f32> = graph
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), node.confidence))
        .collect();
    for edge in &graph.edges {
        let weakest = confidences[edge.from.as_str()].min(confidences[edge.to.as_str()]);
        assert!(
            (edge.confidence - weakest).abs() < f32::EPSILON,
            "edge {} confidence {} != {}",
            edge.id,
            edge.confidence,
            weakest
        );
    }
}

#[test]
fn resurrection_separates_assets_from_uncertainty() {
    let evidence = fixture_evidence_for_tested_http_client();
    let capabilities = derive_capabilities(&evidence);
    let findings = derive_findings(&evidence);
    let opportunities = derive_opportunities(&capabilities, &evidence);
    let resurrection = build_resurrection(&opportunities[0], &capabilities, &findings, &evidence);

    assert!(!resurrection.existing_assets.is_empty());
    assert!(!resurrection.missing_pieces.is_empty());
    assert!(!resurrection.mvp_scope.is_empty());
    assert!(!resurrection.uncertainty.is_empty());
    assert!(!resurrection.assumptions.is_empty());
    assert!(!resurrection.finding_ids.is_empty());
    assert!(resurrection
        .finding_ids
        .iter()
        .all(|id| findings.iter().any(|finding| finding.id == *id)));
    assert!(resurrection
        .technical_roadmap
        .iter()
        .any(|step| step.contains("Resolve the") || step.contains("Review the")));
    assert!(resurrection.mvp_scope.len() >= 3 && resurrection.mvp_scope.len() <= 5);
    assert!(!resurrection.validation_experiment.is_empty());
    assert_eq!(resurrection.claim_type, ClaimType::Recommendation);
    assert_eq!(resurrection.rule_id, RESURRECTION_RULE);
    assert_eq!(resurrection.opportunity_id, opportunities[0].id);
    assert_eq!(resurrection.capability_ids, opportunities[0].capability_ids);
    assert_eq!(resurrection.evidence_ids, opportunities[0].evidence_ids);

    let text = resurrection_text(&resurrection);
    for forbidden in ["market demand is", "secure", "licensed", "revenue will"] {
        assert!(
            !text.contains(forbidden),
            "guardrail word {forbidden:?} leaked into resurrection text: {text}"
        );
    }

    let lowercase = text.to_lowercase();
    assert!(lowercase.contains("market-demand"));
    assert!(lowercase.contains("security review"));
    assert!(lowercase.contains("licensing review"));
    assert!(lowercase.contains("revenue projection"));
}

fn secret_at(path: &str, line: Option<u32>, confidence: f32) -> Evidence {
    let mut item = fixture_evidence(
        "secret",
        "Potential credential detected [REDACTED]",
        path,
        "secret.detect",
        true,
    );
    item.line_start = line;
    item.line_end = line;
    item.confidence = confidence;
    item
}

#[test]
fn credential_evidence_becomes_one_finding_per_file() {
    let mut evidence = vec![
        secret_at(".env.local", Some(2), 0.9),
        secret_at(".env.local", Some(3), 0.9),
        secret_at("README.md", Some(6), 0.9),
        secret_at("lib/stripe.ts", Some(2), 0.6),
        secret_at("tests/test_main.py", Some(6), 0.9),
        secret_at(".env", None, 0.9),
        secret_at("deploy/server.pem", None, 0.9),
        fixture_evidence(
            "test",
            "Test file detected",
            "tests/test_main.py",
            "test.detect",
            false,
        ),
    ];
    evidence.push(secret_at("src/keys.ts", Some(1), 0.6));
    evidence.push(secret_at("src/keys.ts", Some(2), 0.9));
    let findings: Vec<Finding> = derive_findings(&evidence)
        .into_iter()
        .filter(|finding| finding.rule_id == SECRET_RULE)
        .collect();
    let severity = |path: &str| {
        findings
            .iter()
            .find(|finding| finding.title.contains(path))
            .map(|finding| finding.severity)
    };
    assert_eq!(findings.len(), 7);
    assert_eq!(severity(".env.local"), Some(Severity::High));
    assert_eq!(severity("src/keys.ts"), Some(Severity::High));
    assert_eq!(severity("README.md"), Some(Severity::Medium));
    assert_eq!(severity("lib/stripe.ts"), Some(Severity::Medium));
    assert_eq!(severity("tests/test_main.py"), Some(Severity::Medium));
    assert_eq!(severity("deploy/server.pem"), Some(Severity::High));
    let env = findings
        .iter()
        .find(|finding| finding.title.ends_with(": .env"))
        .expect("file-level env finding");
    assert_eq!(env.severity, Severity::Low);

    let local = findings
        .iter()
        .find(|finding| finding.title.contains(".env.local"))
        .unwrap();
    assert_eq!(
        local.title,
        "Possible hardcoded credential in .env.local (2 lines)"
    );
    assert_eq!(local.evidence_ids.len(), 2);
    assert!(local.recommendation.starts_with("Rotate the key"));
    assert!(local.description.contains("[REDACTED]"));
}

#[test]
fn technology_rows_fold_into_the_stack_finding() {
    let mut evidence = fixture_evidence_for_tested_http_client();
    evidence.push(fixture_evidence(
        "architecture",
        "Framework: Next.js (declared as dependency next in package.json).",
        "package.json",
        "architecture.technology",
        false,
    ));
    let findings = derive_findings(&evidence);
    let stack = finding_with_rule(&findings, STACK_RULE);
    assert!(stack
        .description
        .contains("Dependency names indicate: Next.js."));
    assert_eq!(stack.evidence_ids.len(), 3);

    let graph = build_opportunity_graph(&[], &findings, &[]);
    assert!(!graph.nodes[0].label.contains("Next.js"));
}
