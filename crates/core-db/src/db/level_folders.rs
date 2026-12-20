use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::db::course_sync::sha256_file;
use crate::db::courses::AssetFileDto;
use crate::error::{ApiError, ErrorCode};
use crate::ingest::{
    asset_type_for_extension, extract_text_for_path, file_extension_lower, is_supported_path,
};
use crate::state::AppState;

const MIN_INTERVAL: i64 = 60;
const MAX_INTERVAL: i64 = 7 * 24 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelFolderBinding {
    pub level_id: i64,
    pub series_id: i64,
    pub external_root: String,
    pub managed_root: String,
    pub auto_sync_enabled: bool,
    pub sync_interval_sec: i64,
    pub last_sync_at: Option<i64>,
    pub last_sync_status: Option<String>,
    pub last_sync_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LevelFolderNode {
    pub name: String,
    pub relative_path: String,
    pub directories: Vec<LevelFolderNode>,
    pub files: Vec<AssetFileDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelSyncConflict {
    pub id: i64,
    pub level_id: i64,
    pub relative_path: String,
    pub kind: String,
    pub external_exists: bool,
    pub managed_exists: bool,
    pub external_checksum: Option<String>,
    pub managed_checksum: Option<String>,
    pub external_size: i64,
    pub managed_size: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LevelSyncResult {
    pub level_id: i64,
    pub status: String,
    pub added: usize,
    pub updated: usize,
    pub deleted: usize,
    pub renamed: usize,
    pub pushed: usize,
    pub pulled: usize,
    pub conflicts: Vec<LevelSyncConflict>,
    pub synced_at: i64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelUploadOutput {
    pub level_id: i64,
    pub files_added: usize,
    pub target_folder: String,
    pub sync_recommended: bool,
}

#[derive(Debug, Clone)]
struct Info {
    rel: String,
    abs: PathBuf,
    checksum: String,
    size: i64,
    mtime: i64,
}
#[derive(Debug, Clone)]
struct Record {
    asset_id: i64,
    rel: String,
    file_path: PathBuf,
    checksum: Option<String>,
    synced: bool,
}

fn invalid(msg: impl Into<String>) -> ApiError {
    ApiError::new(ErrorCode::ErrInvalidInput, msg, false)
}
fn io_err(context: &str, error: impl std::fmt::Display) -> ApiError {
    ApiError::new(
        ErrorCode::ErrIngestParse,
        format!("{context}: {error}"),
        false,
    )
}
fn now() -> i64 {
    Utc::now().timestamp()
}
fn rel_string(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}
fn clean_component(raw: &str) -> Option<String> {
    let value = raw.trim();
    if value.is_empty()
        || value == "."
        || value == ".."
        || value.contains('/')
        || value.contains('\\')
    {
        None
    } else {
        Some(value.to_string())
    }
}
fn safe_rel(raw: &str) -> Result<String, ApiError> {
    let trimmed = raw.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let path = Path::new(trimmed);
    if path.is_absolute()
        || path
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err(invalid("文件夹路径不合法"));
    }
    Ok(rel_string(path))
}
fn info(root: &Path, abs: &Path, rel: String) -> Result<Info, ApiError> {
    let md = fs::metadata(abs).map_err(|e| io_err("读取文件信息失败", e))?;
    let _ = root;
    Ok(Info {
        rel,
        abs: abs.to_path_buf(),
        checksum: sha256_file(abs)?,
        size: md.len() as i64,
        mtime: md
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0),
    })
}
fn scan_files(root: &Path) -> Result<BTreeMap<String, Info>, ApiError> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Info>) -> Result<(), ApiError> {
        if !dir.exists() {
            return Ok(());
        }
        for entry in fs::read_dir(dir).map_err(|e| io_err("读取文件夹失败", e))? {
            let entry = entry.map_err(|e| io_err("读取文件夹失败", e))?;
            let ty = entry
                .file_type()
                .map_err(|e| io_err("读取文件类型失败", e))?;
            if ty.is_symlink() || entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let p = entry.path();
            if ty.is_dir() {
                walk(root, &p, out)?;
            } else if ty.is_file() && is_supported_path(&p) {
                let rel = rel_string(
                    p.strip_prefix(root)
                        .map_err(|_| invalid("文件不在根目录中"))?,
                );
                out.insert(rel.clone(), info(root, &p, rel)?);
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out)?;
    Ok(out)
}
fn scan_dirs(root: &Path) -> Result<BTreeSet<String>, ApiError> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeSet<String>) -> Result<(), ApiError> {
        if !dir.exists() {
            return Ok(());
        }
        for entry in fs::read_dir(dir).map_err(|e| io_err("读取目录树失败", e))? {
            let entry = entry.map_err(|e| io_err("读取目录树失败", e))?;
            let ty = entry.file_type().map_err(|e| io_err("读取目录树失败", e))?;
            if ty.is_symlink() || entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if ty.is_dir() {
                let rel = rel_string(
                    entry
                        .path()
                        .strip_prefix(root)
                        .map_err(|_| invalid("目录不在根目录中"))?,
                );
                out.insert(rel);
                walk(root, &entry.path(), out)?;
            }
        }
        Ok(())
    }
    let mut out = BTreeSet::new();
    walk(root, root, &mut out)?;
    Ok(out)
}
fn copy_atomic(src: &Path, dst: &Path) -> Result<(), ApiError> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| io_err("创建镜像目录失败", e))?;
    }
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp = dst.with_file_name(format!(".grove-{nonce}.tmp"));
    fs::copy(src, &temp).map_err(|e| io_err("复制文件失败", e))?;
    fs::rename(&temp, dst).map_err(|e| {
        let _ = fs::remove_file(&temp);
        io_err("提交镜像文件失败", e)
    })
}

async fn binding(state: &AppState, level_id: i64) -> Result<Option<LevelFolderBinding>, ApiError> {
    let row = sqlx::query("SELECT level_id, series_id, external_root, managed_root, auto_sync_enabled, sync_interval_sec, last_sync_at, last_sync_status, last_sync_message FROM level_folder_bindings WHERE level_id = ?1")
        .bind(level_id).fetch_optional(&state.pool).await?;
    row.map(|r| {
        Ok(LevelFolderBinding {
            level_id,
            series_id: r.try_get("series_id")?,
            external_root: r.try_get("external_root")?,
            managed_root: r.try_get("managed_root")?,
            auto_sync_enabled: r.try_get::<i64, _>("auto_sync_enabled")? != 0,
            sync_interval_sec: r.try_get("sync_interval_sec")?,
            last_sync_at: r.try_get("last_sync_at")?,
            last_sync_status: r.try_get("last_sync_status")?,
            last_sync_message: r.try_get("last_sync_message")?,
        })
    })
    .transpose()
}
pub async fn get_level_binding(
    state: &AppState,
    level_id: i64,
) -> Result<Option<LevelFolderBinding>, ApiError> {
    binding(state, level_id).await
}

async fn records(state: &AppState, level_id: i64) -> Result<Vec<Record>, ApiError> {
    let rows = sqlx::query("SELECT la.id AS asset_id, la.file_path, m.relative_path, m.checksum, m.last_synced_at FROM lesson_assets la JOIN lessons l ON l.id = la.lesson_id JOIN level_file_meta m ON m.asset_id = la.id WHERE l.level_id = ?1 ORDER BY la.id")
        .bind(level_id).fetch_all(&state.pool).await?;
    rows.iter()
        .map(|r| {
            Ok(Record {
                asset_id: r.try_get("asset_id")?,
                file_path: PathBuf::from(r.try_get::<String, _>("file_path")?),
                rel: r.try_get("relative_path")?,
                checksum: r.try_get("checksum")?,
                synced: r.try_get::<Option<i64>, _>("last_synced_at")?.is_some(),
            })
        })
        .collect()
}

async fn ensure_lesson(state: &AppState, level_id: i64, rel: &str) -> Result<i64, ApiError> {
    let first = Path::new(rel)
        .parent()
        .and_then(|p| p.components().next())
        .and_then(|c| c.as_os_str().to_str())
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let title = first.unwrap_or("Root Files").to_string();
    if let Some(id) = sqlx::query_scalar::<_, i64>("SELECT id FROM lessons WHERE level_id = ?1 AND lower(title) = lower(?2) ORDER BY id LIMIT 1")
        .bind(level_id).bind(&title).fetch_optional(&state.pool).await? { return Ok(id); }
    let sort: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM lessons WHERE level_id = ?1",
    )
    .bind(level_id)
    .fetch_one(&state.pool)
    .await?;
    let result = sqlx::query("INSERT INTO lessons (level_id, title, summary, duration_ms, sort_order, is_completed, created_at) VALUES (?1, ?2, NULL, 0, ?3, 0, ?4)")
        .bind(level_id).bind(&title).bind(sort).bind(now()).execute(&state.pool).await?;
    Ok(result.last_insert_rowid())
}

/// Bind a Level directly to a local folder. Existing Level assets are copied
/// into the new managed mirror first; no source files are moved or deleted.
pub async fn bind_level_folder(
    state: &AppState,
    level_id: i64,
    source: &str,
    library_root: &Path,
) -> Result<LevelFolderBinding, ApiError> {
    let source = fs::canonicalize(PathBuf::from(source.trim()))
        .map_err(|e| invalid(format!("无法打开文件夹: {e}")))?;
    if !source.is_dir() {
        return Err(invalid("关联源必须是本地文件夹"));
    }
    let _guard = state.write_lock.lock().await;
    if let Some(existing) = binding(state, level_id).await? {
        return Ok(existing);
    }
    let row =
        sqlx::query("SELECT lv.series_id, lv.level_code, lv.title FROM levels lv WHERE lv.id = ?1")
            .bind(level_id)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| invalid("分级不存在"))?;
    let series_id: i64 = row.try_get("series_id")?;
    let managed = library_root
        .join("levels")
        .join(format!("series-{series_id}"))
        .join(format!("level-{level_id}"));
    fs::create_dir_all(&managed).map_err(|e| io_err("创建分级镜像失败", e))?;
    let managed_c = fs::canonicalize(&managed).unwrap_or(managed.clone());
    if source == managed_c || source.starts_with(&managed_c) || managed_c.starts_with(&source) {
        return Err(invalid("外部文件夹不能与分级受管镜像互相包含"));
    }
    let duplicate: i64 = sqlx::query_scalar(
        "SELECT COUNT(1) FROM level_folder_bindings WHERE level_id <> ?1 AND external_root = ?2",
    )
    .bind(level_id)
    .bind(source.to_string_lossy().to_string())
    .fetch_one(&state.pool)
    .await?;
    if duplicate > 0 {
        return Err(invalid("该文件夹已关联到其他分级"));
    }
    // Copy legacy assets into the Level mirror, preserving their nested path.
    let legacy = sqlx::query("SELECT la.id, la.file_path, la.extracted_text, m.relative_path, lv.level_code FROM lesson_assets la JOIN lessons l ON l.id = la.lesson_id JOIN levels lv ON lv.id = l.level_id LEFT JOIN course_asset_meta m ON m.asset_id = la.id WHERE l.level_id = ?1 ORDER BY la.id")
        .bind(level_id).fetch_all(&state.pool).await?;
    let mut used = HashSet::new();
    for asset in legacy {
        let id: i64 = asset.try_get("id")?;
        let old = PathBuf::from(asset.try_get::<String, _>("file_path")?);
        if !old.is_file() {
            continue;
        }
        let mut rel = asset
            .try_get::<Option<String>, _>("relative_path")?
            .unwrap_or_else(|| {
                old.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("file")
                    .to_string()
            });
        let code: String = asset.try_get("level_code")?;
        if let Some(stripped) = Path::new(&rel).strip_prefix(&code).ok().and_then(|p| {
            if p.as_os_str().is_empty() {
                None
            } else {
                Some(rel_string(p))
            }
        }) {
            rel = stripped;
        }
        if !used.insert(rel.to_lowercase()) {
            rel = format!("legacy-{id}-{rel}");
            used.insert(rel.to_lowercase());
        }
        let dest = managed.join(&rel);
        copy_atomic(&old, &dest)?;
        let inf = info(&managed, &dest, rel.clone())?;
        sqlx::query("UPDATE lesson_assets SET file_path = ?1 WHERE id = ?2")
            .bind(dest.to_string_lossy().to_string())
            .bind(id)
            .execute(&state.pool)
            .await?;
        sqlx::query("INSERT OR REPLACE INTO level_file_meta (asset_id, level_id, series_id, relative_path, file_name, checksum, size_bytes, mtime, origin, last_synced_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'legacy', NULL)")
            .bind(id).bind(level_id).bind(series_id).bind(&rel).bind(dest.file_name().and_then(|n| n.to_str()).unwrap_or("file")).bind(inf.checksum).bind(inf.size).bind(inf.mtime).execute(&state.pool).await?;
    }
    let ext = source.to_string_lossy().to_string();
    let man = managed.to_string_lossy().to_string();
    let t = now();
    sqlx::query("INSERT INTO level_folder_bindings (level_id, series_id, external_root, managed_root, auto_sync_enabled, sync_interval_sec, last_sync_status, last_sync_message, updated_at) VALUES (?1, ?2, ?3, ?4, 0, 900, 'idle', '已关联本地文件夹', ?5)")
        .bind(level_id).bind(series_id).bind(&ext).bind(&man).bind(t).execute(&state.pool).await?;
    Ok(LevelFolderBinding {
        level_id,
        series_id,
        external_root: ext,
        managed_root: man,
        auto_sync_enabled: false,
        sync_interval_sec: 900,
        last_sync_at: None,
        last_sync_status: Some("idle".into()),
        last_sync_message: Some("已关联本地文件夹".into()),
    })
}

pub async fn configure_level_auto_sync(
    state: &AppState,
    level_id: i64,
    enabled: bool,
    interval: i64,
) -> Result<LevelFolderBinding, ApiError> {
    if !(MIN_INTERVAL..=MAX_INTERVAL).contains(&interval) {
        return Err(invalid("自动同步间隔必须在 60 秒到 7 天之间"));
    }
    let result = sqlx::query("UPDATE level_folder_bindings SET auto_sync_enabled = ?1, sync_interval_sec = ?2, updated_at = ?3 WHERE level_id = ?4")
        .bind(i64::from(enabled)).bind(interval).bind(now()).bind(level_id).execute(&state.pool).await?;
    if result.rows_affected() == 0 {
        return Err(invalid("该分级尚未关联本地文件夹"));
    }
    binding(state, level_id)
        .await?
        .ok_or_else(|| ApiError::internal("binding missing"))
}

async fn update_status(
    state: &AppState,
    level_id: i64,
    status: &str,
    message: &str,
    at: i64,
) -> Result<(), ApiError> {
    sqlx::query("UPDATE level_folder_bindings SET last_sync_at = ?1, last_sync_status = ?2, last_sync_message = ?3, updated_at = ?1 WHERE level_id = ?4")
        .bind(at).bind(status).bind(message).bind(level_id).execute(&state.pool).await?;
    Ok(())
}

async fn add_conflict(
    state: &AppState,
    level_id: i64,
    rel: &str,
    kind: &str,
    ext: Option<&Info>,
    man: Option<&Info>,
    at: i64,
) -> Result<(), ApiError> {
    sqlx::query("INSERT INTO level_sync_conflicts (level_id, relative_path, kind, external_exists, managed_exists, external_checksum, managed_checksum, external_size, managed_size, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10) ON CONFLICT(level_id, relative_path) DO UPDATE SET kind=excluded.kind, external_exists=excluded.external_exists, managed_exists=excluded.managed_exists, external_checksum=excluded.external_checksum, managed_checksum=excluded.managed_checksum, external_size=excluded.external_size, managed_size=excluded.managed_size, created_at=excluded.created_at")
        .bind(level_id).bind(rel).bind(kind).bind(i64::from(ext.is_some())).bind(i64::from(man.is_some()))
        .bind(ext.map(|i| i.checksum.as_str())).bind(man.map(|i| i.checksum.as_str())).bind(ext.map(|i| i.size).unwrap_or(0)).bind(man.map(|i| i.size).unwrap_or(0)).bind(at).execute(&state.pool).await?;
    Ok(())
}
pub async fn list_level_conflicts(
    state: &AppState,
    level_id: i64,
) -> Result<Vec<LevelSyncConflict>, ApiError> {
    let rows = sqlx::query("SELECT id, level_id, relative_path, kind, external_exists, managed_exists, external_checksum, managed_checksum, external_size, managed_size, created_at FROM level_sync_conflicts WHERE level_id = ?1 ORDER BY relative_path")
        .bind(level_id).fetch_all(&state.pool).await?;
    rows.iter()
        .map(|r| {
            Ok(LevelSyncConflict {
                id: r.try_get("id")?,
                level_id,
                relative_path: r.try_get("relative_path")?,
                kind: r.try_get("kind")?,
                external_exists: r.try_get::<i64, _>("external_exists")? != 0,
                managed_exists: r.try_get::<i64, _>("managed_exists")? != 0,
                external_checksum: r.try_get("external_checksum")?,
                managed_checksum: r.try_get("managed_checksum")?,
                external_size: r.try_get("external_size")?,
                managed_size: r.try_get("managed_size")?,
                created_at: r.try_get("created_at")?,
            })
        })
        .collect()
}

async fn insert_asset(
    state: &AppState,
    level_id: i64,
    series_id: i64,
    rel: &str,
    managed: &Path,
    origin: &str,
    synced: bool,
    at: i64,
) -> Result<i64, ApiError> {
    let path = managed.join(rel);
    let atype = asset_type_for_extension(&file_extension_lower(Path::new(rel)).unwrap_or_default())
        .ok_or_else(|| invalid("素材格式不受支持"))?;
    let text = extract_text_for_path(&path, atype)?;
    let lesson_id = ensure_lesson(state, level_id, rel).await?;
    let inf = info(managed, &path, rel.to_string())?;
    let result = sqlx::query("INSERT INTO lesson_assets (lesson_id, asset_type, file_path, extracted_text, duration_ms, created_at) VALUES (?1, ?2, ?3, ?4, NULL, ?5)")
        .bind(lesson_id).bind(atype).bind(path.to_string_lossy().to_string()).bind(text).bind(at).execute(&state.pool).await?;
    let asset_id = result.last_insert_rowid();
    sqlx::query("INSERT INTO level_file_meta (asset_id, level_id, series_id, relative_path, file_name, checksum, size_bytes, mtime, origin, last_synced_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)")
        .bind(asset_id).bind(level_id).bind(series_id).bind(rel).bind(path.file_name().and_then(|n| n.to_str()).unwrap_or("file")).bind(inf.checksum).bind(inf.size).bind(inf.mtime).bind(origin).bind(synced.then_some(at)).execute(&state.pool).await?;
    Ok(asset_id)
}

async fn replace_file(
    state: &AppState,
    record: &Record,
    source: &Info,
    dest: &Path,
    at: i64,
) -> Result<(), ApiError> {
    let atype = asset_type_for_extension(&file_extension_lower(&source.abs).unwrap_or_default())
        .ok_or_else(|| invalid("素材格式不受支持"))?;
    let text = extract_text_for_path(&source.abs, atype)?;
    copy_atomic(&source.abs, dest)?;
    let inf = info(dest.parent().unwrap_or(dest), dest, source.rel.clone())?;
    sqlx::query("UPDATE lesson_assets SET file_path = ?1, asset_type = ?2, extracted_text = ?3 WHERE id = ?4").bind(dest.to_string_lossy().to_string()).bind(atype).bind(text).bind(record.asset_id).execute(&state.pool).await?;
    sqlx::query("UPDATE level_file_meta SET checksum=?1, size_bytes=?2, mtime=?3, last_synced_at=?4 WHERE asset_id=?5").bind(inf.checksum).bind(inf.size).bind(inf.mtime).bind(at).bind(record.asset_id).execute(&state.pool).await?;
    Ok(())
}
async fn mark_synced(state: &AppState, asset_id: i64, inf: &Info, at: i64) -> Result<(), ApiError> {
    sqlx::query("UPDATE level_file_meta SET checksum=?1, size_bytes=?2, mtime=?3, last_synced_at=?4 WHERE asset_id=?5").bind(&inf.checksum).bind(inf.size).bind(inf.mtime).bind(at).bind(asset_id).execute(&state.pool).await?;
    Ok(())
}

/// Recursively align a Level's managed mirror with its associated local folder.
pub async fn sync_level_folder(
    state: &AppState,
    level_id: i64,
) -> Result<LevelSyncResult, ApiError> {
    let _guard = state.write_lock.lock().await;
    let bind = binding(state, level_id)
        .await?
        .ok_or_else(|| invalid("该分级尚未关联本地文件夹"))?;
    let ext_root = PathBuf::from(&bind.external_root);
    let man_root = PathBuf::from(&bind.managed_root);
    let at = now();
    if !ext_root.is_dir() {
        update_status(state, level_id, "error", "关联文件夹不存在或不可访问", at).await?;
        return Err(invalid("关联文件夹不存在或不可访问"));
    }
    fs::create_dir_all(&man_root).map_err(|e| io_err("创建分级镜像失败", e))?;
    let ext_root = fs::canonicalize(&ext_root).unwrap_or(ext_root);
    let man_root = fs::canonicalize(&man_root).unwrap_or(man_root);
    // Empty folders are part of the user's hierarchy and are mirrored in both directions.
    let ext_dirs = scan_dirs(&ext_root)?;
    let man_dirs = scan_dirs(&man_root)?;
    for dir in ext_dirs.difference(&man_dirs) {
        fs::create_dir_all(man_root.join(dir)).map_err(|e| io_err("同步文件夹失败", e))?;
    }
    for dir in man_dirs.difference(&ext_dirs) {
        fs::create_dir_all(ext_root.join(dir)).map_err(|e| io_err("同步文件夹失败", e))?;
    }
    let ext = scan_files(&ext_root)?;
    let man = scan_files(&man_root)?;
    let recs: HashMap<String, Record> = records(state, level_id)
        .await?
        .into_iter()
        .map(|r| (r.rel.clone(), r))
        .collect();
    sqlx::query("DELETE FROM level_sync_conflicts WHERE level_id = ?1")
        .bind(level_id)
        .execute(&state.pool)
        .await?;
    let mut out = LevelSyncResult {
        level_id,
        status: "success".into(),
        synced_at: at,
        ..Default::default()
    };
    let mut keys = BTreeSet::new();
    keys.extend(ext.keys().cloned());
    keys.extend(man.keys().cloned());
    keys.extend(recs.keys().cloned());
    for rel in keys {
        let e = ext.get(&rel);
        let m = man.get(&rel);
        let rec = recs.get(&rel).cloned();
        if let Some(r) = rec {
            let base = if r.synced {
                r.checksum.as_deref()
            } else {
                None
            };
            match (m, e) {
                (Some(mi), Some(ei)) => {
                    if mi.checksum == ei.checksum {
                        mark_synced(state, r.asset_id, mi, at).await?;
                    } else if base == Some(mi.checksum.as_str()) {
                        replace_file(state, &r, ei, &man_root.join(&rel), at).await?;
                        out.updated += 1;
                        out.pulled += 1;
                    } else if base == Some(ei.checksum.as_str()) {
                        copy_atomic(&mi.abs, &ext_root.join(&rel))?;
                        let text = extract_text_for_path(
                            &mi.abs,
                            asset_type_for_extension(
                                &file_extension_lower(Path::new(&rel)).unwrap_or_default(),
                            )
                            .unwrap_or("text"),
                        )?;
                        sqlx::query("UPDATE lesson_assets SET extracted_text=?1 WHERE id=?2")
                            .bind(text)
                            .bind(r.asset_id)
                            .execute(&state.pool)
                            .await?;
                        mark_synced(state, r.asset_id, mi, at).await?;
                        out.updated += 1;
                        out.pushed += 1;
                    } else {
                        add_conflict(
                            state,
                            level_id,
                            &rel,
                            "modified_both",
                            Some(ei),
                            Some(mi),
                            at,
                        )
                        .await?;
                    }
                }
                (Some(mi), None) => {
                    if base.is_none() {
                        copy_atomic(&mi.abs, &ext_root.join(&rel))?;
                        mark_synced(state, r.asset_id, mi, at).await?;
                        out.pushed += 1;
                    } else if base == Some(mi.checksum.as_str()) {
                        let _ = fs::remove_file(&mi.abs);
                        sqlx::query("DELETE FROM lesson_assets WHERE id=?1")
                            .bind(r.asset_id)
                            .execute(&state.pool)
                            .await?;
                        out.deleted += 1;
                    } else {
                        add_conflict(
                            state,
                            level_id,
                            &rel,
                            "external_deleted_managed_modified",
                            None,
                            Some(mi),
                            at,
                        )
                        .await?;
                    }
                }
                (None, Some(ei)) => {
                    if base.is_none() {
                        replace_file(state, &r, ei, &man_root.join(&rel), at).await?;
                        out.pulled += 1;
                    } else if base == Some(ei.checksum.as_str()) {
                        let _ = fs::remove_file(ei.abs.as_path());
                        sqlx::query("DELETE FROM lesson_assets WHERE id=?1")
                            .bind(r.asset_id)
                            .execute(&state.pool)
                            .await?;
                        out.deleted += 1;
                    } else {
                        add_conflict(
                            state,
                            level_id,
                            &rel,
                            "managed_deleted_external_modified",
                            Some(ei),
                            None,
                            at,
                        )
                        .await?;
                    }
                }
                (None, None) => {
                    sqlx::query("DELETE FROM lesson_assets WHERE id=?1")
                        .bind(r.asset_id)
                        .execute(&state.pool)
                        .await?;
                    out.deleted += 1;
                }
            }
            continue;
        }
        match (m, e) {
            (Some(mi), Some(ei)) if mi.checksum == ei.checksum => {
                insert_asset(
                    state,
                    level_id,
                    bind.series_id,
                    &rel,
                    &man_root,
                    "managed_fs",
                    true,
                    at,
                )
                .await?;
                out.added += 1;
            }
            (Some(mi), Some(ei)) => {
                add_conflict(
                    state,
                    level_id,
                    &rel,
                    "untracked_modified_both",
                    Some(ei),
                    Some(mi),
                    at,
                )
                .await?;
            }
            (Some(mi), None) => {
                insert_asset(
                    state,
                    level_id,
                    bind.series_id,
                    &rel,
                    &man_root,
                    "managed_fs",
                    true,
                    at,
                )
                .await?;
                copy_atomic(&mi.abs, &ext_root.join(&rel))?;
                out.added += 1;
            }
            (None, Some(ei)) => {
                copy_atomic(&ei.abs, &man_root.join(&rel))?;
                insert_asset(
                    state,
                    level_id,
                    bind.series_id,
                    &rel,
                    &man_root,
                    "external",
                    true,
                    at,
                )
                .await?;
                out.added += 1;
                out.pulled += 1;
            }
            (None, None) => {}
        }
    }
    out.conflicts = list_level_conflicts(state, level_id).await?;
    out.status = if out.conflicts.is_empty() {
        "success".into()
    } else {
        "conflicts".into()
    };
    out.message = if out.conflicts.is_empty() {
        format!(
            "分级同步完成：新增 {}，更新 {}，删除 {}，推送 {}，拉取 {}",
            out.added, out.updated, out.deleted, out.pushed, out.pulled
        )
    } else {
        format!(
            "发现 {} 个目录冲突，请选择保留外部文件夹或软件内容",
            out.conflicts.len()
        )
    };
    update_status(state, level_id, &out.status, &out.message, at).await?;
    Ok(out)
}

pub async fn sync_due_level_folders(state: &AppState) -> Result<Vec<LevelSyncResult>, ApiError> {
    let ids: Vec<i64> = sqlx::query_scalar("SELECT level_id FROM level_folder_bindings WHERE auto_sync_enabled=1 AND (last_sync_at IS NULL OR last_sync_at + sync_interval_sec <= ?1) ORDER BY level_id").bind(now()).fetch_all(&state.pool).await?;
    let mut out = Vec::new();
    for id in ids {
        match sync_level_folder(state, id).await {
            Ok(r) => out.push(r),
            Err(e) => {
                let _ = update_status(state, id, "error", &e.message, now()).await;
            }
        }
    }
    Ok(out)
}

pub async fn resolve_level_conflict(
    state: &AppState,
    conflict_id: i64,
    choice: &str,
) -> Result<Vec<LevelSyncConflict>, ApiError> {
    if !matches!(choice, "external" | "managed") {
        return Err(invalid("冲突选择无效"));
    }
    let _guard = state.write_lock.lock().await;
    let row = sqlx::query("SELECT level_id, relative_path, external_checksum, managed_checksum FROM level_sync_conflicts WHERE id=?1").bind(conflict_id).fetch_optional(&state.pool).await?.ok_or_else(|| invalid("冲突不存在"))?;
    let level_id: i64 = row.try_get("level_id")?;
    let rel: String = row.try_get("relative_path")?;
    let bind = binding(state, level_id)
        .await?
        .ok_or_else(|| invalid("分级未绑定目录"))?;
    let ext_path = PathBuf::from(&bind.external_root).join(&rel);
    let man_path = PathBuf::from(&bind.managed_root).join(&rel);
    let stored_e: Option<String> = row.try_get("external_checksum")?;
    let stored_m: Option<String> = row.try_get("managed_checksum")?;
    let cur_e = if ext_path.is_file() {
        Some(info(
            Path::new(&bind.external_root),
            &ext_path,
            rel.clone(),
        )?)
    } else {
        None
    };
    let cur_m = if man_path.is_file() {
        Some(info(Path::new(&bind.managed_root), &man_path, rel.clone())?)
    } else {
        None
    };
    if cur_e.as_ref().map(|i| i.checksum.as_str()) != stored_e.as_deref()
        || cur_m.as_ref().map(|i| i.checksum.as_str()) != stored_m.as_deref()
    {
        return Err(invalid("冲突文件已变化，请重新同步"));
    }
    let rec = records(state, level_id)
        .await?
        .into_iter()
        .find(|r| r.rel == rel);
    let winner = if choice == "external" { &cur_e } else { &cur_m };
    let at = now();
    match (winner, rec) {
        (Some(w), Some(r)) => {
            if choice == "external" {
                replace_file(state, &r, w, &man_path, at).await?;
            } else {
                copy_atomic(&w.abs, &ext_path)?;
                let text = extract_text_for_path(
                    &w.abs,
                    asset_type_for_extension(&file_extension_lower(&man_path).unwrap_or_default())
                        .unwrap_or("text"),
                )?;
                sqlx::query("UPDATE lesson_assets SET extracted_text=?1 WHERE id=?2")
                    .bind(text)
                    .bind(r.asset_id)
                    .execute(&state.pool)
                    .await?;
                mark_synced(state, r.asset_id, w, at).await?;
            }
        }
        (Some(w), None) => {
            if choice == "external" {
                copy_atomic(&w.abs, &man_path)?;
                insert_asset(
                    state,
                    level_id,
                    bind.series_id,
                    &rel,
                    Path::new(&bind.managed_root),
                    "external",
                    true,
                    at,
                )
                .await?;
            } else {
                insert_asset(
                    state,
                    level_id,
                    bind.series_id,
                    &rel,
                    Path::new(&bind.managed_root),
                    "managed_fs",
                    true,
                    at,
                )
                .await?;
                copy_atomic(&w.abs, &ext_path)?;
            }
        }
        (None, Some(r)) => {
            let _ = fs::remove_file(&r.file_path);
            let _ = fs::remove_file(&ext_path);
            sqlx::query("DELETE FROM lesson_assets WHERE id=?1")
                .bind(r.asset_id)
                .execute(&state.pool)
                .await?;
        }
        (None, None) => {}
    }
    sqlx::query("DELETE FROM level_sync_conflicts WHERE id=?1")
        .bind(conflict_id)
        .execute(&state.pool)
        .await?;
    let left = list_level_conflicts(state, level_id).await?;
    update_status(
        state,
        level_id,
        if left.is_empty() {
            "success"
        } else {
            "conflicts"
        },
        if left.is_empty() {
            "分级冲突已解决"
        } else {
            "仍有分级冲突待选择"
        },
        at,
    )
    .await?;
    Ok(left)
}

pub async fn create_level_folder(
    state: &AppState,
    level_id: i64,
    parent: &str,
    name: &str,
) -> Result<String, ApiError> {
    let name = clean_component(name).ok_or_else(|| invalid("文件夹名称不合法"))?;
    let parent = safe_rel(parent)?;
    let rel = if parent.is_empty() {
        name
    } else {
        format!("{parent}/{name}")
    };
    let _guard = state.write_lock.lock().await;
    let bind = binding(state, level_id)
        .await?
        .ok_or_else(|| invalid("请先关联本地文件夹"))?;
    let man = PathBuf::from(&bind.managed_root).join(&rel);
    let ext = PathBuf::from(&bind.external_root).join(&rel);
    if man.exists() || ext.exists() {
        return Err(invalid("目标文件夹已存在"));
    }
    fs::create_dir_all(&man).map_err(|e| io_err("创建软件文件夹失败", e))?;
    fs::create_dir_all(&ext).map_err(|e| io_err("创建本地文件夹失败", e))?;
    Ok(rel)
}

pub async fn rename_level_folder(
    state: &AppState,
    level_id: i64,
    relative_path: &str,
    new_name: &str,
) -> Result<String, ApiError> {
    let old_rel = safe_rel(relative_path)?;
    if old_rel.is_empty() {
        return Err(invalid("不能重命名根文件夹"));
    }
    let name = clean_component(new_name).ok_or_else(|| invalid("文件夹名称不合法"))?;
    let parent = Path::new(&old_rel)
        .parent()
        .map(rel_string)
        .unwrap_or_default();
    let new_rel = if parent.is_empty() {
        name
    } else {
        format!("{parent}/{name}")
    };
    if old_rel == new_rel {
        return Ok(new_rel);
    }
    let _guard = state.write_lock.lock().await;
    let bind = binding(state, level_id)
        .await?
        .ok_or_else(|| invalid("分级未关联文件夹"))?;
    let man_root = PathBuf::from(&bind.managed_root);
    let ext_root = PathBuf::from(&bind.external_root);
    let old_m = man_root.join(&old_rel);
    let new_m = man_root.join(&new_rel);
    let old_e = ext_root.join(&old_rel);
    let new_e = ext_root.join(&new_rel);
    if !old_m.is_dir() || new_m.exists() || new_e.exists() {
        return Err(invalid("源文件夹不存在或目标名称冲突"));
    }
    fs::rename(&old_m, &new_m).map_err(|e| io_err("重命名软件文件夹失败", e))?;
    if old_e.is_dir() {
        if let Err(e) = fs::rename(&old_e, &new_e) {
            let _ = fs::rename(&new_m, &old_m);
            return Err(io_err("重命名本地文件夹失败", e));
        }
    }
    let rows = sqlx::query("SELECT m.asset_id, m.relative_path, la.file_path FROM level_file_meta m JOIN lesson_assets la ON la.id=m.asset_id WHERE m.level_id=?1 AND (m.relative_path=?2 OR m.relative_path LIKE ?3)").bind(level_id).bind(&old_rel).bind(format!("{old_rel}/%")).fetch_all(&state.pool).await?;
    for r in rows {
        let old: String = r.try_get("relative_path")?;
        let id: i64 = r.try_get("asset_id")?;
        let new = format!("{new_rel}{}", old.strip_prefix(&old_rel).unwrap_or(""));
        let old_path = PathBuf::from(r.try_get::<String, _>("file_path")?);
        let filename = old_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file");
        let new_path = man_root.join(&new);
        sqlx::query("UPDATE level_file_meta SET relative_path=?1 WHERE asset_id=?2")
            .bind(&new)
            .bind(id)
            .execute(&state.pool)
            .await?;
        sqlx::query("UPDATE lesson_assets SET file_path=?1 WHERE id=?2")
            .bind(new_path.to_string_lossy().to_string())
            .bind(id)
            .execute(&state.pool)
            .await?;
        let _ = filename;
    }
    Ok(new_rel)
}

pub async fn add_files_to_level_folder(
    state: &AppState,
    level_id: i64,
    folder: &str,
    files: &[String],
) -> Result<LevelUploadOutput, ApiError> {
    if files.is_empty() {
        return Err(invalid("请选择至少一个文件"));
    }
    if files.len() > 500 {
        return Err(invalid("单次最多上传 500 个文件"));
    }
    let folder = safe_rel(folder)?;
    let _guard = state.write_lock.lock().await;
    let bind = binding(state, level_id)
        .await?
        .ok_or_else(|| invalid("请先关联本地文件夹"))?;
    let man_root = PathBuf::from(&bind.managed_root);
    let target_dir = man_root.join(&folder);
    fs::create_dir_all(&target_dir).map_err(|e| io_err("创建目标文件夹失败", e))?;
    let mut used: HashSet<String> = fs::read_dir(&target_dir)
        .ok()
        .into_iter()
        .flat_map(|it| it.flatten())
        .filter_map(|e| e.file_name().to_str().map(str::to_lowercase))
        .collect();
    let mut added = 0;
    for raw in files {
        let src = fs::canonicalize(PathBuf::from(raw.trim()))
            .map_err(|e| invalid(format!("无法读取上传文件: {e}")))?;
        if !src.is_file() || !is_supported_path(&src) {
            return Err(ApiError::new(
                ErrorCode::ErrIngestFormat,
                "包含不支持的文件格式",
                false,
            ));
        }
        let original = src.file_name().and_then(|n| n.to_str()).unwrap_or("file");
        let mut name = original.to_string();
        if !used.insert(name.to_lowercase()) {
            let stem = src.file_stem().and_then(|n| n.to_str()).unwrap_or("file");
            let ext = src.extension().and_then(|n| n.to_str()).unwrap_or("");
            for n in 2..10000 {
                let candidate = if ext.is_empty() {
                    format!("{stem}-{n}")
                } else {
                    format!("{stem}-{n}.{ext}")
                };
                if used.insert(candidate.to_lowercase()) {
                    name = candidate;
                    break;
                }
            }
        }
        let rel = if folder.is_empty() {
            name
        } else {
            format!("{folder}/{name}")
        };
        let dest = man_root.join(&rel);
        copy_atomic(&src, &dest)?;
        insert_asset(
            state,
            level_id,
            bind.series_id,
            &rel,
            &man_root,
            "manual",
            false,
            now(),
        )
        .await?;
        added += 1;
    }
    Ok(LevelUploadOutput {
        level_id,
        files_added: added,
        target_folder: folder,
        sync_recommended: true,
    })
}

/// Build the arbitrary-depth directory tree shown under a bound Level.
pub async fn level_folder_tree(
    state: &AppState,
    level_id: i64,
) -> Result<Option<LevelFolderNode>, ApiError> {
    let Some(bind) = binding(state, level_id).await? else {
        return Ok(None);
    };
    let root = PathBuf::from(&bind.managed_root);
    fs::create_dir_all(&root).ok();
    let rows = sqlx::query("SELECT m.asset_id, m.relative_path, m.file_name, m.size_bytes, m.origin, la.asset_type FROM level_file_meta m JOIN lesson_assets la ON la.id=m.asset_id WHERE m.level_id=?1 ORDER BY m.relative_path").bind(level_id).fetch_all(&state.pool).await?;
    let mut files_by_dir: HashMap<String, Vec<AssetFileDto>> = HashMap::new();
    for r in rows {
        let rel: String = r.try_get("relative_path")?;
        let dir = Path::new(&rel).parent().map(rel_string).unwrap_or_default();
        if !root.join(&rel).is_file() {
            continue;
        }
        files_by_dir.entry(dir).or_default().push(AssetFileDto {
            id: r.try_get("asset_id")?,
            file_name: r.try_get("file_name")?,
            asset_type: r.try_get("asset_type")?,
            relative_path: Some(rel),
            size_bytes: r.try_get("size_bytes")?,
            origin: r.try_get("origin")?,
        });
    }
    fn node(root: &Path, rel: &str, files: &HashMap<String, Vec<AssetFileDto>>) -> LevelFolderNode {
        let abs = if rel.is_empty() {
            root.to_path_buf()
        } else {
            root.join(rel)
        };
        let name = if rel.is_empty() {
            String::new()
        } else {
            abs.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string()
        };
        let mut dirs = Vec::new();
        if let Ok(entries) = fs::read_dir(&abs) {
            let mut paths: Vec<PathBuf> = entries
                .flatten()
                .filter(|e| {
                    e.file_type().map(|t| t.is_dir()).unwrap_or(false)
                        && !e.file_name().to_string_lossy().starts_with('.')
                })
                .map(|e| e.path())
                .collect();
            paths.sort();
            for p in paths {
                let child_rel = rel_string(p.strip_prefix(root).unwrap_or(&p));
                dirs.push(node(root, &child_rel, files));
            }
        }
        LevelFolderNode {
            name,
            relative_path: rel.to_string(),
            directories: dirs,
            files: files.get(rel).cloned().unwrap_or_default(),
        }
    }
    Ok(Some(node(&root, "", &files_by_dir)))
}
