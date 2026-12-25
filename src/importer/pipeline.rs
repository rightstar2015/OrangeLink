//! Single-file import pipeline: big-image gating, panic boundary, media probing, and rollback.

use super::{
    dedupe::{claim_if_unique, is_reserved_name, Known},
    dunce_abs, source_key, ImportOptions,
};
use crate::{
    imaging::{extract_palette, quick_hash, save_thumbnail, THUMB_SIDE},
    library::{item_dir, write_json, META_FILE, THUMB_FILE},
    lock,
    media::{self, ext_of, kind_of},
    model::{new_id, Item, MediaKind},
};
use anyhow::Result;
use std::{
    fs,
    path::Path,
    sync::Mutex,
};

/// An image takes about 4 bytes a pixel once decoded: a 100-megapixel scan is
/// 400 MB. Images over this many pixels, or files over `BIG_FILE`, are decoded
/// at most `BIG_AT_ONCE` at a time, so an import of many huge TIFFs or scans
/// doesn't decode one per core at once and run out of memory. Smaller files
/// still go one per core.
const BIG_PIXELS: u64 = 40_000_000;
pub(super) const BIG_FILE: u64 = 64 << 20;
const BIG_AT_ONCE: usize = 2;
static BIG_IMAGES: Gate = Gate::new(BIG_AT_ONCE);

/// Lets at most `max` holders of a `Pass` through at once; the others wait.
pub(super) struct Gate {
    pub(super) used: Mutex<usize>,
    freed: std::sync::Condvar,
    max: usize,
}

pub(super) struct Pass<'a>(&'a Gate);

impl Gate {
    pub(super) const fn new(max: usize) -> Self {
        Self { used: Mutex::new(0), freed: std::sync::Condvar::new(), max }
    }

    pub(super) fn enter(&self) -> Pass<'_> {
        let mut used = lock(&self.used);
        while *used >= self.max {
            used = self.freed.wait(used).unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        *used += 1;
        Pass(self)
    }
}

impl Drop for Pass<'_> {
    // Also when the decoder panics: the slot is never lost.
    fn drop(&mut self) {
        *lock(&self.0.used) -= 1;
        self.0.freed.notify_one();
    }
}

/// Whether decoding `path` takes enough memory to go through `BIG_IMAGES`.
/// Reads only the header for the size.
pub(super) fn is_big_image(path: &Path, size: u64) -> bool {
    size > BIG_FILE
        || image::ImageReader::open(path)
            .ok()
            .and_then(|r| r.with_guessed_format().ok())
            .and_then(|r| r.into_dimensions().ok())
            .is_some_and(|(w, h)| w as u64 * h as u64 > BIG_PIXELS)
}

/// Runs `f`, turning a panic (say, a decoder choking on a damaged file) into an error,
/// so one bad file is reported as failed instead of stopping the whole import.
pub(super) fn guarded<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|p| {
        let why = p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned()).unwrap_or_default();
        Err(anyhow::anyhow!(t!("處理檔案時發生內部錯誤 {why}", why)))
    })
}

struct ProbedMedia {
    width: u32,
    height: u32,
    duration: Option<f64>,
    palette: Vec<crate::model::PaletteColor>,
    fps: Option<f64>,
    codec: Option<String>,
}

fn probe_and_thumbnail(path: &Path, thumb_path: &Path, kind: MediaKind, ext: &str, size: u64, ffmpeg_dir: Option<&Path>) -> ProbedMedia {
    let mut probed = ProbedMedia { width: 0, height: 0, duration: None, palette: Vec::new(), fps: None, codec: None };
    let mut have_thumb = false;
    if kind == MediaKind::Image {
        let _pass = is_big_image(path, size).then(|| BIG_IMAGES.enter());
        if let Ok(img) = fs::read(path).map_err(anyhow::Error::from).and_then(|b| Ok(image::load_from_memory(&b)?)) {
            probed.width = img.width();
            probed.height = img.height();
            let shown = crate::imaging::representative_gif_frame(path).unwrap_or(img);
            probed.palette = extract_palette(&shown);
            have_thumb = save_thumbnail(&shown, thumb_path).is_ok();
        } else if ext == "svg" {
            if let Some((w, h)) = crate::imaging::probe_svg_dimensions(path) {
                (probed.width, probed.height) = (w, h);
            }
        }
    } else if ext == "cube" {
        if let Some((specimen, summary)) = crate::imaging::render_cube_lut_specimen_with_summary(path, THUMB_SIDE, THUMB_SIDE * 2 / 3) {
            let dyn_img = image::DynamicImage::ImageRgba8(specimen);
            probed.palette = extract_palette(&dyn_img);
            have_thumb = save_thumbnail(&dyn_img, thumb_path).is_ok();
            probed.codec = Some(summary);
        }
    }
    if !have_thumb && kind != MediaKind::Other {
        if let Some(ff) = ffmpeg_dir {
            let probe = media::probe(ff, path).unwrap_or_default();
            if probed.width == 0 {
                (probed.width, probed.height) = (probe.width, probe.height);
            }
            if kind != MediaKind::Image {
                probed.duration = probe.duration;
                probed.codec = probe.codec;
            }
            if kind == MediaKind::Video {
                probed.fps = probe.fps;
            }
            if media::thumbnail(ff, path, thumb_path, probed.duration, THUMB_SIDE) {
                if let Ok(t) = crate::imaging::decode_file(thumb_path) {
                    probed.palette = extract_palette(&t);
                }
            } else if kind == MediaKind::Audio {
                media::waveform(ff, path, thumb_path, THUMB_SIDE);
            }
        }
    }
    probed
}

pub(super) fn import_one(
    root: &Path,
    path: &Path,
    opts: &ImportOptions,
    seen: &Mutex<Known>,
    added_at: i64,
) -> Result<Option<Item>> {
    let abs = dunce_abs(path)?;
    let key = source_key(&abs);
    // Cheap path check first, so rescanning a watch folder doesn't re-hash everything.
    if opts.skip_duplicates && lock(seen).keys.contains(&key) {
        return Ok(None);
    }
    let source = opts.link.then(|| abs.clone());
    let hash = quick_hash(path)?;
    let mut added_to_seen = false;
    if opts.skip_duplicates {
        if !claim_if_unique(seen, &hash, &key, &abs, path) {
            return Ok(None);
        }
        added_to_seen = true;
    }

    let id = new_id();
    let dir = item_dir(root, &id);
    // Guarded here too, so a panic still cleans up the half-made item folder below.
    let result = guarded(|| -> Result<Item> {
        fs::create_dir_all(&dir)?;
        let mut file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".into());
        // Never let a copied file collide with metadata.json, _thumbnail.png or the
        // files made beside them (metadata.json.tmp while saving, .broken when kept).
        if source.is_none() && is_reserved_name(&file_name) {
            file_name = format!("item_{file_name}");
        }
        let size = fs::metadata(path)?.len();
        if source.is_none() {
            fs::copy(path, dir.join(&file_name))?;
        }

        let kind = kind_of(path);
        let ext = ext_of(path);
        let thumb_path = dir.join(THUMB_FILE);
        let probed = probe_and_thumbnail(path, &thumb_path, kind, &ext, size, opts.ffmpeg_dir.as_deref());

        let item = Item {
            id: id.clone(),
            name: path
                .file_stem()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| file_name.clone()),
            ext: ext_of(path),
            kind,
            source: source.clone(),
            duration: probed.duration,
            file_name,
            size,
            width: probed.width,
            height: probed.height,
            tags: opts.tags.clone(),
            folders: opts.folder.iter().cloned().collect(),
            annotation: String::new(),
            url: String::new(),
            rating: 0,
            palette: probed.palette,
            added_at,
            modified_at: added_at,
            deleted: false,
            hash: hash.clone(),
            origin: (!opts.link).then(|| abs.clone()),
            fps: probed.fps,
            codec: probed.codec,
            text: match kind {
                MediaKind::Video | MediaKind::Audio => ["srt", "vtt"].iter().find_map(|e| media::subtitle_search_text(&path.with_extension(e))),
                _ => media::text_excerpt(path),
            },
            use_count: 0,
            last_used: None,
            clips: Vec::new(),
            fields: Default::default(),
            subtitle: None,
            chat: None,
            links: Vec::new(),
        };
        write_json(&dir.join(META_FILE), &item)?;
        Ok(item)
    });

    match result {
        Ok(item) => Ok(Some(item)),
        Err(e) => {
            let _ = fs::remove_dir_all(&dir);
            if added_to_seen {
                lock(seen).forget(&hash, &key, &abs);
            }
            Err(e)
        }
    }
}
