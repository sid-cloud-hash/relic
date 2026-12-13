//! Evidence rows for the architecture view: modules, import edges, APIs, builds,
//! entrypoints and layer separation.

use super::*;

pub(super) fn module_rows(
    facts: &[FileFacts],
    anchor: &str,
    evidence: &mut Vec<Evidence>,
) -> Vec<Uuid> {
    let mut modules: BTreeMap<String, (u32, u32, u32)> = BTreeMap::new();
    for item in facts
        .iter()
        .filter(|item| item.is_code() && !item.generated)
    {
        let entry = modules
            .entry(module_key(&item.relative_path))
            .or_insert((0, 0, 0));
        entry.0 += 1;
        entry.1 = entry.1.saturating_add(item.physical_lines);
        entry.2 += internal_imports(item) as u32;
    }
    let mut sorted: Vec<(String, (u32, u32, u32))> = modules.into_iter().collect();
    sorted.sort_by(|left, right| right.1 .0.cmp(&left.1 .0).then(left.0.cmp(&right.0)));

    let mut ids = Vec::new();
    for (module, (files, lines, imports)) in sorted.into_iter().take(MAX_MODULE_ROWS) {
        let row = evidence_row(
            "architecture",
            format!(
                "Module {}: {files} code files, {lines} measured lines, {imports} internal imports.",
                module_label(&module)
            ),
            anchor,
            None,
            0.9,
            "architecture.module",
            &format!("architecture:module:{module}"),
        );
        ids.push(row.id);
        evidence.push(row);
    }
    ids
}

pub(super) fn module_edges(
    facts: &[FileFacts],
    anchor: &str,
    evidence: &mut Vec<Evidence>,
) -> Vec<Uuid> {
    let modules = ModuleIndex::new(facts);
    let mut edges: BTreeMap<(String, String), u32> = BTreeMap::new();
    for item in facts
        .iter()
        .filter(|item| item.is_code() && !item.generated)
    {
        let source = module_key(&item.relative_path);
        for specifier in &item.imports {
            let target_path = match modules.resolve(item, specifier) {
                Some(index) => facts[index].relative_path.clone(),
                // Keep unresolved relative imports so a partial scan still
                // shows the edge to a folder that was not analyzed.
                None => match resolve_relative_import(&item.relative_path, specifier) {
                    Some(path) => path,
                    None => continue,
                },
            };
            let target = module_key(&target_path);
            if target == source {
                continue;
            }
            *edges.entry((source.clone(), target)).or_insert(0) += 1;
        }
    }
    let mut sorted: Vec<((String, String), u32)> = edges.into_iter().collect();
    sorted.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(&right.0)));

    let mut ids = Vec::new();
    for ((source, target), count) in sorted.into_iter().take(MAX_MODULE_EDGES) {
        let row = evidence_row(
            "architecture",
            format!(
                "Module dependency: {} references {} ({count} internal imports).",
                module_label(&source),
                module_label(&target)
            ),
            anchor,
            None,
            0.85,
            "architecture.module-edge",
            &format!("architecture:edge:{source}->{target}"),
        );
        ids.push(row.id);
        evidence.push(row);
    }
    ids
}

pub(super) fn api_rows(facts: &[FileFacts], evidence: &mut Vec<Evidence>) -> Vec<Uuid> {
    let mut ids = Vec::new();
    for item in facts
        .iter()
        .filter(|item| !item.api_declarations.is_empty() && !item.generated)
        .take(MAX_API_ROWS)
    {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for hit in &item.api_declarations {
            *counts.entry(hit.label).or_insert(0) += 1;
        }
        let summary = counts
            .iter()
            .map(|(label, count)| format!("{label} x{count}"))
            .collect::<Vec<_>>()
            .join(", ");
        let first_line = item.api_declarations.first().map(|hit| hit.line);
        let row = evidence_row(
            "architecture",
            format!(
                "Handler declarations in {}: {summary}.",
                file_name(&item.relative_path)
            ),
            &item.relative_path,
            first_line,
            0.85,
            "architecture.api",
            &item.fingerprint,
        );
        ids.push(row.id);
        evidence.push(row);
    }
    ids
}

pub(super) fn build_rows(facts: &[FileFacts], evidence: &mut Vec<Evidence>) -> Vec<Uuid> {
    let mut ids = Vec::new();
    for item in facts.iter().filter(|item| !item.generated) {
        let label = match item.manifest {
            Some(ManifestKind::Npm) => Some("npm package manifest"),
            Some(ManifestKind::Cargo) => Some("Cargo manifest"),
            Some(ManifestKind::PyProject) => Some("Python project metadata"),
            Some(ManifestKind::PythonRequirements) => Some("Python requirements"),
            Some(ManifestKind::GoMod) => Some("Go module"),
            Some(ManifestKind::Composer) => Some("Composer manifest"),
            Some(ManifestKind::Gemfile) => Some("Bundler Gemfile"),
            _ => None,
        };
        let label =
            label.or_else(
                || match file_name(&item.relative_path).to_ascii_lowercase().as_str() {
                    "makefile" => Some("Make build file"),
                    "cmakelists.txt" => Some("CMake build file"),
                    "build.gradle" | "build.gradle.kts" => Some("Gradle build file"),
                    "pom.xml" => Some("Maven build file"),
                    name if name.starts_with("dockerfile") => Some("Dockerfile"),
                    name if name.starts_with("docker-compose") => Some("Docker Compose file"),
                    _ => None,
                },
            );
        let Some(label) = label else { continue };
        let row = evidence_row(
            "architecture",
            format!("Build/configuration: {label} at {}.", item.relative_path),
            &item.relative_path,
            None,
            1.0,
            "architecture.build",
            &item.fingerprint,
        );
        ids.push(row.id);
        evidence.push(row);
    }
    ids
}

pub(super) fn entrypoint_row(facts: &[FileFacts], evidence: &mut Vec<Evidence>) -> Vec<Uuid> {
    let mut paths: Vec<String> = crate::intelligence::profile::entry_point_paths(facts)
        .into_iter()
        .collect();
    if paths.is_empty() {
        return Vec::new();
    }
    paths.sort();
    let shown = paths.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
    let suffix = if paths.len() > 5 { ", ..." } else { "" };
    let row = evidence_row(
        "architecture",
        format!("{} entry points detected: {shown}{suffix}.", paths.len()),
        &paths[0],
        None,
        0.9,
        "architecture.entrypoint",
        &format!("architecture:entrypoint:{}", paths.len()),
    );
    let id = row.id;
    evidence.push(row);
    vec![id]
}

pub(super) fn separation_row(
    frameworks: &[String],
    databases: &[String],
    anchor: &str,
    evidence: &mut Vec<Evidence>,
) -> Option<(String, Vec<Uuid>)> {
    let front = frameworks
        .iter()
        .filter(|label| FRONTEND.contains(&label.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    let back = frameworks
        .iter()
        .filter(|label| BACKEND.contains(&label.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    if front.is_empty() || back.is_empty() {
        return None;
    }
    let mut parts = vec![format!(
        "Frontend indicators: {}. Backend indicators: {}.",
        front.join(", "),
        back.join(", ")
    )];
    if !databases.is_empty() {
        parts.push(format!("Storage indicators: {}.", databases.join(", ")));
    }
    let row = evidence_row(
        "architecture",
        format!(
            "Dependency declarations suggest separate layers: {}",
            parts.join(" ")
        ),
        anchor,
        None,
        0.6,
        "architecture.separation",
        "architecture:separation",
    );
    let id = row.id;
    evidence.push(row);
    Some((parts.join(" "), vec![id]))
}

pub(super) fn module_label(module: &str) -> &str {
    if module == "." {
        "project root"
    } else {
        module
    }
}

pub(super) fn module_key(relative_path: &str) -> String {
    let mut parts: Vec<&str> = relative_path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    // The file name is not a module boundary; group by its directory.
    parts.pop();
    match parts.len() {
        0 => ".".to_string(),
        1 => parts[0].to_string(),
        _ => format!("{}/{}", parts[0], parts[1]),
    }
}

pub(super) fn internal_imports(item: &FileFacts) -> usize {
    item.imports
        .iter()
        .filter(|specifier| is_internal_specifier(specifier))
        .count()
}
