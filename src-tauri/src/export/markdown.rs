//! Markdown rendering for a saved artifact.
//!
//! The renderer only consumes the immutable [`Artifact`] projection: the
//! renderer never supplies report content, and the file is written by the
//! command layer to a path chosen in the native save dialog.

use std::collections::HashMap;
use std::fmt::Write as _;

use uuid::Uuid;

use crate::domain::model::{Artifact, ClaimType, Evidence, Severity};

const LIMITATIONS: [&str; 6] = [
    "The scan does not execute inspected code, so runtime behaviour is not verified.",
    "Tests are not run, and coverage is not measured.",
    "No vulnerability database is queried. A dependency is never called vulnerable because it is old or loosely pinned.",
    "Secret values are redacted before storage and are never validated against a provider.",
    "Pattern matches report source text that deserves review, not confirmed exploit paths.",
    "No source code leaves this machine, and no external service is contacted.",
];

/// Repo-derived text is escaped so a name such as `![x](https://host/t.png)`
/// stays literal and never becomes a live link, image or HTML in a viewer.
fn inline(value: &str) -> String {
    // Escaping brackets and angle brackets is enough to stop links, images,
    // autolinks and raw HTML; a leading `#` would start a heading. Other
    // characters stay as they are so ordinary text and code stay readable.
    let mut output = String::with_capacity(value.len());
    for (index, character) in value.trim().chars().enumerate() {
        match character {
            '\r' | '\n' => output.push(' '),
            '\\' | '[' | ']' | '<' | '>' | '|' => {
                output.push('\\');
                output.push(character);
            }
            '#' if index == 0 => output.push_str("\\#"),
            _ => output.push(character),
        }
    }
    output
}

/// A code span whose fence is longer than any backtick run inside it, so the
/// value cannot close the span early.
fn code_span(value: &str) -> String {
    let value = value.replace(['\r', '\n'], " ");
    let longest = value
        .split(|character| character != '`')
        .map(str::len)
        .max()
        .unwrap_or(0);
    let fence = "`".repeat(longest + 1);
    let pad = if value.starts_with('`') || value.ends_with('`') {
        " "
    } else {
        ""
    };
    format!("{fence}{pad}{value}{pad}{fence}")
}

fn claim_label(claim_type: ClaimType) -> &'static str {
    match claim_type {
        ClaimType::ObservedFact => "Observed fact",
        ClaimType::InferredInsight => "Inferred insight",
        ClaimType::Hypothesis => "Hypothesis",
        ClaimType::Recommendation => "Recommendation",
    }
}

fn severity_label(severity: Severity) -> &'static str {
    match severity {
        Severity::High => "High impact",
        Severity::Medium => "Medium impact",
        Severity::Low => "Low impact",
        Severity::Info => "Info",
    }
}

fn confidence_label(confidence: f32) -> String {
    format!("{}%", (confidence.clamp(0.0, 1.0) * 100.0).round() as u32)
}

fn evidence_location(evidence: &Evidence) -> String {
    let path = evidence.relative_path.clone();
    match (evidence.line_start, evidence.line_end) {
        (Some(start), Some(end)) if start != end => format!("{path}:{start}-{end}"),
        (Some(start), _) => format!("{path}:{start}"),
        _ => path,
    }
}

fn evidence_line(evidence: &Evidence) -> String {
    format!(
        "- {} — {}",
        code_span(&evidence_location(evidence)),
        inline(&evidence.observation)
    )
}

fn evidence_section(
    output: &mut String,
    evidence_ids: &[Uuid],
    evidence_by_id: &HashMap<Uuid, &Evidence>,
) {
    output.push_str("\nEvidence:\n");
    if evidence_ids.is_empty() {
        output.push_str("- No evidence link was recorded.\n");
        return;
    }
    for evidence_id in evidence_ids {
        match evidence_by_id.get(evidence_id) {
            Some(evidence) => {
                output.push_str(&evidence_line(evidence));
                output.push('\n');
            }
            None => output.push_str("- Evidence unavailable\n"),
        }
    }
}

/// Render the artifact as a self-contained Markdown report. The output only
/// contains fields that already cross the IPC boundary; no path, raw secret,
/// or internal rule chain is added.
pub fn render_markdown(artifact: &Artifact) -> String {
    let evidence_by_id: HashMap<Uuid, &Evidence> = artifact
        .evidence
        .iter()
        .map(|item| (item.id, item))
        .collect();

    let mut output = String::new();
    output.push_str("# RE.LIC health report\n\n");
    let _ = writeln!(output, "**Source:** {}", inline(&artifact.source_name));
    let _ = writeln!(output, "**Scanned:** {}", inline(&artifact.scanned_at));
    let _ = writeln!(output, "**Status:** {}", artifact.status.as_str());
    if artifact.demo {
        output.push_str(
            "\n> Demo artifact: this report uses generated sample data, not a real scan.\n",
        );
    }
    match artifact.status {
        crate::domain::model::ScanStatus::Partial => {
            output.push_str(
                "\n> Partial scan: some files could not be read, so the report is incomplete.\n",
            );
        }
        crate::domain::model::ScanStatus::Empty => {
            output.push_str(
                "\n> Empty scan: no supported files were found, so there is nothing to report.\n",
            );
        }
        crate::domain::model::ScanStatus::Complete => {}
    }

    output.push_str("\n## Report summary\n\n");
    for severity in [
        Severity::High,
        Severity::Medium,
        Severity::Low,
        Severity::Info,
    ] {
        let count = artifact
            .findings
            .iter()
            .filter(|finding| finding.severity == severity)
            .count();
        let _ = writeln!(output, "- {}: {}", severity_label(severity), count);
    }
    let _ = writeln!(output, "- Evidence items: {}", artifact.evidence.len());
    let _ = writeln!(
        output,
        "- What the app does: {} capabilities",
        artifact.capabilities.len()
    );
    let _ = writeln!(output, "- Product ideas: {}", artifact.opportunities.len());

    let mut ranked: Vec<&crate::domain::model::Finding> = artifact
        .findings
        .iter()
        .filter(|finding| !finding.recommendation.trim().is_empty())
        .collect();
    ranked.sort_by_key(|finding| std::cmp::Reverse(finding.severity.rank()));
    let mut seen: Vec<&str> = Vec::new();
    output.push_str("\nTop recommendations:\n");
    for finding in ranked {
        let recommendation = finding.recommendation.as_str();
        if seen.contains(&recommendation) {
            continue;
        }
        seen.push(recommendation);
        let _ = writeln!(output, "{}. {}", seen.len(), inline(recommendation));
        if seen.len() == 3 {
            break;
        }
    }
    if seen.is_empty() {
        output.push_str("- No recommendations were recorded.\n");
    }

    output.push_str("\n## Findings\n\n");
    if artifact.findings.is_empty() {
        output.push_str("No findings were recorded.\n");
    } else {
        for severity in [
            Severity::High,
            Severity::Medium,
            Severity::Low,
            Severity::Info,
        ] {
            let group: Vec<_> = artifact
                .findings
                .iter()
                .filter(|finding| finding.severity == severity)
                .collect();
            if group.is_empty() {
                continue;
            }
            let _ = writeln!(output, "### {}\n", severity_label(severity));
            for finding in group {
                let _ = writeln!(output, "#### {}\n", inline(&finding.title));
                let _ = writeln!(
                    output,
                    "Claim type: {} · Confidence: {}",
                    claim_label(finding.claim_type),
                    confidence_label(finding.confidence)
                );
                output.push('\n');
                let _ = writeln!(output, "{}\n", inline(&finding.description));
                if !finding.recommendation.trim().is_empty() {
                    let _ = writeln!(
                        output,
                        "**Recommendation:** {}\n",
                        inline(&finding.recommendation)
                    );
                }
                evidence_section(&mut output, &finding.evidence_ids, &evidence_by_id);
                output.push('\n');
            }
        }
    }

    output.push_str("## What the app does\n\n");
    if artifact.capabilities.is_empty() {
        output.push_str("No capabilities were identified.\n");
    } else {
        for capability in &artifact.capabilities {
            let _ = writeln!(output, "### {}\n", inline(&capability.name));
            let _ = writeln!(
                output,
                "Claim type: {} · Confidence: {}\n",
                claim_label(capability.claim_type),
                confidence_label(capability.confidence)
            );
            let _ = writeln!(output, "{}\n", inline(&capability.description));
            evidence_section(&mut output, &capability.evidence_ids, &evidence_by_id);
            output.push('\n');
        }
    }

    output.push_str("## Product ideas (experimental)\n\n");
    if artifact.opportunities.is_empty() {
        output.push_str("No product ideas were recorded.\n");
    } else {
        for opportunity in &artifact.opportunities {
            let _ = writeln!(output, "### {}\n", inline(&opportunity.title));
            let _ = writeln!(
                output,
                "Claim type: {} · Confidence: {}\n",
                claim_label(opportunity.claim_type),
                confidence_label(opportunity.confidence)
            );
            let _ = writeln!(output, "{}\n", inline(&opportunity.description));
            evidence_section(&mut output, &opportunity.evidence_ids, &evidence_by_id);
            output.push('\n');
        }
    }

    output.push_str("## Dependencies\n\n");
    if artifact.dependencies.is_empty() {
        output.push_str("No dependencies were declared.\n");
    } else {
        for dependency in &artifact.dependencies {
            let scope = if dependency.direct {
                "direct"
            } else {
                "indirect"
            };
            let _ = writeln!(
                output,
                "- {} {} {} ({}; {}) — `{}`",
                inline(&dependency.ecosystem),
                inline(&dependency.name),
                inline(&dependency.version_req),
                inline(&dependency.scope),
                scope,
                inline(&dependency.manifest_path)
            );
        }
    }

    output.push_str("\n## Product plans\n\n");
    if artifact.resurrections.is_empty() {
        output.push_str("No product plans were recorded.\n");
    } else {
        for plan in &artifact.resurrections {
            let _ = writeln!(output, "### {}\n", inline(&plan.title));
            let _ = writeln!(
                output,
                "Claim type: {} · Confidence: {}\n",
                claim_label(plan.claim_type),
                confidence_label(plan.confidence)
            );
            let _ = writeln!(
                output,
                "**Product concept:** {}\n",
                inline(&plan.product_concept)
            );
            let _ = writeln!(
                output,
                "**Target customer:** {}\n",
                inline(&plan.target_customer)
            );
            let _ = writeln!(output, "**Problem:** {}\n", inline(&plan.problem_statement));
            let _ = writeln!(output, "**Value:** {}\n", inline(&plan.value_proposition));
            for (label, items) in [
                ("Existing assets", &plan.existing_assets),
                ("Missing pieces", &plan.missing_pieces),
                ("MVP scope", &plan.mvp_scope),
                ("Technical roadmap", &plan.technical_roadmap),
                ("Assumptions", &plan.assumptions),
                ("Uncertainty", &plan.uncertainty),
            ] {
                if items.is_empty() {
                    continue;
                }
                let _ = writeln!(output, "**{label}:**");
                for item in items {
                    let _ = writeln!(output, "- {}", inline(item));
                }
                output.push('\n');
            }
            let _ = writeln!(
                output,
                "**Validation experiment:** {}\n",
                inline(&plan.validation_experiment)
            );
            evidence_section(&mut output, &plan.evidence_ids, &evidence_by_id);
            output.push('\n');
        }
    }

    output.push_str("## What this report cannot verify\n\n");
    for limitation in LIMITATIONS {
        let _ = writeln!(output, "- {limitation}");
    }

    output
}

fn date_portion(scanned_at: &str) -> &str {
    let candidate = scanned_at.get(..10).unwrap_or("");
    let bytes = candidate.as_bytes();
    let shaped = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| matches!(index, 4 | 7) || byte.is_ascii_digit());
    if shaped {
        candidate
    } else {
        "report"
    }
}

fn source_slug(source_name: &str) -> String {
    let mut slug = String::new();
    for character in source_name.chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
            slug.push(character);
        } else if character.is_whitespace() {
            slug.push('-');
        }
    }
    let mut collapsed = String::new();
    let mut previous_dash = false;
    for character in slug.chars() {
        if character == '-' {
            if previous_dash {
                continue;
            }
            previous_dash = true;
        } else {
            previous_dash = false;
        }
        collapsed.push(character);
    }
    let trimmed = collapsed.trim_matches(['-', '.']).to_string();
    let bounded: String = trimmed.chars().take(60).collect();
    let bounded = bounded.trim_end_matches(['-', '.']);
    if bounded.is_empty() {
        "artifact".to_string()
    } else {
        bounded.to_string()
    }
}

/// Suggest a file name that never contains a path segment or control
/// character. The save dialog may still change it before anything is written.
pub fn default_file_name(artifact: &Artifact) -> String {
    let slug = source_slug(&artifact.source_name);
    let date = date_portion(&artifact.scanned_at);
    format!("relic-{slug}-{date}.md")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::model::Artifact;

    #[test]
    fn markdown_covers_metadata_findings_evidence_and_limits() {
        let artifact = Artifact::for_test_with_redacted_secret();
        let markdown = render_markdown(&artifact);
        assert!(markdown.starts_with("# RE.LIC health report"));
        assert!(markdown.contains("relic-mini-repo"));
        assert!(markdown.contains("## Report summary"));
        assert!(markdown.contains("Detected technology stack"));
        assert!(markdown.contains("package.json"));
        assert!(markdown.contains("What this report cannot verify"));
    }

    #[test]
    fn markdown_contains_only_the_redacted_marker() {
        let artifact = Artifact::for_test_with_redacted_secret();
        let markdown = render_markdown(&artifact);
        assert!(markdown.contains("Potential credential detected \\[REDACTED\\]"));
        assert!(!markdown.contains("fingerprint-secret"));
    }

    #[test]
    fn repo_derived_text_cannot_inject_markdown() {
        let mut artifact = Artifact::for_test_with_redacted_secret();
        artifact.dependencies = vec![crate::domain::model::Dependency {
            id: Uuid::new_v4(),
            ecosystem: "npm".to_string(),
            name: "![x](https://evil.example/t.png)".to_string(),
            version_req: "<img src=x>|^1".to_string(),
            resolved_version: None,
            scope: "runtime".to_string(),
            direct: true,
            manifest_path: "package.json".to_string(),
            line_start: None,
        }];
        artifact.evidence[1].relative_path = "src/a`b``c.js".to_string();
        let markdown = render_markdown(&artifact);

        assert!(!markdown.contains("![x]("));
        assert!(markdown.contains("!\\[x\\](https://evil.example/t.png)"));
        assert_eq!(
            markdown.matches("<img").count(),
            markdown.matches("\\<img").count()
        );
        assert!(markdown.contains("\\<img src=x\\>\\|^1"));
        assert!(markdown.contains("- ```src/a`b``c.js``` — "), "{markdown}");
    }

    #[test]
    fn default_file_name_is_bounded_and_path_free() {
        let mut artifact = Artifact::for_test_with_redacted_secret();
        artifact.source_name = "../../Weird\\Name\u{1}".to_string();
        let name = default_file_name(&artifact);
        assert!(name.starts_with("relic-"));
        assert!(name.ends_with(".md"));
        assert!(!name.contains('/') && !name.contains('\\'));
        assert!(!name.chars().any(char::is_control));
        assert!(name.len() <= 80);
    }
}
