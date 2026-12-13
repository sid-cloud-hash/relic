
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
