use std::sync::Arc;

use sqlx::SqlitePool;
use tokio::sync::Mutex;

use crate::secrets::SecretStore;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub write_lock: Arc<Mutex<()>>,
    pub mcp_bearer_token: String,
    pub secrets: Arc<dyn SecretStore>,
}

impl AppState {
    pub fn new(
        pool: SqlitePool,
        mcp_bearer_token: impl Into<String>,
        secrets: Arc<dyn SecretStore>,
    ) -> Self {
        Self {
            pool,
            write_lock: Arc::new(Mutex::new(())),
            mcp_bearer_token: mcp_bearer_token.into(),
            secrets,
        }
    }
}
