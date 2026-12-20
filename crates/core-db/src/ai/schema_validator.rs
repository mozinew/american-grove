use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::vocab_service::{normalize_term, AiCardPayload};

const REQUIRED_KEYS: [&str; 13] = [
    "term",
    "entry_type",
    "phonetic_us",
    "register",
    "parts_of_speech",
    "meanings_en",
    "meanings_zh",
    "roots_affixes",
    "idiom_note",
    "collocations",
    "related_terms",
    "examples",
    "media_hints",
];

fn schema_error(reason: impl Into<String>) -> ApiError {
    ApiError::ai_schema(
        "LLM response does not match the card schema",
        json!({ "reason": reason.into() }),
    )
}

fn non_empty_string(value: &Value, path: &str) -> Result<(), ApiError> {
    match value.as_str() {
        Some(text) if !text.trim().is_empty() => Ok(()),
        _ => Err(schema_error(format!("{path} must be a non-empty string"))),
    }
}

fn string_array(
    value: &Value,
    path: &str,
    require_item_text: bool,
) -> Result<Vec<String>, ApiError> {
    let items = value
        .as_array()
        .ok_or_else(|| schema_error(format!("{path} must be an array")))?;
    let mut result = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        match item.as_str() {
            Some(text) if !require_item_text || !text.trim().is_empty() => {
                result.push(text.to_string())
            }
            _ => return Err(schema_error(format!("{path}[{index}] must be a string"))),
        }
    }
    Ok(result)
}

fn object_array<'a>(value: &'a Value, path: &str) -> Result<&'a Vec<Value>, ApiError> {
    let items = value
        .as_array()
        .ok_or_else(|| schema_error(format!("{path} must be an array")))?;
    if items.iter().any(|item| !item.is_object()) {
        return Err(schema_error(format!("{path} items must be objects")));
    }
    Ok(items)
}

fn exact_object_keys(value: &Value, path: &str, expected: &[&str]) -> Result<(), ApiError> {
    let map = value
        .as_object()
        .ok_or_else(|| schema_error(format!("{path} must be an object")))?;
    let expected: BTreeSet<&str> = expected.iter().copied().collect();
    let actual: BTreeSet<&str> = map.keys().map(String::as_str).collect();
    if expected != actual {
        let missing: Vec<_> = expected.difference(&actual).copied().collect();
        let extra: Vec<_> = actual.difference(&expected).copied().collect();
        return Err(schema_error(format!(
            "{path} keys mismatch; missing={missing:?}, extra={extra:?}"
        )));
    }
    Ok(())
}

/// Strict boundary between an untrusted model response and SQLite. Code fences,
/// prose around JSON, unknown keys and incomplete nested objects are rejected.
pub fn validate_ai_response(
    raw: &str,
    expected_term: &str,
    expected_entry_type: &str,
) -> Result<AiCardPayload, ApiError> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return Err(schema_error(
            "response must be a single raw JSON object without Markdown fences",
        ));
    }
    let value: Value = serde_json::from_str(trimmed)
        .map_err(|error| schema_error(format!("invalid JSON: {error}")))?;
    let map = value
        .as_object()
        .ok_or_else(|| schema_error("top-level value must be an object"))?;
    let allowed: BTreeSet<&str> = REQUIRED_KEYS.iter().copied().collect();
    let actual: BTreeSet<&str> = map.keys().map(String::as_str).collect();
    if allowed != actual {
        let missing: Vec<_> = allowed.difference(&actual).copied().collect();
        let extra: Vec<_> = actual.difference(&allowed).copied().collect();
        return Err(schema_error(format!(
            "top-level keys mismatch; missing={missing:?}, extra={extra:?}"
        )));
    }
    non_empty_string(&map["term"], "term")?;
    non_empty_string(&map["entry_type"], "entry_type")?;
    non_empty_string(&map["phonetic_us"], "phonetic_us")?;
    non_empty_string(&map["register"], "register")?;
    let entry_type = map["entry_type"].as_str().unwrap_or_default();
    if !matches!(entry_type, "word" | "phrase" | "slang") {
        return Err(schema_error("entry_type must be word, phrase or slang"));
    }
    if entry_type != expected_entry_type {
        return Err(schema_error(format!(
            "entry_type mismatch: expected {expected_entry_type}, got {entry_type}"
        )));
    }
    let returned_term = map["term"].as_str().unwrap_or_default();
    if normalize_term(returned_term) != normalize_term(expected_term) {
        return Err(schema_error(format!(
            "term mismatch: expected {expected_term}, got {returned_term}"
        )));
    }
    let register = map["register"].as_str().unwrap_or_default();
    if !matches!(register, "casual" | "neutral" | "workplace" | "slang") {
        return Err(schema_error(
            "register must be casual, neutral, workplace or slang",
        ));
    }
    let parts = string_array(&map["parts_of_speech"], "parts_of_speech", true)?;
    let meanings_en = string_array(&map["meanings_en"], "meanings_en", true)?;
    let meanings_zh = string_array(&map["meanings_zh"], "meanings_zh", true)?;
    if meanings_en.is_empty() || meanings_zh.is_empty() {
        return Err(schema_error(
            "meanings_en and meanings_zh must each contain at least one meaning",
        ));
    }
    if entry_type == "word" && parts.is_empty() {
        return Err(schema_error("parts_of_speech must not be empty for a word"));
    }
    if !map["idiom_note"].is_null() && !map["idiom_note"].is_string() {
        return Err(schema_error("idiom_note must be a string or null"));
    }

    let roots = object_array(&map["roots_affixes"], "roots_affixes")?;
    for (index, item) in roots.iter().enumerate() {
        let path = format!("roots_affixes[{index}]");
        exact_object_keys(item, &path, &["morpheme", "role", "meaning"])?;
        non_empty_string(&item["morpheme"], &format!("{path}.morpheme"))?;
        non_empty_string(&item["meaning"], &format!("{path}.meaning"))?;
        let role = item["role"].as_str().unwrap_or_default();
        if !matches!(role, "prefix" | "root" | "suffix") {
            return Err(schema_error(format!(
                "{path}.role must be prefix, root or suffix"
            )));
        }
    }
    let collocations = object_array(&map["collocations"], "collocations")?;
    for (index, item) in collocations.iter().enumerate() {
        let path = format!("collocations[{index}]");
        exact_object_keys(item, &path, &["phrase", "zh"])?;
        non_empty_string(&item["phrase"], &format!("{path}.phrase"))?;
        non_empty_string(&item["zh"], &format!("{path}.zh"))?;
    }
    let related = object_array(&map["related_terms"], "related_terms")?;
    for (index, item) in related.iter().enumerate() {
        let path = format!("related_terms[{index}]");
        exact_object_keys(item, &path, &["term", "relation", "zh"])?;
        non_empty_string(&item["term"], &format!("{path}.term"))?;
        non_empty_string(&item["zh"], &format!("{path}.zh"))?;
        let relation = item["relation"].as_str().unwrap_or_default();
        if !matches!(relation, "synonym" | "antonym" | "noun_form" | "related") {
            return Err(schema_error(format!(
                "{path}.relation must be synonym, antonym, noun_form or related"
            )));
        }
    }
    let examples = object_array(&map["examples"], "examples")?;
    if examples.is_empty() {
        return Err(schema_error("examples must contain at least one example"));
    }
    for (index, item) in examples.iter().enumerate() {
        let path = format!("examples[{index}]");
        exact_object_keys(item, &path, &["en", "zh", "scene", "pronunciation_tip"])?;
        non_empty_string(&item["en"], &format!("{path}.en"))?;
        non_empty_string(&item["zh"], &format!("{path}.zh"))?;
        if !item["scene"].is_string() || !item["pronunciation_tip"].is_string() {
            return Err(schema_error(format!(
                "{path}.scene and pronunciation_tip must be strings"
            )));
        }
    }
    exact_object_keys(
        &map["media_hints"],
        "media_hints",
        &["image_search_query", "video_study_prompt"],
    )?;
    if !map["media_hints"]["image_search_query"].is_string()
        || !map["media_hints"]["video_study_prompt"].is_string()
    {
        return Err(schema_error("media_hints values must be strings"));
    }

    serde_json::from_value::<AiCardPayload>(value)
        .map_err(|error| schema_error(format!("typed schema validation failed: {error}")))
}
