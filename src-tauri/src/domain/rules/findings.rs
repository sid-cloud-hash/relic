//! Finding rules: credentials, stack, and dormancy, plus the date math dormancy needs.

use super::*;

/// One finding per file that holds redacted credential evidence. The finding
/// carries only the path, line numbers and the redacted evidence links; the
/// matched value was never captured.
pub(super) fn credential_findings(evidence: &[Evidence]) -> Vec<Finding> {
    let paths_with = |rule: &str| -> BTreeSet<&str> {
        evidence
            .iter()
            .filter(|item| item.rule_id == rule)
            .map(|item| item.relative_path.as_str())
            .collect()
    };
    let tests = paths_with("test.detect");
    let manifests = paths_with("manifest.detect");

    let mut by_file: BTreeMap<&str, Vec<&Evidence>> = BTreeMap::new();
    for item in evidence.iter().filter(|item| {
        item.redacted && (item.rule_id == "secret.detect" || item.category == "secret")
    }) {
        if let Some(path) = safe_relative_path(&item.relative_path) {
            by_file.entry(path).or_default().push(item);
        }
    }

    by_file
        .into_iter()
        .filter_map(|(path, items)| {
            let mut lines: Vec<u32> = items.iter().filter_map(|item| item.line_start).collect();
            lines.sort_unstable();
            lines.dedup();
            let line_items = items.iter().filter(|item| item.line_start.is_some());
            let samples_only = !lines.is_empty()
                && line_items
                    .clone()
                    .all(|item| item.confidence < TEST_KEY_CONFIDENCE_CEILING);
            let test_keys_only = samples_only
                && line_items
                    .clone()
                    .all(|item| item.confidence < TEST_CODE_CONFIDENCE_FLOOR);
            let in_test_code = samples_only && !test_keys_only;
            let documentation_or_test = tests.contains(path)
                || (is_documentation_path(path) && !manifests.contains(path));
            let env_file = path
                .rsplit('/')
                .next()
                .is_some_and(|name| name.to_ascii_lowercase().contains(".env"));
            let severity = if lines.is_empty() && env_file {
                // An environment file whose values all looked like placeholders.
                Severity::Low
            } else if lines.is_empty() {
                // Private keys and credential stores are flagged by file name.
                Severity::High
            } else if documentation_or_test || samples_only {
                Severity::Medium
            } else {
                Severity::High
            };
            let confidence = items
                .iter()
                .map(|item| item.confidence)
                .fold(0.0_f32, f32::max);

            let shown = lines
                .iter()
                .take(10)
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            let (title, mut description) = if lines.is_empty() {
                (
                    format!("Credential file in the project: {path}"),
                    if env_file {
                        format!("{path} is an environment file; no line held a value that looked like a working credential.")
                    } else {
                        format!("{path} is a private key or credential store by its file name.")
                    },
                )
            } else {
                (
                    format!(
                        "Possible hardcoded credential in {path} ({} line{})",
                        lines.len(),
                        if lines.len() == 1 { "" } else { "s" }
                    ),
                    format!(
                        "{path} has credential-shaped values at line{} {shown}{}.",
                        if lines.len() == 1 { "" } else { "s" },
                        if lines.len() > 10 { " (first ten shown)" } else { "" }
                    ),
                )
            };
            if test_keys_only {
                description.push_str(" Only test-mode keys matched; they cannot move money but still belong outside source control.");
            } else if in_test_code {
                description.push_str(" The values are inside test code, so they may be samples; confirm none is a working key.");
            } else if documentation_or_test && !lines.is_empty() {
                description.push_str(" The file is documentation or a test, so the value may be a sample; confirm it is not a working key.");
            }
            description.push_str(" RE.LIC stored only the location and a [REDACTED] marker, never the value.");

            let mut evidence_ids = Vec::new();
            for item in &items {
                push_unique(&mut evidence_ids, item.id);
            }
            Finding::new(
                title,
                description,
                ClaimType::InferredInsight,
                confidence,
                evidence_ids,
                SECRET_RULE,
            )
            .map(|finding| {
                finding.with_guidance(
                    severity,
                    "Rotate the key with the provider, move it to an untracked environment file, and remove it from git history.",
                )
            })
        })
        .collect()
}

pub(super) fn is_documentation_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    let extension = name.rsplit_once('.').map(|(_, extension)| extension);
    lower.starts_with("docs/")
        || name.starts_with("readme")
        || name.starts_with("changelog")
        || matches!(
            extension,
            Some("md" | "mdx" | "rst" | "adoc" | "asciidoc" | "txt" | "org")
        )
}

pub(super) fn stack_finding(evidence: &[Evidence]) -> Option<Finding> {
    let manifests: Vec<&Evidence> = evidence
        .iter()
        .filter(|item| item.rule_id == "manifest.detect" && !item.redacted)
        .collect();
    let languages: Vec<&Evidence> = evidence
        .iter()
        .filter(|item| item.rule_id == "language.detect" && !item.redacted)
        .collect();
    // Framework and storage rows from the analysis pass are folded in here so
    // the report shows one stack summary instead of two.
    let technologies: Vec<&Evidence> = evidence
        .iter()
        .filter(|item| item.rule_id == "architecture.technology" && !item.redacted)
        .collect();
    let has_manifest_and_language = !manifests.is_empty() && !languages.is_empty();
    if !has_manifest_and_language && technologies.is_empty() {
        return None;
    }

    let package_names: BTreeSet<String> = manifests
        .iter()
        .filter_map(|item| manifest_label(item))
        .collect();
    let language_names: BTreeSet<String> = languages
        .iter()
        .filter_map(|item| language_label(item))
        .collect();
    let technology_names: Vec<String> = technologies
        .iter()
        .filter_map(|item| technology_label(item))
        .fold(Vec::new(), |mut names, name| {
            if !names.contains(&name) {
                names.push(name);
            }
            names
        });

    let package_text = if package_names.is_empty() {
        "an unnamed manifest".to_string()
    } else {
        package_names.into_iter().collect::<Vec<_>>().join(", ")
    };
    let language_text = if language_names.is_empty() {
        "unidentified languages".to_string()
    } else {
        language_names.into_iter().collect::<Vec<_>>().join(", ")
    };

    let mut description = if has_manifest_and_language {
        format!(
            "Manifest {package_text} declares the project; observed languages: {language_text}."
        )
    } else {
        String::new()
    };
    if !technology_names.is_empty() {
        if !description.is_empty() {
            description.push(' ');
        }
        description.push_str(&format!(
            "Dependency names indicate: {}. This is inferred from declarations, not confirmed at runtime.",
            technology_names.join(", ")
        ));
    }

    let mut evidence_ids = Vec::new();
    let mut linked: Vec<&Evidence> = Vec::new();
    if has_manifest_and_language {
        linked.extend(manifests.iter().chain(languages.iter()));
    }
    linked.extend(technologies.iter());
    for item in &linked {
        push_unique(&mut evidence_ids, item.id);
    }
    let confidence = linked
        .iter()
        .map(|item| item.confidence)
        .fold(1.0_f32, f32::min);

    Finding::new(
        "Detected technology stack",
        description,
        ClaimType::ObservedFact,
        confidence,
        evidence_ids,
        STACK_RULE,
    )
}

/// `Framework: React (declared as dependency react in package.json).`
pub(super) fn technology_label(item: &Evidence) -> Option<String> {
    let (_, rest) = item.observation.split_once(": ")?;
    let (label, _) = rest.split_once(" (")?;
    safe_text(label)
}

pub(super) fn dormancy_finding(evidence: &[Evidence]) -> Option<Finding> {
    let git_items: Vec<&Evidence> = evidence
        .iter()
        .filter(|item| item.rule_id == "git.activity" && !item.redacted)
        .collect();
    let latest_activity = git_items
        .iter()
        .filter_map(|item| last_activity_days(&item.observation))
        .max();
    let git_stale = latest_activity
        .map(|days| reference_days() - days > DORMANCY_DAYS)
        .unwrap_or(false);

    let markers: Vec<&Evidence> = evidence
        .iter()
        .filter(|item| item.rule_id == "marker.detect" && !item.redacted)
        .collect();
    let marker_dormant = markers.len() >= DORMANCY_MARKER_THRESHOLD;
    if !git_stale && !marker_dormant {
        return None;
    }

    let mut evidence_ids = Vec::new();
    let mut reasons = Vec::new();
    if git_stale {
        for item in &git_items {
            push_unique(&mut evidence_ids, item.id);
        }
        reasons
            .push("The most recent Git activity predates the 180-day dormancy window.".to_string());
    }
    if marker_dormant {
        for item in &markers {
            push_unique(&mut evidence_ids, item.id);
        }
        reasons.push(format!(
            "{} unfinished-work markers were found.",
            markers.len()
        ));
    }

    Finding::new(
        "Signs of dormancy",
        reasons.join(" "),
        ClaimType::InferredInsight,
        0.6,
        evidence_ids,
        DORMANCY_RULE,
    )
}

pub(super) fn last_activity_days(observation: &str) -> Option<i64> {
    observation
        .split_whitespace()
        .filter_map(parse_iso_date_days)
        .max()
}

pub(super) fn parse_iso_date_days(token: &str) -> Option<i64> {
    let token = token.trim_end_matches(['.', ',', ';']);
    let mut parts = token.split('-');
    let year = parts.next()?.parse::<i64>().ok()?;
    let month = parts.next()?.parse::<i64>().ok()?;
    let day = parts.next()?.parse::<i64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(days_from_civil(year, month, day))
}

pub(super) fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_prime = (month + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

pub(super) fn reference_days() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| (duration.as_secs() / 86_400) as i64)
        .unwrap_or(0)
}
