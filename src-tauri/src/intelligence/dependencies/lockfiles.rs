//! Lockfile parsing and resolution of declared requirements to locked versions.

use super::*;

pub(super) fn collect_resolutions(
    facts: &[FileFacts],
    evidence: &mut Vec<Evidence>,
) -> HashMap<(String, String), String> {
    let mut resolutions = HashMap::new();
    for item in facts.iter().filter(|item| !item.generated) {
        let Some(kind) = item.manifest else { continue };
        if !kind.is_lockfile() {
            continue;
        }
        let Some(text) = &item.manifest_text else {
            continue;
        };
        let Ok(entries) = parse_lockfile(kind, text) else {
            continue;
        };
        if entries.is_empty() {
            continue;
        }
        let ecosystem = kind.ecosystem().to_string();
        for entry in &entries {
            resolutions
                .entry((ecosystem.clone(), entry.name.clone()))
                .or_insert_with(|| entry.version.clone());
        }
        evidence.push(evidence_row(
            "dependency-inventory",
            format!(
                "Lockfile {} resolves {} package versions; {} resolved packages are listed.",
                file_name(&item.relative_path),
                entries.len(),
                ecosystem
            ),
            &item.relative_path,
            None,
            1.0,
            "dependency.lockfile",
            &item.fingerprint,
        ));
    }
    resolutions
}

pub(super) fn parse_lockfile(kind: ManifestKind, text: &str) -> Result<Vec<LockEntry>, String> {
    match kind {
        ManifestKind::NpmLock => {
            let value: JsonValue = serde_json::from_str(text)
                .map_err(|_| "invalid or truncated lockfile".to_string())?;
            let mut entries = Vec::new();
            if let Some(packages) = value.get("packages").and_then(JsonValue::as_object) {
                for (key, meta) in packages {
                    if key.is_empty() {
                        continue;
                    }
                    let Some(name) = npm_package_name(key) else {
                        continue;
                    };
                    let Some(version) = meta.get("version").and_then(JsonValue::as_str) else {
                        continue;
                    };
                    if entries.len() >= MAX_LOCK_ENTRIES_PER_FILE {
                        break;
                    }
                    entries.push(LockEntry {
                        name,
                        version: version.to_string(),
                    });
                }
            } else if let Some(dependencies) =
                value.get("dependencies").and_then(JsonValue::as_object)
            {
                for (name, meta) in dependencies {
                    let Some(version) = meta.get("version").and_then(JsonValue::as_str) else {
                        continue;
                    };
                    if entries.len() >= MAX_LOCK_ENTRIES_PER_FILE {
                        break;
                    }
                    entries.push(LockEntry {
                        name: name.clone(),
                        version: version.to_string(),
                    });
                }
            }
            Ok(entries)
        }
        ManifestKind::CargoLock => {
            let value: TomlValue = text
                .parse()
                .map_err(|_| "invalid or truncated lockfile".to_string())?;
            let mut entries = Vec::new();
            let Some(packages) = value.get("package").and_then(TomlValue::as_array) else {
                return Ok(entries);
            };
            for package in packages {
                let Some(name) = package.get("name").and_then(TomlValue::as_str) else {
                    continue;
                };
                let Some(version) = package.get("version").and_then(TomlValue::as_str) else {
                    continue;
                };
                if entries.len() >= MAX_LOCK_ENTRIES_PER_FILE {
                    break;
                }
                entries.push(LockEntry {
                    name: name.to_string(),
                    version: version.to_string(),
                });
            }
            Ok(entries)
        }
        _ => Ok(Vec::new()),
    }
}

pub(super) fn npm_package_name(key: &str) -> Option<String> {
    let trimmed = key.trim_end_matches('/');
    let tail = trimmed.rsplit("node_modules/").next()?;
    if tail.is_empty() {
        return None;
    }
    Some(tail.to_string())
}

pub(super) fn lockfile_path(facts: &[FileFacts], ecosystem: &str) -> Option<String> {
    facts
        .iter()
        .find(|item| {
            item.manifest
                .is_some_and(|kind| kind.is_lockfile() && kind.ecosystem() == ecosystem)
        })
        .map(|item| item.relative_path.clone())
}
