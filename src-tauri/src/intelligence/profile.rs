//! Aggregate measurements for the architecture and testing sections.

use std::collections::{BTreeMap, BTreeSet};

use crate::detectors::{FactKind, FileFacts};
use crate::domain::model::ProjectProfile;

/// Entry points that are either conventional file names or targets declared by
/// a package.json `main`/`module` field and present in the measured file set.
pub(crate) fn entry_point_paths(facts: &[FileFacts]) -> BTreeSet<String> {
    let measured: BTreeSet<&str> = facts
        .iter()
        .filter(|item| !item.generated)
        .map(|item| item.relative_path.as_str())
        .collect();
    let mut paths: BTreeSet<String> = facts
        .iter()
        .filter(|item| !item.generated && item.is_entry_point())
        .map(|item| item.relative_path.clone())
        .collect();

    for item in facts
        .iter()
        .filter(|item| !item.generated && item.kind == FactKind::Manifest)
    {
        let Some(name) = item.relative_path.rsplit('/').next() else {
            continue;
        };
        if !name.eq_ignore_ascii_case("package.json") {
            continue;
        }
        let Some(text) = item.manifest_text.as_deref() else {
            continue;
        };
        let base = item
            .relative_path
            .rsplit_once('/')
            .map(|(parent, _)| parent)
            .unwrap_or("");
        for field in ["main", "module"] {
            let Some(target) = crate::detectors::package_json_string_field(text, field) else {
                continue;
            };
            let target = target.trim().trim_start_matches("./");
            if target.is_empty() {
                continue;
            }
            let resolved = if base.is_empty() {
                target.to_string()
            } else {
                format!("{base}/{target}")
            };
            if measured.contains(resolved.as_str()) {
                paths.insert(resolved);
            }
        }
    }

    paths
}

pub(crate) fn build(facts: &[FileFacts]) -> Option<ProjectProfile> {
    if facts.is_empty() {
        return None;
    }

    let measured = || facts.iter().filter(|item| !item.generated);
    let mut languages: BTreeMap<&'static str, u32> = BTreeMap::new();
    let mut code_files = 0u32;
    let mut test_files = 0u32;
    let mut documentation_files = 0u32;
    let mut config_files = 0u32;
    let mut manifest_files = 0u32;
    let mut total_lines = 0u32;
    let mut measured_code_files = 0u32;
    let mut truncated_files = 0u32;
    let mut generated_files = 0u32;

    for item in facts {
        if item.generated {
            generated_files += 1;
        }
    }

    for item in measured() {
        match item.kind {
            FactKind::Code => {
                code_files += 1;
                total_lines = total_lines.saturating_add(item.physical_lines);
                if item.physical_lines > 0 {
                    measured_code_files += 1;
                }
                if item.text_truncated {
                    truncated_files += 1;
                }
            }
            FactKind::Test => {
                test_files += 1;
                total_lines = total_lines.saturating_add(item.physical_lines);
                if item.physical_lines > 0 {
                    measured_code_files += 1;
                }
                if item.text_truncated {
                    truncated_files += 1;
                }
            }
            FactKind::Documentation => documentation_files += 1,
            FactKind::Config => config_files += 1,
            FactKind::Manifest => manifest_files += 1,
            FactKind::Lockfile | FactKind::Other => {}
        }
        if matches!(item.kind, FactKind::Code | FactKind::Test) {
            if let Some(language) = item.language {
                *languages.entry(language).or_insert(0) += 1;
            }
        }
    }

    let primary_language = languages
        .iter()
        .fold(("".to_string(), 0u32), |best, (name, count)| {
            if *count > best.1 {
                ((*name).to_string(), *count)
            } else {
                best
            }
        })
        .0;

    let test_total = code_files + test_files;
    let test_ratio = if test_total == 0 {
        0.0
    } else {
        test_files as f32 / test_total as f32
    };

    Some(ProjectProfile {
        primary_language,
        languages: languages.len() as u32,
        code_files,
        test_files,
        documentation_files,
        config_files,
        manifest_files,
        entry_points: entry_point_paths(facts).len() as u32,
        total_lines,
        measured_code_files,
        truncated_files,
        test_ratio,
        generated_files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detectors::facts::test_support::facts_for;

    #[test]
    fn profile_counts_only_measured_files() {
        let facts = vec![
            facts_for("src/a.ts", FactKind::Code, Some("TypeScript"), 120),
            facts_for("src/a.test.ts", FactKind::Test, Some("TypeScript"), 80),
            facts_for("README.md", FactKind::Documentation, None, 20),
            facts_for(
                "node_modules/x/index.js",
                FactKind::Code,
                Some("JavaScript"),
                90,
            ),
        ];
        let profile = build(&facts).expect("profile");
        assert_eq!(profile.code_files, 1);
        assert_eq!(profile.test_files, 1);
        assert_eq!(profile.generated_files, 1);
        assert_eq!(profile.total_lines, 200);
        assert_eq!(profile.primary_language, "TypeScript");
        assert!((profile.test_ratio - 0.5).abs() < f32::EPSILON);
    }

    #[test]
    fn package_json_main_counts_as_an_entry_point() {
        let mut manifest = facts_for("package.json", FactKind::Manifest, None, 20);
        manifest.manifest_text = Some("{\n  \"main\": \"src/client.ts\"\n}\n".to_string());
        let facts = vec![
            manifest,
            facts_for("src/client.ts", FactKind::Code, Some("TypeScript"), 40),
            facts_for("src/other.ts", FactKind::Code, Some("TypeScript"), 30),
        ];

        let profile = build(&facts).expect("profile");

        assert_eq!(profile.entry_points, 1);
        assert_eq!(
            entry_point_paths(&facts).into_iter().collect::<Vec<_>>(),
            vec!["src/client.ts".to_string()]
        );
    }

    #[test]
    fn a_manifest_target_that_was_not_scanned_is_not_counted() {
        let mut manifest = facts_for("package.json", FactKind::Manifest, None, 20);
        manifest.manifest_text = Some("{\n  \"main\": \"build/out.js\"\n}\n".to_string());
        let facts = vec![
            manifest,
            facts_for("src/client.ts", FactKind::Code, Some("TypeScript"), 40),
        ];

        let profile = build(&facts).expect("profile");

        assert_eq!(profile.entry_points, 0);
    }
}
