//! Package-manifest detection and the small manifest parsers it relies on.

use super::*;

pub(super) struct ManifestDetector;

impl Detector for ManifestDetector {
    fn detect(&self, context: &DetectorContext<'_>) -> Vec<Evidence> {
        let file = context.file;
        let name = file_name_lower(file);
        if !MANIFEST_NAMES.contains(&name.as_str()) {
            return Vec::new();
        }

        let (observation, confidence): (String, f32) = match name.as_str() {
            "package.json" => match context
                .text()
                .and_then(|text| package_json_string_field(text, "name"))
                .and_then(|value| manifest_label(&value))
            {
                Some(package) => (format!("Detected npm package manifest for {package}"), 1.0),
                None => ("Detected npm package manifest".to_string(), 0.9),
            },
            "cargo.toml" => match context
                .text()
                .and_then(|text| toml_section_name(text, &["package"]))
                .and_then(|value| manifest_label(&value))
            {
                Some(package) => (
                    format!("Detected Cargo package manifest for {package}"),
                    1.0,
                ),
                None => ("Detected Cargo package manifest".to_string(), 0.9),
            },
            "pyproject.toml" => match context
                .text()
                .and_then(|text| toml_section_name(text, &["project", "tool.poetry"]))
                .and_then(|value| manifest_label(&value))
            {
                Some(package) => (
                    format!("Detected Python project manifest for {package}"),
                    1.0,
                ),
                None => ("Detected Python project manifest".to_string(), 0.9),
            },
            "requirements.txt" => {
                let count = context.text().map(requirements_count).unwrap_or(0);
                (
                    format!(
                        "Detected Python requirements manifest with {count} requirement entries"
                    ),
                    1.0,
                )
            }
            "go.mod" => ("Detected Go module manifest".to_string(), 1.0),
            "pom.xml" => ("Detected Maven project manifest".to_string(), 1.0),
            "composer.json" => ("Detected Composer package manifest".to_string(), 1.0),
            "gemfile" => ("Detected Bundler dependency manifest".to_string(), 1.0),
            "cmakelists.txt" => ("Detected CMake build manifest".to_string(), 1.0),
            "makefile" => ("Detected Make build manifest".to_string(), 1.0),
            _ => return Vec::new(),
        };

        vec![make_evidence(
            "manifest",
            observation,
            EvidenceSite::of(file, "manifest.detect"),
            confidence,
        )]
    }
}

pub(crate) fn package_json_string_field(text: &str, field: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim_start();
        let Some(rest) = trimmed.strip_prefix('"') else {
            continue;
        };
        let Some((key, rest)) = rest.split_once('"') else {
            continue;
        };
        if key != field {
            continue;
        }
        let rest = rest.trim_start();
        let Some(rest) = rest.strip_prefix(':') else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(rest) = rest.strip_prefix('"') else {
            continue;
        };
        let value = rest.split('"').next().unwrap_or("");
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    None
}

pub(super) fn toml_section_name(text: &str, sections: &[&str]) -> Option<String> {
    let mut active = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(section) = trimmed
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            active = sections
                .iter()
                .any(|candidate| section.trim().eq_ignore_ascii_case(candidate));
            continue;
        }
        if !active || trimmed.starts_with('#') {
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("name") else {
            continue;
        };
        if !(rest.starts_with(' ') || rest.starts_with('\t') || rest.starts_with('=')) {
            continue;
        }
        let Some(rest) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        let value = rest.trim_start();
        if value.starts_with('{') {
            // An inline table (for example a workspace-inherited name) is not
            // a plain package name.
            return None;
        }
        let value = if let Some(value) = value.strip_prefix('"') {
            value.split('"').next()
        } else if let Some(value) = value.strip_prefix('\'') {
            value.split('\'').next()
        } else {
            value.split_whitespace().next()
        };
        let Some(value) = value else {
            continue;
        };
        let value = value.trim();
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    None
}

pub(super) fn requirements_count(text: &str) -> usize {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .count()
}

pub(super) fn resolve_manifest_target(
    root: &Path,
    base: &str,
    target: &str,
) -> Option<(String, u64)> {
    let target_path = Path::new(target);
    if target_path.is_absolute() {
        return None;
    }

    let mut parts: Vec<String> = base
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(str::to_string)
        .collect();

    for component in target_path.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop()?;
            }
            _ => return None,
        }
    }

    if parts.is_empty() {
        return None;
    }

    let relative = parts.join("/");
    let full_path = root.join(&relative);
    if is_link(&full_path) {
        return None;
    }
    let metadata = fs::metadata(full_path).ok()?;
    if !metadata.is_file() {
        return None;
    }
    Some((relative, metadata.len()))
}

/// Manifest names are repository-controlled. Only a short package-identifier
/// shape is copied into an observation so a crafted name cannot resemble an
/// absolute path, a credential, or a multi-line payload.
pub(super) fn manifest_label(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > MAX_MANIFEST_LABEL_CHARS {
        return None;
    }
    if !value.chars().all(|character| {
        character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | '@' | '/')
    }) {
        return None;
    }
    if value.starts_with('/')
        || value
            .split('/')
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return None;
    }
    Some(value.to_string())
}
