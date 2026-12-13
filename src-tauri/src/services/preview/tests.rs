
use super::*;
use std::fs;
use std::path::PathBuf;

fn artifact_for(path: &str, size: u64) -> Artifact {
    let mut artifact = Artifact::for_test_with_redacted_secret();
    artifact.demo = false;
    artifact.evidence = vec![Evidence {
        id: Uuid::new_v4(),
        category: "manifest".to_string(),
        observation: "Manifest observed".to_string(),
        relative_path: path.to_string(),
        line_start: Some(3),
        line_end: Some(3),
        file_fingerprint: fingerprint_for(path, size),
        confidence: 0.9,
        redacted: false,
        rule_id: "manifest.detect".to_string(),
    }];
    artifact
}

fn temp_root() -> PathBuf {
    let root = std::env::temp_dir().join(format!("relic-preview-{}", Uuid::new_v4()));
    fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn returns_a_bounded_window_and_masks_credentials() {
    let root = temp_root();
    let body = "line 1\nline 2\nline 3\napi_key = \"abcdefghijklmnop\"\nline 5\n";
    fs::write(root.join("package.json"), body).unwrap();
    let artifact = artifact_for("package.json", body.len() as u64);

    let preview = read_preview(&root, &artifact, artifact.evidence[0].id).unwrap();
    assert_eq!(preview.line_start, 1);
    assert_eq!(preview.masked_lines, 1);
    assert!(preview
        .lines
        .iter()
        .any(|line| line.text == "[REDACTED LINE]"));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn refuses_credential_bearing_files_and_changed_files() {
    let root = temp_root();
    let body = "SECRET=abcdefghijklmnop\n";
    fs::write(root.join(".env"), body).unwrap();
    let mut artifact = artifact_for(".env", body.len() as u64);
    let error = read_preview(&root, &artifact, artifact.evidence[0].id).unwrap_err();
    assert_eq!(error.code, "PreviewWithheld");

    artifact.evidence[0].relative_path = "package.json".to_string();
    fs::write(root.join("package.json"), "changed content\n").unwrap();
    artifact.evidence[0].file_fingerprint = "0000000000000000".to_string();
    let error = read_preview(&root, &artifact, artifact.evidence[0].id).unwrap_err();
    assert_eq!(error.code, "PreviewChanged");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn withholds_a_file_when_any_evidence_in_it_is_a_credential() {
    let root = temp_root();
    let body = "line 1\nline 2\nline 3\nline 4\n";
    fs::write(root.join("config.js"), body).unwrap();
    let mut artifact = artifact_for("config.js", body.len() as u64);
    let mut secret = artifact.evidence[0].clone();
    secret.id = Uuid::new_v4();
    secret.category = "secret".to_string();
    secret.redacted = true;
    artifact.evidence.push(secret);

    let error = read_preview(&root, &artifact, artifact.evidence[0].id).unwrap_err();
    assert_eq!(error.code, "PreviewWithheld");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn masks_private_key_bodies_and_quoted_secret_keys() {
    let root = temp_root();
    let body = "-----BEGIN OPENSSH PRIVATE KEY-----\n\
                    b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQ\n\
                    QyNTUxOQAAACBmYWtla2V5Ym9keWZvcnRlc3RzMDAw\n\
                    -----END OPENSSH PRIVATE KEY-----\n\
                    {\"password\": \"hunter2value\"}\n\
                    Server=db;User Id=app;Password=Sup3rS3cret;\n\
                    const visible = 1;\n";
    fs::write(root.join("notes.txt"), body).unwrap();
    let mut artifact = artifact_for("notes.txt", body.len() as u64);
    // The window opens inside the key body.
    artifact.evidence[0].line_start = Some(5);
    artifact.evidence[0].line_end = Some(5);

    let preview = read_preview(&root, &artifact, artifact.evidence[0].id).unwrap();
    for line in &preview.lines {
        for leak in [
            "b3Blbn",
            "QyNTUx",
            "hunter2value",
            "Sup3rS3cret",
            "PRIVATE KEY",
        ] {
            assert!(!line.text.contains(leak), "{} leaks {leak}", line.text);
        }
    }
    assert_eq!(preview.masked_lines, 5);
    assert_eq!(preview.line_start, 2);
    assert!(preview
        .lines
        .iter()
        .any(|line| line.text == "const visible = 1;"));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn rejects_parent_traversal_and_absolute_relative_paths() {
    let root = temp_root();
    let artifact = artifact_for("../outside.txt", 1);
    let error = read_preview(&root, &artifact, artifact.evidence[0].id).unwrap_err();
    assert_eq!(error.code, "PreviewUnavailable");
    let _ = fs::remove_dir_all(root);
}
