use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use american_grove_core::ai::llm_client::{expand_and_upsert, ExpandCardInput};
use american_grove_core::ai::schema_validator::validate_ai_response;
use american_grove_core::db::backup::{export_snapshot, restore_snapshot};
use american_grove_core::db::courses::{
    course_tree, create_ab_segment, create_lesson, create_level, create_series, get_lesson_detail,
    increment_ab_repeat, list_ab_segments, search_course_text, set_lesson_completed,
    CreateAbSegmentInput, CreateLessonInput, CreateLevelInput, CreateSeriesInput,
    SetLessonCompletedInput,
};
use american_grove_core::db::forest::{
    complete_focus_transaction, forest_overview, plant_tree_transaction, start_focus_session,
    CompleteFocusInput, PlantTreeInput, StartFocusInput,
};
use american_grove_core::db::settings::{
    ensure_mcp_token, resolve_api_key, save_llm_settings, SaveLlmSettingsInput, LLM_SECRET_ACCOUNT,
    LLM_SECRET_SERVICE, MCP_SECRET_ACCOUNT,
};
use american_grove_core::db::sm2::{
    due_card_ids, due_count, list_due_reviews, list_flashcards, review_stats,
    submit_review_transaction, SubmitReviewInput,
};
use american_grove_core::db::{open_database, open_memory_database, seed_dev_if_empty};
use american_grove_core::error::ErrorCode;
use american_grove_core::ingest::docx::extract_docx_text;
use american_grove_core::ingest::little_fox_importer::{import_source, ImportSourceInput};
use american_grove_core::ingest::pdf::extract_pdf_text;
use american_grove_core::ingest::srt::extract_subtitle_text;
use american_grove_core::mcp::http_server::start_http_server;
use american_grove_core::mcp::router::{handle_mcp_request, JsonRpcRequest};
use american_grove_core::secrets::{MemorySecretStore, SecretStore};
use american_grove_core::vocab_service::{
    test_payload, upsert_vocab_card_core, ExampleItem, UpsertCardInput,
};
use american_grove_core::AppState;
use axum::extract::Json as AxumJson;
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{json, Value};
use sqlx::Row;

fn memory_secrets() -> Arc<MemorySecretStore> {
    Arc::new(MemorySecretStore::default())
}

async fn memory_state() -> AppState {
    let pool = open_memory_database().await.unwrap();
    AppState::new(pool, "test-bearer-token-0123456789abcdef", memory_secrets())
}

async fn seeded_memory_state() -> AppState {
    let state = memory_state().await;
    assert!(seed_dev_if_empty(&state.pool).await.unwrap());
    assert!(!seed_dev_if_empty(&state.pool).await.unwrap());
    state
}

#[tokio::test]
async fn sqlite_wal_foreign_keys_and_seed_are_active() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("grove.sqlite3");
    let pool = open_database(&db_path).await.unwrap();
    let journal: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(journal.to_ascii_lowercase(), "wal");
    let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(foreign_keys, 1);
    assert!(seed_dev_if_empty(&pool).await.unwrap());
    let series: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM series")
        .fetch_one(&pool)
        .await
        .unwrap();
    let species: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM tree_species")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(series, 1);
    assert_eq!(species, 5);
}

#[tokio::test]
async fn sm2_progression_reset_and_audit_log_match_contract() {
    let state = memory_state().await;
    let payload = test_payload("steady progress", "phrase");
    let card = upsert_vocab_card_core(
        &state,
        UpsertCardInput {
            term: "steady progress".into(),
            entry_type: "phrase".into(),
            context: None,
            lesson_id: None,
            payload,
        },
    )
    .await
    .unwrap();
    let first = submit_review_transaction(
        &state,
        SubmitReviewInput {
            card_id: card.card_id,
            quality: 4,
            review_mode: Some("app".into()),
            response_ms: Some(1800),
        },
    )
    .await
    .unwrap();
    assert_eq!((first.repetitions, first.interval_days), (1, 1));
    let second = submit_review_transaction(
        &state,
        SubmitReviewInput {
            card_id: card.card_id,
            quality: 4,
            review_mode: Some("mcp_agent".into()),
            response_ms: None,
        },
    )
    .await
    .unwrap();
    assert_eq!((second.repetitions, second.interval_days), (2, 6));
    let third = submit_review_transaction(
        &state,
        SubmitReviewInput {
            card_id: card.card_id,
            quality: 5,
            review_mode: Some("app".into()),
            response_ms: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(third.repetitions, 3);
    assert!(third.interval_days >= 15);
    let failed = submit_review_transaction(
        &state,
        SubmitReviewInput {
            card_id: card.card_id,
            quality: 1,
            review_mode: None,
            response_ms: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(failed.repetitions, 0);
    assert_eq!(failed.interval_days, 1);
    assert_eq!(failed.lapses, 1);
    assert!(failed.ease_factor >= 1.3);

    let logs: Vec<(i64, String, Option<i64>)> = sqlx::query_as(
        "SELECT quality, review_mode, response_ms FROM review_logs WHERE card_id = ?1 ORDER BY id",
    )
    .bind(card.card_id)
    .fetch_all(&state.pool)
    .await
    .unwrap();
    assert_eq!(logs.len(), 4);
    assert_eq!(logs[1].1, "mcp_agent");
    assert_eq!(logs[0].2, Some(1800));

    let invalid = submit_review_transaction(
        &state,
        SubmitReviewInput {
            card_id: card.card_id,
            quality: 6,
            review_mode: None,
            response_ms: None,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(invalid.code, ErrorCode::ErrInvalidInput);
    let count: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM review_logs")
        .fetch_one(&state.pool)
        .await
        .unwrap();
    assert_eq!(count, 4);
}

#[tokio::test]
async fn vocabulary_upsert_is_idempotent_and_preserves_srs_state() {
    let state = seeded_memory_state().await;
    let mut payload = test_payload("Give someone a hand", "phrase");
    payload.examples[0].en = "Could you give me a hand with this box?".into();
    let first = upsert_vocab_card_core(
        &state,
        UpsertCardInput {
            term: "  Give   someone a hand ".into(),
            entry_type: "phrase".into(),
            context: Some("Ep.01 Morning Huddle".into()),
            lesson_id: Some(1),
            payload: payload.clone(),
        },
    )
    .await
    .unwrap();
    assert!(first.created);
    sqlx::query("UPDATE flashcards SET ease_factor = 2.8, interval_days = 17, repetitions = 5, lapses = 1 WHERE id = ?1")
        .bind(first.card_id)
        .execute(&state.pool)
        .await
        .unwrap();
    let mut incoming = payload;
    incoming.examples.push(ExampleItem {
        en: "Thanks for giving me a hand.".into(),
        zh: "谢谢你帮我一把。".into(),
        scene: "casual".into(),
        pronunciation_tip: "link give + me".into(),
    });
    let second = upsert_vocab_card_core(
        &state,
        UpsertCardInput {
            term: "give someone a hand".into(),
            entry_type: "phrase".into(),
            context: Some("Ep.02 Running Late".into()),
            lesson_id: None,
            payload: incoming.clone(),
        },
    )
    .await
    .unwrap();
    assert!(!second.created);
    assert_eq!(second.card_id, first.card_id);
    assert_eq!(second.merged_contexts, 1);
    let third = upsert_vocab_card_core(
        &state,
        UpsertCardInput {
            term: "GIVE SOMEONE A HAND".into(),
            entry_type: "phrase".into(),
            context: Some("Ep.02 Running Late".into()),
            lesson_id: None,
            payload: incoming,
        },
    )
    .await
    .unwrap();
    assert_eq!(third.merged_contexts, 0);
    let row = sqlx::query("SELECT COUNT(1) AS n, MAX(ease_factor) AS ef, MAX(interval_days) AS days, MAX(repetitions) AS reps, MAX(source_context) AS ctx, MAX(ai_payload_json) AS payload FROM flashcards WHERE term = 'give someone a hand'")
        .fetch_one(&state.pool)
        .await
        .unwrap();
    assert_eq!(row.get::<i64, _>("n"), 1);
    assert_eq!(row.get::<f64, _>("ef"), 2.8);
    assert_eq!(row.get::<i64, _>("days"), 17);
    assert_eq!(row.get::<i64, _>("reps"), 5);
    assert_eq!(
        row.get::<String, _>("ctx"),
        "Ep.01 Morning Huddle || Ep.02 Running Late"
    );
    let saved: Value = serde_json::from_str(&row.get::<String, _>("payload")).unwrap();
    assert_eq!(saved["examples"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn seed_focus_settlement_matures_tree_and_rejects_duplicate() {
    let state = seeded_memory_state().await;
    let before = forest_overview(&state).await.unwrap();
    assert_eq!(before.active_session.as_ref().unwrap().session_id, 2);
    assert_eq!(before.growing.as_ref().unwrap().energy_current, 90);
    let result = complete_focus_transaction(&state, CompleteFocusInput { session_id: 2 })
        .await
        .unwrap();
    assert_eq!((result.base_energy, result.bonus_energy), (10, 3));
    assert_eq!((result.energy_current, result.overflow_energy), (103, 3));
    assert!(result.newly_matured);
    assert_eq!(result.tree_status, "mature");
    assert_eq!(result.reviews_in_window, 5);
    assert_eq!(result.ab_segments_in_window, 2);
    let error = complete_focus_transaction(&state, CompleteFocusInput { session_id: 2 })
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::ErrDbConstraint);
    let after = forest_overview(&state).await.unwrap();
    assert!(after.growing.is_none());
    assert_eq!(after.history.len(), 2);

    let planted = plant_tree_transaction(
        &state,
        PlantTreeInput {
            species_id: "birch".into(),
            linked_series_id: Some(1),
        },
    )
    .await
    .unwrap();
    assert_eq!(planted.species_id, "birch");
    let duplicate_tree = plant_tree_transaction(
        &state,
        PlantTreeInput {
            species_id: "oak".into(),
            linked_series_id: None,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(duplicate_tree.code, ErrorCode::ErrDbConstraint);
    let session = start_focus_session(
        &state,
        StartFocusInput {
            tree_id: planted.id,
            lesson_id: None,
            duration_sec: 60,
        },
    )
    .await
    .unwrap();
    let no_bonus = complete_focus_transaction(
        &state,
        CompleteFocusInput {
            session_id: session.session_id,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        (
            no_bonus.base_energy,
            no_bonus.bonus_energy,
            no_bonus.energy_current
        ),
        (10, 0, 10)
    );
}

#[tokio::test]
async fn ai_schema_rejects_fences_missing_keys_and_wrong_enums() {
    let payload = test_payload("my bad", "phrase");
    let valid = serde_json::to_string(&payload).unwrap();
    let accepted = validate_ai_response(&valid, "My Bad", "phrase").unwrap();
    assert_eq!(accepted.term, "my bad");
    let fenced = format!("```json\n{valid}\n```");
    assert_eq!(
        validate_ai_response(&fenced, "my bad", "phrase")
            .unwrap_err()
            .code,
        ErrorCode::ErrAiSchema
    );
    let mut value: Value = serde_json::from_str(&valid).unwrap();
    value.as_object_mut().unwrap().remove("media_hints");
    assert_eq!(
        validate_ai_response(&value.to_string(), "my bad", "phrase")
            .unwrap_err()
            .code,
        ErrorCode::ErrAiSchema
    );
    let mut value: Value = serde_json::from_str(&valid).unwrap();
    value["register"] = json!("academic");
    assert_eq!(
        validate_ai_response(&value.to_string(), "my bad", "phrase")
            .unwrap_err()
            .code,
        ErrorCode::ErrAiSchema
    );
}

async fn start_mock_llm(
    content: String,
    status: StatusCode,
) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = Router::new().route(
        "/v1/chat/completions",
        post(move |AxumJson(_body): AxumJson<Value>| {
            let content = content.clone();
            async move {
                if status.is_success() {
                    (
                        status,
                        Json(json!({ "choices": [{ "message": { "role": "assistant", "content": content } }] })),
                    )
                } else {
                    (status, Json(json!({ "error": "mock failure" })))
                }
            }
        }),
    );
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (format!("http://{addr}/v1"), handle)
}

#[tokio::test]
async fn ai_expansion_uses_keychain_and_never_persists_invalid_json() {
    let state = memory_state().await;
    let payload = test_payload("cut someone some slack", "phrase");
    let (url, handle) =
        start_mock_llm(serde_json::to_string(&payload).unwrap(), StatusCode::OK).await;
    let secrets: &dyn SecretStore = state.secrets.as_ref();
    // Use the public settings path so the secret-store and no-plaintext rules are exercised together.
    let view = save_llm_settings(
        &state,
        SaveLlmSettingsInput {
            base_url: url.clone(),
            model: "mock-coach".into(),
            api_key: Some("sk-test-secret-never-on-disk".into()),
            clear_api_key: false,
        },
    )
    .await
    .unwrap();
    assert!(view.has_api_key);
    assert_eq!(view.key_source.as_deref(), Some("keychain"));
    let raw_settings: Vec<String> = sqlx::query_scalar("SELECT value_json FROM app_settings")
        .fetch_all(&state.pool)
        .await
        .unwrap();
    assert!(raw_settings
        .iter()
        .all(|value| !value.contains("sk-test-secret-never-on-disk")));
    assert_eq!(
        secrets
            .get(LLM_SECRET_SERVICE, LLM_SECRET_ACCOUNT)
            .unwrap()
            .unwrap(),
        "sk-test-secret-never-on-disk"
    );
    let first = expand_and_upsert(
        &state,
        ExpandCardInput {
            term: "Cut someone some slack".into(),
            entry_type: "phrase".into(),
            context: Some("He had a rough week, so cut him some slack.".into()),
            lesson_id: None,
        },
    )
    .await
    .unwrap();
    assert!(first.created);
    sqlx::query("UPDATE flashcards SET repetitions = 4, interval_days = 21, ease_factor = 2.7 WHERE id = ?1")
        .bind(first.card_id)
        .execute(&state.pool)
        .await
        .unwrap();
    let second = expand_and_upsert(
        &state,
        ExpandCardInput {
            term: "cut someone some slack".into(),
            entry_type: "phrase".into(),
            context: Some("Just cut him some slack today.".into()),
            lesson_id: None,
        },
    )
    .await
    .unwrap();
    assert!(!second.created);
    assert_eq!(second.card_id, first.card_id);
    let preserved = sqlx::query("SELECT repetitions, interval_days FROM flashcards WHERE id = ?1")
        .bind(first.card_id)
        .fetch_one(&state.pool)
        .await
        .unwrap();
    assert_eq!(preserved.get::<i64, _>("repetitions"), 4);
    assert_eq!(preserved.get::<i64, _>("interval_days"), 21);
    handle.abort();

    let invalid_state = memory_state().await;
    let (bad_url, bad_handle) = start_mock_llm("this is not JSON".into(), StatusCode::OK).await;
    save_llm_settings(
        &invalid_state,
        SaveLlmSettingsInput {
            base_url: bad_url,
            model: "mock-coach".into(),
            api_key: Some("sk-test".into()),
            clear_api_key: false,
        },
    )
    .await
    .unwrap();
    let error = expand_and_upsert(
        &invalid_state,
        ExpandCardInput {
            term: "dirty data".into(),
            entry_type: "phrase".into(),
            context: None,
            lesson_id: None,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::ErrAiSchema);
    let cards: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM flashcards")
        .fetch_one(&invalid_state.pool)
        .await
        .unwrap();
    assert_eq!(cards, 0);
    bad_handle.abort();

    let no_key_state = memory_state().await;
    let error = expand_and_upsert(
        &no_key_state,
        ExpandCardInput {
            term: "no key".into(),
            entry_type: "phrase".into(),
            context: None,
            lesson_id: None,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::ErrAiAuth);
}

fn build_simple_pdf(text: &str) -> Vec<u8> {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)");
    let stream = format!("BT /F1 12 Tf 72 720 Td ({escaped}) Tj ET");
    let objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        write!(pdf, "{} 0 obj\n{}\nendobj\n", index + 1, object).unwrap();
    }
    let xref_offset = pdf.len();
    write!(pdf, "xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).unwrap();
    for offset in offsets {
        writeln!(pdf, "{offset:010} 00000 n ").unwrap();
    }
    write!(
        pdf,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
        objects.len() + 1
    )
    .unwrap();
    pdf
}

fn write_docx(path: &Path, paragraphs: &[&str]) {
    let file = File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("word/document.xml", options).unwrap();
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
    );
    for paragraph in paragraphs {
        xml.push_str("<w:p><w:r><w:t>");
        xml.push_str(&paragraph.replace('&', "&amp;").replace('<', "&lt;"));
        xml.push_str("</w:t></w:r></w:p>");
    }
    xml.push_str("</w:body></w:document>");
    zip.write_all(xml.as_bytes()).unwrap();
    zip.finish().unwrap();
}

fn write_zip_fixture(path: &Path) {
    let file = File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.add_directory("Archive Course/", options).unwrap();
    zip.start_file("Archive Course/Level 1/Episode 01.mp4", options)
        .unwrap();
    zip.write_all(b"fake video").unwrap();
    zip.start_file("Archive Course/Level 1/Episode 01.srt", options)
        .unwrap();
    zip.write_all(b"1\n00:00:00,000 --> 00:00:02,000\nTake your time.\n")
        .unwrap();
    zip.finish().unwrap();
}

#[tokio::test]
async fn document_extractors_parse_srt_docx_and_pdf() {
    let srt = "1\n00:00:00,000 --> 00:00:01,500\n<i>Hey, no worries.</i>\n\n2\n00:00:01,500 --> 00:00:03,000\nTake your time.\n";
    assert_eq!(
        extract_subtitle_text(srt),
        "Hey, no worries. Take your time."
    );
    let temp = tempfile::tempdir().unwrap();
    let docx_path = temp.path().join("notes.docx");
    write_docx(&docx_path, &["He had a rough week.", "Cut him some slack."]);
    let docx = extract_docx_text(&docx_path).unwrap();
    assert!(docx.contains("rough week"));
    assert!(docx.contains("Cut him some slack"));
    let pdf_path = temp.path().join("notes.pdf");
    fs::write(
        &pdf_path,
        build_simple_pdf("Cut someone some slack means to be forgiving."),
    )
    .unwrap();
    let pdf = extract_pdf_text(&pdf_path).unwrap();
    assert!(pdf.to_ascii_lowercase().contains("forgiving"));
}

#[tokio::test]
async fn folder_and_zip_imports_group_courses_and_enable_full_text_search() {
    let state = memory_state().await;
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("Little Fox Level 2 Bird and Kip");
    let episode_one = source.join("Level 2").join("Episode 01");
    let episode_two = source.join("Level 2").join("Episode 02");
    let episode_three = source.join("Level 2").join("Episode 03");
    fs::create_dir_all(&episode_one).unwrap();
    fs::create_dir_all(&episode_two).unwrap();
    fs::create_dir_all(&episode_three).unwrap();
    fs::write(episode_one.join("video.mp4"), b"fake video").unwrap();
    fs::write(
        episode_one.join("captions.srt"),
        "1\n00:00:00,000 --> 00:00:02,000\nHey, no worries. Take your time.\n",
    )
    .unwrap();
    write_docx(
        &episode_one.join("teacher_notes.docx"),
        &["He had a rough week, so cut him some slack."],
    );
    fs::write(episode_two.join("audio.m4a"), b"fake audio").unwrap();
    fs::write(
        episode_two.join("Episode 02.srt"),
        "1\n00:00:00,000 --> 00:00:02,000\nOh, my bad. I grabbed the wrong mug.\n",
    )
    .unwrap();
    fs::write(episode_three.join("audio.mp3"), b"fake audio 3").unwrap();
    fs::write(
        episode_three.join("study.pdf"),
        build_simple_pdf("Cut someone some slack. Do not judge them too harshly."),
    )
    .unwrap();
    let managed = temp.path().join("managed");
    let imported = import_source(
        &state,
        ImportSourceInput {
            source_path: source.to_string_lossy().to_string(),
            title: None,
        },
        &managed,
    )
    .await
    .unwrap();
    assert_eq!(imported.series.len(), 1);
    assert_eq!(imported.series[0].title, "Little Fox Level 2 Bird and Kip");
    assert_eq!(imported.total_levels, 1);
    assert_eq!(imported.total_lessons, 3);
    assert_eq!(imported.total_assets, 7);
    let tree = course_tree(&state).await.unwrap();
    assert_eq!(tree[0].levels[0].level_code, "L2");
    assert_eq!(tree[0].levels[0].lessons.len(), 3);
    let hits = search_course_text(&state, "slack", 10).await.unwrap();
    assert!(hits.len() >= 2);
    assert!(hits
        .iter()
        .any(|hit| hit.asset_type == "pdf" && hit.snippet.to_lowercase().contains("slack")));
    assert!(hits.iter().any(|hit| hit.asset_type == "docx"));
    let srt_hits = search_course_text(&state, "worries", 10).await.unwrap();
    assert!(srt_hits.iter().any(|hit| hit.asset_type == "subtitle"));

    let zip_path = temp.path().join("archive.zip");
    write_zip_fixture(&zip_path);
    let zipped = import_source(
        &state,
        ImportSourceInput {
            source_path: zip_path.to_string_lossy().to_string(),
            title: None,
        },
        &managed,
    )
    .await
    .unwrap();
    assert_eq!(zipped.series[0].title, "Archive Course");
    assert_eq!(zipped.total_levels, 1);
    assert_eq!(zipped.total_lessons, 1);
    assert_eq!(zipped.total_assets, 2);
    let hit = search_course_text(&state, "time", 20).await.unwrap();
    assert!(hit.iter().any(|item| item.series_title == "Archive Course"));
}

#[tokio::test]
async fn ab_segments_persist_across_restart_and_manual_crud_works() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("persist.sqlite3");
    let pool = open_database(&db_path).await.unwrap();
    seed_dev_if_empty(&pool).await.unwrap();
    let state = AppState::new(pool, "test-token", memory_secrets());
    let invalid = create_ab_segment(
        &state,
        CreateAbSegmentInput {
            asset_id: 1,
            label: None,
            start_ms: 5000,
            end_ms: 5000,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(invalid.code, ErrorCode::ErrInvalidInput);
    let segment = create_ab_segment(
        &state,
        CreateAbSegmentInput {
            asset_id: 1,
            label: Some("take your time".into()),
            start_ms: 12_000,
            end_ms: 16_500,
        },
    )
    .await
    .unwrap();
    assert_eq!(increment_ab_repeat(&state, segment.id).await.unwrap(), 1);
    let series_id = create_series(
        &state,
        CreateSeriesInput {
            title: "My Custom Course".into(),
            description: Some("Notes".into()),
            source_type: None,
        },
    )
    .await
    .unwrap();
    let level_id = create_level(
        &state,
        CreateLevelInput {
            series_id,
            level_code: "A1".into(),
            title: "Starter".into(),
            sort_order: None,
        },
    )
    .await
    .unwrap();
    let lesson_id = create_lesson(
        &state,
        CreateLessonInput {
            level_id,
            title: "Greetings".into(),
            summary: None,
            duration_ms: Some(65_000),
            sort_order: None,
        },
    )
    .await
    .unwrap();
    let completed = set_lesson_completed(
        &state,
        SetLessonCompletedInput {
            lesson_id,
            completed: true,
        },
    )
    .await
    .unwrap();
    assert!(completed.is_completed);
    state.pool.close().await;

    let reopened = open_database(&db_path).await.unwrap();
    let state = AppState::new(reopened, "test-token", memory_secrets());
    let segments = list_ab_segments(&state, 1).await.unwrap();
    assert_eq!(segments.len(), 2);
    let saved = segments.iter().find(|item| item.id == segment.id).unwrap();
    assert_eq!(saved.start_ms, 12_000);
    assert_eq!(saved.end_ms, 16_500);
    assert_eq!(saved.repeat_count, 1);
    let detail = get_lesson_detail(&state, 1).await.unwrap();
    assert!(detail.segments.iter().any(|item| item.id == segment.id));
}

#[tokio::test]
async fn backup_export_restore_round_trips_every_table_and_fts() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("source.sqlite3");
    let pool = open_database(&db_path).await.unwrap();
    seed_dev_if_empty(&pool).await.unwrap();
    let state = AppState::new(pool, "test-token", memory_secrets());
    let backup_path = temp.path().join("snapshot.sqlite3");
    let exported = export_snapshot(&state, backup_path.to_str().unwrap())
        .await
        .unwrap();
    assert_eq!(exported.path, backup_path.to_string_lossy());
    assert!(exported.size_bytes > 0);
    let original_series: Vec<String> = sqlx::query_scalar("SELECT title FROM series ORDER BY id")
        .fetch_all(&state.pool)
        .await
        .unwrap();
    let original_energy: i64 =
        sqlx::query_scalar("SELECT energy_current FROM forest_trees WHERE id = 2")
            .fetch_one(&state.pool)
            .await
            .unwrap();
    let original_counts: Vec<i64> = sqlx::query_as::<_, (i64, i64, i64, i64)>(
        "SELECT (SELECT COUNT(1) FROM series), (SELECT COUNT(1) FROM flashcards), (SELECT COUNT(1) FROM review_logs), (SELECT COUNT(1) FROM ab_segments)",
    )
    .fetch_one(&state.pool)
    .await
    .map(|row| vec![row.0, row.1, row.2, row.3])
    .unwrap();
    sqlx::query("UPDATE series SET title = 'mutated' WHERE id = 1")
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM review_logs")
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM series WHERE id = 1")
        .execute(&state.pool)
        .await
        .unwrap();
    let mutated_series: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM series")
        .fetch_one(&state.pool)
        .await
        .unwrap();
    assert_eq!(mutated_series, 0);
    let restored = restore_snapshot(&state, backup_path.to_str().unwrap())
        .await
        .unwrap();
    assert_eq!(restored.tables_restored, 19);
    let restored_series: Vec<String> = sqlx::query_scalar("SELECT title FROM series ORDER BY id")
        .fetch_all(&state.pool)
        .await
        .unwrap();
    assert_eq!(restored_series, original_series);
    let restored_energy: i64 =
        sqlx::query_scalar("SELECT energy_current FROM forest_trees WHERE id = 2")
            .fetch_one(&state.pool)
            .await
            .unwrap();
    assert_eq!(restored_energy, original_energy);
    let restored_counts: Vec<i64> = sqlx::query_as::<_, (i64, i64, i64, i64)>(
        "SELECT (SELECT COUNT(1) FROM series), (SELECT COUNT(1) FROM flashcards), (SELECT COUNT(1) FROM review_logs), (SELECT COUNT(1) FROM ab_segments)",
    )
    .fetch_one(&state.pool)
    .await
    .map(|row| vec![row.0, row.1, row.2, row.3])
    .unwrap();
    assert_eq!(restored_counts, original_counts);
    let fk_violations: Vec<Value> = sqlx::query("PRAGMA foreign_key_check")
        .fetch_all(&state.pool)
        .await
        .unwrap()
        .iter()
        .map(|row| json!({ "table": row.try_get::<String, _>(0).unwrap_or_default() }))
        .collect();
    assert!(fk_violations.is_empty());
    let fts: Vec<String> = sqlx::query_scalar(
        "SELECT extracted_text FROM lesson_assets_fts WHERE lesson_assets_fts MATCH 'slack'",
    )
    .fetch_all(&state.pool)
    .await
    .unwrap();
    assert!(!fts.is_empty());
    let invalid = restore_snapshot(
        &state,
        temp.path().join("missing.sqlite3").to_str().unwrap(),
    )
    .await
    .unwrap_err();
    assert_eq!(invalid.code, ErrorCode::ErrInvalidInput);
}

#[tokio::test]
async fn settings_keep_secrets_out_of_sqlite_and_mcp_token_is_stable() {
    let state = memory_state().await;
    let store = state.secrets.clone();
    let first_token = ensure_mcp_token(store.as_ref()).unwrap();
    assert_eq!(first_token.len(), 64);
    assert_eq!(ensure_mcp_token(store.as_ref()).unwrap(), first_token);
    assert_eq!(
        store
            .get("com.americangrove.app.mcp", MCP_SECRET_ACCOUNT)
            .unwrap()
            .unwrap(),
        first_token
    );
    save_llm_settings(
        &state,
        SaveLlmSettingsInput {
            base_url: "https://api.example.com/v1/".into(),
            model: "coach".into(),
            api_key: Some("top-secret".into()),
            clear_api_key: false,
        },
    )
    .await
    .unwrap();
    let (key, source) = resolve_api_key(&state).unwrap();
    assert_eq!((key.as_str(), source.as_str()), ("top-secret", "keychain"));
    let stored = sqlx::query_scalar::<_, String>(
        "SELECT value_json FROM app_settings WHERE key = 'llm_config'",
    )
    .fetch_one(&state.pool)
    .await
    .unwrap();
    assert!(!stored.contains("top-secret"));
    assert!(stored.contains("https://api.example.com/v1"));
    save_llm_settings(
        &state,
        SaveLlmSettingsInput {
            base_url: "https://api.example.com/v1".into(),
            model: "coach".into(),
            api_key: None,
            clear_api_key: true,
        },
    )
    .await
    .unwrap();
    assert!(state
        .secrets
        .get(LLM_SECRET_SERVICE, LLM_SECRET_ACCOUNT)
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn mcp_http_requires_bearer_and_exposes_five_consistent_tools() {
    let state = seeded_memory_state().await;
    let handle = start_http_server(state.clone(), 0).await.unwrap();
    let client = reqwest::Client::new();
    let url = format!("http://{}/mcp", handle.addr);
    let initialize = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"contract-test","version":"1"}}});
    let unauthorized = client.post(&url).json(&initialize).send().await.unwrap();
    assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);
    let body: Value = unauthorized.json().await.unwrap();
    assert_eq!(body["error"]["code"], "ERR_MCP_UNAUTHORIZED");
    let authorized = client
        .post(&url)
        .bearer_auth(&state.mcp_bearer_token)
        .json(&initialize)
        .send()
        .await
        .unwrap();
    assert_eq!(authorized.status(), StatusCode::OK);
    let init_body: Value = authorized.json().await.unwrap();
    assert_eq!(init_body["result"]["serverInfo"]["name"], "american-grove");
    let list = client
        .post(&url)
        .bearer_auth(&state.mcp_bearer_token)
        .json(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 5);
    for expected in [
        "add_vocabulary",
        "get_due_reviews",
        "submit_review_rating",
        "query_course_progress",
        "get_forest_status",
    ] {
        assert!(tools.iter().any(|tool| tool["name"] == expected));
    }
    let due = client
        .post(&url)
        .bearer_auth(&state.mcp_bearer_token)
        .json(&json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_due_reviews","arguments":{"limit":10}}}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert!(!due["result"]["isError"].as_bool().unwrap());
    let structured = &due["result"]["structuredContent"];
    assert_eq!(structured["due_count"], 2);
    let card_id = structured["cards"][0]["id"].as_i64().unwrap();
    let rating = client
        .post(&url)
        .bearer_auth(&state.mcp_bearer_token)
        .json(&json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"submit_review_rating","arguments":{"card_id":card_id,"quality":5,"response_ms":900}}}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(rating["result"]["structuredContent"]["quality"], 5);
    let stored = sqlx::query(
        "SELECT quality, review_mode FROM review_logs WHERE card_id = ?1 ORDER BY id DESC LIMIT 1",
    )
    .bind(card_id)
    .fetch_one(&state.pool)
    .await
    .unwrap();
    assert_eq!(stored.get::<i64, _>(0), 5);
    assert_eq!(stored.get::<String, _>(1), "mcp_agent");
    assert_eq!(due_count(&state, None).await.unwrap(), 1);
    handle.shutdown();
}

#[tokio::test]
async fn mcp_router_add_vocabulary_uses_ai_then_upserts() {
    let state = memory_state().await;
    let payload = test_payload("jump the gun", "phrase");
    let (url, mock) =
        start_mock_llm(serde_json::to_string(&payload).unwrap(), StatusCode::OK).await;
    save_llm_settings(
        &state,
        SaveLlmSettingsInput {
            base_url: url,
            model: "mock".into(),
            api_key: Some("sk-mock".into()),
            clear_api_key: false,
        },
    )
    .await
    .unwrap();
    let response = handle_mcp_request(
        &state,
        JsonRpcRequest {
            jsonrpc: "2.0".into(),
            id: Some(json!(9)),
            method: "tools/call".into(),
            params: json!({"name":"add_vocabulary","arguments":{"term":"jump the gun","entry_type":"phrase","context":"Don't jump the gun."}}),
        },
    )
    .await;
    assert!(response.error.is_none(), "{:?}", response.error);
    assert_eq!(
        response.result.unwrap()["structuredContent"]["created"],
        true
    );
    let cards = list_flashcards(&state, Some("jump the gun")).await.unwrap();
    assert_eq!(cards.len(), 1);
    mock.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_writes_are_serialized_and_ten_thousand_due_cards_use_index() {
    let state = memory_state().await;
    let mut handles = Vec::new();
    for index in 0..24 {
        let state = state.clone();
        handles.push(tokio::spawn(async move {
            let term = format!("phrase number {index}");
            let payload = test_payload(&term, "phrase");
            upsert_vocab_card_core(
                &state,
                UpsertCardInput {
                    term,
                    entry_type: "phrase".into(),
                    context: Some(format!("context {index}")),
                    lesson_id: None,
                    payload,
                },
            )
            .await
        }));
    }
    for handle in handles {
        handle.await.unwrap().unwrap();
    }
    let count: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM flashcards")
        .fetch_one(&state.pool)
        .await
        .unwrap();
    assert_eq!(count, 24);

    let perf = memory_state().await;
    let now = chrono::Utc::now().timestamp();
    sqlx::query(
        r#"
        WITH RECURSIVE seq(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM seq WHERE x < 10000)
        INSERT INTO flashcards (entry_type, term, ai_payload_json, ease_factor, due_at, created_at, updated_at)
        SELECT 'word', 'benchmark ' || x, '{}', 2.5, ?1 + x, ?1, ?1 FROM seq
        "#,
    )
    .bind(now)
    .execute(&perf.pool)
    .await
    .unwrap();
    let plan: Vec<String> = sqlx::query(
        "EXPLAIN QUERY PLAN SELECT id FROM flashcards WHERE due_at <= ?1 ORDER BY due_at LIMIT 15",
    )
    .bind(now + 5000)
    .fetch_all(&perf.pool)
    .await
    .unwrap()
    .iter()
    .map(|row| row.try_get::<String, _>(3).unwrap_or_default())
    .collect();
    assert!(
        plan.iter()
            .any(|line| line.contains("idx_flashcards_due_at")),
        "plan: {plan:?}"
    );
    let started = Instant::now();
    let count = due_count(&perf, Some(now + 5000)).await.unwrap();
    let elapsed = started.elapsed();
    assert_eq!(count, 5000);
    assert!(elapsed.as_millis() < 50, "due query took {elapsed:?}");
    let due = list_due_reviews(&perf, 15, Some(now + 5000)).await.unwrap();
    assert_eq!(due.len(), 15);
    let ids = due_card_ids(&perf, Some(now + 10)).await.unwrap();
    assert_eq!(ids.len(), 10);
    let stats = review_stats(&perf).await.unwrap();
    assert_eq!(stats.total_cards, 10_000);
}
