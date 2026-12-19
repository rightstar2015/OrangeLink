//! The OrangeLink icon, drawn in code with signed-distance fields and 4×4
//! supersampling: a dark obsidian studio squircle with a warm ambient glow,
//! subtle amber glass rim, and two tilted interlocking stadium links (vibrant
//! citrus-orange and luminous warm pearl-white).
//! Also used by `examples/gen_icon.rs` to write `assets/orangelink.ico`,
//! `assets/icon.png`, and the browser extension icons.

use image::{Rgba, RgbaImage};

const SS: u32 = 4; // supersamples per axis for crisp anti-aliasing

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Signed distance to a rounded box centered at origin with half-extents `(bx, by)` and corner radius `r`.
fn sd_rounded_box(px: f32, py: f32, bx: f32, by: f32, r: f32) -> f32 {
    let qx = px.abs() - (bx - r);
    let qy = py.abs() - (by - r);
    let out = qx.max(0.0).hypot(qy.max(0.0));
    let inside = qx.max(qy).min(0.0);
    out + inside - r
}

/// Signed distance to the centerline of a horizontal stadium (capsule ring) centered at `(cx, 0)`.
fn sd_stadium_ring(u: f32, v: f32, cx: f32, half_len: f32, radius: f32) -> f32 {
    let dx = (u - cx).abs() - half_len;
    let dist_to_seg = dx.max(0.0).hypot(v);
    (dist_to_seg - radius).abs()
}

/// Rotates `(px, py)` so the chain link ascends gracefully from bottom-left to top-right (`/`).
fn to_link_space(px: f32, py: f32) -> (f32, f32) {
    // cos(+35°), sin(+35°)
    const COS: f32 = 0.819_152_06;
    const SIN: f32 = 0.573_576_45;
    (px * COS - py * SIN, px * SIN + py * COS)
}

/// Color of one sample at normalized coordinates (0..1), or None if outside the tile.
fn sample(x: f32, y: f32) -> Option<[f32; 3]> {
    let px = x - 0.5;
    let py = y - 0.5;

    // Squircle-like rounded-square tile with a tiny margin for clean taskbar scaling.
    let tile_sd = sd_rounded_box(px, py, 0.475, 0.475, 0.115);
    if tile_sd > 0.0 {
        return None;
    }

    // Deep obsidian studio background with a soft warm citrus ambient glow behind the center.
    let diag = ((x * 0.55 + y * 0.85) / 1.4).clamp(0.0, 1.0);
    let mut bg = mix3([42.0, 34.0, 29.0], [18.0, 15.0, 13.0], diag);
    let glow_d = (px * 0.95).hypot(py * 1.05);
    let glow = (1.0 - smoothstep(0.0, 0.52, glow_d)).powf(1.8);
    bg = mix3(bg, [242.0, 108.0, 22.0], glow * 0.34);

    // Subtle anodized-amber inner rim highlight (stronger top-left, softer bottom-right).
    if tile_sd > -0.022 {
        let rim = 1.0 - smoothstep(-0.022, -0.002, tile_sd);
        let top_left = (1.0 - (x * 0.6 + y * 0.7)).clamp(0.0, 1.0);
        let rim_col = mix3([120.0, 56.0, 22.0], [255.0, 186.0, 102.0], top_left);
        bg = mix3(bg, rim_col, (1.0 - rim) * lerp(0.20, 0.45, top_left));
    }

    // Link geometry in tilted (-35°) coordinates.
    let (half_len, radius, half_w, gap) = (0.095, 0.112, 0.044, 0.026);
    let (u, v) = to_link_space(px, py);
    let d1 = sd_stadium_ring(u, v, -0.112, half_len, radius); // Lower-left: Vibrant Citrus Orange
    let d2 = sd_stadium_ring(u, v, 0.112, half_len, radius);  // Upper-right: Warm Pearl White

    // Soft drop shadow cast by both links onto the dark studio tile.
    let (su, sv) = to_link_space(px, py - 0.026);
    let sd1 = sd_stadium_ring(su, sv, -0.112, half_len, radius) - half_w;
    let sd2 = sd_stadium_ring(su, sv, 0.112, half_len, radius) - half_w;
    let shadow_d = sd1.min(sd2);
    if shadow_d < 0.055 {
        let sh = 1.0 - smoothstep(-0.01, 0.055, shadow_d);
        bg = mix3(bg, [4.0, 3.0, 2.0], sh * 0.62);
    }

    // Vibrant citrus-orange link shading (luminous golden-orange top -> rich tangerine bottom).
    let orange_t = ((y - 0.25) / 0.58).clamp(0.0, 1.0);
    let mut orange = mix3([255.0, 194.0, 68.0], [234.0, 72.0, 12.0], orange_t);
    let bevel1 = (1.0 - (d1 / half_w).clamp(0.0, 1.0)).powf(1.6);
    orange = mix3(orange, [255.0, 232.0, 170.0], bevel1 * 0.22);

    // Warm pearl-white link shading (crisp ivory top -> soft warm peach-white bottom).
    let pearl_t = ((y - 0.18) / 0.60).clamp(0.0, 1.0);
    let mut pearl = mix3([255.0, 253.0, 250.0], [246.0, 226.0, 206.0], pearl_t);
    let bevel2 = (1.0 - (d2 / half_w).clamp(0.0, 1.0)).powf(1.6);
    pearl = mix3(pearl, [255.0, 255.0, 255.0], bevel2 * 0.35);

    let in1 = d1 < half_w;
    let in2 = d2 < half_w;
    let halo1 = d1 < half_w + gap;
    let halo2 = d2 < half_w + gap;

    // Interlocking weave:
    // At the top crossing (v < 0), pearl-white passes OVER orange.
    // At the bottom crossing (v >= 0), orange passes OVER pearl-white.
    let pearl_on_top = v < 0.0;
    let c = if pearl_on_top {
        if in2 {
            pearl
        } else if in1 && !halo2 {
            // Subtle ambient occlusion near the crossing where pearl passes over orange.
            let ao = 1.0 - smoothstep(half_w + gap, half_w + gap + 0.045, d2);
            mix3(orange, [90.0, 24.0, 4.0], ao * 0.42)
        } else {
            bg
        }
    } else if in1 {
        orange
    } else if in2 && !halo1 {
        let ao = 1.0 - smoothstep(half_w + gap, half_w + gap + 0.045, d1);
        mix3(pearl, [120.0, 86.0, 62.0], ao * 0.38)
    } else {
        bg
    };

    Some(c)
}

pub fn render(size: u32) -> RgbaImage {
    let mut img = RgbaImage::new(size, size);
    let n = (SS * SS) as f32;
    for py in 0..size {
        for px in 0..size {
            let (mut acc, mut cover) = ([0.0f32; 3], 0.0f32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = (px as f32 + (sx as f32 + 0.5) / SS as f32) / size as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / SS as f32) / size as f32;
                    if let Some(c) = sample(x, y) {
                        for i in 0..3 {
                            acc[i] += c[i];
                        }
                        cover += 1.0;
                    }
                }
            }
            if cover > 0.0 {
                let a = cover / n;
                img.put_pixel(
                    px,
                    py,
                    Rgba([(acc[0] / cover) as u8, (acc[1] / cover) as u8, (acc[2] / cover) as u8, (a * 255.0).round() as u8]),
                );
            }
        }
    }
    img
}
