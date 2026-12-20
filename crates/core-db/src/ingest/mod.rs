pub mod docx;
pub mod little_fox_importer;
pub mod pdf;
pub mod srt;

use std::path::Path;

use crate::error::{ApiError, ErrorCode};

pub fn file_extension_lower(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase())
}

pub fn asset_type_for_extension(ext: &str) -> Option<&'static str> {
    match ext {
        "mp4" | "m4v" | "mov" | "webm" => Some("video"),
        "mp3" | "m4a" | "aac" | "wav" | "flac" | "ogg" => Some("audio"),
        "srt" | "vtt" => Some("subtitle"),
        "docx" => Some("docx"),
        "pdf" => Some("pdf"),
        "txt" | "md" | "text" => Some("text"),
        _ => None,
    }
}

pub fn is_supported_path(path: &Path) -> bool {
    file_extension_lower(path)
        .as_deref()
        .and_then(asset_type_for_extension)
        .is_some()
}

pub fn extract_text_for_path(path: &Path, asset_type: &str) -> Result<Option<String>, ApiError> {
    match asset_type {
        "subtitle" => {
            let raw = std::fs::read(path)?;
            let text = String::from_utf8_lossy(&raw);
            Ok(Some(srt::extract_subtitle_text(&text)))
        }
        "docx" => Ok(Some(docx::extract_docx_text(path)?)),
        "pdf" => pdf::extract_pdf_text(path).map(Some),
        "text" => {
            let raw = std::fs::read(path)?;
            let text = String::from_utf8_lossy(&raw).trim().to_string();
            Ok((!text.is_empty()).then_some(text))
        }
        "video" | "audio" => Ok(None),
        other => Err(ApiError::new(
            ErrorCode::ErrIngestFormat,
            format!("unsupported asset type: {other}"),
            false,
        )),
    }
}
