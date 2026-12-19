use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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
    ClassicOrange,
    MujiWarm,
    MatchaStudio,
    MonochromePro,
    MistBlue,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 5] = [
        ThemePreset::ClassicOrange,
        ThemePreset::MujiWarm,
        ThemePreset::MatchaStudio,
        ThemePreset::MonochromePro,
        ThemePreset::MistBlue,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemePreset::ClassicOrange => t!("經典橘色"),
            ThemePreset::MujiWarm => t!("柔和無印風"),
            ThemePreset::MatchaStudio => t!("靜謐抹茶"),
            ThemePreset::MonochromePro => t!("專業暗房"),
            ThemePreset::MistBlue => t!("晨霧藍"),
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            ThemePreset::ClassicOrange => t!("中性灰底・品牌暖橘"),
            ThemePreset::MujiWarm => t!("溫潤紙感・陶土原木"),
            ThemePreset::MatchaStudio => t!("淡雅灰綠・護眼舒緩"),
            ThemePreset::MonochromePro => t!("純淨灰階・零色偏"),
            ThemePreset::MistBlue => t!("清爽霧藍・現代工具"),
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
    pub const ALL: [SettingsPage; 10] = [
        SettingsPage::General,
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

/// Condition kind for automatic tagging and folder routing on import.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutoRuleMatch {
    /// Portrait / 9:16 images or videos (`height > width`).
    #[default]
    VerticalMedia,
    /// Landscape / 16:9 images or videos (`width > height`).
    LandscapeMedia,
    /// Short audio effects (`kind == Audio` and `duration < threshold_secs`).
    ShortAudioSfx,
    /// Longer music / BGM (`kind == Audio` and `duration >= threshold_secs`).
    LongAudioBgm,
    /// Source URL contains a domain/substring (case-insensitive, e.g. `pixiv`, `x.com`).
    UrlDomain,
    /// Item name or filename contains a keyword (case-insensitive).
    NameContains,
    /// Extension matches one of comma-separated values (e.g. `ttf,otf,ttc` or `cube`).
    ExtensionIs,
}

impl AutoRuleMatch {
    pub const ALL: [AutoRuleMatch; 7] = [
        AutoRuleMatch::VerticalMedia,
        AutoRuleMatch::LandscapeMedia,
        AutoRuleMatch::ShortAudioSfx,
        AutoRuleMatch::LongAudioBgm,
        AutoRuleMatch::UrlDomain,
        AutoRuleMatch::NameContains,
        AutoRuleMatch::ExtensionIs,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AutoRuleMatch::VerticalMedia => t!("直式畫面（9:16／高 > 寬）"),
            AutoRuleMatch::LandscapeMedia => t!("橫式畫面（寬 > 高）"),
            AutoRuleMatch::ShortAudioSfx => t!("短音效（長度小於秒數）"),
            AutoRuleMatch::LongAudioBgm => t!("長音訊／BGM（長度大於等於秒數）"),
            AutoRuleMatch::UrlDomain => t!("來源網址包含"),
            AutoRuleMatch::NameContains => t!("檔案名稱包含"),
            AutoRuleMatch::ExtensionIs => t!("副檔名符合（逗號分隔）"),
        }
    }

    pub fn uses_seconds(self) -> bool {
        matches!(self, AutoRuleMatch::ShortAudioSfx | AutoRuleMatch::LongAudioBgm)
    }

    pub fn uses_pattern(self) -> bool {
        matches!(self, AutoRuleMatch::UrlDomain | AutoRuleMatch::NameContains | AutoRuleMatch::ExtensionIs)
    }
}

/// User-configurable rule applied automatically when items enter the library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoImportRule {
    pub enabled: bool,
    pub condition: AutoRuleMatch,
    pub pattern: String,
    pub threshold_secs: f32,
    /// Optional target library folder name (matched case-insensitively or created).
    pub folder_name: String,
    /// Comma / `、` separated tags to attach automatically.
    pub tags_text: String,
}

impl Default for AutoImportRule {
    fn default() -> Self {
        Self {
            enabled: true,
            condition: AutoRuleMatch::VerticalMedia,
            pattern: String::new(),
            threshold_secs: 15.0,
            folder_name: String::new(),
            tags_text: "Shorts".into(),
        }
    }
}

impl AutoImportRule {
    pub fn parsed_tags(&self) -> Vec<String> {
        self.tags_text
            .split([',', '，', '、'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    }

    pub fn matches(&self, it: &crate::model::Item) -> bool {
        if !self.enabled {
            return false;
        }
        match self.condition {
            AutoRuleMatch::VerticalMedia => it.width > 0 && it.height > it.width,
            AutoRuleMatch::LandscapeMedia => it.height > 0 && it.width > it.height,
            AutoRuleMatch::ShortAudioSfx => {
                it.kind == crate::model::MediaKind::Audio
                    && it.duration.is_some_and(|d| d > 0.0 && d < self.threshold_secs.max(0.5) as f64)
            }
            AutoRuleMatch::LongAudioBgm => {
                it.kind == crate::model::MediaKind::Audio
                    && it.duration.is_some_and(|d| d >= self.threshold_secs.max(1.0) as f64)
            }
            AutoRuleMatch::UrlDomain => {
                let needle = self.pattern.trim().to_lowercase();
                !needle.is_empty() && it.url.to_lowercase().contains(&needle)
            }
            AutoRuleMatch::NameContains => {
                let needle = self.pattern.trim().to_lowercase();
                !needle.is_empty()
                    && (it.name.to_lowercase().contains(&needle) || it.file_name.to_lowercase().contains(&needle))
            }
            AutoRuleMatch::ExtensionIs => {
                let item_ext = it.ext.trim().trim_start_matches('.').to_ascii_lowercase();
                !item_ext.is_empty()
                    && self
                        .pattern
                        .split([',', '，', '、', ' '])
                        .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
                        .any(|e| !e.is_empty() && e == item_ext)
            }
        }
    }
}

pub fn preset_auto_rules() -> Vec<AutoImportRule> {
    vec![
        AutoImportRule {
            enabled: true,
            condition: AutoRuleMatch::VerticalMedia,
            pattern: String::new(),
            threshold_secs: 15.0,
            folder_name: String::new(),
            tags_text: "Shorts".into(),
        },
        AutoImportRule {
            enabled: true,
            condition: AutoRuleMatch::ShortAudioSfx,
            pattern: String::new(),
            threshold_secs: 15.0,
            folder_name: t!("音效").into(),
            tags_text: t!("音效").into(),
        },
        AutoImportRule {
            enabled: true,
            condition: AutoRuleMatch::LongAudioBgm,
            pattern: String::new(),
            threshold_secs: 45.0,
            folder_name: "BGM".into(),
            tags_text: "BGM".into(),
        },
        AutoImportRule {
            enabled: true,
            condition: AutoRuleMatch::ExtensionIs,
            pattern: "cube,3dl".into(),
            threshold_secs: 15.0,
            folder_name: "LUT".into(),
            tags_text: "LUT".into(),
        },
    ]
}

/// Smallest and largest thumbnail, for the slider and Ctrl+wheel.
pub const THUMB_SIZES: std::ops::RangeInclusive<f32> = 90.0..=420.0;

/// Every field has a serde default so older config files keep loading.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Bumped when a default changes meaning; see `migrate`.
    pub config_version: u32,
    pub last_library: Option<PathBuf>,
    pub recent: Vec<PathBuf>,
    pub thumb_size: f32,
    pub view_mode: ViewMode,
    /// Show filename labels and corner pills on grid/justified thumbnails (false = clean gallery mode).
    pub show_card_overlays: bool,
    /// Headers splitting the grid by date added, kind or size.
    pub group_by: crate::grouping::GroupBy,

    pub theme: ThemeSetting,
    pub theme_preset: ThemePreset,
    /// Optional custom accent RGB overriding the active theme preset's accent color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_override: Option<[u8; 3]>,
    pub ui_density: UiDensity,
    pub ui_scale: f32,
    /// The interface language; None follows Windows' display language.
    pub language: Option<crate::i18n::Lang>,

    pub import_mode: ImportMode,
    pub skip_duplicates: bool,
    pub import_into_current_folder: bool,

    /// Permanently deleting a linked (left-in-place) item also deletes the original file.
    /// Off by default: only the library entry is removed.
    pub delete_linked_originals: bool,
    /// When originals are deleted, send them to the Windows Recycle Bin instead of erasing.
    pub originals_to_recycle_bin: bool,

    /// Empty = look for ffmpeg/ffprobe on PATH.
    pub ffmpeg_dir: Option<PathBuf>,
    /// Double-clicking video/audio/other files opens them in the default app instead of the viewer.
    pub media_dblclick_external: bool,
    pub viewer_upscale: bool,
    /// Dragging thumbnails out of the window hands the files to other apps (Premiere, Explorer…).
    pub drag_out: bool,

    /// Programs offered under "Open with" (e.g. Premiere, Photoshop).
    pub external_apps: Vec<ExternalApp>,
    /// Extensions added from folders on this computer (see `crate::extension`).
    pub extensions: Vec<ExtensionEntry>,
    pub slideshow_secs: f32,
    /// Minutes between watch-folder scans.
    pub watch_interval_min: f32,

    /// Playback volume 0..1 (viewer and hover previews).
    pub volume: f32,
    /// Global mute toggle on the main toolbar (preserves `volume` and `hover_preview_sound`).
    #[serde(default)]
    pub muted: bool,
    /// Play GIF/video/audio when the cursor rests on an item.
    /// Searching looks through the whole library, not just the selected folder or tags.
    pub search_all: bool,
    pub hover_preview: bool,
    /// System-wide shortcut that brings the window up with the search box focused.
    pub hotkey_enabled: bool,
    pub hotkey: String,
    pub hover_preview_sound: bool,
    /// Media Foundation (GPU decoding) or FFmpeg for playback.
    pub play_engine: PlayEngine,
    /// Sidebar and inspector sections folded shut ("sidebar:標籤", "inspector:色彩"…).
    pub collapsed_sections: Vec<String>,
    pub clip_sort: ClipSort,
    /// The settings window opens on the category it showed last.
    pub settings_page: SettingsPage,
    /// The "FFmpeg is missing" bar over the grid was closed.
    pub ffmpeg_hint_dismissed: bool,
    /// Download a new version by itself and install it when OrangeLink closes.
    pub auto_update: bool,
    /// A release the 發現新版本 window was told to skip: it shows only as the
    /// status bar's badge, until a newer one comes out.
    pub skipped_update: Option<String>,
    /// The viewer shows an image's (or another file's) info panel beside it.
    pub viewer_info: bool,
    /// How long a wheel notch glides in the grid, 0..=100; 0 scrolls in steps.
    pub scroll_smoothness: u32,

    /// Local MCP server for AI assistants (127.0.0.1 only).
    pub mcp_enabled: bool,
    pub mcp_port: u16,
    /// Secret every MCP request must carry (`Authorization: Bearer`); generated on first use.
    pub mcp_token: String,
    /// Let AI tools change tags, folders, ratings, clips etc. Off until the user
    /// turns it on.
    pub mcp_allow_write: bool,
    /// Also let AI tools reach files: import (each import is confirmed in the
    /// window), capture frames, export clips, make subtitles. Needs `mcp_allow_write`.
    pub mcp_allow_files: bool,

    /// yt-dlp downloads: last folder, simple-mode format, what to do afterwards.
    pub ytdlp_dir: Option<PathBuf>,
    pub ytdlp_format: crate::ytdlp::OutFormat,
    pub ytdlp_import: bool,
    /// Import downloads in place (true) or copy them into the library.
    pub ytdlp_link: bool,
    pub ytdlp_chat: bool,
    pub ytdlp_chat_txt: bool,

    /// Where the main window was when it was last closed.
    pub window: Option<WindowGeom>,

    /// Local receiver for the browser extension (127.0.0.1, needs the pairing token).
    pub webclip_enabled: bool,
    pub webclip_port: u16,
    pub webclip_token: String,
    /// Largest file the browser extension may send, in GB.
    pub webclip_max_gb: u64,
    /// When set, only this extension (`chrome-extension://<id>`) may call.
    pub webclip_only_origin: Option<String>,

    /// After an import, offer a prompt for organizing the new items with AI.
    pub ai_import_hint: bool,

    /// Chat words that count extra towards a highlight (laughter and the like).
    pub chat_keywords: Vec<String>,
    /// Seconds kept before and after a highlight peak.
    pub highlight_before: f32,
    pub highlight_after: f32,
    /// At most this many candidates per find.
    pub highlight_max: usize,
    /// Candidates less than this many seconds apart become one.
    pub highlight_merge: f32,
    /// Clip exports: the video encoder and the presets in the clip menu.
    pub video_encoder: VideoEncoder,
    pub export_presets: Vec<ExportPreset>,
    /// The preset a clip was last written with (its name), for the one-press
    /// export button on each clip.
    pub last_export_preset: Option<String>,
    /// 匯出 Premiere XML: also lay the clips out on a sequence, a vertical one,
    /// and the seconds between clips.
    pub premiere_sequence: bool,
    pub premiere_vertical: bool,
    pub premiere_gap: f32,
    /// Burnt-in subtitles: font, size and distance from the bottom (% of the
    /// height), outline (px at 1080 high), and visual preset.
    pub burn_font: String,
    pub burn_size: f32,
    pub burn_margin: f32,
    pub burn_outline: f32,
    #[serde(default)]
    pub burn_preset: SubtitleStylePreset,
    /// The search box's list: the last searches, and pinned ones.
    pub recent_searches: Vec<String>,
    pub pinned_searches: Vec<String>,
    /// Drops of more files than this show counts and options first (0 = never).
    pub import_preview_min: usize,

    /// Preferred NLE target for the compatibility bridge (Premiere Pro, Resolve, AE…).
    pub nle_target: crate::nle::NleKind,
    /// How incoming clips are placed in the NLE (playhead, append, or bin only).
    pub nle_insert_mode: crate::nle::InsertMode,
    /// Starred system/library font identifiers (`postscript` or `path#face`) in the font browser.
    #[serde(default)]
    pub favorite_fonts: Vec<String>,
    /// When true, watch folders only auto-import known media, font, subtitle, PDF, and LUT formats.
    #[serde(default)]
    pub watch_media_whitelist: bool,
    /// Automatic folder/tag rules applied to newly imported items.
    #[serde(default)]
    pub auto_rules: Vec<AutoImportRule>,

    /// Speech to subtitles: model name and language code.
    pub whisper_model: String,
    pub whisper_language: String,

    /// config.json was there but couldn't be read (locked by antivirus, a sync
    /// tool, a permission problem). Its contents are unknown, so it is never
    /// replaced before a copy of it has been kept; see `save_to`.
    #[serde(skip)]
    pub unread_file: bool,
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

impl Config {
    /// Puts the settings of one category back to their defaults. Tokens, the
    /// library list and window placement are left alone.
    pub fn reset_page(&mut self, page: SettingsPage) {
        let d = Config::default();
        match page {
            SettingsPage::General => {
                self.theme = d.theme;
                self.theme_preset = d.theme_preset;
                self.accent_override = d.accent_override;
                self.ui_density = d.ui_density;
                self.ui_scale = d.ui_scale;
                self.language = d.language;
                self.scroll_smoothness = d.scroll_smoothness;
                self.drag_out = d.drag_out;
            }
            SettingsPage::ImportDelete => {
                self.import_mode = d.import_mode;
                self.skip_duplicates = d.skip_duplicates;
                self.import_into_current_folder = d.import_into_current_folder;
                self.watch_interval_min = d.watch_interval_min;
                self.watch_media_whitelist = d.watch_media_whitelist;
                self.auto_rules = d.auto_rules;
                self.delete_linked_originals = d.delete_linked_originals;
                self.originals_to_recycle_bin = d.originals_to_recycle_bin;
            }
            SettingsPage::Preview => {
                self.volume = d.volume;
                self.muted = d.muted;
                self.media_dblclick_external = d.media_dblclick_external;
                self.viewer_upscale = d.viewer_upscale;
                self.hover_preview = d.hover_preview;
                self.hover_preview_sound = d.hover_preview_sound;
                self.play_engine = d.play_engine;
                self.slideshow_secs = d.slideshow_secs;
            }
            SettingsPage::Highlights => {
                self.chat_keywords = d.chat_keywords;
                self.highlight_before = d.highlight_before;
                self.highlight_after = d.highlight_after;
                self.highlight_max = d.highlight_max;
                self.highlight_merge = d.highlight_merge;
                self.video_encoder = d.video_encoder;
                self.export_presets = d.export_presets;
                self.last_export_preset = d.last_export_preset;
                self.premiere_sequence = d.premiere_sequence;
                self.premiere_vertical = d.premiere_vertical;
                self.premiere_gap = d.premiere_gap;
                self.burn_font = d.burn_font;
                self.burn_size = d.burn_size;
                self.burn_margin = d.burn_margin;
                self.burn_outline = d.burn_outline;
                self.burn_preset = d.burn_preset;
            }
            SettingsPage::ExternalApps => self.external_apps = d.external_apps,
            // The extensions the user added and trusted are not settings with a default.
            SettingsPage::Extensions => {}
            SettingsPage::Integration => {
                self.mcp_enabled = d.mcp_enabled;
                self.mcp_port = d.mcp_port;
                self.mcp_allow_write = d.mcp_allow_write;
                self.mcp_allow_files = d.mcp_allow_files;
                self.ai_import_hint = d.ai_import_hint;
                self.hotkey_enabled = d.hotkey_enabled;
                self.hotkey = d.hotkey;
                self.webclip_enabled = d.webclip_enabled;
                self.webclip_port = d.webclip_port;
                self.webclip_max_gb = d.webclip_max_gb;
                self.webclip_only_origin = d.webclip_only_origin;
                self.nle_target = d.nle_target;
                self.nle_insert_mode = d.nle_insert_mode;
            }
            SettingsPage::Tools => {
                self.ffmpeg_dir = d.ffmpeg_dir;
                self.whisper_model = d.whisper_model;
                self.whisper_language = d.whisper_language;
            }
            SettingsPage::Advanced => {
                self.auto_update = d.auto_update;
                self.skipped_update = d.skipped_update;
                self.collapsed_sections = d.collapsed_sections;
                self.viewer_info = d.viewer_info;
                self.clip_sort = d.clip_sort;
            }
            SettingsPage::About => {}
        }
    }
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

impl Default for Config {
    fn default() -> Self {
        Self {
            config_version: CONFIG_VERSION,
            last_library: None,
            recent: Vec::new(),
            thumb_size: 180.0,
            view_mode: ViewMode::Grid,
            show_card_overlays: true,
            group_by: crate::grouping::GroupBy::None,
            theme: ThemeSetting::Dark,
            theme_preset: ThemePreset::ClassicOrange,
            accent_override: None,
            ui_density: UiDensity::Standard,
            ui_scale: 1.0,
            language: None,
            import_mode: ImportMode::Ask,
            skip_duplicates: true,
            import_into_current_folder: true,
            delete_linked_originals: false,
            originals_to_recycle_bin: true,
            ffmpeg_dir: None,
            media_dblclick_external: false,
            viewer_upscale: false,
            drag_out: true,
            external_apps: Vec::new(),
            extensions: Vec::new(),
            slideshow_secs: 3.0,
            watch_interval_min: 1.0,
            volume: 0.8,
            muted: false,
            search_all: false,
            hover_preview: true,
            hotkey_enabled: true,
            hotkey: crate::hotkey::DEFAULT.to_string(),
            hover_preview_sound: true,
            play_engine: PlayEngine::Auto,
            scroll_smoothness: 50,
            collapsed_sections: Vec::new(),
            clip_sort: ClipSort::Start,
            settings_page: SettingsPage::General,
            ffmpeg_hint_dismissed: false,
            auto_update: true,
            skipped_update: None,
            viewer_info: true,
            mcp_enabled: false,
            mcp_port: 47821,
            mcp_token: String::new(),
            mcp_allow_write: false,
            mcp_allow_files: false,
            ytdlp_dir: None,
            ytdlp_format: crate::ytdlp::OutFormat::Mp4,
            ytdlp_import: true,
            ytdlp_link: true,
            ytdlp_chat: true,
            ytdlp_chat_txt: true,
            window: None,
            webclip_enabled: false,
            webclip_port: 47822,
            webclip_token: String::new(),
            webclip_max_gb: crate::webclip::DEFAULT_MAX_GB,
            webclip_only_origin: None,
            ai_import_hint: true,
            chat_keywords: ["草", "www", "笑死", "哈哈", "XD", "lol", "kusa", "8888"].map(String::from).to_vec(),
            highlight_before: 20.0,
            highlight_after: 10.0,
            highlight_max: 20,
            highlight_merge: 10.0,
            premiere_sequence: true,
            premiere_vertical: false,
            premiere_gap: 0.0,
            burn_font: "Microsoft JhengHei".into(),
            burn_size: 4.0,
            burn_margin: 15.0,
            burn_outline: 3.0,
            burn_preset: SubtitleStylePreset::ClassicOutline,
            recent_searches: Vec::new(),
            pinned_searches: Vec::new(),
            import_preview_min: 20,
            video_encoder: VideoEncoder::Auto,
            export_presets: default_export_presets(),
            last_export_preset: None,
            nle_target: crate::nle::NleKind::PremierePro,
            nle_insert_mode: crate::nle::InsertMode::AtPlayhead,
            favorite_fonts: Vec::new(),
            watch_media_whitelist: false,
            auto_rules: Vec::new(),
            whisper_model: "small".into(),
            whisper_language: "auto".into(),
            unread_file: false,
        }
    }
}

/// Copies an unreadable config to `config.broken.json` (or a numbered name when that
/// already holds something else). The same bytes already kept aren't copied again.
fn keep_broken(path: &Path, bytes: &[u8]) -> Option<PathBuf> {
    let dir = path.parent()?;
    for n in 0..100 {
        let name = if n == 0 { "config.broken.json".to_string() } else { format!("config.broken-{n}.json") };
        let p = dir.join(name);
        match std::fs::read(&p) {
            Ok(old) if old == bytes => return Some(p),
            Ok(_) => continue,
            Err(_) => return std::fs::write(&p, bytes).ok().map(|_| p),
        }
    }
    None
}

fn config_path() -> Option<PathBuf> {
    // Tests never read or write the user's real config (an App dropped in a
    // test saves its config); they use save_to and load_from with a path.
    if cfg!(test) {
        return None;
    }
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("OrangeLink").join("config.json"))
}

const CONFIG_VERSION: u32 = 4;

/// Why the config file couldn't be read this run, and where the original was kept.
static LOAD_PROBLEM: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Set when config.json existed but couldn't be read; the app says so once.
pub fn load_problem() -> Option<&'static str> {
    LOAD_PROBLEM.get().map(String::as_str)
}

impl Config {
    pub fn load() -> Self {
        let Some(path) = config_path() else { return Self::loaded(Self::default()) };
        let (config, problem) = Self::load_from(&path);
        if let Some(p) = problem {
            crate::log::error("config", &p);
            let _ = LOAD_PROBLEM.set(p);
        }
        config
    }

    /// No file is a first start. A file that doesn't parse (damaged, or written by a
    /// newer version) is copied aside before the defaults are used, since the next
    /// save would replace it: its tokens, libraries and presets stay recoverable.
    fn load_from(path: &Path) -> (Self, Option<String>) {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Self::loaded(Self::default()), None),
            Err(e) => {
                let config = Self { unread_file: true, ..Self::loaded(Self::default()) };
                return (config, Some(t!("無法讀取設定檔 {n}：{e}，這次使用預設值；原檔在能讀取並另存一份之前不會被覆蓋", n = path.display(), e)));
            }
        };
        match serde_json::from_slice::<Self>(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)) {
            Ok(c) => (Self::loaded(c), None),
            Err(e) => {
                let kept = keep_broken(path, &bytes);
                let kept = kept.map_or_else(|| t!("（備份原檔失敗）").to_string(), |k| t!("原檔已保留為 {path}", path = k.display()));
                (Self::loaded(Self::default()), Some(t!("設定檔格式錯誤（{e}），改用預設設定；{kept}", e, kept)))
            }
        }
    }

    fn loaded(mut config: Self) -> Self {
        config.migrate();
        config
    }

    fn migrate(&mut self) {
        if self.config_version < 2 {
            // v1 shipped with "delete linked originals" on by default; v2 keeps originals.
            self.delete_linked_originals = false;
        }
        if self.config_version < 3 {
            // v3 added in-app playback, so double-click previews media by default.
            self.media_dblclick_external = false;
        }
        if self.config_version < 4 {
            // v4 added interface languages. Earlier installs were in Traditional
            // Chinese and stay in it; a new install follows Windows.
            self.language.get_or_insert(crate::i18n::Lang::ZhTw);
        }
        self.config_version = CONFIG_VERSION;
    }

    pub fn save(&mut self) {
        if let Some(path) = config_path() {
            let _ = self.save_to(&path);
        }
    }

    /// Through a temp file, so a crash or power cut never leaves a half-written
    /// config; and not at all when nothing changed (every start saves). Returns
    /// whether it wrote.
    ///
    /// A file that couldn't be read at start holds settings this run never saw:
    /// it is copied aside first, and while it still can't be read it isn't
    /// replaced at all.
    fn save_to(&mut self, path: &Path) -> anyhow::Result<bool> {
        if self.unread_file {
            match std::fs::read(path) {
                Ok(bytes) => {
                    if keep_broken(path, &bytes).is_none() {
                        return Ok(false);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Ok(false),
            }
            self.unread_file = false;
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        crate::library::write_json_if_changed(path, self)
    }

    pub fn remember(&mut self, lib: &Path) {
        self.last_library = Some(lib.to_path_buf());
        self.recent.retain(|p| p != lib);
        self.recent.insert(0, lib.to_path_buf());
        self.recent.truncate(8);
    }

    /// Effective viewer playback volume (`0.0` while globally muted).
    pub fn effective_volume(&self) -> f32 {
        if self.muted { 0.0 } else { self.volume.clamp(0.0, 1.0) }
    }

    /// Effective hover-preview volume (`0.0` when globally muted or hover sound is turned off).
    pub fn effective_hover_volume(&self) -> f32 {
        if self.muted || !self.hover_preview_sound { 0.0 } else { self.volume.clamp(0.0, 1.0) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pictures in the viewer had no info panel: their tags and notes were a
    /// trip back to the library away. A config from before it shows the panel.
    #[test]
    fn the_viewer_shows_a_pictures_info_panel_unless_hidden() {
        let old: Config = serde_json::from_str("{}").unwrap();
        assert!(old.viewer_info);
        let hidden: Config = serde_json::from_str(r#"{"viewer_info": false}"#).unwrap();
        assert!(!hidden.viewer_info);
    }

    #[test]
    fn global_mute_silences_both_players_without_losing_volume_or_hover_preference() {
        let mut c = Config { volume: 0.75, muted: false, hover_preview_sound: false, ..Config::default() };
        assert_eq!(c.effective_volume(), 0.75);
        assert_eq!(c.effective_hover_volume(), 0.0, "hover sound preference stays off independently");
        c.muted = true;
        assert_eq!(c.effective_volume(), 0.0, "global mute silences main player too");
        assert_eq!(c.effective_hover_volume(), 0.0);
        c.muted = false;
        assert_eq!(c.effective_volume(), 0.75, "original volume preserved after unmuting");
    }

    #[test]
    fn auto_import_rules_match_orientation_audio_duration_domain_and_extension() {
        let mk = |kind: &str, ext: &str, w: u32, h: u32, dur: Option<f64>, url: &str| -> crate::model::Item {
            serde_json::from_value(serde_json::json!({
                "id": "x", "name": "Hit_SFX", "file_name": format!("Hit_SFX.{ext}"), "ext": ext, "kind": kind,
                "size": 1, "width": w, "height": h, "duration": dur, "url": url, "added_at": 0, "modified_at": 0
            }))
            .unwrap()
        };
        let presets = preset_auto_rules();
        let vertical_vid = mk("video", "mp4", 1080, 1920, Some(30.0), "");
        assert!(presets[0].matches(&vertical_vid));

        let sfx = mk("audio", "wav", 0, 0, Some(2.5), "");
        assert!(presets[1].matches(&sfx) && !presets[2].matches(&sfx));

        let bgm = mk("audio", "mp3", 0, 0, Some(120.0), "");
        assert!(presets[2].matches(&bgm) && !presets[1].matches(&bgm));

        let lut = mk("other", "cube", 0, 0, None, "");
        assert!(presets[3].matches(&lut));

        let url_rule = AutoImportRule { condition: AutoRuleMatch::UrlDomain, pattern: "pixiv.net".into(), ..Default::default() };
        let art = mk("image", "png", 1000, 1000, None, "https://www.pixiv.net/artworks/123");
        assert!(url_rule.matches(&art));
    }

    #[test]
    fn the_one_press_export_uses_the_last_preset_that_still_fits() {
        let presets = default_export_presets();
        let vertical = presets.iter().position(|p| p.shape == ExportShape::Vertical).unwrap();
        let name = presets[vertical].name.clone();
        assert_eq!(last_preset_index(&presets, Some(&name), true), Some(vertical));
        assert_ne!(last_preset_index(&presets, Some(&name), false), Some(vertical), "no 9:16 for audio");
        assert_eq!(last_preset_index(&presets, Some("刪掉的預設組"), true), Some(0), "a removed one: the first");
        assert_eq!(last_preset_index(&presets, None, true), Some(0));
        assert_eq!(last_preset_index(&[], None, true), None);
    }

    #[test]
    fn resetting_a_category_leaves_the_others_and_the_tokens() {
        let mut c = Config { volume: 0.1, ui_scale: 1.5, mcp_port: 1234, mcp_token: "secret".into(), ..Config::default() };
        c.reset_page(SettingsPage::Preview);
        assert_eq!(c.volume, Config::default().volume);
        assert_eq!(c.ui_scale, 1.5, "another category is untouched");
        c.reset_page(SettingsPage::Integration);
        assert_eq!(c.mcp_port, Config::default().mcp_port);
        assert_eq!(c.mcp_token, "secret", "tokens are never reset");
        // Every category has a name.
        assert!(SettingsPage::ALL.iter().all(|p| !p.label().is_empty()));
    }

    #[test]
    fn an_earlier_install_stays_in_traditional_chinese_and_a_new_one_follows_windows() {
        use crate::i18n::Lang;
        let old: Config = serde_json::from_str(r#"{"config_version": 3, "theme": "Light"}"#).unwrap();
        assert_eq!(Config::loaded(old).language, Some(Lang::ZhTw));
        let picked: Config = serde_json::from_str(r#"{"config_version": 4, "language": "Ja"}"#).unwrap();
        assert_eq!(Config::loaded(picked).language, Some(Lang::Ja));
        let system: Config = serde_json::from_str(r#"{"config_version": 4, "language": null}"#).unwrap();
        assert_eq!(Config::loaded(system).language, None);
        assert_eq!(Config::default().language, None, "a first start follows Windows");
    }

    #[test]
    fn unreadable_config_is_kept_aside() {
        let dir = std::env::temp_dir().join(format!("orangelink-config-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");

        let (c, problem) = Config::load_from(&path);
        assert!(problem.is_none(), "no file is a first start");
        assert_eq!(c.config_version, CONFIG_VERSION);

        std::fs::write(&path, b"{\"mcp_token\": \"abc\", \"recent\": [").unwrap();
        let (c, problem) = Config::load_from(&path);
        assert!(problem.unwrap().contains("config.broken.json"));
        assert!(c.mcp_token != "abc", "defaults are used");
        assert_eq!(std::fs::read(dir.join("config.broken.json")).unwrap(), std::fs::read(&path).unwrap());
        Config::load_from(&path);
        assert!(!dir.join("config.broken-1.json").exists(), "the same broken file is kept once");

        std::fs::write(&path, b"not json").unwrap();
        Config::load_from(&path);
        assert_eq!(std::fs::read(dir.join("config.broken-1.json")).unwrap(), b"not json", "another broken file doesn't replace the first");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_config_that_could_not_be_read_is_not_replaced_by_the_defaults() {
        let dir = std::env::temp_dir().join(format!("orangelink-config-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A directory where the file should be: reading fails with something
        // other than NotFound, like a file locked by antivirus.
        let path = dir.join("config.json");
        std::fs::create_dir_all(&path).unwrap();
        let (mut c, problem) = Config::load_from(&path);
        assert!(problem.is_some());
        c.webclip_port = 50003;
        assert!(!c.save_to(&path).unwrap(), "a file that can't be read isn't replaced");
        assert!(path.is_dir());

        // Readable again later: the original is kept aside before the first save.
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, b"{\"mcp_token\": \"keep me\"}").unwrap();
        assert!(c.save_to(&path).unwrap());
        assert_eq!(std::fs::read(dir.join("config.broken.json")).unwrap(), b"{\"mcp_token\": \"keep me\"}");
        c.webclip_port = 50004;
        assert!(c.save_to(&path).unwrap());
        assert!(!dir.join("config.broken-1.json").exists(), "only the unread original is kept, once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_replaces_the_file_whole() {
        let dir = std::env::temp_dir().join(format!("orangelink-config-{}", crate::model::new_id()));
        let path = dir.join("config.json");
        let mut c = Config { webclip_port: 50001, ..Default::default() };
        assert!(c.save_to(&path).unwrap());
        assert!(!c.save_to(&path).unwrap(), "nothing changed: the file is left alone");
        c.webclip_port = 50002;
        assert!(c.save_to(&path).unwrap());
        let back: Config = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(back.webclip_port, 50002);
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names, vec![std::ffi::OsString::from("config.json")], "no temp file left behind");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn theme_preset_and_density_default_for_old_configs() {
        let old: Config = serde_json::from_str(r#"{"theme":"Light"}"#).unwrap();
        assert_eq!(old.theme_preset, ThemePreset::ClassicOrange);
        assert_eq!(old.ui_density, UiDensity::Standard);

        let mut c = Config { theme_preset: ThemePreset::MujiWarm, ui_density: UiDensity::Comfortable, ..Default::default() };
        c.reset_page(SettingsPage::General);
        assert_eq!(c.theme_preset, ThemePreset::ClassicOrange);
        assert_eq!(c.ui_density, UiDensity::Standard);
        assert!(old.show_card_overlays, "old configs keep thumbnail overlays enabled by default");
        let clean: Config = serde_json::from_str(r#"{"show_card_overlays":false}"#).unwrap();
        assert!(!clean.show_card_overlays);
    }
}
