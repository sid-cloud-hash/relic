//! Static risk patterns that deserve a human look.
//!
//! A match here is a review prompt derived from a literal pattern in the
//! analyzed text. It is never a confirmed vulnerability: the scan does not
//! resolve data flow, does not know whether the branch is reachable, and does
//! not consult any advisory database.

use std::collections::BTreeMap;

use crate::detectors::{FileFacts, LineHit};
use crate::domain::model::{ClaimType, Evidence, Finding, Severity};

use super::{claim, evidence_row};

/// One finding per file and pattern, so a file that repeats the same pattern
/// contributes a bounded number of claims.
const MAX_RISK_FINDINGS: usize = 20;

pub(crate) fn scan(facts: &[FileFacts]) -> (Vec<Evidence>, Vec<Finding>) {
    let mut evidence = Vec::new();
    let mut findings = Vec::new();

    for item in facts
        .iter()
        .filter(|item| item.is_code() && !item.generated && !item.risk_hits.is_empty())
    {
        if findings.len() >= MAX_RISK_FINDINGS {
            break;
        }
        let mut by_label: BTreeMap<&'static str, Vec<&LineHit>> = BTreeMap::new();
        for hit in &item.risk_hits {
            by_label.entry(hit.label).or_default().push(hit);
        }
        for (label, hits) in by_label {
            if findings.len() >= MAX_RISK_FINDINGS {
                break;
            }
            let first = hits[0];
            let row = evidence_row(
                "risk",
                format!(
                    "{}:{} matched a static pattern for \"{label}\" ({} occurrence{} in this file).",
                    item.relative_path,
                    first.line,
                    hits.len(),
                    if hits.len() == 1 { "" } else { "s" }
                ),
                &item.relative_path,
                Some(first.line),
                0.7,
                "risk.static-pattern",
                &item.fingerprint,
            );
            let id = row.id;
            evidence.push(row);

            let locations = hits
                .iter()
                .take(5)
                .map(|hit| hit.line.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            let more = if hits.len() > 5 {
                " (first five shown)"
            } else {
                ""
            };
            findings.extend(claim(
                format!("Static risk pattern: {label}"),
                format!(
                    "{} matches a static pattern at line{} {}{}. This is a pattern match on source text, not a confirmed vulnerability: reachability, input trust and runtime configuration were not evaluated.",
                    item.relative_path,
                    if hits.len() == 1 { "" } else { "s" },
                    locations,
                    more
                ),
                ClaimType::Hypothesis,
                0.45,
                severity_for(label),
                recommendation_for(label),
                vec![id],
                "finding.risk-pattern",
            ));
        }
    }

    (evidence, findings)
}

fn severity_for(label: &str) -> Severity {
    match label {
        "TLS verification disabled by environment flag"
        | "TLS certificate verification disabled"
        | "Unescaped HTML injection surface" => Severity::Medium,
        _ => Severity::Low,
    }
}

fn recommendation_for(label: &str) -> &'static str {
    match label {
        "TLS verification disabled by environment flag"
        | "TLS certificate verification disabled" => {
            "Confirm the disabled verification is limited to a local development path; production traffic should validate certificates."
        }
        "Unescaped HTML injection surface" => {
            "Check that the value rendered this way is sanitized or cannot contain user input."
        }
        "Dynamic code evaluation" => {
            "Confirm the evaluated string is not built from untrusted input; prefer a non-eval alternative."
        }
        "Unencrypted http:// endpoint" => {
            "Confirm the endpoint is intentional and never carries credentials or user data in transit."
        }
        _ => "Review the matched line and decide whether the pattern is intentional here.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detectors::facts::test_support::facts_for;
    use crate::detectors::FactKind;

    #[test]
    fn a_risk_hit_is_reported_as_a_hypothesis_with_its_line() {
        let mut facts = facts_for("src/client.ts", FactKind::Code, Some("TypeScript"), 40);
        facts.risk_hits = vec![LineHit {
            line: 12,
            label: "Unescaped HTML injection surface",
        }];
        let (evidence, findings) = scan(&[facts]);
        assert_eq!(evidence.len(), 1);
        assert_eq!(evidence[0].line_start, Some(12));
        assert_eq!(findings[0].claim_type, ClaimType::Hypothesis);
        assert_eq!(findings[0].severity, Severity::Medium);
        assert!(findings[0]
            .description
            .contains("not a confirmed vulnerability"));
    }

    #[test]
    fn repeated_patterns_in_one_file_collapse_into_one_finding() {
        let mut facts = facts_for("src/app.py", FactKind::Code, Some("Python"), 40);
        facts.risk_hits = vec![
            LineHit {
                line: 3,
                label: "TLS certificate verification disabled",
            },
            LineHit {
                line: 9,
                label: "TLS certificate verification disabled",
            },
        ];
        let (evidence, findings) = scan(&[facts]);
        assert_eq!(evidence.len(), 1);
        assert_eq!(findings.len(), 1);
        assert!(evidence[0].observation.contains("2 occurrences"));
    }

    #[test]
    fn generated_files_are_not_scanned() {
        let mut facts = facts_for(
            "node_modules/pkg/index.js",
            FactKind::Code,
            Some("JavaScript"),
            40,
        );
        facts.risk_hits = vec![LineHit {
            line: 1,
            label: "Dynamic code evaluation",
        }];
        let (evidence, findings) = scan(&[facts]);
        assert!(evidence.is_empty());
        assert!(findings.is_empty());
    }
}
