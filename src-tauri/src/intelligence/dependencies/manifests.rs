//! Manifest parsers (npm, Cargo, pip, pyproject, Go, Gemfile) and their line lookups.

use super::*;

pub(super) fn parse_manifest(kind: ManifestKind, text: &str) -> Result<Vec<RawDep>, String> {
    match kind {
        ManifestKind::Npm => parse_json_manifest(
            text,
            &[
                ("dependencies", "runtime"),
                ("devDependencies", "dev"),
                ("peerDependencies", "peer"),
                ("optionalDependencies", "runtime"),
            ],
        ),
        ManifestKind::Composer => {
            parse_json_manifest(text, &[("require", "runtime"), ("require-dev", "dev")])
        }
        ManifestKind::Cargo => parse_cargo(text),
        ManifestKind::PythonRequirements => parse_requirements(text),
        ManifestKind::PyProject => parse_pyproject(text),
        ManifestKind::GoMod => parse_go_mod(text),
        ManifestKind::Gemfile => parse_gemfile(text),
        ManifestKind::NpmLock | ManifestKind::CargoLock => {
            Err("a lockfile is not a manifest".to_string())
        }
    }
}

/// `requirements-dev.txt`, `requirements/test.txt` and similar files declare
/// development tooling even though the format has no scope field.
pub(super) fn development_requirements(
    kind: ManifestKind,
    path: &str,
    mut deps: Vec<RawDep>,
) -> Vec<RawDep> {
    let lower = path.to_ascii_lowercase();
    let development = kind == ManifestKind::PythonRequirements
        && lower
            .split(|character: char| !character.is_ascii_alphanumeric())
            .skip_while(|word| *word != "requirements")
            .any(|word| {
                matches!(
                    word,
                    "dev"
                        | "develop"
                        | "development"
                        | "test"
                        | "tests"
                        | "testing"
                        | "lint"
                        | "docs"
                )
            });
    if development {
        for dep in &mut deps {
            dep.scope = "dev";
        }
    }
    deps
}

pub(super) fn parse_json_manifest(
    text: &str,
    sections: &[(&str, &'static str)],
) -> Result<Vec<RawDep>, String> {
    let value: JsonValue =
        serde_json::from_str(text).map_err(|_| "invalid or truncated JSON".to_string())?;
    let mut deps = Vec::new();
    for (section, scope) in sections {
        let Some(map) = value.get(*section).and_then(JsonValue::as_object) else {
            continue;
        };
        for (name, requirement) in map {
            let version_req = requirement.as_str().unwrap_or("").to_string();
            deps.push(RawDep {
                name: name.clone(),
                version_req,
                scope,
                line: json_section_line(text, section, name),
            });
        }
    }
    Ok(deps)
}

pub(super) fn parse_cargo(text: &str) -> Result<Vec<RawDep>, String> {
    let value: TomlValue = text
        .parse()
        .map_err(|_| "invalid or truncated TOML".to_string())?;
    let mut deps = Vec::new();
    for (section, scope) in [
        ("dependencies", "runtime"),
        ("dev-dependencies", "dev"),
        ("build-dependencies", "build"),
    ] {
        collect_cargo_table(value.get(section), section, scope, text, &mut deps);
    }
    if let Some(workspace) = value
        .get("workspace")
        .and_then(|item| item.get("dependencies"))
    {
        collect_cargo_table(
            Some(workspace),
            "workspace.dependencies",
            "runtime",
            text,
            &mut deps,
        );
    }
    if let Some(targets) = value.get("target").and_then(TomlValue::as_table) {
        for (target, table) in targets {
            let Some(inner) = table.get("dependencies") else {
                continue;
            };
            let section = format!("target.{target}.dependencies");
            collect_cargo_table(Some(inner), &section, "runtime", text, &mut deps);
        }
    }
    Ok(deps)
}

pub(super) fn collect_cargo_table(
    table: Option<&TomlValue>,
    section: &str,
    scope: &'static str,
    text: &str,
    out: &mut Vec<RawDep>,
) {
    let Some(table) = table.and_then(TomlValue::as_table) else {
        return;
    };
    for (name, spec) in table {
        let version_req = match spec {
            TomlValue::String(value) => value.clone(),
            TomlValue::Table(inner) => {
                if let Some(version) = inner.get("version").and_then(TomlValue::as_str) {
                    version.to_string()
                } else if inner.contains_key("path") {
                    "path".to_string()
                } else if inner.contains_key("git") {
                    "git".to_string()
                } else if inner.get("workspace").and_then(TomlValue::as_bool) == Some(true) {
                    "workspace".to_string()
                } else {
                    String::new()
                }
            }
            _ => String::new(),
        };
        let line = toml_section_line(text, section, name).or_else(|| toml_any_line(text, name));
        out.push(RawDep {
            name: name.clone(),
            version_req,
            scope,
            line,
        });
    }
}

pub(super) fn parse_requirements(text: &str) -> Result<Vec<RawDep>, String> {
    let mut deps = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('-') || line.contains("://") || line.contains(" @ ")
        {
            continue;
        }
        let (name, version_req) = split_requirement(line);
        if name.is_empty() {
            continue;
        }
        deps.push(RawDep {
            name,
            version_req,
            scope: "runtime",
            line: Some(index as u32 + 1),
        });
    }
    Ok(deps)
}

pub(super) fn parse_pyproject(text: &str) -> Result<Vec<RawDep>, String> {
    let value: TomlValue = text
        .parse()
        .map_err(|_| "invalid or truncated TOML".to_string())?;
    let mut deps = Vec::new();
    if let Some(items) = value
        .get("project")
        .and_then(|project| project.get("dependencies"))
        .and_then(TomlValue::as_array)
    {
        for item in items {
            let Some(spec) = item.as_str() else { continue };
            let (name, version_req) = split_requirement(spec);
            if name.is_empty() {
                continue;
            }
            let line = toml_any_line(text, &name);
            deps.push(RawDep {
                name,
                version_req,
                scope: "runtime",
                line,
            });
        }
    }
    for (section, scope) in [
        ("tool.poetry.dependencies", "runtime"),
        ("tool.poetry.dev-dependencies", "dev"),
    ] {
        let Some(table) = toml_path(&value, section).and_then(TomlValue::as_table) else {
            continue;
        };
        for (name, spec) in table {
            if name == "python" {
                continue;
            }
            let version_req = spec.as_str().map(str::to_string).unwrap_or_default();
            let line = toml_section_line(text, section, name).or_else(|| toml_any_line(text, name));
            deps.push(RawDep {
                name: name.clone(),
                version_req,
                scope,
                line,
            });
        }
    }
    Ok(deps)
}

pub(super) fn parse_go_mod(text: &str) -> Result<Vec<RawDep>, String> {
    let mut deps = Vec::new();
    let mut in_block = false;
    for (index, raw) in text.lines().enumerate() {
        let line = raw.split("//").next().unwrap_or("").trim();
        if line == "require (" {
            in_block = true;
            continue;
        }
        if in_block && line == ")" {
            in_block = false;
            continue;
        }
        let entry = if in_block {
            line
        } else if let Some(rest) = line.strip_prefix("require ") {
            rest.trim()
        } else {
            continue;
        };
        let mut parts = entry.split_whitespace();
        let Some(name) = parts.next() else { continue };
        let version = parts.next().unwrap_or("");
        if name.is_empty() {
            continue;
        }
        let indirect = raw.contains("// indirect");
        deps.push(RawDep {
            name: name.to_string(),
            version_req: version.to_string(),
            scope: if indirect { "indirect" } else { "runtime" },
            line: Some(index as u32 + 1),
        });
    }
    Ok(deps)
}

pub(super) fn parse_gemfile(text: &str) -> Result<Vec<RawDep>, String> {
    let mut deps = Vec::new();
    let mut groups: Vec<bool> = Vec::new();
    let mut in_dependency = false;
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.ends_with(" do") && line.starts_with("group ") {
            let development = line.contains(":development") || line.contains(":test");
            groups.push(development);
            continue;
        }
        if line == "end" {
            if in_dependency {
                in_dependency = false;
            } else {
                groups.pop();
            }
            continue;
        }
        let Some(rest) = line.strip_prefix("gem ") else {
            continue;
        };
        let Some((name, remainder)) = first_quoted(rest) else {
            continue;
        };
        let version = first_quoted(&remainder)
            .map(|(value, _)| value)
            .unwrap_or_default();
        let development = groups.last().copied().unwrap_or(false);
        deps.push(RawDep {
            name,
            version_req: version,
            scope: if development { "dev" } else { "runtime" },
            line: Some(index as u32 + 1),
        });
        in_dependency = true;
    }
    Ok(deps)
}

pub(super) fn split_requirement(specification: &str) -> (String, String) {
    let trimmed = specification.trim();
    if let Some((name, rest)) = trimmed.split_once(" @ ") {
        return (name.trim().to_string(), format!("@ {}", rest.trim()));
    }
    let name_end = trimmed
        .find(['<', '>', '=', '!', '~', '[', ';', ' '])
        .unwrap_or(trimmed.len());
    let name = trimmed[..name_end].trim().to_string();
    let requirement = trimmed[name_end..].trim().to_string();
    (name, requirement)
}

pub(super) fn first_quoted(line: &str) -> Option<(String, String)> {
    let start = line.find(['"', '\''])?;
    let quote = line.as_bytes()[start] as char;
    let rest = &line[start + 1..];
    let end = rest.find(quote)?;
    Some((rest[..end].to_string(), rest[end + 1..].to_string()))
}

pub(super) fn json_section_line(text: &str, section: &str, name: &str) -> Option<u32> {
    let lines: Vec<&str> = text.lines().collect();
    let header = format!("\"{section}\"");
    let start = lines
        .iter()
        .position(|line| line.trim_start().starts_with(&header))?;
    let base_indent = indent_of(lines[start]);
    let needle = format!("\"{name}\"");
    for (index, line) in lines.iter().enumerate().skip(start + 1) {
        if line.trim().is_empty() {
            continue;
        }
        if indent_of(line) <= base_indent {
            break;
        }
        if line.contains(&needle) {
            return Some(index as u32 + 1);
        }
    }
    None
}

pub(super) fn toml_section_line(text: &str, section: &str, name: &str) -> Option<u32> {
    let header = format!("[{section}]");
    let mut active = false;
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            active = trimmed == header;
            continue;
        }
        if !active || trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let key = trimmed.split('=').next().unwrap_or("").trim();
        if key == name || key == format!("\"{name}\"") {
            return Some(index as u32 + 1);
        }
    }
    None
}

pub(super) fn toml_any_line(text: &str, name: &str) -> Option<u32> {
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        let key = trimmed.split('=').next().unwrap_or("").trim();
        if key == name || key == format!("\"{name}\"") || key == format!("{name}.workspace") {
            return Some(index as u32 + 1);
        }
        if trimmed.starts_with(&format!("\"{name}\"")) || trimmed.starts_with(&format!("'{name}'"))
        {
            return Some(index as u32 + 1);
        }
    }
    None
}

pub(super) fn toml_path<'a>(value: &'a TomlValue, path: &str) -> Option<&'a TomlValue> {
    let mut current = value;
    for segment in path.split('.') {
        current = current.get(segment)?;
    }
    Some(current)
}

pub(super) fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}
