//! Architecture and technology-stack inference from file layout, manifests,
//! and literal handler declarations.
//!
//! Frameworks and storage engines are inferred from dependency names, so those
//! claims are always `InferredInsight`. Module counts and entry points are
//! measured directly and stay `ObservedFact`.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use super::{
    claim, evidence_row, file_name, is_internal_specifier, resolve_relative_import, ModuleIndex,
};
use crate::detectors::{FileFacts, ManifestKind};
use crate::domain::model::{ClaimType, Dependency, Evidence, Finding, Severity};

const MAX_MODULE_ROWS: usize = 40;
const MAX_MODULE_EDGES: usize = 30;
const MAX_API_ROWS: usize = 30;

const FRAMEWORKS: &[(&str, &str)] = &[
    ("react", "React"),
    ("react-dom", "React"),
    ("vue", "Vue"),
    ("svelte", "Svelte"),
    ("@angular/core", "Angular"),
    ("next", "Next.js"),
    ("nuxt", "Nuxt"),
    ("electron", "Electron"),
    ("tauri", "Tauri"),
    ("@tauri-apps/api", "Tauri"),
    ("express", "Express"),
    ("fastify", "Fastify"),
    ("koa", "Koa"),
    ("@nestjs/core", "NestJS"),
    ("django", "Django"),
    ("flask", "Flask"),
    ("fastapi", "FastAPI"),
    ("axum", "Axum"),
    ("actix-web", "Actix Web"),
    ("rocket", "Rocket"),
    ("spring-boot-starter-web", "Spring Boot"),
    ("rails", "Rails"),
    ("laravel/framework", "Laravel"),
    ("gin-gonic/gin", "Gin"),
    ("phoenix", "Phoenix"),
];

const DATABASES: &[(&str, &str)] = &[
    ("rusqlite", "SQLite"),
    ("sqlite3", "SQLite"),
    ("sqlx", "SQLx"),
    ("diesel", "Diesel"),
    ("prisma", "Prisma"),
    ("@prisma/client", "Prisma"),
    ("sequelize", "Sequelize"),
    ("typeorm", "TypeORM"),
    ("drizzle-orm", "Drizzle"),
    ("mongoose", "MongoDB"),
    ("mongodb", "MongoDB"),
    ("pg", "PostgreSQL"),
    ("postgres", "PostgreSQL"),
    ("psycopg2", "PostgreSQL"),
    ("mysql2", "MySQL"),
    ("mysql", "MySQL"),
    ("redis", "Redis"),
    ("sqlalchemy", "SQLAlchemy"),
    ("@supabase/supabase-js", "Supabase"),
    ("@supabase/ssr", "Supabase"),
    ("supabase", "Supabase"),
    ("firebase", "Firebase"),
    ("firebase-admin", "Firebase"),
    ("drizzle-kit", "Drizzle"),
];

/// Hosted services whose SDK names say something about the product's risk
/// surface (payments, model APIs). Inferred from declarations only.
const SERVICES: &[(&str, &str)] = &[
    ("stripe", "Stripe"),
    ("@stripe/stripe-js", "Stripe"),
    ("openai", "OpenAI"),
    ("@anthropic-ai/sdk", "Anthropic"),
    ("anthropic", "Anthropic"),
    ("ai", "Vercel AI SDK"),
    ("@clerk/nextjs", "Clerk"),
    ("next-auth", "NextAuth"),
];

const FRONTEND: &[&str] = &["React", "Vue", "Svelte", "Angular", "Next.js", "Nuxt"];
const BACKEND: &[&str] = &[
    "Express",
    "Fastify",
    "Koa",
    "NestJS",
    "Django",
    "Flask",
    "FastAPI",
    "Axum",
    "Actix Web",
    "Rocket",
    "Spring Boot",
    "Rails",
    "Laravel",
    "Gin",
    "Tauri",
];

pub(crate) fn infer(
    facts: &[FileFacts],
    dependencies: &[Dependency],
) -> (Vec<Evidence>, Vec<Finding>) {
    let mut evidence = Vec::new();
    let mut findings = Vec::new();
    let anchor = super::summary_anchor(facts);

    // Technology rows are folded into the "Detected technology stack" finding
    // by the domain rules, so no separate finding is emitted here.
    let (_, frameworks) = detect_technologies(dependencies, "Framework", FRAMEWORKS, &mut evidence);
    let (_, databases) = detect_technologies(dependencies, "Storage", DATABASES, &mut evidence);
    detect_technologies(dependencies, "Service", SERVICES, &mut evidence);
    let module_evidence = module_rows(facts, &anchor, &mut evidence);
    let edge_evidence = module_edges(facts, &anchor, &mut evidence);
    let api_evidence = api_rows(facts, &mut evidence);
    let build_evidence = build_rows(facts, &mut evidence);
    let entrypoint_evidence = entrypoint_row(facts, &mut evidence);
    let separation = separation_row(&frameworks, &databases, &anchor, &mut evidence);

    let structure_ids: Vec<Uuid> = module_evidence
        .iter()
        .chain(edge_evidence.iter())
        .chain(entrypoint_evidence.iter())
        .copied()
        .collect();
    if !structure_ids.is_empty() {
        let code_files: usize = facts
            .iter()
            .filter(|item| item.is_code() && !item.generated)
            .count();
        let modules = module_evidence.len();
        let entry_points = super::profile::entry_point_paths(facts).len();
        findings.extend(claim(
            "Project structure measured",
            format!(
                "{} code and test files were measured across {} module groups; {} entry points were found.",
                code_files, modules, entry_points
            ),
            ClaimType::ObservedFact,
            0.9,
            Severity::Info,
            "",
            structure_ids,
            "finding.architecture",
        ));
    }

    if let Some((label, ids)) = separation {
        findings.extend(claim(
            "Separated frontend and backend layers",
            label,
            ClaimType::InferredInsight,
            0.6,
            Severity::Info,
            "",
            ids,
            "finding.layer-separation",
        ));
    }

    if !api_evidence.is_empty() {
        let total: usize = facts.iter().map(|item| item.api_declarations.len()).sum();
        let files = facts
            .iter()
            .filter(|item| !item.api_declarations.is_empty() && !item.generated)
            .count();
        findings.extend(claim(
            "API surface declarations found",
            format!(
                "{} handler or route declarations were matched across {} files. These are declaration sites; reachability was not verified.",
                total, files
            ),
            ClaimType::InferredInsight,
            0.7,
            Severity::Info,
            "",
            api_evidence,
            "finding.api-surface",
        ));
    }

    if !build_evidence.is_empty() {
        findings.extend(claim(
            "Build and configuration files",
            format!(
                "Build tooling was identified from {} configuration or manifest files.",
                build_evidence.len()
            ),
            ClaimType::ObservedFact,
            0.9,
            Severity::Info,
            "",
            build_evidence,
            "finding.build-system",
        ));
    }

    (evidence, findings)
}

fn detect_technologies(
    dependencies: &[Dependency],
    noun: &str,
    table: &[(&str, &str)],
    evidence: &mut Vec<Evidence>,
) -> (Vec<Uuid>, Vec<String>) {
    let mut ids = Vec::new();
    let mut labels = BTreeSet::new();
    for dependency in dependencies.iter().filter(|item| item.direct) {
        let name = dependency.name.to_ascii_lowercase();
        let Some((_, label)) = table.iter().find(|(candidate, _)| *candidate == name) else {
            continue;
        };
        if !labels.insert((*label).to_string()) {
            continue;
        }
        let row = evidence_row(
            "architecture",
            format!(
                "{noun}: {label} (declared as dependency {} in {}).",
                dependency.name, dependency.manifest_path
            ),
            &dependency.manifest_path,
            dependency.line_start,
            0.8,
            "architecture.technology",
            &format!("architecture:{noun}:{label}"),
        );
        ids.push(row.id);
        evidence.push(row);
    }
    (ids, labels.into_iter().collect())
}

fn module_rows(facts: &[FileFacts], anchor: &str, evidence: &mut Vec<Evidence>) -> Vec<Uuid> {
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

fn module_edges(facts: &[FileFacts], anchor: &str, evidence: &mut Vec<Evidence>) -> Vec<Uuid> {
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

fn api_rows(facts: &[FileFacts], evidence: &mut Vec<Evidence>) -> Vec<Uuid> {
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

fn build_rows(facts: &[FileFacts], evidence: &mut Vec<Evidence>) -> Vec<Uuid> {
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

fn entrypoint_row(facts: &[FileFacts], evidence: &mut Vec<Evidence>) -> Vec<Uuid> {
    let mut paths: Vec<String> = super::profile::entry_point_paths(facts)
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

fn separation_row(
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

fn module_label(module: &str) -> &str {
    if module == "." {
        "project root"
    } else {
        module
    }
}

fn module_key(relative_path: &str) -> String {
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

fn internal_imports(item: &FileFacts) -> usize {
    item.imports
        .iter()
        .filter(|specifier| is_internal_specifier(specifier))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detectors::facts::test_support::facts_for;
    use crate::detectors::FactKind;

    #[test]
    fn module_keys_group_by_two_levels() {
        assert_eq!(module_key("src/App.tsx"), "src");
        assert_eq!(
            module_key("src/features/artifact/ArtifactReport.tsx"),
            "src/features"
        );
        assert_eq!(module_key("index.ts"), ".");
    }

    #[test]
    fn relative_imports_resolve_against_the_importer() {
        assert_eq!(
            resolve_relative_import("src/features/a/View.tsx", "../b/helpers").as_deref(),
            Some("src/features/b/helpers")
        );
        assert_eq!(
            resolve_relative_import("src/App.tsx", "./app/model").as_deref(),
            Some("src/app/model")
        );
        assert_eq!(resolve_relative_import("src/App.tsx", "react"), None);
    }

    #[test]
    fn generated_manifests_are_not_reported_as_build_configuration() {
        let mut facts = facts_for("package.json", FactKind::Manifest, None, 10);
        facts.manifest = Some(ManifestKind::Npm);
        facts.generated = true;
        let mut evidence = Vec::new();
        let ids = build_rows(&[facts], &mut evidence);
        assert!(ids.is_empty());
        assert!(evidence.is_empty());
    }

    #[test]
    fn framework_inference_uses_direct_declarations() {
        let mut facts = facts_for("package.json", FactKind::Manifest, None, 10);
        facts.manifest = Some(ManifestKind::Npm);
        let dependency = Dependency {
            id: Uuid::new_v4(),
            ecosystem: "npm".to_string(),
            name: "react".to_string(),
            version_req: "^19".to_string(),
            resolved_version: None,
            scope: "runtime".to_string(),
            direct: true,
            manifest_path: "package.json".to_string(),
            line_start: Some(4),
        };
        let (evidence, findings) = infer(&[facts], &[dependency]);
        assert!(evidence
            .iter()
            .any(|row| row.observation.contains("Framework: React")));
        // The stack summary is emitted once, by the domain rules.
        assert!(findings
            .iter()
            .all(|finding| finding.rule_id != "finding.technology-stack"));
    }
}
