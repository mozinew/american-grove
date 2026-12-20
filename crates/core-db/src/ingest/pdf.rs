use std::path::Path;

use crate::error::{ApiError, ErrorCode};

pub fn extract_pdf_text(path: &Path) -> Result<String, ApiError> {
    let text = pdf_extract::extract_text(path).map_err(|error| {
        ApiError::new(
            ErrorCode::ErrIngestParse,
            format!("unable to extract PDF text: {error}"),
            false,
        )
    })?;
    let normalized = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    Ok(normalized)
}
