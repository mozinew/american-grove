use chrono::{Local, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::Row;

use crate::error::{ApiError, ErrorCode};
use crate::state::AppState;
use crate::vocab_service::card_payload_from_db;

const SECONDS_PER_DAY: i64 = 86_400;

#[derive(Debug, Clone, Deserialize)]
pub struct SubmitReviewInput {
    pub card_id: i64,
    pub quality: i32,
    pub review_mode: Option<String>,
    pub response_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SubmitReviewOutput {
    pub card_id: i64,
    pub quality: i32,
    pub ease_factor: f64,
    pub interval_days: i64,
    pub repetitions: i64,
    pub lapses: i64,
    pub due_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sm2Computed {
    pub ease_factor: f64,
    pub interval_days: i64,
    pub repetitions: i64,
    pub lapses: i64,
}

pub fn compute_sm2(
    quality: i32,
    ease_factor: f64,
    interval_days: i64,
    repetitions: i64,
    lapses: i64,
) -> Sm2Computed {
    let q = f64::from(quality);
    let ef_delta = 0.1 - (5.0 - q) * (0.08 + (5.0 - q) * 0.02);
    let next_ef = (ease_factor + ef_delta).max(1.3);
    if quality < 3 {
        Sm2Computed {
            ease_factor: next_ef,
            interval_days: 1,
            repetitions: 0,
            lapses: lapses + 1,
        }
    } else {
        let next_repetitions = repetitions + 1;
        let next_interval = match next_repetitions {
            1 => 1,
            2 => 6,
            _ => ((interval_days.max(1) as f64) * next_ef).round().max(1.0) as i64,
        };
        Sm2Computed {
            ease_factor: next_ef,
            interval_days: next_interval,
            repetitions: next_repetitions,
            lapses,
        }
    }
}

pub async fn submit_review_transaction(
    state: &AppState,
    input: SubmitReviewInput,
) -> Result<SubmitReviewOutput, ApiError> {
    if !(0..=5).contains(&input.quality) {
        return Err(ApiError::invalid_input("quality must be within 0..=5"));
    }
    if let Some(response_ms) = input.response_ms {
        if response_ms < 0 {
            return Err(ApiError::invalid_input("response_ms must not be negative"));
        }
    }
    let mode = match input.review_mode.as_deref() {
        Some("mcp_agent") => "mcp_agent",
        Some("app") | None => "app",
        Some(other) => {
            return Err(ApiError::invalid_input(format!(
                "unsupported review_mode: {other}"
            )))
        }
    };

    let _guard = state.write_lock.lock().await;
    let now = Utc::now().timestamp();
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query(
        "SELECT ease_factor, interval_days, repetitions, lapses FROM flashcards WHERE id = ?1",
    )
    .bind(input.card_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| {
        ApiError::new(
            ErrorCode::ErrInvalidInput,
            format!("flashcard not found: {}", input.card_id),
            false,
        )
    })?;
    let computed = compute_sm2(
        input.quality,
        row.try_get("ease_factor")?,
        row.try_get("interval_days")?,
        row.try_get("repetitions")?,
        row.try_get("lapses")?,
    );
    // A failed recall returns to the front of the queue: interval is one day
    // per the hand-off contract, while the log makes it immediately auditable.
    let due_at = now + computed.interval_days * SECONDS_PER_DAY;
    sqlx::query(
        r#"
        UPDATE flashcards
           SET ease_factor = ?1, interval_days = ?2, repetitions = ?3,
               lapses = ?4, due_at = ?5, last_reviewed_at = ?6, updated_at = ?6
         WHERE id = ?7
        "#,
    )
    .bind(computed.ease_factor)
    .bind(computed.interval_days)
    .bind(computed.repetitions)
    .bind(computed.lapses)
    .bind(due_at)
    .bind(now)
    .bind(input.card_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        r#"
        INSERT INTO review_logs (card_id, quality, review_mode, response_ms, reviewed_at)
        VALUES (?1, ?2, ?3, ?4, ?5)
        "#,
    )
    .bind(input.card_id)
    .bind(input.quality)
    .bind(mode)
    .bind(input.response_ms)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(SubmitReviewOutput {
        card_id: input.card_id,
        quality: input.quality,
        ease_factor: computed.ease_factor,
        interval_days: computed.interval_days,
        repetitions: computed.repetitions,
        lapses: computed.lapses,
        due_at,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlashcardDto {
    pub id: i64,
    pub lesson_id: Option<i64>,
    pub lesson_title: Option<String>,
    pub entry_type: String,
    pub term: String,
    pub phonetic_us: Option<String>,
    pub pos_summary: Option<String>,
    pub payload: Value,
    pub source_context: Option<String>,
    pub ease_factor: f64,
    pub interval_days: i64,
    pub repetitions: i64,
    pub lapses: i64,
    pub due_at: i64,
    pub last_reviewed_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

fn row_to_card(row: &sqlx::sqlite::SqliteRow) -> Result<FlashcardDto, ApiError> {
    let raw_payload: String = row.try_get("ai_payload_json")?;
    Ok(FlashcardDto {
        id: row.try_get("id")?,
        lesson_id: row.try_get("lesson_id")?,
        lesson_title: row.try_get("lesson_title")?,
        entry_type: row.try_get("entry_type")?,
        term: row.try_get("term")?,
        phonetic_us: row.try_get("phonetic_us")?,
        pos_summary: row.try_get("pos_summary")?,
        payload: card_payload_from_db(&raw_payload),
        source_context: row.try_get("source_context")?,
        ease_factor: row.try_get("ease_factor")?,
        interval_days: row.try_get("interval_days")?,
        repetitions: row.try_get("repetitions")?,
        lapses: row.try_get("lapses")?,
        due_at: row.try_get("due_at")?,
        last_reviewed_at: row.try_get("last_reviewed_at")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

const CARD_SELECT: &str = r#"
    SELECT f.id, f.lesson_id, l.title AS lesson_title, f.entry_type, f.term,
           f.phonetic_us, f.pos_summary, f.ai_payload_json, f.source_context,
           f.ease_factor, f.interval_days, f.repetitions, f.lapses,
           f.due_at, f.last_reviewed_at, f.created_at, f.updated_at
      FROM flashcards f
      LEFT JOIN lessons l ON l.id = f.lesson_id
"#;

pub async fn list_due_reviews(
    state: &AppState,
    limit: i64,
    now: Option<i64>,
) -> Result<Vec<FlashcardDto>, ApiError> {
    let limit = limit.clamp(1, 100);
    let now = now.unwrap_or_else(|| Utc::now().timestamp());
    let sql =
        format!("{CARD_SELECT} WHERE f.due_at <= ?1 ORDER BY f.due_at ASC, f.id ASC LIMIT ?2");
    let rows = sqlx::query(&sql)
        .bind(now)
        .bind(limit)
        .fetch_all(&state.pool)
        .await?;
    rows.iter().map(row_to_card).collect()
}

pub async fn list_flashcards(
    state: &AppState,
    query: Option<&str>,
) -> Result<Vec<FlashcardDto>, ApiError> {
    let trimmed = query.unwrap_or_default().trim();
    let rows = if trimmed.is_empty() {
        let sql = format!("{CARD_SELECT} ORDER BY f.due_at ASC, f.id ASC");
        sqlx::query(&sql).fetch_all(&state.pool).await?
    } else {
        let sql = format!(
            "{CARD_SELECT} WHERE f.term LIKE ?1 ESCAPE '\\' OR f.ai_payload_json LIKE ?1 ESCAPE '\\' ORDER BY f.due_at ASC, f.id ASC"
        );
        sqlx::query(&sql)
            .bind(format!("%{}%", escape_like(trimmed)))
            .fetch_all(&state.pool)
            .await?
    };
    rows.iter().map(row_to_card).collect()
}

pub fn escape_like(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub async fn due_count(state: &AppState, now: Option<i64>) -> Result<i64, ApiError> {
    let now = now.unwrap_or_else(|| Utc::now().timestamp());
    Ok(
        sqlx::query_scalar("SELECT COUNT(1) FROM flashcards WHERE due_at <= ?1")
            .bind(now)
            .fetch_one(&state.pool)
            .await?,
    )
}

pub async fn due_card_ids(state: &AppState, now: Option<i64>) -> Result<Vec<i64>, ApiError> {
    let now = now.unwrap_or_else(|| Utc::now().timestamp());
    Ok(
        sqlx::query_scalar("SELECT id FROM flashcards WHERE due_at <= ?1 ORDER BY id")
            .bind(now)
            .fetch_all(&state.pool)
            .await?,
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewStats {
    pub due_count: i64,
    pub total_cards: i64,
    pub reviewed_today: i64,
    pub mastered_cards: i64,
    pub total_reviews: i64,
}

fn local_day_start_timestamp() -> i64 {
    let now = Local::now();
    let Some(midnight) = now.date_naive().and_hms_opt(0, 0, 0) else {
        return now.timestamp() - 86_400;
    };
    Local
        .from_local_datetime(&midnight)
        .earliest()
        .map(|value| value.timestamp())
        .unwrap_or_else(|| now.timestamp() - 86_400)
}

pub async fn review_stats(state: &AppState) -> Result<ReviewStats, ApiError> {
    let now = Utc::now().timestamp();
    let day_start = local_day_start_timestamp();
    let due_count: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM flashcards WHERE due_at <= ?1")
        .bind(now)
        .fetch_one(&state.pool)
        .await?;
    let total_cards: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM flashcards")
        .fetch_one(&state.pool)
        .await?;
    let reviewed_today: i64 = sqlx::query_scalar(
        "SELECT COUNT(1) FROM review_logs WHERE reviewed_at >= ?1 AND reviewed_at <= ?2",
    )
    .bind(day_start)
    .bind(now)
    .fetch_one(&state.pool)
    .await?;
    let mastered_cards: i64 = sqlx::query_scalar(
        "SELECT COUNT(1) FROM flashcards WHERE repetitions >= 2 AND interval_days >= 6",
    )
    .fetch_one(&state.pool)
    .await?;
    let total_reviews: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM review_logs")
        .fetch_one(&state.pool)
        .await?;
    Ok(ReviewStats {
        due_count,
        total_cards,
        reviewed_today,
        mastered_cards,
        total_reviews,
    })
}
