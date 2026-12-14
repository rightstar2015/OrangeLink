//! The look in one place: fonts, colours, corners, spacing and type sizes.
//!
//! `apply_theme` is the one entry point. It sets up both themes at once: the
//! Catppuccin palette as the base (Mocha for dark, Latte for light), then
//! OrangeLink's own colours on top. Which of the two is shown follows the
//! dark / light / system setting, and switching calls `apply_theme` again.
//!
//! The drawing code uses the named colours below (`accent()`, `star()`, …) and
//! the constants, never raw RGB values, so a change here changes it everywhere.

use crate::config::{ThemePreset, UiDensity};
use catppuccin_egui::{LATTE, MOCHA};
use eframe::egui::{self, vec2, Color32, FontFamily, FontId, Rounding, Stroke, TextStyle};

/// Design tokens of one theme.
#[derive(Clone, Copy)]
pub(crate) struct Tokens {
    // Background layers, from the deepest to the most raised.
    /// Text fields, thumbnail tiles, tracks: below the panels.
    pub bg_sunken: Color32,
    /// Side panels, windows, menus.
    pub bg_panel: Color32,
    /// Raised cards, note boxes, and studio panels.
    pub bg_elevated: Color32,
    /// Alternate rows and other faint highlights.
    pub bg_faint: Color32,
    /// Buttons and other controls at rest.
    pub bg_control: Color32,
    /// A control under the pointer.
    pub bg_hover: Color32,
    /// A control being pressed.
    pub bg_pressed: Color32,
    /// Behind an image or video in the preview: neutral, in both themes, so it
    /// doesn't tint how the picture looks.
    pub bg_viewer: Color32,
    /// Keycap hints (`I`, `O`, `V`).
    pub kbd_bg: Color32,

    // Text, from the strongest to the faintest.
    pub text: Color32,
    pub text_muted: Color32,

    // Lines.
    /// Separators and panel edges.
    pub separator: Color32,
    /// The edge of a control under the pointer, of windows and popups.
    pub outline: Color32,

    // OrangeLink's own colours, on top of the palette.
    /// The orange: active filters, headings, the selected thumbnail's frame.
    pub accent: Color32,
    /// Soft translucent orange wash for active sidebar rows, filter chips, and toggles.
    pub accent_soft: Color32,
    /// Selected list rows and selected text.
    pub selection_bg: Color32,
    pub selection_fg: Color32,
    pub link: Color32,
    pub star: Color32,
    /// Running, done, found.
    pub good: Color32,
    /// Needs a look: unreadable items, a new version, a missing tool.
    pub warning: Color32,
    /// Failed, or about to destroy something.
    pub danger: Color32,
    /// Section labels in the download window; the in / out marks and the
    /// loudness curve of the player.
    pub info: Color32,

    // Shape language per theme preset.
    pub rounding: f32,
    pub chip_rounding: f32,
    pub window_rounding: f32,
    pub menu_rounding: f32,
}

const fn gray(v: u8) -> Color32 {
    Color32::from_rgb(v, v, v)
}

/// Mocha's layers and contrast steps, in neutral greys: this is a tool for
/// judging pictures, and a blue-violet tint around them (Mocha's background
/// is (30, 30, 46), its text (205, 214, 244)) shifts how their colours look.
/// Each grey matches the lightness of the Mocha colour it replaces.
const DARK: Tokens = Tokens {
    bg_sunken: gray(12),  // Mocha crust (17, 17, 27), a little deeper so thumbnails stand off the panel
    bg_panel: gray(30),   // Mocha base    (30, 30, 46)
    bg_elevated: gray(38),
    bg_faint: gray(36),   // between base and surface 0
    bg_control: gray(50), // Mocha surface0 (49, 50, 68)
    bg_hover: gray(64),   // between surface0 and surface1
    bg_pressed: gray(78), // Mocha surface1 (69, 71, 90), a step lighter
    bg_viewer: gray(16),
    kbd_bg: gray(20),
    text: gray(220),       // Mocha text     (205, 214, 244)
    text_muted: gray(172), // Mocha subtext0 (166, 173, 200)
    separator: gray(46),
    outline: gray(112), // Mocha overlay0 (108, 112, 134)
    accent: Color32::from_rgb(255, 140, 50),
    accent_soft: Color32::from_rgba_premultiplied(42, 23, 8, 42),
    selection_bg: Color32::from_rgb(220, 110, 30),
    selection_fg: Color32::WHITE,
    link: Color32::from_rgb(255, 140, 50),
    star: Color32::from_rgb(255, 196, 0),
    good: Color32::from_rgb(110, 200, 120),
    warning: Color32::from_rgb(250, 180, 60),
    danger: Color32::from_rgb(255, 120, 110),
    info: MOCHA.blue,
    rounding: 5.0,
    chip_rounding: 10.0,
    window_rounding: 8.0,
    menu_rounding: 6.0,
};

/// Latte as it is (its background is already close to neutral), with the
/// deeper brand shades that stay readable on white.
const LIGHT_TOKENS: Tokens = Tokens {
    bg_sunken: LATTE.crust,
    bg_panel: LATTE.base,
    bg_elevated: Color32::WHITE,
    bg_faint: LATTE.mantle,
    bg_control: LATTE.surface0,
    bg_hover: LATTE.surface1,
    bg_pressed: LATTE.surface2,
    bg_viewer: gray(16),
    kbd_bg: LATTE.crust,
    text: LATTE.text,
    text_muted: LATTE.subtext0,
    separator: LATTE.surface0,
    outline: LATTE.overlay0,
    accent: Color32::from_rgb(196, 92, 0),
    accent_soft: Color32::from_rgba_premultiplied(25, 12, 0, 32),
    selection_bg: Color32::from_rgb(184, 83, 0),
    selection_fg: Color32::WHITE,
    link: Color32::from_rgb(196, 92, 0),
    star: Color32::from_rgb(190, 128, 0),
    good: Color32::from_rgb(30, 140, 70),
    warning: Color32::from_rgb(176, 104, 0),
    danger: Color32::from_rgb(200, 50, 40),
    info: LATTE.blue,
    rounding: 5.0,
    chip_rounding: 10.0,
    window_rounding: 8.0,
    menu_rounding: 6.0,
};

/// Muji Warm (dark): warm walnut charcoal with soft terracotta accents.
const MUJI_DARK: Tokens = Tokens {
    bg_sunken: Color32::from_rgb(20, 18, 16),
    bg_panel: Color32::from_rgb(34, 31, 28),
    bg_elevated: Color32::from_rgb(44, 40, 36),
    bg_faint: Color32::from_rgb(39, 36, 32),
    bg_control: Color32::from_rgb(54, 49, 44),
    bg_hover: Color32::from_rgb(68, 62, 56),
    bg_pressed: Color32::from_rgb(82, 74, 66),
    bg_viewer: gray(16),
    kbd_bg: Color32::from_rgb(24, 22, 20),
    text: Color32::from_rgb(234, 227, 217),
    text_muted: Color32::from_rgb(172, 162, 148),
    separator: Color32::from_rgb(52, 47, 42),
    outline: Color32::from_rgb(116, 106, 94),
    accent: Color32::from_rgb(216, 152, 102),
    accent_soft: Color32::from_rgba_premultiplied(42, 28, 16, 48),
    selection_bg: Color32::from_rgb(178, 114, 68),
    selection_fg: Color32::WHITE,
    link: Color32::from_rgb(220, 160, 112),
    star: Color32::from_rgb(236, 188, 76),
    good: Color32::from_rgb(126, 190, 134),
    warning: Color32::from_rgb(236, 174, 82),
    danger: Color32::from_rgb(232, 116, 104),
    info: Color32::from_rgb(132, 176, 218),
    rounding: 7.0,
    chip_rounding: 12.0,
    window_rounding: 10.0,
    menu_rounding: 8.0,
};

/// Muji Warm (light): soft washi-linen paper with muted terracotta brown.
const MUJI_LIGHT: Tokens = Tokens {
    bg_sunken: Color32::from_rgb(234, 229, 219),
    bg_panel: Color32::from_rgb(246, 243, 236),
    bg_elevated: Color32::from_rgb(252, 250, 246),
    bg_faint: Color32::from_rgb(240, 236, 227),
    bg_control: Color32::from_rgb(232, 226, 214),
    bg_hover: Color32::from_rgb(222, 215, 202),
    bg_pressed: Color32::from_rgb(210, 202, 188),
    bg_viewer: gray(16),
    kbd_bg: Color32::from_rgb(236, 231, 221),
    text: Color32::from_rgb(64, 56, 48),
    text_muted: Color32::from_rgb(126, 116, 104),
    separator: Color32::from_rgb(224, 218, 206),
    outline: Color32::from_rgb(168, 158, 144),
    accent: Color32::from_rgb(158, 92, 56),
    accent_soft: Color32::from_rgba_premultiplied(24, 14, 8, 30),
    selection_bg: Color32::from_rgb(148, 84, 50),
    selection_fg: Color32::WHITE,
    link: Color32::from_rgb(158, 92, 56),
    star: Color32::from_rgb(186, 132, 32),
    good: Color32::from_rgb(62, 132, 82),
    warning: Color32::from_rgb(174, 110, 26),
    danger: Color32::from_rgb(188, 66, 56),
    info: Color32::from_rgb(66, 116, 168),
    rounding: 7.0,
    chip_rounding: 12.0,
    window_rounding: 10.0,
    menu_rounding: 8.0,
};

/// Matcha Studio (dark): deep pine ink with calm sage-green accents.
const MATCHA_DARK: Tokens = Tokens {
    bg_sunken: Color32::from_rgb(16, 20, 17),
    bg_panel: Color32::from_rgb(26, 32, 28),
    bg_elevated: Color32::from_rgb(35, 43, 38),
    bg_faint: Color32::from_rgb(31, 38, 33),
    bg_control: Color32::from_rgb(45, 55, 48),
    bg_hover: Color32::from_rgb(58, 70, 61),
    bg_pressed: Color32::from_rgb(70, 84, 74),
    bg_viewer: gray(16),
    kbd_bg: Color32::from_rgb(20, 25, 21),
    text: Color32::from_rgb(224, 232, 224),
    text_muted: Color32::from_rgb(160, 174, 162),
    separator: Color32::from_rgb(43, 53, 46),
    outline: Color32::from_rgb(98, 116, 102),
    accent: Color32::from_rgb(126, 194, 138),
    accent_soft: Color32::from_rgba_premultiplied(22, 38, 26, 44),
    selection_bg: Color32::from_rgb(76, 136, 88),
    selection_fg: Color32::WHITE,
    link: Color32::from_rgb(134, 202, 146),
    star: Color32::from_rgb(240, 194, 68),
    good: Color32::from_rgb(126, 204, 138),
    warning: Color32::from_rgb(242, 182, 78),
    danger: Color32::from_rgb(238, 120, 112),
    info: Color32::from_rgb(124, 184, 226),
    rounding: 6.0,
    chip_rounding: 11.0,
    window_rounding: 9.0,
    menu_rounding: 7.0,
};

/// Matcha Studio (light): soft sage-tinted paper with moss-green accents.
const MATCHA_LIGHT: Tokens = Tokens {
    bg_sunken: Color32::from_rgb(228, 234, 225),
    bg_panel: Color32::from_rgb(242, 246, 240),
    bg_elevated: Color32::from_rgb(250, 252, 249),
    bg_faint: Color32::from_rgb(235, 240, 233),
    bg_control: Color32::from_rgb(224, 232, 222),
    bg_hover: Color32::from_rgb(212, 222, 210),
    bg_pressed: Color32::from_rgb(198, 211, 196),
    bg_viewer: gray(16),
    kbd_bg: Color32::from_rgb(230, 236, 227),
    text: Color32::from_rgb(42, 54, 44),
    text_muted: Color32::from_rgb(106, 122, 108),
    separator: Color32::from_rgb(216, 225, 213),
    outline: Color32::from_rgb(146, 164, 148),
    accent: Color32::from_rgb(66, 122, 76),
    accent_soft: Color32::from_rgba_premultiplied(12, 24, 14, 30),
    selection_bg: Color32::from_rgb(58, 112, 68),
    selection_fg: Color32::WHITE,
    link: Color32::from_rgb(66, 122, 76),
    star: Color32::from_rgb(184, 130, 18),
    good: Color32::from_rgb(44, 134, 68),
    warning: Color32::from_rgb(176, 108, 18),
    danger: Color32::from_rgb(192, 58, 50),
    info: Color32::from_rgb(52, 114, 172),
    rounding: 6.0,
    chip_rounding: 11.0,
    window_rounding: 9.0,
    menu_rounding: 7.0,
};

/// Monochrome Pro (dark): pure neutral darkroom grey with crisp silver accent.
const MONO_DARK: Tokens = Tokens {
    bg_sunken: gray(12),
    bg_panel: gray(26),
    bg_elevated: gray(35),
    bg_faint: gray(31),
    bg_control: gray(46),
    bg_hover: gray(60),
    bg_pressed: gray(74),
    bg_viewer: gray(16),
    kbd_bg: gray(18),
    text: gray(230),
    text_muted: gray(168),
    separator: gray(44),
    outline: gray(108),
    accent: gray(222),
    accent_soft: Color32::from_rgba_premultiplied(38, 38, 38, 42),
    selection_bg: gray(212),
    selection_fg: gray(18),
    link: gray(222),
    star: Color32::from_rgb(245, 198, 60),
    good: Color32::from_rgb(112, 200, 124),
    warning: Color32::from_rgb(242, 182, 68),
    danger: Color32::from_rgb(245, 118, 112),
    info: Color32::from_rgb(142, 184, 236),
    rounding: 3.0,
    chip_rounding: 6.0,
    window_rounding: 6.0,
    menu_rounding: 4.0,
};

/// Monochrome Pro (light): pure neutral light grey with graphite accent.
const MONO_LIGHT: Tokens = Tokens {
    bg_sunken: gray(232),
    bg_panel: gray(245),
    bg_elevated: gray(255),
    bg_faint: gray(239),
    bg_control: gray(229),
    bg_hover: gray(216),
    bg_pressed: gray(202),
    bg_viewer: gray(16),
    kbd_bg: gray(234),
    text: gray(28),
    text_muted: gray(108),
    separator: gray(220),
    outline: gray(148),
    accent: gray(52),
    accent_soft: Color32::from_rgba_premultiplied(10, 10, 10, 26),
    selection_bg: gray(48),
    selection_fg: Color32::WHITE,
    link: gray(52),
    star: Color32::from_rgb(186, 130, 0),
    good: Color32::from_rgb(34, 136, 68),
    warning: Color32::from_rgb(176, 104, 0),
    danger: Color32::from_rgb(196, 52, 44),
    info: Color32::from_rgb(48, 108, 186),
    rounding: 3.0,
    chip_rounding: 6.0,
    window_rounding: 6.0,
    menu_rounding: 4.0,
};

/// Mist Blue (dark): deep slate blue-grey with soft sky-blue accents.
const MIST_DARK: Tokens = Tokens {
    bg_sunken: Color32::from_rgb(15, 19, 25),
    bg_panel: Color32::from_rgb(25, 30, 38),
    bg_elevated: Color32::from_rgb(34, 41, 52),
    bg_faint: Color32::from_rgb(30, 36, 46),
    bg_control: Color32::from_rgb(44, 53, 66),
    bg_hover: Color32::from_rgb(57, 68, 84),
    bg_pressed: Color32::from_rgb(70, 83, 102),
    bg_viewer: gray(16),
    kbd_bg: Color32::from_rgb(19, 24, 31),
    text: Color32::from_rgb(224, 232, 244),
    text_muted: Color32::from_rgb(158, 172, 194),
    separator: Color32::from_rgb(43, 52, 65),
    outline: Color32::from_rgb(98, 114, 138),
    accent: Color32::from_rgb(106, 168, 250),
    accent_soft: Color32::from_rgba_premultiplied(18, 32, 48, 46),
    selection_bg: Color32::from_rgb(56, 118, 210),
    selection_fg: Color32::WHITE,
    link: Color32::from_rgb(116, 176, 252),
    star: Color32::from_rgb(250, 198, 64),
    good: Color32::from_rgb(110, 202, 136),
    warning: Color32::from_rgb(248, 182, 72),
    danger: Color32::from_rgb(250, 120, 116),
    info: Color32::from_rgb(106, 168, 250),
    rounding: 6.0,
    chip_rounding: 10.0,
    window_rounding: 9.0,
    menu_rounding: 7.0,
};

/// Mist Blue (light): cool mist paper with crisp cobalt-blue accents.
const MIST_LIGHT: Tokens = Tokens {
    bg_sunken: Color32::from_rgb(228, 234, 243),
    bg_panel: Color32::from_rgb(242, 245, 250),
    bg_elevated: Color32::from_rgb(252, 253, 255),
    bg_faint: Color32::from_rgb(235, 240, 247),
    bg_control: Color32::from_rgb(224, 231, 241),
    bg_hover: Color32::from_rgb(212, 222, 236),
    bg_pressed: Color32::from_rgb(198, 211, 229),
    bg_viewer: gray(16),
    kbd_bg: Color32::from_rgb(230, 236, 245),
    text: Color32::from_rgb(36, 45, 62),
    text_muted: Color32::from_rgb(104, 118, 140),
    separator: Color32::from_rgb(216, 224, 236),
    outline: Color32::from_rgb(146, 162, 186),
    accent: Color32::from_rgb(48, 108, 208),
    accent_soft: Color32::from_rgba_premultiplied(10, 22, 40, 28),
    selection_bg: Color32::from_rgb(44, 98, 194),
    selection_fg: Color32::WHITE,
    link: Color32::from_rgb(48, 108, 208),
    star: Color32::from_rgb(190, 130, 0),
    good: Color32::from_rgb(32, 138, 76),
    warning: Color32::from_rgb(180, 108, 0),
    danger: Color32::from_rgb(200, 52, 46),
    info: Color32::from_rgb(48, 108, 208),
    rounding: 6.0,
    chip_rounding: 10.0,
    window_rounding: 9.0,
    menu_rounding: 7.0,
};

pub(crate) fn rounding() -> f32 {
    tokens().rounding
}

/// Type sizes (points). CJK glyphs need a little more than egui's defaults to stay legible small.
const TEXT_SMALL: f32 = 11.2;
const TEXT_BODY: f32 = 12.5;
const TEXT_HEADING: f32 = 18.0;
const TEXT_MONO: f32 = 12.0;

/// Stars and warnings drawn on the dark pills over thumbnails, in either theme.
pub(crate) const STAR_ON_DARK: Color32 = DARK.star;
pub(crate) const ERROR_ON_DARK: Color32 = DARK.danger;
/// The backing of pills over thumbnails.
pub(crate) const PILL_BG: Color32 = Color32::from_black_alpha(170);

/// The light theme is on this frame (set at the start of each frame).
static LIGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Active theme preset index (matches `ThemePreset::ALL`).
static PRESET: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// Optional custom accent RGB (`0` = none, otherwise `0xFF_RR_GG_BB`).
static ACCENT_OVERRIDE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn encode_accent(rgb: Option<[u8; 3]>) -> u32 {
    match rgb {
        Some([r, g, b]) => 0xFF00_0000 | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b),
        None => 0,
    }
}

fn decode_accent(v: u32) -> Option<[u8; 3]> {
    if v & 0xFF00_0000 == 0 {
        None
    } else {
        Some([((v >> 16) & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, (v & 0xFF) as u8])
    }
}

pub(crate) fn apply_accent(mut t: Tokens, rgb: Option<[u8; 3]>, light: bool) -> Tokens {
    if let Some([r, g, b]) = rgb {
        let c = Color32::from_rgb(r, g, b);
        let luma = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b);
        t.accent = c;
        t.link = c;
        t.selection_bg = c.gamma_multiply(if light { 0.85 } else { 0.82 });
        t.selection_fg = if luma > 175.0 { Color32::BLACK } else { Color32::WHITE };
        t.accent_soft = Color32::from_rgba_unmultiplied(r, g, b, if light { 30 } else { 44 });
    }
    t
}

fn preset_to_u8(p: ThemePreset) -> u8 {
    match p {
        ThemePreset::ClassicOrange => 0,
        ThemePreset::MujiWarm => 1,
        ThemePreset::MatchaStudio => 2,
        ThemePreset::MonochromePro => 3,
        ThemePreset::MistBlue => 4,
    }
}

fn preset_from_u8(v: u8) -> ThemePreset {
    match v {
        1 => ThemePreset::MujiWarm,
        2 => ThemePreset::MatchaStudio,
        3 => ThemePreset::MonochromePro,
        4 => ThemePreset::MistBlue,
        _ => ThemePreset::ClassicOrange,
    }
}

pub(crate) fn set_theme_state(preset: ThemePreset, light: bool, accent_override: Option<[u8; 3]>) {
    PRESET.store(preset_to_u8(preset), std::sync::atomic::Ordering::Relaxed);
    LIGHT.store(light, std::sync::atomic::Ordering::Relaxed);
    ACCENT_OVERRIDE.store(encode_accent(accent_override), std::sync::atomic::Ordering::Relaxed);
}

/// Design tokens for any preset + dark/light pair (used by both the live UI and
/// the theme preview cards in Settings).
pub(crate) fn preset_tokens(preset: ThemePreset, light: bool) -> &'static Tokens {
    match (preset, light) {
        (ThemePreset::ClassicOrange, false) => &DARK,
        (ThemePreset::ClassicOrange, true) => &LIGHT_TOKENS,
        (ThemePreset::MujiWarm, false) => &MUJI_DARK,
        (ThemePreset::MujiWarm, true) => &MUJI_LIGHT,
        (ThemePreset::MatchaStudio, false) => &MATCHA_DARK,
        (ThemePreset::MatchaStudio, true) => &MATCHA_LIGHT,
        (ThemePreset::MonochromePro, false) => &MONO_DARK,
        (ThemePreset::MonochromePro, true) => &MONO_LIGHT,
        (ThemePreset::MistBlue, false) => &MIST_DARK,
        (ThemePreset::MistBlue, true) => &MIST_LIGHT,
    }
}

/// The tokens of the theme on screen.
pub(crate) fn tokens() -> Tokens {
    let light = LIGHT.load(std::sync::atomic::Ordering::Relaxed);
    let base = *preset_tokens(preset_from_u8(PRESET.load(std::sync::atomic::Ordering::Relaxed)), light);
    apply_accent(base, decode_accent(ACCENT_OVERRIDE.load(std::sync::atomic::Ordering::Relaxed)), light)
}

pub(crate) fn accent() -> Color32 {
    tokens().accent
}
pub(crate) fn star() -> Color32 {
    tokens().star
}
pub(crate) fn good() -> Color32 {
    tokens().good
}
pub(crate) fn warning() -> Color32 {
    tokens().warning
}
pub(crate) fn danger() -> Color32 {
    tokens().danger
}
pub(crate) fn info() -> Color32 {
    tokens().info
}

/// The preview is dark in both themes, like a lightbox: its backdrop stays
/// dark so it doesn't change how a picture looks, and everything drawn on it
/// (the top bar, the player controls, the side panel) takes the dark style
/// and tokens to stay readable. Popups opened from it keep the app's theme.
pub(crate) fn in_dark_viewer<R>(ui: &mut egui::Ui, f: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let light = LIGHT.swap(false, std::sync::atomic::Ordering::Relaxed);
    ui.set_style(ui.ctx().style_of(egui::Theme::Dark));
    let out = f(ui);
    LIGHT.store(light, std::sync::atomic::Ordering::Relaxed);
    out
}

/// Windows draws the title bar: make it dark or light with the rest. (winit's
/// own theme switch goes through an undocumented call that Windows 11 no
/// longer follows; this is the documented attribute.)
pub fn set_title_bar_dark(frame: &eframe::Frame, dark: bool) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::{
        Foundation::HWND,
        Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE},
    };
    let Ok(handle) = frame.window_handle() else { return };
    let RawWindowHandle::Win32(h) = handle.as_raw() else { return };
    let value = windows::core::BOOL::from(dark);
    // SAFETY: the handle is this app's live window; the value is a BOOL of the size given.
    let _ = unsafe {
        DwmSetWindowAttribute(
            HWND(h.hwnd.get() as *mut _),
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const value).cast(),
            std::mem::size_of_val(&value) as u32,
        )
    };
}

/// Fonts once, then both themes' styles for the chosen preset and density.
/// Called at start and whenever the theme, preset, density, or preview changes.
pub fn apply_theme(ctx: &egui::Context, preset: ThemePreset, density: UiDensity, accent_override: Option<[u8; 3]>) {
    load_fonts(ctx);
    PRESET.store(preset_to_u8(preset), std::sync::atomic::Ordering::Relaxed);
    ACCENT_OVERRIDE.store(encode_accent(accent_override), std::sync::atomic::Ordering::Relaxed);
    for (theme, light, palette) in [(egui::Theme::Dark, false, MOCHA), (egui::Theme::Light, true, LATTE)] {
        let mut style = (*ctx.style_of(theme)).clone();
        catppuccin_egui::set_style_theme(&mut style, palette);
        let tok = apply_accent(*preset_tokens(preset, light), accent_override, light);
        brand(&mut style, &tok, density);
        ctx.set_style_of(theme, style);
    }
}

/// egui's bundled fonts have no CJK glyphs: Windows system fonts are added
/// behind them, for both families. The first is the interface language's
/// (Microsoft JhengHei for Traditional Chinese, Yu Gothic for Japanese…); Malgun
/// Gothic comes after it for Hangul, which the Chinese and Japanese fonts lack.
/// Read from disk again only when the language changes.
fn load_fonts(ctx: &egui::Context) {
    let lang = crate::i18n::current();
    let done = egui::Id::new("orangelink-fonts-loaded");
    if ctx.data(|d| d.get_temp::<crate::i18n::Lang>(done)) == Some(lang) {
        return;
    }
    let mut fonts = egui::FontDefinitions::default();
    let dirs = font_dirs(std::env::var_os("SystemRoot"));
    let read = |names: &[&str]| {
        names.iter().find_map(|name| {
            if name.starts_with('/') {
                return std::fs::read(name).ok();
            }
            dirs.iter().find_map(|d| std::fs::read(d.join(name)).ok())
        })
    };
    let hangul = ["malgun.ttf", "gulim.ttc"];
    let main = read(cjk_fonts(lang));
    let korean = (lang != crate::i18n::Lang::Ko).then(|| read(&hangul)).flatten();
    for (name, bytes) in [("cjk", main), ("hangul", korean)] {
        let Some(bytes) = bytes else { continue };
        fonts.font_data.insert(name.into(), egui::FontData::from_owned(bytes));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push(name.into());
        }
    }
    ctx.set_fonts(fonts);
    ctx.data_mut(|d| d.insert_temp(done, lang));
}

/// The CJK fonts to try for `lang`, best first: each language's own glyph
/// shapes, then the others so any CJK text still shows.
fn cjk_fonts(lang: crate::i18n::Lang) -> &'static [&'static str] {
    use crate::i18n::Lang;
    const LINUX: &str = "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc";
    const MAC: &str = "/System/Library/Fonts/PingFang.ttc";
    match lang {
        Lang::ZhTw | Lang::En => &["msjh.ttc", "msyh.ttc", "mingliu.ttc", "simsun.ttc", "YuGothM.ttc", "meiryo.ttc", MAC, LINUX],
        Lang::ZhCn => &["msyh.ttc", "simsun.ttc", "msjh.ttc", "mingliu.ttc", "YuGothM.ttc", "meiryo.ttc", MAC, LINUX],
        Lang::Ja => &["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc", "msjh.ttc", "msyh.ttc", MAC, LINUX],
        Lang::Ko => &["malgun.ttf", "gulim.ttc", "msjh.ttc", "msyh.ttc", MAC, LINUX],
    }
}

/// Where Windows keeps its fonts: `%SystemRoot%\Fonts` (Windows is not always
/// on C:), then `C:\Windows\Fonts`.
fn font_dirs(system_root: Option<std::ffi::OsString>) -> Vec<std::path::PathBuf> {
    let mut dirs: Vec<std::path::PathBuf> = system_root.filter(|r| !r.is_empty()).map(|r| std::path::PathBuf::from(r).join("Fonts")).into_iter().collect();
    let fallback = std::path::PathBuf::from(r"C:\Windows\Fonts");
    if !dirs.contains(&fallback) {
        dirs.push(fallback);
    }
    dirs
}

/// OrangeLink's layers and colours over the Catppuccin base, and the shared
/// spacing, corners and type sizes.
fn brand(style: &mut egui::Style, t: &Tokens, density: UiDensity) {
    let v = &mut style.visuals;
    v.panel_fill = t.bg_panel;
    v.window_fill = t.bg_panel;
    v.extreme_bg_color = t.bg_sunken;
    v.code_bg_color = t.bg_sunken;
    v.faint_bg_color = t.bg_faint;
    v.window_stroke.color = t.outline;
    v.hyperlink_color = t.link;
    v.warn_fg_color = t.warning;
    v.error_fg_color = t.danger;
    v.selection.bg_fill = t.selection_bg;
    v.selection.stroke = Stroke::new(1.0_f32, t.selection_fg);
    v.window_rounding = Rounding::same(t.window_rounding);
    v.menu_rounding = Rounding::same(t.menu_rounding);

    let w = &mut v.widgets;
    // Labels and separators.
    w.noninteractive.bg_fill = t.bg_panel;
    w.noninteractive.weak_bg_fill = t.bg_panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, t.separator);
    w.noninteractive.fg_stroke.color = t.text_muted;
    // Controls: filled, no edge at rest; an edge appears under the pointer.
    for (state, fill, edge) in [
        (&mut w.inactive, t.bg_control, Color32::TRANSPARENT),
        (&mut w.hovered, t.bg_hover, t.outline),
        (&mut w.active, t.bg_pressed, t.outline),
        (&mut w.open, t.bg_control, t.separator),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke.color = edge;
        state.rounding = Rounding::same(t.rounding);
    }
    w.noninteractive.rounding = Rounding::same(t.rounding);
    w.inactive.fg_stroke.color = t.text;
    w.hovered.fg_stroke.color = t.text;
    w.active.fg_stroke.color = t.text;
    w.open.fg_stroke.color = t.text;

    let s = &mut style.spacing;
    let (item_spacing, button_padding, menu_margin) = match density {
        UiDensity::Compact => (vec2(6.0, 4.0), vec2(6.0, 2.5), 4.0),
        UiDensity::Standard => (vec2(8.0, 6.0), vec2(8.0, 4.0), 6.0),
        UiDensity::Comfortable => (vec2(10.0, 8.0), vec2(11.0, 6.0), 8.0),
    };
    s.item_spacing = item_spacing;
    s.button_padding = button_padding;
    s.menu_margin = egui::Margin::same(menu_margin);
    // Thin until the pointer comes near; a little wider than egui's 2 px so it can be found.
    s.scroll.floating_width = 4.0;
    s.scroll.bar_width = 10.0;
    s.scroll.handle_min_length = 24.0;

    style.text_styles = [
        (TextStyle::Small, FontId::new(TEXT_SMALL, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(TEXT_BODY, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(TEXT_BODY, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(TEXT_HEADING, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(TEXT_MONO, FontFamily::Monospace)),
    ]
    .into();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn fonts_are_looked_for_where_windows_is_installed() {
        assert_eq!(font_dirs(Some(r"D:\Windows".into())), [PathBuf::from(r"D:\Windows\Fonts"), PathBuf::from(r"C:\Windows\Fonts")]);
        assert_eq!(font_dirs(Some(r"C:\Windows".into())), [PathBuf::from(r"C:\Windows\Fonts")]);
        assert_eq!(font_dirs(None), [PathBuf::from(r"C:\Windows\Fonts")]);
        assert_eq!(font_dirs(Some("".into())), [PathBuf::from(r"C:\Windows\Fonts")]);
    }

    #[test]
    fn each_language_tries_its_own_font_first() {
        use crate::i18n::Lang;
        assert_eq!(cjk_fonts(Lang::ZhTw)[0], "msjh.ttc");
        assert_eq!(cjk_fonts(Lang::ZhCn)[0], "msyh.ttc");
        assert_eq!(cjk_fonts(Lang::Ja)[0], "YuGothM.ttc");
        assert_eq!(cjk_fonts(Lang::Ko)[0], "malgun.ttf");
    }

    #[test]
    fn every_preset_has_neutral_viewer_and_readable_dark_light_contrast() {
        let luma = |c: Color32| 0.2126 * f32::from(c.r()) + 0.7152 * f32::from(c.g()) + 0.0722 * f32::from(c.b());
        for preset in ThemePreset::ALL {
            let dark = preset_tokens(preset, false);
            let light = preset_tokens(preset, true);
            assert!(luma(dark.bg_panel) < 60.0, "{preset:?} dark panel should be dark");
            assert!(luma(dark.text) - luma(dark.bg_panel) > 140.0, "{preset:?} dark text needs contrast");
            assert!(luma(light.bg_panel) > 220.0, "{preset:?} light panel should be light");
            assert!(luma(light.bg_panel) - luma(light.text) > 140.0, "{preset:?} light text needs contrast");
            for t in [dark, light] {
                assert_eq!(t.bg_viewer.r(), t.bg_viewer.g(), "{preset:?} viewer backdrop must stay neutral");
                assert_eq!(t.bg_viewer.g(), t.bg_viewer.b(), "{preset:?} viewer backdrop must stay neutral");
            }
        }
        let ctx = egui::Context::default();
        apply_theme(&ctx, ThemePreset::MujiWarm, UiDensity::Compact, None);
        let compact = ctx.style_of(egui::Theme::Light).spacing.item_spacing;
        let muji_bg = ctx.style_of(egui::Theme::Light).visuals.panel_fill;
        assert_eq!(muji_bg, MUJI_LIGHT.bg_panel);
        apply_theme(&ctx, ThemePreset::MujiWarm, UiDensity::Comfortable, None);
        let comfortable = ctx.style_of(egui::Theme::Light).spacing.item_spacing;
        assert!(comfortable.x > compact.x && comfortable.y > compact.y);

        let muji_r = preset_tokens(ThemePreset::MujiWarm, true).rounding;
        let mono_r = preset_tokens(ThemePreset::MonochromePro, true).rounding;
        assert!(muji_r > mono_r, "MujiWarm should have rounder corners than MonochromePro ({muji_r} vs {mono_r})");

        let custom = apply_accent(*preset_tokens(ThemePreset::MonochromePro, true), Some([40, 180, 220]), true);
        assert_eq!(custom.accent, Color32::from_rgb(40, 180, 220));
        assert_eq!(decode_accent(encode_accent(Some([40, 180, 220]))), Some([40, 180, 220]));
        assert_eq!(decode_accent(encode_accent(None)), None);
    }
}
