use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ai::llm_client::{expand_and_upsert, ExpandCardInput};
use crate::db::courses::course_tree;
use crate::db::forest::forest_overview;
use crate::db::sm2::{list_due_reviews, submit_review_transaction, SubmitReviewInput};
use crate::error::{ApiError, ErrorCode};
use crate::state::AppState;
use crate::vocab_service::{upsert_vocab_card_core, AiCardPayload, UpsertCardInput};

pub const TOOL_NAMES: [&str; 5] = [
    "add_vocabulary",
    "get_due_reviews",
    "submit_review_rating",
    "query_course_progress",
    "get_forest_status",
];

#[derive(Debug, Clone, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    #[serde(default)]
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i64,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<ApiError>,
}

fn success_response(id: Option<Value>, result: Value) -> JsonRpcResponse {
    JsonRpcResponse {
        jsonrpc: "2.0".to_string(),
        id,
        result: Some(result),
        error: None,
    }
}

fn error_response(
    id: Option<Value>,
    code: i64,
    message: impl Into<String>,
    data: Option<ApiError>,
) -> JsonRpcResponse {
    JsonRpcResponse {
        jsonrpc: "2.0".to_string(),
        id,
        result: None,
        error: Some(JsonRpcError {
            code,
            message: message.into(),
            data,
        }),
    }
}

pub fn parse_error_response(message: impl Into<String>) -> JsonRpcResponse {
    error_response(None, -32700, message, None)
}

pub fn verify_http_bearer(state: &AppState, auth_header: Option<&str>) -> Result<(), ApiError> {
    let expected = format!("Bearer {}", state.mcp_bearer_token);
    match auth_header {
        Some(actual) if constant_time_eq(actual.as_bytes(), expected.as_bytes()) => Ok(()),
        _ => Err(ApiError::mcp_unauthorized()),
    }
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.iter()
        .zip(right.iter())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "add_vocabulary",
            "description": "Expand an American English word, phrase or slang expression with the configured LLM and idempotently save the card. Existing SM-2 progress is preserved and new contexts/examples are merged.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "term": { "type": "string", "description": "Word, phrase or slang expression" },
                    "entry_type": { "type": "string", "enum": ["word", "phrase", "slang"], "default": "phrase" },
                    "context": { "type": "string", "description": "Original sentence or usage context" },
                    "lesson_id": { "type": "integer" }
                },
                "required": ["term"],
                "additionalProperties": false
            }
        },
        {
            "name": "get_due_reviews",
            "description": "Fetch due SM-2 flashcards ordered by due time, with full learning payloads.",
            "inputSchema": {
                "type": "object",
                "properties": { "limit": { "type": "integer", "minimum": 1, "maximum": 100, "default": 15 } },
                "additionalProperties": false
            }
        },
        {
            "name": "submit_review_rating",
            "description": "Submit an SM-2 recall quality rating from 0 (again) to 5 (perfect) and reschedule the card.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "card_id": { "type": "integer" },
                    "quality": { "type": "integer", "minimum": 0, "maximum": 5 },
                    "response_ms": { "type": "integer", "minimum": 0 }
                },
                "required": ["card_id", "quality"],
                "additionalProperties": false
            }
        },
        {
            "name": "query_course_progress",
            "description": "List imported series, levels, lessons and completion progress.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "get_forest_status",
            "description": "Get the active focus tree, energy progress, reward thresholds and mature forest history.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        }
    ])
}

pub async fn handle_mcp_request(state: &AppState, req: JsonRpcRequest) -> JsonRpcResponse {
    let id = req.id.clone();
    if req.jsonrpc != "2.0" {
        return error_response(id, -32600, "Invalid JSON-RPC version; expected 2.0", None);
    }
    match req.method.as_str() {
        "initialize" => {
            let protocol_version = req
                .params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2025-06-18");
            success_response(
                id,
                json!({
                    "protocolVersion": protocol_version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "american-grove", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": "American Grove exposes five local study tools. Call get_due_reviews before rating cards. All data stays in the local SQLite database."
                }),
            )
        }
        "notifications/initialized" | "notifications/cancelled" => success_response(id, json!({})),
        "ping" => success_response(id, json!({})),
        "tools/list" => success_response(id, json!({ "tools": tool_definitions() })),
        "tools/call" => {
            let name = req.params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = req
                .params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match dispatch_tool_call(state, name, args).await {
                Ok(payload) => success_response(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": payload.to_string() }],
                        "structuredContent": payload,
                        "isError": false
                    }),
                ),
                Err(api_error) => {
                    error_response(id, -32001, api_error.message.clone(), Some(api_error))
                }
            }
        }
        other => error_response(id, -32601, format!("Method not found: {other}"), None),
    }
}

pub async fn dispatch_tool_call(
    state: &AppState,
    name: &str,
    args: Value,
) -> Result<Value, ApiError> {
    match name {
        "add_vocabulary" => {
            let term = args
                .get("term")
                .and_then(Value::as_str)
                .ok_or_else(|| ApiError::invalid_input("missing required param: term"))?
                .to_string();
            let entry_type = args
                .get("entry_type")
                .and_then(Value::as_str)
                .unwrap_or("phrase")
                .to_string();
            let context = args
                .get("context")
                .and_then(Value::as_str)
                .map(ToString::to_string);
            let lesson_id = args.get("lesson_id").and_then(Value::as_i64);
            if let Some(payload_value) = args.get("payload") {
                let payload: AiCardPayload = serde_json::from_value(payload_value.clone())
                    .map_err(|error| {
                        ApiError::ai_schema(
                            "MCP payload does not match the card schema",
                            json!({ "error": error.to_string() }),
                        )
                    })?;
                let saved = upsert_vocab_card_core(
                    state,
                    UpsertCardInput {
                        term,
                        entry_type,
                        context,
                        lesson_id,
                        payload,
                    },
                )
                .await?;
                Ok(serde_json::to_value(saved)?)
            } else {
                let saved = expand_and_upsert(
                    state,
                    ExpandCardInput {
                        term,
                        entry_type,
                        context,
                        lesson_id,
                    },
                )
                .await?;
                Ok(serde_json::to_value(saved)?)
            }
        }
        "get_due_reviews" => {
            let limit = args
                .get("limit")
                .and_then(Value::as_i64)
                .unwrap_or(15)
                .clamp(1, 100);
            let cards = list_due_reviews(state, limit, None).await?;
            Ok(json!({ "due_count": cards.len(), "cards": cards }))
        }
        "submit_review_rating" => {
            let card_id = args
                .get("card_id")
                .and_then(Value::as_i64)
                .ok_or_else(|| ApiError::invalid_input("missing card_id"))?;
            let quality = args
                .get("quality")
                .and_then(Value::as_i64)
                .ok_or_else(|| ApiError::invalid_input("missing quality"))?;
            if !(0..=5).contains(&quality) {
                return Err(ApiError::invalid_input("quality must be within 0..=5"));
            }
            let response_ms = args.get("response_ms").and_then(Value::as_i64);
            let output = submit_review_transaction(
                state,
                SubmitReviewInput {
                    card_id,
                    quality: quality as i32,
                    review_mode: Some("mcp_agent".to_string()),
                    response_ms,
                },
            )
            .await?;
            Ok(serde_json::to_value(output)?)
        }
        "query_course_progress" => {
            let tree = course_tree(state).await?;
            let series: Vec<Value> = tree
                .into_iter()
                .map(|series| {
                    let lesson_count = series.lesson_count;
                    let completed = series.completed_count;
                    json!({
                        "id": series.id,
                        "title": series.title,
                        "source_type": series.source_type,
                        "lesson_count": lesson_count,
                        "completed_count": completed,
                        "progress_percent": if lesson_count > 0 { completed * 100 / lesson_count } else { 0 },
                        "levels": series.levels.into_iter().map(|level| json!({
                            "id": level.id,
                            "level_code": level.level_code,
                            "title": level.title,
                            "lessons": level.lessons.into_iter().map(|lesson| json!({
                                "id": lesson.id, "title": lesson.title, "is_completed": lesson.is_completed
                            })).collect::<Vec<_>>()
                        })).collect::<Vec<_>>()
                    })
                })
                .collect();
            Ok(json!({ "series": series }))
        }
        "get_forest_status" => {
            let overview = forest_overview(state).await?;
            Ok(json!({
                "active_tree": overview.growing,
                "active_session": overview.active_session,
                "history_count": overview.history.len(),
                "history": overview.history,
                "species": overview.species
            }))
        }
        other => Err(ApiError::new(
            ErrorCode::ErrInvalidInput,
            format!("unknown MCP tool: {other}"),
            false,
        )),
    }
}
