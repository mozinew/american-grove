use std::collections::HashSet;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sqlx::Row;

use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ExampleItem {
    pub en: String,
    pub zh: String,
    pub scene: String,
    pub pronunciation_tip: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Morpheme {
    pub morpheme: String,
    pub role: String,
    pub meaning: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Collocation {
    pub phrase: String,
    pub zh: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RelatedTerm {
    pub term: String,
    pub relation: String,
    pub zh: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MediaHints {
    pub image_search_query: String,
    pub video_study_prompt: String,
}

/// The complete, versioned AI card contract. Unknown fields are rejected so an
/// accidental provider format change can never be persisted as a dirty card.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct AiCardPayload {
    pub term: String,
    pub entry_type: String,
    pub phonetic_us: String,
    pub register: String,
    pub parts_of_speech: Vec<String>,
    pub meanings_en: Vec<String>,
    pub meanings_zh: Vec<String>,
    pub roots_affixes: Vec<Morpheme>,
    pub idiom_note: Option<String>,
    pub collocations: Vec<Collocation>,
    pub related_terms: Vec<RelatedTerm>,
    pub examples: Vec<ExampleItem>,
    pub media_hints: MediaHints,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos_summary: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpsertCardInput {
    pub term: String,
    pub entry_type: String,
    pub context: Option<String>,
    pub lesson_id: Option<i64>,
    pub payload: AiCardPayload,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpsertCardOutput {
    pub card_id: i64,
    pub created: bool,
    pub merged_contexts: usize,
}

pub fn normalize_term(raw: &str) -> String {
    raw.trim()
        .replace('\u{2019}', "'")
        .replace('\u{2018}', "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn validate_entry_type(entry_type: &str) -> Result<(), ApiError> {
    match entry_type {
        "word" | "phrase" | "slang" => Ok(()),
        other => Err(ApiError::invalid_input(format!(
            "unsupported entry_type: {other}"
        ))),
    }
}

pub fn validate_payload_basics(input: &UpsertCardInput) -> Result<(), ApiError> {
    let normalized = normalize_term(&input.term);
    if normalized.is_empty() {
        return Err(ApiError::invalid_input("term must not be empty"));
    }
    validate_entry_type(&input.entry_type)?;
    validate_entry_type(&input.payload.entry_type)?;
    if input.payload.entry_type != input.entry_type {
        return Err(ApiError::invalid_input(
            "payload.entry_type must match entry_type",
        ));
    }
    if normalize_term(&input.payload.term) != normalized {
        return Err(ApiError::invalid_input(
            "payload.term must match the requested term",
        ));
    }
    Ok(())
}

fn merge_contexts(existing: Option<String>, incoming: Option<&str>) -> (String, usize) {
    let mut parts: Vec<String> = existing
        .unwrap_or_default()
        .split(" || ")
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(ToString::to_string)
        .collect();
    let mut seen: HashSet<String> = parts.iter().map(|part| part.to_lowercase()).collect();
    let mut added = 0usize;
    if let Some(context) = incoming {
        let trimmed = context.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_lowercase()) {
            parts.push(trimmed.to_string());
            added += 1;
        }
    }
    (parts.join(" || "), added)
}

fn is_empty_scalar(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::String(text)) => text.trim().is_empty(),
        Some(Value::Array(items)) => items.is_empty(),
        Some(Value::Object(map)) => map.is_empty(),
        _ => false,
    }
}

fn item_identity(value: &Value) -> String {
    match value {
        Value::String(text) => text.trim().to_lowercase(),
        Value::Object(map) => {
            for key in ["en", "phrase", "term", "morpheme"] {
                if let Some(Value::String(text)) = map.get(key) {
                    return format!("{key}:{}", text.trim().to_lowercase());
                }
            }
            value.to_string().to_lowercase()
        }
        other => other.to_string().to_lowercase(),
    }
}

fn merge_array(existing: Option<&Value>, incoming: &Value) -> Value {
    let mut merged = existing
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut seen: HashSet<String> = merged.iter().map(item_identity).collect();
    if let Some(items) = incoming.as_array() {
        for item in items {
            let identity = item_identity(item);
            if !identity.is_empty() && seen.insert(identity) {
                merged.push(item.clone());
            }
        }
    }
    Value::Array(merged)
}

/// Merge a validated incoming payload without discarding an existing card's
/// enrichment or its review state. Scalars fill blanks; collections are
/// unioned by semantic identity (sentence, phrase, term, morpheme).
pub fn merge_payload_json(
    existing_json: &str,
    incoming: &AiCardPayload,
) -> Result<String, ApiError> {
    let parsed: Value = serde_json::from_str(existing_json).map_err(|error| {
        ApiError::ai_schema(
            "Stored ai_payload_json is corrupted",
            json!({ "error": error.to_string() }),
        )
    })?;
    let mut base = match parsed {
        Value::Object(map) => map,
        _ => {
            return Err(ApiError::ai_schema(
                "Stored ai_payload_json is not an object",
                Value::Null,
            ))
        }
    };
    let incoming_value = serde_json::to_value(incoming)?;
    let incoming_map = incoming_value
        .as_object()
        .ok_or_else(|| ApiError::internal("validated payload was not an object"))?;

    for (key, incoming_value) in incoming_map {
        if key == "pos_summary" && incoming_value.is_null() {
            continue;
        }
        let existing_value = base.get(key);
        let merged = match incoming_value {
            Value::Object(_) => {
                if is_empty_scalar(existing_value) {
                    incoming_value.clone()
                } else if let Some(existing_object) = existing_value.and_then(Value::as_object) {
                    let mut result = existing_object.clone();
                    if let Some(incoming_object) = incoming_value.as_object() {
                        for (field, candidate) in incoming_object {
                            if is_empty_scalar(result.get(field))
                                && !is_empty_scalar(Some(candidate))
                            {
                                result.insert(field.clone(), candidate.clone());
                            }
                        }
                    }
                    Value::Object(result)
                } else {
                    incoming_value.clone()
                }
            }
            Value::Array(_) => merge_array(existing_value, incoming_value),
            _ => {
                if is_empty_scalar(existing_value) {
                    incoming_value.clone()
                } else {
                    existing_value
                        .cloned()
                        .unwrap_or_else(|| incoming_value.clone())
                }
            }
        };
        base.insert(key.clone(), merged);
    }

    Ok(serde_json::to_string(&Value::Object(base))?)
}

fn derive_pos_summary(payload: &AiCardPayload) -> Option<String> {
    payload
        .pos_summary
        .as_ref()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| {
            let joined = payload.parts_of_speech.join(" / ");
            (!joined.is_empty()).then_some(joined)
        })
}

pub async fn upsert_vocab_card_core(
    state: &AppState,
    input: UpsertCardInput,
) -> Result<UpsertCardOutput, ApiError> {
    validate_payload_basics(&input)?;
    let normalized = normalize_term(&input.term);
    let _guard = state.write_lock.lock().await;
    let now = Utc::now().timestamp();
    let mut tx = state.pool.begin().await?;

    let existing = sqlx::query(
        "SELECT id, ai_payload_json, source_context, phonetic_us, pos_summary FROM flashcards WHERE term = ?1 LIMIT 1",
    )
    .bind(&normalized)
    .fetch_optional(&mut *tx)
    .await?;

    if let Some(row) = existing {
        let card_id: i64 = row.get("id");
        let old_json: String = row.try_get("ai_payload_json")?;
        let old_context: Option<String> = row.try_get("source_context")?;
        let old_phonetic: Option<String> = row.try_get("phonetic_us")?;
        let old_pos: Option<String> = row.try_get("pos_summary")?;
        let merged_json = merge_payload_json(&old_json, &input.payload)?;
        let (merged_context, added_contexts) =
            merge_contexts(old_context, input.context.as_deref());
        let phonetic = old_phonetic
            .filter(|value| !value.trim().is_empty())
            .or_else(|| {
                (!input.payload.phonetic_us.trim().is_empty())
                    .then(|| input.payload.phonetic_us.clone())
            });
        let pos_summary = old_pos
            .filter(|value| !value.trim().is_empty())
            .or_else(|| derive_pos_summary(&input.payload));

        sqlx::query(
            r#"
            UPDATE flashcards
               SET ai_payload_json = ?1,
                   source_context  = ?2,
                   phonetic_us     = ?3,
                   pos_summary     = ?4,
                   lesson_id       = COALESCE(?5, lesson_id),
                   updated_at      = ?6
             WHERE id = ?7
            "#,
        )
        .bind(&merged_json)
        .bind((!merged_context.is_empty()).then_some(merged_context))
        .bind(phonetic)
        .bind(pos_summary)
        .bind(input.lesson_id)
        .bind(now)
        .bind(card_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(UpsertCardOutput {
            card_id,
            created: false,
            merged_contexts: added_contexts,
        });
    }

    let payload_json = serde_json::to_string(&input.payload)?;
    let (context, added_contexts) = merge_contexts(None, input.context.as_deref());
    let phonetic =
        (!input.payload.phonetic_us.trim().is_empty()).then(|| input.payload.phonetic_us.clone());
    let pos_summary = derive_pos_summary(&input.payload);
    let result = sqlx::query(
        r#"
        INSERT INTO flashcards (
            lesson_id, entry_type, term, phonetic_us, pos_summary,
            ai_payload_json, source_context,
            ease_factor, interval_days, repetitions, lapses,
            due_at, created_at, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 2.5, 0, 0, 0, ?8, ?8, ?8)
        "#,
    )
    .bind(input.lesson_id)
    .bind(&input.entry_type)
    .bind(&normalized)
    .bind(phonetic)
    .bind(pos_summary)
    .bind(payload_json)
    .bind((!context.is_empty()).then_some(context))
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(UpsertCardOutput {
        card_id: result.last_insert_rowid(),
        created: true,
        merged_contexts: added_contexts,
    })
}

pub fn payload_to_json(payload: &AiCardPayload) -> Result<Value, ApiError> {
    Ok(serde_json::to_value(payload)?)
}

pub fn test_payload(term: &str, entry_type: &str) -> AiCardPayload {
    AiCardPayload {
        term: term.to_string(),
        entry_type: entry_type.to_string(),
        phonetic_us: "/test/".to_string(),
        register: "neutral".to_string(),
        parts_of_speech: vec!["n.".to_string()],
        meanings_en: vec!["a test meaning".to_string()],
        meanings_zh: vec!["测试释义".to_string()],
        roots_affixes: vec![],
        idiom_note: None,
        collocations: vec![],
        related_terms: vec![],
        examples: vec![ExampleItem {
            en: format!("This is an example of {term}."),
            zh: "这是一个例句。".to_string(),
            scene: "neutral".to_string(),
            pronunciation_tip: String::new(),
        }],
        media_hints: MediaHints {
            image_search_query: term.to_string(),
            video_study_prompt: String::new(),
        },
        pos_summary: None,
    }
}

pub fn card_payload_from_db(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap_or_else(|_| Value::Object(Map::new()))
}
