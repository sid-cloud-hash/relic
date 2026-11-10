-- Phase 2 intelligence is additive. Existing artifacts keep every row: the two
-- finding columns gain defaults so pre-v3 rows read back as informational
-- findings with no recommendation, and the new tables start empty for them.
--
-- `dependency` stores declarations plus lockfile resolutions. `project_profile`
-- stores aggregate measurements only, never file text or absolute paths.

ALTER TABLE finding ADD COLUMN severity TEXT NOT NULL DEFAULT 'info';
ALTER TABLE finding ADD COLUMN recommendation TEXT NOT NULL DEFAULT '';

CREATE TABLE IF NOT EXISTS dependency (
    id TEXT PRIMARY KEY,
    scan_id TEXT NOT NULL REFERENCES scan(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    ecosystem TEXT NOT NULL,
    name TEXT NOT NULL,
    version_req TEXT NOT NULL,
    resolved_version TEXT,
    scope TEXT NOT NULL,
    direct INTEGER NOT NULL,
    manifest_path TEXT NOT NULL,
    line_start INTEGER
);

CREATE INDEX IF NOT EXISTS idx_dependency_scan ON dependency(scan_id);
CREATE INDEX IF NOT EXISTS idx_dependency_name ON dependency(scan_id, name);

CREATE TABLE IF NOT EXISTS project_profile (
    scan_id TEXT PRIMARY KEY REFERENCES scan(id) ON DELETE CASCADE,
    primary_language TEXT NOT NULL,
    languages INTEGER NOT NULL,
    code_files INTEGER NOT NULL,
    test_files INTEGER NOT NULL,
    documentation_files INTEGER NOT NULL,
    config_files INTEGER NOT NULL,
    manifest_files INTEGER NOT NULL,
    entry_points INTEGER NOT NULL,
    total_lines INTEGER NOT NULL,
    measured_code_files INTEGER NOT NULL,
    truncated_files INTEGER NOT NULL,
    test_ratio REAL NOT NULL,
    generated_files INTEGER NOT NULL
);
