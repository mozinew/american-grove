use std::time::Duration;

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ai::schema_validator::validate_ai_response;
use crate::db::settings::{get_llm_config, resolve_api_key, LlmConfig};
use crate::error::{ApiError, ErrorCode};
use crate::state::AppState;
use crate::vocab_service::{
    normalize_term, upsert_vocab_card_core, validate_entry_type, AiCardPayload, UpsertCardInput,
};

pub const SYSTEM_PROMPT: &str = r#"你是一位母语级美国英语日常口语教练与词源顾问。
1. 优先给出真实美国英语日常表达、连读/弱读提示与语域标签（casual / neutral / workplace / slang）。
2. 若为习语或固定搭配，roots_affixes 置空并在 idiom_note 说明来源逻辑。
3. 例句自然地道，附中文翻译与场景标签。
4. 严禁编造图片或视频 URL；仅提供 image_search_query 与 video_study_prompt。
5. 严格输出合法 JSON，不要 Markdown 代码块包裹。

只允许以下字段，所有字段都必须出现：
{
  "term": "string",
  "entry_type": "word | phrase | slang",
  "phonetic_us": "string",
  "register": "casual | neutral | workplace | slang",
  "parts_of_speech": ["n.", "v."],
  "meanings_en": ["string"],
  "meanings_zh": ["string"],
  "roots_affixes": [{ "morpheme": "string", "role": "prefix | root | suffix", "meaning": "string" }],
  "idiom_note": "string | null",
  "collocations": [{ "phrase": "string", "zh": "string" }],
  "related_terms": [{ "term": "string", "relation": "synonym | antonym | noun_form | related", "zh": "string" }],
  "examples": [{ "en": "string", "zh": "string", "scene": "string", "pronunciation_tip": "string" }],
  "media_hints": { "image_search_query": "string", "video_study_prompt": "string" }
}"#;

#[derive(Debug, Clone, Deserialize)]
pub struct ExpandCardInput {
    pub term: String,
    #[serde(default = "default_entry_type")]
    pub entry_type: String,
    pub context: Option<String>,
    pub lesson_id: Option<i64>,
}

fn default_entry_type() -> String {
    "phrase".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpandCardOutput {
    pub card_id: i64,
    pub created: bool,
    pub merged_contexts: usize,
    pub payload: AiCardPayload,
}

pub fn user_prompt(term: &str, entry_type: &str, context: Option<&str>) -> String {
    format!(
        "输入项: {term}\n类型提示: {entry_type}\n上下文原句: {}",
        context.unwrap_or("（无）")
    )
}

fn ai_schema_error(reason: &str) -> ApiError {
    ApiError::ai_schema(reason, json!({ "reason": reason }))
}

fn extract_content(response: &Value) -> Result<&str, ApiError> {
    let content = response
        .pointer("/choices/0/message/content")
        .ok_or_else(|| ai_schema_error("LLM response is missing choices[0].message.content"))?;
    match content {
        Value::String(text) => Ok(text),
        Value::Array(parts) => parts
            .first()
            .and_then(|part| part.get("text"))
            .and_then(Value::as_str)
            .ok_or_else(|| ai_schema_error("LLM response content array has no text part")),
        _ => Err(ai_schema_error("LLM message content must be text")),
    }
}

pub async fn expand_entry_with_config(
    config: &LlmConfig,
    api_key: &str,
    term: &str,
    entry_type: &str,
    context: Option<&str>,
) -> Result<AiCardPayload, ApiError> {
    let normalized = normalize_term(term);
    if normalized.is_empty() {
        return Err(ApiError::invalid_input("term must not be empty"));
    }
    validate_entry_type(entry_type)?;
    if api_key.trim().is_empty() {
        return Err(ApiError::new(
            ErrorCode::ErrAiAuth,
            "No LLM API key configured. Add one in Settings (stored in macOS Keychain).",
            false,
        ));
    }
    let endpoint = if config
        .base_url
        .trim_end_matches('/')
        .ends_with("/chat/completions")
    {
        config.base_url.trim_end_matches('/').to_string()
    } else {
        format!("{}/chat/completions", config.base_url.trim_end_matches('/'))
    };
    let request_body = json!({
        "model": config.model,
        "temperature": 0.2,
        "response_format": { "type": "json_object" },
        "messages": [
            { "role": "system", "content": SYSTEM_PROMPT },
            { "role": "user", "content": user_prompt(&normalized, entry_type, context) }
        ]
    });
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|error| ApiError::internal(format!("unable to build HTTP client: {error}")))?;
    let response = client
        .post(&endpoint)
        .bearer_auth(api_key)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .json(&request_body)
        .send()
        .await
        .map_err(|error| {
            ApiError::new(
                ErrorCode::ErrInternal,
                format!("LLM request failed: {error}"),
                true,
            )
        })?;
    let status = response.status();
    if !status.is_success() {
        return Err(match status {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => ApiError::new(
                ErrorCode::ErrAiAuth,
                "The LLM provider rejected the API key",
                false,
            ),
            StatusCode::TOO_MANY_REQUESTS => ApiError::new(
                ErrorCode::ErrAiRateLimit,
                "The LLM provider rate limit was reached",
                true,
            ),
            other => ApiError::new(
                ErrorCode::ErrInternal,
                format!("LLM provider returned HTTP {other}"),
                other.is_server_error(),
            ),
        });
    }
    let body: Value = response.json().await.map_err(|error| {
        ApiError::ai_schema(
            "LLM gateway did not return a JSON response envelope",
            json!({ "error": error.to_string() }),
        )
    })?;
    let content = extract_content(&body)?;
    validate_ai_response(content, &normalized, entry_type)
}

pub async fn expand_entry(
    state: &AppState,
    term: &str,
    entry_type: &str,
    context: Option<&str>,
) -> Result<AiCardPayload, ApiError> {
    let config = get_llm_config(state).await?;
    let (api_key, _) = resolve_api_key(state)?;
    expand_entry_with_config(&config, &api_key, term, entry_type, context).await
}

pub async fn expand_and_upsert(
    state: &AppState,
    input: ExpandCardInput,
) -> Result<ExpandCardOutput, ApiError> {
    let entry_type = if input.entry_type.trim().is_empty() {
        "phrase".to_string()
    } else {
        input.entry_type.trim().to_ascii_lowercase()
    };
    validate_entry_type(&entry_type)?;
    let payload = expand_entry(state, &input.term, &entry_type, input.context.as_deref()).await?;
    let upsert = upsert_vocab_card_core(
        state,
        UpsertCardInput {
            term: input.term,
            entry_type,
            context: input.context,
            lesson_id: input.lesson_id,
            payload: payload.clone(),
        },
    )
    .await?;
    Ok(ExpandCardOutput {
        card_id: upsert.card_id,
        created: upsert.created,
        merged_contexts: upsert.merged_contexts,
        payload,
    })
}
