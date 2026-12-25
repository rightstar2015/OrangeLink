use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum ThemeSetting {
    #[default]
    Dark,
    Light,
    System,
}

/// Visual style preset paired with `ThemeSetting` (Dark / Light / System).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemePreset {
    #[default]
    TactileBento,
    ClassicOrange,
    MujiWarm,
    MatchaStudio,
    MonochromePro,
    MistBlue,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 6] = [
        ThemePreset::TactileBento,
        ThemePreset::ClassicOrange,
        ThemePreset::MujiWarm,
        ThemePreset::MatchaStudio,
        ThemePreset::MonochromePro,
        ThemePreset::MistBlue,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemePreset::TactileBento => t!("模組便當盒"),
            ThemePreset::ClassicOrange => t!("經典橘色"),
            ThemePreset::MujiWarm => t!("柔和無印風"),
            ThemePreset::MatchaStudio => t!("靜謐抹茶"),
            ThemePreset::MonochromePro => t!("專業暗房"),
            ThemePreset::MistBlue => t!("晨霧藍"),
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            ThemePreset::TactileBento => t!("圓角浮島・清晰分區"),
            ThemePreset::ClassicOrange => t!("中性灰底・品牌暖橘"),
            ThemePreset::MujiWarm => t!("溫潤紙感・浮起卡片"),
            ThemePreset::MatchaStudio => t!("淡雅灰綠・護眼舒緩"),
            ThemePreset::MonochromePro => t!("純淨灰階・零色偏"),
            ThemePreset::MistBlue => t!("清爽霧藍・極簡畫廊"),
        }
    }
}

/// Spacing and padding density for controls and panels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UiDensity {
    Compact,
    #[default]
    Standard,
    Comfortable,
}

impl UiDensity {
    pub const ALL: [UiDensity; 3] = [UiDensity::Compact, UiDensity::Standard, UiDensity::Comfortable];

    pub fn label(self) -> &'static str {
        match self {
            UiDensity::Compact => t!("緊湊"),
            UiDensity::Standard => t!("標準"),
            UiDensity::Comfortable => t!("寬鬆"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
pub enum ViewMode {
    #[default]
    Grid,
    /// Rows of equal height, images keep their aspect ratio.
    Justified,
    List,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum ImportMode {
    #[default]
    Ask,
    Copy,
    Link,
}

/// Per-user app settings, stored in %APPDATA%\OrangeLink\config.json.
/// A category of the settings window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SettingsPage {
    #[default]
    General,
    Appearance,
    ImportDelete,
    Preview,
    Highlights,
    ExternalApps,
    Extensions,
    Integration,
    Tools,
    Advanced,
    About,
}

impl SettingsPage {
    pub const ALL: [SettingsPage; 11] = [
        SettingsPage::General,
        SettingsPage::Appearance,
        SettingsPage::ImportDelete,
        SettingsPage::Preview,
        SettingsPage::Highlights,
        SettingsPage::ExternalApps,
        SettingsPage::Extensions,
        SettingsPage::Integration,
        SettingsPage::Tools,
        SettingsPage::Advanced,
        SettingsPage::About,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SettingsPage::General => t!("一般"),
            SettingsPage::Appearance => t!("外觀與主題"),
            SettingsPage::ImportDelete => t!("匯入與刪除"),
            SettingsPage::Preview => t!("預覽與播放"),
            SettingsPage::Highlights => t!("直播精華"),
            SettingsPage::ExternalApps => t!("外部程式"),
            SettingsPage::Extensions => t!("擴充套件"),
            SettingsPage::Integration => t!("整合"),
            SettingsPage::Tools => t!("工具"),
            SettingsPage::Advanced => t!("進階"),
            SettingsPage::About => t!("關於"),
        }
    }
}

/// The order of the preview's clip list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipSort {
    #[default]
    Start,
    Name,
    /// Highlight candidates' score, strongest first; others after, by time.
    Score,
}

/// What plays video and audio in the viewer and hover previews.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayEngine {
    /// Media Foundation, and FFmpeg for what it can't open.
    #[default]
    Auto,
    MediaFoundation,
    Ffmpeg,
}

impl PlayEngine {
    pub const ALL: [PlayEngine; 3] = [PlayEngine::Auto, PlayEngine::MediaFoundation, PlayEngine::Ffmpeg];

    pub fn label(self) -> &'static str {
        match self {
            PlayEngine::Auto => t!("自動"),
            PlayEngine::MediaFoundation => "Media Foundation",
            PlayEngine::Ffmpeg => "FFmpeg",
        }
    }
}

/// The video encoder clip exports use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoEncoder {
    /// NVENC when FFmpeg has it and the card takes it, otherwise x264.
    #[default]
    Auto,
    H264Nvenc,
    HevcNvenc,
    X264,
}

impl VideoEncoder {
    pub const ALL: [VideoEncoder; 4] = [VideoEncoder::Auto, VideoEncoder::H264Nvenc, VideoEncoder::HevcNvenc, VideoEncoder::X264];

    pub fn label(self) -> &'static str {
        match self {
            VideoEncoder::Auto => t!("自動"),
            VideoEncoder::H264Nvenc => t!("NVENC H.264（NVIDIA 顯卡）"),
            VideoEncoder::HevcNvenc => t!("NVENC HEVC／H.265（NVIDIA 顯卡）"),
            VideoEncoder::X264 => t!("x264（CPU）"),
        }
    }
}

/// What an export preset makes of a clip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportShape {
    /// Re-encoded at the source's frame.
    #[default]
    Original,
    /// Cropped to 9:16 around the clip's crop centre (landscape video only).
    Vertical,
    /// Streams copied: fastest and lossless, but the start lands on a keyframe.
    Copy,
    /// The sound alone, as m4a.
    AudioOnly,
}

impl ExportShape {
    pub const ALL: [ExportShape; 4] = [ExportShape::Original, ExportShape::Vertical, ExportShape::Copy, ExportShape::AudioOnly];

    pub fn label(self) -> &'static str {
        match self {
            ExportShape::Original => t!("原比例（重新編碼）"),
            ExportShape::Vertical => t!("直式 9:16"),
            ExportShape::Copy => t!("不重新編碼（最快）"),
            ExportShape::AudioOnly => t!("只要音訊（m4a）"),
        }
    }
}

/// Visual template for burnt-in and exported ASS subtitles.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum SubtitleStylePreset {
    /// White text with crisp black outline (classic YouTube / Shorts).
    #[default]
    ClassicOutline,
    /// White text inside a translucent dark pill box (`BorderStyle=3`).
    BoxedPill,
    /// Bright yellow bold text with thick dark outline (variety-show pop).
    VarietyPop,
    /// Clean cyan-tinted white text with dark navy outline.
    CleanCyan,
}

impl SubtitleStylePreset {
    pub const ALL: [SubtitleStylePreset; 4] = [
        SubtitleStylePreset::ClassicOutline,
        SubtitleStylePreset::BoxedPill,
        SubtitleStylePreset::VarietyPop,
        SubtitleStylePreset::CleanCyan,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SubtitleStylePreset::ClassicOutline => t!("經典白字黑邊"),
            SubtitleStylePreset::BoxedPill => t!("半透明黑底膠囊"),
            SubtitleStylePreset::VarietyPop => t!("綜藝亮黃粗邊"),
            SubtitleStylePreset::CleanCyan => t!("清爽青白字"),
        }
    }
}

/// A named way to export clips, picked from the clip menu.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportPreset {
    pub name: String,
    pub shape: ExportShape,
    /// Vertical: scale to 1080×1920 (otherwise the crop keeps the source's pixels).
    pub full_hd: bool,
    /// Loudness normalised to -14 LUFS (YouTube's reference), when re-encoding.
    pub loudnorm: bool,
    /// Where the file goes; None is the library's `captures` folder.
    pub folder: Option<PathBuf>,
    /// Import the file into the library afterwards.
    pub import: bool,
    /// Burn the item's subtitles into the picture (video, re-encoded).
    pub subtitles: bool,
    /// Overlay live chat messages (`.live_chat.json`) as a translucent top-right ASS box.
    #[serde(default)]
    pub chat_overlay: bool,
}

impl Default for ExportPreset {
    fn default() -> Self {
        Self { name: t!("新的預設組").into(), shape: ExportShape::Original, full_hd: true, loudnorm: false, folder: None, import: true, subtitles: false, chat_overlay: false }
    }
}

/// The preset the one-press export button uses: the last one used (by name)
/// if it is still there and fits (no 9:16 for audio), else the first that fits.
pub fn last_preset_index(presets: &[ExportPreset], last: Option<&str>, video: bool) -> Option<usize> {
    let fits = |p: &ExportPreset| video || p.shape != ExportShape::Vertical;
    last.and_then(|name| presets.iter().position(|p| p.name == name && fits(p))).or_else(|| presets.iter().position(fits))
}

pub fn default_export_presets() -> Vec<ExportPreset> {
    vec![
        ExportPreset { name: t!("原比例").into(), ..Default::default() },
        ExportPreset { name: t!("Shorts（1080×1920、-14 LUFS）").into(), shape: ExportShape::Vertical, loudnorm: true, ..Default::default() },
        ExportPreset { name: t!("Shorts 含字幕").into(), shape: ExportShape::Vertical, loudnorm: true, subtitles: true, ..Default::default() },
        ExportPreset { name: t!("快速剪下（不重新編碼）").into(), shape: ExportShape::Copy, ..Default::default() },
        ExportPreset { name: t!("只要音訊").into(), shape: ExportShape::AudioOnly, ..Default::default() },
    ]
}

/// Main window placement in logical points; `x`/`y` is the outer (frame) corner,
/// `w`/`h` the inner size. `ppp` is the scale it was saved at.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowGeom {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub maximized: bool,
    pub ppp: f32,
}

impl WindowGeom {
    /// True when the title bar would land on a connected monitor, so a window
    /// last closed on an unplugged screen doesn't open off-screen.
    pub fn on_screen(&self) -> bool {
        #[cfg(windows)]
        {
            use windows::Win32::{
                Foundation::POINT,
                Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONULL},
            };
            let pt = POINT { x: ((self.x + 80.0) * self.ppp) as i32, y: ((self.y + 12.0) * self.ppp) as i32 };
            #[allow(unsafe_code)]
            // SAFETY: takes a point by value and only returns a handle; nothing is borrowed.
            let monitor = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONULL) };
            !monitor.is_invalid()
        }
        #[cfg(not(windows))]
        true
    }
}

/// An extension the user added: its folder, the manifest they trusted, its options.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExtensionEntry {
    pub dir: PathBuf,
    /// SHA-256 of the manifest the user trusted; None until they do. A manifest
    /// that differs from it does not run.
    pub trusted: Option<String>,
    /// Off: kept, but not offered in the menus.
    pub enabled: bool,
    /// Option values the user picked, by `action.option`.
    pub options: std::collections::BTreeMap<String, bool>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ExternalApp {
    pub name: String,
    pub path: PathBuf,
}
