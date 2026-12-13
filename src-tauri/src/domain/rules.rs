//! Deterministic rules that turn evidence into typed claims.
//!
//! Every function here is pure over the in-memory evidence slice: no
//! filesystem, network, process, or repository content is read. The single
//! external input is the system clock used by `finding.dormancy` to age Git
//! activity. Claims carry stable rule IDs and never copy absolute paths or
//! credential values.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use uuid::Uuid;

use super::model::{
    Capability, ClaimType, Evidence, Finding, GraphEdge, GraphLayer, GraphNode, Opportunity,
    OpportunityGraph, Resurrection, Severity,
};

const STACK_RULE: &str = "stack.manifest";
const CAPABILITY_RULE: &str = "capability.tested-module";
const DORMANCY_RULE: &str = "finding.dormancy";
const SECRET_RULE: &str = "finding.secret";

/// Line-level credential evidence below this confidence only matched a
/// test-mode key (see the detector's `TEST_KEY_CONFIDENCE`).
const TEST_KEY_CONFIDENCE_CEILING: f32 = 0.7;
/// Values at or above this (but under the ceiling) came from test code rather
/// than a test-mode key (see the detector's `TEST_CODE_CONFIDENCE`).
const TEST_CODE_CONFIDENCE_FLOOR: f32 = 0.62;
const OPPORTUNITY_RULE: &str = "opportunity.product-direction";
const RESURRECTION_RULE: &str = "resurrection.scope";

const DORMANCY_DAYS: i64 = 180;
const DORMANCY_MARKER_THRESHOLD: usize = 5;

pub fn derive_capabilities(evidence: &[Evidence]) -> Vec<Capability> {
    #[derive(Default)]
    struct ModuleEvidence {
        source_ids: Vec<Uuid>,
        source_paths: BTreeSet<String>,
        test_ids: Vec<Uuid>,
        test_paths: BTreeSet<String>,
    }

    let mut modules: BTreeMap<String, ModuleEvidence> = BTreeMap::new();
    for item in evidence {
        if item.redacted || is_secret_or_marker(item) {
            continue;
        }
        if is_test_evidence(item) {
            if let Some(stem) = test_stem(&item.relative_path) {
                let module = modules.entry(stem).or_default();
                push_unique(&mut module.test_ids, item.id);
                if let Some(path) = safe_relative_path(&item.relative_path) {
                    module.test_paths.insert(path.to_string());
                }
            }
            continue;
        }
        if is_source_evidence(item) {
            if let Some(stem) = source_stem(&item.relative_path) {
                let module = modules.entry(stem).or_default();
                push_unique(&mut module.source_ids, item.id);
                if let Some(path) = safe_relative_path(&item.relative_path) {
                    module.source_paths.insert(path.to_string());
                }
            }
        }
    }

    modules
        .into_iter()
        .filter_map(|(stem, module)| {
            if module.source_ids.is_empty() || module.test_ids.is_empty() {
                return None;
            }
            let mut evidence_ids = module.source_ids;
            evidence_ids.extend(module.test_ids);
            Capability::new(
                capability_name(&stem),
                capability_description(&module.source_paths, &module.test_paths),
                ClaimType::InferredInsight,
                0.7,
                evidence_ids,
                CAPABILITY_RULE,
            )
        })
        .collect()
}

pub fn derive_findings(evidence: &[Evidence]) -> Vec<Finding> {
    let mut findings = Vec::new();
    if let Some(finding) = stack_finding(evidence) {
        findings.push(finding);
    }
    if let Some(finding) = dormancy_finding(evidence) {
        findings.push(finding);
    }
    findings.extend(credential_findings(evidence));
    findings
}

/// One finding per file that holds redacted credential evidence. The finding
/// carries only the path, line numbers and the redacted evidence links; the
/// matched value was never captured.
fn credential_findings(evidence: &[Evidence]) -> Vec<Finding> {
    let paths_with = |rule: &str| -> BTreeSet<&str> {
        evidence
            .iter()
            .filter(|item| item.rule_id == rule)
            .map(|item| item.relative_path.as_str())
            .collect()
    };
    let tests = paths_with("test.detect");
    let manifests = paths_with("manifest.detect");

    let mut by_file: BTreeMap<&str, Vec<&Evidence>> = BTreeMap::new();
    for item in evidence.iter().filter(|item| {
        item.redacted && (item.rule_id == "secret.detect" || item.category == "secret")
    }) {
        if let Some(path) = safe_relative_path(&item.relative_path) {
            by_file.entry(path).or_default().push(item);
        }
    }

    by_file
        .into_iter()
        .filter_map(|(path, items)| {
            let mut lines: Vec<u32> = items.iter().filter_map(|item| item.line_start).collect();
            lines.sort_unstable();
            lines.dedup();
            let line_items = items.iter().filter(|item| item.line_start.is_some());
            let samples_only = !lines.is_empty()
                && line_items
                    .clone()
                    .all(|item| item.confidence < TEST_KEY_CONFIDENCE_CEILING);
            let test_keys_only = samples_only
                && line_items
                    .clone()
                    .all(|item| item.confidence < TEST_CODE_CONFIDENCE_FLOOR);
            let in_test_code = samples_only && !test_keys_only;
            let documentation_or_test = tests.contains(path)
                || (is_documentation_path(path) && !manifests.contains(path));
            let env_file = path
                .rsplit('/')
                .next()
                .is_some_and(|name| name.to_ascii_lowercase().contains(".env"));
            let severity = if lines.is_empty() && env_file {
                // An environment file whose values all looked like placeholders.
                Severity::Low
            } else if lines.is_empty() {
                // Private keys and credential stores are flagged by file name.
                Severity::High
            } else if documentation_or_test || samples_only {
                Severity::Medium
            } else {
                Severity::High
            };
            let confidence = items
                .iter()
                .map(|item| item.confidence)
                .fold(0.0_f32, f32::max);

            let shown = lines
                .iter()
                .take(10)
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            let (title, mut description) = if lines.is_empty() {
                (
                    format!("Credential file in the project: {path}"),
                    if env_file {
                        format!("{path} is an environment file; no line held a value that looked like a working credential.")
                    } else {
                        format!("{path} is a private key or credential store by its file name.")
                    },
                )
            } else {
                (
                    format!(
                        "Possible hardcoded credential in {path} ({} line{})",
                        lines.len(),
                        if lines.len() == 1 { "" } else { "s" }
                    ),
                    format!(
                        "{path} has credential-shaped values at line{} {shown}{}.",
                        if lines.len() == 1 { "" } else { "s" },
                        if lines.len() > 10 { " (first ten shown)" } else { "" }
                    ),
                )
            };
            if test_keys_only {
                description.push_str(" Only test-mode keys matched; they cannot move money but still belong outside source control.");
            } else if in_test_code {
                description.push_str(" The values are inside test code, so they may be samples; confirm none is a working key.");
            } else if documentation_or_test && !lines.is_empty() {
                description.push_str(" The file is documentation or a test, so the value may be a sample; confirm it is not a working key.");
            }
            description.push_str(" RE.LIC stored only the location and a [REDACTED] marker, never the value.");

            let mut evidence_ids = Vec::new();
            for item in &items {
                push_unique(&mut evidence_ids, item.id);
            }
            Finding::new(
                title,
                description,
                ClaimType::InferredInsight,
                confidence,
                evidence_ids,
                SECRET_RULE,
            )
            .map(|finding| {
                finding.with_guidance(
                    severity,
                    "Rotate the key with the provider, move it to an untracked environment file, and remove it from git history.",
                )
            })
        })
        .collect()
}

fn is_documentation_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    let extension = name.rsplit_once('.').map(|(_, extension)| extension);
    lower.starts_with("docs/")
        || name.starts_with("readme")
        || name.starts_with("changelog")
        || matches!(
            extension,
            Some("md" | "mdx" | "rst" | "adoc" | "asciidoc" | "txt" | "org")
        )
}

pub fn derive_opportunities(
    capabilities: &[Capability],
    evidence: &[Evidence],
) -> Vec<Opportunity> {
    let known_evidence: BTreeSet<Uuid> = evidence.iter().map(|item| item.id).collect();
    capabilities
        .iter()
        .filter(|capability| {
            capability.rule_id == CAPABILITY_RULE
                && !capability.evidence_ids.is_empty()
                && capability
                    .evidence_ids
                    .iter()
                    .all(|evidence_id| known_evidence.contains(evidence_id))
        })
        .filter_map(|capability| {
            Opportunity::new(
                format!("Product direction: {}", capability.name),
                format!(
                    "The tested {} module could anchor a scoped product direction. This is a hypothesis for validation; demand and revenue remain unverified.",
                    capability.name
                ),
                ClaimType::Hypothesis,
                0.5,
                vec![capability.id],
                capability.evidence_ids.clone(),
                OPPORTUNITY_RULE,
            )
        })
        .collect()
}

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

fn push_unique_text(items: &mut Vec<String>, value: String) {
    if !items.iter().any(|item| item == &value) {
        items.push(value);
    }
}

fn stack_finding(evidence: &[Evidence]) -> Option<Finding> {
    let manifests: Vec<&Evidence> = evidence
        .iter()
        .filter(|item| item.rule_id == "manifest.detect" && !item.redacted)
        .collect();
    let languages: Vec<&Evidence> = evidence
        .iter()
        .filter(|item| item.rule_id == "language.detect" && !item.redacted)
        .collect();
    // Framework and storage rows from the analysis pass are folded in here so
    // the report shows one stack summary instead of two.
    let technologies: Vec<&Evidence> = evidence
        .iter()
        .filter(|item| item.rule_id == "architecture.technology" && !item.redacted)
        .collect();
    let has_manifest_and_language = !manifests.is_empty() && !languages.is_empty();
    if !has_manifest_and_language && technologies.is_empty() {
        return None;
    }

    let package_names: BTreeSet<String> = manifests
        .iter()
        .filter_map(|item| manifest_label(item))
        .collect();
    let language_names: BTreeSet<String> = languages
        .iter()
        .filter_map(|item| language_label(item))
        .collect();
    let technology_names: Vec<String> = technologies
        .iter()
        .filter_map(|item| technology_label(item))
        .fold(Vec::new(), |mut names, name| {
            if !names.contains(&name) {
                names.push(name);
            }
            names
        });

    let package_text = if package_names.is_empty() {
        "an unnamed manifest".to_string()
    } else {
        package_names.into_iter().collect::<Vec<_>>().join(", ")
    };
    let language_text = if language_names.is_empty() {
        "unidentified languages".to_string()
    } else {
        language_names.into_iter().collect::<Vec<_>>().join(", ")
    };

    let mut description = if has_manifest_and_language {
        format!(
            "Manifest {package_text} declares the project; observed languages: {language_text}."
        )
    } else {
        String::new()
    };
    if !technology_names.is_empty() {
        if !description.is_empty() {
            description.push(' ');
        }
        description.push_str(&format!(
            "Dependency names indicate: {}. This is inferred from declarations, not confirmed at runtime.",
            technology_names.join(", ")
        ));
    }

    let mut evidence_ids = Vec::new();
    let mut linked: Vec<&Evidence> = Vec::new();
    if has_manifest_and_language {
        linked.extend(manifests.iter().chain(languages.iter()));
    }
    linked.extend(technologies.iter());
    for item in &linked {
        push_unique(&mut evidence_ids, item.id);
    }
    let confidence = linked
        .iter()
        .map(|item| item.confidence)
        .fold(1.0_f32, f32::min);

    Finding::new(
        "Detected technology stack",
        description,
        ClaimType::ObservedFact,
        confidence,
        evidence_ids,
        STACK_RULE,
    )
}

/// `Framework: React (declared as dependency react in package.json).`
fn technology_label(item: &Evidence) -> Option<String> {
    let (_, rest) = item.observation.split_once(": ")?;
    let (label, _) = rest.split_once(" (")?;
    safe_text(label)
}

fn dormancy_finding(evidence: &[Evidence]) -> Option<Finding> {
    let git_items: Vec<&Evidence> = evidence
        .iter()
        .filter(|item| item.rule_id == "git.activity" && !item.redacted)
        .collect();
    let latest_activity = git_items
        .iter()
        .filter_map(|item| last_activity_days(&item.observation))
        .max();
    let git_stale = latest_activity
        .map(|days| reference_days() - days > DORMANCY_DAYS)
        .unwrap_or(false);

    let markers: Vec<&Evidence> = evidence
        .iter()
        .filter(|item| item.rule_id == "marker.detect" && !item.redacted)
        .collect();
    let marker_dormant = markers.len() >= DORMANCY_MARKER_THRESHOLD;
    if !git_stale && !marker_dormant {
        return None;
    }

    let mut evidence_ids = Vec::new();
    let mut reasons = Vec::new();
    if git_stale {
        for item in &git_items {
            push_unique(&mut evidence_ids, item.id);
        }
        reasons
            .push("The most recent Git activity predates the 180-day dormancy window.".to_string());
    }
    if marker_dormant {
        for item in &markers {
            push_unique(&mut evidence_ids, item.id);
        }
        reasons.push(format!(
            "{} unfinished-work markers were found.",
            markers.len()
        ));
    }

    Finding::new(
        "Signs of dormancy",
        reasons.join(" "),
        ClaimType::InferredInsight,
        0.6,
        evidence_ids,
        DORMANCY_RULE,
    )
}

fn is_secret_or_marker(item: &Evidence) -> bool {
    matches!(
        item.category.to_ascii_lowercase().as_str(),
        "secret" | "secrets" | "credential" | "credentials" | "marker"
    ) || item.rule_id == "secret.detect"
        || item.rule_id == "marker.detect"
}

fn is_test_evidence(item: &Evidence) -> bool {
    item.rule_id == "test.detect" || item.category.eq_ignore_ascii_case("test")
}

fn is_source_evidence(item: &Evidence) -> bool {
    matches!(
        item.category.to_ascii_lowercase().as_str(),
        "language" | "entrypoint" | "dependency"
    )
}

fn source_stem(relative_path: &str) -> Option<String> {
    let path = Path::new(relative_path);
    let stem = path.file_stem()?.to_str()?;
    Some(join_stem(path.parent(), stem))
}

fn test_stem(relative_path: &str) -> Option<String> {
    let path = Path::new(relative_path);
    let file_stem = path.file_stem()?.to_str()?;
    let stem = file_stem
        .strip_suffix(".test")
        .or_else(|| file_stem.strip_suffix(".spec"))?;
    Some(join_stem(path.parent(), stem))
}

fn join_stem(parent: Option<&Path>, stem: &str) -> String {
    match parent.filter(|parent| !parent.as_os_str().is_empty()) {
        Some(parent) => format!("{}/{}", parent.to_string_lossy().replace('\\', "/"), stem),
        None => stem.to_string(),
    }
}

fn capability_name(stem: &str) -> String {
    let base = stem.rsplit('/').next().unwrap_or(stem);
    let mut words = Vec::new();
    for part in base.split(['-', '_', ' ']).filter(|part| !part.is_empty()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            let mut word = first.to_uppercase().collect::<String>();
            word.push_str(chars.as_str());
            words.push(word);
        }
    }
    let name = words.join(" ").chars().take(60).collect::<String>();
    if name.trim().is_empty() {
        "Module".to_string()
    } else {
        name
    }
}

fn capability_description(sources: &BTreeSet<String>, tests: &BTreeSet<String>) -> String {
    format!(
        "Reusable module at {} with associated test evidence at {}.",
        join_or(sources, "the scanned source tree"),
        join_or(tests, "the scanned test files")
    )
}

fn join_or(paths: &BTreeSet<String>, fallback: &str) -> String {
    if paths.is_empty() {
        fallback.to_string()
    } else {
        paths.iter().cloned().collect::<Vec<_>>().join(", ")
    }
}

fn manifest_label(item: &Evidence) -> Option<String> {
    item.observation
        .split_once(" for ")
        .map(|(_, name)| name)
        .and_then(safe_text)
        .or_else(|| safe_relative_path(&item.relative_path).map(str::to_string))
}

fn language_label(item: &Evidence) -> Option<String> {
    let label = item
        .observation
        .strip_prefix("Detected ")
        .and_then(|rest| rest.split(" from ").next())
        .unwrap_or(item.observation.as_str());
    safe_text(label)
}

fn safe_text(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 120 {
        return None;
    }
    if trimmed.contains('\\') || trimmed.contains(':') || trimmed.starts_with('/') {
        return None;
    }
    if trimmed.chars().any(char::is_control) {
        return None;
    }
    Some(trimmed.to_string())
}

fn safe_relative_path(path: &str) -> Option<&str> {
    if path.is_empty() || path.contains('\\') || path.contains(':') || path.starts_with('/') {
        return None;
    }
    if path.split('/').any(|segment| segment == "..") {
        return None;
    }
    Some(path)
}

fn last_activity_days(observation: &str) -> Option<i64> {
    observation
        .split_whitespace()
        .filter_map(parse_iso_date_days)
        .max()
}

fn parse_iso_date_days(token: &str) -> Option<i64> {
    let token = token.trim_end_matches(['.', ',', ';']);
    let mut parts = token.split('-');
    let year = parts.next()?.parse::<i64>().ok()?;
    let month = parts.next()?.parse::<i64>().ok()?;
    let day = parts.next()?.parse::<i64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(days_from_civil(year, month, day))
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_prime = (month + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn reference_days() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| (duration.as_secs() / 86_400) as i64)
        .unwrap_or(0)
}

fn capability_node_id(id: Uuid) -> String {
    format!("capability:{id}")
}

fn opportunity_subject(opportunity: &Opportunity, capabilities: &[Capability]) -> String {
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

fn opportunity_anchor(opportunity: &Opportunity, capabilities: &[Capability]) -> String {
    opportunity
        .capability_ids
        .iter()
        .find(|id| capabilities.iter().any(|capability| capability.id == **id))
        .map(|id| capability_node_id(*id))
        .unwrap_or_else(|| "repository".to_string())
}

fn collect_evidence_ids<'a>(groups: impl Iterator<Item = &'a [Uuid]>) -> Option<Vec<Uuid>> {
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

fn push_edge(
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

fn dedup_ids(ids: Vec<Uuid>) -> Vec<Uuid> {
    let mut deduped = Vec::with_capacity(ids.len());
    for id in ids {
        push_unique(&mut deduped, id);
    }
    deduped
}

fn push_unique(ids: &mut Vec<Uuid>, id: Uuid) {
    if !ids.contains(&id) {
        ids.push(id);
    }
}

#[cfg(test)]
mod tests {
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
        let resurrection =
            build_resurrection(&opportunities[0], &capabilities, &findings, &evidence);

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
}
