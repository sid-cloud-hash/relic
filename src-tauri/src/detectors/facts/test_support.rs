
use super::*;

pub(crate) fn facts_for(
    relative_path: &str,
    kind: FactKind,
    language: Option<&'static str>,
    physical_lines: u32,
) -> FileFacts {
    FileFacts {
        relative_path: relative_path.to_string(),
        kind,
        language,
        size_bytes: u64::from(physical_lines) * 20,
        physical_lines,
        logical_lines: physical_lines,
        comment_lines: 0,
        decision_points: 0,
        imports: Vec::new(),
        api_declarations: Vec::new(),
        risk_hits: Vec::new(),
        window_hashes: Vec::new(),
        text_truncated: false,
        generated: is_generated_path(relative_path),
        fingerprint: format!("test:{relative_path}"),
        manifest: None,
        manifest_text: None,
        ignore_text: None,
    }
}
