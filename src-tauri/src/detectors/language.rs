//! Language detection from file extensions and shebang lines.

use super::*;

pub(super) struct LanguageDetector;

impl Detector for LanguageDetector {
    fn detect(&self, context: &DetectorContext<'_>) -> Vec<Evidence> {
        let file = context.file;
        if matches!(context.kind, FileKind::Binary | FileKind::Asset) {
            return Vec::new();
        }

        if let Some(extension) = extension_lower(file) {
            if let Some(language) = language_for_extension(&extension) {
                return vec![make_evidence(
                    "language",
                    format!("Detected {language} from file extension .{extension}"),
                    EvidenceSite::of(file, "language.detect"),
                    1.0,
                )];
            }
        }

        // Extensionless scripts declare their language on the first line.
        let Some(language) = context.text().and_then(shebang_language) else {
            return Vec::new();
        };
        vec![make_evidence(
            "language",
            format!("Detected {language} from interpreter directive"),
            EvidenceSite::of(file, "language.detect"),
            0.9,
        )]
    }
}

pub(super) fn language_for_extension(extension: &str) -> Option<&'static str> {
    Some(match extension {
        "ts" | "tsx" | "mts" | "cts" => "TypeScript",
        "js" | "jsx" | "mjs" | "cjs" => "JavaScript",
        "rs" => "Rust",
        "py" | "pyi" | "pyw" => "Python",
        "go" => "Go",
        "java" => "Java",
        "kt" | "kts" => "Kotlin",
        "c" | "h" => "C",
        "cc" | "cpp" | "cxx" | "hpp" | "hxx" => "C++",
        "cs" => "C#",
        "rb" => "Ruby",
        "php" => "PHP",
        "swift" => "Swift",
        "scala" | "sc" => "Scala",
        "hs" => "Haskell",
        "lua" => "Lua",
        "sh" | "bash" | "zsh" => "Shell",
        "ps1" | "psm1" => "PowerShell",
        "sql" => "SQL",
        "html" | "htm" => "HTML",
        "css" | "scss" | "sass" | "less" => "CSS",
        "vue" => "Vue",
        "svelte" => "Svelte",
        "md" | "mdx" => "Markdown",
        "dart" => "Dart",
        "ex" | "exs" => "Elixir",
        "erl" => "Erlang",
        "clj" => "Clojure",
        "fs" | "fsx" => "F#",
        "pl" => "Perl",
        "r" => "R",
        _ => return None,
    })
}

pub(super) fn shebang_language(text: &str) -> Option<&'static str> {
    let directive = text.lines().next()?.trim_start().strip_prefix("#!")?;
    if directive.contains("python") {
        Some("Python")
    } else if ["node", "deno", "bun", "ts-node"]
        .iter()
        .any(|name| directive.contains(name))
    {
        Some("JavaScript")
    } else if directive.contains("ruby") {
        Some("Ruby")
    } else if directive.contains("perl") {
        Some("Perl")
    } else if directive.contains("bash") || directive.contains("/sh") {
        Some("Shell")
    } else {
        None
    }
}
