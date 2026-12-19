//! A font file's own sample text, drawn without installing it: its thumbnail,
//! the specimen the viewer shows, and OpenType/TTC metadata scanning for the
//! system installed fonts browser.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use image::{Rgba, RgbaImage};
use std::{
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

/// Font files drawn here; others (.woff, .fon) keep Windows' thumbnail.
pub const FONT_EXTS: &[&str] = &["ttf", "otf", "ttc"];
/// All font file extensions recognized by the "字體" library filter.
pub const ALL_FONT_EXTS: &[&str] = &["ttf", "otf", "ttc", "woff", "woff2", "fon"];

pub fn is_font(path: &Path) -> bool {
    FONT_EXTS.contains(&crate::media::ext_of(path).as_str())
}

pub fn is_any_font_ext(ext: &str) -> bool {
    ALL_FONT_EXTS.contains(&ext.to_ascii_lowercase().as_str())
}

/// Metadata for a font face installed on the local operating system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemFontInfo {
    /// Display title (e.g. `"微軟正黑體 · Microsoft JhengHei"` or `"Arial Bold"`).
    pub name: String,
    /// Primary family name suitable for pasting into design/editing tools.
    pub family: String,
    /// OpenType PostScript name (falls back to file stem when absent).
    pub postscript: String,
    /// Pre-lowercased composite key (localized names, English family, PostScript, stem, ext).
    pub search_key: String,
    pub path: PathBuf,
    /// Sub-font index inside a `.ttc` collection (`0` for `.ttf` / `.otf`).
    pub face_index: u32,
    pub ext: String,
    pub size: u64,
}

impl SystemFontInfo {
    /// Stable identifier used for starring/favoriting a specific face.
    pub fn id_key(&self) -> String {
        format!("{}#{}", self.path.to_string_lossy().to_lowercase(), self.face_index)
    }
}

/// Scans standard Windows system & per-user font directories for installed fonts.
pub fn scan_installed_fonts() -> Vec<SystemFontInfo> {
    let mut dirs = Vec::new();
    let windir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    dirs.push(PathBuf::from(windir).join("Fonts"));
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join("Microsoft").join("Windows").join("Fonts"));
    }
    scan_fonts_in_dirs(&dirs)
}

/// Scans `dirs` (non-recursively) for font files, extracting OpenType `name`
/// tables and `.ttc` collection sub-faces with minimal seek-only I/O.
pub fn scan_fonts_in_dirs(dirs: &[PathBuf]) -> Vec<SystemFontInfo> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let ext = crate::media::ext_of(&path);
            if !is_any_font_ext(&ext) {
                continue;
            }
            let key = path.to_string_lossy().to_lowercase();
            if !seen.insert(key) {
                continue;
            }
            let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            let faces = probe_font_faces(&path, &stem, &ext, size);
            out.extend(faces);
        }
    }
    out.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.face_index.cmp(&b.face_index))
            .then_with(|| a.ext.cmp(&b.ext))
    });
    out
}

fn read_at(file: &mut std::fs::File, offset: u64, buf: &mut [u8]) -> bool {
    file.seek(SeekFrom::Start(offset)).is_ok() && file.read_exact(buf).is_ok()
}

/// Extracts all faces and their localized/English/PostScript names from an
/// SFNT (`.ttf`/`.otf`) or TTC (`.ttc`) file by seeking directly to the `name` table.
/// Gracefully falls back to `stem` on non-SFNT formats (`.woff`, `.fon`) or malformed files.
fn probe_font_faces(path: &Path, stem: &str, ext: &str, size: u64) -> Vec<SystemFontInfo> {
    let fallback = || {
        let search_key = format!("{} {}", stem.to_lowercase(), ext.to_lowercase());
        vec![SystemFontInfo {
            name: stem.to_string(),
            family: stem.to_string(),
            postscript: stem.to_string(),
            search_key,
            path: path.to_path_buf(),
            face_index: 0,
            ext: ext.to_string(),
            size,
        }]
    };
    if !FONT_EXTS.contains(&ext) || size < 28 {
        return fallback();
    }
    let Ok(mut file) = std::fs::File::open(path) else { return fallback() };
    let mut hdr = [0u8; 12];
    if !read_at(&mut file, 0, &mut hdr) {
        return fallback();
    }
    let offsets: Vec<u64> = if &hdr[0..4] == b"ttcf" {
        let count = u32::from_be_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]).min(32) as usize;
        if count == 0 {
            return fallback();
        }
        let mut raw = vec![0u8; count * 4];
        if !read_at(&mut file, 12, &mut raw) {
            return fallback();
        }
        raw.as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_be_bytes(*c) as u64)
            .collect()
    } else if matches!(&hdr[0..4], [0, 1, 0, 0] | b"OTTO" | b"true" | b"typ1") {
        vec![0]
    } else {
        return fallback();
    };

    let mut faces = Vec::with_capacity(offsets.len());
    for (idx, sfnt_off) in offsets.into_iter().enumerate() {
        if let Some(info) = parse_sfnt_face(&mut file, sfnt_off, idx as u32, path, stem, ext, size) {
            faces.push(info);
        }
    }
    if faces.is_empty() { fallback() } else { faces }
}

fn parse_sfnt_face(
    file: &mut std::fs::File,
    sfnt_off: u64,
    face_index: u32,
    path: &Path,
    stem: &str,
    ext: &str,
    size: u64,
) -> Option<SystemFontInfo> {
    let mut sub_hdr = [0u8; 12];
    if !read_at(file, sfnt_off, &mut sub_hdr) {
        return None;
    }
    let num_tables = u16::from_be_bytes([sub_hdr[4], sub_hdr[5]]).min(128) as usize;
    if num_tables == 0 {
        return None;
    }
    let mut dir = vec![0u8; num_tables * 16];
    if !read_at(file, sfnt_off + 12, &mut dir) {
        return None;
    }
    let mut name_table = None;
    for rec in dir.as_chunks::<16>().0 {
        if &rec[0..4] == b"name" {
            let off = u32::from_be_bytes([rec[8], rec[9], rec[10], rec[11]]) as u64;
            let len = u32::from_be_bytes([rec[12], rec[13], rec[14], rec[15]]) as usize;
            name_table = Some((off, len.min(64 * 1024)));
            break;
        }
    }
    let (name_off, name_len) = name_table?;
    if name_len < 6 {
        return None;
    }
    let mut table = vec![0u8; name_len];
    if !read_at(file, name_off, &mut table) {
        return None;
    }
    Some(extract_names_from_table(&table, face_index, path, stem, ext, size))
}

fn decode_name_bytes(platform_id: u16, encoding_id: u16, raw: &[u8]) -> Option<String> {
    let s = match platform_id {
        0 | 3 => {
            if raw.len() < 2 {
                return None;
            }
            let units: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect();
            String::from_utf16(&units).ok()?
        }
        1 if encoding_id == 0 => std::str::from_utf8(raw).ok()?.to_string(),
        _ => return None,
    };
    let cleaned: String = s.chars().filter(|c| !c.is_control()).collect();
    let trimmed = cleaned.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn cjk_lang_rank(lang_id: u16) -> Option<u8> {
    match lang_id {
        0x0404 | 0x0C04 | 0x1404 => Some(5), // zh-TW / HK / MO
        0x0804 | 0x1004 => Some(4),          // zh-CN / SG
        0x0411 => Some(3),                   // ja-JP
        0x0412 => Some(2),                   // ko-KR
        _ => None,
    }
}

fn extract_names_from_table(
    table: &[u8],
    face_index: u32,
    path: &Path,
    stem: &str,
    ext: &str,
    size: u64,
) -> SystemFontInfo {
    let count = u16::from_be_bytes([table[2], table[3]]).min(512) as usize;
    let str_base = u16::from_be_bytes([table[4], table[5]]) as usize;

    let mut cjk_family: Option<(u8, bool, String)> = None; // (lang_rank, is_typographic_16, text)
    let mut en_family: Option<(bool, String)> = None;
    let mut subfamily: Option<(bool, String)> = None;
    let mut postscript: Option<String> = None;
    let mut all_terms = vec![stem.to_lowercase(), ext.to_lowercase()];

    for i in 0..count {
        let pos = 6 + i * 12;
        if pos + 12 > table.len() {
            break;
        }
        let platform_id = u16::from_be_bytes([table[pos], table[pos + 1]]);
        let encoding_id = u16::from_be_bytes([table[pos + 2], table[pos + 3]]);
        let lang_id = u16::from_be_bytes([table[pos + 4], table[pos + 5]]);
        let name_id = u16::from_be_bytes([table[pos + 6], table[pos + 7]]);
        let len = u16::from_be_bytes([table[pos + 8], table[pos + 9]]) as usize;
        let off = u16::from_be_bytes([table[pos + 10], table[pos + 11]]) as usize;
        if len == 0 || len > 512 {
            continue;
        }
        let Some(start) = str_base.checked_add(off) else { continue };
        let Some(end) = start.checked_add(len) else { continue };
        if end > table.len() {
            continue;
        }
        if !matches!(name_id, 1 | 2 | 4 | 6 | 16 | 17) {
            continue;
        }
        let Some(val) = decode_name_bytes(platform_id, encoding_id, &table[start..end]) else { continue };
        all_terms.push(val.to_lowercase());

        match name_id {
            1 | 16 => {
                let typo = name_id == 16;
                if platform_id == 3 {
                    if let Some(rank) = cjk_lang_rank(lang_id) {
                        let replace = match &cjk_family {
                            None => true,
                            Some((r, t, _)) => (rank, typo) > (*r, *t),
                        };
                        if replace {
                            cjk_family = Some((rank, typo, val));
                        }
                        continue;
                    }
                }
                if platform_id == 0 || lang_id == 0x0409 || platform_id == 1 {
                    let replace = match &en_family {
                        None => true,
                        Some((t, _)) => typo && !*t,
                    };
                    if replace {
                        en_family = Some((typo, val));
                    }
                }
            }
            2 | 17 => {
                let typo = name_id == 17;
                if platform_id == 0 || lang_id == 0x0409 || platform_id == 1 {
                    let replace = match &subfamily {
                        None => true,
                        Some((t, _)) => typo && !*t,
                    };
                    if replace {
                        subfamily = Some((typo, val));
                    }
                }
            }
            6 if postscript.is_none() || lang_id == 0x0409 => {
                postscript = Some(val);
            }
            _ => {}
        }
    }

    let cjk = cjk_family.map(|(_, _, s)| s);
    let en = en_family.map(|(_, s)| s);
    let style = subfamily.map(|(_, s)| s).filter(|s| {
        !matches!(
            s.to_ascii_lowercase().as_str(),
            "regular" | "normal" | "roman" | "book" | "standard" | "標準" | "常规"
        )
    });

    let primary_family = cjk.clone().or_else(|| en.clone()).unwrap_or_else(|| stem.to_string());
    let mut display = match (&cjk, &en) {
        (Some(c), Some(e)) if !c.eq_ignore_ascii_case(e) => format!("{c} · {e}"),
        (Some(c), _) => c.clone(),
        (None, Some(e)) => e.clone(),
        (None, None) => stem.to_string(),
    };
    if let Some(st) = &style {
        if !display.to_lowercase().contains(&st.to_lowercase()) {
            display.push(' ');
            display.push_str(st);
        }
    }
    let ps = postscript.unwrap_or_else(|| stem.to_string());
    all_terms.sort();
    all_terms.dedup();

    SystemFontInfo {
        name: display,
        family: primary_family,
        postscript: ps,
        search_key: all_terms.join(" "),
        path: path.to_path_buf(),
        face_index,
        ext: ext.to_string(),
        size,
    }
}

/// Sample lines, best first: each is used when the font has its characters.
const THUMB_LINES: &[&str] = &["永東國", "Aa Bb", "123"];
const SPECIMEN_LINES: &[&str] = &[
    "天地玄黃 宇宙洪荒 日月盈昃",
    "あいうえお アイウエオ",
    "The quick brown fox jumps over the lazy dog",
    "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
    "abcdefghijklmnopqrstuvwxyz 0123456789",
];
const SPECIMEN_SIZES: &[f32] = &[64.0, 40.0, 26.0, 18.0];

const INK: Rgba<u8> = Rgba([30, 30, 34, 255]);
const PAPER: Rgba<u8> = Rgba([250, 249, 246, 255]);

fn parse(bytes: &[u8]) -> Option<FontRef<'_>> {
    FontRef::try_from_slice_and_index(bytes, 0).ok()
}

fn parse_face(bytes: &[u8], face_index: u32) -> Option<FontRef<'_>> {
    FontRef::try_from_slice_and_index(bytes, face_index).ok()
}

/// Whether the font draws (nearly) every non-space character of `line`.
fn covers(font: &FontRef, line: &str) -> bool {
    let chars: Vec<char> = line.chars().filter(|c| !c.is_whitespace()).collect();
    let have = chars.iter().filter(|c| font.glyph_id(**c).0 != 0).count();
    !chars.is_empty() && have * 10 >= chars.len() * 9
}

/// Draws `line` with its baseline at `y`, from `x`; stops at `max_x`.
fn draw_line(img: &mut RgbaImage, font: &FontRef, px: f32, x: f32, y: f32, max_x: f32, line: &str) {
    draw_line_colored(img, font, px, (x, y), max_x, line, INK);
}

fn draw_line_colored(img: &mut RgbaImage, font: &FontRef, px: f32, (x, y): (f32, f32), max_x: f32, line: &str, ink: Rgba<u8>) {
    let scaled = font.as_scaled(PxScale::from(px));
    let mut caret = x;
    let mut last = None;
    for c in line.chars() {
        let id = scaled.glyph_id(c);
        if let Some(prev) = last {
            caret += scaled.kern(prev, id);
        }
        let advance = scaled.h_advance(id);
        if caret + advance > max_x {
            break;
        }
        let glyph = id.with_scale_and_position(px, ab_glyph::point(caret, y));
        if let Some(outline) = font.outline_glyph(glyph) {
            let b = outline.px_bounds();
            outline.draw(|gx, gy, cover| {
                let (px_x, px_y) = (b.min.x as i64 + gx as i64, b.min.y as i64 + gy as i64);
                if px_x < 0 || px_y < 0 || px_x >= img.width() as i64 || px_y >= img.height() as i64 {
                    return;
                }
                let p = img.get_pixel_mut(px_x as u32, px_y as u32);
                let a = cover.clamp(0.0, 1.0);
                for i in 0..3 {
                    p.0[i] = (p.0[i] as f32 * (1.0 - a) + ink.0[i] as f32 * a).round() as u8;
                }
            });
        }
        caret += advance;
        last = Some(id);
    }
}

#[cfg(test)]
pub fn render_preview_line(bytes: &[u8], text: &str, px: f32, width: u32, dark: bool) -> Option<RgbaImage> {
    render_preview_line_face(bytes, 0, text, px, width, dark)
}

/// Renders a single-line live preview of `text` in `face_index` of `bytes` at `px` size.
/// Falls back to a covered sample line when the font lacks glyphs for `text`.
pub fn render_preview_line_face(bytes: &[u8], face_index: u32, text: &str, px: f32, width: u32, dark: bool) -> Option<RgbaImage> {
    let font = parse_face(bytes, face_index)?;
    let has_any_glyph = !text.trim().is_empty() && text.chars().any(|c| !c.is_whitespace() && font.glyph_id(c).0 != 0);
    let line = if has_any_glyph {
        text
    } else {
        SPECIMEN_LINES.iter().copied().find(|l| covers(&font, l)).unwrap_or("Aa Bb Cc 123")
    };
    let scaled = font.as_scaled(PxScale::from(px));
    let line_h = (scaled.ascent() - scaled.descent() + scaled.line_gap()).max(px);
    let pad = 8.0;
    let height = (line_h + pad * 2.0).ceil().clamp(28.0, 220.0) as u32;
    let bg = if dark { Rgba([34, 34, 38, 255]) } else { PAPER };
    let ink = if dark { Rgba([238, 238, 242, 255]) } else { INK };
    let mut img = RgbaImage::from_pixel(width.max(120), height, bg);
    draw_line_colored(&mut img, &font, px, (pad, pad + scaled.ascent()), width as f32 - pad, line, ink);
    Some(img)
}

/// Lines of the font's own sample text, one per `(text, size)`, on paper.
fn render(font: &FontRef, width: u32, lines: &[(&str, f32)], pad: f32) -> Option<RgbaImage> {
    if lines.is_empty() {
        return None;
    }
    let heights: Vec<f32> = lines
        .iter()
        .map(|(_, px)| {
            let s = font.as_scaled(PxScale::from(*px));
            (s.ascent() - s.descent() + s.line_gap()).max(*px)
        })
        .collect();
    let height = (heights.iter().sum::<f32>() + pad * 2.0).ceil().clamp(1.0, 4096.0) as u32;
    let mut img = RgbaImage::from_pixel(width, height, PAPER);
    let mut top = pad;
    for ((text, px), h) in lines.iter().zip(&heights) {
        let ascent = font.as_scaled(PxScale::from(*px)).ascent();
        draw_line(&mut img, font, *px, pad, top + ascent, width as f32 - pad, text);
        top += h;
    }
    Some(img)
}

/// The thumbnail: the first sample line the font covers, as large as fits,
/// with the next one smaller under it.
pub fn thumbnail(bytes: &[u8], side: u32) -> Option<RgbaImage> {
    let font = parse(bytes)?;
    let mut lines = THUMB_LINES.iter().filter(|l| covers(&font, l));
    let first = lines.next()?;
    let mut rows = vec![(*first, side as f32 * 0.28)];
    if let Some(second) = lines.next() {
        rows.push((*second, side as f32 * 0.16));
    }
    render(&font, side, &rows, side as f32 * 0.08)
}

/// The viewer's specimen: every sample line the font covers, at a few sizes.
pub fn specimen(bytes: &[u8], width: u32) -> Option<RgbaImage> {
    let font = parse(bytes)?;
    let covered: Vec<&str> = SPECIMEN_LINES.iter().copied().filter(|l| covers(&font, l)).collect();
    let first = *covered.first()?;
    let mut rows: Vec<(&str, f32)> = SPECIMEN_SIZES.iter().map(|px| (first, *px)).collect();
    rows.extend(covered.iter().skip(1).map(|l| (*l, 24.0)));
    render(&font, width, &rows, 32.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A system font to draw with: Windows' Arial, or a Linux one.
    fn some_font_path() -> Option<PathBuf> {
        let windir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        [format!(r"{windir}\Fonts\arial.ttf"), "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into()]
            .into_iter()
            .map(PathBuf::from)
            .find(|p| p.is_file())
    }

    fn some_font() -> Option<Vec<u8>> {
        some_font_path().and_then(|p| std::fs::read(p).ok())
    }

    /// Fonts showed Windows' generic file icon, or nothing, in the grid.
    #[test]
    fn a_font_draws_its_own_sample_text() {
        let Some(bytes) = some_font() else {
            eprintln!("SKIPPED a_font_draws_its_own_sample_text: no system font");
            return;
        };
        let thumb = thumbnail(&bytes, 360).expect("a thumbnail");
        assert_eq!(thumb.width(), 360);
        let inked = thumb.pixels().filter(|p| p.0[0] < 128).count();
        assert!(inked > 500, "the sample text is drawn: {inked} dark pixels");
        let page = specimen(&bytes, 1200).expect("a specimen");
        assert!(page.height() > 200 && page.height() <= 4096);
    }

    #[test]
    fn a_file_that_is_not_a_font_draws_nothing() {
        assert!(thumbnail(b"not a font", 360).is_none());
        assert!(specimen(&[], 1200).is_none());
        assert!(is_font(Path::new("a/B.TTF")) && is_font(Path::new("x.otf")) && !is_font(Path::new("x.woff")));
        assert!(is_any_font_ext("woff2") && is_any_font_ext("TTF") && !is_any_font_ext("png"));
    }

    #[test]
    fn preview_line_renders_for_dark_and_light() {
        let Some(bytes) = some_font() else { return };
        let light = render_preview_line(&bytes, "OrangeLink 123", 32.0, 600, false).expect("light preview");
        let dark = render_preview_line(&bytes, "OrangeLink 123", 32.0, 600, true).expect("dark preview");
        assert_eq!(light.width(), 600);
        assert_eq!(dark.width(), 600);
        assert!(light.pixels().any(|p| p.0[0] < 120));
        assert!(dark.pixels().any(|p| p.0[0] > 180));
    }

    #[test]
    fn scan_fonts_in_dirs_deduplicates_and_filters() {
        let dir = std::env::temp_dir().join(format!("orangelink-fonts-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Alpha.ttf"), b"a").unwrap();
        std::fs::write(dir.join("beta.otf"), b"b").unwrap();
        std::fs::write(dir.join("readme.txt"), b"c").unwrap();
        let found = scan_fonts_in_dirs(&[dir.clone(), dir.clone()]);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "Alpha");
        assert_eq!(found[1].name, "beta");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn opentype_name_table_extracts_real_family_and_postscript_names() {
        let Some(font_path) = some_font_path() else { return };
        let stem = font_path.file_stem().unwrap().to_string_lossy().to_string();
        let size = std::fs::metadata(&font_path).unwrap().len();
        let faces = probe_font_faces(&font_path, &stem, "ttf", size);
        assert!(!faces.is_empty());
        // Real system font should yield a proper capitalized family & PostScript name, not empty.
        assert!(!faces[0].family.is_empty());
        assert!(!faces[0].postscript.is_empty());
        assert!(faces[0].search_key.contains(&stem.to_lowercase()));
    }
}
