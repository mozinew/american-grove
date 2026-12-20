use std::collections::HashSet;
use std::path::Path;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::db::forest::{forest_overview, ActiveFocusSessionDto, ForestTreeDto};
use crate::db::level_folders::{get_level_binding, level_folder_tree, LevelFolderNode};
use crate::db::sm2::{escape_like, review_stats, ReviewStats};
use crate::error::{ApiError, ErrorCode};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetFileDto {
    pub id: i64,
    pub file_name: String,
    pub asset_type: String,
    pub relative_path: Option<String>,
    pub size_bytes: i64,
    pub origin: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LessonDto {
    pub id: i64,
    pub level_id: i64,
    pub title: String,
    pub summary: Option<String>,
    pub duration_ms: i64,
    pub sort_order: i64,
    pub is_completed: bool,
    pub asset_count: i64,
    pub files: Vec<AssetFileDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelDto {
    pub id: i64,
    pub series_id: i64,
    pub level_code: String,
    pub title: String,
    pub description: Option<String>,
    pub cover_path: Option<String>,
    pub sort_order: i64,
    pub lessons: Vec<LessonDto>,
    pub external_root: Option<String>,
    pub managed_root: Option<String>,
    pub auto_sync_enabled: bool,
    pub sync_interval_sec: i64,
    pub last_sync_at: Option<i64>,
    pub last_sync_status: Option<String>,
    pub last_sync_message: Option<String>,
    pub conflict_count: i64,
    pub folder_tree: Option<LevelFolderNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeriesDto {
    pub id: i64,
    pub title: String,
    pub source_type: String,
    pub description: Option<String>,
    pub cover_path: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub levels: Vec<LevelDto>,
    pub lesson_count: i64,
    pub completed_count: i64,
    pub sync_root: Option<String>,
    pub managed_root: Option<String>,
    pub auto_sync_enabled: bool,
    pub sync_interval_sec: i64,
    pub last_sync_at: Option<i64>,
    pub last_sync_status: Option<String>,
    pub last_sync_message: Option<String>,
    pub conflict_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetDto {
    pub id: i64,
    pub lesson_id: i64,
    pub asset_type: String,
    pub file_path: String,
    pub extracted_text: Option<String>,
    pub duration_ms: Option<i64>,
    pub created_at: i64,
    pub file_name: String,
    pub relative_path: Option<String>,
    pub size_bytes: i64,
    pub origin: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbSegmentDto {
    pub id: i64,
    pub asset_id: i64,
    pub label: Option<String>,
    pub start_ms: i64,
    pub end_ms: i64,
    pub repeat_count: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LessonDetailDto {
    pub lesson: LessonDto,
    pub level_id: i64,
    pub level_title: String,
    pub series_id: i64,
    pub series_title: String,
    pub assets: Vec<AssetDto>,
    pub segments: Vec<AbSegmentDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHitDto {
    pub asset_id: i64,
    pub lesson_id: i64,
    pub lesson_title: String,
    pub level_title: String,
    pub series_title: String,
    pub asset_type: String,
    pub extracted_text: String,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContinueLessonDto {
    pub lesson_id: i64,
    pub lesson_title: String,
    pub level_title: String,
    pub series_title: String,
    pub is_completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardOverview {
    pub review: ReviewStats,
    pub total_series: i64,
    pub total_lessons: i64,
    pub completed_lessons: i64,
    pub growing_tree: Option<ForestTreeDto>,
    pub history_trees: i64,
    pub active_session: Option<ActiveFocusSessionDto>,
    pub continue_lesson: Option<ContinueLessonDto>,
}

fn lesson_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<LessonDto, ApiError> {
    Ok(LessonDto {
        id: row.try_get("id")?,
        level_id: row.try_get("level_id")?,
        title: row.try_get("title")?,
        summary: row.try_get("summary")?,
        duration_ms: row.try_get("duration_ms")?,
        sort_order: row.try_get("sort_order")?,
        is_completed: row.try_get::<i64, _>("is_completed")? != 0,
        asset_count: row.try_get("asset_count")?,
        files: Vec::new(),
    })
}

async fn files_for_lesson(state: &AppState, lesson_id: i64) -> Result<Vec<AssetFileDto>, ApiError> {
    let rows = sqlx::query(
        r#"
        SELECT la.id, la.asset_type, la.file_path,
               cam.file_name, cam.relative_path, COALESCE(cam.size_bytes, 0) AS size_bytes,
               COALESCE(cam.origin, 'file') AS origin
          FROM lesson_assets la
          LEFT JOIN course_asset_meta cam ON cam.asset_id = la.id
         WHERE la.lesson_id = ?1
         ORDER BY CASE la.asset_type WHEN 'video' THEN 0 WHEN 'audio' THEN 1 WHEN 'subtitle' THEN 2 WHEN 'pdf' THEN 3 WHEN 'docx' THEN 4 ELSE 5 END, la.id
        "#,
    )
    .bind(lesson_id)
    .fetch_all(&state.pool)
    .await?;
    rows.iter()
        .map(|row| {
            let path: String = row.try_get("file_path")?;
            let stored_name: Option<String> = row.try_get("file_name")?;
            let file_name = stored_name
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| {
                    Path::new(&path)
                        .file_name()
                        .and_then(|value| value.to_str())
                        .unwrap_or("file")
                        .to_string()
                });
            Ok(AssetFileDto {
                id: row.try_get("id")?,
                file_name,
                asset_type: row.try_get("asset_type")?,
                relative_path: row.try_get("relative_path")?,
                size_bytes: row.try_get("size_bytes")?,
                origin: row.try_get("origin")?,
            })
        })
        .collect()
}

pub async fn course_tree(state: &AppState) -> Result<Vec<SeriesDto>, ApiError> {
    let series_rows = sqlx::query(
        r#"
        SELECT s.id, s.title, s.source_type, s.description, s.cover_path, s.created_at, s.updated_at,
               css.sync_root, css.managed_root, COALESCE(css.auto_sync_enabled, 0) AS auto_sync_enabled,
               COALESCE(css.sync_interval_sec, 900) AS sync_interval_sec, css.last_sync_at,
               css.last_sync_status, css.last_sync_message,
               (SELECT COUNT(1) FROM sync_conflicts sc WHERE sc.series_id = s.id) AS conflict_count
          FROM series s LEFT JOIN course_sync_settings css ON css.series_id = s.id
         ORDER BY s.id ASC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;
    let mut result = Vec::with_capacity(series_rows.len());
    for series_row in series_rows {
        let series_id: i64 = series_row.try_get("id")?;
        let level_rows = sqlx::query(
            r#"
            SELECT lv.id, lv.series_id, lv.level_code, lv.title, lv.sort_order,
                   lp.description, lp.cover_path
              FROM levels lv LEFT JOIN level_profiles lp ON lp.level_id = lv.id
             WHERE lv.series_id = ?1 ORDER BY lv.sort_order ASC, lv.id ASC
            "#,
        )
        .bind(series_id)
        .fetch_all(&state.pool)
        .await?;
        let mut levels = Vec::with_capacity(level_rows.len());
        let mut lesson_count = 0i64;
        let mut completed_count = 0i64;
        for level_row in level_rows {
            let level_id: i64 = level_row.try_get("id")?;
            let level_binding = get_level_binding(state, level_id).await?;
            let folder_tree = level_folder_tree(state, level_id).await?;
            let level_conflicts: i64 =
                sqlx::query_scalar("SELECT COUNT(1) FROM level_sync_conflicts WHERE level_id = ?1")
                    .bind(level_id)
                    .fetch_one(&state.pool)
                    .await?;
            let lesson_rows = sqlx::query(
                r#"
                SELECT l.id, l.level_id, l.title, l.summary, l.duration_ms, l.sort_order,
                       l.is_completed,
                       (SELECT COUNT(1) FROM lesson_assets la WHERE la.lesson_id = l.id) AS asset_count
                  FROM lessons l WHERE l.level_id = ?1 ORDER BY l.sort_order ASC, l.id ASC
                "#,
            )
            .bind(level_id)
            .fetch_all(&state.pool)
            .await?;
            let mut lessons = lesson_rows
                .iter()
                .map(lesson_from_row)
                .collect::<Result<Vec<_>, _>>()?;
            for lesson in &mut lessons {
                lesson.files = files_for_lesson(state, lesson.id).await?;
                lesson.asset_count = lesson.files.len() as i64;
            }
            lesson_count += lessons.len() as i64;
            completed_count += lessons.iter().filter(|lesson| lesson.is_completed).count() as i64;
            levels.push(LevelDto {
                id: level_id,
                series_id,
                level_code: level_row.try_get("level_code")?,
                title: level_row.try_get("title")?,
                description: level_row.try_get("description")?,
                cover_path: level_row.try_get("cover_path")?,
                sort_order: level_row.try_get("sort_order")?,
                external_root: level_binding.as_ref().map(|b| b.external_root.clone()),
                managed_root: level_binding.as_ref().map(|b| b.managed_root.clone()),
                auto_sync_enabled: level_binding.as_ref().is_some_and(|b| b.auto_sync_enabled),
                sync_interval_sec: level_binding
                    .as_ref()
                    .map(|b| b.sync_interval_sec)
                    .unwrap_or(900),
                last_sync_at: level_binding.as_ref().and_then(|b| b.last_sync_at),
                last_sync_status: level_binding
                    .as_ref()
                    .and_then(|b| b.last_sync_status.clone()),
                last_sync_message: level_binding
                    .as_ref()
                    .and_then(|b| b.last_sync_message.clone()),
                conflict_count: level_conflicts,
                folder_tree,
                lessons,
            });
        }
        result.push(SeriesDto {
            id: series_id,
            title: series_row.try_get("title")?,
            source_type: series_row.try_get("source_type")?,
            description: series_row.try_get("description")?,
            cover_path: series_row.try_get("cover_path")?,
            created_at: series_row.try_get("created_at")?,
            updated_at: series_row.try_get("updated_at")?,
            levels,
            lesson_count,
            completed_count,
            sync_root: series_row.try_get("sync_root")?,
            managed_root: series_row.try_get("managed_root")?,
            auto_sync_enabled: series_row.try_get::<i64, _>("auto_sync_enabled")? != 0,
            sync_interval_sec: series_row.try_get("sync_interval_sec")?,
            last_sync_at: series_row.try_get("last_sync_at")?,
            last_sync_status: series_row.try_get("last_sync_status")?,
            last_sync_message: series_row.try_get("last_sync_message")?,
            conflict_count: series_row.try_get("conflict_count")?,
        });
    }
    Ok(result)
}

pub async fn get_lesson_detail(
    state: &AppState,
    lesson_id: i64,
) -> Result<LessonDetailDto, ApiError> {
    let row = sqlx::query(
        r#"
        SELECT l.id, l.level_id, l.title, l.summary, l.duration_ms, l.sort_order,
               l.is_completed,
               (SELECT COUNT(1) FROM lesson_assets la WHERE la.lesson_id = l.id) AS asset_count,
               lv.title AS level_title, lv.series_id AS series_id, s.title AS series_title
          FROM lessons l
          JOIN levels lv ON lv.id = l.level_id
          JOIN series s ON s.id = lv.series_id
         WHERE l.id = ?1
        "#,
    )
    .bind(lesson_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::invalid_input(format!("lesson not found: {lesson_id}")))?;
    let mut lesson = lesson_from_row(&row)?;
    lesson.files = files_for_lesson(state, lesson.id).await?;
    lesson.asset_count = lesson.files.len() as i64;
    let level_title: String = row.try_get("level_title")?;
    let series_title: String = row.try_get("series_title")?;
    let series_id: i64 = row.try_get("series_id")?;
    let asset_rows = sqlx::query(
        r#"
        SELECT la.id, la.lesson_id, la.asset_type, la.file_path, la.extracted_text, la.duration_ms, la.created_at,
               cam.file_name, cam.relative_path, COALESCE(cam.size_bytes, 0) AS size_bytes,
               COALESCE(cam.origin, 'file') AS origin
          FROM lesson_assets la LEFT JOIN course_asset_meta cam ON cam.asset_id = la.id
         WHERE la.lesson_id = ?1
         ORDER BY CASE la.asset_type WHEN 'video' THEN 0 WHEN 'audio' THEN 1 WHEN 'subtitle' THEN 2 WHEN 'pdf' THEN 3 WHEN 'docx' THEN 4 ELSE 5 END, la.id ASC
        "#,
    )
    .bind(lesson_id)
    .fetch_all(&state.pool)
    .await?;
    let assets: Vec<AssetDto> = asset_rows
        .iter()
        .map(|asset| {
            let file_path: String = asset.try_get("file_path")?;
            let stored_name: Option<String> = asset.try_get("file_name")?;
            let file_name = stored_name
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| {
                    Path::new(&file_path)
                        .file_name()
                        .and_then(|value| value.to_str())
                        .unwrap_or("file")
                        .to_string()
                });
            Ok(AssetDto {
                id: asset.try_get("id")?,
                lesson_id: asset.try_get("lesson_id")?,
                asset_type: asset.try_get("asset_type")?,
                file_path,
                extracted_text: asset.try_get("extracted_text")?,
                duration_ms: asset.try_get("duration_ms")?,
                created_at: asset.try_get("created_at")?,
                file_name,
                relative_path: asset.try_get("relative_path")?,
                size_bytes: asset.try_get("size_bytes")?,
                origin: asset.try_get("origin")?,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    let mut segments = Vec::new();
    for asset in &assets {
        segments.extend(list_ab_segments(state, asset.id).await?);
    }
    Ok(LessonDetailDto {
        lesson,
        level_id: row.try_get("level_id")?,
        level_title,
        series_id,
        series_title,
        assets,
        segments,
    })
}

fn fts_query(raw: &str) -> Option<String> {
    let mut seen = HashSet::new();
    let tokens: Vec<String> = raw
        .split(|ch: char| !ch.is_alphanumeric() && ch != '\'')
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(|token| token.replace('\'', ""))
        .filter(|token| !token.is_empty())
        .filter(|token| seen.insert(token.to_lowercase()))
        .take(8)
        .map(|token| format!("\"{}\"*", token.replace('"', "\"\"")))
        .collect();
    (!tokens.is_empty()).then(|| tokens.join(" AND "))
}

fn char_slice_snippet(text: &str, query: &str) -> String {
    let normalized: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = normalized.to_lowercase();
    let query_lower = query.trim().to_lowercase();
    let char_count = normalized.chars().count();
    if char_count <= 190 {
        return normalized;
    }
    let byte_pos = lower.find(&query_lower);
    let anchor_chars = match byte_pos {
        Some(byte_pos) => lower[..byte_pos].chars().count().saturating_sub(48),
        None => 0,
    };
    let snippet: String = normalized.chars().skip(anchor_chars).take(170).collect();
    let has_more = anchor_chars + 170 < char_count;
    format!(
        "{}{}{}",
        if anchor_chars > 0 { "…" } else { "" },
        snippet.trim(),
        if has_more { "…" } else { "" }
    )
}

pub async fn search_course_text(
    state: &AppState,
    query: &str,
    limit: i64,
) -> Result<Vec<SearchHitDto>, ApiError> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let limit = limit.clamp(1, 100);
    let like = format!("%{}%", escape_like(query));
    let base = r#"
        SELECT la.id AS asset_id, la.lesson_id, l.title AS lesson_title,
               lv.title AS level_title, s.title AS series_title, la.asset_type, la.extracted_text
          FROM lesson_assets la
          JOIN lessons l ON l.id = la.lesson_id
          JOIN levels lv ON lv.id = l.level_id
          JOIN series s ON s.id = lv.series_id
    "#;
    let rows = if let Some(match_query) = fts_query(query) {
        let sql = format!(
            "{base} WHERE la.id IN (SELECT rowid FROM lesson_assets_fts WHERE lesson_assets_fts MATCH ?1) OR la.extracted_text LIKE ?2 ESCAPE '\\' OR l.title LIKE ?2 ESCAPE '\\' OR lv.title LIKE ?2 ESCAPE '\\' OR s.title LIKE ?2 ESCAPE '\\' ORDER BY la.id DESC LIMIT ?3"
        );
        sqlx::query(&sql)
            .bind(match_query)
            .bind(&like)
            .bind(limit)
            .fetch_all(&state.pool)
            .await?
    } else {
        let sql = format!(
            "{base} WHERE la.extracted_text LIKE ?1 ESCAPE '\\' OR l.title LIKE ?1 ESCAPE '\\' OR lv.title LIKE ?1 ESCAPE '\\' OR s.title LIKE ?1 ESCAPE '\\' ORDER BY la.id DESC LIMIT ?2"
        );
        sqlx::query(&sql)
            .bind(&like)
            .bind(limit)
            .fetch_all(&state.pool)
            .await?
    };
    rows.iter()
        .map(|row| {
            let text: Option<String> = row.try_get("extracted_text")?;
            let text = text.unwrap_or_default();
            Ok(SearchHitDto {
                asset_id: row.try_get("asset_id")?,
                lesson_id: row.try_get("lesson_id")?,
                lesson_title: row.try_get("lesson_title")?,
                level_title: row.try_get("level_title")?,
                series_title: row.try_get("series_title")?,
                asset_type: row.try_get("asset_type")?,
                snippet: char_slice_snippet(&text, query),
                extracted_text: text,
            })
        })
        .collect()
}

pub async fn list_ab_segments(
    state: &AppState,
    asset_id: i64,
) -> Result<Vec<AbSegmentDto>, ApiError> {
    let rows = sqlx::query(
        "SELECT id, asset_id, label, start_ms, end_ms, repeat_count, created_at FROM ab_segments WHERE asset_id = ?1 ORDER BY created_at DESC, id DESC",
    )
    .bind(asset_id)
    .fetch_all(&state.pool)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(AbSegmentDto {
                id: row.try_get("id")?,
                asset_id: row.try_get("asset_id")?,
                label: row.try_get("label")?,
                start_ms: row.try_get("start_ms")?,
                end_ms: row.try_get("end_ms")?,
                repeat_count: row.try_get("repeat_count")?,
                created_at: row.try_get("created_at")?,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateAbSegmentInput {
    pub asset_id: i64,
    pub label: Option<String>,
    pub start_ms: i64,
    pub end_ms: i64,
}

fn format_time_ms(ms: i64) -> String {
    let total_seconds = ms.max(0) / 1000;
    format!("{}:{:02}", total_seconds / 60, total_seconds % 60)
}

pub async fn create_ab_segment(
    state: &AppState,
    input: CreateAbSegmentInput,
) -> Result<AbSegmentDto, ApiError> {
    if input.start_ms < 0 || input.end_ms <= input.start_ms {
        return Err(ApiError::invalid_input("B must be later than A"));
    }
    if input.end_ms - input.start_ms < 200 {
        return Err(ApiError::invalid_input(
            "AB segment must be at least 200 ms long",
        ));
    }
    let _guard = state.write_lock.lock().await;
    let asset_type_exists: i64 = sqlx::query_scalar(
        "SELECT COUNT(1) FROM lesson_assets WHERE id = ?1 AND asset_type IN ('audio','video')",
    )
    .bind(input.asset_id)
    .fetch_one(&state.pool)
    .await?;
    if asset_type_exists == 0 {
        return Err(ApiError::invalid_input(
            "AB segments require an existing audio or video asset",
        ));
    }
    let now = Utc::now().timestamp();
    let label = input
        .label
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            format!(
                "{} – {}",
                format_time_ms(input.start_ms),
                format_time_ms(input.end_ms)
            )
        });
    let result = sqlx::query(
        "INSERT INTO ab_segments (asset_id, label, start_ms, end_ms, repeat_count, created_at) VALUES (?1, ?2, ?3, ?4, 0, ?5)",
    )
    .bind(input.asset_id)
    .bind(&label)
    .bind(input.start_ms)
    .bind(input.end_ms)
    .bind(now)
    .execute(&state.pool)
    .await?;
    Ok(AbSegmentDto {
        id: result.last_insert_rowid(),
        asset_id: input.asset_id,
        label: Some(label),
        start_ms: input.start_ms,
        end_ms: input.end_ms,
        repeat_count: 0,
        created_at: now,
    })
}

pub async fn increment_ab_repeat(state: &AppState, segment_id: i64) -> Result<i64, ApiError> {
    let _guard = state.write_lock.lock().await;
    let result =
        sqlx::query("UPDATE ab_segments SET repeat_count = repeat_count + 1 WHERE id = ?1")
            .bind(segment_id)
            .execute(&state.pool)
            .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::invalid_input(format!(
            "AB segment not found: {segment_id}"
        )));
    }
    sqlx::query_scalar("SELECT repeat_count FROM ab_segments WHERE id = ?1")
        .bind(segment_id)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::from)
}

pub async fn delete_ab_segment(state: &AppState, segment_id: i64) -> Result<(), ApiError> {
    let _guard = state.write_lock.lock().await;
    sqlx::query("DELETE FROM ab_segments WHERE id = ?1")
        .bind(segment_id)
        .execute(&state.pool)
        .await?;
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
pub struct SetLessonCompletedInput {
    pub lesson_id: i64,
    pub completed: bool,
}

pub async fn set_lesson_completed(
    state: &AppState,
    input: SetLessonCompletedInput,
) -> Result<LessonDto, ApiError> {
    let _guard = state.write_lock.lock().await;
    let result = sqlx::query("UPDATE lessons SET is_completed = ?1 WHERE id = ?2")
        .bind(i64::from(input.completed))
        .bind(input.lesson_id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::invalid_input(format!(
            "lesson not found: {}",
            input.lesson_id
        )));
    }
    drop(_guard);
    let detail = get_lesson_detail(state, input.lesson_id).await?;
    Ok(detail.lesson)
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateSeriesInput {
    pub title: String,
    pub description: Option<String>,
    #[serde(default)]
    pub source_type: Option<String>,
}

pub async fn create_series(state: &AppState, input: CreateSeriesInput) -> Result<i64, ApiError> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(ApiError::invalid_input("series title must not be empty"));
    }
    let source_type = input.source_type.as_deref().unwrap_or("custom");
    if !matches!(source_type, "custom" | "little_fox") {
        return Err(ApiError::invalid_input(
            "source_type must be custom or little_fox",
        ));
    }
    let _guard = state.write_lock.lock().await;
    let now = Utc::now().timestamp();
    let result = sqlx::query(
        "INSERT INTO series (title, source_type, description, cover_path, created_at, updated_at) VALUES (?1, ?2, ?3, NULL, ?4, ?4)",
    )
    .bind(title)
    .bind(source_type)
    .bind(input.description.as_deref().map(str::trim).filter(|value| !value.is_empty()))
    .bind(now)
    .execute(&state.pool)
    .await?;
    Ok(result.last_insert_rowid())
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateSeriesInput {
    pub id: i64,
    pub title: String,
    pub description: Option<String>,
}

pub async fn update_series(state: &AppState, input: UpdateSeriesInput) -> Result<(), ApiError> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(ApiError::invalid_input("series title must not be empty"));
    }
    let _guard = state.write_lock.lock().await;
    let result = sqlx::query(
        "UPDATE series SET title = ?1, description = ?2, updated_at = ?3 WHERE id = ?4",
    )
    .bind(title)
    .bind(
        input
            .description
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty()),
    )
    .bind(Utc::now().timestamp())
    .bind(input.id)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::invalid_input(format!(
            "series not found: {}",
            input.id
        )));
    }
    Ok(())
}

pub async fn delete_series(state: &AppState, series_id: i64) -> Result<(), ApiError> {
    let _guard = state.write_lock.lock().await;
    let result = sqlx::query("DELETE FROM series WHERE id = ?1")
        .bind(series_id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::invalid_input(format!(
            "series not found: {series_id}"
        )));
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateLevelInput {
    pub series_id: i64,
    pub level_code: String,
    pub title: String,
    pub sort_order: Option<i64>,
}

pub async fn create_level(state: &AppState, input: CreateLevelInput) -> Result<i64, ApiError> {
    let code = input.level_code.trim();
    let title = input.title.trim();
    if code.is_empty() || title.is_empty() {
        return Err(ApiError::invalid_input(
            "level_code and title must not be empty",
        ));
    }
    let _guard = state.write_lock.lock().await;
    let sort_order = match input.sort_order {
        Some(value) => value,
        None => {
            sqlx::query_scalar(
                "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM levels WHERE series_id = ?1",
            )
            .bind(input.series_id)
            .fetch_one(&state.pool)
            .await?
        }
    };
    let result = sqlx::query(
        "INSERT INTO levels (series_id, level_code, title, sort_order) VALUES (?1, ?2, ?3, ?4)",
    )
    .bind(input.series_id)
    .bind(code)
    .bind(title)
    .bind(sort_order)
    .execute(&state.pool)
    .await?;
    Ok(result.last_insert_rowid())
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateLevelInput {
    pub id: i64,
    pub title: String,
    pub sort_order: i64,
}

pub async fn update_level(state: &AppState, input: UpdateLevelInput) -> Result<(), ApiError> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(ApiError::invalid_input("level title must not be empty"));
    }
    let _guard = state.write_lock.lock().await;
    let result = sqlx::query("UPDATE levels SET title = ?1, sort_order = ?2 WHERE id = ?3")
        .bind(title)
        .bind(input.sort_order)
        .bind(input.id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::invalid_input(format!(
            "level not found: {}",
            input.id
        )));
    }
    Ok(())
}

pub async fn delete_level(state: &AppState, level_id: i64) -> Result<(), ApiError> {
    let _guard = state.write_lock.lock().await;
    let result = sqlx::query("DELETE FROM levels WHERE id = ?1")
        .bind(level_id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::invalid_input(format!(
            "level not found: {level_id}"
        )));
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateLessonInput {
    pub level_id: i64,
    pub title: String,
    pub summary: Option<String>,
    pub duration_ms: Option<i64>,
    pub sort_order: Option<i64>,
}

pub async fn create_lesson(state: &AppState, input: CreateLessonInput) -> Result<i64, ApiError> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(ApiError::invalid_input("lesson title must not be empty"));
    }
    let _guard = state.write_lock.lock().await;
    let sort_order = match input.sort_order {
        Some(value) => value,
        None => {
            sqlx::query_scalar(
                "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM lessons WHERE level_id = ?1",
            )
            .bind(input.level_id)
            .fetch_one(&state.pool)
            .await?
        }
    };
    let result = sqlx::query(
        "INSERT INTO lessons (level_id, title, summary, duration_ms, sort_order, is_completed, created_at) VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6)",
    )
    .bind(input.level_id)
    .bind(title)
    .bind(input.summary.as_deref().map(str::trim).filter(|value| !value.is_empty()))
    .bind(input.duration_ms.unwrap_or(0).max(0))
    .bind(sort_order)
    .bind(Utc::now().timestamp())
    .execute(&state.pool)
    .await?;
    Ok(result.last_insert_rowid())
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateLessonInput {
    pub id: i64,
    pub title: String,
    pub summary: Option<String>,
    pub sort_order: i64,
}

pub async fn update_lesson(state: &AppState, input: UpdateLessonInput) -> Result<(), ApiError> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(ApiError::invalid_input("lesson title must not be empty"));
    }
    let _guard = state.write_lock.lock().await;
    let result =
        sqlx::query("UPDATE lessons SET title = ?1, summary = ?2, sort_order = ?3 WHERE id = ?4")
            .bind(title)
            .bind(
                input
                    .summary
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty()),
            )
            .bind(input.sort_order)
            .bind(input.id)
            .execute(&state.pool)
            .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::invalid_input(format!(
            "lesson not found: {}",
            input.id
        )));
    }
    Ok(())
}

pub async fn delete_lesson(state: &AppState, lesson_id: i64) -> Result<(), ApiError> {
    let _guard = state.write_lock.lock().await;
    let result = sqlx::query("DELETE FROM lessons WHERE id = ?1")
        .bind(lesson_id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::invalid_input(format!(
            "lesson not found: {lesson_id}"
        )));
    }
    Ok(())
}

pub async fn dashboard_overview(state: &AppState) -> Result<DashboardOverview, ApiError> {
    let review = review_stats(state).await?;
    let total_series: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM series")
        .fetch_one(&state.pool)
        .await?;
    let total_lessons: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM lessons")
        .fetch_one(&state.pool)
        .await?;
    let completed_lessons: i64 =
        sqlx::query_scalar("SELECT COUNT(1) FROM lessons WHERE is_completed = 1")
            .fetch_one(&state.pool)
            .await?;
    let forest = forest_overview(state).await?;
    let continue_row = sqlx::query(
        r#"
        SELECT l.id AS lesson_id, l.title AS lesson_title, lv.title AS level_title,
               s.title AS series_title, l.is_completed
          FROM lessons l
          JOIN levels lv ON lv.id = l.level_id
          JOIN series s ON s.id = lv.series_id
         ORDER BY l.is_completed ASC, s.id ASC, lv.sort_order ASC, l.sort_order ASC, l.id ASC
         LIMIT 1
        "#,
    )
    .fetch_optional(&state.pool)
    .await?;
    let continue_lesson = continue_row
        .map(|row| {
            Ok::<ContinueLessonDto, ApiError>(ContinueLessonDto {
                lesson_id: row.try_get("lesson_id")?,
                lesson_title: row.try_get("lesson_title")?,
                level_title: row.try_get("level_title")?,
                series_title: row.try_get("series_title")?,
                is_completed: row.try_get::<i64, _>("is_completed")? != 0,
            })
        })
        .transpose()?;
    Ok(DashboardOverview {
        review,
        total_series,
        total_lessons,
        completed_lessons,
        history_trees: forest.history.len() as i64,
        growing_tree: forest.growing,
        active_session: forest.active_session,
        continue_lesson,
    })
}

pub async fn get_series_or_error(state: &AppState, series_id: i64) -> Result<SeriesDto, ApiError> {
    course_tree(state)
        .await?
        .into_iter()
        .find(|series| series.id == series_id)
        .ok_or_else(|| {
            ApiError::new(
                ErrorCode::ErrInvalidInput,
                format!("series not found: {series_id}"),
                false,
            )
        })
}
