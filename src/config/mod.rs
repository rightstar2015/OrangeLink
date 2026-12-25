mod auto_rules;
mod storage;
mod types;

pub use auto_rules::{preset_auto_rules, AutoImportRule, AutoRuleMatch};
pub use storage::{load_problem, themes_dir};
pub use types::*;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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
    /// Optional custom JSON theme ID (from `%APPDATA%\OrangeLink\themes\*.json`).
    /// When `Some`, overrides `theme_preset` if that custom theme is loaded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_theme_id: Option<String>,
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

impl Config {
    /// Puts the settings of one category back to their defaults. Tokens, the
    /// library list and window placement are left alone.
    pub fn reset_page(&mut self, page: SettingsPage) {
        let d = Config::default();
        match page {
            SettingsPage::General => {
                self.language = d.language;
                self.scroll_smoothness = d.scroll_smoothness;
                self.drag_out = d.drag_out;
            }
            SettingsPage::Appearance => {
                self.theme = d.theme;
                self.theme_preset = d.theme_preset;
                self.custom_theme_id = d.custom_theme_id;
                self.accent_override = d.accent_override;
                self.ui_density = d.ui_density;
                self.ui_scale = d.ui_scale;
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

impl Default for Config {
    fn default() -> Self {
        Self {
            config_version: storage::CONFIG_VERSION,
            last_library: None,
            recent: Vec::new(),
            thumb_size: 180.0,
            view_mode: ViewMode::Grid,
            show_card_overlays: true,
            group_by: crate::grouping::GroupBy::None,
            theme: ThemeSetting::Dark,
            theme_preset: ThemePreset::TactileBento,
            custom_theme_id: None,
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

impl Config {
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
        assert_eq!(c.config_version, storage::CONFIG_VERSION);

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
        assert_eq!(old.theme_preset, ThemePreset::TactileBento);
        assert_eq!(old.custom_theme_id, None);
        assert_eq!(old.ui_density, UiDensity::Standard);

        let mut c = Config {
            theme_preset: ThemePreset::MujiWarm,
            custom_theme_id: Some("my-theme".into()),
            ui_density: UiDensity::Comfortable,
            ..Default::default()
        };
        c.reset_page(SettingsPage::Appearance);
        assert_eq!(c.theme_preset, ThemePreset::TactileBento);
        assert_eq!(c.custom_theme_id, None);
        assert_eq!(c.ui_density, UiDensity::Standard);
        assert!(old.show_card_overlays, "old configs keep thumbnail overlays enabled by default");
        let clean: Config = serde_json::from_str(r#"{"show_card_overlays":false}"#).unwrap();
        assert!(!clean.show_card_overlays);
    }

    #[test]
    fn v1_config_migrates_safely_through_all_versions() {
        use crate::i18n::Lang;
        let old: Config = serde_json::from_str(r#"{"config_version": 1, "delete_linked_originals": true, "media_dblclick_external": true}"#).unwrap();
        let migrated = Config::loaded(old);
        assert_eq!(migrated.config_version, storage::CONFIG_VERSION);
        assert!(!migrated.delete_linked_originals);
        assert!(!migrated.media_dblclick_external);
        assert_eq!(migrated.language, Some(Lang::ZhTw));
    }

    #[test]
    fn utf8_bom_config_loads_without_marking_broken() {
        let dir = std::env::temp_dir().join(format!("orangelink-config-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let mut bytes = b"\xEF\xBB\xBF".to_vec();
        bytes.extend_from_slice(br#"{"config_version": 4, "webclip_port": 50009}"#);
        std::fs::write(&path, &bytes).unwrap();

        let (c, problem) = Config::load_from(&path);
        assert!(problem.is_none());
        assert_eq!(c.webclip_port, 50009);
        assert!(!dir.join("config.broken.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
