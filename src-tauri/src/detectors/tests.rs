
use super::*;
use crate::discovery::DiscoveredFile;
use std::path::PathBuf;

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/relic-mini-repo")
}

fn fixture_file(rel: &str) -> DiscoveredFile {
    let full = fixture_root().join(rel);
    let size = std::fs::metadata(&full)
        .unwrap_or_else(|error| panic!("fixture {rel} missing: {error}"))
        .len();
    DiscoveredFile {
        relative_path: rel.to_string(),
        size_bytes: size,
        is_symlink: false,
        is_binary: false,
    }
}

fn evidence_with_rule<'a>(items: &'a [Evidence], rule_id: &str) -> &'a Evidence {
    items
        .iter()
        .find(|item| item.rule_id.as_str() == rule_id)
        .unwrap_or_else(|| panic!("missing evidence with rule {rule_id}: {items:?}"))
}

#[test]
fn secret_detector_emits_a_redacted_observation_only() {
    let file = fixture_file(".env.example");
    let evidence = detect_all(&file, &fixture_root());
    let secret = evidence
        .iter()
        .find(|item| item.redacted)
        .expect("one redacted evidence");
    assert_eq!(
        secret.observation,
        "Potential credential detected [REDACTED]"
    );
    assert!(!format!("{:?}", evidence).contains("unit_test_value"));
}

#[test]
fn secret_evidence_keeps_only_the_redacted_marker_and_location() {
    let file = fixture_file(".env.example");
    let evidence = detect_all(&file, &fixture_root());
    let secret = evidence_with_rule(&evidence, "secret.detect");

    assert_eq!(secret.category, "secret");
    assert_eq!(
        secret.observation,
        "Potential credential detected [REDACTED]"
    );
    assert_eq!(secret.relative_path, ".env.example");
    assert_eq!(secret.line_start, Some(1));
    assert!(secret.redacted);
    assert!(!secret.file_fingerprint.is_empty());
    let raw_fixture =
        std::fs::read_to_string(fixture_root().join(".env.example")).expect("secret fixture");
    let raw_value = raw_fixture
        .split_once('=')
        .map(|(_, value)| value.trim())
        .expect("fixture value");
    assert!(!format!("{secret:?}").contains(raw_value));
}

#[test]
fn manifest_detector_reports_the_package_name() {
    let file = fixture_file("package.json");
    let evidence = detect_all(&file, &fixture_root());
    let manifest = evidence_with_rule(&evidence, "manifest.detect");

    assert_eq!(manifest.category, "manifest");
    assert_eq!(manifest.relative_path, "package.json");
    assert!(manifest.observation.contains("relic-mini-repo"));
    assert!(!manifest.redacted);
    assert!(!manifest.file_fingerprint.is_empty());
}

#[test]
fn language_detector_reports_typescript_for_ts_files() {
    let file = fixture_file("src/client.ts");
    let evidence = detect_all(&file, &fixture_root());
    let language = evidence_with_rule(&evidence, "language.detect");

    assert_eq!(language.category, "language");
    assert_eq!(language.relative_path, "src/client.ts");
    assert!(language.observation.contains("TypeScript"));
    assert!(language.confidence > 0.0 && language.confidence <= 1.0);
}

#[test]
fn docs_detector_reports_the_readme() {
    let file = fixture_file("README.md");
    let evidence = detect_all(&file, &fixture_root());
    let docs = evidence_with_rule(&evidence, "docs.detect");

    assert_eq!(docs.category, "docs");
    assert_eq!(docs.relative_path, "README.md");
    assert!(docs.observation.to_lowercase().contains("readme"));
}

#[test]
fn test_detector_reports_test_files() {
    let file = fixture_file("src/client.test.ts");
    let evidence = detect_all(&file, &fixture_root());
    let test = evidence_with_rule(&evidence, "test.detect");

    assert_eq!(test.category, "test");
    assert_eq!(test.relative_path, "src/client.test.ts");
    assert!(test.observation.to_lowercase().contains("test"));
}

#[test]
fn marker_detector_reports_each_todo_on_its_source_line() {
    let file = fixture_file("src/client.ts");
    let evidence = detect_all(&file, &fixture_root());
    let marker = evidence_with_rule(&evidence, "marker.detect");

    assert_eq!(marker.category, "marker");
    assert_eq!(marker.relative_path, "src/client.ts");
    assert!(marker.observation.contains("TODO"));
    assert_eq!(marker.line_start, Some(9));
    assert_eq!(marker.line_end, Some(9));
    assert!(!marker.redacted);
}

#[test]
fn entrypoint_detector_reports_existing_package_main_targets() {
    let file = fixture_file("package.json");
    let evidence = detect_all(&file, &fixture_root());
    let entrypoint = evidence_with_rule(&evidence, "entrypoint.detect");

    assert_eq!(entrypoint.category, "entrypoint");
    assert_eq!(entrypoint.relative_path, "src/client.ts");
    assert!(entrypoint.observation.contains("main"));
    assert!(entrypoint.observation.contains("src/client.ts"));
}

#[test]
fn git_activity_requires_a_reference_or_object_head() {
    let root = std::env::temp_dir().join(format!("relic-git-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(root.join(".git/logs")).unwrap();
    std::fs::write(
            root.join(".git/logs/HEAD"),
            "1111111111111111111111111111111111111111 2222222222222222222222222222222222222222 RE.LIC Test <test@example.com> 86400 +0000\tcommit: one\n",
        )
        .unwrap();

    std::fs::write(root.join(".git/HEAD"), "this is not a ref\n").unwrap();
    assert!(detect_git_activity(&root).is_empty());

    std::fs::write(
        root.join(".git/HEAD"),
        "2222222222222222222222222222222222222222\n",
    )
    .unwrap();
    assert_eq!(detect_git_activity(&root).len(), 2);

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn reflog_records_require_a_plausible_identity() {
    let with_ident = "1111111111111111111111111111111111111111 2222222222222222222222222222222222222222 RE.LIC Test <test@example.com> 86400 +0000\tcommit: one";
    let without_ident = "1111111111111111111111111111111111111111 2222222222222222222222222222222222222222 RE.LIC Test 86400 +0000\tcommit: one";
    assert_eq!(reflog_timestamp(with_ident), Some(86_400));
    assert_eq!(reflog_timestamp(without_ident), None);
}

#[test]
fn git_activity_rejects_symlinked_metadata_when_links_can_be_created() {
    let root = std::env::temp_dir().join(format!("relic-git-{}", uuid::Uuid::new_v4()));
    let outside = std::env::temp_dir().join(format!("relic-git-outside-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(root.join(".git/logs")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    let outside_log = outside.join("HEAD");
    std::fs::write(
            &outside_log,
            "1111111111111111111111111111111111111111 2222222222222222222222222222222222222222 RE.LIC Test <test@example.com> 86400 +0000\tcommit: one\n",
        )
        .unwrap();

    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_file(&outside_log, root.join(".git/logs/HEAD"));
    #[cfg(not(windows))]
    let linked = std::os::unix::fs::symlink(&outside_log, root.join(".git/logs/HEAD"));

    if linked.is_ok() {
        assert!(detect_git_activity(&root).is_empty());
    }

    std::fs::remove_dir_all(&root).ok();
    std::fs::remove_dir_all(&outside).ok();
}

#[test]
fn manifest_labels_with_path_or_control_shapes_fall_back() {
    let root = std::env::temp_dir().join(format!("relic-manifest-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("package.json");
    std::fs::write(&path, "{\n  \"name\": \"../../etc/passwd\"\n}\n").unwrap();
    let file = DiscoveredFile {
        relative_path: "package.json".to_string(),
        size_bytes: std::fs::metadata(&path).unwrap().len(),
        is_symlink: false,
        is_binary: false,
    };

    let evidence = detect_all(&file, &root);
    let manifest = evidence_with_rule(&evidence, "manifest.detect");
    assert_eq!(manifest.observation, "Detected npm package manifest");

    std::fs::write(&path, "{\n  \"name\": \"safe-package\"\n}\n").unwrap();
    let file = DiscoveredFile {
        relative_path: "package.json".to_string(),
        size_bytes: std::fs::metadata(&path).unwrap().len(),
        is_symlink: false,
        is_binary: false,
    };
    let evidence = detect_all(&file, &root);
    let manifest = evidence_with_rule(&evidence, "manifest.detect");
    assert!(manifest.observation.contains("safe-package"));

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn secret_pattern_accepts_uppercase_environment_keys_only() {
    assert!(secret_assignment_regex().is_match("RELIC_DEMO_API_KEY=value"));
    assert!(secret_assignment_regex().is_match("export GITHUB_TOKEN=value"));
    assert!(!secret_assignment_regex().is_match("monkey = value"));
    assert!(!secret_assignment_regex().is_match("turkey = value"));
    assert!(!secret_assignment_regex().is_match("lowercase_key = value"));
}

#[test]
fn embedded_provider_credentials_in_source_are_redacted() {
    let content = concat!(
        "const aws = \"AKIAZ3QWERTYUIOP7ABC\";\n",
        "const github = \"ghp_AAAAAAAAAAAAAAAAAAAAAAAAAAAA\";\n",
        "const stripe = \"sk_live_BBBBBBBBBBBBBBBBBBBB\";\n",
        "const jwt = \"eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJkZW1vIn0.c2lnbmF0dXJlLWRlbW8\";\n",
        "const db = \"postgres://demo_user:demo_password@db.example.invalid:5432/app\";\n",
        "-----BEGIN OPENSSH PRIVATE KEY-----\n",
    );
    let (root, file) = temp_source("src/config.ts", content);
    let evidence = detect_all(&file, &root);
    let secrets: Vec<&Evidence> = evidence
        .iter()
        .filter(|item| item.rule_id == "secret.detect")
        .collect();

    assert_eq!(secrets.len(), 6, "{evidence:?}");
    for line in 1..=6 {
        assert!(
            secrets.iter().any(|item| item.line_start == Some(line)),
            "line {line} was not reported"
        );
    }
    for secret in &secrets {
        assert!(secret.redacted);
        assert_eq!(secret.observation, SECRET_OBSERVATION);
        let debug = format!("{secret:?}");
        for fragment in [
            "AKIAZ3QWERTYUIOP7ABC",
            "ghp_",
            "sk_live_",
            "eyJhbGci",
            "demo_password",
            "BEGIN OPENSSH",
        ] {
            assert!(!debug.contains(fragment), "leaked {fragment}");
        }
    }

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn literal_and_unquoted_assignments_are_reported_without_values() {
    let content = concat!(
        "const clientSecret = \"s3cr3tValue123\";\n",
        "const apiKey = 'ab12cd34ef56';\n",
        "db_password: hunter2\n",
    );
    let (root, file) = temp_source("src/settings.ts", content);
    let evidence = detect_all(&file, &root);
    let secrets: Vec<&Evidence> = evidence
        .iter()
        .filter(|item| item.rule_id == "secret.detect")
        .collect();

    assert_eq!(secrets.len(), 3, "{evidence:?}");
    let debug = format!("{evidence:?}");
    assert!(!debug.contains("s3cr3tValue123"));
    assert!(!debug.contains("ab12cd34ef56"));
    assert!(!debug.contains("hunter2"));

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn template_placeholders_are_not_reported_as_credentials() {
    let content = concat!(
        "const apiKey = \"${API_KEY}\";\n",
        "const password = \"changeme\";\n",
        "const token = \"your-token-here\";\n",
        "const clientSecret = \"${process.env.SECRET}\";\n",
        "password: changeme\n",
    );
    let (root, file) = temp_source("src/settings.ts", content);
    let evidence = detect_all(&file, &root);

    assert!(!evidence.iter().any(|item| item.rule_id == "secret.detect"));

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn additional_provider_and_key_shapes_are_redacted() {
    let content = concat!(
        "-----BEGIN ENCRYPTED PRIVATE KEY-----\n",
        "const slack = \"xapp-1-A1234567890-abcdefghij\";\n",
        "const google = \"GOCSPX-abcdefghijklmnopqrstuvwxyz\";\n",
        "const sendgrid = \"SG.abcdefghijklmnop.qrstuvwxyzabcdefghijklmn\";\n",
        "AccountKey=abcdefghijklmnopqrstuvwxyz0123456789ABCDEF==\n",
        "const cache = \"redis://:demo_password@cache.example.invalid:6379\";\n",
    );
    let (root, file) = temp_source("config/secrets.ts", content);
    let evidence = detect_all(&file, &root);
    let secrets: Vec<&Evidence> = evidence
        .iter()
        .filter(|item| item.rule_id == "secret.detect")
        .collect();

    assert_eq!(secrets.len(), 6, "{evidence:?}");
    for secret in &secrets {
        assert_eq!(secret.observation, SECRET_OBSERVATION);
    }
    let debug = format!("{evidence:?}");
    assert!(!debug.contains("xapp-"));
    assert!(!debug.contains("GOCSPX-"));
    assert!(!debug.contains("SG."));
    assert!(!debug.contains("demo_password"));

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn git_credential_store_is_a_key_file() {
    let (root, file) = temp_source(
        ".git-credentials",
        "https://demo:demo_password@example.invalid\n",
    );
    let evidence = detect_all(&file, &root);
    let secrets: Vec<&Evidence> = evidence
        .iter()
        .filter(|item| item.rule_id == "secret.detect")
        .collect();

    assert_eq!(secrets.len(), 1, "{evidence:?}");
    assert_eq!(secrets[0].line_start, None);
    assert!(!format!("{evidence:?}").contains("demo_password"));

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn env_placeholders_do_not_produce_line_level_credentials() {
    let (root, file) = temp_source(
        ".env",
        "API_TOKEN=changeme\nPASSWORD=${PASSWORD}\nEMPTY_TOKEN=\n",
    );
    let evidence = detect_all(&file, &root);
    let secrets: Vec<&Evidence> = evidence
        .iter()
        .filter(|item| item.rule_id == "secret.detect")
        .collect();

    // The file remains credential-bearing, but no specific line is claimed.
    assert_eq!(secrets.len(), 1, "{evidence:?}");
    assert_eq!(secrets[0].line_start, None);

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn secret_evidence_survives_the_per_file_cap() {
    let root = std::env::temp_dir().join(format!("relic-secret-cap-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("many.ts");
    let mut content = "// TODO fix this\n".repeat(200);
    content.push_str("const aws = \"AKIAZ3QWERTYUIOP7ABC\";\n");
    std::fs::write(&path, content).unwrap();
    let file = DiscoveredFile {
        relative_path: "many.ts".to_string(),
        size_bytes: std::fs::metadata(&path).unwrap().len(),
        is_symlink: false,
        is_binary: false,
    };

    let (evidence, truncated) = detect_all_bounded(&file, &root);
    assert!(truncated);
    assert_eq!(evidence.len(), MAX_EVIDENCE_PER_FILE);
    assert!(
        evidence.iter().any(|item| item.rule_id == "secret.detect"),
        "credential evidence was dropped by the cap"
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn per_file_evidence_is_capped() {
    let root = std::env::temp_dir().join(format!("relic-evidence-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("many.ts");
    std::fs::write(&path, "// TODO fix this\n".repeat(200)).unwrap();
    let file = DiscoveredFile {
        relative_path: "many.ts".to_string(),
        size_bytes: std::fs::metadata(&path).unwrap().len(),
        is_symlink: false,
        is_binary: false,
    };

    let (evidence, truncated) = detect_all_bounded(&file, &root);
    assert!(truncated);
    assert_eq!(evidence.len(), MAX_EVIDENCE_PER_FILE);

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn git_detector_is_silent_when_git_is_absent() {
    let root = fixture_root();
    assert!(!root.join(".git").exists());

    assert!(detect_git_activity(&root).is_empty());
    let file = fixture_file("package.json");
    let evidence = detect_all(&file, &root);
    assert!(evidence.iter().all(|item| item.rule_id != "git.activity"));
}

#[test]
fn git_activity_reads_reflog_count_and_last_activity_date() {
    let root = std::env::temp_dir().join(format!("relic-git-{}", uuid::Uuid::new_v4()));
    let log_dir = root.join(".git").join("logs");
    std::fs::create_dir_all(&log_dir).unwrap();
    std::fs::write(root.join(".git").join("HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(
            log_dir.join("HEAD"),
            "0000000000000000000000000000000000000000 1111111111111111111111111111111111111111 RE.LIC Test <test@example.com> 0 +0000\tcommit: first\n\
             1111111111111111111111111111111111111111 2222222222222222222222222222222222222222 RE.LIC Test <test@example.com> 86400 +0000\tcommit: second\n",
        )
        .unwrap();

    let evidence = detect_git_activity(&root);
    assert_eq!(evidence.len(), 2);
    assert_eq!(evidence[0].category, "git");
    assert_eq!(evidence[0].relative_path, ".git");
    assert_eq!(evidence[0].observation, "Git activity count: 2");
    assert_eq!(evidence[1].observation, "Last activity date: 1970-01-02");

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn git_activity_is_silent_for_malformed_or_unmarked_repositories() {
    let root = std::env::temp_dir().join(format!("relic-git-{}", uuid::Uuid::new_v4()));
    let log_dir = root.join(".git").join("logs");
    std::fs::create_dir_all(&log_dir).unwrap();
    std::fs::write(log_dir.join("HEAD"), "not a reflog line\n").unwrap();
    // No `.git/HEAD`: a directory that only happens to be named `.git` is
    // not a repository.
    assert!(detect_git_activity(&root).is_empty());

    std::fs::write(root.join(".git").join("HEAD"), "ref: refs/heads/main\n").unwrap();
    assert!(detect_git_activity(&root).is_empty());

    // Hex-shaped object names with a non-numeric timestamp are malformed.
    std::fs::write(
            log_dir.join("HEAD"),
            "1111111111111111111111111111111111111111 2222222222222222222222222222222222222222 RE.LIC Test <test@example.com> soon +0000\tcommit: bad\n",
        )
        .unwrap();
    assert!(detect_git_activity(&root).is_empty());

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn git_activity_reads_a_bounded_tail_of_an_oversized_reflog() {
    let root = std::env::temp_dir().join(format!("relic-git-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(root.join(".git/logs")).unwrap();
    let log_path = root.join(".git/logs/HEAD");
    std::fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();

    let line = |timestamp: i64| {
        format!(
                "1111111111111111111111111111111111111111 2222222222222222222222222222222222222222 RE.LIC Test <test@example.com> {timestamp} +0000\tcommit: entry\n"
            )
    };
    let mut content = String::new();
    for index in 0..200 {
        content.push_str(&line(index));
    }
    std::fs::write(&log_path, &content).unwrap();

    let tail = read_bounded_tail(&log_path, 256).expect("bounded tail");
    assert!(tail.len() <= 256);
    assert!(tail.starts_with("1111"), "partial first line was dropped");
    assert!(tail.ends_with("commit: entry\n"));

    let evidence = detect_git_activity(&root);
    assert_eq!(evidence[1].observation, "Last activity date: 1970-01-01");

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn git_activity_follows_a_gitdir_pointer_file() {
    let root = std::env::temp_dir().join(format!("relic-git-{}", uuid::Uuid::new_v4()));
    let actual = root.join("actual-git-dir");
    std::fs::create_dir_all(actual.join("logs")).unwrap();
    std::fs::write(actual.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(
            actual.join("logs").join("HEAD"),
            "1111111111111111111111111111111111111111 2222222222222222222222222222222222222222 RE.LIC Test <test@example.com> 86400 +0000\tcommit: one\n",
        )
        .unwrap();
    std::fs::write(root.join(".git"), "gitdir: actual-git-dir\n").unwrap();

    let evidence = detect_git_activity(&root);
    assert_eq!(evidence.len(), 2);
    assert_eq!(evidence[0].observation, "Git activity count: 1");

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn git_pointer_rejects_shares_absolute_and_parent_paths_before_any_io() {
    let root = Path::new("/no/such/relic-root");
    for pointer in [
        "\\\\attacker\\share\\x",
        "//attacker/share/x",
        "C:\\x",
        "C:/x",
        "/abs/git",
        "\\abs\\git",
        "../outside",
        "nested/../../outside",
        "..\\outside",
        "",
    ] {
        assert_eq!(git_pointer_target(root, pointer), None, "{pointer:?}");
    }
    assert_eq!(
        git_pointer_target(root, "modules/sub"),
        Some(root.join("modules/sub"))
    );
}

#[test]
fn git_activity_ignores_a_gitdir_pointer_outside_the_root() {
    let root = std::env::temp_dir().join(format!("relic-git-{}", uuid::Uuid::new_v4()));
    let outside = std::env::temp_dir().join(format!("relic-git-outside-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(root.as_path()).unwrap();
    std::fs::create_dir_all(outside.join("logs")).unwrap();
    std::fs::write(outside.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(
            outside.join("logs").join("HEAD"),
            "1111111111111111111111111111111111111111 2222222222222222222222222222222222222222 RE.LIC Test <test@example.com> 86400 +0000\tcommit: one\n",
        )
        .unwrap();
    std::fs::write(
        root.join(".git"),
        format!("gitdir: {}\n", outside.display()),
    )
    .unwrap();

    assert!(detect_git_activity(&root).is_empty());

    std::fs::remove_dir_all(&root).ok();
    std::fs::remove_dir_all(&outside).ok();
}

#[test]
fn detectors_ignore_paths_that_escape_the_root() {
    let root = fixture_root();
    for relative in [
        "../package.json",
        "C:/Windows/win.ini",
        "src/../../package.json",
    ] {
        let file = DiscoveredFile {
            relative_path: relative.to_string(),
            size_bytes: 64,
            is_symlink: false,
            is_binary: false,
        };
        let evidence = detect_all(&file, &root);
        assert!(
            evidence.iter().all(|item| item.category != "manifest"),
            "escaped path {relative} was read"
        );
    }
}

#[test]
fn toml_inline_table_names_fall_back_to_the_generic_observation() {
    let root = std::env::temp_dir().join(format!("relic-toml-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = { workspace = true }\n",
    )
    .unwrap();
    let file = DiscoveredFile {
        relative_path: "Cargo.toml".to_string(),
        size_bytes: 42,
        is_symlink: false,
        is_binary: false,
    };

    let evidence = detect_all(&file, &root);
    let manifest = evidence_with_rule(&evidence, "manifest.detect");
    assert_eq!(manifest.observation, "Detected Cargo package manifest");

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn all_evidence_is_traceable_relative_and_bounded() {
    let root = fixture_root();
    for relative in [
        "package.json",
        "README.md",
        "src/client.ts",
        "src/client.test.ts",
        ".env.example",
    ] {
        let file = fixture_file(relative);
        let evidence = detect_all(&file, &root);
        assert!(!evidence.is_empty(), "no evidence for {relative}");
        for item in evidence {
            assert!(!item.relative_path.is_empty());
            assert!(!item.relative_path.starts_with('/'));
            assert!(!item.relative_path.contains('\\'));
            assert!(!item.relative_path.contains(":/"));
            assert!(!item.rule_id.is_empty());
            assert!(!item.file_fingerprint.is_empty());
            assert!(item.confidence >= 0.0 && item.confidence <= 1.0);
            assert_eq!(item.redacted, item.rule_id == "secret.detect");
            assert!(!item.observation.contains("unit_test_value"));
            if let (Some(start), Some(end)) = (item.line_start, item.line_end) {
                assert!(start <= end);
            }
        }
    }
}

#[test]
fn detector_rule_ids_match_the_downstream_rules_contract() {
    let root = fixture_root();
    let mut rule_ids = Vec::new();
    for relative in [
        "package.json",
        "README.md",
        "src/client.ts",
        "src/client.test.ts",
        ".env.example",
    ] {
        let file = fixture_file(relative);
        for item in detect_all(&file, &root) {
            rule_ids.push(item.rule_id);
        }
    }

    for expected in [
        "language.detect",
        "manifest.detect",
        "docs.detect",
        "test.detect",
        "entrypoint.detect",
        "marker.detect",
        "secret.detect",
    ] {
        assert!(
            rule_ids.iter().any(|rule| rule.as_str() == expected),
            "missing {expected}"
        );
    }
    assert!(!rule_ids.iter().any(|rule| rule.as_str() == "git.activity"));
}

fn temp_source(relative: &str, content: &str) -> (PathBuf, DiscoveredFile) {
    let root = std::env::temp_dir().join(format!("relic-file-{}", uuid::Uuid::new_v4()));
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, content).unwrap();
    let file = DiscoveredFile {
        relative_path: relative.replace('\\', "/"),
        size_bytes: std::fs::metadata(&path).unwrap().len(),
        is_symlink: false,
        is_binary: false,
    };
    (root, file)
}

#[test]
fn language_detection_covers_non_javascript_stacks() {
    for (relative, expected) in [
        ("src/main.go", "Go"),
        ("src/lib.rs", "Rust"),
        ("src/app.py", "Python"),
        ("src/App.vue", "Vue"),
        ("src/util.c", "C"),
    ] {
        let (root, file) = temp_source(relative, "let value = 1;\n");
        let evidence = detect_all(&file, &root);
        let language = evidence_with_rule(&evidence, "language.detect");
        assert!(
            language
                .observation
                .starts_with(&format!("Detected {expected} ")),
            "{relative}: {}",
            language.observation
        );
        std::fs::remove_dir_all(&root).ok();
    }
}

#[test]
fn extensionless_scripts_are_classified_from_their_interpreter() {
    let (root, file) = temp_source("bin/tool", "#!/usr/bin/env python3\nprint(1)\n");
    let evidence = detect_all(&file, &root);
    let language = evidence_with_rule(&evidence, "language.detect");
    assert_eq!(
        language.observation,
        "Detected Python from interpreter directive"
    );
    assert_eq!(language.confidence, 0.9);
    std::fs::remove_dir_all(&root).ok();

    let (root, file) = temp_source("bin/run", "#!/bin/bash\nset -e\n");
    let evidence = detect_all(&file, &root);
    let language = evidence_with_rule(&evidence, "language.detect");
    assert_eq!(
        language.observation,
        "Detected Shell from interpreter directive"
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn generated_and_data_files_do_not_emit_marker_evidence() {
    for relative in [
        "public/vendor.min.js",
        "package-lock.json",
        "data/config.json",
    ] {
        let (root, file) = temp_source(relative, "// TODO remove this\n");
        let evidence = detect_all(&file, &root);
        assert!(
            evidence.iter().all(|item| item.rule_id != "marker.detect"),
            "{relative} produced marker evidence"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    let (root, file) = temp_source("src/client.ts", "// TODO remove this\n");
    let evidence = detect_all(&file, &root);
    assert!(evidence.iter().any(|item| item.rule_id == "marker.detect"));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn binary_and_asset_files_emit_no_text_evidence() {
    for relative in ["assets/logo.png", "assets/font.woff2"] {
        let (root, mut file) = temp_source(relative, "// TODO not text\n");
        file.is_binary = true;
        let evidence = detect_all(&file, &root);
        assert!(evidence.is_empty(), "{relative} produced {evidence:?}");
        std::fs::remove_dir_all(&root).ok();
    }
}

#[test]
fn well_known_credential_file_names_are_redacted() {
    for relative in ["id_rsa", ".npmrc", "secrets.yaml", "deploy.p12"] {
        let (root, file) = temp_source(relative, "value = unit_test_value\n");
        let evidence = detect_all(&file, &root);
        let secret = evidence_with_rule(&evidence, "secret.detect");
        assert!(secret.redacted, "{relative} was not redacted");
        assert_eq!(
            secret.observation,
            "Potential credential detected [REDACTED]"
        );
        assert!(!secret.observation.contains("unit_test_value"));
        std::fs::remove_dir_all(&root).ok();
    }

    let (root, file) = temp_source("id_rsa.pub", "ssh-rsa AAAA\n");
    let evidence = detect_all(&file, &root);
    assert!(!evidence.iter().any(|item| item.rule_id == "secret.detect"));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn additional_manifest_names_are_recognized_without_reading_content() {
    for (relative, expected) in [
        ("go.mod", "Detected Go module manifest"),
        ("pom.xml", "Detected Maven project manifest"),
        ("Makefile", "Detected Make build manifest"),
    ] {
        let (root, file) = temp_source(relative, "module example\n");
        let evidence = detect_all(&file, &root);
        let manifest = evidence_with_rule(&evidence, "manifest.detect");
        assert_eq!(manifest.observation, expected);
        std::fs::remove_dir_all(&root).ok();
    }
}

fn secret_lines(path: &str, content: &str) -> Vec<(u32, f32)> {
    let (root, file) = temp_source(path, content);
    let evidence = detect_all(&file, &root);
    std::fs::remove_dir_all(&root).ok();
    let debug = format!("{evidence:?}");
    for fragment in [
        "FAKEfake",
        "dockersecret",
        "fake8x7",
        "Pa55w0rd",
        "abcd1234",
    ] {
        assert!(!debug.contains(fragment), "leaked {fragment}");
    }
    evidence
        .iter()
        .filter(|item| item.rule_id == "secret.detect")
        .map(|item| (item.line_start.unwrap_or(0), item.confidence))
        .collect()
}

#[test]
fn ai_provider_and_framework_keys_are_detected() {
    let content = concat!(
        "export const openai = new OpenAI({ apiKey: process.env.OPENAI_API_KEY })\n",
        "const a = 'sk-proj-FAKEfakeFAKEfakeFAKEfakeFAKEfake1234'\n",
        "const b = \"sk-ant-api03-FAKEfakeFAKEfakeFAKEfakeFAKEfake1234\"\n",
        "const d = 'sb_secret_FAKEfakeFAKEfakeFAKEfake'\n",
        "SECRET_KEY = 'django-insecure-fake8x7!k2m'\n",
        "config = {\"client_secret\": \"abcd1234efgh5678\"}\n",
        "const conn = \"Server=db;Database=app;User Id=sa;Password=Pa55w0rdFake;\"\n",
        "MAX_TOKENS = 4096\n",
        "SECRET_KEY = os.getenv(\"SECRET_KEY\")\n",
    );
    let lines = secret_lines("src/keys.ts", content);
    let reported: Vec<u32> = lines.iter().map(|(line, _)| *line).collect();
    assert_eq!(reported, vec![2, 3, 4, 5, 6, 7], "{lines:?}");
    assert!(lines
        .iter()
        .all(|(_, confidence)| *confidence == SECRET_CONFIDENCE));
}

#[test]
fn values_inside_a_rust_test_module_are_marked_as_test_code() {
    let content = concat!(
        "const KEY: &str = \"sk-proj-FAKEfakeFAKEfakeFAKEfakeFAKEfake1234\";\n",
        "#[cfg(test)]\n",
        "mod tests {\n",
        "    const SAMPLE: &str = \"sk-proj-FAKEfakeFAKEfakeFAKEfakeFAKEfake5678\";\n",
        "}\n",
    );
    assert_eq!(
        secret_lines("src/lib.rs", content),
        vec![(1, SECRET_CONFIDENCE), (4, TEST_CODE_CONFIDENCE)]
    );
}

#[test]
fn dockerfile_env_and_arg_assignments_are_detected() {
    let content =
        "FROM node:20\nENV SECRET_KEY=dockersecretvalue123\nARG NPM_TOKEN\nENV PORT=3000\n";
    assert_eq!(
        secret_lines("Dockerfile", content),
        vec![(2, SECRET_CONFIDENCE)]
    );
}

#[test]
fn templates_and_documented_example_keys_are_not_credentials() {
    let template = "STRIPE_SECRET_KEY=sk_test_...\nOPENAI_API_KEY=\nAPI_TOKEN=your_token_here\n";
    assert!(secret_lines(".env.example", template).is_empty());
    assert!(secret_lines("config/.env.sample", template).is_empty());
    assert!(secret_lines(
        "docs/setup.md",
        "Example AWS key format: AKIAIOSFODNN7EXAMPLE\n"
    )
    .is_empty());
    assert!(is_env_file_name(".env.local"));
    assert!(is_env_file_name("prod.env"));
    assert!(!is_env_file_name(".env.example"));
    assert!(!is_env_file_name(".env.template"));
}

#[test]
fn framework_route_files_are_entry_points() {
    for path in [
        "src/main.tsx",
        "src/index.jsx",
        "app/page.tsx",
        "app/dashboard/layout.tsx",
        "src/app/api/chat/route.ts",
        "app/not-found.tsx",
        "pages/index.tsx",
        "pages/api/users.ts",
        "middleware.ts",
        "src/routes/+page.svelte",
        "app/routes/_index.tsx",
        "app/root.tsx",
        "app/_layout.tsx",
        "pyapp/main.py",
        "cmd/server/main.go",
    ] {
        assert!(is_conventional_entrypoint(path), "{path}");
    }
    for path in [
        "src/components/Header.tsx",
        "app/components/Card.tsx",
        "lib/middleware.ts",
    ] {
        assert!(!is_conventional_entrypoint(path), "{path}");
    }
}
