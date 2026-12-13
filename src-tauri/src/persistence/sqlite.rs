//! SQLite persistence for RE.LIC scan projections.
//!
//! `SqliteStore` is the single write path for scan artifacts. Every save runs in
//! one transaction; link rows are position-ordered so evidence trails round-trip
//! exactly. Only redacted observations ever reach the database.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::fmt;
use std::path::Path;
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::domain::model::{
    Artifact, ArtifactSummary, Capability, ClaimType, Dependency, Evidence, Finding, GraphEdge,
    GraphLayer, GraphNode, Opportunity, OpportunityGraph, ProjectProfile, Resurrection, ScanStatus,
    Severity,
};

mod graph;
mod load;
mod queries;
mod save;
mod validation;

const MIGRATION_SQL: &str = include_str!("../../migrations/0001_initial.sql");
const MIGRATION_2_SQL: &str = include_str!("../../migrations/0002_indexes.sql");
const MIGRATION_3_SQL: &str = include_str!("../../migrations/0003_intelligence.sql");
const MIGRATION_4_SQL: &str = include_str!("../../migrations/0004_source_history.sql");
const LATEST_SCHEMA_VERSION: i64 = 4;
const REDACTED_SECRET_OBSERVATION: &str = "Potential credential detected [REDACTED]";

#[derive(Debug)]
pub enum StoreError {
    Database(String),
    InvalidArtifact(String),
    NotFound,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Database(message) => write!(f, "storage failure: {message}"),
            StoreError::InvalidArtifact(message) => write!(f, "invalid artifact: {message}"),
            StoreError::NotFound => write!(f, "artifact not found"),
        }
    }
}

impl Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        StoreError::Database(error.to_string())
    }
}

impl From<uuid::Error> for StoreError {
    fn from(error: uuid::Error) -> Self {
        StoreError::Database(error.to_string())
    }
}

pub struct SqliteStore {
    conn: Connection,
}

/// Owner-only access on Unix. Windows inherits the ACL of the per-user
/// `AppData` directory, which already excludes other standard users, so no
/// broader change is attempted there.
fn restrict_database_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let mut sidecars = vec![path.to_path_buf()];
        for suffix in ["-wal", "-shm"] {
            let mut sidecar = path.as_os_str().to_os_string();
            sidecar.push(suffix);
            sidecars.push(std::path::PathBuf::from(sidecar));
        }
        for candidate in sidecars {
            let Ok(metadata) = candidate.metadata() else {
                continue;
            };
            let mut permissions = metadata.permissions();
            permissions.set_mode(0o600);
            let _ = std::fs::set_permissions(&candidate, permissions);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

impl SqliteStore {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let conn = Connection::open(path)?;
        let store = Self::from_connection(conn)?;
        // Best effort: SQLite may create the WAL sidecars lazily, so this
        // narrows the main file immediately and any sidecar already present.
        restrict_database_permissions(path);
        Ok(store)
    }

    pub fn in_memory() -> Result<Self, StoreError> {
        let conn = Connection::open_in_memory()?;
        Self::from_connection(conn)
    }

    pub fn get_preference(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM preference WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn set_preferences(&mut self, entries: &[(&str, &str)]) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        for (key, value) in entries {
            tx.execute(
                "INSERT INTO preference (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn from_connection(mut conn: Connection) -> Result<Self, StoreError> {
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        // A scan and a vault read can race for the write lock. Waiting briefly
        // converts that contention into a short block instead of SQLITE_BUSY.
        conn.busy_timeout(Duration::from_secs(5))?;
        // WAL keeps readers from blocking the scan writer. An in-memory vault
        // reports "memory", and a filesystem that cannot host WAL falls back to
        // the existing journal, so this stays a performance preference rather
        // than a condition for opening the vault.
        let _ = conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()));

        let mut version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version > LATEST_SCHEMA_VERSION {
            return Err(StoreError::Database(format!(
                "database schema version {version} is newer than this application supports"
            )));
        }
        while version < LATEST_SCHEMA_VERSION {
            let (next_version, migration) = match version {
                0 => (1, MIGRATION_SQL),
                1 => (2, MIGRATION_2_SQL),
                2 => (3, MIGRATION_3_SQL),
                3 => (4, MIGRATION_4_SQL),
                _ => {
                    return Err(StoreError::Database(format!(
                        "no migration path from schema version {version}"
                    )))
                }
            };
            // Each step is its own transaction, so a failure part-way leaves the
            // vault at the last version that committed and a retry resumes there.
            let tx = conn.transaction()?;
            tx.execute_batch(migration)?;
            tx.pragma_update(None, "user_version", next_version)?;
            tx.commit()?;
            version = next_version;
        }
        Ok(Self { conn })
    }

    #[cfg(test)]
    fn count_rows(&self, table: &'static str) -> Result<i64, StoreError> {
        let sql = format!("SELECT COUNT(*) FROM {table}");
        Ok(self.conn.query_row(&sql, [], |row| row.get(0))?)
    }
}

fn is_safe_relative_path(value: &str) -> bool {
    !value.is_empty()
        && value.chars().count() <= 4096
        && !value.contains('\\')
        && !value.chars().any(char::is_control)
        && Path::new(value).components().all(|component| {
            matches!(
                component,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
}

fn is_safe_source_name(value: &str) -> bool {
    !value.is_empty()
        && value.chars().count() <= 255
        && !value.contains('\\')
        && !value.contains('/')
        && !value.chars().any(char::is_control)
        && value != ".."
        && value != "."
}

fn parse_claim_type(value: &str) -> Result<ClaimType, StoreError> {
    ClaimType::from_storage(value)
        .ok_or_else(|| StoreError::Database("invalid claim type".to_string()))
}

fn join_list(items: &[String]) -> String {
    items.join("\n")
}

fn split_list(value: &str) -> Vec<String> {
    if value.is_empty() {
        Vec::new()
    } else {
        value.split('\n').map(str::to_string).collect()
    }
}

#[cfg(test)]
mod tests;
