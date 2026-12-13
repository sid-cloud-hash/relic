//! Static risk patterns that deserve a human look.
//!
//! A match here is a review prompt derived from a literal pattern in the
//! analyzed text. It is never a confirmed vulnerability: the scan does not
//! resolve data flow, does not know whether the branch is reachable, and does
//! not consult any advisory database.

use std::collections::BTreeMap;

use crate::detectors::facts::{
    CORS_CREDENTIALS_LABEL, CORS_LABEL, DEBUG_LABEL, DESERIALIZATION_LABEL, EVAL_LABEL,
    PUBLIC_SECRET_LABEL, SHELL_LABEL, SQL_LABEL,
};
use crate::detectors::{is_env_file_name, FactKind, FileFacts, LineHit};
use crate::domain::model::{ClaimType, Evidence, Finding, Severity};

use super::{claim, evidence_row, file_name, parent_dir};

/// One finding per file and pattern, so a file that repeats the same pattern
/// contributes a bounded number of claims.
const MAX_RISK_FINDINGS: usize = 20;

const TLS_ENV_LABEL: &str = "TLS verification disabled by environment flag";
const TLS_LABEL: &str = "TLS certificate verification disabled";
const HTML_LABEL: &str = "Unescaped HTML injection surface";
const HTTP_LABEL: &str = "Unencrypted http:// endpoint";

pub(crate) fn scan(facts: &[FileFacts]) -> (Vec<Evidence>, Vec<Finding>) {
    let mut evidence = Vec::new();
    let mut findings = Vec::new();

    // Tests are excluded: `eval` in a test or a fixture is rarely shipped.
    // Config facts only carry hits from real environment files.
    let mut hits: Vec<(&FileFacts, &'static str, Vec<&LineHit>)> = Vec::new();
    for item in facts.iter().filter(|item| {
        matches!(item.kind, FactKind::Code | FactKind::Config)
            && !item.generated
            && !item.risk_hits.is_empty()
    }) {
        let mut by_label: BTreeMap<&'static str, Vec<&LineHit>> = BTreeMap::new();
        for hit in &item.risk_hits {
            by_label.entry(hit.label).or_default().push(hit);
        }
        hits.extend(
            by_label
                .into_iter()
                .map(|(label, lines)| (item, label, lines)),
        );
    }
    // The cap keeps the most severe patterns, not the first files walked.
    hits.sort_by_key(|(_, label, _)| std::cmp::Reverse(severity_for(label).rank()));

    for (item, label, hits) in hits.into_iter().take(MAX_RISK_FINDINGS) {
        let first = hits[0];
        let row = evidence_row(
            "risk",
            format!(
                "{}:{} matched a static pattern for \"{label}\" ({} occurrence{} in this file).",
                item.relative_path,
                first.line,
                hits.len(),
                if hits.len() == 1 { "" } else { "s" }
            ),
            &item.relative_path,
            Some(first.line),
            0.7,
            "risk.static-pattern",
            &item.fingerprint,
        );
        let id = row.id;
        evidence.push(row);

        let locations = hits
            .iter()
            .take(5)
            .map(|hit| hit.line.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let more = if hits.len() > 5 {
            " (first five shown)"
        } else {
            ""
        };
        findings.extend(claim(
            title_for(label, &item.relative_path),
            format!(
                "{} line{} {}{}: {} Static pattern match; reachability and input trust were not verified.",
                item.relative_path,
                if hits.len() == 1 { "" } else { "s" },
                locations,
                more,
                why_for(label),
            ),
            ClaimType::Hypothesis,
            0.45,
            severity_for(label),
            recommendation_for(label),
            vec![id],
            "finding.risk-pattern",
        ));
    }

    findings.extend(unignored_env_files(facts, &mut evidence));
    (evidence, findings)
}

fn severity_for(label: &str) -> Severity {
    match label {
        PUBLIC_SECRET_LABEL
        | SQL_LABEL
        | SHELL_LABEL
        | DESERIALIZATION_LABEL
        | CORS_CREDENTIALS_LABEL => Severity::High,
        CORS_LABEL | DEBUG_LABEL | TLS_ENV_LABEL | TLS_LABEL | HTML_LABEL | EVAL_LABEL => {
            Severity::Medium
        }
        _ => Severity::Low,
    }
}

fn title_for(label: &str, path: &str) -> String {
    match label {
        SQL_LABEL => format!("Possible SQL injection: query built from strings in {path}"),
        SHELL_LABEL => {
            format!("Possible command injection: shell command built from strings in {path}")
        }
        PUBLIC_SECRET_LABEL => format!("Server-only secret exposed to the browser in {path}"),
        HTML_LABEL => format!("Unescaped HTML rendering in {path}"),
        _ => format!("{label} in {path}"),
    }
}

fn why_for(label: &str) -> &'static str {
    match label {
        PUBLIC_SECRET_LABEL => {
            "a variable named like a server secret (service role, secret or private key) uses a prefix that the bundler copies into browser code, where any visitor can read it."
        }
        SQL_LABEL => {
            "the SQL text is assembled by concatenation, interpolation or formatting, so a value from a request can change the query."
        }
        SHELL_LABEL => {
            "a command runs through the shell or with an interpolated string, so a value from a request can run other commands."
        }
        DESERIALIZATION_LABEL => {
            "pickle, marshal and yaml.load without SafeLoader can run code embedded in the data they read."
        }
        CORS_LABEL => "any website can call this API from a visitor's browser.",
        CORS_CREDENTIALS_LABEL => {
            "any website may call this API and credentials are also allowed in this file, which can expose signed-in users' data."
        }
        DEBUG_LABEL => {
            "debug mode shows stack traces, and in some frameworks an interactive console, to anyone who triggers an error."
        }
        TLS_ENV_LABEL | TLS_LABEL => {
            "certificate checks are off, so traffic can be read or changed in transit."
        }
        HTML_LABEL => {
            "raw HTML is rendered without escaping, so user-supplied content here allows cross-site scripting."
        }
        EVAL_LABEL => "a string is evaluated as code, which runs whatever the string contains.",
        HTTP_LABEL => "traffic to this endpoint is not encrypted.",
        _ => "the line matches a pattern worth a manual review.",
    }
}

fn recommendation_for(label: &str) -> &'static str {
    match label {
        PUBLIC_SECRET_LABEL => {
            "Drop the public prefix, read the key only in server code, and rotate it because a deployed bundle may already contain it."
        }
        SQL_LABEL => {
            "Use parameterized queries or the ORM's query builder instead of building SQL text."
        }
        SHELL_LABEL => {
            "Pass arguments as a list without shell=True (or use execFile/spawn with an argument array) and validate the input."
        }
        DESERIALIZATION_LABEL => {
            "Use JSON or yaml.safe_load, and never unpickle data that came from a request or an upload."
        }
        CORS_LABEL => "List the exact origins that may call the API instead of *.",
        CORS_CREDENTIALS_LABEL => {
            "List the exact origins allowed to send credentials; never combine credentials with * or a reflected origin."
        }
        DEBUG_LABEL => {
            "Read the debug flag from an environment variable that is off unless explicitly enabled."
        }
        TLS_ENV_LABEL | TLS_LABEL => {
            "Confirm the disabled verification is limited to a local development path; production traffic should validate certificates."
        }
        HTML_LABEL => {
            "Check that the value rendered this way is sanitized or cannot contain user input."
        }
        EVAL_LABEL => {
            "Confirm the evaluated string is not built from untrusted input; prefer a non-eval alternative."
        }
        HTTP_LABEL => {
            "Confirm the endpoint is intentional and never carries credentials or user data in transit."
        }
        _ => "Review the matched line and decide whether the pattern is intentional here.",
    }
}

/// A real environment file that no `.gitignore` in its ancestry ignores is one
/// `git add .` away from being committed with its credentials.
fn unignored_env_files(facts: &[FileFacts], evidence: &mut Vec<Evidence>) -> Vec<Finding> {
    let ignore_files: Vec<(&str, &str)> = facts
        .iter()
        .filter_map(|item| {
            let text = item.ignore_text.as_deref()?;
            Some((parent_dir(&item.relative_path), text))
        })
        .collect();
    let mut findings = Vec::new();
    for item in facts.iter().filter(|item| {
        item.kind == FactKind::Config
            && !item.generated
            && is_env_file_name(&file_name(&item.relative_path).to_ascii_lowercase())
    }) {
        let applicable: Vec<(&str, &str)> = ignore_files
            .iter()
            .filter(|(directory, _)| {
                directory.is_empty() || item.relative_path.starts_with(&format!("{directory}/"))
            })
            .copied()
            .collect();
        if is_ignored(&item.relative_path, &applicable) {
            continue;
        }
        let (severity, reason) = if applicable.is_empty() {
            (
                Severity::Medium,
                "No .gitignore was found above it, so `git add .` would commit it.",
            )
        } else {
            (
                Severity::High,
                "No .gitignore rule matches it, so `git add .` would commit it.",
            )
        };
        let row = evidence_row(
            "risk",
            format!(
                "{} is an environment file that no .gitignore rule ignores.",
                item.relative_path
            ),
            &item.relative_path,
            None,
            0.9,
            "risk.env-not-ignored",
            &item.fingerprint,
        );
        let id = row.id;
        evidence.push(row);
        findings.extend(claim(
            format!("Environment file is not ignored by git: {}", item.relative_path),
            format!(
                "{} usually holds API keys and database passwords. {reason} Already-committed files stay in history even after they are ignored.",
                item.relative_path
            ),
            ClaimType::ObservedFact,
            0.8,
            severity,
            "Add .env* (keeping !.env.example) to .gitignore, run `git rm --cached` on the file if it was committed, and rotate any key it held.",
            vec![id],
            "finding.risk-pattern",
        ));
    }
    findings
}

/// Applies `.gitignore` files from the outermost directory inward; within a
/// file the last matching rule wins, as in Git.
/// shortcut: no `[...]` classes and no "parent excluded" short-circuit;
/// upgrade if env files in exotic layouts are misreported.
fn is_ignored(relative_path: &str, ignore_files: &[(&str, &str)]) -> bool {
    let mut ordered = ignore_files.to_vec();
    ordered.sort_by_key(|(directory, _)| directory.len());
    let mut ignored = false;
    for (directory, text) in ordered {
        let local = if directory.is_empty() {
            relative_path
        } else {
            &relative_path[directory.len() + 1..]
        };
        let parts: Vec<&str> = local.split('/').collect();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (negate, pattern) = match line.strip_prefix('!') {
                Some(rest) => (true, rest),
                None => (false, line),
            };
            let directory_only = pattern.ends_with('/');
            let pattern = pattern.trim_end_matches('/');
            let anchored = pattern.contains('/');
            let pattern = pattern.trim_start_matches('/');
            if pattern.is_empty() {
                continue;
            }
            let hit = (1..=parts.len()).any(|end| {
                if directory_only && end == parts.len() {
                    return false;
                }
                if anchored {
                    glob_match(pattern, &parts[..end].join("/"))
                } else {
                    glob_match(pattern, parts[end - 1])
                }
            });
            if hit {
                ignored = !negate;
            }
        }
    }
    ignored
}

fn glob_match(pattern: &str, text: &str) -> bool {
    fn matches(pattern: &[u8], text: &[u8]) -> bool {
        match pattern.split_first() {
            None => text.is_empty(),
            Some((b'*', rest)) => {
                let (crosses_slash, rest) = match rest.split_first() {
                    Some((b'*', tail)) => (true, tail.strip_prefix(b"/").unwrap_or(tail)),
                    _ => (false, rest),
                };
                (0..=text.len())
                    .take_while(|&skip| crosses_slash || !text[..skip].contains(&b'/'))
                    .any(|skip| matches(rest, &text[skip..]))
            }
            Some((b'?', rest)) => {
                text.first().is_some_and(|byte| *byte != b'/') && matches(rest, &text[1..])
            }
            Some((byte, rest)) => text.first() == Some(byte) && matches(rest, &text[1..]),
        }
    }
    matches(pattern.as_bytes(), text.as_bytes())
}

#[cfg(test)]
mod tests;
