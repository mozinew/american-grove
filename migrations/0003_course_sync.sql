-- Course workspace metadata is kept in side tables so existing v0.1.x
-- databases can adopt the feature without rebuilding core course tables.

CREATE TABLE IF NOT EXISTS course_sync_settings (
    series_id           INTEGER PRIMARY KEY REFERENCES series(id) ON DELETE CASCADE,
    sync_root           TEXT,
    managed_root        TEXT,
    auto_sync_enabled   INTEGER NOT NULL DEFAULT 0,
    sync_interval_sec   INTEGER NOT NULL DEFAULT 900 CHECK (sync_interval_sec >= 60),
    last_sync_at        INTEGER,
    last_sync_status    TEXT,
    last_sync_message   TEXT,
    updated_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS level_profiles (
    level_id     INTEGER PRIMARY KEY REFERENCES levels(id) ON DELETE CASCADE,
    description  TEXT,
    cover_path   TEXT,
    updated_at   INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS course_asset_meta (
    asset_id         INTEGER PRIMARY KEY REFERENCES lesson_assets(id) ON DELETE CASCADE,
    series_id        INTEGER NOT NULL REFERENCES series(id) ON DELETE CASCADE,
    relative_path    TEXT NOT NULL,
    file_name        TEXT NOT NULL,
    checksum         TEXT,
    size_bytes       INTEGER NOT NULL DEFAULT 0,
    mtime            INTEGER,
    origin           TEXT NOT NULL DEFAULT 'managed',
    last_synced_at   INTEGER,
    UNIQUE(series_id, relative_path)
);

CREATE INDEX IF NOT EXISTS idx_course_asset_meta_series
    ON course_asset_meta(series_id);

CREATE TABLE IF NOT EXISTS sync_conflicts (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    series_id           INTEGER NOT NULL REFERENCES series(id) ON DELETE CASCADE,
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
    UNIQUE(series_id, relative_path)
);

CREATE INDEX IF NOT EXISTS idx_sync_conflicts_series
    ON sync_conflicts(series_id);

INSERT OR IGNORE INTO schema_migrations (version, applied_at)
VALUES ('0003_course_sync', CAST(strftime('%s', 'now') AS INTEGER));
