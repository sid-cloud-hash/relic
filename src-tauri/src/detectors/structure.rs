//! Documentation, test-file, entrypoint and work-marker detectors.

use super::*;

pub(super) struct DocsDetector;

impl Detector for DocsDetector {
    fn detect(&self, context: &DetectorContext<'_>) -> Vec<Evidence> {
        let file = context.file;
        let name = file_name_lower(file);
        let first_segment = file.relative_path.split('/').next().unwrap_or("");
        let in_docs = first_segment.eq_ignore_ascii_case("docs");

        let observation = if name.starts_with("readme") {
            "README documentation detected"
        } else if in_docs {
            "Documentation file detected under docs/"
        } else {
            return Vec::new();
        };

        vec![make_evidence(
            "docs",
            observation,
            EvidenceSite::of(file, "docs.detect"),
            1.0,
        )]
    }
}

pub(super) struct TestFileDetector;

impl Detector for TestFileDetector {
    fn detect(&self, context: &DetectorContext<'_>) -> Vec<Evidence> {
        let file = context.file;
        if !is_test_file(file) {
            return Vec::new();
        }

        vec![make_evidence(
            "test",
            "Test file detected",
            EvidenceSite::of(file, "test.detect"),
            0.9,
        )]
    }
}

pub(super) fn is_test_file(file: &DiscoveredFile) -> bool {
    let name = file_name_lower(file);
    let segments: Vec<&str> = file.relative_path.split('/').collect();
    let in_test_directory = segments
        .iter()
        .take(segments.len().saturating_sub(1))
        .any(|segment| {
            segment.eq_ignore_ascii_case("tests")
                || segment.eq_ignore_ascii_case("__tests__")
                || segment.eq_ignore_ascii_case("test")
        });
    let named_test = name.contains(".test.")
        || name.contains(".spec.")
        || name.starts_with("test_")
        || name.ends_with("_test.go")
        || name.ends_with("_test.rs");

    named_test || in_test_directory
}

pub(super) struct EntrypointDetector;

impl Detector for EntrypointDetector {
    fn detect(&self, context: &DetectorContext<'_>) -> Vec<Evidence> {
        let file = context.file;
        let root = context.root;
        let mut evidence = Vec::new();
        let relative = file.relative_path.as_str();

        if is_conventional_entrypoint(relative) {
            evidence.push(make_evidence(
                "entrypoint",
                format!("Conventional entry point: {relative}"),
                EvidenceSite::of(file, "entrypoint.detect"),
                1.0,
            ));
        }

        if file_name_lower(file) != "package.json" {
            return evidence;
        }

        let Some(text) = context.text() else {
            return evidence;
        };
        let base = parent_relative(relative);

        for field in ["main", "module"] {
            let Some(target) = package_json_string_field(text, field) else {
                continue;
            };
            let Some((target_relative, target_size)) =
                resolve_manifest_target(root, &base, &target)
            else {
                continue;
            };
            let target_fingerprint = fingerprint_for(&target_relative, target_size);
            evidence.push(make_evidence(
                "entrypoint",
                format!("package.json {field} entry point: {target_relative}"),
                EvidenceSite {
                    relative_path: target_relative,
                    fingerprint: target_fingerprint,
                    ..EvidenceSite::of(file, "entrypoint.detect")
                },
                1.0,
            ));
        }

        evidence
    }
}

pub(super) struct MarkerDetector;

impl Detector for MarkerDetector {
    fn detect(&self, context: &DetectorContext<'_>) -> Vec<Evidence> {
        let file = context.file;
        // Marker text in assets, data dumps, lock files, and generated bundles
        // is noise, not a maintenance signal.
        if matches!(
            context.kind,
            FileKind::Binary | FileKind::Asset | FileKind::Data
        ) || is_generated_text(file)
        {
            return Vec::new();
        }
        let Some(text) = context.text() else {
            return Vec::new();
        };

        let mut evidence = Vec::new();
        for (index, line) in text.lines().take(MAX_EVIDENCE_PER_FILE + 1).enumerate() {
            let Some(captures) = marker_regex().captures(line) else {
                continue;
            };
            let Some(marker) = captures.get(1) else {
                continue;
            };
            let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            evidence.push(make_evidence(
                "marker",
                format!("{} marker found", marker.as_str()),
                EvidenceSite::at_line(file, line_number, "marker.detect"),
                1.0,
            ));
        }
        evidence
    }
}

/// A generated or minified file is machine output; its markers are not
/// actionable and it can carry many of them.
pub(super) fn is_generated_text(file: &DiscoveredFile) -> bool {
    let name = file_name_lower(file);
    name.contains(".min.")
        || name.contains(".bundle.")
        || name.contains(".generated.")
        || name.ends_with(".map")
        || name.ends_with(".lock")
        || name == "package-lock.json"
}

/// Files a runtime or framework loads by convention rather than through an
/// import: `src/main.tsx`, Next.js `app/**/page.tsx`, SvelteKit `+page`,
/// Remix `app/routes/**`, Expo Router `_layout`, and similar.
pub(super) fn is_conventional_entrypoint(relative_path: &str) -> bool {
    if matches!(
        relative_path,
        "main.rs"
            | "src/main.rs"
            | "index.ts"
            | "index.tsx"
            | "index.js"
            | "index.jsx"
            | "src/index.ts"
            | "src/index.tsx"
            | "src/index.js"
            | "src/index.jsx"
            | "src/main.ts"
            | "src/main.tsx"
            | "src/main.js"
            | "src/main.jsx"
            | "app.py"
            | "src/app.py"
            | "main.py"
            | "src/main.py"
            | "app/main.py"
            | "manage.py"
            | "wsgi.py"
            | "asgi.py"
            | "main.go"
            | "cmd/main.go"
    ) {
        return true;
    }
    let lower = relative_path.to_ascii_lowercase();
    let segments: Vec<&str> = lower.split('/').collect();
    let Some((file_name, directories)) = segments.split_last() else {
        return false;
    };
    let Some((stem, extension)) = file_name.rsplit_once('.') else {
        return false;
    };
    // Python and Go programs start from these names at any depth.
    if matches!(
        *file_name,
        "main.py" | "__main__.py" | "manage.py" | "wsgi.py" | "asgi.py" | "main.go"
    ) {
        return true;
    }
    if !matches!(
        extension,
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "mts" | "svelte" | "vue"
    ) {
        return false;
    }
    let under = |name: &str| directories.contains(&name);
    // SvelteKit route files, wherever the routes folder lives.
    if stem.starts_with("+page") || stem.starts_with("+layout") || stem.starts_with("+server") {
        return true;
    }
    // Expo Router and React Navigation layout files.
    if stem == "_layout" || stem == "+html" || stem == "+not-found" {
        return true;
    }
    // Next.js middleware and instrumentation live at the project or src root.
    if matches!(stem, "middleware" | "instrumentation")
        && (directories.is_empty() || directories == ["src"])
    {
        return true;
    }
    // Next.js App Router special files.
    if under("app")
        && matches!(
            stem,
            "page"
                | "layout"
                | "route"
                | "loading"
                | "error"
                | "global-error"
                | "not-found"
                | "template"
                | "default"
                | "opengraph-image"
                | "sitemap"
                | "robots"
        )
    {
        return true;
    }
    // Next.js Pages Router, Nuxt pages and Remix routes: every file is a route.
    if under("pages") || (under("app") && under("routes")) {
        return true;
    }
    // Remix and React Router framework entry files.
    matches!(stem, "root" | "entry.client" | "entry.server") && directories.last() == Some(&"app")
}

pub(super) fn marker_regex() -> &'static Regex {
    static MARKER: OnceLock<Regex> = OnceLock::new();
    MARKER.get_or_init(|| Regex::new(r"\b(TODO|FIXME|HACK)\b").expect("valid marker regex"))
}
