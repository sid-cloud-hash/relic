
use super::*;
use crate::detectors::facts::test_support::facts_for;
use crate::detectors::{FactKind, ManifestKind};

fn manifest_facts(path: &str, kind: ManifestKind, text: &str) -> FileFacts {
    let mut facts = facts_for(path, FactKind::Manifest, None, 10);
    facts.manifest = Some(kind);
    facts.manifest_text = Some(text.to_string());
    facts
}

#[test]
fn dependency_urls_never_keep_their_credentials() {
    let npm = manifest_facts(
        "package.json",
        ManifestKind::Npm,
        r#"{"dependencies": {
  "private-lib": "git+https://x-access-token:s3cr3tvalue@github.com/o/r.git",
  "token-lib": "git+https://ghp_abcdefghijklmnopqrstuvwxyz0123456789@github.com/o/t.git",
  "react": "^19.0.0"
}}"#,
    );
    let pyproject = manifest_facts(
            "pyproject.toml",
            ManifestKind::PyProject,
            "[project]\nname = \"demo\"\ndependencies = [\"lib @ git+https://user:tok3n@example.com/lib.git\"]\n",
        );
    let (evidence, findings, deps) = inventory(&[npm, pyproject]);

    let mut all_text: Vec<String> = Vec::new();
    for item in &deps {
        all_text.push(item.name.clone());
        all_text.push(item.version_req.clone());
        all_text.extend(item.resolved_version.clone());
    }
    all_text.extend(evidence.iter().map(|item| item.observation.clone()));
    all_text.extend(findings.iter().map(|item| item.description.clone()));
    for text in &all_text {
        for secret in ["s3cr3tvalue", "ghp_abcdefghij", "tok3n", "x-access-token:"] {
            assert!(!text.contains(secret), "{text} leaks {secret}");
        }
        assert!(!dependency_text_is_sensitive(text), "{text}");
    }
    let private = deps.iter().find(|item| item.name == "private-lib").unwrap();
    assert!(
        private
            .version_req
            .contains("[REDACTED]@github.com/o/r.git")
            || private.version_req == "[REDACTED]"
    );
    let lib = deps.iter().find(|item| item.name == "lib").unwrap();
    assert!(lib.version_req.contains("[REDACTED]"));
    let react = deps.iter().find(|item| item.name == "react").unwrap();
    assert_eq!(react.version_req, "^19.0.0");
}

#[test]
fn npm_manifest_is_parsed_with_scopes_and_lines() {
    let text = r#"{
  "name": "demo",
  "dependencies": {
    "react": "^19.0.0"
  },
  "devDependencies": {
    "vitest": "^3.0.0"
  }
}"#;
    let deps = parse_manifest(ManifestKind::Npm, text).unwrap();
    assert_eq!(deps.len(), 2);
    let react = deps.iter().find(|item| item.name == "react").unwrap();
    assert_eq!(react.scope, "runtime");
    assert_eq!(react.line, Some(4));
    let vitest = deps.iter().find(|item| item.name == "vitest").unwrap();
    assert_eq!(vitest.scope, "dev");
    assert_eq!(vitest.line, Some(7));
}

#[test]
fn cargo_tables_and_inline_tables_are_parsed() {
    let text = r#"[package]
name = "demo"

[dependencies]
serde = { version = "1", features = ["derive"] }
walkdir = "2"

[dev-dependencies]
tempfile = "3"
"#;
    let deps = parse_manifest(ManifestKind::Cargo, text).unwrap();
    assert_eq!(deps.len(), 3);
    let serde = deps.iter().find(|item| item.name == "serde").unwrap();
    assert_eq!(serde.version_req, "1");
    assert_eq!(serde.line, Some(5));
    assert_eq!(
        deps.iter()
            .find(|item| item.name == "tempfile")
            .unwrap()
            .scope,
        "dev"
    );
}

#[test]
fn requirements_ignore_flags_and_comments() {
    let text = "# runtime\n-r other.txt\nflask>=3.0\nrequests==2.32.0  # pinned\n";
    let deps = parse_requirements(text).unwrap();
    assert_eq!(deps.len(), 2);
    assert_eq!(deps[0].name, "flask");
    assert_eq!(deps[0].line, Some(3));
    assert_eq!(deps[1].version_req, "==2.32.0");
}

#[test]
fn go_mod_block_and_indirect_entries_are_distinguished() {
    let text = "module demo\n\nrequire (\n\tgithub.com/a/b v1.2.3\n\tgithub.com/c/d v0.4.0 // indirect\n)\n";
    let deps = parse_go_mod(text).unwrap();
    assert_eq!(deps.len(), 2);
    assert_eq!(deps[0].scope, "runtime");
    assert_eq!(deps[1].scope, "indirect");
}

#[test]
fn gemfile_groups_mark_development_only_gems() {
    let text = "source \"https://rubygems.org\"\ngem \"rails\", \"~> 7.1\"\ngroup :development, :test do\n  gem \"rspec\", \"~> 3.13\"\nend\n";
    let deps = parse_gemfile(text).unwrap();
    assert_eq!(deps.len(), 2);
    assert_eq!(deps[0].scope, "runtime");
    assert_eq!(deps[1].scope, "dev");
}

#[test]
fn loose_requirements_are_recognised() {
    assert!(is_loose(""));
    assert!(is_loose("*"));
    assert!(is_loose("latest"));
    assert!(is_loose(">=1.0"));
    assert!(is_loose("1.x"));
    assert!(!is_loose("^1.2.3"));
    assert!(!is_loose("==2.0.0"));
}

#[test]
fn duplicate_declarations_across_manifests_are_reported() {
    let facts = vec![
        manifest_facts(
            "package.json",
            ManifestKind::Npm,
            r#"{"dependencies": {"react": "^19.0.0"}}"#,
        ),
        manifest_facts(
            "web/package.json",
            ManifestKind::Npm,
            r#"{"dependencies": {"react": "^18.0.0"}}"#,
        ),
    ];
    let (_, findings, entries) = inventory(&facts);
    assert_eq!(entries.len(), 2);
    assert!(findings
        .iter()
        .any(|finding| finding.rule_id == "dependency.duplicate"));
}

#[test]
fn lockfile_resolution_marks_indirect_packages() {
    let facts = vec![
        manifest_facts(
            "package.json",
            ManifestKind::Npm,
            r#"{"dependencies": {"react": "^19.0.0"}}"#,
        ),
        manifest_facts(
            "package-lock.json",
            ManifestKind::NpmLock,
            r#"{"packages": {"": {"name": "demo"}, "node_modules/react": {"version": "19.0.0"}, "node_modules/scheduler": {"version": "0.25.0"}}}"#,
        ),
    ];
    let (_, _, entries) = inventory(&facts);
    let react = entries.iter().find(|item| item.name == "react").unwrap();
    assert_eq!(react.resolved_version.as_deref(), Some("19.0.0"));
    let scheduler = entries
        .iter()
        .find(|item| item.name == "scheduler")
        .unwrap();
    assert!(!scheduler.direct);
    assert_eq!(scheduler.scope, "indirect");
}

#[test]
fn generated_manifests_contribute_no_dependencies() {
    let mut facts = manifest_facts(
        "vendor/package.json",
        ManifestKind::Npm,
        r#"{"dependencies": {"react": "^19.0.0"}}"#,
    );
    facts.generated = true;
    let (evidence, findings, entries) = inventory(&[facts]);
    assert!(entries.is_empty());
    assert!(evidence.is_empty());
    assert!(findings.is_empty());
}

#[test]
fn generated_lockfiles_do_not_resolve_versions() {
    let mut facts = manifest_facts(
        "Cargo.lock",
        ManifestKind::CargoLock,
        "[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n",
    );
    facts.generated = true;
    let mut evidence = Vec::new();
    let resolutions = collect_resolutions(&[facts], &mut evidence);
    assert!(resolutions.is_empty());
    assert!(evidence.is_empty());
}

#[test]
fn implicit_packages_are_not_reported_unused_and_open_ranges_are_low() {
    let text = r#"{
  "dependencies": {
    "next": "14.2.3",
    "react": "18.3.1",
    "react-dom": "18.3.1",
    "zod": "*"
  },
  "devDependencies": { "@types/node": "^20", "eslint-config-next": "14" }
}"#;
    let manifest = manifest_facts("package.json", ManifestKind::Npm, text);
    let mut page = facts_for("app/page.tsx", FactKind::Code, Some("TypeScript"), 5);
    page.imports = vec!["next/link".to_string()];
    let (evidence, findings, _) = inventory(&[manifest, page]);
    let unused = findings
        .iter()
        .find(|finding| finding.rule_id == "dependency.possibly-unused")
        .expect("zod is unused");
    assert!(unused.description.contains("1 runtime declarations"));
    assert!(evidence
        .iter()
        .all(|row| !row.observation.contains("imports react")));
    let loose = findings
        .iter()
        .find(|finding| finding.rule_id == "dependency.loose-pin")
        .expect("zod is unpinned");
    assert_eq!(loose.severity, Severity::Low);
}

#[test]
fn requirements_named_for_development_are_dev_scope() {
    let text = "pytest==8.2.0\nruff\n";
    for (path, scope) in [
        ("requirements-dev.txt", "dev"),
        ("requirements/test.txt", "dev"),
        ("requirements.txt", "runtime"),
        ("requirements-latest.txt", "runtime"),
    ] {
        let facts = manifest_facts(path, ManifestKind::PythonRequirements, text);
        let (_, _, deps) = inventory(&[facts]);
        assert!(deps.iter().all(|dep| dep.scope == scope), "{path}");
    }
}
