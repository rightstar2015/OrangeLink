//! Pure math and stateless helpers used across `app`.

use crate::model::Clip;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

/// The least recently used entries to drop to get under `budget` bytes, from
/// (id, frame last used, bytes). Entries used in the current frame are on screen and
/// always kept, even past the budget.
pub(super) fn lru_victims(mut used: Vec<(String, u64, usize)>, frame: u64, budget: usize) -> Vec<String> {
    let mut total: usize = used.iter().map(|u| u.2).sum();
    if total <= budget {
        return Vec::new();
    }
    used.sort_by_key(|u| u.1);
    let mut out = Vec::new();
    for (id, last, bytes) in used {
        if total <= budget || last >= frame {
            break;
        }
        total -= bytes;
        out.push(id);
    }
    out
}

/// Splits files that share a partial hash into groups with exactly the same
/// bytes (two or more each). A file that can't be read matches nothing.
pub(super) fn split_by_contents(files: Vec<(String, PathBuf)>, cancel: &AtomicBool) -> Vec<Vec<String>> {
    let mut classes: Vec<(PathBuf, Vec<String>)> = Vec::new();
    for (id, path) in files {
        if cancel.load(Ordering::Relaxed) {
            return Vec::new();
        }
        match classes.iter_mut().find(|(p, _)| crate::imaging::same_contents(p, &path).unwrap_or(false)) {
            Some((_, ids)) => ids.push(id),
            None if path.is_file() => classes.push((path, vec![id])),
            None => {}
        }
    }
    classes.into_iter().map(|(_, ids)| ids).filter(|g| g.len() > 1).collect()
}

/// Width and left edge in pixels of a full-height 9:16 crop centred at `centre` (0..1 of
/// the width), kept inside the frame. None for a frame that isn't wider than 9:16.
pub fn crop_9x16(width: u32, height: u32, centre: f32) -> Option<(u32, u32)> {
    let w = ((height as f64 * 9.0 / 16.0 / 2.0).round() * 2.0) as u32;
    if width == 0 || w == 0 || w >= width {
        return None;
    }
    let x = (centre.clamp(0.0, 1.0) as f64 * width as f64 - w as f64 / 2.0).round().clamp(0.0, (width - w) as f64) as u32;
    Some((w, x))
}

/// The clip `dir` (−1 or 1) away in time order: from `current` when it is one
/// of `clips`, else from the playhead `pos` (a clip starting at the playhead
/// counts as passed, so 上一個 doesn't stop on the one being played).
pub fn neighbour_clip(clips: &[Clip], pos: f64, current: Option<&str>, dir: i32) -> Option<usize> {
    let mut order: Vec<usize> = (0..clips.len()).collect();
    order.sort_by(|a, b| clips[*a].start.total_cmp(&clips[*b].start));
    if let Some(at) = current.and_then(|cid| order.iter().position(|n| clips[*n].id == cid)) {
        let to = at as i64 + dir as i64;
        return usize::try_from(to).ok().and_then(|to| order.get(to)).copied();
    }
    if dir > 0 {
        order.into_iter().find(|n| clips[*n].start > pos + 0.05)
    } else {
        order.into_iter().rev().find(|n| clips[*n].start < pos - 0.5)
    }
}

/// The clip the in/out marks make: from the in mark (or the start) to the out mark,
/// or else to the playhead when it is past the in mark, or else to the end.
pub fn clip_from_marks(mark: (Option<f64>, Option<f64>), pos: f64, duration: f64) -> (f64, f64) {
    let start = mark.0.unwrap_or(0.0);
    let end = mark.1.unwrap_or(if pos > start + 0.05 { pos } else { duration });
    (start, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_split_by_contents_returns_empty() {
        let root = std::env::temp_dir().join(format!("orangelink-test-{}", crate::model::new_id()));
        std::fs::create_dir_all(&root).unwrap();
        let a = root.join("a.bin");
        let b = root.join("b.bin");
        std::fs::write(&a, b"same").unwrap();
        std::fs::write(&b, b"same").unwrap();
        let cancel = AtomicBool::new(true);
        assert!(split_by_contents(vec![("1".into(), a), ("2".into(), b)], &cancel).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn crop_9x16_clamps_centre_and_returns_even_width() {
        assert_eq!(crop_9x16(1920, 1080, -1.0), Some((608, 0)));
        assert_eq!(crop_9x16(1920, 1080, 2.0), Some((608, 1312)));
        assert_eq!(crop_9x16(100, 100, 0.5), Some((56, 22)));
    }

    #[test]
    fn clip_from_marks_handles_unmarked_start_and_end() {
        assert_eq!(clip_from_marks((None, None), 0.0, 42.0), (0.0, 42.0));
        assert_eq!(clip_from_marks((None, None), 12.0, 42.0), (0.0, 12.0));
    }

    #[test]
    fn lru_victims_never_drops_current_frame() {
        let items = vec![("a".into(), 5, 500), ("b".into(), 5, 500)];
        assert!(lru_victims(items, 5, 100).is_empty());
    }
}
