use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::error::{ApiError, ErrorCode};

fn decode_xml_entities(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#xA;", "\n")
        .replace("&#10;", "\n")
        .replace("&#13;", "\r")
        .replace("&#9;", "\t")
}

fn xml_text_to_plain(xml: &str) -> String {
    let mut chars = xml.chars().peekable();
    let mut paragraphs: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_text = false;
    while let Some(ch) = chars.next() {
        if ch == '<' {
            let mut tag = String::new();
            for next in chars.by_ref() {
                if next == '>' {
                    break;
                }
                tag.push(next);
            }
            let trimmed = tag.trim();
            if trimmed.starts_with("w:t")
                && !trimmed.starts_with("w:tab")
                && !trimmed.starts_with("w:tc")
            {
                if trimmed.ends_with('/') {
                    continue;
                }
                in_text = true;
            } else if trimmed.starts_with("/w:t") {
                in_text = false;
            } else if trimmed.starts_with("/w:p") || trimmed.starts_with("w:br") {
                let line = decode_xml_entities(&current)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                if !line.is_empty() {
                    paragraphs.push(line);
                }
                current.clear();
            } else if trimmed.starts_with("w:tab") {
                current.push(' ');
            }
        } else if in_text {
            current.push(ch);
        }
    }
    if !current.trim().is_empty() {
        let line = decode_xml_entities(&current)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !line.is_empty() {
            paragraphs.push(line);
        }
    }
    paragraphs.join("\n")
}

pub fn extract_docx_text(path: &Path) -> Result<String, ApiError> {
    let file = File::open(path)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|error| {
        ApiError::new(
            ErrorCode::ErrIngestParse,
            format!("invalid DOCX archive: {error}"),
            false,
        )
    })?;
    let mut document = archive.by_name("word/document.xml").map_err(|_| {
        ApiError::new(
            ErrorCode::ErrIngestParse,
            "DOCX is missing word/document.xml",
            false,
        )
    })?;
    let mut xml = String::new();
    document.read_to_string(&mut xml).map_err(|error| {
        ApiError::new(
            ErrorCode::ErrIngestParse,
            format!("unable to read DOCX document XML: {error}"),
            false,
        )
    })?;
    Ok(xml_text_to_plain(&xml))
}
