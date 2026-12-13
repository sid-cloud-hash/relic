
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
    assert_eq!(
        findings[0].title,
        "Unescaped HTML rendering in src/client.ts"
    );
    assert!(findings[0].description.contains("Static pattern match"));
}

fn hit(label: &'static str) -> LineHit {
    LineHit { line: 4, label }
}

#[test]
fn tests_are_excluded_and_new_patterns_are_ranked() {
    let mut test = facts_for("tests/test_main.py", FactKind::Test, Some("Python"), 20);
    test.risk_hits = vec![hit(EVAL_LABEL)];
    let mut code = facts_for("main.py", FactKind::Code, Some("Python"), 20);
    code.risk_hits = vec![hit(EVAL_LABEL), hit(SQL_LABEL), hit(CORS_LABEL)];
    let (_, findings) = scan(&[test, code]);
    assert_eq!(findings.len(), 3);
    assert!(findings
        .iter()
        .all(|finding| finding.title.ends_with("main.py") && !finding.title.contains("tests/")));
    let severity = |prefix: &str| {
        findings
            .iter()
            .find(|finding| finding.title.starts_with(prefix))
            .map(|finding| finding.severity)
    };
    assert_eq!(severity("Possible SQL injection"), Some(Severity::High));
    assert_eq!(severity("Dynamic code evaluation"), Some(Severity::Medium));
    assert_eq!(severity("CORS allows any origin"), Some(Severity::Medium));
}

fn env_facts(path: &str) -> FileFacts {
    facts_for(path, FactKind::Config, None, 3)
}

fn ignore_facts(path: &str, text: &str) -> FileFacts {
    let mut facts = facts_for(path, FactKind::Config, None, 3);
    facts.ignore_text = Some(text.to_string());
    facts
}

#[test]
fn env_files_outside_gitignore_are_reported() {
    let unignored = |facts: &[FileFacts]| {
        let (_, findings) = scan(facts);
        findings
            .into_iter()
            .map(|finding| (finding.title, finding.severity))
            .collect::<Vec<_>>()
    };
    let covered = [
        env_facts(".env.local"),
        ignore_facts(".gitignore", "node_modules\n.env*\n!.env.example\n"),
    ];
    assert!(unignored(&covered).is_empty());
    let nested = [
        env_facts("web/.env"),
        ignore_facts("web/.gitignore", ".env\n"),
    ];
    assert!(unignored(&nested).is_empty());
    let negated = [
        env_facts(".env"),
        ignore_facts(".gitignore", ".env\n!.env\n"),
    ];
    assert_eq!(unignored(&negated)[0].1, Severity::High);
    let missing = [
        env_facts(".env.local"),
        ignore_facts(".gitignore", "node_modules\n.next\n"),
    ];
    assert_eq!(
        unignored(&missing),
        vec![(
            "Environment file is not ignored by git: .env.local".to_string(),
            Severity::High
        )]
    );
    assert_eq!(
        unignored(&[env_facts(".env.production")])[0].1,
        Severity::Medium
    );
    assert!(unignored(&[env_facts(".env.example")]).is_empty());
}

#[test]
fn gitignore_globs_follow_git_semantics() {
    assert!(glob_match(".env*", ".env.local"));
    assert!(glob_match("*.local", ".env.local"));
    assert!(!glob_match("*.env", ".env.local"));
    assert!(glob_match("**/.env", "a/b/.env"));
    assert!(is_ignored("config/.env", &[("", "config/\n")]));
    assert!(!is_ignored("config", &[("", "config/\n")]));
    assert!(is_ignored("app/.env", &[("", "/app/.env\n")]));
    assert!(!is_ignored("web/app/.env", &[("", "/app/.env\n")]));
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
