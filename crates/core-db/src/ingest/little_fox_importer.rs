use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::error::{ApiError, ErrorCode};
use crate::ingest::{
    asset_type_for_extension, extract_text_for_path, file_extension_lower, is_supported_path,
};
use crate::state::AppState;

const MAX_IMPORT_FILES: usize = 3_000;
const MAX_IMPORT_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Deserialize)]
pub struct ImportSourceInput {
    pub source_path: String,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedSeriesSummary {
    pub series_id: i64,
    pub title: String,
    pub levels_created: usize,
    pub lessons_created: usize,
    pub assets_created: usize,
    pub extracted_assets: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportBatchOutput {
    pub import_root: String,
    pub series: Vec<ImportedSeriesSummary>,
    pub total_levels: usize,
    pub total_lessons: usize,
    pub total_assets: usize,
}

#[derive(Debug, Clone)]
struct StagedAsset {
    asset_type: &'static str,
    file_path: String,
    extracted_text: Option<String>,
}

#[derive(Debug, Clone)]
struct StagedLesson {
    title: String,
    assets: Vec<StagedAsset>,
}

#[derive(Debug, Clone)]
struct StagedLevel {
    level_code: String,
    title: String,
    sort_order: i64,
    lessons: Vec<StagedLesson>,
}

#[derive(Debug, Clone)]
struct StagedSeries {
    title: String,
    source_type: &'static str,
    managed_root: String,
    sync_root: Option<String>,
    levels: Vec<StagedLevel>,
}

fn absolute_path(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    }
}

fn unique_import_name() -> String {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    format!("import-{stamp}-{}", std::process::id())
}

fn collect_supported_files(
    root: &Path,
    directory: &Path,
    output: &mut Vec<PathBuf>,
) -> Result<(), ApiError> {
    let mut entries = fs::read_dir(directory)?.collect::<Result<Vec<_>, io::Error>>()?;
    entries.sort_by_key(|entry| entry.path());
    for entry in entries {
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            collect_supported_files(root, &path, output)?;
        } else if file_type.is_file() && is_supported_path(&path) {
            let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            output.push(relative);
            if output.len() > MAX_IMPORT_FILES {
                return Err(ApiError::new(
                    ErrorCode::ErrIngestFormat,
                    format!("import contains more than {MAX_IMPORT_FILES} supported files"),
                    false,
                ));
            }
        }
    }
    Ok(())
}

fn copy_supported_folder(source: &Path, destination: &Path) -> Result<Vec<PathBuf>, ApiError> {
    let mut relative_files = Vec::new();
    collect_supported_files(source, source, &mut relative_files)?;
    if relative_files.is_empty() {
        return Err(ApiError::new(
            ErrorCode::ErrIngestFormat,
            "the selected folder contains no supported course assets",
            false,
        ));
    }
    let mut total_bytes = 0u64;
    for relative in &relative_files {
        let from = source.join(relative);
        let metadata = fs::metadata(&from)?;
        total_bytes = total_bytes.saturating_add(metadata.len());
        if total_bytes > MAX_IMPORT_BYTES {
            return Err(ApiError::new(
                ErrorCode::ErrIngestFormat,
                "import exceeds the 1 GiB size limit",
                false,
            ));
        }
        let to = destination.join(relative);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(&from, &to)?;
    }
    Ok(relative_files)
}

fn extract_zip(source: &Path, destination: &Path) -> Result<Vec<PathBuf>, ApiError> {
    let file = File::open(source)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|error| {
        ApiError::new(
            ErrorCode::ErrIngestFormat,
            format!("unable to open ZIP archive: {error}"),
            false,
        )
    })?;
    if archive.len() > MAX_IMPORT_FILES {
        return Err(ApiError::new(
            ErrorCode::ErrIngestFormat,
            format!("ZIP archive contains more than {MAX_IMPORT_FILES} entries"),
            false,
        ));
    }
    let mut declared_bytes = 0u64;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|error| {
            ApiError::new(
                ErrorCode::ErrIngestParse,
                format!("unable to read ZIP entry: {error}"),
                false,
            )
        })?;
        declared_bytes = declared_bytes.saturating_add(entry.size());
        if declared_bytes > MAX_IMPORT_BYTES {
            return Err(ApiError::new(
                ErrorCode::ErrIngestFormat,
                "ZIP archive exceeds the 1 GiB size limit",
                false,
            ));
        }
    }
    let mut count = 0usize;
    let mut actual_bytes = 0u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| {
            ApiError::new(
                ErrorCode::ErrIngestParse,
                format!("unable to read ZIP entry: {error}"),
                false,
            )
        })?;
        let Some(relative) = entry.enclosed_name().map(PathBuf::from) else {
            return Err(ApiError::new(
                ErrorCode::ErrIngestFormat,
                "ZIP archive contains an unsafe path",
                false,
            ));
        };
        if relative.is_absolute()
            || relative.components().any(|component| {
                matches!(
                    component,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            })
        {
            return Err(ApiError::new(
                ErrorCode::ErrIngestFormat,
                "ZIP archive contains an unsafe path",
                false,
            ));
        }
        if entry.is_dir() {
            fs::create_dir_all(destination.join(&relative))?;
            continue;
        }
        count += 1;
        if count > MAX_IMPORT_FILES {
            return Err(ApiError::new(
                ErrorCode::ErrIngestFormat,
                "ZIP archive contains too many files",
                false,
            ));
        }
        let target = destination.join(&relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut output = File::create(&target)?;
        let copied = io::copy(&mut entry, &mut output).map_err(|error| {
            ApiError::new(
                ErrorCode::ErrIngestParse,
                format!("unable to extract ZIP entry: {error}"),
                false,
            )
        })?;
        actual_bytes = actual_bytes.saturating_add(copied);
        if actual_bytes > MAX_IMPORT_BYTES {
            return Err(ApiError::new(
                ErrorCode::ErrIngestFormat,
                "extracted ZIP data exceeds the 1 GiB size limit",
                false,
            ));
        }
    }
    let mut relative_files = Vec::new();
    collect_supported_files(destination, destination, &mut relative_files)?;
    if relative_files.is_empty() {
        return Err(ApiError::new(
            ErrorCode::ErrIngestFormat,
            "the ZIP archive contains no supported course assets",
            false,
        ));
    }
    Ok(relative_files)
}

fn unwrap_single_directory(root: &Path) -> Result<PathBuf, ApiError> {
    let entries = fs::read_dir(root)?.collect::<Result<Vec<_>, io::Error>>()?;
    if entries.len() == 1 && entries[0].file_type()?.is_dir() {
        return Ok(entries[0].path());
    }
    Ok(root.to_path_buf())
}

fn parse_unsigned_digits(input: &str) -> Option<String> {
    let mut digits = String::new();
    let mut started = false;
    for ch in input.chars() {
        if ch.is_ascii_digit() {
            started = true;
            digits.push(ch);
        } else if started {
            break;
        }
    }
    (!digits.is_empty()).then_some(digits)
}

fn level_from_component(component: &str) -> Option<(String, String)> {
    let trimmed = component.trim();
    let lower = trimmed.to_ascii_lowercase();
    let compact = lower.replace(['_', '-'], " ");
    let prefix = if compact.starts_with("level") {
        "L"
    } else if compact.starts_with('l')
        && compact.chars().nth(1).is_some_and(|ch| ch.is_ascii_digit())
    {
        "L"
    } else if compact.starts_with("book") {
        "BOOK"
    } else if compact.starts_with("grade") {
        "GRADE"
    } else if compact.starts_with("stage") {
        "STAGE"
    } else if compact.starts_with("unit") {
        "UNIT"
    } else {
        return None;
    };
    let code = match parse_unsigned_digits(trimmed) {
        Some(number) => format!("{prefix}{number}"),
        None if prefix == "L" && lower.starts_with('l') && trimmed.len() <= 4 => {
            trimmed.to_ascii_uppercase()
        }
        None => format!(
            "{prefix}-{}",
            trimmed.to_ascii_uppercase().replace([' ', '_', '-'], "")
        ),
    };
    Some((code, trimmed.to_string()))
}

fn is_asset_bucket(component: &str) -> bool {
    let lower = component.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "audio"
            | "audios"
            | "video"
            | "videos"
            | "subtitle"
            | "subtitles"
            | "captions"
            | "sub"
            | "subs"
            | "pdf"
            | "pdfs"
            | "docx"
            | "docs"
            | "documents"
            | "text"
            | "texts"
            | "transcript"
            | "transcripts"
            | "material"
            | "materials"
            | "resource"
            | "resources"
    )
}

fn normalized_stem(path: &Path) -> String {
    let mut stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("lesson")
        .trim()
        .to_string();
    loop {
        let lower = stem.to_ascii_lowercase();
        let language_suffix = [
            ".en", ".eng", ".zh", ".chs", ".cht", ".us", ".uk", "_en", "_zh",
        ]
        .iter()
        .find(|suffix| lower.ends_with(**suffix))
        .copied();
        if let Some(suffix) = language_suffix {
            let new_len = stem.len().saturating_sub(suffix.len());
            if new_len > 0 {
                stem.truncate(new_len);
                continue;
            }
        }
        break;
    }
    stem
}

fn is_generic_stem(stem: &str) -> bool {
    let lower = stem.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "video"
            | "audio"
            | "subtitle"
            | "subtitles"
            | "captions"
            | "caption"
            | "transcript"
            | "transcripts"
            | "track"
            | "lesson"
            | "main"
            | "index"
            | "document"
            | "notes"
    ) || lower.starts_with("track ")
        || lower.starts_with("track_")
        || lower.starts_with("audio ")
        || lower.starts_with("video ")
}

fn clean_title(raw: &str) -> String {
    raw.replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn asset_type_order(asset_type: &str) -> i64 {
    match asset_type {
        "video" => 0,
        "audio" => 1,
        "subtitle" => 2,
        "pdf" => 3,
        "docx" => 4,
        _ => 5,
    }
}

fn build_staged_series(
    title: String,
    root: &Path,
    files: &[PathBuf],
    forced_root_level: Option<(String, String)>,
) -> Result<StagedSeries, ApiError> {
    // level_code -> lesson_key -> assets
    let mut grouped: BTreeMap<String, (String, BTreeMap<String, Vec<StagedAsset>>)> =
        BTreeMap::new();
    for relative in files {
        let extension = file_extension_lower(relative).unwrap_or_default();
        let Some(asset_type) = asset_type_for_extension(&extension) else {
            continue;
        };
        let staged_path = root.join(relative);
        let components: Vec<String> = relative
            .parent()
            .map(|parent| {
                parent
                    .components()
                    .filter_map(|component| component.as_os_str().to_str().map(ToString::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let level_position = components
            .iter()
            .position(|component| level_from_component(component).is_some());
        let (level_code, level_title, after_level) = if let Some(position) = level_position {
            let (code, display) = level_from_component(&components[position])
                .unwrap_or_else(|| ("L1".into(), "Level 1".into()));
            (code, display, &components[position + 1..])
        } else if let Some((code, display)) = &forced_root_level {
            (code.clone(), display.clone(), components.as_slice())
        } else {
            (
                "L1".to_string(),
                "Level 1".to_string(),
                components.as_slice(),
            )
        };
        let meaningful: Vec<&String> = after_level
            .iter()
            .filter(|component| !is_asset_bucket(component))
            .collect();
        let stem = normalized_stem(relative);
        let lesson_key = if let Some(first) = meaningful.first() {
            // The first folder after the level is the episode. For flat level
            // folders, the filename stem keeps audio/subtitle pairs together.
            if after_level
                .first()
                .is_some_and(|component| is_asset_bucket(component))
                && meaningful.len() >= 2
            {
                format!("{}", meaningful.last().copied().unwrap_or(first))
            } else if level_position.is_some() || forced_root_level.is_some() {
                (*first).clone()
            } else {
                meaningful
                    .last()
                    .map(|value| (*value).clone())
                    .unwrap_or_else(|| stem.clone())
            }
        } else if after_level
            .first()
            .is_some_and(|component| is_asset_bucket(component))
            || is_generic_stem(&stem)
        {
            "__lesson__".to_string()
        } else {
            stem.clone()
        };
        let extracted_text = extract_text_for_path(&staged_path, asset_type).map_err(|error| {
            error.with_details(serde_json::json!({ "file": relative.to_string_lossy() }))
        })?;
        let asset = StagedAsset {
            asset_type,
            file_path: absolute_path(&staged_path).to_string_lossy().to_string(),
            extracted_text,
        };
        let level_entry = grouped
            .entry(level_code)
            .or_insert_with(|| (level_title, BTreeMap::new()));
        level_entry.1.entry(lesson_key).or_default().push(asset);
    }

    if grouped.is_empty() {
        return Err(ApiError::new(
            ErrorCode::ErrIngestFormat,
            "no supported course assets could be grouped",
            false,
        ));
    }
    let mut level_entries: Vec<_> = grouped.into_iter().collect();
    level_entries.sort_by(|(left_code, _), (right_code, _)| {
        let left_num =
            parse_unsigned_digits(left_code).and_then(|digits| digits.parse::<i64>().ok());
        let right_num =
            parse_unsigned_digits(right_code).and_then(|digits| digits.parse::<i64>().ok());
        left_num
            .cmp(&right_num)
            .then_with(|| left_code.cmp(right_code))
    });
    let mut levels = Vec::new();
    let mut lesson_serial = 0usize;
    for (sort_index, (level_code, (level_title, lesson_map))) in
        level_entries.into_iter().enumerate()
    {
        let mut lessons = Vec::new();
        for (key, mut assets) in lesson_map {
            lesson_serial += 1;
            assets.sort_by(|left, right| {
                asset_type_order(left.asset_type)
                    .cmp(&asset_type_order(right.asset_type))
                    .then_with(|| left.file_path.cmp(&right.file_path))
            });
            let title = if key == "__lesson__" {
                format!("Lesson {lesson_serial:02}")
            } else {
                clean_title(&key)
            };
            lessons.push(StagedLesson { title, assets });
        }
        levels.push(StagedLevel {
            level_code,
            title: level_title,
            sort_order: (sort_index + 1) as i64,
            lessons,
        });
    }
    let source_type = if title.to_ascii_lowercase().contains("little fox") {
        "little_fox"
    } else {
        "custom"
    };
    Ok(StagedSeries {
        title,
        source_type,
        managed_root: absolute_path(root).to_string_lossy().to_string(),
        sync_root: None,
        levels,
    })
}

fn stage_series(
    root: &Path,
    original_source: &Path,
    title_hint: Option<&str>,
) -> Result<Vec<StagedSeries>, ApiError> {
    let mut relative_files = Vec::new();
    collect_supported_files(root, root, &mut relative_files)?;
    if relative_files.is_empty() {
        return Err(ApiError::new(
            ErrorCode::ErrIngestFormat,
            "no supported files found",
            false,
        ));
    }
    let mut top_directories: BTreeSet<String> = BTreeSet::new();
    let mut has_root_files = false;
    for relative in &relative_files {
        let mut components = relative.components();
        let first = components.next();
        if components.next().is_some() {
            if let Some(Component::Normal(name)) = first {
                top_directories.insert(name.to_string_lossy().to_string());
            }
        } else {
            has_root_files = true;
        }
    }
    let root_name = root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Imported Course")
        .to_string();
    let original_name = original_source
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(&root_name)
        .to_string();
    let source_stem = original_source
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or(&original_name)
        .to_string();
    let staging_root = root_name.starts_with("import-");
    let root_level = if staging_root {
        None
    } else {
        level_from_component(&root_name)
    };
    let selected_folder_level = if original_source.is_dir() {
        level_from_component(&original_name)
    } else {
        None
    };
    let all_buckets =
        !top_directories.is_empty() && top_directories.iter().all(|name| is_asset_bucket(name));
    let single_series = has_root_files
        || top_directories.len() <= 1
        || top_directories
            .iter()
            .any(|name| level_from_component(name).is_some())
        || all_buckets
        || selected_folder_level.is_some();

    if single_series {
        let title = if let Some(hint) = title_hint.filter(|hint| !hint.trim().is_empty()) {
            hint.trim().to_string()
        } else if title_hint.is_some() && !source_stem.is_empty() {
            source_stem.clone()
        } else if selected_folder_level.is_some() {
            original_source
                .parent()
                .and_then(|parent| parent.file_name())
                .and_then(|name| name.to_str())
                .map(clean_title)
                .filter(|name| !name.is_empty() && name != "/")
                .unwrap_or_else(|| "Imported Course".to_string())
        } else if original_source.is_file() && !staging_root {
            clean_title(&root_name)
        } else if !source_stem.is_empty() {
            clean_title(&source_stem)
        } else {
            clean_title(&root_name)
        };
        let forced_root_level = selected_folder_level.or(root_level);
        // If the only top directory is a wrapper around level folders, group
        // from the wrapper root so its Level children remain separate levels.
        return Ok(vec![build_staged_series(
            title,
            root,
            &relative_files,
            forced_root_level,
        )?]);
    }

    let mut staged = Vec::new();
    for top in top_directories {
        let files: Vec<PathBuf> = relative_files
            .iter()
            .filter_map(|relative| {
                let mut components = relative.components();
                match components.next() {
                    Some(Component::Normal(name)) if name.to_string_lossy() == top => {
                        Some(components.collect::<PathBuf>())
                    }
                    _ => None,
                }
            })
            .filter(|relative| !relative.as_os_str().is_empty())
            .collect();
        if !files.is_empty() {
            staged.push(build_staged_series(
                clean_title(&top),
                &root.join(&top),
                &files,
                None,
            )?);
        }
    }
    if staged.is_empty() {
        return Err(ApiError::new(
            ErrorCode::ErrIngestFormat,
            "nothing could be imported",
            false,
        ));
    }
    Ok(staged)
}

async fn persist_staged(
    state: &AppState,
    staged: Vec<StagedSeries>,
) -> Result<Vec<ImportedSeriesSummary>, ApiError> {
    let _guard = state.write_lock.lock().await;
    let now = Utc::now().timestamp();
    let mut tx = state.pool.begin().await?;
    let mut summaries = Vec::new();
    for series in staged {
        let series_result = sqlx::query(
            "INSERT INTO series (title, source_type, description, cover_path, created_at, updated_at) VALUES (?1, ?2, ?3, NULL, ?4, ?4)",
        )
        .bind(&series.title)
        .bind(series.source_type)
        .bind(Some("Imported from local course material"))
        .bind(now)
        .execute(&mut *tx)
        .await?;
        let series_id = series_result.last_insert_rowid();
        sqlx::query(
            r#"
            INSERT INTO course_sync_settings
                (series_id, sync_root, managed_root, auto_sync_enabled, sync_interval_sec,
                 last_sync_status, last_sync_message, updated_at)
            VALUES (?1, ?2, ?3, 0, 900, 'idle', ?4, ?5)
            "#,
        )
        .bind(series_id)
        .bind(&series.sync_root)
        .bind(&series.managed_root)
        .bind(if series.sync_root.is_some() {
            "已导入并绑定外部同步文件夹"
        } else {
            "已导入到应用受管目录"
        })
        .bind(now)
        .execute(&mut *tx)
        .await?;
        let mut lessons_created = 0usize;
        let mut assets_created = 0usize;
        let mut extracted_assets = 0usize;
        for level in &series.levels {
            let level_result = sqlx::query(
                "INSERT INTO levels (series_id, level_code, title, sort_order) VALUES (?1, ?2, ?3, ?4)",
            )
            .bind(series_id)
            .bind(&level.level_code)
            .bind(&level.title)
            .bind(level.sort_order)
            .execute(&mut *tx)
            .await?;
            let level_id = level_result.last_insert_rowid();
            for (lesson_index, lesson) in level.lessons.iter().enumerate() {
                let lesson_result = sqlx::query(
                    "INSERT INTO lessons (level_id, title, summary, duration_ms, sort_order, is_completed, created_at) VALUES (?1, ?2, NULL, 0, ?3, 0, ?4)",
                )
                .bind(level_id)
                .bind(&lesson.title)
                .bind((lesson_index + 1) as i64)
                .bind(now)
                .execute(&mut *tx)
                .await?;
                let lesson_id = lesson_result.last_insert_rowid();
                lessons_created += 1;
                for asset in &lesson.assets {
                    let asset_result = sqlx::query(
                        "INSERT INTO lesson_assets (lesson_id, asset_type, file_path, extracted_text, duration_ms, created_at) VALUES (?1, ?2, ?3, ?4, NULL, ?5)",
                    )
                    .bind(lesson_id)
                    .bind(asset.asset_type)
                    .bind(&asset.file_path)
                    .bind(&asset.extracted_text)
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;
                    let asset_id = asset_result.last_insert_rowid();
                    if let Ok(relative) =
                        Path::new(&asset.file_path).strip_prefix(Path::new(&series.managed_root))
                    {
                        let relative_text = relative.to_string_lossy().replace('\\', "/");
                        let metadata = fs::metadata(&asset.file_path)?;
                        let checksum =
                            crate::db::course_sync::sha256_file(Path::new(&asset.file_path))?;
                        sqlx::query(
                            r#"
                            INSERT INTO course_asset_meta
                                (asset_id, series_id, relative_path, file_name, checksum, size_bytes, mtime, origin, last_synced_at)
                            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'import', ?8)
                            "#,
                        )
                        .bind(asset_id)
                        .bind(series_id)
                        .bind(relative_text)
                        .bind(relative.file_name().and_then(|value| value.to_str()).unwrap_or("file"))
                        .bind(checksum)
                        .bind(metadata.len() as i64)
                        .bind(metadata.modified().ok().and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map(|duration| duration.as_secs() as i64))
                        .bind(if series.sync_root.is_some() { Some(now) } else { None })
                        .execute(&mut *tx)
                        .await?;
                    }
                    assets_created += 1;
                    if asset
                        .extracted_text
                        .as_ref()
                        .is_some_and(|text| !text.trim().is_empty())
                    {
                        extracted_assets += 1;
                    }
                }
            }
        }
        summaries.push(ImportedSeriesSummary {
            series_id,
            title: series.title,
            levels_created: series.levels.len(),
            lessons_created,
            assets_created,
            extracted_assets,
        });
    }
    tx.commit().await?;
    Ok(summaries)
}

pub async fn import_source(
    state: &AppState,
    input: ImportSourceInput,
    managed_root: &Path,
) -> Result<ImportBatchOutput, ApiError> {
    let source = absolute_path(Path::new(&input.source_path));
    let metadata = fs::metadata(&source).map_err(|error| {
        ApiError::new(
            ErrorCode::ErrIngestFormat,
            format!("unable to open import source: {error}"),
            false,
        )
    })?;
    if !metadata.is_file() && !metadata.is_dir() {
        return Err(ApiError::new(
            ErrorCode::ErrIngestFormat,
            "import source must be a folder or ZIP archive",
            false,
        ));
    }
    let is_zip = metadata.is_file() && file_extension_lower(&source).as_deref() == Some("zip");
    if metadata.is_file() && !is_zip {
        return Err(ApiError::new(
            ErrorCode::ErrIngestFormat,
            "only folders and ZIP archives can be imported as courses",
            false,
        ));
    }
    fs::create_dir_all(managed_root)?;
    let import_root = managed_root.join(unique_import_name());
    fs::create_dir_all(&import_root)?;
    let source_clone = source.clone();
    let import_root_clone = import_root.clone();
    let title_hint = input.title.clone();
    let staged_result =
        tokio::task::spawn_blocking(move || -> Result<Vec<StagedSeries>, ApiError> {
            if source_clone.is_dir() {
                copy_supported_folder(&source_clone, &import_root_clone)?;
                let mut staged =
                    stage_series(&import_root_clone, &source_clone, title_hint.as_deref())?;
                for series in &mut staged {
                    let relative_root = Path::new(&series.managed_root)
                        .strip_prefix(&import_root_clone)
                        .map(Path::to_path_buf)
                        .unwrap_or_default();
                    let external_root = fs::canonicalize(source_clone.join(relative_root))?;
                    series.sync_root = Some(external_root.to_string_lossy().to_string());
                }
                Ok(staged)
            } else {
                extract_zip(&source_clone, &import_root_clone)?;
                let effective_root = unwrap_single_directory(&import_root_clone)?;
                stage_series(&effective_root, &source_clone, title_hint.as_deref())
            }
        })
        .await
        .map_err(|error| ApiError::internal(format!("import worker failed: {error}")))?;
    let staged = match staged_result {
        Ok(staged) => staged,
        Err(error) => {
            let _ = fs::remove_dir_all(&import_root);
            return Err(error);
        }
    };
    let summaries = persist_staged(state, staged).await?;
    let total_levels = summaries.iter().map(|item| item.levels_created).sum();
    let total_lessons = summaries.iter().map(|item| item.lessons_created).sum();
    let total_assets = summaries.iter().map(|item| item.assets_created).sum();
    Ok(ImportBatchOutput {
        import_root: import_root.to_string_lossy().to_string(),
        series: summaries,
        total_levels,
        total_lessons,
        total_assets,
    })
}
