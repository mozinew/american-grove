use std::collections::HashSet;

fn decode_entities(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
}

fn strip_caption_markup(line: &str) -> String {
    let mut result = String::with_capacity(line.len());
    let mut depth_angle = 0u8;
    let mut depth_brace = 0u8;
    for ch in line.chars() {
        match ch {
            '<' => depth_angle = depth_angle.saturating_add(1),
            '>' if depth_angle > 0 => depth_angle -= 1,
            '{' => depth_brace = depth_brace.saturating_add(1),
            '}' if depth_brace > 0 => depth_brace -= 1,
            _ if depth_angle == 0 && depth_brace == 0 => result.push(ch),
            _ => {}
        }
    }
    decode_entities(&result).trim().to_string()
}

/// Convert SRT or WebVTT cues into reading text. Index counters and timing
/// metadata are dropped; duplicate cue lines and inline markup are removed.
pub fn extract_subtitle_text(raw: &str) -> String {
    let mut output: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for raw_line in raw.trim_start_matches('\u{feff}').lines() {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with("WEBVTT")
            || line.starts_with("NOTE")
            || line.starts_with("STYLE")
            || line.contains("-->")
            || line.chars().all(|ch| ch.is_ascii_digit())
        {
            continue;
        }
        let cleaned = strip_caption_markup(line)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if cleaned.is_empty() {
            continue;
        }
        let key = cleaned.to_lowercase();
        if seen.insert(key) {
            output.push(cleaned);
        }
    }
    output.join(" ")
}
