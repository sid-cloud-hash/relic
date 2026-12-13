//! Credential detection. Only redacted observations ever leave this module.

use super::*;

/// File names that are credential-bearing by convention. Preview never reads
/// these because a bounded snippet could still disclose a working secret.
pub(crate) fn is_credential_file_name(relative_path: &str) -> bool {
    let name = relative_path
        .rsplit('/')
        .next()
        .unwrap_or(relative_path)
        .to_lowercase();
    is_secret_key_file_name(&name)
        || name == ".env"
        || name.starts_with(".env.")
        || name.ends_with(".env")
        || name.contains(".env.")
}

pub(super) fn is_secret_key_file_name(name: &str) -> bool {
    name.ends_with(".pem")
        || name.ends_with(".key")
        || name.ends_with(".p12")
        || name.ends_with(".pfx")
        || matches!(
            name,
            "id_rsa"
                | "id_ed25519"
                | "id_ecdsa"
                | ".npmrc"
                | ".pypirc"
                | ".netrc"
                | ".pgpass"
                | ".git-credentials"
                | ".htpasswd"
                | "credentials"
                | "secrets.yaml"
                | "secrets.yml"
                | "service-account.json"
        )
}

/// True when the detector's credential heuristics would flag this line. The
/// preview reader uses it to mask the whole line rather than risk copying a
/// value that another pattern does not happen to match.
pub(crate) fn line_contains_credential(line: &str) -> bool {
    embedded_secret_regex().is_match(line)
        || stripe_test_key_regex().is_match(line)
        || literal_secret_assignment(line)
        || unquoted_secret_assignment(line)
        || connection_string_password(line)
        || secret_assignment_regex().is_match(line)
}

/// Line-level credential confidence. Provider-shaped keys and plausible
/// assignments report [`SECRET_CONFIDENCE`]; a line whose only match is a
/// Stripe test-mode key reports [`TEST_KEY_CONFIDENCE`] so the finding layer
/// can rank it lower. The matched value never leaves this function.
pub(super) fn line_secret_confidence(
    line: &str,
    env_file: bool,
    documentation: bool,
) -> Option<f32> {
    let plausible_match = |regex: &Regex| {
        regex
            .find_iter(line)
            .any(|found| is_plausible_secret_value(found.as_str()))
    };
    if plausible_match(embedded_secret_regex()) {
        return Some(SECRET_CONFIDENCE);
    }
    if plausible_match(stripe_test_key_regex()) {
        return Some(TEST_KEY_CONFIDENCE);
    }
    let assignment = (env_file && env_assignment_is_plausible(line, false))
        || (!env_file && !documentation && env_assignment_is_plausible(line, true))
        || literal_secret_assignment(line)
        || unquoted_secret_assignment(line)
        || connection_string_password(line);
    assignment.then_some(SECRET_CONFIDENCE)
}

/// A real environment file. Templates such as `.env.example` are committed on
/// purpose and are scanned as ordinary text with placeholder filtering.
pub(crate) fn is_env_file_name(name: &str) -> bool {
    let env_shaped = name == ".env"
        || name.starts_with(".env.")
        || name.ends_with(".env")
        || name.contains(".env.");
    env_shaped
        && !name
            .split('.')
            .any(|part| matches!(part, "example" | "sample" | "template" | "dist" | "tpl"))
}

pub(super) struct SecretDetector;

impl Detector for SecretDetector {
    fn detect(&self, context: &DetectorContext<'_>) -> Vec<Evidence> {
        let file = context.file;
        let name = file_name_lower(file);
        let is_key_file = is_secret_key_file_name(&name);
        let is_env_file = is_env_file_name(&name);
        let documentation = context.kind == FileKind::Documentation;

        if is_key_file {
            return vec![secret_evidence(file, None, SECRET_CONFIDENCE)];
        }

        let Some(text) = context.text() else {
            return if is_env_file {
                vec![secret_evidence(file, None, SECRET_CONFIDENCE)]
            } else {
                Vec::new()
            };
        };

        // Generated and minified output repeats machine data and is not a
        // place a developer stores a working credential.
        if !is_env_file && is_generated_text(file) {
            return Vec::new();
        }

        let rust = file.relative_path.ends_with(".rs");
        let mut in_rust_tests = false;
        let mut evidence = Vec::new();
        for (index, line) in text.lines().enumerate() {
            in_rust_tests |= rust && line.trim() == "#[cfg(test)]";
            let Some(mut confidence) = line_secret_confidence(line, is_env_file, documentation)
            else {
                continue;
            };
            if in_rust_tests {
                confidence = confidence.min(TEST_CODE_CONFIDENCE);
            }
            let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            evidence.push(secret_evidence(file, Some(line_number), confidence));
            if evidence.len() >= MAX_EVIDENCE_PER_FILE {
                break;
            }
        }

        if evidence.is_empty() && is_env_file {
            // A .env file is itself a credential-bearing artifact even when no
            // line matches a known pattern.
            evidence.push(secret_evidence(file, None, SECRET_CONFIDENCE));
        }

        evidence
    }
}

pub(super) fn secret_assignment_regex() -> &'static Regex {
    static SECRET: OnceLock<Regex> = OnceLock::new();
    SECRET.get_or_init(|| {
        Regex::new(
            r"^\s*(?:(?:export|ENV|ARG)\s+)?[A-Z0-9_]*(?:KEY|SECRET|TOKEN|PASSWORD)[A-Z0-9_]*\s*=",
        )
        .expect("valid secret assignment regex")
    })
}

/// An `.env` line is only a line-level credential when its value is a
/// plausible literal. The file itself remains credential-bearing even when
/// every value is a placeholder, so the file-level fallback still applies.
///
/// `strict` is used outside environment files, where an uppercase constant is
/// often a limit, a URL or a call (`MAX_TOKENS = 4096`, `os.getenv(...)`).
pub(super) fn env_assignment_is_plausible(line: &str, strict: bool) -> bool {
    if !secret_assignment_regex().is_match(line) {
        return false;
    }
    let Some((_, value)) = line.split_once('=') else {
        return false;
    };
    let raw = value.split('#').next().unwrap_or_default().trim();
    let quoted = raw.len() >= 2
        && (raw.starts_with('"') && raw.ends_with('"')
            || raw.starts_with('\'') && raw.ends_with('\''));
    let value = raw.trim_matches(|character| character == '"' || character == '\'');
    if value.is_empty() || !is_plausible_secret_value(value) {
        return false;
    }
    if !strict {
        return true;
    }
    let lower = value.to_ascii_lowercase();
    value.chars().count() >= 8
        && !value.chars().all(|character| character.is_ascii_digit())
        && !lower.starts_with("http://")
        && !lower.starts_with("https://")
        && !value.starts_with('/')
        && !value.starts_with("./")
        && !matches!(lower.as_str(), "true" | "false" | "null" | "none")
        && (quoted || !value.contains(['(', '[', '{', ' ']))
}

/// High-signal credential shapes that are recognisable without an assignment.
/// Every branch is a synthetic-testable prefix from a public provider format,
/// not a guess at entropy.
pub(super) fn embedded_secret_regex() -> &'static Regex {
    static EMBEDDED: OnceLock<Regex> = OnceLock::new();
    EMBEDDED.get_or_init(|| {
        Regex::new(concat!(
            r"(?:AKIA|ASIA)[0-9A-Z]{16}",
            r"|gh[pousr]_[A-Za-z0-9]{20,}",
            r"|github_pat_[A-Za-z0-9_]{20,}",
            r"|xox[abprse]-[A-Za-z0-9-]{10,}",
            r"|xapp-[A-Za-z0-9-]{10,}",
            r"|(?:sk|rk)_live_[0-9A-Za-z]{16,}",
            r"|sk-ant-api\d\d-[A-Za-z0-9_-]{32,}",
            r"|sk-(?:proj-|svcacct-)?[A-Za-z0-9_-]{32,}",
            r"|sbp_[0-9a-f]{40}",
            r"|sb_secret_[A-Za-z0-9_-]{20,}",
            r"|AIza[0-9A-Za-z_-]{35}",
            r"|GOCSPX-[A-Za-z0-9_-]{20,}",
            r"|SG\.[A-Za-z0-9_-]{16,}\.[A-Za-z0-9_-]{16,}",
            r"|npm_[A-Za-z0-9]{36}",
            r"|eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}",
            r"|-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----",
            r"|(?:AccountKey|SharedAccessKey)=[A-Za-z0-9+/=]{30,}",
            r"|(?i:postgres(?:ql)?|mysql|mongodb(?:\+srv)?|redis|amqp|mssql)://[^:@/\s]*:[^@\s/]+@"
        ))
        .expect("valid embedded secret regex")
    })
}

/// Stripe test-mode keys. Reported separately so they rank below live keys.
pub(super) fn stripe_test_key_regex() -> &'static Regex {
    static TEST_KEY: OnceLock<Regex> = OnceLock::new();
    TEST_KEY.get_or_init(|| {
        Regex::new(r"(?:sk|rk)_test_[0-9A-Za-z]{16,}").expect("valid stripe test key regex")
    })
}

/// `Password=...;` inside an ADO.NET or ODBC style connection string.
pub(super) fn connection_string_password(line: &str) -> bool {
    static PASSWORD: OnceLock<Regex> = OnceLock::new();
    let regex = PASSWORD.get_or_init(|| {
        Regex::new(r#"(?i)(?:^|[;"'\s])(?:password|pwd)\s*=\s*(?P<value>[^;"'\s]+)\s*;"#)
            .expect("valid connection string regex")
    });
    regex.captures_iter(line).any(|captures| {
        captures
            .name("value")
            .is_some_and(|value| is_plausible_secret_value(value.as_str()))
    })
}

/// A quoted literal assigned to a credential-like name. The value itself is
/// never captured into evidence; it only decides whether the line is reported.
/// The name may itself be quoted, as in a JSON object or a Python dict.
pub(super) fn literal_secret_assignment(line: &str) -> bool {
    static ASSIGNMENT: OnceLock<Regex> = OnceLock::new();
    let regex = ASSIGNMENT.get_or_init(|| {
        Regex::new(concat!(
            r#"(?i)(?:api[_-]?key|secret|token|password|passwd|pwd|access[_-]?key"#,
            r#"|client[_-]?secret|private[_-]?key)(?:[_-]?(?:key|base))?["']?\s*[:=]\s*"#,
            r#"(?P<value>"[^"\r\n]{8,}"|'[^'\r\n]{8,}')"#
        ))
        .expect("valid literal secret regex")
    });
    regex.captures_iter(line).any(|captures| {
        captures.name("value").is_some_and(|value| {
            is_plausible_secret_value(
                value
                    .as_str()
                    .trim_matches(|character| character == '"' || character == '\''),
            )
        })
    })
}

/// Unquoted YAML/TOML/`.ini` style assignments, such as `db_password: hunter2`.
/// Quoted values are handled by the literal matcher, which filters placeholders
/// more precisely.
pub(super) fn unquoted_secret_assignment(line: &str) -> bool {
    static ASSIGNMENT: OnceLock<Regex> = OnceLock::new();
    let regex = ASSIGNMENT.get_or_init(|| {
        Regex::new(concat!(
            r#"(?i)^\s*(?:export\s+)?(?:[a-z0-9]+[_-])*(?:api[_-]?key|access[_-]?key"#,
            r#"|secret|token|password|passwd|pwd|client[_-]?secret|private[_-]?key)\s*[:=]\s*(?P<value>[^\s#'"]+)"#
        ))
        .expect("valid unquoted secret regex")
    });
    let Some(captures) = regex.captures(line) else {
        return false;
    };
    captures
        .name("value")
        .map(|value| is_plausible_secret_value(value.as_str().trim_end_matches([',', ';'])))
        .unwrap_or(false)
}

/// Rejects interpolation, documentation placeholders, and trivial values so a
/// template does not become an endless false positive. This is a noise filter,
/// not the redaction boundary: the matched value never leaves this function.
pub(super) fn is_plausible_secret_value(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    const PLACEHOLDERS: &[&str] = &[
        "${",
        "{{",
        "<",
        "process.env",
        "os.environ",
        "changeme",
        "placeholder",
        "your_",
        "your-",
        "example",
        "dummy",
        "xxxx",
        "redacted",
        "****",
        "...",
        "replace_me",
        "replace-me",
    ];
    if PLACEHOLDERS.iter().any(|marker| lower.contains(marker)) {
        return false;
    }
    if matches!(value.chars().next(), Some('$' | '%' | '!' | '{')) {
        return false;
    }
    value.chars().count() >= 12
        || value.chars().any(|character| character.is_ascii_digit())
        || value
            .chars()
            .any(|character| !character.is_ascii_alphanumeric())
}
