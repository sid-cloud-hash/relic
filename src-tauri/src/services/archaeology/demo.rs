//! The built-in demo artifact's evidence.

use super::*;

pub(super) fn demo_evidence() -> Vec<Evidence> {
    let mut items = vec![
        demo_evidence_item(
            "manifest",
            "Detected npm package manifest for demo-notes-cli",
            "demo/package.json",
            None,
            1.0,
            false,
            "manifest.detect",
        ),
        demo_evidence_item(
            "language",
            "Detected TypeScript from file extension .ts",
            "demo/src/notes.ts",
            None,
            1.0,
            false,
            "language.detect",
        ),
        demo_evidence_item(
            "entrypoint",
            "Conventional entry point: demo/src/notes.ts",
            "demo/src/notes.ts",
            None,
            1.0,
            false,
            "entrypoint.detect",
        ),
        demo_evidence_item(
            "test",
            "Test file detected",
            "demo/src/notes.test.ts",
            None,
            0.9,
            false,
            "test.detect",
        ),
        demo_evidence_item(
            "docs",
            "README documentation detected",
            "demo/README.md",
            None,
            1.0,
            false,
            "docs.detect",
        ),
        demo_evidence_item(
            "secret",
            REDACTED_SECRET_OBSERVATION,
            "demo/.env.example",
            Some(1),
            0.9,
            true,
            "secret.detect",
        ),
        demo_evidence_item(
            "git",
            "Git activity count: 4",
            "demo/.git",
            None,
            1.0,
            false,
            "git.activity",
        ),
        demo_evidence_item(
            "git",
            "Last activity date: 2023-02-10",
            "demo/.git",
            None,
            1.0,
            false,
            "git.activity",
        ),
    ];

    for line in 3..=7 {
        items.push(demo_evidence_item(
            "marker",
            "TODO marker found",
            "demo/src/notes.ts",
            Some(line),
            1.0,
            false,
            "marker.detect",
        ));
    }

    items
}

#[allow(clippy::too_many_arguments)]
pub(super) fn demo_evidence_item(
    category: &str,
    observation: &str,
    relative_path: &str,
    line: Option<u32>,
    confidence: f32,
    redacted: bool,
    rule_id: &str,
) -> Evidence {
    Evidence {
        id: Uuid::new_v4(),
        category: category.to_string(),
        observation: observation.to_string(),
        relative_path: relative_path.to_string(),
        line_start: line,
        line_end: line,
        file_fingerprint: format!("demo:{relative_path}"),
        confidence,
        redacted,
        rule_id: rule_id.to_string(),
    }
}
