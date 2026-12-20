use std::path::Path;

use american_grove_core::ingest::{
    docx::extract_docx_text, pdf::extract_pdf_text, srt::extract_subtitle_text,
};
use american_grove_core::{ApiError, AppState};

const EP01_WAV: &[u8] = include_bytes!("../resources/samples/ep01.wav");
const EP01_SRT: &[u8] = include_bytes!("../resources/samples/ep01.srt");
const EP03_WAV: &[u8] = include_bytes!("../resources/samples/ep03.wav");
const EP03_SRT: &[u8] = include_bytes!("../resources/samples/ep03.srt");
const EP03_PDF: &[u8] = include_bytes!("../resources/samples/ep03_notes.pdf");
const EP03_DOCX: &[u8] = include_bytes!("../resources/samples/ep03_notes.docx");

/// The seed migration intentionally contains portable placeholder paths. On the
/// desktop first run we materialize bundled offline narration and notes inside
/// app-data so the sample course is immediately playable and searchable.
pub async fn install_demo_assets(state: &AppState, app_data: &Path) -> Result<(), ApiError> {
    // The bundled sample is optional onboarding data, not a schema invariant.
    // Users may have removed the sample course or created their own course
    // with different ids. Only seed demo files when the complete original
    // sample (series 1 and lessons 1, 2, 3) is still present.
    let sample_lessons: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(1)
          FROM lessons l
          JOIN levels lv ON lv.id = l.level_id
          JOIN series s ON s.id = lv.series_id
         WHERE s.id = 1 AND lv.series_id = 1 AND l.id IN (1, 2, 3)
        "#,
    )
    .fetch_one(&state.pool)
    .await?;
    if sample_lessons != 3 {
        return Ok(());
    }
    let demo_dir = app_data.join("library").join("demo");
    std::fs::create_dir_all(&demo_dir)?;
    let ep01_wav = demo_dir.join("ep01.wav");
    let ep01_srt = demo_dir.join("ep01.srt");
    let ep03_wav = demo_dir.join("ep03.wav");
    let ep03_srt = demo_dir.join("ep03.srt");
    let ep03_pdf = demo_dir.join("ep03_notes.pdf");
    let ep03_docx = demo_dir.join("ep03_notes.docx");
    for (path, bytes) in [
        (&ep01_wav, EP01_WAV),
        (&ep01_srt, EP01_SRT),
        (&ep03_wav, EP03_WAV),
        (&ep03_srt, EP03_SRT),
        (&ep03_pdf, EP03_PDF),
        (&ep03_docx, EP03_DOCX),
    ] {
        if !path.exists()
            || std::fs::metadata(path)
                .map(|meta| meta.len() as usize != bytes.len())
                .unwrap_or(true)
        {
            std::fs::write(path, bytes)?;
        }
    }
    let ep01_text = extract_subtitle_text(&String::from_utf8_lossy(EP01_SRT));
    let pdf_text = extract_pdf_text(&ep03_pdf).unwrap_or_else(|_| {
        "Cut someone some slack means to not judge someone too harshly.".to_string()
    });
    let docx_text = extract_docx_text(&ep03_docx).unwrap_or_else(|_| pdf_text.clone());
    let _guard = state.write_lock.lock().await;
    let demo_assets = [
        (1i64, "audio", ep01_wav, Some(ep01_text), Some(8_838i64)),
        (2i64, "subtitle", ep01_srt, None, Some(8_838i64)),
        (3i64, "audio", ep03_wav, None, Some(5_785i64)),
        (4i64, "pdf", ep03_pdf.clone(), Some(pdf_text.clone()), None),
    ];
    for (id, asset_type, path, extracted, duration) in demo_assets {
        let path_text = path.to_string_lossy().to_string();
        let current: Option<(String, String)> =
            sqlx::query_as("SELECT file_path, asset_type FROM lesson_assets WHERE id = ?1")
                .bind(id)
                .fetch_optional(&state.pool)
                .await?;
        let should_seed = current
            .as_ref()
            .map(|(current_path, current_type)| {
                current_path.starts_with("/samples/")
                    || !std::path::Path::new(current_path).is_file()
                    || (id == 1 && current_type == "video")
            })
            .unwrap_or(false);
        if !should_seed {
            continue;
        }
        sqlx::query(
            "UPDATE lesson_assets SET asset_type = ?1, file_path = ?2, extracted_text = COALESCE(?3, extracted_text), duration_ms = COALESCE(?4, duration_ms) WHERE id = ?5",
        )
        .bind(asset_type)
        .bind(&path_text)
        .bind(extracted)
        .bind(duration)
        .bind(id)
        .execute(&state.pool)
        .await?;
    }
    let docx_path = ep03_docx.to_string_lossy().to_string();
    let existing_docx: Option<(i64, String)> = sqlx::query_as(
        "SELECT id, file_path FROM lesson_assets WHERE lesson_id = 3 AND asset_type = 'docx' ORDER BY id LIMIT 1",
    )
    .fetch_optional(&state.pool)
    .await?;
    if existing_docx.is_none() {
        sqlx::query(
            "INSERT INTO lesson_assets (lesson_id, asset_type, file_path, extracted_text, duration_ms, created_at) VALUES (3, 'docx', ?1, ?2, NULL, strftime('%s','now'))",
        )
        .bind(&docx_path)
        .bind(&docx_text)
        .execute(&state.pool)
        .await?;
    } else if let Some((id, current_path)) = existing_docx {
        if current_path.starts_with("/samples/") || !std::path::Path::new(&current_path).is_file() {
            sqlx::query(
                "UPDATE lesson_assets SET file_path = ?1, extracted_text = ?2 WHERE id = ?3",
            )
            .bind(&docx_path)
            .bind(&docx_text)
            .bind(id)
            .execute(&state.pool)
            .await?;
        } else {
            sqlx::query("UPDATE lesson_assets SET extracted_text = ?1 WHERE id = ?2")
                .bind(&docx_text)
                .bind(id)
                .execute(&state.pool)
                .await?;
        }
    }
    Ok(())
}
