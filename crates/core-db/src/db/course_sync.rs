use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::Row;

use crate::error::{ApiError, ErrorCode};
use crate::ingest::{
    asset_type_for_extension, extract_text_for_path, file_extension_lower, is_supported_path,
};
use crate::state::AppState;

const MIN_SYNC_INTERVAL_SEC: i64 = 60;
const MAX_SYNC_INTERVAL_SEC: i64 = 7 * 24 * 3600;
const MAX_BATCH_FILES: usize = 500;
const MAX_COVER_BYTES: u64 = 12 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CourseSyncSettings {
    pub series_id: i64,
    pub sync_root: Option<String>,
    pub managed_root: Option<String>,
    pub auto_sync_enabled: bool,
    pub sync_interval_sec: i64,
    pub last_sync_at: Option<i64>,
    pub last_sync_status: Option<String>,
    pub last_sync_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConflictDto {
    pub id: i64,
    pub series_id: i64,
    pub relative_path: String,
    pub kind: String,
    pub external_exists: bool,
    pub managed_exists: bool,
    pub external_checksum: Option<String>,
    pub managed_checksum: Option<String>,
    pub external_size: i64,
    pub managed_size: i64,
    pub external_mtime: Option<i64>,
    pub managed_mtime: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SyncResult {
    pub series_id: i64,
    pub status: String,
    pub added: usize,
    pub updated: usize,
    pub deleted: usize,
    pub renamed: usize,
    pub pushed: usize,
    pub pulled: usize,
    pub conflicts: Vec<SyncConflictDto>,
    pub synced_at: i64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchUploadOutput {
    pub series_id: i64,
    pub lesson_ids: Vec<i64>,
    pub lessons_created: Vec<i64>,
    pub files_added: usize,
    pub sync_recommended: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameAssetOutput {
    pub asset_id: i64,
    pub series_id: i64,
    pub file_name: String,
    pub relative_path: String,
    pub written_to_source: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConfigureAutoSyncInput {
    pub series_id: i64,
    pub auto_sync_enabled: bool,
    pub sync_interval_sec: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ResolveConflictInput {
    pub conflict_id: i64,
    pub choice: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateLevelDetailsInput {
    pub id: i64,
    pub title: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AddFilesToLevelInput {
    pub level_id: i64,
    pub file_paths: Vec<String>,
}

#[derive(Debug, Clone)]
struct FsFileInfo {
    rel: String,
    abs: PathBuf,
    checksum: String,
    size: i64,
    mtime: i64,
}

#[derive(Debug, Clone)]
struct AssetRecord {
    asset_id: i64,
    level_id: i64,
    lesson_id: i64,
    asset_type: String,
    file_path: PathBuf,
    relative_path: Option<String>,
    file_name: String,
    checksum: Option<String>,
    last_synced_at: Option<i64>,
}

#[derive(Debug, Clone)]
struct LevelLight {
    id: i64,
    level_code: String,
    title: String,
}

#[derive(Debug, Clone)]
struct LessonLight {
    id: i64,
    level_id: i64,
    title: String,
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::new(ErrorCode::ErrInvalidInput, message, false)
}

fn io_error(context: &str, error: impl std::fmt::Display) -> ApiError {
    ApiError::new(
        ErrorCode::ErrIngestParse,
        format!("{context}: {error}"),
        false,
    )
}

fn unix_now() -> i64 {
    Utc::now().timestamp()
}

fn modified_unix(metadata: &fs::Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

pub fn sha256_file(path: &Path) -> Result<String, ApiError> {
    let mut file = File::open(path).map_err(|error| io_error("无法读取文件", error))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| io_error("计算校验和失败", error))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn file_info(_root: &Path, path: &Path, rel: String) -> Result<FsFileInfo, ApiError> {
    let metadata = fs::metadata(path).map_err(|error| io_error("读取文件元数据失败", error))?;
    Ok(FsFileInfo {
        rel,
        abs: path.to_path_buf(),
        checksum: sha256_file(path)?,
        size: metadata.len() as i64,
        mtime: modified_unix(&metadata),
    })
}

fn normalize_stored_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn collect_supported_files(
    root: &Path,
    dir: &Path,
    output: &mut BTreeMap<String, FsFileInfo>,
) -> Result<(), ApiError> {
    if !dir.exists() {
        return Ok(());
    }
    let mut entries = fs::read_dir(dir)
        .map_err(|error| io_error("读取同步目录失败", error))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| io_error("读取同步目录失败", error))?;
    entries.sort_by_key(|entry| entry.path());
    for entry in entries {
        let file_type = entry
            .file_type()
            .map_err(|error| io_error("读取文件类型失败", error))?;
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        if file_type.is_dir() {
            collect_supported_files(root, &path, output)?;
        } else if file_type.is_file() && is_supported_path(&path) {
            let relative = path
                .strip_prefix(root)
                .map_err(|_| invalid("文件不在同步根目录内"))?;
            let rel = normalize_stored_path(relative);
            let info = file_info(root, &path, rel.clone())?;
            output.insert(rel, info);
        }
    }
    Ok(())
}

fn scan_root(root: &Path) -> Result<BTreeMap<String, FsFileInfo>, ApiError> {
    let mut result = BTreeMap::new();
    collect_supported_files(root, root, &mut result)?;
    Ok(result)
}

fn sanitize_component(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|ch| {
            if ch == '/' || ch == '\\' || ch == ':' || ch.is_control() {
                '-'
            } else {
                ch
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches(['.', ' ']).to_string();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned
    }
}

fn normalize_key(raw: &str) -> String {
    raw.chars()
        .flat_map(char::to_lowercase)
        .map(|ch| if ch.is_alphanumeric() { ch } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn clean_display_title(raw: &str) -> String {
    let replaced = raw.replace(['_', '-'], " ");
    let cleaned = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() {
        "Lesson".to_string()
    } else {
        cleaned
    }
}

fn normalized_asset_stem(path: &Path) -> String {
    let mut stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("lesson")
        .trim()
        .to_string();
    loop {
        let lower = stem.to_lowercase();
        let suffix = [
            ".en", ".eng", ".zh", ".chs", ".cht", ".us", ".uk", "_en", "_zh",
        ]
        .iter()
        .find(|suffix| lower.ends_with(**suffix))
        .copied();
        match suffix {
            Some(suffix) if stem.len() > suffix.len() => stem.truncate(stem.len() - suffix.len()),
            _ => break,
        }
    }
    stem
}

fn is_generic_stem(stem: &str) -> bool {
    let lower = normalize_key(stem);
    matches!(
        lower.as_str(),
        "video"
            | "audio"
            | "subtitle"
            | "subtitles"
            | "caption"
            | "captions"
            | "transcript"
            | "transcripts"
            | "track"
            | "lesson"
            | "main"
            | "index"
            | "document"
            | "documents"
            | "notes"
            | "text"
            | "texts"
            | "study"
            | "material"
            | "materials"
    )
}

fn relative_path_for(root: &Path, path: &Path) -> Option<String> {
    path.strip_prefix(root).ok().map(normalize_stored_path)
}

async fn read_sync_settings(
    state: &AppState,
    series_id: i64,
) -> Result<Option<CourseSyncSettings>, ApiError> {
    let row = sqlx::query(
        "SELECT series_id, sync_root, managed_root, auto_sync_enabled, sync_interval_sec, last_sync_at, last_sync_status, last_sync_message FROM course_sync_settings WHERE series_id = ?1",
    )
    .bind(series_id)
    .fetch_optional(&state.pool)
    .await?;
    row.map(|row| {
        Ok(CourseSyncSettings {
            series_id,
            sync_root: row.try_get("sync_root")?,
            managed_root: row.try_get("managed_root")?,
            auto_sync_enabled: row.try_get::<i64, _>("auto_sync_enabled")? != 0,
            sync_interval_sec: row.try_get("sync_interval_sec")?,
            last_sync_at: row.try_get("last_sync_at")?,
            last_sync_status: row.try_get("last_sync_status")?,
            last_sync_message: row.try_get("last_sync_message")?,
        })
    })
    .transpose()
}

pub async fn get_course_sync_settings(
    state: &AppState,
    series_id: i64,
) -> Result<Option<CourseSyncSettings>, ApiError> {
    read_sync_settings(state, series_id).await
}

/// Create the application-managed mirror for a course. Legacy assets outside
/// the mirror are copied into a canonical Level/Lesson directory tree once.
pub async fn ensure_course_workspace(
    state: &AppState,
    series_id: i64,
    library_root: &Path,
) -> Result<CourseSyncSettings, ApiError> {
    let _guard = state.write_lock.lock().await;
    if let Some(existing) = read_sync_settings(state, series_id).await? {
        if existing
            .managed_root
            .as_ref()
            .is_some_and(|root| !root.is_empty())
        {
            return Ok(existing);
        }
    }
    let exists: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM series WHERE id = ?1")
        .bind(series_id)
        .fetch_one(&state.pool)
        .await?;
    if exists == 0 {
        return Err(invalid(format!("series not found: {series_id}")));
    }
    let managed_root = library_root
        .join("courses")
        .join(format!("series-{series_id}"));
    fs::create_dir_all(&managed_root).map_err(|error| io_error("创建课程受管目录失败", error))?;
    let rows = sqlx::query(
        r#"
        SELECT la.id, la.file_path, la.extracted_text, lv.level_code, l.title AS lesson_title
          FROM lesson_assets la
          JOIN lessons l ON l.id = la.lesson_id
          JOIN levels lv ON lv.id = l.level_id
         WHERE lv.series_id = ?1
         ORDER BY la.id ASC
        "#,
    )
    .bind(series_id)
    .fetch_all(&state.pool)
    .await?;
    let now = unix_now();
    let mut used_paths: HashSet<String> = HashSet::new();
    for row in rows {
        let asset_id: i64 = row.try_get("id")?;
        let source = PathBuf::from(row.try_get::<String, _>("file_path")?);
        if !source.is_file() {
            continue;
        }
        let level_code: String = row.try_get("level_code")?;
        let lesson_title: String = row.try_get("lesson_title")?;
        let original_name = source
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("file")
            .to_string();
        let level_dir = sanitize_component(&level_code, "level");
        let lesson_dir = sanitize_component(&lesson_title, &format!("lesson-{asset_id}"));
        let mut rel = format!("{level_dir}/{lesson_dir}/{original_name}");
        if used_paths.contains(&rel) {
            let path = Path::new(&original_name);
            let ext = path
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or("");
            let stem = path
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or("file");
            let unique = if ext.is_empty() {
                format!("{stem}-{asset_id}")
            } else {
                format!("{stem}-{asset_id}.{ext}")
            };
            rel = format!("{level_dir}/{lesson_dir}/{unique}");
        }
        used_paths.insert(rel.clone());
        let destination = managed_root.join(&rel);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| io_error("创建课程受管目录失败", error))?;
        }
        if source != destination {
            fs::copy(&source, &destination)
                .map_err(|error| io_error("迁移素材到课程受管目录失败", error))?;
        }
        let metadata =
            fs::metadata(&destination).map_err(|error| io_error("读取受管素材失败", error))?;
        let checksum = sha256_file(&destination)?;
        let file_name = destination
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("file")
            .to_string();
        sqlx::query("UPDATE lesson_assets SET file_path = ?1 WHERE id = ?2")
            .bind(destination.to_string_lossy().to_string())
            .bind(asset_id)
            .execute(&state.pool)
            .await?;
        sqlx::query(
            r#"
            INSERT INTO course_asset_meta
                (asset_id, series_id, relative_path, file_name, checksum, size_bytes, mtime, origin, last_synced_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'legacy', NULL)
            ON CONFLICT(asset_id) DO UPDATE SET
                relative_path = excluded.relative_path, file_name = excluded.file_name,
                checksum = excluded.checksum, size_bytes = excluded.size_bytes, mtime = excluded.mtime
            "#,
        )
        .bind(asset_id)
        .bind(series_id)
        .bind(&rel)
        .bind(&file_name)
        .bind(checksum)
        .bind(metadata.len() as i64)
        .bind(modified_unix(&metadata))
        .execute(&state.pool)
        .await?;
    }
    let managed_text = managed_root.to_string_lossy().to_string();
    sqlx::query(
        r#"
        INSERT INTO course_sync_settings
            (series_id, sync_root, managed_root, auto_sync_enabled, sync_interval_sec, last_sync_status, last_sync_message, updated_at)
        VALUES (?1, NULL, ?2, 0, 900, 'idle', '已创建应用受管目录', ?3)
        ON CONFLICT(series_id) DO UPDATE SET managed_root = excluded.managed_root, updated_at = excluded.updated_at
        "#,
    )
    .bind(series_id)
    .bind(&managed_text)
    .bind(now)
    .execute(&state.pool)
    .await?;
    Ok(CourseSyncSettings {
        series_id,
        sync_root: None,
        managed_root: Some(managed_text),
        auto_sync_enabled: false,
        sync_interval_sec: 900,
        last_sync_at: None,
        last_sync_status: Some("idle".to_string()),
        last_sync_message: Some("已创建应用受管目录".to_string()),
    })
}

pub async fn ensure_all_course_workspaces(
    state: &AppState,
    library_root: &Path,
) -> Result<(), ApiError> {
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM series ORDER BY id")
        .fetch_all(&state.pool)
        .await?;
    for id in ids {
        ensure_course_workspace(state, id, library_root).await?;
    }
    Ok(())
}

pub async fn create_series_in_library(
    state: &AppState,
    input: crate::db::courses::CreateSeriesInput,
    library_root: &Path,
) -> Result<i64, ApiError> {
    let id = crate::db::courses::create_series(state, input).await?;
    ensure_course_workspace(state, id, library_root).await?;
    Ok(id)
}

pub async fn link_course_folder(
    state: &AppState,
    series_id: i64,
    source_path: &str,
    library_root: &Path,
) -> Result<CourseSyncSettings, ApiError> {
    ensure_course_workspace(state, series_id, library_root).await?;
    let source = fs::canonicalize(PathBuf::from(source_path.trim()))
        .map_err(|error| invalid(format!("无法打开要同步的文件夹: {error}")))?;
    if !source.is_dir() {
        return Err(invalid("同步源必须是文件夹"));
    }
    let mut settings = ensure_course_workspace(state, series_id, library_root).await?;
    let managed = PathBuf::from(settings.managed_root.as_deref().unwrap_or_default());
    let managed_canonical = fs::canonicalize(&managed).unwrap_or(managed);
    if source == managed_canonical
        || source.starts_with(&managed_canonical)
        || managed_canonical.starts_with(&source)
    {
        return Err(invalid("外部同步文件夹不能与课程受管目录互相包含"));
    }
    let _guard = state.write_lock.lock().await;
    let source_text = source.to_string_lossy().to_string();
    let duplicate: i64 = sqlx::query_scalar(
        "SELECT COUNT(1) FROM course_sync_settings WHERE series_id <> ?1 AND sync_root = ?2",
    )
    .bind(series_id)
    .bind(&source_text)
    .fetch_one(&state.pool)
    .await?;
    if duplicate > 0 {
        return Err(invalid("该文件夹已经绑定到另一门课程"));
    }
    sqlx::query(
        "UPDATE course_sync_settings SET sync_root = ?1, updated_at = ?2 WHERE series_id = ?3",
    )
    .bind(&source_text)
    .bind(unix_now())
    .bind(series_id)
    .execute(&state.pool)
    .await?;
    settings.sync_root = Some(source_text);
    Ok(settings)
}

pub async fn configure_auto_sync(
    state: &AppState,
    input: ConfigureAutoSyncInput,
) -> Result<CourseSyncSettings, ApiError> {
    if !(MIN_SYNC_INTERVAL_SEC..=MAX_SYNC_INTERVAL_SEC).contains(&input.sync_interval_sec) {
        return Err(invalid("自动同步间隔必须在 60 秒到 7 天之间"));
    }
    let _guard = state.write_lock.lock().await;
    let exists: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM series WHERE id = ?1")
        .bind(input.series_id)
        .fetch_one(&state.pool)
        .await?;
    if exists == 0 {
        return Err(invalid(format!("series not found: {}", input.series_id)));
    }
    let now = unix_now();
    sqlx::query(
        r#"
        INSERT INTO course_sync_settings
            (series_id, sync_root, managed_root, auto_sync_enabled, sync_interval_sec, last_sync_status, last_sync_message, updated_at)
        VALUES (?1, NULL, NULL, ?2, ?3, 'idle', '自动同步设置已更新', ?4)
        ON CONFLICT(series_id) DO UPDATE SET
            auto_sync_enabled = excluded.auto_sync_enabled,
            sync_interval_sec = excluded.sync_interval_sec,
            updated_at = excluded.updated_at
        "#,
    )
    .bind(input.series_id)
    .bind(i64::from(input.auto_sync_enabled))
    .bind(input.sync_interval_sec)
    .bind(now)
    .execute(&state.pool)
    .await?;
    drop(_guard);
    read_sync_settings(state, input.series_id)
        .await?
        .ok_or_else(|| ApiError::internal("auto sync settings were not persisted"))
}

pub async fn list_sync_conflicts(
    state: &AppState,
    series_id: i64,
) -> Result<Vec<SyncConflictDto>, ApiError> {
    let rows = sqlx::query(
        r#"
        SELECT id, series_id, relative_path, kind, external_exists, managed_exists,
               external_checksum, managed_checksum, external_size, managed_size,
               external_mtime, managed_mtime, created_at
          FROM sync_conflicts WHERE series_id = ?1 ORDER BY relative_path ASC
        "#,
    )
    .bind(series_id)
    .fetch_all(&state.pool)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(SyncConflictDto {
                id: row.try_get("id")?,
                series_id,
                relative_path: row.try_get("relative_path")?,
                kind: row.try_get("kind")?,
                external_exists: row.try_get::<i64, _>("external_exists")? != 0,
                managed_exists: row.try_get::<i64, _>("managed_exists")? != 0,
                external_checksum: row.try_get("external_checksum")?,
                managed_checksum: row.try_get("managed_checksum")?,
                external_size: row.try_get("external_size")?,
                managed_size: row.try_get("managed_size")?,
                external_mtime: row.try_get("external_mtime")?,
                managed_mtime: row.try_get("managed_mtime")?,
                created_at: row.try_get("created_at")?,
            })
        })
        .collect()
}

fn validate_cover_source(source: &str) -> Result<PathBuf, ApiError> {
    let path = PathBuf::from(source.trim());
    if !path.is_file() {
        return Err(invalid("封面文件不存在"));
    }
    let ext = file_extension_lower(&path).unwrap_or_default();
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
        return Err(invalid("封面仅支持 PNG、JPG、WEBP 或 GIF"));
    }
    let size = fs::metadata(&path)
        .map_err(|error| io_error("读取封面失败", error))?
        .len();
    if size > MAX_COVER_BYTES {
        return Err(invalid("封面图片不能超过 12 MB"));
    }
    Ok(path)
}

fn copy_cover(app_data: &Path, prefix: &str, source: &Path) -> Result<PathBuf, ApiError> {
    let covers = app_data.join("library").join("covers");
    fs::create_dir_all(&covers).map_err(|error| io_error("创建封面目录失败", error))?;
    let ext = file_extension_lower(source).unwrap_or_else(|| "png".to_string());
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let target = covers.join(format!("{prefix}-{nonce}.{ext}"));
    fs::copy(source, &target).map_err(|error| io_error("保存封面失败", error))?;
    Ok(target)
}

fn remove_managed_cover(app_data: &Path, old: Option<&str>) {
    if let Some(old) = old {
        let path = PathBuf::from(old);
        let covers = app_data.join("library").join("covers");
        if path.starts_with(&covers) {
            let _ = fs::remove_file(path);
        }
    }
}

pub async fn set_series_cover(
    state: &AppState,
    series_id: i64,
    source_path: Option<&str>,
    app_data: &Path,
) -> Result<Option<String>, ApiError> {
    let _guard = state.write_lock.lock().await;
    let row = sqlx::query("SELECT cover_path FROM series WHERE id = ?1")
        .bind(series_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| invalid(format!("series not found: {series_id}")))?;
    let old: Option<String> = row.try_get("cover_path")?;
    let new_path = match source_path.filter(|value| !value.trim().is_empty()) {
        Some(source) => Some(copy_cover(
            app_data,
            &format!("series-{series_id}"),
            &validate_cover_source(source)?,
        )?),
        None => None,
    };
    let new_text = new_path.map(|path| path.to_string_lossy().to_string());
    sqlx::query("UPDATE series SET cover_path = ?1, updated_at = ?2 WHERE id = ?3")
        .bind(&new_text)
        .bind(unix_now())
        .bind(series_id)
        .execute(&state.pool)
        .await?;
    remove_managed_cover(app_data, old.as_deref());
    Ok(new_text)
}

pub async fn set_level_cover(
    state: &AppState,
    level_id: i64,
    source_path: Option<&str>,
    app_data: &Path,
) -> Result<Option<String>, ApiError> {
    let _guard = state.write_lock.lock().await;
    let exists: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM levels WHERE id = ?1")
        .bind(level_id)
        .fetch_one(&state.pool)
        .await?;
    if exists == 0 {
        return Err(invalid(format!("level not found: {level_id}")));
    }
    let old: Option<String> =
        sqlx::query_scalar("SELECT cover_path FROM level_profiles WHERE level_id = ?1")
            .bind(level_id)
            .fetch_optional(&state.pool)
            .await?
            .flatten();
    let new_path = match source_path.filter(|value| !value.trim().is_empty()) {
        Some(source) => Some(copy_cover(
            app_data,
            &format!("level-{level_id}"),
            &validate_cover_source(source)?,
        )?),
        None => None,
    };
    let new_text = new_path.map(|path| path.to_string_lossy().to_string());
    sqlx::query(
        r#"
        INSERT INTO level_profiles (level_id, description, cover_path, updated_at)
        VALUES (?1, NULL, ?2, ?3)
        ON CONFLICT(level_id) DO UPDATE SET cover_path = excluded.cover_path, updated_at = excluded.updated_at
        "#,
    )
    .bind(level_id)
    .bind(&new_text)
    .bind(unix_now())
    .execute(&state.pool)
    .await?;
    remove_managed_cover(app_data, old.as_deref());
    Ok(new_text)
}

pub async fn update_level_details(
    state: &AppState,
    input: UpdateLevelDetailsInput,
) -> Result<(), ApiError> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(invalid("级别名称不能为空"));
    }
    let _guard = state.write_lock.lock().await;
    let result = sqlx::query("UPDATE levels SET title = ?1 WHERE id = ?2")
        .bind(title)
        .bind(input.id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(invalid(format!("level not found: {}", input.id)));
    }
    let description = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    sqlx::query(
        r#"
        INSERT INTO level_profiles (level_id, description, cover_path, updated_at)
        VALUES (?1, ?2, NULL, ?3)
        ON CONFLICT(level_id) DO UPDATE SET description = excluded.description, updated_at = excluded.updated_at
        "#,
    )
    .bind(input.id)
    .bind(description)
    .bind(unix_now())
    .execute(&state.pool)
    .await?;
    Ok(())
}

fn unique_upload_name(file_name: &str, used: &mut HashSet<String>) -> String {
    if used.insert(file_name.to_lowercase()) {
        return file_name.to_string();
    }
    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("file");
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    for index in 2..10_000 {
        let candidate = if ext.is_empty() {
            format!("{stem}-{index}")
        } else {
            format!("{stem}-{index}.{ext}")
        };
        if used.insert(candidate.to_lowercase()) {
            return candidate;
        }
    }
    format!("file-{}", unix_now())
}

pub async fn add_files_to_level(
    state: &AppState,
    input: AddFilesToLevelInput,
    library_root: &Path,
) -> Result<BatchUploadOutput, ApiError> {
    if input.file_paths.is_empty() {
        return Err(invalid("请选择至少一个文件"));
    }
    if input.file_paths.len() > MAX_BATCH_FILES {
        return Err(invalid(format!("单次最多上传 {MAX_BATCH_FILES} 个文件")));
    }
    let level_row = sqlx::query(
        r#"
        SELECT lv.series_id, lv.level_code, lv.title AS level_title
          FROM levels lv WHERE lv.id = ?1
        "#,
    )
    .bind(input.level_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| invalid(format!("level not found: {}", input.level_id)))?;
    let series_id: i64 = level_row.try_get("series_id")?;
    let level_code: String = level_row.try_get("level_code")?;
    let level_title: String = level_row.try_get("level_title")?;
    let settings = ensure_course_workspace(state, series_id, library_root).await?;
    let managed_root = PathBuf::from(
        settings
            .managed_root
            .as_deref()
            .ok_or_else(|| ApiError::internal("course workspace is missing managed_root"))?,
    );

    let mut groups: BTreeMap<String, Vec<(PathBuf, String, &'static str)>> = BTreeMap::new();
    let mut seen_sources = HashSet::new();
    for raw in &input.file_paths {
        let source = fs::canonicalize(PathBuf::from(raw.trim()))
            .map_err(|error| invalid(format!("无法读取上传文件 {raw}: {error}")))?;
        if !source.is_file() || !is_supported_path(&source) {
            return Err(ApiError::new(
                ErrorCode::ErrIngestFormat,
                format!("不支持的素材格式: {raw}"),
                false,
            ));
        }
        if !seen_sources.insert(source.clone()) {
            continue;
        }
        let ext = file_extension_lower(&source).unwrap_or_default();
        let asset_type =
            asset_type_for_extension(&ext).ok_or_else(|| invalid("不支持的素材格式"))?;
        let stem = normalized_asset_stem(&source);
        let key = if is_generic_stem(&stem) {
            "__batch__".to_string()
        } else {
            normalize_key(&stem)
        };
        groups
            .entry(key)
            .or_default()
            .push((source, stem, asset_type));
    }
    if groups.is_empty() {
        return Err(invalid("没有可导入的文件"));
    }

    let _guard = state.write_lock.lock().await;
    let existing_rows =
        sqlx::query("SELECT id, title FROM lessons WHERE level_id = ?1 ORDER BY sort_order, id")
            .bind(input.level_id)
            .fetch_all(&state.pool)
            .await?;
    let mut lessons: Vec<(i64, String)> = existing_rows
        .iter()
        .map(|row| Ok((row.try_get("id")?, row.try_get("title")?)))
        .collect::<Result<Vec<_>, ApiError>>()?;
    let mut max_sort: i64 =
        sqlx::query_scalar("SELECT COALESCE(MAX(sort_order), 0) FROM lessons WHERE level_id = ?1")
            .bind(input.level_id)
            .fetch_one(&state.pool)
            .await?;
    let now = unix_now();
    let mut tx = state.pool.begin().await?;
    let mut lesson_ids = Vec::new();
    let mut lessons_created = Vec::new();
    let mut files_added = 0usize;
    let level_folder = sanitize_component(&level_code, &format!("level-{}", input.level_id));
    for (key, files) in groups {
        let matched = if key == "__batch__" {
            None
        } else {
            lessons
                .iter()
                .find(|(_, title)| normalize_key(title) == key)
                .map(|(id, _)| *id)
        };
        let lesson_id = match matched {
            Some(id) => id,
            None => {
                max_sort += 1;
                let title = if key == "__batch__" {
                    format!("{} · 文件组 {}", level_title, max_sort)
                } else {
                    clean_display_title(&files[0].1)
                };
                let result = sqlx::query(
                    "INSERT INTO lessons (level_id, title, summary, duration_ms, sort_order, is_completed, created_at) VALUES (?1, ?2, NULL, 0, ?3, 0, ?4)",
                )
                .bind(input.level_id)
                .bind(&title)
                .bind(max_sort)
                .bind(now)
                .execute(&mut *tx)
                .await?;
                let id = result.last_insert_rowid();
                lessons.push((id, title));
                lessons_created.push(id);
                id
            }
        };
        lesson_ids.push(lesson_id);
        let lesson_title = lessons
            .iter()
            .find(|(id, _)| *id == lesson_id)
            .map(|(_, title)| title.as_str())
            .unwrap_or("lesson");
        let lesson_folder = sanitize_component(lesson_title, &format!("lesson-{lesson_id}"));
        let mut used_names = HashSet::new();
        for (source, _, asset_type) in files {
            let original_name = source
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or("file");
            let file_name = unique_upload_name(original_name, &mut used_names);
            let mut rel = format!("{level_folder}/{lesson_folder}/{file_name}");
            let mut destination = managed_root.join(&rel);
            if destination.exists() {
                // The unique set only covers this batch. Avoid overwriting an
                // unrelated file already present in the managed mirror.
                let mut global_names: HashSet<String> =
                    fs::read_dir(destination.parent().unwrap_or(&managed_root))
                        .ok()
                        .into_iter()
                        .flat_map(|entries| entries.flatten())
                        .filter_map(|entry| entry.file_name().to_str().map(str::to_lowercase))
                        .collect();
                let final_name = unique_upload_name(&file_name, &mut global_names);
                rel = format!("{level_folder}/{lesson_folder}/{final_name}");
                destination = managed_root.join(&rel);
            }
            finish_upload_file(
                state,
                &mut tx,
                &source,
                &destination,
                &rel,
                input.level_id,
                lesson_id,
                asset_type,
                series_id,
                &managed_root,
                now,
                &mut files_added,
            )
            .await?;
        }
    }
    tx.commit().await?;
    lesson_ids.sort_unstable();
    lesson_ids.dedup();
    Ok(BatchUploadOutput {
        series_id,
        lesson_ids,
        lessons_created,
        files_added,
        sync_recommended: settings.sync_root.is_some(),
    })
}

#[allow(clippy::too_many_arguments)]
async fn finish_upload_file(
    _state: &AppState,
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    source: &Path,
    destination: &Path,
    rel: &str,
    _level_id: i64,
    lesson_id: i64,
    asset_type: &str,
    series_id: i64,
    managed_root: &Path,
    now: i64,
    files_added: &mut usize,
) -> Result<(), ApiError> {
    let _ = managed_root;
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|error| io_error("创建课时目录失败", error))?;
    }
    fs::copy(source, destination).map_err(|error| io_error("复制上传文件失败", error))?;
    let extracted = extract_text_for_path(destination, asset_type)?;
    let result = sqlx::query(
        "INSERT INTO lesson_assets (lesson_id, asset_type, file_path, extracted_text, duration_ms, created_at) VALUES (?1, ?2, ?3, ?4, NULL, ?5)",
    )
    .bind(lesson_id)
    .bind(asset_type)
    .bind(destination.to_string_lossy().to_string())
    .bind(extracted)
    .bind(now)
    .execute(&mut **tx)
    .await?;
    let metadata =
        fs::metadata(destination).map_err(|error| io_error("读取上传文件失败", error))?;
    sqlx::query(
        r#"
        INSERT INTO course_asset_meta
            (asset_id, series_id, relative_path, file_name, checksum, size_bytes, mtime, origin, last_synced_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'manual', NULL)
        "#,
    )
    .bind(result.last_insert_rowid())
    .bind(series_id)
    .bind(rel)
    .bind(destination.file_name().and_then(|value| value.to_str()).unwrap_or("file"))
    .bind(sha256_file(destination)?)
    .bind(metadata.len() as i64)
    .bind(modified_unix(&metadata))
    .execute(&mut **tx)
    .await?;
    *files_added += 1;
    Ok(())
}

pub async fn rename_course_asset(
    state: &AppState,
    asset_id: i64,
    new_name: &str,
    library_root: &Path,
) -> Result<RenameAssetOutput, ApiError> {
    let new_name = new_name.trim();
    if new_name.is_empty()
        || new_name.contains('/')
        || new_name.contains('\\')
        || new_name == "."
        || new_name == ".."
    {
        return Err(invalid("文件名不合法，只能填写单个文件名"));
    }
    let new_path = Path::new(new_name);
    if new_path.file_name().and_then(|value| value.to_str()) != Some(new_name) {
        return Err(invalid("文件名不合法"));
    }
    let ext = file_extension_lower(new_path).unwrap_or_default();
    let new_type = asset_type_for_extension(&ext)
        .ok_or_else(|| invalid("重命名后的扩展名不是受支持的素材格式"))?;
    let series_id: i64 = sqlx::query_scalar(
        "SELECT lv.series_id FROM lesson_assets la JOIN lessons l ON l.id = la.lesson_id JOIN levels lv ON lv.id = l.level_id WHERE la.id = ?1",
    )
    .bind(asset_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| invalid(format!("asset not found: {asset_id}")))?;
    let settings = ensure_course_workspace(state, series_id, library_root).await?;
    let managed_root = PathBuf::from(
        settings
            .managed_root
            .as_deref()
            .ok_or_else(|| ApiError::internal("missing managed root"))?,
    );
    let _guard = state.write_lock.lock().await;
    let row = sqlx::query(
        r#"
        SELECT la.asset_type, cam.relative_path, cam.file_name
          FROM lesson_assets la JOIN course_asset_meta cam ON cam.asset_id = la.id
         WHERE la.id = ?1
        "#,
    )
    .bind(asset_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| invalid("素材缺少同步元数据，请重新同步课程"))?;
    let old_name: String = row.try_get("file_name")?;
    if old_name == new_name {
        let rel: String = row.try_get("relative_path")?;
        return Ok(RenameAssetOutput {
            asset_id,
            series_id,
            file_name: old_name,
            relative_path: rel,
            written_to_source: settings.sync_root.is_some(),
        });
    }
    let old_rel: String = row.try_get("relative_path")?;
    let parent_rel = Path::new(&old_rel)
        .parent()
        .map(normalize_stored_path)
        .unwrap_or_default();
    let new_rel = if parent_rel.is_empty() {
        new_name.to_string()
    } else {
        format!("{parent_rel}/{new_name}")
    };
    let duplicate: i64 = sqlx::query_scalar(
        "SELECT COUNT(1) FROM course_asset_meta WHERE series_id = ?1 AND relative_path = ?2 AND asset_id <> ?3",
    )
    .bind(series_id)
    .bind(&new_rel)
    .bind(asset_id)
    .fetch_one(&state.pool)
    .await?;
    if duplicate > 0 {
        return Err(invalid("同一课程中已存在同名目标文件"));
    }
    let managed_old = managed_root.join(&old_rel);
    let managed_new = managed_root.join(&new_rel);
    if !managed_old.is_file() {
        return Err(invalid("受管目录中的源文件不存在，请先同步课程"));
    }
    if managed_new.exists() {
        return Err(invalid("受管目录中已存在同名文件"));
    }
    if let Some(parent) = managed_new.parent() {
        fs::create_dir_all(parent).map_err(|error| io_error("创建目标目录失败", error))?;
    }
    fs::rename(&managed_old, &managed_new)
        .map_err(|error| io_error("重命名受管文件失败", error))?;
    let mut external_renamed: Option<(PathBuf, PathBuf)> = None;
    if let Some(sync_root) = settings.sync_root.as_deref() {
        let external_old = Path::new(sync_root).join(&old_rel);
        let external_new = Path::new(sync_root).join(&new_rel);
        if !external_old.is_file() {
            let _ = fs::rename(&managed_new, &managed_old);
            return Err(invalid(
                "外部同步文件夹中的源文件不存在，请先同步并解决冲突",
            ));
        }
        if external_new.exists() {
            let _ = fs::rename(&managed_new, &managed_old);
            return Err(invalid("外部同步文件夹中已存在同名文件"));
        }
        if let Some(parent) = external_new.parent() {
            if let Err(error) = fs::create_dir_all(parent) {
                let _ = fs::rename(&managed_new, &managed_old);
                return Err(io_error("创建外部目标目录失败", error));
            }
        }
        if let Err(error) = fs::rename(&external_old, &external_new) {
            let _ = fs::rename(&managed_new, &managed_old);
            return Err(io_error("重命名外部文件失败", error));
        }
        external_renamed = Some((external_old, external_new));
    }
    let extracted = extract_text_for_path(&managed_new, new_type)?;
    let metadata =
        fs::metadata(&managed_new).map_err(|error| io_error("读取重命名文件失败", error))?;
    let now = unix_now();
    let db_result: Result<(), ApiError> = async {
        sqlx::query("UPDATE lesson_assets SET file_path = ?1, asset_type = ?2, extracted_text = ?3 WHERE id = ?4")
            .bind(managed_new.to_string_lossy().to_string())
            .bind(new_type)
            .bind(extracted)
            .bind(asset_id)
            .execute(&state.pool)
            .await?;
        sqlx::query(
            "UPDATE course_asset_meta SET relative_path = ?1, file_name = ?2, checksum = ?3, size_bytes = ?4, mtime = ?5, last_synced_at = ?6 WHERE asset_id = ?7",
        )
        .bind(&new_rel)
        .bind(new_name)
        .bind(sha256_file(&managed_new)?)
        .bind(metadata.len() as i64)
        .bind(modified_unix(&metadata))
        .bind(settings.sync_root.as_ref().map(|_| now))
        .bind(asset_id)
        .execute(&state.pool)
        .await?;
        Ok(())
    }
    .await;
    if let Err(error) = db_result {
        let _ = fs::rename(&managed_new, &managed_old);
        if let Some((old, new)) = external_renamed {
            let _ = fs::rename(new, old);
        }
        return Err(error);
    }
    Ok(RenameAssetOutput {
        asset_id,
        series_id,
        file_name: new_name.to_string(),
        relative_path: new_rel,
        written_to_source: settings.sync_root.is_some(),
    })
}

fn copy_atomic(source: &Path, destination: &Path) -> Result<(), ApiError> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|error| io_error("创建同步目标目录失败", error))?;
    }
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let file_name = destination
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("file");
    let temp = destination.with_file_name(format!(".{file_name}.grove-{nonce}.tmp"));
    fs::copy(source, &temp).map_err(|error| io_error("复制同步文件失败", error))?;
    if let Err(error) = fs::rename(&temp, destination) {
        let _ = fs::remove_file(&temp);
        return Err(io_error("提交同步文件失败", error));
    }
    Ok(())
}

async fn load_asset_records(
    state: &AppState,
    series_id: i64,
) -> Result<Vec<AssetRecord>, ApiError> {
    let rows = sqlx::query(
        r#"
        SELECT la.id AS asset_id, l.level_id, la.lesson_id, la.asset_type, la.file_path,
               cam.relative_path, cam.file_name, cam.checksum, cam.last_synced_at
          FROM lesson_assets la
          JOIN lessons l ON l.id = la.lesson_id
          JOIN levels lv ON lv.id = l.level_id
          LEFT JOIN course_asset_meta cam ON cam.asset_id = la.id
         WHERE lv.series_id = ?1
         ORDER BY la.id ASC
        "#,
    )
    .bind(series_id)
    .fetch_all(&state.pool)
    .await?;
    rows.iter()
        .map(|row| {
            let file_path = PathBuf::from(row.try_get::<String, _>("file_path")?);
            let relative_path: Option<String> = row.try_get("relative_path")?;
            let file_name: Option<String> = row.try_get("file_name")?;
            let fallback_name = file_path
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or("file")
                .to_string();
            Ok(AssetRecord {
                asset_id: row.try_get("asset_id")?,
                level_id: row.try_get("level_id")?,
                lesson_id: row.try_get("lesson_id")?,
                asset_type: row.try_get("asset_type")?,
                file_path,
                relative_path,
                file_name: file_name.unwrap_or(fallback_name),
                checksum: row.try_get("checksum")?,
                last_synced_at: row.try_get("last_synced_at")?,
            })
        })
        .collect()
}

async fn load_levels(state: &AppState, series_id: i64) -> Result<Vec<LevelLight>, ApiError> {
    let rows = sqlx::query(
        "SELECT id, level_code, title FROM levels WHERE series_id = ?1 ORDER BY sort_order, id",
    )
    .bind(series_id)
    .fetch_all(&state.pool)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(LevelLight {
                id: row.try_get("id")?,
                level_code: row.try_get("level_code")?,
                title: row.try_get("title")?,
            })
        })
        .collect()
}

async fn load_lessons(state: &AppState, series_id: i64) -> Result<Vec<LessonLight>, ApiError> {
    let rows = sqlx::query(
        r#"
        SELECT l.id, l.level_id, l.title
          FROM lessons l JOIN levels lv ON lv.id = l.level_id
         WHERE lv.series_id = ?1 ORDER BY lv.sort_order, l.sort_order, l.id
        "#,
    )
    .bind(series_id)
    .fetch_all(&state.pool)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(LessonLight {
                id: row.try_get("id")?,
                level_id: row.try_get("level_id")?,
                title: row.try_get("title")?,
            })
        })
        .collect()
}

async fn infer_lesson_target(
    state: &AppState,
    series_id: i64,
    rel: &str,
    records: &HashMap<String, AssetRecord>,
    levels: &mut Vec<LevelLight>,
    lessons: &mut Vec<LessonLight>,
) -> Result<(i64, i64), ApiError> {
    let path = Path::new(rel);
    let parent = path.parent().map(normalize_stored_path).unwrap_or_default();
    let stem_key = normalize_key(&normalized_asset_stem(path));
    for record in records.values() {
        let Some(existing_rel) = record.relative_path.as_deref() else {
            continue;
        };
        let existing_path = Path::new(existing_rel);
        let existing_parent = existing_path
            .parent()
            .map(normalize_stored_path)
            .unwrap_or_default();
        if existing_parent == parent
            && normalize_key(&normalized_asset_stem(existing_path)) == stem_key
        {
            return Ok((record.level_id, record.lesson_id));
        }
    }
    let same_parent_lessons: HashSet<i64> = records
        .values()
        .filter(|record| {
            record
                .relative_path
                .as_deref()
                .and_then(|value| Path::new(value).parent())
                .map(normalize_stored_path)
                .as_deref()
                == Some(parent.as_str())
        })
        .map(|record| record.lesson_id)
        .collect();
    if same_parent_lessons.len() == 1 {
        let lesson_id = *same_parent_lessons.iter().next().unwrap_or(&0);
        if let Some(record) = records
            .values()
            .find(|record| record.lesson_id == lesson_id)
        {
            return Ok((record.level_id, record.lesson_id));
        }
    }
    let components: Vec<String> = path
        .parent()
        .map(|value| {
            value
                .components()
                .filter_map(|component| component.as_os_str().to_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let level_match = levels.iter().find(|level| {
        let code = normalize_key(&level.level_code);
        let title = normalize_key(&level.title);
        components.iter().any(|component| {
            let value = normalize_key(component);
            value == code || value == title
        })
    });
    let level_id = if let Some(level) = level_match {
        level.id
    } else if let Some(level) = levels.first() {
        level.id
    } else {
        let result = sqlx::query(
            "INSERT INTO levels (series_id, level_code, title, sort_order) VALUES (?1, 'L1', 'Level 1', 1)",
        )
        .bind(series_id)
        .execute(&state.pool)
        .await?;
        let id = result.last_insert_rowid();
        levels.push(LevelLight {
            id,
            level_code: "L1".to_string(),
            title: "Level 1".to_string(),
        });
        id
    };
    for lesson in lessons.iter().filter(|lesson| lesson.level_id == level_id) {
        let title_key = normalize_key(&lesson.title);
        if !title_key.is_empty()
            && components
                .iter()
                .any(|component| normalize_key(component) == title_key)
        {
            return Ok((level_id, lesson.id));
        }
    }
    let raw_stem = normalized_asset_stem(path);
    let mut candidate = if is_generic_stem(&raw_stem) {
        components
            .iter()
            .rev()
            .find(|component| {
                !levels.iter().any(|level| {
                    let value = normalize_key(component);
                    value == normalize_key(&level.level_code)
                        || value == normalize_key(&level.title)
                })
            })
            .cloned()
            .unwrap_or_else(|| "Lesson".to_string())
    } else {
        raw_stem
    };
    if candidate.is_empty() {
        candidate = "Lesson".to_string();
    }
    let title = clean_display_title(&candidate);
    let title_key = normalize_key(&title);
    if let Some(lesson) = lessons
        .iter()
        .find(|lesson| lesson.level_id == level_id && normalize_key(&lesson.title) == title_key)
    {
        return Ok((level_id, lesson.id));
    }
    let max_sort: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM lessons WHERE level_id = ?1",
    )
    .bind(level_id)
    .fetch_one(&state.pool)
    .await?;
    let result = sqlx::query(
        "INSERT INTO lessons (level_id, title, summary, duration_ms, sort_order, is_completed, created_at) VALUES (?1, ?2, NULL, 0, ?3, 0, ?4)",
    )
    .bind(level_id)
    .bind(&title)
    .bind(max_sort)
    .bind(unix_now())
    .execute(&state.pool)
    .await?;
    let id = result.last_insert_rowid();
    lessons.push(LessonLight {
        id,
        level_id,
        title,
    });
    Ok((level_id, id))
}

async fn insert_conflict(
    state: &AppState,
    series_id: i64,
    rel: &str,
    kind: &str,
    external: Option<&FsFileInfo>,
    managed: Option<&FsFileInfo>,
    now: i64,
) -> Result<(), ApiError> {
    sqlx::query(
        r#"
        INSERT INTO sync_conflicts
            (series_id, relative_path, kind, external_exists, managed_exists, external_checksum,
             managed_checksum, external_size, managed_size, external_mtime, managed_mtime, created_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
        ON CONFLICT(series_id, relative_path) DO UPDATE SET
            kind = excluded.kind, external_exists = excluded.external_exists,
            managed_exists = excluded.managed_exists, external_checksum = excluded.external_checksum,
            managed_checksum = excluded.managed_checksum, external_size = excluded.external_size,
            managed_size = excluded.managed_size, external_mtime = excluded.external_mtime,
            managed_mtime = excluded.managed_mtime, created_at = excluded.created_at
        "#,
    )
    .bind(series_id)
    .bind(rel)
    .bind(kind)
    .bind(i64::from(external.is_some()))
    .bind(i64::from(managed.is_some()))
    .bind(external.map(|info| info.checksum.as_str()))
    .bind(managed.map(|info| info.checksum.as_str()))
    .bind(external.map(|info| info.size).unwrap_or(0))
    .bind(managed.map(|info| info.size).unwrap_or(0))
    .bind(external.map(|info| info.mtime))
    .bind(managed.map(|info| info.mtime))
    .bind(now)
    .execute(&state.pool)
    .await?;
    Ok(())
}

async fn update_meta_synced(
    state: &AppState,
    asset_id: i64,
    info: &FsFileInfo,
    now: i64,
) -> Result<(), ApiError> {
    sqlx::query(
        "UPDATE course_asset_meta SET checksum = ?1, size_bytes = ?2, mtime = ?3, last_synced_at = ?4 WHERE asset_id = ?5",
    )
    .bind(&info.checksum)
    .bind(info.size)
    .bind(info.mtime)
    .bind(now)
    .bind(asset_id)
    .execute(&state.pool)
    .await?;
    Ok(())
}

async fn pull_external_to_managed(
    state: &AppState,
    record: &AssetRecord,
    external: &FsFileInfo,
    managed_root: &Path,
    now: i64,
) -> Result<(), ApiError> {
    let asset_type = asset_type_for_extension(
        &file_extension_lower(Path::new(&external.rel)).unwrap_or_default(),
    )
    .ok_or_else(|| invalid("同步文件格式不受支持"))?;
    let extracted = extract_text_for_path(&external.abs, asset_type)?;
    let destination = managed_root.join(&external.rel);
    copy_atomic(&external.abs, &destination)?;
    let destination_info = file_info(managed_root, &destination, external.rel.clone())?;
    sqlx::query("UPDATE lesson_assets SET file_path = ?1, asset_type = ?2, extracted_text = ?3 WHERE id = ?4")
        .bind(destination.to_string_lossy().to_string())
        .bind(asset_type)
        .bind(extracted)
        .bind(record.asset_id)
        .execute(&state.pool)
        .await?;
    update_meta_synced(state, record.asset_id, &destination_info, now).await
}

async fn push_managed_to_external(
    state: &AppState,
    record: &AssetRecord,
    managed: &FsFileInfo,
    external_root: &Path,
    now: i64,
) -> Result<(), ApiError> {
    let destination = external_root.join(&managed.rel);
    if destination.exists() {
        return Err(invalid("外部同步目标已存在同名文件"));
    }
    let extracted = extract_text_for_path(&managed.abs, &record.asset_type)?;
    copy_atomic(&managed.abs, &destination)?;
    sqlx::query("UPDATE lesson_assets SET extracted_text = ?1 WHERE id = ?2")
        .bind(extracted)
        .bind(record.asset_id)
        .execute(&state.pool)
        .await?;
    update_meta_synced(state, record.asset_id, managed, now).await
}

async fn delete_asset_record(
    state: &AppState,
    record: &AssetRecord,
    _managed: bool,
    external_root: Option<&Path>,
) -> Result<(), ApiError> {
    if record.file_path.exists() {
        let _ = fs::remove_file(&record.file_path);
    }
    if let (Some(root), Some(rel)) = (external_root, record.relative_path.as_deref()) {
        let path = root.join(rel);
        if path.exists() {
            let _ = fs::remove_file(path);
        }
    }
    sqlx::query("DELETE FROM lesson_assets WHERE id = ?1")
        .bind(record.asset_id)
        .execute(&state.pool)
        .await?;
    Ok(())
}

async fn delete_asset_on_managed(
    state: &AppState,
    record: &AssetRecord,
    managed_root: &Path,
) -> Result<(), ApiError> {
    if let Some(rel) = record.relative_path.as_deref() {
        let path = managed_root.join(rel);
        if path.exists() {
            fs::remove_file(&path).map_err(|error| io_error("删除受管文件失败", error))?;
        }
    }
    sqlx::query("DELETE FROM lesson_assets WHERE id = ?1")
        .bind(record.asset_id)
        .execute(&state.pool)
        .await?;
    Ok(())
}

async fn adopt_external_file(
    state: &AppState,
    series_id: i64,
    external_root: &Path,
    managed_root: &Path,
    info: &FsFileInfo,
    records: &HashMap<String, AssetRecord>,
    levels: &mut Vec<LevelLight>,
    lessons: &mut Vec<LessonLight>,
    now: i64,
) -> Result<i64, ApiError> {
    let path = Path::new(&info.rel);
    let asset_type = asset_type_for_extension(&file_extension_lower(path).unwrap_or_default())
        .ok_or_else(|| invalid("同步文件格式不受支持"))?;
    let extracted = extract_text_for_path(&info.abs, asset_type)?;
    let (_, lesson_id) =
        infer_lesson_target(state, series_id, &info.rel, records, levels, lessons).await?;
    let destination = managed_root.join(&info.rel);
    copy_atomic(&info.abs, &destination)?;
    let destination_info = file_info(managed_root, &destination, info.rel.clone())?;
    let result = sqlx::query(
        "INSERT INTO lesson_assets (lesson_id, asset_type, file_path, extracted_text, duration_ms, created_at) VALUES (?1, ?2, ?3, ?4, NULL, ?5)",
    )
    .bind(lesson_id)
    .bind(asset_type)
    .bind(destination.to_string_lossy().to_string())
    .bind(extracted)
    .bind(now)
    .execute(&state.pool)
    .await?;
    let asset_id = result.last_insert_rowid();
    sqlx::query(
        r#"
        INSERT INTO course_asset_meta
            (asset_id, series_id, relative_path, file_name, checksum, size_bytes, mtime, origin, last_synced_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'external', ?8)
        "#,
    )
    .bind(asset_id)
    .bind(series_id)
    .bind(&info.rel)
    .bind(destination.file_name().and_then(|value| value.to_str()).unwrap_or("file"))
    .bind(&destination_info.checksum)
    .bind(destination_info.size)
    .bind(destination_info.mtime)
    .bind(now)
    .execute(&state.pool)
    .await?;
    let _ = external_root;
    Ok(asset_id)
}

async fn adopt_managed_file(
    state: &AppState,
    series_id: i64,
    managed_root: &Path,
    external_root: Option<&Path>,
    info: &FsFileInfo,
    records: &HashMap<String, AssetRecord>,
    levels: &mut Vec<LevelLight>,
    lessons: &mut Vec<LessonLight>,
    now: i64,
) -> Result<i64, ApiError> {
    let path = Path::new(&info.rel);
    let asset_type = asset_type_for_extension(&file_extension_lower(path).unwrap_or_default())
        .ok_or_else(|| invalid("同步文件格式不受支持"))?;
    let extracted = extract_text_for_path(&info.abs, asset_type)?;
    let (_, lesson_id) =
        infer_lesson_target(state, series_id, &info.rel, records, levels, lessons).await?;
    let managed_info = file_info(managed_root, &info.abs, info.rel.clone())?;
    let result = sqlx::query(
        "INSERT INTO lesson_assets (lesson_id, asset_type, file_path, extracted_text, duration_ms, created_at) VALUES (?1, ?2, ?3, ?4, NULL, ?5)",
    )
    .bind(lesson_id)
    .bind(asset_type)
    .bind(info.abs.to_string_lossy().to_string())
    .bind(extracted)
    .bind(now)
    .execute(&state.pool)
    .await?;
    let asset_id = result.last_insert_rowid();
    sqlx::query(
        r#"
        INSERT INTO course_asset_meta
            (asset_id, series_id, relative_path, file_name, checksum, size_bytes, mtime, origin, last_synced_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'managed_fs', ?8)
        "#,
    )
    .bind(asset_id)
    .bind(series_id)
    .bind(&info.rel)
    .bind(info.abs.file_name().and_then(|value| value.to_str()).unwrap_or("file"))
    .bind(&managed_info.checksum)
    .bind(managed_info.size)
    .bind(managed_info.mtime)
    .bind(external_root.map(|_| now))
    .execute(&state.pool)
    .await?;
    if let Some(root) = external_root {
        copy_atomic(&info.abs, &root.join(&info.rel))?;
    }
    Ok(asset_id)
}

async fn ensure_meta_for_legacy_assets(
    state: &AppState,
    series_id: i64,
    managed_root: &Path,
) -> Result<(), ApiError> {
    let records = load_asset_records(state, series_id).await?;
    for record in records {
        if record.relative_path.is_some() {
            continue;
        }
        let Some(rel) = relative_path_for(managed_root, &record.file_path) else {
            continue;
        };
        if !record.file_path.is_file() {
            continue;
        }
        let info = file_info(managed_root, &record.file_path, rel.clone())?;
        sqlx::query(
            "INSERT OR REPLACE INTO course_asset_meta (asset_id, series_id, relative_path, file_name, checksum, size_bytes, mtime, origin, last_synced_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'legacy', NULL)",
        )
        .bind(record.asset_id)
        .bind(series_id)
        .bind(&rel)
        .bind(record.file_name)
        .bind(info.checksum)
        .bind(info.size)
        .bind(info.mtime)
        .execute(&state.pool)
        .await?;
    }
    Ok(())
}

async fn update_sync_status(
    state: &AppState,
    series_id: i64,
    status: &str,
    message: &str,
    at: i64,
) -> Result<(), ApiError> {
    sqlx::query(
        "UPDATE course_sync_settings SET last_sync_at = ?1, last_sync_status = ?2, last_sync_message = ?3, updated_at = ?1 WHERE series_id = ?4",
    )
    .bind(at)
    .bind(status)
    .bind(message)
    .bind(series_id)
    .execute(&state.pool)
    .await?;
    Ok(())
}

pub async fn sync_course(state: &AppState, series_id: i64) -> Result<SyncResult, ApiError> {
    let _guard = state.write_lock.lock().await;
    let settings = read_sync_settings(state, series_id)
        .await?
        .ok_or_else(|| invalid("课程尚未配置同步目录"))?;
    let sync_root = settings
        .sync_root
        .as_deref()
        .map(PathBuf::from)
        .ok_or_else(|| invalid("课程尚未绑定外部同步文件夹"))?;
    let managed_root = settings
        .managed_root
        .as_deref()
        .map(PathBuf::from)
        .ok_or_else(|| invalid("课程缺少应用受管目录"))?;
    let now = unix_now();
    if !sync_root.is_dir() {
        let message = "外部同步文件夹不存在或不可访问";
        update_sync_status(state, series_id, "error", message, now).await?;
        return Err(invalid(message));
    }
    fs::create_dir_all(&managed_root).map_err(|error| io_error("创建受管目录失败", error))?;
    let sync_root = fs::canonicalize(&sync_root).unwrap_or(sync_root);
    let managed_root = fs::canonicalize(&managed_root).unwrap_or(managed_root);
    ensure_meta_for_legacy_assets(state, series_id, &managed_root).await?;
    let mut managed_files = scan_root(&managed_root)?;
    let external_files = scan_root(&sync_root)?;
    let mut records_vec = load_asset_records(state, series_id).await?;
    let mut records: HashMap<String, AssetRecord> = records_vec
        .drain(..)
        .filter_map(|record| record.relative_path.clone().map(|rel| (rel, record)))
        .collect();
    let mut levels = load_levels(state, series_id).await?;
    let mut lessons = load_lessons(state, series_id).await?;
    sqlx::query("DELETE FROM sync_conflicts WHERE series_id = ?1")
        .bind(series_id)
        .execute(&state.pool)
        .await?;

    let mut result = SyncResult {
        series_id,
        status: "success".to_string(),
        synced_at: now,
        ..Default::default()
    };

    // External filesystem renames are inferred by matching the unchanged base
    // checksum. Keeping the asset id preserves SM-2 references and AB segments.
    let mut renamed_pairs: Vec<(String, String)> = Vec::new();
    for (old_rel, record) in &records {
        let Some(base) = record
            .checksum
            .as_deref()
            .filter(|_| record.last_synced_at.is_some())
        else {
            continue;
        };
        if external_files.contains_key(old_rel) {
            continue;
        }
        let Some(managed_old) = managed_files.get(old_rel) else {
            continue;
        };
        if managed_old.checksum != base {
            continue;
        }
        let candidate = external_files.iter().find(|(new_rel, external_new)| {
            new_rel.as_str() != old_rel
                && !records.contains_key(new_rel.as_str())
                && !managed_files.contains_key(new_rel.as_str())
                && external_new.checksum == *base
                && !renamed_pairs.iter().any(|(_, used)| used == *new_rel)
        });
        if let Some((new_rel, _)) = candidate {
            renamed_pairs.push((old_rel.clone(), new_rel.clone()));
        }
    }
    for (old_rel, new_rel) in renamed_pairs {
        let Some(record) = records.remove(&old_rel) else {
            continue;
        };
        let Some(managed_old) = managed_files.get(&old_rel).cloned() else {
            continue;
        };
        let managed_new_path = managed_root.join(&new_rel);
        if managed_new_path.exists() {
            records.insert(old_rel, record);
            continue;
        }
        if let Some(parent) = managed_new_path.parent() {
            fs::create_dir_all(parent).map_err(|error| io_error("创建重命名目录失败", error))?;
        }
        fs::rename(&managed_old.abs, &managed_new_path)
            .map_err(|error| io_error("同步外部重命名失败", error))?;
        let new_info = file_info(&managed_root, &managed_new_path, new_rel.clone())?;
        let new_name = managed_new_path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("file");
        sqlx::query("UPDATE lesson_assets SET file_path = ?1 WHERE id = ?2")
            .bind(managed_new_path.to_string_lossy().to_string())
            .bind(record.asset_id)
            .execute(&state.pool)
            .await?;
        sqlx::query("UPDATE course_asset_meta SET relative_path = ?1, file_name = ?2, checksum = ?3, size_bytes = ?4, mtime = ?5, last_synced_at = ?6 WHERE asset_id = ?7")
            .bind(&new_rel)
            .bind(new_name)
            .bind(&new_info.checksum)
            .bind(new_info.size)
            .bind(new_info.mtime)
            .bind(now)
            .bind(record.asset_id)
            .execute(&state.pool)
            .await?;
        managed_files.remove(&old_rel);
        managed_files.insert(new_rel.clone(), new_info.clone());
        let mut updated_record = record;
        updated_record.relative_path = Some(new_rel.clone());
        updated_record.file_name = new_name.to_string();
        updated_record.file_path = managed_new_path;
        updated_record.checksum = Some(new_info.checksum.clone());
        updated_record.last_synced_at = Some(now);
        records.insert(new_rel, updated_record);
        result.renamed += 1;
    }

    let mut keys: BTreeSet<String> = BTreeSet::new();
    keys.extend(managed_files.keys().cloned());
    keys.extend(external_files.keys().cloned());
    keys.extend(records.keys().cloned());
    for rel in keys {
        let managed = managed_files.get(&rel).cloned();
        let external = external_files.get(&rel).cloned();
        if let Some(record) = records.get(&rel).cloned() {
            let base = if record.last_synced_at.is_some() {
                record.checksum.as_deref()
            } else {
                None
            };
            match (&managed, &external) {
                (Some(m), Some(e)) => {
                    if m.checksum == e.checksum {
                        if base != Some(m.checksum.as_str()) {
                            update_meta_synced(state, record.asset_id, m, now).await?;
                        }
                    } else if base == Some(m.checksum.as_str()) {
                        pull_external_to_managed(state, &record, e, &managed_root, now).await?;
                        result.updated += 1;
                        result.pulled += 1;
                    } else if base == Some(e.checksum.as_str()) {
                        push_managed_to_external(state, &record, m, &sync_root, now).await?;
                        result.updated += 1;
                        result.pushed += 1;
                    } else {
                        insert_conflict(
                            state,
                            series_id,
                            &rel,
                            "modified_both",
                            Some(e),
                            Some(m),
                            now,
                        )
                        .await?;
                    }
                }
                (Some(m), None) => {
                    if base.is_none() {
                        push_managed_to_external(state, &record, m, &sync_root, now).await?;
                        result.pushed += 1;
                    } else if base == Some(m.checksum.as_str()) {
                        delete_asset_on_managed(state, &record, &managed_root).await?;
                        result.deleted += 1;
                    } else {
                        insert_conflict(
                            state,
                            series_id,
                            &rel,
                            "external_deleted_managed_modified",
                            None,
                            Some(m),
                            now,
                        )
                        .await?;
                    }
                }
                (None, Some(e)) => {
                    if base.is_none() {
                        pull_external_to_managed(state, &record, e, &managed_root, now).await?;
                        result.pulled += 1;
                    } else if base == Some(e.checksum.as_str()) {
                        let path = sync_root.join(&rel);
                        if path.exists() {
                            fs::remove_file(&path)
                                .map_err(|error| io_error("删除外部文件失败", error))?;
                        }
                        sqlx::query("DELETE FROM lesson_assets WHERE id = ?1")
                            .bind(record.asset_id)
                            .execute(&state.pool)
                            .await?;
                        result.deleted += 1;
                    } else {
                        insert_conflict(
                            state,
                            series_id,
                            &rel,
                            "managed_deleted_external_modified",
                            Some(e),
                            None,
                            now,
                        )
                        .await?;
                    }
                }
                (None, None) => {
                    sqlx::query("DELETE FROM lesson_assets WHERE id = ?1")
                        .bind(record.asset_id)
                        .execute(&state.pool)
                        .await?;
                    result.deleted += 1;
                }
            }
            continue;
        }
        match (&managed, &external) {
            (Some(m), Some(e)) if m.checksum == e.checksum => {
                adopt_managed_file(
                    state,
                    series_id,
                    &managed_root,
                    Some(&sync_root),
                    m,
                    &records,
                    &mut levels,
                    &mut lessons,
                    now,
                )
                .await?;
                if let Some(new_record) = load_asset_records(state, series_id)
                    .await?
                    .into_iter()
                    .find(|item| item.relative_path.as_deref() == Some(rel.as_str()))
                {
                    records.insert(rel, new_record);
                }
                result.added += 1;
            }
            (Some(m), Some(e)) => {
                insert_conflict(
                    state,
                    series_id,
                    &rel,
                    "untracked_modified_both",
                    Some(e),
                    Some(m),
                    now,
                )
                .await?;
            }
            (Some(m), None) => {
                let asset_id = adopt_managed_file(
                    state,
                    series_id,
                    &managed_root,
                    Some(&sync_root),
                    m,
                    &records,
                    &mut levels,
                    &mut lessons,
                    now,
                )
                .await?;
                let _ = asset_id;
                if let Some(new_record) = load_asset_records(state, series_id)
                    .await?
                    .into_iter()
                    .find(|item| item.relative_path.as_deref() == Some(rel.as_str()))
                {
                    records.insert(rel, new_record);
                }
                result.added += 1;
            }
            (None, Some(e)) => {
                adopt_external_file(
                    state,
                    series_id,
                    &sync_root,
                    &managed_root,
                    e,
                    &records,
                    &mut levels,
                    &mut lessons,
                    now,
                )
                .await?;
                if let Some(new_record) = load_asset_records(state, series_id)
                    .await?
                    .into_iter()
                    .find(|item| item.relative_path.as_deref() == Some(rel.as_str()))
                {
                    records.insert(rel, new_record);
                }
                result.added += 1;
            }
            (None, None) => {}
        }
    }

    let conflicts = {
        let rows = sqlx::query(
            "SELECT id, series_id, relative_path, kind, external_exists, managed_exists, external_checksum, managed_checksum, external_size, managed_size, external_mtime, managed_mtime, created_at FROM sync_conflicts WHERE series_id = ?1 ORDER BY relative_path",
        )
        .bind(series_id)
        .fetch_all(&state.pool)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(SyncConflictDto {
                    id: row.try_get("id")?,
                    series_id,
                    relative_path: row.try_get("relative_path")?,
                    kind: row.try_get("kind")?,
                    external_exists: row.try_get::<i64, _>("external_exists")? != 0,
                    managed_exists: row.try_get::<i64, _>("managed_exists")? != 0,
                    external_checksum: row.try_get("external_checksum")?,
                    managed_checksum: row.try_get("managed_checksum")?,
                    external_size: row.try_get("external_size")?,
                    managed_size: row.try_get("managed_size")?,
                    external_mtime: row.try_get("external_mtime")?,
                    managed_mtime: row.try_get("managed_mtime")?,
                    created_at: row.try_get("created_at")?,
                })
            })
            .collect::<Result<Vec<_>, ApiError>>()?
    };
    result.conflicts = conflicts;
    result.status = if result.conflicts.is_empty() {
        "success".to_string()
    } else {
        "conflicts".to_string()
    };
    result.message = if result.conflicts.is_empty() {
        format!(
            "同步完成：新增 {}，更新 {}，删除 {}，重命名 {}",
            result.added, result.updated, result.deleted, result.renamed
        )
    } else {
        format!(
            "同步发现 {} 个冲突，请选择保留外部文件夹或软件内容",
            result.conflicts.len()
        )
    };
    update_sync_status(state, series_id, &result.status, &result.message, now).await?;
    Ok(result)
}

pub async fn sync_due_courses(state: &AppState) -> Result<Vec<SyncResult>, ApiError> {
    let now = unix_now();
    let ids: Vec<i64> = sqlx::query_scalar(
        r#"
        SELECT series_id FROM course_sync_settings
         WHERE auto_sync_enabled = 1 AND sync_root IS NOT NULL
           AND (last_sync_at IS NULL OR last_sync_at + sync_interval_sec <= ?1)
         ORDER BY series_id
        "#,
    )
    .bind(now)
    .fetch_all(&state.pool)
    .await?;
    let mut results = Vec::new();
    for series_id in ids {
        match sync_course(state, series_id).await {
            Ok(result) => results.push(result),
            Err(error) => {
                let _ =
                    update_sync_status(state, series_id, "error", &error.message, unix_now()).await;
            }
        }
    }
    Ok(results)
}

pub async fn resolve_sync_conflict(
    state: &AppState,
    input: ResolveConflictInput,
) -> Result<Vec<SyncConflictDto>, ApiError> {
    if !matches!(input.choice.as_str(), "external" | "managed") {
        return Err(invalid("冲突选择必须是 external 或 managed"));
    }
    let _guard = state.write_lock.lock().await;
    let row = sqlx::query("SELECT series_id, relative_path, external_checksum, managed_checksum FROM sync_conflicts WHERE id = ?1")
        .bind(input.conflict_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| invalid("冲突已不存在，请刷新课程"))?;
    let series_id: i64 = row.try_get("series_id")?;
    let rel: String = row.try_get("relative_path")?;
    let stored_external: Option<String> = row.try_get("external_checksum")?;
    let stored_managed: Option<String> = row.try_get("managed_checksum")?;
    let settings = read_sync_settings(state, series_id)
        .await?
        .ok_or_else(|| invalid("课程缺少同步设置"))?;
    let sync_root = PathBuf::from(
        settings
            .sync_root
            .as_deref()
            .ok_or_else(|| invalid("课程未绑定同步文件夹"))?,
    );
    let managed_root = PathBuf::from(
        settings
            .managed_root
            .as_deref()
            .ok_or_else(|| invalid("课程缺少受管目录"))?,
    );
    let external_path = sync_root.join(&rel);
    let managed_path = managed_root.join(&rel);
    let current_external = if external_path.is_file() {
        Some(file_info(&sync_root, &external_path, rel.clone())?)
    } else {
        None
    };
    let current_managed = if managed_path.is_file() {
        Some(file_info(&managed_root, &managed_path, rel.clone())?)
    } else {
        None
    };
    if current_external
        .as_ref()
        .and_then(|info| Some(info.checksum.as_str()))
        != stored_external.as_deref()
        || current_managed
            .as_ref()
            .and_then(|info| Some(info.checksum.as_str()))
            != stored_managed.as_deref()
    {
        return Err(invalid("冲突文件在检测后发生了变化，请重新同步后再选择"));
    }
    let now = unix_now();
    let records = load_asset_records(state, series_id).await?;
    let existing = records
        .into_iter()
        .find(|record| record.relative_path.as_deref() == Some(rel.as_str()));
    let winner = if input.choice == "external" {
        &current_external
    } else {
        &current_managed
    };
    match (winner, existing) {
        (Some(win), Some(record)) => {
            if input.choice == "external" {
                pull_external_to_managed(state, &record, win, &managed_root, now).await?;
            } else {
                let extracted = extract_text_for_path(&win.abs, &record.asset_type)?;
                sqlx::query("UPDATE lesson_assets SET extracted_text = ?1 WHERE id = ?2")
                    .bind(extracted)
                    .bind(record.asset_id)
                    .execute(&state.pool)
                    .await?;
                copy_atomic(&win.abs, &sync_root.join(&rel))?;
                update_meta_synced(state, record.asset_id, win, now).await?;
            }
        }
        (Some(win), None) => {
            let mut levels = load_levels(state, series_id).await?;
            let mut lessons = load_lessons(state, series_id).await?;
            let record_map: HashMap<String, AssetRecord> = HashMap::new();
            if input.choice == "external" {
                adopt_external_file(
                    state,
                    series_id,
                    &sync_root,
                    &managed_root,
                    win,
                    &record_map,
                    &mut levels,
                    &mut lessons,
                    now,
                )
                .await?;
            } else {
                adopt_managed_file(
                    state,
                    series_id,
                    &managed_root,
                    Some(&sync_root),
                    win,
                    &record_map,
                    &mut levels,
                    &mut lessons,
                    now,
                )
                .await?;
            }
        }
        (None, Some(record)) => {
            delete_asset_record(state, &record, true, Some(&sync_root)).await?;
            if managed_path.exists() {
                let _ = fs::remove_file(&managed_path);
            }
            if external_path.exists() {
                let _ = fs::remove_file(&external_path);
            }
        }
        (None, None) => {}
    }
    sqlx::query("DELETE FROM sync_conflicts WHERE id = ?1")
        .bind(input.conflict_id)
        .execute(&state.pool)
        .await?;
    let remaining = list_sync_conflicts(state, series_id).await?;
    let message = if remaining.is_empty() {
        "冲突已全部解决，两侧文件已对齐"
    } else {
        "已应用选择，仍有其他冲突待处理"
    };
    update_sync_status(
        state,
        series_id,
        if remaining.is_empty() {
            "success"
        } else {
            "conflicts"
        },
        message,
        now,
    )
    .await?;
    Ok(remaining)
}
