
use super::*;
use crate::domain::model::ClaimType;

fn finding(rule_id: &str, title: &str, severity: Severity) -> Finding {
    Finding {
        id: uuid::Uuid::new_v4(),
        title: title.to_string(),
        description: format!("{title} description"),
        claim_type: ClaimType::ObservedFact,
        confidence: 0.8,
        severity,
        recommendation: String::new(),
        rule_id: rule_id.to_string(),
        evidence_ids: vec![uuid::Uuid::new_v4()],
    }
}

#[test]
fn finding_identity_is_descriptive_not_per_scan() {
    assert_eq!(
        finding_key(&finding("rule.a", "Same title", Severity::High)),
        finding_key(&finding("rule.a", "Same title", Severity::Low))
    );
    assert_ne!(
        finding_key(&finding("rule.a", "Same title", Severity::High)),
        finding_key(&finding("rule.b", "Same title", Severity::High))
    );
}

#[test]
fn diff_reports_added_and_resolved_findings() {
    let mut previous = Artifact::for_test_with_redacted_secret();
    let mut current = Artifact::for_test_with_redacted_secret();
    previous.findings = vec![finding("rule.old", "Old issue", Severity::Medium)];
    current.findings = vec![finding("rule.new", "New issue", Severity::High)];

    let diff = compare(&previous, &current);
    assert_eq!(diff.findings_added.len(), 1);
    assert_eq!(diff.findings_added[0].title, "New issue");
    assert_eq!(diff.findings_resolved.len(), 1);
    assert_eq!(diff.findings_resolved[0].title, "Old issue");
    assert_eq!(diff.status_before, "complete");
    assert_eq!(diff.status_after, "complete");
}

#[test]
fn unchanged_findings_do_not_appear_in_the_diff() {
    let mut previous = Artifact::for_test_with_redacted_secret();
    let mut current = Artifact::for_test_with_redacted_secret();
    previous.findings = vec![finding("rule.same", "Same", Severity::Low)];
    current.findings = vec![finding("rule.same", "Same", Severity::Low)];

    let diff = compare(&previous, &current);
    assert!(diff.findings_added.is_empty());
    assert!(diff.findings_resolved.is_empty());
}
