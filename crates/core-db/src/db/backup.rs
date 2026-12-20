use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Connection, Row};

use crate::error::{ApiError, ErrorCode};
use crate::state::AppState;

const REQUIRED_TABLES: [&str; 12] = [
    "schema_migrations",
    "series",
    "levels",
    "lessons",
    "lesson_assets",
    "ab_segments",
    "flashcards",
    "review_logs",
    "tree_species",
    "forest_trees",
    "focus_sessions",
    "app_settings",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupInfo {
    pub path: String,
    pub size_bytes: u64,
    pub exported_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreInfo {
    pub path: String,
    pub tables_restored: usize,
    pub restored_at: i64,
}

fn absolute(path: &str) -> PathBuf {
    let candidate = PathBuf::from(path);
    if candidate.is_absolute() {
        candidate
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(&candidate))
            .unwrap_or(candidate)
    }
}

fn quote_sql_string(path: &Path) -> Result<String, ApiError> {
    let text = path
        .to_str()
        .ok_or_else(|| ApiError::invalid_input("backup path must be valid UTF-8"))?;
    Ok(text.replace('\'', "''"))
}

pub async fn export_snapshot(state: &AppState, destination: &str) -> Result<BackupInfo, ApiError> {
    if destination.trim().is_empty() {
        return Err(ApiError::invalid_input(
            "backup destination must not be empty",
        ));
    }
    let target = absolute(destination.trim());
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let temp = target.with_file_name(format!(
        ".{}.tmp-{nonce}",
        target
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("grove-backup")
    ));
    if temp.exists() {
        let _ = std::fs::remove_file(&temp);
    }
    let escaped = quote_sql_string(&temp)?;
    let _guard = state.write_lock.lock().await;
    let vacuum_result = sqlx::query(&format!("VACUUM INTO '{escaped}'"))
        .execute(&state.pool)
        .await;
    drop(_guard);
    if let Err(error) = vacuum_result {
        let _ = std::fs::remove_file(&temp);
        return Err(error.into());
    }
    if target.exists() {
        std::fs::remove_file(&target)?;
    }
    std::fs::rename(&temp, &target)?;
    let size_bytes = std::fs::metadata(&target)?.len();
    Ok(BackupInfo {
        path: target.to_string_lossy().to_string(),
        size_bytes,
        exported_at: Utc::now().timestamp(),
    })
}

async fn validate_backup(path: &Path) -> Result<(), ApiError> {
    if !path.is_file() {
        return Err(ApiError::invalid_input("backup file does not exist"));
    }
    let options = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .foreign_keys(true);
    let mut connection = sqlx::SqliteConnection::connect_with(&options)
        .await
        .map_err(|error| {
            ApiError::new(
                ErrorCode::ErrIngestFormat,
                format!("unable to open SQLite backup: {error}"),
                false,
            )
        })?;
    let check: String = sqlx::query_scalar("PRAGMA quick_check")
        .fetch_one(&mut connection)
        .await?;
    if check != "ok" {
        let _ = connection.close().await;
        return Err(ApiError::new(
            ErrorCode::ErrIngestFormat,
            format!("SQLite backup failed integrity check: {check}"),
            false,
        ));
    }
    let table_rows = sqlx::query("SELECT name FROM sqlite_master WHERE type = 'table'")
        .fetch_all(&mut connection)
        .await?;
    let tables: std::collections::HashSet<String> = table_rows
        .iter()
        .filter_map(|row| row.try_get::<String, _>("name").ok())
        .collect();
    let missing: Vec<&str> = REQUIRED_TABLES
        .iter()
        .copied()
        .filter(|table| !tables.contains(*table))
        .collect();
    if !missing.is_empty() {
        let _ = connection.close().await;
        return Err(ApiError::new(
            ErrorCode::ErrIngestFormat,
            format!("backup is missing required tables: {missing:?}"),
            false,
        ));
    }
    let fk_violations = sqlx::query("PRAGMA foreign_key_check")
        .fetch_all(&mut connection)
        .await?;
    let _ = connection.close().await;
    if !fk_violations.is_empty() {
        return Err(ApiError::new(
            ErrorCode::ErrIngestFormat,
            "backup contains foreign-key violations",
            false,
        ));
    }
    Ok(())
}

pub async fn restore_snapshot(state: &AppState, source: &str) -> Result<RestoreInfo, ApiError> {
    if source.trim().is_empty() {
        return Err(ApiError::invalid_input("backup source must not be empty"));
    }
    let path = absolute(source.trim());
    validate_backup(&path).await?;
    let path_text = path
        .to_str()
        .ok_or_else(|| ApiError::invalid_input("backup path must be valid UTF-8"))?
        .to_string();
    let _guard = state.write_lock.lock().await;
    let mut connection = state.pool.acquire().await?;
    sqlx::query("PRAGMA foreign_keys = OFF")
        .execute(&mut *connection)
        .await?;
    if let Err(error) = sqlx::query("ATTACH DATABASE ?1 AS restore_db")
        .bind(&path_text)
        .execute(&mut *connection)
        .await
    {
        let _ = sqlx::query("PRAGMA foreign_keys = ON")
            .execute(&mut *connection)
            .await;
        return Err(error.into());
    }
    let backup_tables: std::collections::HashSet<String> =
        sqlx::query_scalar("SELECT name FROM restore_db.sqlite_master WHERE type = 'table'")
            .fetch_all(&mut *connection)
            .await?
            .into_iter()
            .collect();
    let optional_tables = [
        "course_sync_settings",
        "level_profiles",
        "course_asset_meta",
        "sync_conflicts",
        "level_folder_bindings",
        "level_file_meta",
        "level_sync_conflicts",
    ];
    let restored_optional = optional_tables
        .iter()
        .filter(|table| backup_tables.contains(**table))
        .count();
    let restore_result: Result<(), ApiError> = async {
        let mut tx = connection.begin().await?;
        for table in [
            "level_sync_conflicts",
            "level_file_meta",
            "level_folder_bindings",
            "sync_conflicts",
            "course_asset_meta",
            "course_sync_settings",
            "level_profiles",
            "review_logs",
            "focus_sessions",
            "ab_segments",
            "flashcards",
            "lesson_assets",
            "lessons",
            "levels",
            "forest_trees",
            "series",
            "app_settings",
            "tree_species",
            "schema_migrations",
        ] {
            sqlx::query(&format!("DELETE FROM main.{table}")).execute(&mut *tx).await?;
        }
        // Keep the canonical initial seed species even if an older snapshot
        // predates one of the five species; otherwise restore exactly.
        for statement in [
            "INSERT INTO main.schema_migrations (version, applied_at) SELECT version, applied_at FROM restore_db.schema_migrations",
            "INSERT INTO main.tree_species (id, name_zh, name_en, energy_required, title_badge, sort_order) SELECT id, name_zh, name_en, energy_required, title_badge, sort_order FROM restore_db.tree_species",
            "INSERT INTO main.series (id, title, source_type, description, cover_path, created_at, updated_at) SELECT id, title, source_type, description, cover_path, created_at, updated_at FROM restore_db.series",
            "INSERT INTO main.levels (id, series_id, level_code, title, sort_order) SELECT id, series_id, level_code, title, sort_order FROM restore_db.levels",
            "INSERT INTO main.lessons (id, level_id, title, summary, duration_ms, sort_order, is_completed, created_at) SELECT id, level_id, title, summary, duration_ms, sort_order, is_completed, created_at FROM restore_db.lessons",
            "INSERT INTO main.lesson_assets (id, lesson_id, asset_type, file_path, extracted_text, duration_ms, created_at) SELECT id, lesson_id, asset_type, file_path, extracted_text, duration_ms, created_at FROM restore_db.lesson_assets",
            "INSERT INTO main.ab_segments (id, asset_id, label, start_ms, end_ms, repeat_count, created_at) SELECT id, asset_id, label, start_ms, end_ms, repeat_count, created_at FROM restore_db.ab_segments",
            "INSERT INTO main.flashcards (id, lesson_id, entry_type, term, phonetic_us, pos_summary, ai_payload_json, source_context, ease_factor, interval_days, repetitions, lapses, due_at, last_reviewed_at, created_at, updated_at) SELECT id, lesson_id, entry_type, term, phonetic_us, pos_summary, ai_payload_json, source_context, ease_factor, interval_days, repetitions, lapses, due_at, last_reviewed_at, created_at, updated_at FROM restore_db.flashcards",
            "INSERT INTO main.review_logs (id, card_id, quality, review_mode, response_ms, reviewed_at) SELECT id, card_id, quality, review_mode, response_ms, reviewed_at FROM restore_db.review_logs",
            "INSERT INTO main.forest_trees (id, species_id, status, energy_current, pomodoro_count, linked_series_id, planted_at, matured_at) SELECT id, species_id, status, energy_current, pomodoro_count, linked_series_id, planted_at, matured_at FROM restore_db.forest_trees",
            "INSERT INTO main.focus_sessions (id, tree_id, lesson_id, duration_sec, base_energy, bonus_energy, completed, started_at, ended_at) SELECT id, tree_id, lesson_id, duration_sec, base_energy, bonus_energy, completed, started_at, ended_at FROM restore_db.focus_sessions",
            "INSERT INTO main.app_settings (key, value_json, updated_at) SELECT key, value_json, updated_at FROM restore_db.app_settings",
        ] {
            sqlx::query(statement).execute(&mut *tx).await?;
        }
        if backup_tables.contains("course_sync_settings") {
            sqlx::query("INSERT INTO main.course_sync_settings (series_id, sync_root, managed_root, auto_sync_enabled, sync_interval_sec, last_sync_at, last_sync_status, last_sync_message, updated_at) SELECT series_id, sync_root, managed_root, auto_sync_enabled, sync_interval_sec, last_sync_at, last_sync_status, last_sync_message, updated_at FROM restore_db.course_sync_settings")
                .execute(&mut *tx)
                .await?;
        }
        if backup_tables.contains("level_profiles") {
            sqlx::query("INSERT INTO main.level_profiles (level_id, description, cover_path, updated_at) SELECT level_id, description, cover_path, updated_at FROM restore_db.level_profiles")
                .execute(&mut *tx)
                .await?;
        }
        if backup_tables.contains("course_asset_meta") {
            sqlx::query("INSERT INTO main.course_asset_meta (asset_id, series_id, relative_path, file_name, checksum, size_bytes, mtime, origin, last_synced_at) SELECT asset_id, series_id, relative_path, file_name, checksum, size_bytes, mtime, origin, last_synced_at FROM restore_db.course_asset_meta")
                .execute(&mut *tx)
                .await?;
        }
        if backup_tables.contains("sync_conflicts") {
            sqlx::query("INSERT INTO main.sync_conflicts (id, series_id, relative_path, kind, external_exists, managed_exists, external_checksum, managed_checksum, external_size, managed_size, external_mtime, managed_mtime, created_at) SELECT id, series_id, relative_path, kind, external_exists, managed_exists, external_checksum, managed_checksum, external_size, managed_size, external_mtime, managed_mtime, created_at FROM restore_db.sync_conflicts")
                .execute(&mut *tx)
                .await?;
        }
        if backup_tables.contains("level_folder_bindings") {
            sqlx::query("INSERT INTO main.level_folder_bindings (level_id, series_id, external_root, managed_root, auto_sync_enabled, sync_interval_sec, last_sync_at, last_sync_status, last_sync_message, updated_at) SELECT level_id, series_id, external_root, managed_root, auto_sync_enabled, sync_interval_sec, last_sync_at, last_sync_status, last_sync_message, updated_at FROM restore_db.level_folder_bindings")
                .execute(&mut *tx)
                .await?;
        }
        if backup_tables.contains("level_file_meta") {
            sqlx::query("INSERT INTO main.level_file_meta (asset_id, level_id, series_id, relative_path, file_name, checksum, size_bytes, mtime, origin, last_synced_at) SELECT asset_id, level_id, series_id, relative_path, file_name, checksum, size_bytes, mtime, origin, last_synced_at FROM restore_db.level_file_meta")
                .execute(&mut *tx)
                .await?;
        }
        if backup_tables.contains("level_sync_conflicts") {
            sqlx::query("INSERT INTO main.level_sync_conflicts (id, level_id, relative_path, kind, external_exists, managed_exists, external_checksum, managed_checksum, external_size, managed_size, external_mtime, managed_mtime, created_at) SELECT id, level_id, relative_path, kind, external_exists, managed_exists, external_checksum, managed_checksum, external_size, managed_size, external_mtime, managed_mtime, created_at FROM restore_db.level_sync_conflicts")
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("INSERT OR IGNORE INTO main.schema_migrations (version, applied_at) VALUES ('0003_course_sync', ?1)")
            .bind(Utc::now().timestamp())
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT OR IGNORE INTO main.schema_migrations (version, applied_at) VALUES ('0004_level_folders', ?1)")
            .bind(Utc::now().timestamp())
            .execute(&mut *tx)
            .await?;
        let violations = sqlx::query("PRAGMA foreign_key_check")
            .fetch_all(&mut *tx)
            .await?;
        if !violations.is_empty() {
            return Err(ApiError::new(
                ErrorCode::ErrDbConstraint,
                "restored snapshot violates foreign keys; transaction rolled back",
                false,
            ));
        }
        tx.commit().await?;
        sqlx::query("INSERT INTO lesson_assets_fts(lesson_assets_fts) VALUES ('rebuild')")
            .execute(&mut *connection)
            .await?;
        Ok(())
    }
    .await;
    let detach_result = sqlx::query("DETACH DATABASE restore_db")
        .execute(&mut *connection)
        .await;
    let fk_result = sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut *connection)
        .await;
    drop(connection);
    restore_result?;
    detach_result?;
    fk_result?;
    Ok(RestoreInfo {
        path: path.to_string_lossy().to_string(),
        tables_restored: REQUIRED_TABLES.len() + restored_optional,
        restored_at: Utc::now().timestamp(),
    })
}
