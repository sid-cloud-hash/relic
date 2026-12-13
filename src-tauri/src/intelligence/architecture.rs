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

mod rows;

use rows::{api_rows, build_rows, entrypoint_row, module_edges, module_rows, separation_row};

#[cfg(test)]
use rows::module_key;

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

#[cfg(test)]
mod tests;
