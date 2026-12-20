pub mod backup;
pub mod course_sync;
pub mod courses;
pub mod forest;
pub mod level_folders;
pub mod settings;
pub mod sm2;

use std::path::Path;
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;

use crate::error::ApiError;

pub const MIGRATION_0001: &str = include_str!("../../../../migrations/0001_init.sql");
pub const MIGRATION_0002: &str = include_str!("../../../../migrations/0002_fts.sql");
pub const MIGRATION_0003: &str = include_str!("../../../../migrations/0003_course_sync.sql");
pub const MIGRATION_0004: &str = include_str!("../../../../migrations/0004_level_folders.sql");
pub const SEED_DEV: &str = include_str!("../../../../seeds/seed_dev.sql");

fn file_options(path: &Path) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .busy_timeout(Duration::from_secs(5))
}

/// Open the on-disk application database. WAL, foreign keys and the busy
/// timeout are connection options so every pooled connection gets them.
pub async fn open_database(path: &Path) -> Result<SqlitePool, ApiError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let pool = SqlitePoolOptions::new()
        .max_connections(6)
        .min_connections(1)
        .acquire_timeout(Duration::from_secs(10))
        .connect_with(file_options(path))
        .await?;
    initialize_pool(&pool).await?;
    Ok(pool)
}

/// A single-connection in-memory database for deterministic unit tests.
pub async fn open_memory_database() -> Result<SqlitePool, ApiError> {
    let options = SqliteConnectOptions::new()
        .in_memory(true)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .min_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect_with(options)
        .await?;
    initialize_pool(&pool).await?;
    Ok(pool)
}

pub async fn initialize_pool(pool: &SqlitePool) -> Result<(), ApiError> {
    sqlx::raw_sql(MIGRATION_0001).execute(pool).await?;
    sqlx::raw_sql(MIGRATION_0002).execute(pool).await?;
    sqlx::raw_sql(MIGRATION_0003).execute(pool).await?;
    sqlx::raw_sql(MIGRATION_0004).execute(pool).await?;
    Ok(())
}

pub async fn seed_dev_if_empty(pool: &SqlitePool) -> Result<bool, ApiError> {
    let series_count: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM series")
        .fetch_one(pool)
        .await?;
    if series_count > 0 {
        return Ok(false);
    }
    sqlx::raw_sql(SEED_DEV).execute(pool).await?;
    Ok(true)
}
