use std::sync::Arc;

use american_grove_core::db::{open_database, seed_dev_if_empty};
use american_grove_core::mcp::stdio_server::run_stdio_server;
use american_grove_core::secrets::MacKeychain;
use american_grove_core::{default_database_path, ApiError, AppState};

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        // stdout is the MCP transport. Diagnostics must only go to stderr.
        eprintln!("[american-grove-mcp] {error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), ApiError> {
    let database = default_database_path();
    let pool = open_database(&database).await?;
    seed_dev_if_empty(&pool).await?;
    let state = AppState::new(pool, String::new(), Arc::new(MacKeychain));
    run_stdio_server(&state).await
}
