use crate::model::PaletteColor;
use eframe::egui::ColorImage;
use image::{imageops::FilterType, DynamicImage};
use std::{collections::HashMap, path::Path};

pub const SUPPORTED_EXTS: &[&str] = &[
    "png", "apng", "jpg", "jpeg", "jfif", "gif", "webp", "bmp", "tif", "tiff", "ico",
];
pub const THUMB_SIDE: u32 = 360;
/// Full-size previews are downscaled to this so they fit any GPU texture limit.
pub const MAX_VIEW_SIDE: u32 = 4096;

/// FNV-1a; stable across builds, good enough for duplicate detection.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Content fingerprint for duplicate detection. Small files are hashed whole;
/// big ones (videos) only by size + first and last MiB, so imports stay fast.
pub fn quick_hash(path: &Path) -> std::io::Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    const CHUNK: u64 = 1 << 20;
    let mut f = std::fs::File::open(path)?;
    let size = f.metadata()?.len();
    if size <= 4 * CHUNK {
        let mut buf = Vec::with_capacity(size as usize);
        f.read_to_end(&mut buf)?;
        return Ok(format!("{:016x}", fnv1a(&buf)));
    }
    let mut buf = vec![0u8; (2 * CHUNK) as usize];
    f.read_exact(&mut buf[..CHUNK as usize])?;
    f.seek(SeekFrom::End(-(CHUNK as i64)))?;
    f.read_exact(&mut buf[CHUNK as usize..])?;
    buf.extend_from_slice(&size.to_le_bytes());
    Ok(format!("p{:016x}", fnv1a(&buf)))
}

/// A `quick_hash` taken from only the start and end of a large file: two files
/// with the same one may still differ in the middle.
pub fn is_partial_hash(hash: &str) -> bool {
    hash.starts_with('p')
}

/// Whether two files hold exactly the same bytes, compared 1 MiB at a time.
pub fn same_contents(a: &Path, b: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    fn fill(f: &mut std::fs::File, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut n = 0;
        while n < buf.len() {
            match f.read(&mut buf[n..])? {
                0 => break,
                k => n += k,
            }
        }
        Ok(n)
    }
    let (mut fa, mut fb) = (std::fs::File::open(a)?, std::fs::File::open(b)?);
    if fa.metadata()?.len() != fb.metadata()?.len() {
        return Ok(false);
    }
    let (mut ba, mut bb) = (vec![0u8; 1 << 20], vec![0u8; 1 << 20]);
    loop {
        let (n, m) = (fill(&mut fa, &mut ba)?, fill(&mut fb, &mut bb)?);
        if n != m || ba[..n] != bb[..m] {
            return Ok(false);
        }
        if n == 0 {
            return Ok(true);
        }
    }
}

/// Decodes by sniffing content, so files with a wrong extension still load.
pub fn decode_file(path: &Path) -> anyhow::Result<DynamicImage> {
    let bytes = std::fs::read(path)?;
    Ok(image::load_from_memory(&bytes)?)
}

/// For animated GIFs, the frame with the most detail (luminance spread), since
/// many start on a blank or white frame. Other formats: None.
pub fn representative_gif_frame(path: &Path) -> Option<DynamicImage> {
    use image::AnimationDecoder;
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif")) {
        return None;
    }
    let file = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    let decoder = image::codecs::gif::GifDecoder::new(file).ok()?;
    let mut best: Option<(f32, DynamicImage)> = None;
    for frame in decoder.into_frames().take(120) {
        let Ok(frame) = frame else { break };
        let img = DynamicImage::ImageRgba8(frame.into_buffer());
        let small = img.thumbnail(48, 48).to_luma_alpha8();
        let lum: Vec<f32> = small.pixels().map(|p| if p.0[1] < 128 { 255.0 } else { p.0[0] as f32 }).collect();
        let mean = lum.iter().sum::<f32>() / lum.len().max(1) as f32;
        let spread = lum.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / lum.len().max(1) as f32;
        if best.as_ref().is_none_or(|(s, _)| spread > *s) {
            best = Some((spread, img));
        }
    }
    best.map(|(_, img)| img)
}

/// 64-bit difference hash of an image file: similar pictures differ in few bits.
pub fn dhash(path: &Path) -> Option<u64> {
    let small = decode_file(path).ok()?.resize_exact(9, 8, FilterType::Triangle).to_luma8();
    let mut h = 0u64;
    for y in 0..8 {
        for x in 0..8 {
            h = (h << 1) | (small.get_pixel(x, y).0[0] < small.get_pixel(x + 1, y).0[0]) as u64;
        }
    }
    Some(h)
}

pub fn make_thumbnail(img: &DynamicImage) -> DynamicImage {
    if img.width() <= THUMB_SIDE && img.height() <= THUMB_SIDE {
        img.clone()
    } else {
        img.thumbnail(THUMB_SIDE, THUMB_SIDE)
    }
}

/// Opaque thumbnails are stored as JPEG (several times smaller); ones with
/// transparency stay PNG. The file name stays the same: decoding sniffs content.
///
/// Written to a temporary file that replaces the thumbnail only once complete:
/// a full disk or a crash leaves the old thumbnail, never half a new one, and a
/// similarity search reading it meanwhile sees a whole file.
pub fn save_thumbnail(img: &DynamicImage, path: &Path) -> anyhow::Result<()> {
    use std::io::Write;
    let thumb = make_thumbnail(img);
    let rgba = thumb.to_rgba8();
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let tmp = path.with_file_name(format!("{name}.{}.tmp", crate::model::new_id()));
    let written = (|| -> anyhow::Result<()> {
        let mut file = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        if rgba.pixels().all(|p| p.0[3] == 255) {
            let rgb = DynamicImage::ImageRgba8(rgba).to_rgb8();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 85).encode_image(&rgb)?;
        } else {
            rgba.write_to(&mut file, image::ImageFormat::Png)?;
        }
        // Dropping a BufWriter would hide an error writing its last bytes.
        file.flush()?;
        // Closed before the rename: Windows won't rename a file that is open.
        drop(file);
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

pub fn fit_for_view(img: DynamicImage) -> DynamicImage {
    if img.width().max(img.height()) > MAX_VIEW_SIDE {
        img.resize(MAX_VIEW_SIDE, MAX_VIEW_SIDE, FilterType::Triangle)
    } else {
        img
    }
}

pub fn to_color_image(img: &DynamicImage) -> ColorImage {
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())
}

/// Perceptual-ish RGB distance ("redmean"), roughly 0..765.
pub fn color_distance(a: [u8; 3], b: [u8; 3]) -> f32 {
    let rm = (a[0] as f32 + b[0] as f32) / 2.0;
    let dr = a[0] as f32 - b[0] as f32;
    let dg = a[1] as f32 - b[1] as f32;
    let db = a[2] as f32 - b[2] as f32;
    (((512.0 + rm) * dr * dr) / 256.0 + 4.0 * dg * dg + ((767.0 - rm) * db * db) / 256.0).sqrt()
}

/// Dominant colors: bucket pixels of a small copy into a 16x16x16 grid, then merge
/// buckets that are visually close.
pub fn extract_palette(img: &DynamicImage) -> Vec<PaletteColor> {
    let small = img.thumbnail(64, 64).to_rgba8();
    let mut buckets: HashMap<u16, [u64; 4]> = HashMap::new();
    let mut total = 0u64;
    for p in small.pixels() {
        let [r, g, b, a] = p.0;
        if a < 128 {
            continue;
        }
        let key = (((r >> 4) as u16) << 8) | (((g >> 4) as u16) << 4) | ((b >> 4) as u16);
        let e = buckets.entry(key).or_insert([0; 4]);
        e[0] += r as u64;
        e[1] += g as u64;
        e[2] += b as u64;
        e[3] += 1;
        total += 1;
    }
    if total == 0 {
        return Vec::new();
    }

    let mut sorted: Vec<[u64; 4]> = buckets.into_values().collect();
    sorted.sort_by(|a, b| b[3].cmp(&a[3]));

    let mut merged: Vec<([u8; 3], u64)> = Vec::new();
    for s in sorted {
        let c = [
            (s[0] / s[3]) as u8,
            (s[1] / s[3]) as u8,
            (s[2] / s[3]) as u8,
        ];
        if let Some(near) = merged.iter_mut().find(|(m, _)| color_distance(*m, c) < 80.0) {
            near.1 += s[3];
        } else if merged.len() < 6 {
            merged.push((c, s[3]));
        }
    }
    merged.sort_by_key(|m| std::cmp::Reverse(m.1));
    merged
        .into_iter()
        .map(|(rgb, n)| PaletteColor { rgb, ratio: n as f32 / total as f32 })
        .filter(|p| p.ratio >= 0.01)
        .collect()
}

/// Parsed Adobe `.cube` 1D or 3D color LUT.
#[derive(Clone, Debug)]
pub struct CubeLut {
    pub title: Option<String>,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    kind: CubeLutKind,
}

#[derive(Clone, Debug)]
enum CubeLutKind {
    Lut1D { size: usize, data: Vec<[f32; 3]> },
    Lut3D { size: usize, data: Vec<[f32; 3]> },
}

/// Parses an Adobe `.cube` LUT file (supports `TITLE`, `DOMAIN_MIN`, `DOMAIN_MAX`,
/// `LUT_1D_SIZE`, and `LUT_3D_SIZE`).
pub fn parse_cube_lut(text: &str) -> Option<CubeLut> {
    let mut title = None;
    let mut domain_min = [0.0_f32; 3];
    let mut domain_max = [1.0_f32; 3];
    let mut size_1d: Option<usize> = None;
    let mut size_3d: Option<usize> = None;
    let mut data: Vec<[f32; 3]> = Vec::new();

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("TITLE") {
            let cleaned: String = rest
                .trim()
                .trim_matches('"')
                .chars()
                .filter(|c| !c.is_control())
                .take(120)
                .collect();
            let t = cleaned.trim();
            if !t.is_empty() {
                title = Some(t.to_string());
            }
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(head) = parts.next() else { continue };
        match head {
            "DOMAIN_MIN" => {
                let (Some(r), Some(g), Some(b)) = (
                    parts.next().and_then(|v| v.parse::<f32>().ok()),
                    parts.next().and_then(|v| v.parse::<f32>().ok()),
                    parts.next().and_then(|v| v.parse::<f32>().ok()),
                ) else {
                    return None;
                };
                if !(r.is_finite() && g.is_finite() && b.is_finite()) {
                    return None;
                }
                domain_min = [r, g, b];
            }
            "DOMAIN_MAX" => {
                let (Some(r), Some(g), Some(b)) = (
                    parts.next().and_then(|v| v.parse::<f32>().ok()),
                    parts.next().and_then(|v| v.parse::<f32>().ok()),
                    parts.next().and_then(|v| v.parse::<f32>().ok()),
                ) else {
                    return None;
                };
                if !(r.is_finite() && g.is_finite() && b.is_finite()) {
                    return None;
                }
                domain_max = [r, g, b];
            }
            "LUT_1D_SIZE" => {
                if let Some(n) = parts.next().and_then(|v| v.parse::<usize>().ok()).filter(|n| (2..=65536).contains(n)) {
                    size_1d = Some(n);
                }
            }
            "LUT_3D_SIZE" => {
                if let Some(n) = parts.next().and_then(|v| v.parse::<usize>().ok()).filter(|n| (2..=129).contains(n)) {
                    size_3d = Some(n);
                }
            }
            _ => {
                if let Ok(r) = head.parse::<f32>() {
                    let (Some(g), Some(b)) = (
                        parts.next().and_then(|v| v.parse::<f32>().ok()),
                        parts.next().and_then(|v| v.parse::<f32>().ok()),
                    ) else {
                        return None;
                    };
                    if !(r.is_finite() && g.is_finite() && b.is_finite()) {
                        return None;
                    }
                    data.push([r, g, b]);
                }
            }
        }
    }

    if let Some(n) = size_3d {
        let expected = n.checked_mul(n)?.checked_mul(n)?;
        if data.len() == expected {
            return Some(CubeLut {
                title,
                domain_min,
                domain_max,
                kind: CubeLutKind::Lut3D { size: n, data },
            });
        }
    }
    if let Some(n) = size_1d {
        if data.len() == n {
            return Some(CubeLut {
                title,
                domain_min,
                domain_max,
                kind: CubeLutKind::Lut1D { size: n, data },
            });
        }
    }
    None
}

impl CubeLut {
    /// Human-readable summary showing the LUT title (when present) and dimension.
    pub fn summary(&self) -> String {
        let dim = match &self.kind {
            CubeLutKind::Lut3D { size, .. } => format!("{size}³ 3D LUT"),
            CubeLutKind::Lut1D { size, .. } => format!("{size} 1D LUT"),
        };
        match self.title.as_deref().filter(|t| !t.is_empty()) {
            Some(t) => format!("{t} · {dim}"),
            None => dim,
        }
    }

    /// Applies the LUT to an `[r, g, b]` triple in `0.0..=1.0` using linear (1D)
    /// or trilinear (3D) interpolation.
    pub fn apply(&self, rgb: [f32; 3]) -> [f32; 3] {
        let norm = |c: f32, i: usize| {
            let span = self.domain_max[i] - self.domain_min[i];
            if span.abs() < 1e-6 {
                0.0
            } else {
                ((c - self.domain_min[i]) / span).clamp(0.0, 1.0)
            }
        };
        let (r, g, b) = (norm(rgb[0], 0), norm(rgb[1], 1), norm(rgb[2], 2));
        match &self.kind {
            CubeLutKind::Lut1D { size, data } => {
                let max_i = (*size - 1) as f32;
                let sample = |v: f32, ch: usize| {
                    let pos = v * max_i;
                    let i0 = (pos.floor() as usize).min(*size - 1);
                    let i1 = (i0 + 1).min(*size - 1);
                    let f = pos - i0 as f32;
                    data[i0][ch] * (1.0 - f) + data[i1][ch] * f
                };
                [sample(r, 0).clamp(0.0, 1.0), sample(g, 1).clamp(0.0, 1.0), sample(b, 2).clamp(0.0, 1.0)]
            }
            CubeLutKind::Lut3D { size, data } => {
                let n = *size;
                let max_i = (n - 1) as f32;
                let (rf, gf, bf) = (r * max_i, g * max_i, b * max_i);
                let (r0, g0, b0) = ((rf.floor() as usize).min(n - 1), (gf.floor() as usize).min(n - 1), (bf.floor() as usize).min(n - 1));
                let (r1, g1, b1) = ((r0 + 1).min(n - 1), (g0 + 1).min(n - 1), (b0 + 1).min(n - 1));
                let (dr, dg, db) = (rf - r0 as f32, gf - g0 as f32, bf - b0 as f32);
                let at = |ri: usize, gi: usize, bi: usize| data[ri + gi * n + bi * n * n];
                let lerp = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
                let c00 = lerp(at(r0, g0, b0), at(r1, g0, b0), dr);
                let c10 = lerp(at(r0, g1, b0), at(r1, g1, b0), dr);
                let c01 = lerp(at(r0, g0, b1), at(r1, g0, b1), dr);
                let c11 = lerp(at(r0, g1, b1), at(r1, g1, b1), dr);
                let c0 = lerp(c00, c10, dg);
                let c1 = lerp(c01, c11, dg);
                let out = lerp(c0, c1, db);
                [out[0].clamp(0.0, 1.0), out[1].clamp(0.0, 1.0), out[2].clamp(0.0, 1.0)]
            }
        }
    }
}

/// Applies a parsed `.cube` LUT to every pixel of an RGBA image, preserving alpha.
pub fn apply_cube_lut_to_rgba(img: &image::RgbaImage, lut: &CubeLut) -> image::RgbaImage {
    let (w, h) = img.dimensions();
    let mut out = image::RgbaImage::new(w, h);
    for (dst, src) in out.pixels_mut().zip(img.pixels()) {
        let mapped = lut.apply([src[0] as f32 / 255.0, src[1] as f32 / 255.0, src[2] as f32 / 255.0]);
        *dst = image::Rgba([
            (mapped[0].clamp(0.0, 1.0) * 255.0).round() as u8,
            (mapped[1].clamp(0.0, 1.0) * 255.0).round() as u8,
            (mapped[2].clamp(0.0, 1.0) * 255.0).round() as u8,
            src[3],
        ]);
    }
    out
}

/// Decodes an image (capped at `max_side`) and applies a `.cube` LUT non-destructively.
pub fn render_image_with_cube_lut(image_path: &Path, lut_path: &Path, max_side: u32) -> Option<image::RgbaImage> {
    if std::fs::metadata(lut_path).ok()?.len() > 32 << 20 {
        return None;
    }
    let text = std::fs::read_to_string(lut_path).ok()?;
    let lut = parse_cube_lut(&text)?;
    let decoded = decode_file(image_path).ok()?;
    let resized = if max_side > 0 && (decoded.width() > max_side || decoded.height() > max_side) {
        decoded.thumbnail(max_side, max_side)
    } else {
        decoded
    };
    Some(apply_cube_lut_to_rgba(&resized.to_rgba8(), &lut))
}

/// Renders a Before (left) / After (right) color-grading preview card for a `.cube` LUT,
/// with sky/skin/foliage/warm-sunset gradients above and 8 ColorChecker swatches below.
pub fn render_cube_lut_specimen(path: &Path, width: u32, height: u32) -> Option<image::RgbaImage> {
    render_cube_lut_specimen_with_summary(path, width, height).map(|(img, _)| img)
}

/// Like [`render_cube_lut_specimen`], also returning the parsed LUT summary (title and dimension).
pub fn render_cube_lut_specimen_with_summary(path: &Path, width: u32, height: u32) -> Option<(image::RgbaImage, String)> {
    if std::fs::metadata(path).ok()?.len() > 32 << 20 {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let lut = parse_cube_lut(&text)?;
    let summary = lut.summary();
    let (w, h) = (width.max(64), height.max(48));
    let mut img = image::RgbaImage::new(w, h);
    let split_x = w / 2;
    let swatch_y = (h * 72) / 100;

    let swatches: [[f32; 3]; 8] = [
        [0.82, 0.22, 0.20], // red
        [0.92, 0.50, 0.16], // warm orange
        [0.95, 0.82, 0.22], // yellow
        [0.24, 0.66, 0.34], // foliage green
        [0.20, 0.72, 0.82], // sky cyan
        [0.22, 0.38, 0.78], // deep blue
        [0.72, 0.32, 0.68], // magenta
        [0.58, 0.58, 0.58], // neutral gray
    ];

    let to_u8 = |c: [f32; 3]| {
        image::Rgba([
            (c[0].clamp(0.0, 1.0) * 255.0).round() as u8,
            (c[1].clamp(0.0, 1.0) * 255.0).round() as u8,
            (c[2].clamp(0.0, 1.0) * 255.0).round() as u8,
            255,
        ])
    };
    let lerp3 = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];

    for y in 0..h {
        if y < swatch_y {
            let v = y as f32 / swatch_y.max(1) as f32;
            for x in 0..w {
                if x == split_x || x + 1 == split_x {
                    img.put_pixel(x, y, image::Rgba([245, 245, 245, 255]));
                    continue;
                }
                let is_after = x > split_x;
                let u = if is_after {
                    (x - split_x) as f32 / (w - split_x).max(1) as f32
                } else {
                    x as f32 / split_x.max(1) as f32
                };
                // Symmetrical test chart: sky blue -> sunset orange (top), skin ramp (mid), foliage -> shadow teal (bottom).
                let base = if v < 0.34 {
                    let t = v / 0.34;
                    let sky = lerp3([0.14, 0.42, 0.84], [0.56, 0.78, 0.96], t);
                    let warm = lerp3([0.96, 0.46, 0.16], [0.98, 0.78, 0.44], t);
                    lerp3(sky, warm, u)
                } else if v < 0.67 {
                    let t = (v - 0.34) / 0.33;
                    let dark_skin = [0.44, 0.27, 0.20];
                    let mid_skin = [0.78, 0.56, 0.44];
                    let light_skin = [0.95, 0.82, 0.72];
                    let skin = if u < 0.5 { lerp3(dark_skin, mid_skin, u * 2.0) } else { lerp3(mid_skin, light_skin, (u - 0.5) * 2.0) };
                    lerp3(skin, [skin[0] * 0.88, skin[1] * 0.92, skin[2] * 0.96], t)
                } else {
                    let t = (v - 0.67) / 0.33;
                    let foliage = lerp3([0.16, 0.52, 0.24], [0.46, 0.74, 0.32], u);
                    let shadow = lerp3([0.07, 0.14, 0.18], [0.22, 0.36, 0.38], u);
                    lerp3(foliage, shadow, t)
                };
                let rgb = if is_after { lut.apply(base) } else { base };
                img.put_pixel(x, y, to_u8(rgb));
            }
        } else {
            let after_row = y >= swatch_y + (h - swatch_y) / 2;
            for x in 0..w {
                if y == swatch_y || y == swatch_y + 1 {
                    img.put_pixel(x, y, image::Rgba([28, 28, 32, 255]));
                    continue;
                }
                let idx = ((x as usize * swatches.len()) / w as usize).min(swatches.len() - 1);
                let base = swatches[idx];
                let rgb = if after_row { lut.apply(base) } else { base };
                img.put_pixel(x, y, to_u8(rgb));
            }
        }
    }
    Some((img, summary))
}

/// Reads the first 8 KiB of an `.svg` file to extract its intrinsic `(width, height)`
/// from explicit `width`/`height` attributes or `viewBox="minx miny w h"`.
pub fn probe_svg_dimensions(path: &Path) -> Option<(u32, u32)> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; 8192];
    let n = f.read(&mut buf).ok()?;
    let head = String::from_utf8_lossy(&buf[..n]);
    parse_svg_dimensions(&head)
}

fn parse_svg_dimensions(xml: &str) -> Option<(u32, u32)> {
    let lower = xml.to_ascii_lowercase();
    let start = lower.find("<svg")?;
    let end = lower[start..].find('>')? + start;
    let tag = &xml[start..=end];

    let attr = |name: &str| -> Option<String> {
        let lower_tag = tag.to_ascii_lowercase();
        let needle = format!("{name}=");
        let mut offset = 0;
        while let Some(pos) = lower_tag[offset..].find(&needle) {
            let abs = offset + pos;
            let before_ok = abs == 0 || !lower_tag.as_bytes()[abs - 1].is_ascii_alphanumeric();
            offset = abs + needle.len();
            if !before_ok {
                continue;
            }
            let rest = tag[offset..].trim_start();
            let quote = rest.chars().next()?;
            if quote == '"' || quote == '\'' {
                let inner = &rest[1..];
                let close = inner.find(quote)?;
                return Some(inner[..close].trim().to_string());
            }
        }
        None
    };

    let parse_len = |s: &str| -> Option<u32> {
        let s = s.trim();
        if s.ends_with('%') {
            return None;
        }
        let num_str: String = s.chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
        let v: f64 = num_str.parse().ok()?;
        (1.0..=100_000.0).contains(&v).then(|| v.round() as u32)
    };

    if let (Some(w), Some(h)) = (attr("width").and_then(|v| parse_len(&v)), attr("height").and_then(|v| parse_len(&v))) {
        return Some((w, h));
    }
    if let Some(vb) = attr("viewbox") {
        let nums: Vec<f64> = vb
            .split(|c: char| c.is_ascii_whitespace() || c == ',')
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse::<f64>().ok())
            .collect();
        if nums.len() == 4 && nums[2] >= 1.0 && nums[3] >= 1.0 && nums[2] <= 100_000.0 && nums[3] <= 100_000.0 {
            return Some((nums[2].round() as u32, nums[3].round() as u32));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thumbnail_is_replaced_whole_and_leaves_no_temp_file() {
        let dir = std::env::temp_dir().join(format!("orangelink-thumbsave-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("_thumbnail.png");
        save_thumbnail(&DynamicImage::ImageRgb8(image::RgbImage::from_pixel(8, 8, image::Rgb([255, 0, 0]))), &path).unwrap();
        // Replaced while it exists (as when a thumbnail is rebuilt), with transparency this time.
        save_thumbnail(&DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(8, 8, image::Rgba([0, 0, 255, 128]))), &path).unwrap();
        assert_eq!(image::open(&path).unwrap().to_rgba8().get_pixel(0, 0).0, [0, 0, 255, 128]);
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names, vec![std::ffi::OsString::from("_thumbnail.png")]);
        let _ = std::fs::remove_dir_all(&dir);
    }
    use image::{codecs::gif::GifEncoder, Delay, Frame, Rgba, RgbaImage};

    #[test]
    fn gif_thumbnail_skips_blank_first_frame() {
        let path = std::env::temp_dir().join(format!("orangelink-{}.gif", crate::model::new_id()));
        {
            let mut enc = GifEncoder::new(std::fs::File::create(&path).unwrap());
            let blank = RgbaImage::from_pixel(32, 32, Rgba([255, 255, 255, 255]));
            let mut busy = RgbaImage::from_pixel(32, 32, Rgba([255, 255, 255, 255]));
            for (x, y, p) in busy.enumerate_pixels_mut() {
                if (x / 4 + y / 4) % 2 == 0 {
                    *p = Rgba([20, 20, 200, 255]);
                }
            }
            let d = Delay::from_numer_denom_ms(100, 1);
            enc.encode_frames([Frame::from_parts(blank, 0, 0, d), Frame::from_parts(busy, 0, 0, d)]).unwrap();
        }
        let frame = representative_gif_frame(&path).unwrap().to_rgba8();
        assert!(frame.pixels().any(|p| p.0[2] > 150 && p.0[0] < 100), "picked the frame with content");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn cube_lut_3d_trilinear_interpolation_and_before_after_specimen() {
        // 2x2x2 inverting 3D LUT (every corner (r,g,b) -> (1-r, 1-g, 1-b)).
        let cube = "\
TITLE \"Invert Test\"
LUT_3D_SIZE 2
0.9 0.9 0.9
0.1 0.9 0.9
0.9 0.1 0.9
0.1 0.1 0.9
0.9 0.9 0.1
0.1 0.9 0.1
0.9 0.1 0.1
0.1 0.1 0.1
";
        let lut = parse_cube_lut(cube).expect("valid 2x2x2 LUT");
        assert_eq!(lut.title.as_deref(), Some("Invert Test"));
        let mid = lut.apply([0.5, 0.5, 0.5]);
        assert!((mid[0] - 0.5).abs() < 1e-4 && (mid[1] - 0.5).abs() < 1e-4 && (mid[2] - 0.5).abs() < 1e-4);
        let red = lut.apply([1.0, 0.0, 0.0]);
        assert!((red[0] - 0.1).abs() < 1e-4 && (red[1] - 0.9).abs() < 1e-4 && (red[2] - 0.9).abs() < 1e-4);

        let path = std::env::temp_dir().join(format!("orangelink-{}.cube", crate::model::new_id()));
        std::fs::write(&path, cube).unwrap();
        let img = render_cube_lut_specimen(&path, 240, 150).expect("renders specimen");
        assert_eq!((img.width(), img.height()), (240, 150));
        // Left half (before) and right half (after) must differ noticeably.
        let left = img.get_pixel(30, 20).0;
        let right = img.get_pixel(150, 20).0;
        let diff: u32 = left[0].abs_diff(right[0]) as u32 + left[1].abs_diff(right[1]) as u32 + left[2].abs_diff(right[2]) as u32;
        assert!(diff > 100, "before={left:?} after={right:?} diff={diff}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn cube_lut_rejects_nan_and_infinity_and_formats_summary() {
        let base_body = "\
0.0 0.0 0.0
1.0 0.0 0.0
0.0 1.0 0.0
1.0 1.0 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 1.0 1.0
1.0 1.0 1.0
";
        assert!(parse_cube_lut(&format!("LUT_3D_SIZE 2\nDOMAIN_MIN NaN 0 0\n{base_body}")).is_none());
        assert!(parse_cube_lut(&format!("LUT_3D_SIZE 2\nDOMAIN_MAX 1 inf 1\n{base_body}")).is_none());
        assert!(parse_cube_lut(&format!("LUT_3D_SIZE 2\nDOMAIN_MIN -inf 0 0\n{base_body}")).is_none());
        let bad_entry = base_body.replacen("0.0 0.0 0.0", "NaN 0.0 0.0", 1);
        assert!(parse_cube_lut(&format!("LUT_3D_SIZE 2\n{bad_entry}")).is_none());
        let inf_entry = base_body.replacen("1.0 1.0 1.0", "1.0 inf 1.0", 1);
        assert!(parse_cube_lut(&format!("LUT_3D_SIZE 2\n{inf_entry}")).is_none());

        let with_ctrl = format!("TITLE \"Cinema\u{0007} Grade\"\nLUT_3D_SIZE 2\n{base_body}");
        let lut = parse_cube_lut(&with_ctrl).expect("valid LUT");
        assert_eq!(lut.title.as_deref(), Some("Cinema Grade"));
        assert_eq!(lut.summary(), "Cinema Grade · 2³ 3D LUT");

        let untitled_1d = "LUT_1D_SIZE 2\n0 0 0\n1 1 1\n";
        assert_eq!(parse_cube_lut(untitled_1d).unwrap().summary(), "2 1D LUT");
    }

    #[test]
    fn probe_svg_dimensions_reads_viewbox_and_explicit_size() {
        assert_eq!(parse_svg_dimensions(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1920 1080"></svg>"#), Some((1920, 1080)));
        assert_eq!(parse_svg_dimensions(r#"<svg width="800px" height="600px" viewBox="0 0 100 100"></svg>"#), Some((800, 600)));
        assert_eq!(parse_svg_dimensions(r#"<svg width="100%" height="100%" viewBox="0, 0, 1080, 1920"></svg>"#), Some((1080, 1920)));
        assert_eq!(parse_svg_dimensions("<html></html>"), None);
    }

    #[test]
    fn apply_cube_lut_to_rgba_preserves_alpha_and_transforms_rgb() {
        let cube = "\
LUT_3D_SIZE 2
0.0 0.0 0.0
0.1 0.9 0.9
0.0 1.0 0.0
1.0 1.0 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 1.0 1.0
1.0 1.0 1.0
";
        let lut = parse_cube_lut(cube).expect("valid LUT");
        let mut img = image::RgbaImage::new(2, 1);
        img.put_pixel(0, 0, image::Rgba([255, 0, 0, 128]));
        img.put_pixel(1, 0, image::Rgba([0, 0, 0, 42]));
        let graded = apply_cube_lut_to_rgba(&img, &lut);
        let p0 = graded.get_pixel(0, 0).0;
        assert_eq!(p0[3], 128, "alpha preserved");
        assert!(p0[0] < 40 && p0[1] > 210 && p0[2] > 210, "red mapped via LUT: {p0:?}");
        assert_eq!(graded.get_pixel(1, 0).0, [0, 0, 0, 42]);

        let tmp = std::env::temp_dir().join(format!("orangelink-lut-img-{}", crate::model::new_id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let img_path = tmp.join("src.png");
        let lut_path = tmp.join("look.cube");
        img.save(&img_path).unwrap();
        std::fs::write(&lut_path, cube).unwrap();
        let rendered = render_image_with_cube_lut(&img_path, &lut_path, 64).expect("rendered");
        assert_eq!(rendered.dimensions(), (2, 1));
        assert_eq!(rendered.get_pixel(0, 0).0[3], 128);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
