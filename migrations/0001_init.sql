PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;
PRAGMA busy_timeout = 5000;

CREATE TABLE IF NOT EXISTS schema_migrations (
    version     TEXT PRIMARY KEY,
    applied_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS series (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    title           TEXT NOT NULL,
    source_type     TEXT NOT NULL DEFAULT 'custom', -- 'little_fox' | 'custom'
    description     TEXT,
    cover_path      TEXT,
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS levels (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    series_id       INTEGER NOT NULL REFERENCES series(id) ON DELETE CASCADE,
    level_code      TEXT NOT NULL,
    title           TEXT NOT NULL,
    sort_order      INTEGER NOT NULL DEFAULT 0,
    UNIQUE(series_id, level_code)
);

CREATE TABLE IF NOT EXISTS lessons (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    level_id        INTEGER NOT NULL REFERENCES levels(id) ON DELETE CASCADE,
    title           TEXT NOT NULL,
    summary         TEXT,
    duration_ms     INTEGER NOT NULL DEFAULT 0,
    sort_order      INTEGER NOT NULL DEFAULT 0,
    is_completed    INTEGER NOT NULL DEFAULT 0,
    created_at      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS lesson_assets (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    lesson_id       INTEGER NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
    asset_type      TEXT NOT NULL, -- 'video' | 'audio' | 'subtitle' | 'docx' | 'pdf' | 'text'
    file_path       TEXT NOT NULL,
    extracted_text  TEXT,
    duration_ms     INTEGER,
    created_at      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS ab_segments (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    asset_id        INTEGER NOT NULL REFERENCES lesson_assets(id) ON DELETE CASCADE,
    label           TEXT,
    start_ms        INTEGER NOT NULL,
    end_ms          INTEGER NOT NULL,
    repeat_count    INTEGER NOT NULL DEFAULT 0,
    created_at      INTEGER NOT NULL,
    CHECK (end_ms > start_ms)
);
CREATE INDEX IF NOT EXISTS idx_ab_segments_created_at ON ab_segments(created_at);

CREATE TABLE IF NOT EXISTS flashcards (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    lesson_id        INTEGER REFERENCES lessons(id) ON DELETE SET NULL,
    entry_type       TEXT NOT NULL DEFAULT 'word', -- 'word' | 'phrase' | 'slang'
    term             TEXT NOT NULL UNIQUE,
    phonetic_us      TEXT,
    pos_summary      TEXT,
    ai_payload_json  TEXT NOT NULL,
    source_context   TEXT,
    ease_factor      REAL NOT NULL DEFAULT 2.5,
    interval_days    INTEGER NOT NULL DEFAULT 0,
    repetitions      INTEGER NOT NULL DEFAULT 0,
    lapses           INTEGER NOT NULL DEFAULT 0,
    due_at           INTEGER NOT NULL,
    last_reviewed_at INTEGER,
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_flashcards_due_at ON flashcards(due_at);

CREATE TABLE IF NOT EXISTS review_logs (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    card_id     INTEGER NOT NULL REFERENCES flashcards(id) ON DELETE CASCADE,
    quality     INTEGER NOT NULL CHECK (quality BETWEEN 0 AND 5),
    review_mode TEXT NOT NULL DEFAULT 'app', -- 'app' | 'mcp_agent'
    response_ms INTEGER,
    reviewed_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_review_logs_reviewed_at ON review_logs(reviewed_at);

CREATE TABLE IF NOT EXISTS tree_species (
    id              TEXT PRIMARY KEY,
    name_zh         TEXT NOT NULL,
    name_en         TEXT NOT NULL,
    energy_required INTEGER NOT NULL,
    title_badge     TEXT NOT NULL,
    sort_order      INTEGER NOT NULL
);

INSERT OR IGNORE INTO tree_species (id, name_zh, name_en, energy_required, title_badge, sort_order) VALUES
    ('sakura',  '樱花树',   'Sakura',  100,   '初露锋芒', 1),
    ('birch',   '白桦树',   'Birch',   500,   '稳步扎根', 2),
    ('ginkgo',  '银杏树',   'Ginkgo',  1500,  '渐入佳境', 3),
    ('oak',     '橡树',     'Oak',     4000,  '枝繁叶茂', 4),
    ('sequoia', '北美红杉', 'Sequoia', 10000, '参天大树', 5);

CREATE TABLE IF NOT EXISTS forest_trees (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    species_id       TEXT NOT NULL REFERENCES tree_species(id),
    status           TEXT NOT NULL DEFAULT 'growing', -- 'growing' | 'mature'
    energy_current   INTEGER NOT NULL DEFAULT 0,
    pomodoro_count   INTEGER NOT NULL DEFAULT 0,
    linked_series_id INTEGER REFERENCES series(id) ON DELETE SET NULL,
    planted_at       INTEGER NOT NULL,
    matured_at       INTEGER
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_forest_single_growing
    ON forest_trees(status) WHERE status = 'growing';

CREATE TABLE IF NOT EXISTS focus_sessions (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    tree_id      INTEGER NOT NULL REFERENCES forest_trees(id) ON DELETE CASCADE,
    lesson_id    INTEGER REFERENCES lessons(id) ON DELETE SET NULL,
    duration_sec INTEGER NOT NULL,
    base_energy  INTEGER NOT NULL,
    bonus_energy INTEGER NOT NULL DEFAULT 0,
    completed    INTEGER NOT NULL DEFAULT 1,
    started_at   INTEGER NOT NULL,
    ended_at     INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS app_settings (
    key        TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

INSERT OR IGNORE INTO schema_migrations (version, applied_at)
VALUES ('0001_init', CAST(strftime('%s', 'now') AS INTEGER));
