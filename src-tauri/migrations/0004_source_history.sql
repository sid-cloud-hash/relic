-- Rescan history support.
-- `source_key` is a random opaque identifier shared by scans of the same
-- folder. It is never derived from a path and never rendered. `source_identity`
-- maps a non-reversible locator to that key so a later scan can find the
-- previous artifact without storing an absolute path.
ALTER TABLE scan ADD COLUMN source_key TEXT;

CREATE TABLE IF NOT EXISTS source_identity (
    locator TEXT PRIMARY KEY,
    source_key TEXT NOT NULL,
    last_used_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_scan_source_key ON scan(source_key, completed_at DESC);
