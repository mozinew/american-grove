-- A Level can mirror an arbitrary local directory tree directly. This is
-- independent from the legacy course-root mirror so v0.2 databases upgrade
-- without rewriting existing asset metadata.

CREATE TABLE IF NOT EXISTS level_folder_bindings (
    level_id           INTEGER PRIMARY KEY REFERENCES levels(id) ON DELETE CASCADE,
    series_id          INTEGER NOT NULL REFERENCES series(id) ON DELETE CASCADE,
    external_root      TEXT NOT NULL,
    managed_root       TEXT NOT NULL,
    auto_sync_enabled  INTEGER NOT NULL DEFAULT 0,
    sync_interval_sec  INTEGER NOT NULL DEFAULT 900 CHECK (sync_interval_sec >= 60),
    last_sync_at       INTEGER,
    last_sync_status   TEXT,
    last_sync_message  TEXT,
    updated_at         INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_level_folder_bindings_series
    ON level_folder_bindings(series_id);

CREATE TABLE IF NOT EXISTS level_file_meta (
    asset_id         INTEGER PRIMARY KEY REFERENCES lesson_assets(id) ON DELETE CASCADE,
    level_id         INTEGER NOT NULL REFERENCES levels(id) ON DELETE CASCADE,
    series_id        INTEGER NOT NULL REFERENCES series(id) ON DELETE CASCADE,
    relative_path    TEXT NOT NULL,
    file_name        TEXT NOT NULL,
    checksum         TEXT,
    size_bytes       INTEGER NOT NULL DEFAULT 0,
    mtime            INTEGER,
    origin           TEXT NOT NULL DEFAULT 'managed',
    last_synced_at   INTEGER,
    UNIQUE(level_id, relative_path)
);
CREATE INDEX IF NOT EXISTS idx_level_file_meta_level ON level_file_meta(level_id);

CREATE TABLE IF NOT EXISTS level_sync_conflicts (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    level_id            INTEGER NOT NULL REFERENCES levels(id) ON DELETE CASCADE,
    relative_path       TEXT NOT NULL,
    kind                TEXT NOT NULL,
    external_exists     INTEGER NOT NULL DEFAULT 0,
    managed_exists      INTEGER NOT NULL DEFAULT 0,
    external_checksum   TEXT,
    managed_checksum    TEXT,
    external_size       INTEGER NOT NULL DEFAULT 0,
    managed_size        INTEGER NOT NULL DEFAULT 0,
    external_mtime      INTEGER,
    managed_mtime       INTEGER,
    created_at          INTEGER NOT NULL,
    UNIQUE(level_id, relative_path)
);
CREATE INDEX IF NOT EXISTS idx_level_sync_conflicts_level
    ON level_sync_conflicts(level_id);

INSERT OR IGNORE INTO schema_migrations (version, applied_at)
VALUES ('0004_level_folders', CAST(strftime('%s', 'now') AS INTEGER));
