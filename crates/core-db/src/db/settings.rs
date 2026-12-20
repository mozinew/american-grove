use chrono::Utc;
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::Row;

use crate::error::ApiError;
use crate::secrets::SecretStore;
use crate::state::AppState;

pub const LLM_SECRET_SERVICE: &str = "com.americangrove.app.llm";
pub const LLM_SECRET_ACCOUNT: &str = "api-key";
pub const MCP_SECRET_SERVICE: &str = "com.americangrove.app.mcp";
pub const MCP_SECRET_ACCOUNT: &str = "bearer-token";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LlmConfig {
    pub base_url: String,
    pub model: String,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            base_url: "https://api.openai.com/v1".to_string(),
            model: "gpt-4o-mini".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PomodoroConfig {
    pub work_sec: i64,
    pub short_break_sec: i64,
    pub reminder_interval_min: i64,
}

impl Default for PomodoroConfig {
    fn default() -> Self {
        Self {
            work_sec: 1500,
            short_break_sec: 300,
            reminder_interval_min: 10,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpConfig {
    pub transport: String,
    pub host: String,
    pub port: u16,
    pub token_ref: String,
}

impl Default for McpConfig {
    fn default() -> Self {
        Self {
            transport: "both".to_string(),
            host: "127.0.0.1".to_string(),
            port: 39120,
            token_ref: "keychain:american_grove_mcp_token".to_string(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveLlmSettingsInput {
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
    #[serde(default)]
    pub clear_api_key: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmSettingsView {
    pub base_url: String,
    pub model: String,
    pub has_api_key: bool,
    pub key_source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpSettingsView {
    pub transport: String,
    pub host: String,
    pub port: u16,
    pub url: String,
    pub bearer_token: String,
    pub running: bool,
    pub status_message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsOverview {
    pub llm: LlmSettingsView,
    pub mcp: McpSettingsView,
    pub pomodoro: PomodoroConfig,
}

pub async fn get_setting_json(state: &AppState, key: &str) -> Result<Option<Value>, ApiError> {
    let row = sqlx::query("SELECT value_json FROM app_settings WHERE key = ?1")
        .bind(key)
        .fetch_optional(&state.pool)
        .await?;
    row.map(|row| {
        let raw: String = row.try_get("value_json")?;
        serde_json::from_str::<Value>(&raw)
            .map_err(|error| ApiError::internal(format!("setting {key} is invalid JSON: {error}")))
    })
    .transpose()
}

pub async fn set_setting_json(state: &AppState, key: &str, value: &Value) -> Result<(), ApiError> {
    let raw = serde_json::to_string(value)?;
    sqlx::query(
        r#"
        INSERT INTO app_settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)
        ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at
        "#,
    )
    .bind(key)
    .bind(raw)
    .bind(Utc::now().timestamp())
    .execute(&state.pool)
    .await?;
    Ok(())
}

pub async fn get_llm_config(state: &AppState) -> Result<LlmConfig, ApiError> {
    match get_setting_json(state, "llm_config").await? {
        Some(value) => Ok(serde_json::from_value(value).unwrap_or_default()),
        None => Ok(LlmConfig::default()),
    }
}

pub async fn get_pomodoro_config(state: &AppState) -> Result<PomodoroConfig, ApiError> {
    match get_setting_json(state, "pomodoro_config").await? {
        Some(value) => Ok(serde_json::from_value(value).unwrap_or_default()),
        None => Ok(PomodoroConfig::default()),
    }
}

pub async fn get_mcp_config(state: &AppState) -> Result<McpConfig, ApiError> {
    match get_setting_json(state, "mcp_config").await? {
        Some(value) => {
            let mut config: McpConfig = serde_json::from_value(value).unwrap_or_default();
            // Loopback-only is an invariant, even if an older settings row was
            // tampered with on disk.
            config.host = "127.0.0.1".to_string();
            Ok(config)
        }
        None => Ok(McpConfig::default()),
    }
}

pub fn resolve_api_key(state: &AppState) -> Result<(String, String), ApiError> {
    if let Ok(Some(value)) = state.secrets.get(LLM_SECRET_SERVICE, LLM_SECRET_ACCOUNT) {
        if !value.trim().is_empty() {
            return Ok((value, "keychain".to_string()));
        }
    }
    for variable in ["AMERICAN_GROVE_LLM_API_KEY", "OPENAI_API_KEY"] {
        if let Ok(value) = std::env::var(variable) {
            if !value.trim().is_empty() {
                return Ok((value, format!("env:{variable}")));
            }
        }
    }
    Ok((String::new(), "none".to_string()))
}

pub async fn save_llm_settings(
    state: &AppState,
    input: SaveLlmSettingsInput,
) -> Result<LlmSettingsView, ApiError> {
    let base_url = input.base_url.trim().trim_end_matches('/').to_string();
    if !(base_url.starts_with("https://")
        || base_url.starts_with("http://127.0.0.1")
        || base_url.starts_with("http://localhost"))
    {
        return Err(ApiError::invalid_input(
            "base_url must use https:// (loopback http:// is allowed for local gateways)",
        ));
    }
    let model = input.model.trim().to_string();
    if model.is_empty() {
        return Err(ApiError::invalid_input("model must not be empty"));
    }
    let _guard = state.write_lock.lock().await;
    if input.clear_api_key {
        state
            .secrets
            .delete(LLM_SECRET_SERVICE, LLM_SECRET_ACCOUNT)?;
    } else if let Some(key) = input
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
    {
        state
            .secrets
            .set(LLM_SECRET_SERVICE, LLM_SECRET_ACCOUNT, key)?;
    }
    let config = LlmConfig { base_url, model };
    set_setting_json(state, "llm_config", &serde_json::to_value(&config)?).await?;
    llm_settings_view(state, &config, &input)
}

fn llm_settings_view(
    state: &AppState,
    config: &LlmConfig,
    _input: &SaveLlmSettingsInput,
) -> Result<LlmSettingsView, ApiError> {
    let (key, source) = resolve_api_key(state)?;
    Ok(LlmSettingsView {
        base_url: config.base_url.clone(),
        model: config.model.clone(),
        has_api_key: !key.is_empty(),
        key_source: (!key.is_empty()).then_some(source),
    })
}

pub async fn llm_settings_view_current(state: &AppState) -> Result<LlmSettingsView, ApiError> {
    let config = get_llm_config(state).await?;
    let (key, source) = resolve_api_key(state)?;
    Ok(LlmSettingsView {
        base_url: config.base_url,
        model: config.model,
        has_api_key: !key.is_empty(),
        key_source: (!key.is_empty()).then_some(source),
    })
}

pub async fn mcp_settings_view(state: &AppState) -> Result<McpConfig, ApiError> {
    get_mcp_config(state).await
}

pub fn generate_mcp_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn ensure_mcp_token(store: &dyn SecretStore) -> Result<String, ApiError> {
    if let Some(existing) = store.get(MCP_SECRET_SERVICE, MCP_SECRET_ACCOUNT)? {
        if existing.len() >= 32 {
            return Ok(existing);
        }
    }
    let token = generate_mcp_token();
    store.set(MCP_SECRET_SERVICE, MCP_SECRET_ACCOUNT, &token)?;
    Ok(token)
}

pub async fn settings_overview_with_status(
    state: &AppState,
    http_running: bool,
    status_message: &str,
) -> Result<SettingsOverview, ApiError> {
    let llm = llm_settings_view_current(state).await?;
    let mcp_config = get_mcp_config(state).await?;
    let mcp = McpSettingsView {
        transport: mcp_config.transport,
        host: "127.0.0.1".to_string(),
        port: mcp_config.port,
        url: format!("http://127.0.0.1:{}/mcp", mcp_config.port),
        bearer_token: state.mcp_bearer_token.clone(),
        running: http_running,
        status_message: status_message.to_string(),
    };
    Ok(SettingsOverview {
        llm,
        mcp,
        pomodoro: get_pomodoro_config(state).await?,
    })
}

pub async fn save_pomodoro_settings(
    state: &AppState,
    config: PomodoroConfig,
) -> Result<PomodoroConfig, ApiError> {
    if !(60..=4 * 3600).contains(&config.work_sec) || !(0..=3600).contains(&config.short_break_sec)
    {
        return Err(ApiError::invalid_input("invalid pomodoro duration"));
    }
    let _guard = state.write_lock.lock().await;
    let value = json!(config);
    set_setting_json(state, "pomodoro_config", &value).await?;
    Ok(config)
}
