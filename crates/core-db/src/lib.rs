pub mod ai;
pub mod db;
pub mod error;
pub mod ingest;
pub mod mcp;
pub mod secrets;
pub mod state;
pub mod vocab_service;

use std::path::PathBuf;

pub use error::{ApiError, ErrorCode};
pub use state::AppState;

pub const APP_BUNDLE_IDENTIFIER: &str = "com.americangrove.grove";

/// Shared by the desktop process and the standalone stdio MCP executable.
pub fn default_database_path() -> PathBuf {
    if let Ok(custom) = std::env::var("AMERICAN_GROVE_DB") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join(APP_BUNDLE_IDENTIFIER)
        .join("american_grove.sqlite3")
}
