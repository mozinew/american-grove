PRAGMA foreign_keys = ON;

WITH ctx AS (
    SELECT CAST(strftime('%s', 'now') AS INTEGER) AS now_ts
)
INSERT OR IGNORE INTO series (id, title, source_type, description, cover_path, created_at, updated_at)
SELECT 1, 'Little Fox Daily US (Offline Sample)', 'little_fox',
       '本地联调样本：分级故事与日常美语听力', '/samples/little_fox/cover.jpg', now_ts - 864000, now_ts - 3600
FROM ctx;

INSERT OR IGNORE INTO levels (id, series_id, level_code, title, sort_order) VALUES
    (1, 1, 'L1', 'Level 1 - Everyday Greetings', 1),
    (2, 1, 'L2', 'Level 2 - Coffee Shop & Work', 2);

INSERT OR IGNORE INTO lessons (id, level_id, title, summary, duration_ms, sort_order, is_completed, created_at)
SELECT 1, 1, 'Ep.01 Morning Huddle', '日常打招呼与连读', 142000, 1, 1, (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 600000)
UNION ALL
SELECT 2, 1, 'Ep.02 Running Late', '迟到致歉与口语缓冲', 168000, 2, 0, (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 500000)
UNION ALL
SELECT 3, 2, 'Ep.03 Cutting Some Slack', '职场与生活宽容表达', 195000, 1, 0, (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 400000);

INSERT OR IGNORE INTO lesson_assets (id, lesson_id, asset_type, file_path, extracted_text, duration_ms, created_at)
SELECT 1, 1, 'video', '/samples/little_fox/L1/ep01.mp4', NULL, 142000, (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 600000)
UNION ALL
SELECT 2, 1, 'subtitle', '/samples/little_fox/L1/ep01.srt', 'Hey, no worries. Take your time.', 142000, (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 600000)
UNION ALL
SELECT 3, 3, 'audio', '/samples/little_fox/L2/ep03.mp3', NULL, 195000, (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 400000)
UNION ALL
SELECT 4, 3, 'pdf', '/samples/little_fox/L2/ep03_notes.pdf', 'Cut someone some slack means to not judge someone too harshly.', NULL, (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 400000);

INSERT OR IGNORE INTO ab_segments (id, asset_id, label, start_ms, end_ms, repeat_count, created_at)
SELECT 1, 1, '连读 take your time', 12000, 16500, 6, (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 900)
UNION ALL
SELECT 2, 3, '习语 cut him some slack', 45000, 51200, 4, (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 600);

INSERT OR IGNORE INTO flashcards (
    id, lesson_id, entry_type, term, phonetic_us, pos_summary,
    ai_payload_json, source_context, ease_factor, interval_days,
    repetitions, lapses, due_at, last_reviewed_at, created_at, updated_at
)
SELECT
    1, 3, 'phrase', 'cut someone some slack', '/kʌt ˈsʌmwʌn sʌm slæk/', 'idiom',
    '{"term":"cut someone some slack","entry_type":"phrase","phonetic_us":"/kʌt ˈsʌmwʌn sʌm slæk/","meanings_zh":["对某人网开一面","别对某人太苛刻"],"examples":[{"en":"He had a rough week, so cut him some slack.","zh":"他这周过得很糟，别对他太苛刻。"}]}',
    'Ep.03 Cutting Some Slack', 2.5, 0, 0, 0,
    (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 3600), NULL,
    (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 86400),
    (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 86400)
UNION ALL
SELECT
    2, 2, 'phrase', 'my bad', '/maɪ bæd/', 'interjection',
    '{"term":"my bad","entry_type":"phrase","phonetic_us":"/maɪ bæd/","meanings_zh":["我的错","抱歉"],"examples":[{"en":"Oh, my bad—I grabbed the wrong mug.","zh":"哦，我的错，我拿错杯子了。"}]}',
    'Ep.02 Running Late', 2.6, 1, 1, 0,
    (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 120),
    (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 86400),
    (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 172800),
    (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 86400)
UNION ALL
SELECT
    3, 1, 'word', 'huddle', '/ˈhʌdl/', 'n. / v.',
    '{"term":"huddle","entry_type":"word","phonetic_us":"/ˈhʌdl/","meanings_zh":["短会","挤在一起"],"examples":[{"en":"Let us have a quick 5-minute huddle.","zh":"我们开个5分钟的快速站会吧。"}]}',
    'Ep.01 Morning Huddle', 2.5, 6, 2, 0,
    (SELECT CAST(strftime('%s', 'now') AS INTEGER) + 432000),
    (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 86400),
    (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 604800),
    (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 86400);

INSERT OR IGNORE INTO review_logs (id, card_id, quality, review_mode, response_ms, reviewed_at)
SELECT 1, 1, 4, 'app', 1800, (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 1100)
UNION ALL SELECT 2, 1, 5, 'mcp_agent', 1400, (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 1000)
UNION ALL SELECT 3, 2, 4, 'app', 1200, (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 900)
UNION ALL SELECT 4, 2, 3, 'app', 2300, (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 800)
UNION ALL SELECT 5, 1, 5, 'app', 1100, (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 700);

INSERT OR IGNORE INTO forest_trees (
    id, species_id, status, energy_current, pomodoro_count, linked_series_id, planted_at, matured_at
)
SELECT 1, 'sakura', 'mature', 100, 9, 1,
       (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 1209600),
       (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 604800)
UNION ALL
SELECT 2, 'sakura', 'growing', 90, 8, 1,
       (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 259200),
       NULL;

INSERT OR IGNORE INTO focus_sessions (
    id, tree_id, lesson_id, duration_sec, base_energy, bonus_energy, completed, started_at, ended_at
)
SELECT 1, 2, 1, 1500, 10, 0, 1,
       (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 86400),
       (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 84900)
UNION ALL
SELECT 2, 2, 3, 1500, 0, 0, 0,
       (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 1500),
       (SELECT CAST(strftime('%s', 'now') AS INTEGER) - 1500);

INSERT OR IGNORE INTO app_settings (key, value_json, updated_at)
SELECT 'mcp_config',
       '{"transport":"both","host":"127.0.0.1","port":39120,"token_ref":"keychain:american_grove_mcp_token"}',
       (SELECT CAST(strftime('%s', 'now') AS INTEGER))
UNION ALL
SELECT 'pomodoro_config',
       '{"work_sec":1500,"short_break_sec":300,"reminder_interval_min":10}',
       (SELECT CAST(strftime('%s', 'now') AS INTEGER));
