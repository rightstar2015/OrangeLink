//! Pure path safety checks, MCP input validation/sanitization, and item summaries.

use crate::{
    library::Library,
    model::{is_bidi_control, Item, MediaKind},
};
use serde_json::{json, Value};

/// A drive's root, the user's own folder or a folder above it: too much to hand
/// an AI import.
pub(super) fn too_broad(p: &std::path::Path, home: Option<&std::path::Path>) -> bool {
    let norm = |p: &std::path::Path| p.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase();
    let mine = norm(p);
    p.parent().is_none() || mine.is_empty() || home.is_some_and(|h| {
        let h = norm(h);
        h == mine || h.starts_with(&format!("{mine}\\")) || h.starts_with(&format!("{mine}/"))
    })
}

/// The paths an AI asked to import, as the real folders they name: `..`, the
/// `\?\` form, other spellings and links are resolved before the size check
/// (and the user sees these resolved paths). Paths that don't exist are left out.
pub(super) fn resolve_import_paths(asked: Vec<String>, home: Option<&std::path::Path>) -> Result<Vec<std::path::PathBuf>, String> {
    let paths: Vec<std::path::PathBuf> = asked.iter().filter_map(|p| crate::path_norm::dunce_abs(std::path::Path::new(p)).ok()).collect();
    if paths.is_empty() {
        return Err("沒有存在的路徑".into());
    }
    let home = home.map(|h| crate::path_norm::dunce_abs(h).unwrap_or_else(|_| h.to_path_buf()));
    if let Some(p) = paths.iter().find(|p| too_broad(p, home.as_deref())) {
        return Err(format!("{} 範圍太大，不能由 AI 匯入；請指定裡面的資料夾，或請使用者在 OrangeLink 裡匯入", p.display()));
    }
    Ok(paths)
}

pub(super) fn str_arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(|v| v.as_str()).filter(|s| !s.is_empty())
}

/// Longest tag the AI may set, in characters.
pub(super) const TAG_MAX: usize = 128;
/// Longest item, folder or clip name the AI may set, in characters.
pub(super) const NAME_MAX: usize = 255;

/// `s` as a tag or name: tabs and line breaks become spaces, other control
/// characters and direction overrides go, the edges are trimmed and it is cut
/// to `max` characters. None when nothing is left.
pub(super) fn clean_text(s: &str, max: usize) -> Option<String> {
    let s: String = s
        .chars()
        .filter_map(|c| match c {
            '\t' | '\n' | '\r' => Some(' '),
            c if c.is_control() || is_bidi_control(c) => None,
            c => Some(c),
        })
        .collect();
    let s: String = s.trim().chars().take(max).collect();
    let s = s.trim_end();
    (!s.is_empty()).then(|| s.to_string())
}

/// Longest annotation an MCP client may leave, in characters.
pub(super) const ANNOTATION_MAX: usize = 20_000;

/// An annotation's text: line breaks and tabs stay, other control characters
/// and direction overrides go.
pub(super) fn clean_note(s: &str) -> String {
    s.chars().filter(|c| matches!(c, '\n' | '\t') || !(c.is_control() || is_bidi_control(*c))).collect()
}

/// The media's length for checking times against: f64::MAX when unknown, or when
/// the stored length is negative or not a number (clamp to it would panic).
pub(super) fn known_length(duration: Option<f64>) -> f64 {
    duration.filter(|d| d.is_finite() && *d >= 0.0).unwrap_or(f64::MAX)
}

/// A time in seconds the AI gave: from 0 to the media's length, or an error that
/// says the range (not moved into it: a wrong time is the AI's to fix).
pub(super) fn within_length(t: f64, max: f64) -> Result<(), String> {
    if (0.0..=max).contains(&t) {
        Ok(())
    } else if max < f64::MAX {
        Err(format!("時間 {t} 秒超出範圍：要在 0 到 {max:.3} 秒之間"))
    } else {
        Err(format!("時間 {t} 秒超出範圍：不能是負數"))
    }
}

/// `rating`: a whole number from 0 to 5 (3.0 counts). A string, a fraction or
/// anything out of range is refused rather than read as 0 or 5.
pub(super) fn rating_arg(v: Option<&Value>) -> Result<u8, String> {
    let n = v.and_then(|v| v.as_u64().or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && *f >= 0.0).map(|f| f as u64)));
    match n {
        Some(n) if n <= 5 => Ok(n as u8),
        _ => Err(format!("rating 要是 0 到 5 的整數（0 = 清除），收到的是 {}", v.map_or_else(|| "（沒有）".to_string(), Value::to_string))),
    }
}

pub(super) fn strings(args: &Value, key: &str) -> Vec<String> {
    args.get(key)
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|s| s.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
}

pub(super) fn parse_kind(args: &Value) -> Option<MediaKind> {
    args.get("kind").and_then(|k| serde_json::from_value(k.clone()).ok())
}

pub(super) fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().trim_start_matches('#');
    // Checked as ASCII first: slicing by bytes inside a multi-byte character panics.
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([p(0)?, p(2)?, p(4)?])
}

pub(super) fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

pub(super) fn summary(lib: &Library, it: &Item) -> Value {
    let folders: Vec<&str> = it.folders.iter().filter_map(|f| lib.folder_name(f)).collect();
    let mut v = json!({
        "id": it.id, "name": it.name, "kind": it.kind, "ext": it.ext, "size_bytes": it.size,
        "tags": it.tags, "folders": folders, "rating": it.rating,
    });
    if it.width > 0 {
        v["width"] = json!(it.width);
        v["height"] = json!(it.height);
    }
    if let Some(d) = it.duration {
        v["duration_sec"] = json!((d * 10.0).round() / 10.0);
    }
    if !it.annotation.is_empty() {
        v["annotation"] = json!(it.annotation.chars().take(200).collect::<String>());
    }
    if it.deleted {
        v["in_trash"] = json!(true);
    }
    v
}
