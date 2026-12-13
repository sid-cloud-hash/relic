//! Risky-code patterns and the labels reported for them.

use super::*;

pub(crate) const PUBLIC_SECRET_LABEL: &str = "Server secret exposed to the browser";

pub(crate) const SQL_LABEL: &str = "SQL query built from strings";

pub(crate) const SHELL_LABEL: &str = "Shell command built from strings";

pub(crate) const DESERIALIZATION_LABEL: &str = "Unsafe deserialization";

pub(crate) const CORS_LABEL: &str = "CORS allows any origin";

pub(crate) const CORS_CREDENTIALS_LABEL: &str = "CORS allows any origin with credentials";

pub(crate) const DEBUG_LABEL: &str = "Debug mode enabled";

pub(crate) const EVAL_LABEL: &str = "Dynamic code evaluation";

#[derive(Clone, Copy)]
pub(super) enum RiskPattern {
    PublicEnvName,
    PublicEnvAssignment,
    Sql,
    SafeSqlTag,
    ShellCall,
    ShellString,
    LiteralSystemCall,
    Deserialization,
    Cors,
    CorsCredentials,
    Debug,
    Eval,
    PythonRoute,
    NextRouteHandler,
}

pub(super) fn risk_regex(pattern: RiskPattern) -> &'static Regex {
    use std::sync::OnceLock;
    static SLOTS: [OnceLock<Regex>; 14] = [const { OnceLock::new() }; 14];
    let source = match pattern {
        // A bare `PUBLIC_` (SvelteKit) only counts behind an env accessor, so
        // constants such as `PUBLIC_SECRET_LABEL` do not match.
        RiskPattern::PublicEnvName => concat!(
            r"\b(?:NEXT_PUBLIC_|VITE_|REACT_APP_|EXPO_PUBLIC_)[A-Z0-9_]*(?:SERVICE_ROLE|SECRET|PRIVATE)",
            r"|\benv\W{1,3}PUBLIC_[A-Z0-9_]*(?:SERVICE_ROLE|SECRET|PRIVATE)"
        ),
        RiskPattern::PublicEnvAssignment => {
            r"^\s*(?:export\s+)?(?:NEXT_PUBLIC_|VITE_|REACT_APP_|EXPO_PUBLIC_|PUBLIC_)[A-Z0-9_]*(?:SERVICE_ROLE|SECRET|PRIVATE)[A-Z0-9_]*\s*="
        }
        RiskPattern::Sql => concat!(
            r"(?i)(?:\b(?:select\b[^;\n]*\bfrom|insert\s+into|update\s+[\w.`]+\s+set|delete\s+from)\b",
            r#"[^;\n]*(?:["'`]\s*\+|\$\{|["']\s*%\s*[\w(]|\{[a-z_][\w.]*\}|["']\s*\.\s*format\()"#,
            r#"|\.(?:execute|executemany|query|raw)\(\s*f["'])"#
        ),
        RiskPattern::SafeSqlTag => r"(?i)(?:\bsql|queryRaw|executeRaw)`",
        RiskPattern::ShellCall => r"\bshell\s*=\s*True\b|\bos\.(?:system|popen)\s*\(",
        RiskPattern::ShellString => concat!(
            r"\bexec(?:Sync)?\s*\(\s*`[^`]*\$\{",
            r#"|\bexec(?:Sync)?\s*\(\s*["'][^"']*["']\s*\+"#
        ),
        RiskPattern::LiteralSystemCall => {
            r#"\bos\.(?:system|popen)\s*\(\s*(?:"[^"{}]*"|'[^'{}]*')\s*\)"#
        }
        RiskPattern::Deserialization => {
            r"\bpickle\.loads?\s*\(|\bmarshal\.loads?\s*\(|\byaml\.load\s*\("
        }
        RiskPattern::Cors => concat!(
            r#"allow_origins\s*=\s*\[\s*["']\*"#,
            r#"|Access-Control-Allow-Origin["']?\s*[:,]\s*["']\*"#,
            r#"|\borigin\s*:\s*["']\*"#
        ),
        RiskPattern::CorsCredentials => concat!(
            r"\ballow_credentials\s*=\s*True\b|\bcredentials\s*:\s*true\b",
            r#"|Access-Control-Allow-Credentials["']?\s*[:,]\s*["']true"#
        ),
        RiskPattern::Debug => r"^\s*DEBUG\s*=\s*True\b|\.run\([^)]*\bdebug\s*=\s*True\b",
        RiskPattern::Eval => r"(?:^|[^\w.$])(?:eval|exec)\s*\(|\bnew\s+Function\s*\(",
        RiskPattern::PythonRoute => {
            r"^@\w+\.(?:get|post|put|patch|delete|head|options|route|api_route)\("
        }
        RiskPattern::NextRouteHandler => {
            r"^export\s+(?:async\s+function\s+|function\s+|const\s+)(?:GET|POST|PUT|PATCH|DELETE|HEAD|OPTIONS)\b"
        }
    };
    SLOTS[pattern as usize].get_or_init(|| Regex::new(source).expect("static risk regex"))
}

/// Splits a line into its code part (trailing comment removed, strings kept)
/// and a masked copy where string contents are blanked. Patterns that must
/// not fire on prose, such as `eval(`, run on the masked copy. This is a
/// single-line lexer: a string that spans lines is not tracked.
pub(super) fn split_code(line: &str, style: CommentStyle) -> (String, String) {
    let mut code = String::with_capacity(line.len());
    let mut masked = String::with_capacity(line.len());
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut chars = line.chars().peekable();
    while let Some(character) = chars.next() {
        if let Some(open) = quote {
            code.push(character);
            if escaped {
                escaped = false;
                masked.push(' ');
            } else if character == '\\' {
                escaped = true;
                masked.push(' ');
            } else if character == open {
                quote = None;
                masked.push(character);
            } else {
                masked.push(' ');
            }
            continue;
        }
        let comment = match style {
            CommentStyle::Slash => character == '/' && chars.peek() == Some(&'/'),
            CommentStyle::Hash => character == '#',
            _ => false,
        };
        if comment {
            break;
        }
        if matches!(character, '"' | '\'' | '`') {
            quote = Some(character);
        }
        code.push(character);
        masked.push(character);
    }
    (code, masked)
}

/// Conservative static risk patterns. A match is a review prompt, never a
/// confirmed vulnerability. `code` has trailing comments removed; `masked`
/// additionally blanks string contents.
pub(super) fn risk_label(code: &str, masked: &str) -> Option<&'static str> {
    if risk_regex(RiskPattern::PublicEnvName).is_match(code) {
        return Some(PUBLIC_SECRET_LABEL);
    }
    if risk_regex(RiskPattern::Sql).is_match(code)
        && !risk_regex(RiskPattern::SafeSqlTag).is_match(code)
    {
        return Some(SQL_LABEL);
    }
    // `shell=True` must be code, not prose inside a string; the template
    // forms need the string contents to see the interpolation.
    if (risk_regex(RiskPattern::ShellCall).is_match(masked)
        && !risk_regex(RiskPattern::LiteralSystemCall).is_match(code))
        || risk_regex(RiskPattern::ShellString).is_match(code)
    {
        return Some(SHELL_LABEL);
    }
    if risk_regex(RiskPattern::Deserialization).is_match(masked)
        && !code.contains("SafeLoader")
        && !code.contains("CSafeLoader")
    {
        return Some(DESERIALIZATION_LABEL);
    }
    if risk_regex(RiskPattern::Cors).is_match(code) {
        return Some(CORS_LABEL);
    }
    if code.contains("NODE_TLS_REJECT_UNAUTHORIZED") {
        return Some("TLS verification disabled by environment flag");
    }
    if code.contains("rejectUnauthorized: false")
        || code.contains("rejectUnauthorized:false")
        || code.contains("verify=False")
        || code.contains("verify = False")
    {
        return Some("TLS certificate verification disabled");
    }
    if risk_regex(RiskPattern::Debug).is_match(code) {
        return Some(DEBUG_LABEL);
    }
    if code.contains("dangerouslySetInnerHTML") {
        return Some("Unescaped HTML injection surface");
    }
    if risk_regex(RiskPattern::Eval).is_match(masked) {
        return Some(EVAL_LABEL);
    }
    if has_insecure_url(code) {
        return Some("Unencrypted http:// endpoint");
    }
    None
}

pub(super) fn has_insecure_url(line: &str) -> bool {
    let Some(start) = line.find("http://") else {
        return false;
    };
    let rest = &line[start + "http://".len()..];
    let host: String = rest
        .chars()
        .take_while(|character| {
            !matches!(character, '/' | '"' | '\'' | ' ' | ')' | ']' | ',' | ';')
        })
        .collect();
    if host.is_empty() {
        return false;
    }
    const SAFE: &[&str] = &[
        "localhost",
        "127.0.0.1",
        "0.0.0.0",
        "[::1]",
        "w3.org",
        "schema",
        "example.",
        "json-schema.org",
        "apache.org",
        "purl.org",
        "opensource.org",
        "creativecommons.org",
    ];
    !SAFE.iter().any(|allowed| host.contains(allowed))
}
