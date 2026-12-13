//! Per-line code analysis: comment styles, decision points, API hits,
//! duplication windows and import extraction.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CommentStyle {
    Slash,
    Hash,
    Dash,
    Markup,
    None,
}

pub(super) fn comment_style(name: &str, language: Option<&str>) -> CommentStyle {
    if name.ends_with(".html") || name.ends_with(".htm") || name.ends_with(".md") {
        return CommentStyle::Markup;
    }
    match language {
        Some("Python" | "Ruby" | "Shell" | "Perl" | "R" | "Elixir" | "PowerShell") => {
            CommentStyle::Hash
        }
        Some("SQL" | "Lua" | "Haskell") => CommentStyle::Dash,
        Some(_) => CommentStyle::Slash,
        None => CommentStyle::None,
    }
}

pub(super) fn is_comment_only(line: &str, style: CommentStyle) -> bool {
    match style {
        CommentStyle::Slash => {
            line.starts_with("//") || line.starts_with("/*") || line.starts_with('*')
        }
        CommentStyle::Hash => line.starts_with('#'),
        CommentStyle::Dash => line.starts_with("--"),
        CommentStyle::Markup => line.starts_with("<!--"),
        CommentStyle::None => false,
    }
}

pub(super) fn decision_points(line: &str) -> u32 {
    let else_if = keyword_regex("else\\s+if").find_iter(line).count() as u32;
    let mut count = else_if;
    for keyword in ["if", "for", "while", "case", "catch", "match"] {
        let found = keyword_regex(keyword).find_iter(line).count() as u32;
        // "else if" is counted once, by its own pattern.
        count += if keyword == "if" {
            found.saturating_sub(else_if)
        } else {
            found
        };
    }
    count + line.matches("&&").count() as u32 + line.matches("||").count() as u32
}

pub(super) fn keyword_regex(pattern: &str) -> &'static Regex {
    // A small fixed set of keyword patterns, compiled once.
    static IF: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static FOR: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static WHILE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static CASE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static CATCH: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static MATCH: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static ELSE_IF: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let slot = match pattern {
        "if" => &IF,
        "for" => &FOR,
        "while" => &WHILE,
        "case" => &CASE,
        "catch" => &CATCH,
        "match" => &MATCH,
        _ => &ELSE_IF,
    };
    slot.get_or_init(|| Regex::new(&format!(r"\b{pattern}\b")).expect("static keyword regex"))
}

pub(super) fn push_hit(hits: &mut Vec<LineHit>, line: u32, label: &'static str) {
    if hits.len() < MAX_LINE_HITS_PER_FILE {
        hits.push(LineHit { line, label });
    }
}

/// Handler declarations that are specific enough to name in a report. Each
/// match is a declaration site, not proof that the route is reachable.
pub(super) fn api_label(line: &str) -> Option<&'static str> {
    if line.contains("#[tauri::command]") {
        return Some("Tauri command handler");
    }
    if risk_regex(RiskPattern::PythonRoute).is_match(line) {
        return Some("Python HTTP route");
    }
    if risk_regex(RiskPattern::NextRouteHandler).is_match(line) {
        return Some("Next.js route handler");
    }
    if line.contains("urlpatterns") {
        return Some("Django URL configuration");
    }
    if line.contains("http.HandleFunc(") || line.contains(".HandleFunc(") {
        return Some("Go HTTP handler");
    }
    if line.contains("Router::new()") || line.contains("axum::routing") {
        return Some("Axum router");
    }
    if line.contains("@GetMapping")
        || line.contains("@PostMapping")
        || line.contains("@PutMapping")
        || line.contains("@DeleteMapping")
        || line.contains("@RestController")
    {
        return Some("Spring HTTP route");
    }
    if line.contains("app.get(")
        || line.contains("app.post(")
        || line.contains("app.put(")
        || line.contains("app.patch(")
        || line.contains("app.delete(")
        || line.contains("router.get(")
        || line.contains("router.post(")
        || line.contains("router.put(")
        || line.contains("router.patch(")
        || line.contains("router.delete(")
    {
        return Some("HTTP route declaration");
    }
    None
}

pub(super) fn normalize_line(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn window_hashes(lines: &[(u32, String)]) -> Vec<(u64, u32)> {
    if lines.len() < DUPLICATION_WINDOW_LINES {
        return Vec::new();
    }
    let mut hashes = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for window in lines.windows(DUPLICATION_WINDOW_LINES) {
        let combined = window
            .iter()
            .map(|(_, line)| line.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if combined.chars().count() < MIN_WINDOW_CHARS {
            continue;
        }
        let mut hasher = DefaultHasher::new();
        combined.hash(&mut hasher);
        let hash = hasher.finish();
        if seen.insert(hash) {
            hashes.push((hash, window[0].0));
            if hashes.len() >= MAX_WINDOWS_PER_FILE {
                break;
            }
        }
    }
    hashes
}

pub(super) fn extract_imports(text: &str, language: Option<&str>) -> Vec<String> {
    let Some(language) = language else {
        return Vec::new();
    };
    let patterns: &[&str] = match language {
        "TypeScript" | "JavaScript" => &[
            r#"(?:from|import)\s*\(?\s*["']([^"']+)["']"#,
            r#"require\(\s*["']([^"']+)["']\s*\)"#,
        ],
        "Python" => &[
            r"(?m)^\s*from\s+([\w.]+)\s+import",
            r"(?m)^\s*import\s+([\w.]+)",
        ],
        "Rust" => &[
            r"(?m)^\s*(?:pub\s+)?use\s+([A-Za-z_][\w]*)",
            r"(?m)^\s*mod\s+([\w]+)\s*;",
        ],
        _ => &[],
    };
    let mut imports = Vec::new();
    for pattern in patterns {
        let Ok(regex) = Regex::new(pattern) else {
            continue;
        };
        for capture in regex.captures_iter(text) {
            let Some(value) = capture.get(1) else {
                continue;
            };
            let specifier = value.as_str().to_string();
            if specifier.is_empty() || imports.contains(&specifier) {
                continue;
            }
            imports.push(specifier);
            if imports.len() >= MAX_IMPORTS_PER_FILE {
                return imports;
            }
        }
    }
    imports
}
