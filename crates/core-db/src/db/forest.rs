use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::error::{ApiError, ErrorCode};
use crate::state::AppState;

pub const BASE_POMODORO_ENERGY: i64 = 10;
pub const BONUS_POMODORO_ENERGY: i64 = 3;
pub const BONUS_REVIEW_THRESHOLD: i64 = 5;
pub const BONUS_AB_THRESHOLD: i64 = 2;

#[derive(Debug, Clone, Deserialize)]
pub struct StartFocusInput {
    pub tree_id: i64,
    pub lesson_id: Option<i64>,
    pub duration_sec: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartFocusOutput {
    pub session_id: i64,
    pub tree_id: i64,
    pub started_at: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CompleteFocusInput {
    pub session_id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompleteFocusOutput {
    pub session_id: i64,
    pub tree_id: i64,
    pub species_id: String,
    pub base_energy: i64,
    pub bonus_energy: i64,
    pub total_granted: i64,
    pub reviews_in_window: i64,
    pub ab_segments_in_window: i64,
    pub energy_current: i64,
    pub energy_required: i64,
    pub tree_status: String,
    pub newly_matured: bool,
    pub overflow_energy: i64,
    pub title_badge: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlantTreeInput {
    pub species_id: String,
    pub linked_series_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForestTreeDto {
    pub id: i64,
    pub species_id: String,
    pub name_zh: String,
    pub name_en: String,
    pub title_badge: String,
    pub status: String,
    pub energy_current: i64,
    pub energy_required: i64,
    pub pomodoro_count: i64,
    pub planted_at: i64,
    pub matured_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TreeSpeciesDto {
    pub id: String,
    pub name_zh: String,
    pub name_en: String,
    pub energy_required: i64,
    pub title_badge: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveFocusSessionDto {
    pub session_id: i64,
    pub tree_id: i64,
    pub lesson_id: Option<i64>,
    pub duration_sec: i64,
    pub started_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForestOverview {
    pub species: Vec<TreeSpeciesDto>,
    pub growing: Option<ForestTreeDto>,
    pub history: Vec<ForestTreeDto>,
    pub active_session: Option<ActiveFocusSessionDto>,
}

fn tree_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<ForestTreeDto, ApiError> {
    Ok(ForestTreeDto {
        id: row.try_get("id")?,
        species_id: row.try_get("species_id")?,
        name_zh: row.try_get("name_zh")?,
        name_en: row.try_get("name_en")?,
        title_badge: row.try_get("title_badge")?,
        status: row.try_get("status")?,
        energy_current: row.try_get("energy_current")?,
        energy_required: row.try_get("energy_required")?,
        pomodoro_count: row.try_get("pomodoro_count")?,
        planted_at: row.try_get("planted_at")?,
        matured_at: row.try_get("matured_at")?,
    })
}

const TREE_SELECT: &str = r#"
    SELECT ft.id, ft.species_id, ts.name_zh, ts.name_en, ts.title_badge,
           ft.status, ft.energy_current, ts.energy_required, ft.pomodoro_count,
           ft.planted_at, ft.matured_at
      FROM forest_trees ft
      JOIN tree_species ts ON ts.id = ft.species_id
"#;

pub async fn forest_overview(state: &AppState) -> Result<ForestOverview, ApiError> {
    let species_rows = sqlx::query(
        "SELECT id, name_zh, name_en, energy_required, title_badge, sort_order FROM tree_species ORDER BY sort_order ASC",
    )
    .fetch_all(&state.pool)
    .await?;
    let species = species_rows
        .iter()
        .map(|row| {
            Ok(TreeSpeciesDto {
                id: row.try_get("id")?,
                name_zh: row.try_get("name_zh")?,
                name_en: row.try_get("name_en")?,
                energy_required: row.try_get("energy_required")?,
                title_badge: row.try_get("title_badge")?,
                sort_order: row.try_get("sort_order")?,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    let growing = sqlx::query(&format!(
        "{TREE_SELECT} WHERE ft.status = 'growing' ORDER BY ft.id DESC LIMIT 1"
    ))
    .fetch_optional(&state.pool)
    .await?
    .map(|row| tree_from_row(&row))
    .transpose()?;
    let history_rows = sqlx::query(&format!(
        "{TREE_SELECT} WHERE ft.status = 'mature' ORDER BY COALESCE(ft.matured_at, ft.planted_at) DESC, ft.id DESC"
    ))
    .fetch_all(&state.pool)
    .await?;
    let history = history_rows
        .iter()
        .map(tree_from_row)
        .collect::<Result<Vec<_>, _>>()?;
    let session_row = sqlx::query(
        "SELECT id, tree_id, lesson_id, duration_sec, started_at FROM focus_sessions WHERE completed = 0 ORDER BY id DESC LIMIT 1",
    )
    .fetch_optional(&state.pool)
    .await?;
    let active_session = session_row
        .map(|row| {
            Ok::<ActiveFocusSessionDto, ApiError>(ActiveFocusSessionDto {
                session_id: row.try_get("id")?,
                tree_id: row.try_get("tree_id")?,
                lesson_id: row.try_get("lesson_id")?,
                duration_sec: row.try_get("duration_sec")?,
                started_at: row.try_get("started_at")?,
            })
        })
        .transpose()?;
    Ok(ForestOverview {
        species,
        growing,
        history,
        active_session,
    })
}

pub async fn start_focus_session(
    state: &AppState,
    input: StartFocusInput,
) -> Result<StartFocusOutput, ApiError> {
    if input.duration_sec <= 0 || input.duration_sec > 12 * 3600 {
        return Err(ApiError::invalid_input(
            "duration_sec must be between 1 and 43200",
        ));
    }
    let _guard = state.write_lock.lock().await;
    let now = Utc::now().timestamp();
    let mut tx = state.pool.begin().await?;
    let tree_exists: i64 = sqlx::query_scalar(
        "SELECT COUNT(1) FROM forest_trees WHERE id = ?1 AND status = 'growing'",
    )
    .bind(input.tree_id)
    .fetch_one(&mut *tx)
    .await?;
    if tree_exists == 0 {
        return Err(ApiError::new(
            ErrorCode::ErrForestNoActiveTree,
            format!("no growing tree found for id {}", input.tree_id),
            false,
        ));
    }
    let unfinished: i64 = sqlx::query_scalar(
        "SELECT COUNT(1) FROM focus_sessions WHERE tree_id = ?1 AND completed = 0",
    )
    .bind(input.tree_id)
    .fetch_one(&mut *tx)
    .await?;
    if unfinished > 0 {
        return Err(ApiError::db_constraint(
            "an unfinished focus session already exists for this tree",
        ));
    }
    let result = sqlx::query(
        r#"
        INSERT INTO focus_sessions (
            tree_id, lesson_id, duration_sec, base_energy, bonus_energy,
            completed, started_at, ended_at
        ) VALUES (?1, ?2, ?3, 0, 0, 0, ?4, ?4)
        "#,
    )
    .bind(input.tree_id)
    .bind(input.lesson_id)
    .bind(input.duration_sec)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StartFocusOutput {
        session_id: result.last_insert_rowid(),
        tree_id: input.tree_id,
        started_at: now,
    })
}

pub async fn complete_focus_transaction(
    state: &AppState,
    input: CompleteFocusInput,
) -> Result<CompleteFocusOutput, ApiError> {
    let _guard = state.write_lock.lock().await;
    let ended_at = Utc::now().timestamp();
    let mut tx = state.pool.begin().await?;
    let session =
        sqlx::query("SELECT id, tree_id, started_at, completed FROM focus_sessions WHERE id = ?1")
            .bind(input.session_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| {
                ApiError::new(
                    ErrorCode::ErrInvalidInput,
                    format!("focus session not found: {}", input.session_id),
                    false,
                )
            })?;
    if session.try_get::<i64, _>("completed")? == 1 {
        return Err(ApiError::new(
            ErrorCode::ErrDbConstraint,
            format!("focus session {} already completed", input.session_id),
            false,
        ));
    }
    let tree_id: i64 = session.try_get("tree_id")?;
    let started_at: i64 = session.try_get("started_at")?;
    let reviews_in_window: i64 = sqlx::query_scalar(
        "SELECT COUNT(1) FROM review_logs WHERE reviewed_at >= ?1 AND reviewed_at <= ?2",
    )
    .bind(started_at)
    .bind(ended_at)
    .fetch_one(&mut *tx)
    .await?;
    let ab_segments_in_window: i64 = sqlx::query_scalar(
        "SELECT COUNT(1) FROM ab_segments WHERE created_at >= ?1 AND created_at <= ?2",
    )
    .bind(started_at)
    .bind(ended_at)
    .fetch_one(&mut *tx)
    .await?;
    let base_energy = BASE_POMODORO_ENERGY;
    let bonus_energy = if reviews_in_window >= BONUS_REVIEW_THRESHOLD
        || ab_segments_in_window >= BONUS_AB_THRESHOLD
    {
        BONUS_POMODORO_ENERGY
    } else {
        0
    };
    let total_granted = base_energy + bonus_energy;
    sqlx::query(
        "UPDATE focus_sessions SET base_energy = ?1, bonus_energy = ?2, completed = 1, ended_at = ?3 WHERE id = ?4",
    )
    .bind(base_energy)
    .bind(bonus_energy)
    .bind(ended_at)
    .bind(input.session_id)
    .execute(&mut *tx)
    .await?;
    let tree_row = sqlx::query(
        r#"
        SELECT ft.species_id, ft.status, ft.energy_current, ft.pomodoro_count,
               ts.energy_required, ts.title_badge
          FROM forest_trees ft
          JOIN tree_species ts ON ts.id = ft.species_id
         WHERE ft.id = ?1
        "#,
    )
    .bind(tree_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| {
        ApiError::new(
            ErrorCode::ErrForestNoActiveTree,
            format!("tree not found: {tree_id}"),
            false,
        )
    })?;
    let species_id: String = tree_row.try_get("species_id")?;
    let previous_status: String = tree_row.try_get("status")?;
    let new_energy = tree_row.try_get::<i64, _>("energy_current")? + total_granted;
    let new_pomodoros = tree_row.try_get::<i64, _>("pomodoro_count")? + 1;
    let energy_required: i64 = tree_row.try_get("energy_required")?;
    let title_badge: String = tree_row.try_get("title_badge")?;
    let reached_mature = new_energy >= energy_required;
    let newly_matured = previous_status != "mature" && reached_mature;
    let next_status = if reached_mature { "mature" } else { "growing" };
    let matured_at = reached_mature.then_some(ended_at);
    let overflow_energy = if reached_mature {
        new_energy - energy_required
    } else {
        0
    };
    sqlx::query(
        r#"
        UPDATE forest_trees
           SET energy_current = ?1, pomodoro_count = ?2, status = ?3,
               matured_at = COALESCE(matured_at, ?4)
         WHERE id = ?5
        "#,
    )
    .bind(new_energy)
    .bind(new_pomodoros)
    .bind(next_status)
    .bind(matured_at)
    .bind(tree_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(CompleteFocusOutput {
        session_id: input.session_id,
        tree_id,
        species_id,
        base_energy,
        bonus_energy,
        total_granted,
        reviews_in_window,
        ab_segments_in_window,
        energy_current: new_energy,
        energy_required,
        tree_status: next_status.to_string(),
        newly_matured,
        overflow_energy,
        title_badge,
    })
}

pub async fn plant_tree_transaction(
    state: &AppState,
    input: PlantTreeInput,
) -> Result<ForestTreeDto, ApiError> {
    let _guard = state.write_lock.lock().await;
    let now = Utc::now().timestamp();
    let mut tx = state.pool.begin().await?;
    let active_count: i64 =
        sqlx::query_scalar("SELECT COUNT(1) FROM forest_trees WHERE status = 'growing'")
            .fetch_one(&mut *tx)
            .await?;
    if active_count > 0 {
        return Err(ApiError::new(
            ErrorCode::ErrDbConstraint,
            "an active growing tree already exists; finish or archive it first",
            false,
        ));
    }
    let species = sqlx::query(
        "SELECT id, name_zh, name_en, energy_required, title_badge FROM tree_species WHERE id = ?1",
    )
    .bind(&input.species_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| {
        ApiError::invalid_input(format!("unknown tree species: {}", input.species_id))
    })?;
    let inserted = sqlx::query(
        r#"
        INSERT INTO forest_trees (
            species_id, status, energy_current, pomodoro_count,
            linked_series_id, planted_at, matured_at
        ) VALUES (?1, 'growing', 0, 0, ?2, ?3, NULL)
        "#,
    )
    .bind(&input.species_id)
    .bind(input.linked_series_id)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(ForestTreeDto {
        id: inserted.last_insert_rowid(),
        species_id: input.species_id,
        name_zh: species.try_get("name_zh")?,
        name_en: species.try_get("name_en")?,
        title_badge: species.try_get("title_badge")?,
        status: "growing".to_string(),
        energy_current: 0,
        energy_required: species.try_get("energy_required")?,
        pomodoro_count: 0,
        planted_at: now,
        matured_at: None,
    })
}
