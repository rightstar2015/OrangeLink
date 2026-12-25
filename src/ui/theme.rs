//! The look in one place: fonts, colours, corners, surface styles, spacing,
//! built-in presets, and user-customizable JSON theme files.
//!
//! `apply_theme` is the one entry point. It sets up both dark and light styles
//! at once from the resolved `(dark_tokens, light_tokens)` pair (either a
//! built-in `ThemePreset` or a user-loaded `ThemeSpec` JSON file), plus any
//! optional `accent_override`.
//!
//! The drawing code uses the named colours and helpers below (`tokens()`,
//! `accent()`, `star()`, …), never raw RGB values, so a change here changes it
//! everywhere.

use crate::config::{ThemePreset, UiDensity};
use catppuccin_egui::{LATTE, MOCHA};
use eframe::egui::{self, vec2, Color32, FontFamily, FontId, Rounding, Stroke, TextStyle};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Maximum size of a user JSON theme file (256 KiB).
const MAX_THEME_FILE_BYTES: u64 = 256 * 1024;
/// Current JSON theme schema version.
pub const THEME_SCHEMA_VERSION: u32 = 1;

/// How the active row in the left sidebar is highlighted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SidebarActiveStyle {
    /// Soft accent wash with a crisp vertical bar on the left edge.
    #[default]
    LeftBar,
    /// Rounded soft accent pill with a subtle accent border.
    SoftPill,
    /// High-contrast solid accent pill (Tactile Bento signature).
    SolidPill,
    /// Clean transparent row with a small accent indicator dot and accent text.
    DotMinimal,
}

/// How thumbnail cards in the grid/justified view are framed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum CardFrameStyle {
    /// Crisp 1px border at rest, bold accent ring on selection.
    #[default]
    Crisp,
    /// Elevated warm card with soft shadow depth (Warm Atelier signature).
    Elevated,
    /// Clean borderless thumbnail at rest; border appears on hover/selection.
    Borderless,
    /// Distinct rounded container frame matching Bento island panels.
    BentoCard,
}

/// Identifies either a built-in theme preset or a custom loaded JSON theme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeSelection {
    BuiltIn(ThemePreset),
    Custom(String),
}

/// Design tokens of one theme (dark or light variant).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tokens {
    // Background layers, from the deepest to the most raised.
    /// Text fields, thumbnail tiles, tracks, and the canvas behind Bento islands.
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

    // Brand and semantic colours.
    /// Primary accent: active filters, headings, selected thumbnail's frame.
    pub accent: Color32,
    /// Soft translucent accent wash for active rows, filter chips, and toggles.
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
    /// Section labels in the download window; in/out marks and loudness curve.
    pub info: Color32,

    // Shape & surface language per theme.
    pub rounding: f32,
    pub card_rounding: f32,
    pub chip_rounding: f32,
    pub window_rounding: f32,
    pub menu_rounding: f32,
    pub panel_rounding: f32,
    pub bento_panels: bool,
    pub sidebar_style: SidebarActiveStyle,
    pub card_frame: CardFrameStyle,
}

const fn gray(v: u8) -> Color32 {
    Color32::from_rgb(v, v, v)
}

/// Tactile Bento (dark): deep neutral charcoal canvas with floating rounded island
/// panels and signature warm OrangeLink orange accent.
const BENTO_DARK: Tokens = Tokens {
    bg_sunken: Color32::from_rgb(13, 14, 15),
    bg_panel: Color32::from_rgb(24, 25, 27),
    bg_elevated: Color32::from_rgb(34, 35, 38),
    bg_faint: Color32::from_rgb(29, 30, 33),
    bg_control: Color32::from_rgb(44, 46, 50),
    bg_hover: Color32::from_rgb(56, 58, 63),
    bg_pressed: Color32::from_rgb(68, 71, 77),
    bg_viewer: gray(16),
    kbd_bg: Color32::from_rgb(18, 19, 21),
    text: Color32::from_rgb(232, 233, 236),
    text_muted: Color32::from_rgb(156, 160, 168),
    separator: Color32::from_rgb(44, 46, 50),
    outline: Color32::from_rgb(86, 90, 98),
    accent: Color32::from_rgb(245, 146, 48),
    accent_soft: Color32::from_rgba_premultiplied(44, 26, 8, 44),
    selection_bg: Color32::from_rgb(245, 146, 48),
    selection_fg: Color32::from_rgb(20, 18, 16),
    link: Color32::from_rgb(252, 162, 68),
    star: Color32::from_rgb(255, 196, 0),
    good: Color32::from_rgb(110, 200, 120),
    warning: Color32::from_rgb(250, 180, 60),
    danger: Color32::from_rgb(245, 118, 110),
    info: MOCHA.blue,
    rounding: 7.0,
    card_rounding: 9.0,
    chip_rounding: 12.0,
    window_rounding: 10.0,
    menu_rounding: 8.0,
    panel_rounding: 10.0,
    bento_panels: true,
    sidebar_style: SidebarActiveStyle::SolidPill,
    card_frame: CardFrameStyle::BentoCard,
};

/// Tactile Bento (light): crisp neutral stone canvas with floating bright panels
/// and rich OrangeLink orange accent.
const BENTO_LIGHT: Tokens = Tokens {
    bg_sunken: Color32::from_rgb(226, 228, 232),
    bg_panel: Color32::from_rgb(246, 247, 249),
    bg_elevated: Color32::from_rgb(255, 255, 255),
    bg_faint: Color32::from_rgb(238, 240, 243),
    bg_control: Color32::from_rgb(230, 232, 236),
    bg_hover: Color32::from_rgb(218, 221, 227),
    bg_pressed: Color32::from_rgb(204, 208, 215),
    bg_viewer: gray(16),
    kbd_bg: Color32::from_rgb(232, 234, 238),
    text: Color32::from_rgb(30, 32, 36),
    text_muted: Color32::from_rgb(104, 108, 118),
    separator: Color32::from_rgb(210, 213, 219),
    outline: Color32::from_rgb(156, 161, 170),
    accent: Color32::from_rgb(212, 98, 10),
    accent_soft: Color32::from_rgba_premultiplied(28, 13, 2, 30),
    selection_bg: Color32::from_rgb(212, 98, 10),
    selection_fg: Color32::WHITE,
    link: Color32::from_rgb(198, 88, 6),
    star: Color32::from_rgb(190, 128, 0),
    good: Color32::from_rgb(30, 140, 70),
    warning: Color32::from_rgb(176, 104, 0),
    danger: Color32::from_rgb(200, 50, 40),
    info: LATTE.blue,
    rounding: 7.0,
    card_rounding: 9.0,
    chip_rounding: 12.0,
    window_rounding: 10.0,
    menu_rounding: 8.0,
    panel_rounding: 10.0,
    bento_panels: true,
    sidebar_style: SidebarActiveStyle::SolidPill,
    card_frame: CardFrameStyle::BentoCard,
};

/// Classic Orange (dark): Mocha's lightness steps in neutral greys + brand orange.
const DARK: Tokens = Tokens {
    bg_sunken: gray(12),
    bg_panel: gray(30),
    bg_elevated: gray(38),
    bg_faint: gray(36),
    bg_control: gray(50),
    bg_hover: gray(64),
    bg_pressed: gray(78),
    bg_viewer: gray(16),
    kbd_bg: gray(20),
    text: gray(220),
    text_muted: gray(172),
    separator: gray(46),
    outline: gray(112),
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
    card_rounding: 6.0,
    chip_rounding: 10.0,
    window_rounding: 8.0,
    menu_rounding: 6.0,
    panel_rounding: 0.0,
    bento_panels: false,
    sidebar_style: SidebarActiveStyle::LeftBar,
    card_frame: CardFrameStyle::Crisp,
};

/// Classic Orange (light): Latte neutral base with deeper brand orange.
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
    card_rounding: 6.0,
    chip_rounding: 10.0,
    window_rounding: 8.0,
    menu_rounding: 6.0,
    panel_rounding: 0.0,
    bento_panels: false,
    sidebar_style: SidebarActiveStyle::LeftBar,
    card_frame: CardFrameStyle::Crisp,
};

/// Warm Atelier / Muji Warm (dark): warm walnut charcoal with soft terracotta accents
/// and elevated rounded cards.
const MUJI_DARK: Tokens = Tokens {
    bg_sunken: Color32::from_rgb(20, 18, 16),
    bg_panel: Color32::from_rgb(34, 31, 28),
    bg_elevated: Color32::from_rgb(45, 41, 37),
    bg_faint: Color32::from_rgb(39, 36, 32),
    bg_control: Color32::from_rgb(55, 50, 45),
    bg_hover: Color32::from_rgb(69, 62, 56),
    bg_pressed: Color32::from_rgb(82, 74, 66),
    bg_viewer: gray(16),
    kbd_bg: Color32::from_rgb(24, 22, 20),
    text: Color32::from_rgb(235, 227, 216),
    text_muted: Color32::from_rgb(172, 162, 148),
    separator: Color32::from_rgb(54, 49, 44),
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
    rounding: 8.0,
    card_rounding: 10.0,
    chip_rounding: 12.0,
    window_rounding: 10.0,
    menu_rounding: 8.0,
    panel_rounding: 0.0,
    bento_panels: false,
    sidebar_style: SidebarActiveStyle::SoftPill,
    card_frame: CardFrameStyle::Elevated,
};

/// Warm Atelier / Muji Warm (light): soft washi-linen paper with muted terracotta brown
/// and elevated rounded cards.
const MUJI_LIGHT: Tokens = Tokens {
    bg_sunken: Color32::from_rgb(235, 230, 220),
    bg_panel: Color32::from_rgb(247, 244, 237),
    bg_elevated: Color32::from_rgb(252, 250, 246),
    bg_faint: Color32::from_rgb(240, 236, 227),
    bg_control: Color32::from_rgb(232, 226, 214),
    bg_hover: Color32::from_rgb(222, 215, 202),
    bg_pressed: Color32::from_rgb(210, 202, 188),
    bg_viewer: gray(16),
    kbd_bg: Color32::from_rgb(236, 231, 221),
    text: Color32::from_rgb(63, 55, 48),
    text_muted: Color32::from_rgb(126, 116, 104),
    separator: Color32::from_rgb(223, 216, 202),
    outline: Color32::from_rgb(168, 158, 144),
    accent: Color32::from_rgb(162, 90, 52),
    accent_soft: Color32::from_rgba_premultiplied(24, 14, 8, 30),
    selection_bg: Color32::from_rgb(148, 84, 50),
    selection_fg: Color32::WHITE,
    link: Color32::from_rgb(162, 90, 52),
    star: Color32::from_rgb(186, 132, 32),
    good: Color32::from_rgb(62, 132, 82),
    warning: Color32::from_rgb(174, 110, 26),
    danger: Color32::from_rgb(188, 66, 56),
    info: Color32::from_rgb(66, 116, 168),
    rounding: 8.0,
    card_rounding: 10.0,
    chip_rounding: 12.0,
    window_rounding: 10.0,
    menu_rounding: 8.0,
    panel_rounding: 0.0,
    bento_panels: false,
    sidebar_style: SidebarActiveStyle::SoftPill,
    card_frame: CardFrameStyle::Elevated,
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
    card_rounding: 7.0,
    chip_rounding: 11.0,
    window_rounding: 9.0,
    menu_rounding: 7.0,
    panel_rounding: 0.0,
    bento_panels: false,
    sidebar_style: SidebarActiveStyle::SoftPill,
    card_frame: CardFrameStyle::Crisp,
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
    card_rounding: 7.0,
    chip_rounding: 11.0,
    window_rounding: 9.0,
    menu_rounding: 7.0,
    panel_rounding: 0.0,
    bento_panels: false,
    sidebar_style: SidebarActiveStyle::SoftPill,
    card_frame: CardFrameStyle::Crisp,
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
    card_rounding: 4.0,
    chip_rounding: 6.0,
    window_rounding: 6.0,
    menu_rounding: 4.0,
    panel_rounding: 0.0,
    bento_panels: false,
    sidebar_style: SidebarActiveStyle::LeftBar,
    card_frame: CardFrameStyle::Crisp,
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
    card_rounding: 4.0,
    chip_rounding: 6.0,
    window_rounding: 6.0,
    menu_rounding: 4.0,
    panel_rounding: 0.0,
    bento_panels: false,
    sidebar_style: SidebarActiveStyle::LeftBar,
    card_frame: CardFrameStyle::Crisp,
};

/// Mist Blue (dark): deep slate blue-grey with soft sky-blue accents and borderless gallery feel.
const MIST_DARK: Tokens = Tokens {
    bg_sunken: Color32::from_rgb(14, 17, 22),
    bg_panel: Color32::from_rgb(20, 25, 34),
    bg_elevated: Color32::from_rgb(28, 35, 48),
    bg_faint: Color32::from_rgb(24, 30, 40),
    bg_control: Color32::from_rgb(34, 43, 58),
    bg_hover: Color32::from_rgb(44, 55, 75),
    bg_pressed: Color32::from_rgb(58, 71, 94),
    bg_viewer: gray(16),
    kbd_bg: Color32::from_rgb(18, 22, 29),
    text: Color32::from_rgb(226, 233, 244),
    text_muted: Color32::from_rgb(137, 152, 176),
    separator: Color32::from_rgb(36, 45, 58),
    outline: Color32::from_rgb(92, 109, 136),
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
    rounding: 7.0,
    card_rounding: 8.0,
    chip_rounding: 11.0,
    window_rounding: 9.0,
    menu_rounding: 7.0,
    panel_rounding: 0.0,
    bento_panels: false,
    sidebar_style: SidebarActiveStyle::DotMinimal,
    card_frame: CardFrameStyle::Borderless,
};

/// Mist Blue (light): cool mist paper with crisp cobalt-blue accents and borderless gallery feel.
const MIST_LIGHT: Tokens = Tokens {
    bg_sunken: Color32::from_rgb(231, 237, 245),
    bg_panel: Color32::from_rgb(242, 245, 250),
    bg_elevated: Color32::from_rgb(252, 253, 255),
    bg_faint: Color32::from_rgb(235, 240, 247),
    bg_control: Color32::from_rgb(226, 233, 243),
    bg_hover: Color32::from_rgb(213, 223, 238),
    bg_pressed: Color32::from_rgb(198, 211, 229),
    bg_viewer: gray(16),
    kbd_bg: Color32::from_rgb(230, 236, 245),
    text: Color32::from_rgb(34, 44, 62),
    text_muted: Color32::from_rgb(102, 117, 141),
    separator: Color32::from_rgb(216, 224, 236),
    outline: Color32::from_rgb(146, 162, 186),
    accent: Color32::from_rgb(47, 108, 208),
    accent_soft: Color32::from_rgba_premultiplied(10, 22, 40, 28),
    selection_bg: Color32::from_rgb(44, 98, 194),
    selection_fg: Color32::WHITE,
    link: Color32::from_rgb(47, 108, 208),
    star: Color32::from_rgb(190, 130, 0),
    good: Color32::from_rgb(32, 138, 76),
    warning: Color32::from_rgb(180, 108, 0),
    danger: Color32::from_rgb(200, 52, 46),
    info: Color32::from_rgb(47, 108, 208),
    rounding: 7.0,
    card_rounding: 8.0,
    chip_rounding: 11.0,
    window_rounding: 9.0,
    menu_rounding: 7.0,
    panel_rounding: 0.0,
    bento_panels: false,
    sidebar_style: SidebarActiveStyle::DotMinimal,
    card_frame: CardFrameStyle::Borderless,
};

// ---------------------------------------------------------------------------
// JSON Theme Spec (user-customizable / importable / exportable themes)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SurfaceSpec {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bento_panels: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel_rounding: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rounding: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_rounding: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chip_rounding: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_rounding: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub menu_rounding: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ComponentSpec {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sidebar_active: Option<SidebarActiveStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_frame: Option<CardFrameStyle>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PaletteSpec {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg_sunken: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg_panel: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg_elevated: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg_faint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg_control: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg_hover: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg_pressed: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kbd_bg: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_muted: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub separator: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection_bg: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection_fg: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub star: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub good: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub danger: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info: Option<String>,
}

/// Serializable JSON theme definition (`%APPDATA%\OrangeLink\themes\*.json`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeSpec {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    /// Built-in preset to inherit unspecified tokens from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<ThemePreset>,
    pub surface: SurfaceSpec,
    pub components: ComponentSpec,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dark: Option<PaletteSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub light: Option<PaletteSpec>,
}

impl Default for ThemeSpec {
    fn default() -> Self {
        Self {
            schema_version: THEME_SCHEMA_VERSION,
            id: String::new(),
            name: String::new(),
            subtitle: None,
            base: Some(ThemePreset::TactileBento),
            surface: SurfaceSpec::default(),
            components: ComponentSpec::default(),
            dark: None,
            light: None,
        }
    }
}

/// A validated custom theme loaded from a JSON file on disk.
#[derive(Clone, Debug)]
pub struct LoadedCustomTheme {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub path: PathBuf,
    pub(crate) dark: Tokens,
    pub(crate) light: Tokens,
}

fn format_hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

fn parse_hex_color(s: &str, field: &str) -> Result<Color32, String> {
    let hex = s.trim().strip_prefix('#').ok_or_else(|| format!("{field}: expected #RRGGBB hex color, got '{s}'"))?;
    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).map_err(|_| format!("{field}: invalid hex '{s}'"))?;
            let g = u8::from_str_radix(&hex[2..4], 16).map_err(|_| format!("{field}: invalid hex '{s}'"))?;
            let b = u8::from_str_radix(&hex[4..6], 16).map_err(|_| format!("{field}: invalid hex '{s}'"))?;
            Ok(Color32::from_rgb(r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).map_err(|_| format!("{field}: invalid hex '{s}'"))?;
            let g = u8::from_str_radix(&hex[2..4], 16).map_err(|_| format!("{field}: invalid hex '{s}'"))?;
            let b = u8::from_str_radix(&hex[4..6], 16).map_err(|_| format!("{field}: invalid hex '{s}'"))?;
            let a = u8::from_str_radix(&hex[6..8], 16).map_err(|_| format!("{field}: invalid hex '{s}'"))?;
            Ok(Color32::from_rgba_unmultiplied(r, g, b, a))
        }
        _ => Err(format!("{field}: expected #RRGGBB or #RRGGBBAA, got '{s}'")),
    }
}

fn validate_rounding(val: f32, field: &str) -> Result<f32, String> {
    if !val.is_finite() || !(0.0..=32.0).contains(&val) {
        return Err(format!("{field}: rounding must be between 0 and 32, got {val}"));
    }
    Ok(val)
}

/// Strips control and Unicode bidi-override characters and truncates safely on a char boundary.
fn sanitize_visible_text(raw: &str, max_chars: usize) -> String {
    raw.chars()
        .filter(|&c| {
            !c.is_control()
                && !matches!(
                    c,
                    '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
                )
        })
        .take(max_chars)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Normalizes a theme ID to safe ASCII slug characters (`a-z`, `0-9`, `-`, `_`).
pub fn sanitize_theme_id(raw: &str) -> String {
    let s: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(48)
        .collect();
    s.trim_matches('-').to_string()
}

fn apply_palette_spec(mut t: Tokens, pal: &PaletteSpec, light: bool) -> Result<Tokens, String> {
    let set = |opt: &Option<String>, target: &mut Color32, name: &str| -> Result<(), String> {
        if let Some(s) = opt {
            *target = parse_hex_color(s, name)?;
        }
        Ok(())
    };
    set(&pal.bg_sunken, &mut t.bg_sunken, "bg_sunken")?;
    set(&pal.bg_panel, &mut t.bg_panel, "bg_panel")?;
    set(&pal.bg_elevated, &mut t.bg_elevated, "bg_elevated")?;
    set(&pal.bg_faint, &mut t.bg_faint, "bg_faint")?;
    set(&pal.bg_control, &mut t.bg_control, "bg_control")?;
    set(&pal.bg_hover, &mut t.bg_hover, "bg_hover")?;
    set(&pal.bg_pressed, &mut t.bg_pressed, "bg_pressed")?;
    set(&pal.kbd_bg, &mut t.kbd_bg, "kbd_bg")?;
    set(&pal.text, &mut t.text, "text")?;
    set(&pal.text_muted, &mut t.text_muted, "text_muted")?;
    set(&pal.separator, &mut t.separator, "separator")?;
    set(&pal.outline, &mut t.outline, "outline")?;
    if let Some(s) = &pal.accent {
        let c = parse_hex_color(s, "accent")?;
        t = apply_accent(t, Some([c.r(), c.g(), c.b()]), light);
    }
    set(&pal.selection_bg, &mut t.selection_bg, "selection_bg")?;
    set(&pal.selection_fg, &mut t.selection_fg, "selection_fg")?;
    set(&pal.link, &mut t.link, "link")?;
    set(&pal.star, &mut t.star, "star")?;
    set(&pal.good, &mut t.good, "good")?;
    set(&pal.warning, &mut t.warning, "warning")?;
    set(&pal.danger, &mut t.danger, "danger")?;
    set(&pal.info, &mut t.info, "info")?;
    // Always keep the lightbox backdrop neutral grey so picture colours stay true.
    t.bg_viewer = gray(16);
    Ok(t)
}

fn palette_from_tokens(t: &Tokens) -> PaletteSpec {
    PaletteSpec {
        bg_sunken: Some(format_hex(t.bg_sunken)),
        bg_panel: Some(format_hex(t.bg_panel)),
        bg_elevated: Some(format_hex(t.bg_elevated)),
        bg_faint: Some(format_hex(t.bg_faint)),
        bg_control: Some(format_hex(t.bg_control)),
        bg_hover: Some(format_hex(t.bg_hover)),
        bg_pressed: Some(format_hex(t.bg_pressed)),
        kbd_bg: Some(format_hex(t.kbd_bg)),
        text: Some(format_hex(t.text)),
        text_muted: Some(format_hex(t.text_muted)),
        separator: Some(format_hex(t.separator)),
        outline: Some(format_hex(t.outline)),
        accent: Some(format_hex(t.accent)),
        selection_bg: Some(format_hex(t.selection_bg)),
        selection_fg: Some(format_hex(t.selection_fg)),
        link: Some(format_hex(t.link)),
        star: Some(format_hex(t.star)),
        good: Some(format_hex(t.good)),
        warning: Some(format_hex(t.warning)),
        danger: Some(format_hex(t.danger)),
        info: Some(format_hex(t.info)),
    }
}

impl ThemeSpec {
    /// Builds an exportable `ThemeSpec` from a resolved `(dark, light)` token pair.
    pub(crate) fn from_tokens_pair(
        id: String,
        name: String,
        subtitle: Option<String>,
        base: ThemePreset,
        dark: Tokens,
        light: Tokens,
    ) -> Self {
        Self {
            schema_version: THEME_SCHEMA_VERSION,
            id,
            name,
            subtitle,
            base: Some(base),
            surface: SurfaceSpec {
                bento_panels: Some(dark.bento_panels),
                panel_rounding: Some(dark.panel_rounding),
                rounding: Some(dark.rounding),
                card_rounding: Some(dark.card_rounding),
                chip_rounding: Some(dark.chip_rounding),
                window_rounding: Some(dark.window_rounding),
                menu_rounding: Some(dark.menu_rounding),
            },
            components: ComponentSpec {
                sidebar_active: Some(dark.sidebar_style),
                card_frame: Some(dark.card_frame),
            },
            dark: Some(palette_from_tokens(&dark)),
            light: Some(palette_from_tokens(&light)),
        }
    }

    /// Validates and resolves this JSON spec into `(dark_tokens, light_tokens)`.
    pub(crate) fn resolve(&self, fallback_id: &str) -> Result<(String, String, String, Tokens, Tokens), String> {
        if self.schema_version == 0 || self.schema_version > THEME_SCHEMA_VERSION {
            return Err(format!("unsupported schema_version: {}", self.schema_version));
        }
        let id = sanitize_theme_id(if self.id.trim().is_empty() { fallback_id } else { &self.id });
        if id.is_empty() {
            return Err("theme id is empty".into());
        }
        let name = sanitize_visible_text(if self.name.trim().is_empty() { &id } else { &self.name }, 48);
        if name.is_empty() {
            return Err("theme name is empty".into());
        }
        let subtitle = self
            .subtitle
            .as_deref()
            .map(|s| sanitize_visible_text(s, 64))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| t!("自訂 JSON 主題").to_string());

        let base = self.base.unwrap_or(ThemePreset::TactileBento);
        let mut dark = *preset_tokens(base, false);
        let mut light = *preset_tokens(base, true);

        let apply_surface = |t: &mut Tokens| -> Result<(), String> {
            if let Some(b) = self.surface.bento_panels {
                t.bento_panels = b;
            }
            if let Some(v) = self.surface.panel_rounding {
                t.panel_rounding = validate_rounding(v, "surface.panel_rounding")?;
            }
            if let Some(v) = self.surface.rounding {
                t.rounding = validate_rounding(v, "surface.rounding")?;
            }
            if let Some(v) = self.surface.card_rounding {
                t.card_rounding = validate_rounding(v, "surface.card_rounding")?;
            }
            if let Some(v) = self.surface.chip_rounding {
                t.chip_rounding = validate_rounding(v, "surface.chip_rounding")?;
            }
            if let Some(v) = self.surface.window_rounding {
                t.window_rounding = validate_rounding(v, "surface.window_rounding")?;
            }
            if let Some(v) = self.surface.menu_rounding {
                t.menu_rounding = validate_rounding(v, "surface.menu_rounding")?;
            }
            if let Some(s) = self.components.sidebar_active {
                t.sidebar_style = s;
            }
            if let Some(c) = self.components.card_frame {
                t.card_frame = c;
            }
            Ok(())
        };
        apply_surface(&mut dark)?;
        apply_surface(&mut light)?;

        if let Some(p) = &self.dark {
            dark = apply_palette_spec(dark, p, false)?;
        }
        if let Some(p) = &self.light {
            light = apply_palette_spec(light, p, true)?;
        }
        Ok((id, name, subtitle, dark, light))
    }
}

/// Parses and validates a single JSON theme file from disk.
pub fn load_custom_theme_file(path: &Path) -> Result<LoadedCustomTheme, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.len() > MAX_THEME_FILE_BYTES {
        return Err(format!("{}: file too large ({} bytes)", path.display(), meta.len()));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let trimmed = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let spec: ThemeSpec = serde_json::from_slice(trimmed).map_err(|e| format!("{}: {e}", path.display()))?;
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("custom");
    let (id, name, subtitle, dark, light) = spec.resolve(stem)?;
    Ok(LoadedCustomTheme { id, name, subtitle, path: path.to_path_buf(), dark, light })
}

/// Loads all valid `*.json` themes in `dir` (sorted by name), returning any
/// per-file warnings without failing the whole scan.
pub fn load_custom_themes_from(dir: &Path) -> (Vec<LoadedCustomTheme>, Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (Vec::new(), Vec::new());
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("json")))
        .collect();
    paths.sort();

    let mut themes = Vec::new();
    let mut warnings = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();
    for path in paths {
        match load_custom_theme_file(&path) {
            Ok(theme) => {
                if seen_ids.insert(theme.id.clone()) {
                    themes.push(theme);
                } else {
                    warnings.push(format!("{}: duplicate theme id '{}'", path.display(), theme.id));
                }
            }
            Err(e) => warnings.push(e),
        }
    }
    themes.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
    (themes, warnings)
}

/// Atomically writes a `ThemeSpec` JSON file (temp file + `sync_all` + rename).
pub fn save_theme_spec_atomic(path: &Path, spec: &ThemeSpec) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_vec_pretty(spec).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!("json.tmp.{}", crate::model::new_id()));
    let write_res = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&json)?;
        f.write_all(b"\n")?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    Ok(())
}

/// Validates an external JSON theme file and copies it atomically into `themes_dir`.
pub fn import_theme_file_to(src: &Path, themes_dir: &Path) -> Result<LoadedCustomTheme, String> {
    let loaded = load_custom_theme_file(src)?;
    let bytes = std::fs::read(src).map_err(|e| e.to_string())?;
    let trimmed = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let mut spec: ThemeSpec = serde_json::from_slice(trimmed).map_err(|e| e.to_string())?;
    spec.id = loaded.id.clone();
    spec.name = loaded.name.clone();
    let dest = themes_dir.join(format!("{}.json", loaded.id));
    save_theme_spec_atomic(&dest, &spec)?;
    load_custom_theme_file(&dest)
}

// ---------------------------------------------------------------------------
// Active Theme State & Helpers
// ---------------------------------------------------------------------------

struct ActiveThemeState {
    light: bool,
    dark: Tokens,
    light_tokens: Tokens,
}

static ACTIVE_THEME: Mutex<ActiveThemeState> = Mutex::new(ActiveThemeState {
    light: false,
    dark: BENTO_DARK,
    light_tokens: BENTO_LIGHT,
});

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

pub(crate) fn apply_accent(mut t: Tokens, rgb: Option<[u8; 3]>, light: bool) -> Tokens {
    if let Some([r, g, b]) = rgb {
        let c = Color32::from_rgb(r, g, b);
        let luma = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b);
        t.accent = c;
        t.link = c;
        t.selection_bg = if t.sidebar_style == SidebarActiveStyle::SolidPill {
            c
        } else {
            c.gamma_multiply(if light { 0.85 } else { 0.82 })
        };
        t.selection_fg = if luma > 168.0 { Color32::from_rgb(18, 22, 19) } else { Color32::WHITE };
        t.accent_soft = Color32::from_rgba_unmultiplied(r, g, b, if light { 30 } else { 44 });
    }
    t
}

/// Design tokens for any built-in preset + dark/light pair.
pub(crate) fn preset_tokens(preset: ThemePreset, light: bool) -> &'static Tokens {
    match (preset, light) {
        (ThemePreset::TactileBento, false) => &BENTO_DARK,
        (ThemePreset::TactileBento, true) => &BENTO_LIGHT,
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

/// Resolves `(dark_tokens, light_tokens)` for a `ThemeSelection`, falling back
/// to `fallback_preset` if a custom theme ID is not found.
pub(crate) fn resolve_selection_tokens(
    selection: &ThemeSelection,
    custom_themes: &[LoadedCustomTheme],
    fallback_preset: ThemePreset,
    accent_override: Option<[u8; 3]>,
) -> (Tokens, Tokens) {
    let (dark_base, light_base) = match selection {
        ThemeSelection::BuiltIn(p) => (*preset_tokens(*p, false), *preset_tokens(*p, true)),
        ThemeSelection::Custom(id) => custom_themes
            .iter()
            .find(|t| t.id == *id)
            .map(|t| (t.dark, t.light))
            .unwrap_or_else(|| (*preset_tokens(fallback_preset, false), *preset_tokens(fallback_preset, true))),
    };
    (
        apply_accent(dark_base, accent_override, false),
        apply_accent(light_base, accent_override, true),
    )
}

pub(crate) fn set_theme_state_resolved(dark: Tokens, light_tokens: Tokens, light: bool) {
    let mut state = crate::lock(&ACTIVE_THEME);
    state.dark = dark;
    state.light_tokens = light_tokens;
    state.light = light;
}

/// The tokens of the theme on screen.
pub(crate) fn tokens() -> Tokens {
    let state = crate::lock(&ACTIVE_THEME);
    if state.light { state.light_tokens } else { state.dark }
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

/// Outer panel frame for left/right sidebars and center grid: floating rounded
/// island when `bento_panels` is active, flush panel otherwise.
pub(crate) fn panel_frame(t: &Tokens, is_center: bool) -> egui::Frame {
    if t.bento_panels {
        egui::Frame::none()
            .fill(t.bg_panel)
            .stroke(Stroke::new(1.0_f32, t.separator))
            .rounding(Rounding::same(t.panel_rounding))
            .inner_margin(egui::Margin::same(if is_center { 8.0 } else { 7.0 }))
    } else {
        egui::Frame::none()
            .fill(if is_center { t.bg_sunken } else { t.bg_panel })
            .inner_margin(egui::Margin::same(6.0))
    }
}

/// Outer canvas container behind Bento island panels.
pub(crate) fn panel_outer_frame(t: &Tokens, left_pad: f32, right_pad: f32) -> egui::Frame {
    if t.bento_panels {
        egui::Frame::none()
            .fill(t.bg_sunken)
            .inner_margin(egui::Margin { left: left_pad, right: right_pad, top: 6.0, bottom: 6.0 })
    } else {
        egui::Frame::none().fill(t.bg_panel).inner_margin(egui::Margin::same(0.0))
    }
}

/// The preview is dark in both themes, like a lightbox: its backdrop stays
/// dark so it doesn't change how a picture looks, and everything drawn on it
/// (the top bar, the player controls, the side panel) takes the dark style
/// and tokens to stay readable. Popups opened from it keep the app's theme.
pub(crate) fn in_dark_viewer<R>(ui: &mut egui::Ui, f: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let prev_light = {
        let mut state = crate::lock(&ACTIVE_THEME);
        let prev = state.light;
        state.light = false;
        prev
    };
    ui.set_style(ui.ctx().style_of(egui::Theme::Dark));
    let out = f(ui);
    crate::lock(&ACTIVE_THEME).light = prev_light;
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

/// Fonts once, then both themes' styles for the resolved dark/light token pair and density.
pub fn apply_theme_tokens(ctx: &egui::Context, dark: Tokens, light: Tokens, density: UiDensity) {
    load_fonts(ctx);
    {
        let mut state = crate::lock(&ACTIVE_THEME);
        state.dark = dark;
        state.light_tokens = light;
    }
    for (theme, tok, palette) in [(egui::Theme::Dark, dark, MOCHA), (egui::Theme::Light, light, LATTE)] {
        let mut style = (*ctx.style_of(theme)).clone();
        catppuccin_egui::set_style_theme(&mut style, palette);
        brand(&mut style, &tok, density);
        ctx.set_style_of(theme, style);
    }
}

/// Convenience wrapper for applying a built-in preset directly.
pub fn apply_theme(ctx: &egui::Context, preset: ThemePreset, density: UiDensity, accent_override: Option<[u8; 3]>) {
    let dark = apply_accent(*preset_tokens(preset, false), accent_override, false);
    let light = apply_accent(*preset_tokens(preset, true), accent_override, true);
    apply_theme_tokens(ctx, dark, light, density);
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
    let chinese_fallback = ["msjh.ttc", "msyh.ttc"];
    let main = read(cjk_fonts(lang));
    // Japanese and Korean system fonts omit many Traditional/Simplified Chinese
    // characters found in user filenames; load a Chinese fallback before Hangul
    // so Chinese names don't drop down to Malgun Gothic with mismatched baselines.
    let zh_fallback = matches!(lang, crate::i18n::Lang::Ja | crate::i18n::Lang::Ko)
        .then(|| read(&chinese_fallback))
        .flatten();
    let korean = (lang != crate::i18n::Lang::Ko).then(|| read(&hangul)).flatten();
    for (name, bytes) in [("cjk", main), ("cjk_zh", zh_fallback), ("hangul", korean)] {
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
        Lang::ZhTw | Lang::En => &["msjh.ttc", "msyh.ttc", "mingliu.ttc", "simsun.ttc", "meiryo.ttc", "YuGothM.ttc", MAC, LINUX],
        Lang::ZhCn => &["msyh.ttc", "simsun.ttc", "msjh.ttc", "mingliu.ttc", "meiryo.ttc", "YuGothM.ttc", MAC, LINUX],
        // Meiryo has clean baseline metrics in ab_glyph/egui on Windows, unlike YuGothM.ttc.
        Lang::Ja => &["meiryo.ttc", "YuGothM.ttc", "msgothic.ttc", "msjh.ttc", "msyh.ttc", MAC, LINUX],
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
        assert_eq!(cjk_fonts(Lang::Ja)[0], "meiryo.ttc");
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
        assert!(preset_tokens(ThemePreset::TactileBento, false).bento_panels);
        assert_eq!(preset_tokens(ThemePreset::TactileBento, false).sidebar_style, SidebarActiveStyle::SolidPill);
        assert_eq!(preset_tokens(ThemePreset::MujiWarm, false).card_frame, CardFrameStyle::Elevated);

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
    }

    #[test]
    fn custom_json_theme_round_trips_inherits_base_and_rejects_bad_inputs() {
        let dir = std::env::temp_dir().join(format!("orangelink-themes-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();

        let spec = ThemeSpec::from_tokens_pair(
            "sunset-bento".into(),
            "Sunset\u{202E} Bento\n".into(),
            Some("Warm\u{0007} sunset".into()),
            ThemePreset::TactileBento,
            *preset_tokens(ThemePreset::TactileBento, false),
            *preset_tokens(ThemePreset::TactileBento, true),
        );
        let path = dir.join("sunset-bento.json");
        save_theme_spec_atomic(&path, &spec).unwrap();
        let (themes, warnings) = load_custom_themes_from(&dir);
        assert!(warnings.is_empty(), "warnings: {warnings:?}");
        assert_eq!(themes.len(), 1);
        assert_eq!(themes[0].id, "sunset-bento");
        assert_eq!(themes[0].name, "Sunset Bento");
        assert_eq!(themes[0].subtitle, "Warm sunset");
        assert!(themes[0].dark.bento_panels);

        // Partial JSON inherits from `base` and enforces neutral viewer backdrop.
        let partial = dir.join("partial.json");
        std::fs::write(
            &partial,
            r##"{"schema_version":1,"id":"my-partial","name":"Partial","base":"MujiWarm","dark":{"accent":"#FF6600"}}"##,
        )
        .unwrap();
        let loaded = load_custom_theme_file(&partial).unwrap();
        assert_eq!(loaded.dark.accent, Color32::from_rgb(255, 102, 0));
        assert_eq!(loaded.dark.card_frame, CardFrameStyle::Elevated);
        assert_eq!(loaded.dark.bg_viewer, gray(16));

        // Invalid hex color and out-of-range rounding return Err rather than panicking.
        let bad_hex = dir.join("bad-hex.json");
        std::fs::write(&bad_hex, r#"{"schema_version":1,"name":"Bad","dark":{"accent":"not-a-color"}}"#).unwrap();
        assert!(load_custom_theme_file(&bad_hex).is_err());

        let bad_round = dir.join("bad-round.json");
        std::fs::write(&bad_round, r#"{"schema_version":1,"name":"BadR","surface":{"rounding":99.0}}"#).unwrap();
        assert!(load_custom_theme_file(&bad_round).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
