-- Full-text search for extracted lesson material. The source table remains the
-- canonical copy; these triggers keep the external-content FTS5 index in sync.
CREATE VIRTUAL TABLE IF NOT EXISTS lesson_assets_fts USING fts5(
    extracted_text,
    content='lesson_assets',
    content_rowid='id',
    tokenize='unicode61 remove_diacritics 2'
);

CREATE TRIGGER IF NOT EXISTS lesson_assets_fts_ai AFTER INSERT ON lesson_assets BEGIN
    INSERT INTO lesson_assets_fts(rowid, extracted_text)
    VALUES (new.id, COALESCE(new.extracted_text, ''));
END;

CREATE TRIGGER IF NOT EXISTS lesson_assets_fts_ad AFTER DELETE ON lesson_assets BEGIN
    INSERT INTO lesson_assets_fts(lesson_assets_fts, rowid, extracted_text)
    VALUES ('delete', old.id, COALESCE(old.extracted_text, ''));
END;

CREATE TRIGGER IF NOT EXISTS lesson_assets_fts_au AFTER UPDATE OF extracted_text ON lesson_assets BEGIN
    INSERT INTO lesson_assets_fts(lesson_assets_fts, rowid, extracted_text)
    VALUES ('delete', old.id, COALESCE(old.extracted_text, ''));
    INSERT INTO lesson_assets_fts(rowid, extracted_text)
    VALUES (new.id, COALESCE(new.extracted_text, ''));
END;

INSERT INTO lesson_assets_fts(lesson_assets_fts) VALUES ('rebuild');
