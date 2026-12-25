mod actions;
mod clip_export;
mod dialogs_apply;
mod drag_drop;
mod duplicates;
mod extensions;
mod ai_log;
mod file_jobs;
pub use file_jobs::ImageExportFormat;
mod filter;
mod highlights;
mod import_loop;
mod integrity;
pub use integrity::IntegrityFix;
mod history;
pub mod jobs;
mod keys;
mod library_session;
mod lifecycle;
mod mcp_tools;
mod media_math;
mod palette;
pub mod tools_check;
mod pdf_view;
mod scrub;
mod services;
mod types;
mod undo;
mod smart_edit;
pub mod state;
pub mod subtitle_edit;
mod subtitle_index;
mod thumbs;
mod viewer;
mod watch_folders;
mod whisper_ui;
mod ytdlp_ui;

use crate::path_norm::{sanitize_file_name, unique_path};
use media_math::{lru_victims, split_by_contents};
pub use media_math::{clip_from_marks, crop_9x16, neighbour_clip};
use crate::{
    config::{Config, ImportMode, ThemePreset, ThemeSetting, UiDensity},
    imaging::{self, color_distance},
    importer::{self, ImportEvent, ImportOptions},
    library::{Library, LibraryLock, Originals},
    loader::{Kind, Loader},
    media,
    model::{Item, MediaKind, SavedFilter, WatchFolder},
};
use eframe::egui;
#[cfg(test)]
use dialogs_apply::{delete_message, originals_policy};
use drag_drop::{key_down, show_in_explorer};
use filter::{in_view, Criteria};
use import_loop::{ImportRequest, ImportRun, LinkTo, WebSource};
pub use state::{FullImage, InlineEdit, Reply, Service};
pub use highlights::{candidates_ui, is_candidate};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Receiver,
        Arc,
    },
};

pub use services::UpdateState;
use services::log_ffmpeg_choice;
pub use types::{
    looks_like_error, Action, ClipUi, Confirmed, Dialog, DragFiles, DragFolder, DragIds,
    DragSmart, HoverPreview, IdsSource, JustifiedLayout, JustifiedRow, MediaTask, MetaCopy,
    MultiSummary, SortKey, Subtitles, ThumbCache, Toast, Toasts, View, Viewer, ViewerTab,
};
use types::{
    ClipExports, DupSearch, ImportLinks, Launch, LibOpened, Thumb,
    ViewKey, SMART_COUNT_DELAY, THUMB_BYTES, TOAST_MAX, TOAST_SECS, VIEWER_SETTLE,
};


pub struct App {
    pub config: Config,
    pub lib: Option<Library>,
    loader: Loader,
    pub thumbs: ThumbCache,
    /// When each running job was first seen and how far along, for the time left.
    job_clock: HashMap<jobs::JobKind, (f64, f32)>,
    /// Since when jobs have been running, for the toast when all are done.
    pub jobs_since: Option<f64>,
    /// The inspector's tag box takes the focus next frame.
    pub focus_tag: bool,
    /// The preview's full-size image or GIF frames: idle, loading, ready or failed.
    pub full: FullImage<egui::TextureHandle>,
    pub(crate) frame: u64,
    pub now: f64,

    pub view: View,
    pub search: String,
    pub tag_filter: Vec<String>,
    /// Any of these formats.
    pub ext_filter: Vec<String>,
    pub filter_open: bool,
    /// The custom colour being picked, applied only with 套用.
    pub color_draft: Option<[u8; 3]>,
    /// Formats in the library by kind, and the library revision they were counted at.
    pub format_cache: RefCell<(Option<u64>, crate::ui::FormatGroups)>,
    pub min_rating: u8,
    pub color_filter: Option<[u8; 3]>,
    pub orientation_filter: Option<crate::model::Orientation>,
    pub field_filter: Option<(String, String)>,
    pub field_filter_draft: (String, String),
    pub sort: SortKey,
    pub sort_desc: bool,

    pub selected: HashSet<String>,
    anchor: Option<String>,
    pub viewer: Option<Viewer>,
    pub pdf: Option<pdf_view::PdfView>,
    pub visible: Vec<String>,
    /// Runs of `visible` under a header each, when the grid is grouped.
    pub groups: Vec<crate::grouping::Group>,
    pub grid_cols: usize,
    pub grid_scroll: f32,
    pub grid_view_h: f32,
    /// After Ctrl+wheel: the item under the pointer, how far down its row the pointer
    /// was (0..1) and the pointer's height in the viewport, to keep it there.
    pub zoom_anchor: Option<(usize, f32, f32)>,
    pub scroll_to: Option<String>,
    /// Grid scroll offset to go back to (history), applied by the next grid frame.
    pub restore_scroll: Option<f32>,
    /// (when looked up, today's date) for date groups.
    today: (f64, chrono::NaiveDate),
    /// 匯出 Premiere XML asking about sequences, for these items.
    premiere_dialog: Option<Vec<String>>,
    /// A smart folder's conditions being edited: (id, draft).
    smart_edit: Option<(String, SavedFilter)>,
    pub history: history::History,

    /// The import under way, if any (only one runs at a time).
    import: Option<ImportRun>,
    /// Imports requested while another import is still running (drained on finish).
    import_queue: std::collections::VecDeque<ImportRequest>,

    pub toast: Toasts,
    pub dialog: Option<Dialog>,
    pub tag_input: String,
    /// The suggestion picked with the arrow keys under a tag box.
    pub tag_pick: Option<usize>,
    pub tag_search: String,
    /// The sidebar's 篩選資料夾 box.
    pub folder_search: String,
    /// Ctrl+K's box, while open.
    pub palette: Option<palette::Palette>,
    /// Tags, folders and field values copied from an item, to add to others.
    pub meta_clipboard: Option<MetaCopy>,
    /// 設定 →「工具」's check of FFmpeg, Whisper, yt-dlp and deno.
    pub tools_check: tools_check::ToolsCheck,
    /// Custom field values typed in the multi-selection panel, by field name.
    pub field_drafts: HashMap<String, String>,
    pub last_flush: f64,
    pub(crate) acts: RefCell<Vec<Action>>,

    pub show_settings: bool,
    /// What AI tools changed while OrangeLink has been open.
    ai_log: Vec<ai_log::AiEntry>,
    pub show_ai_log: bool,
    /// Permissions granted to AI assistants until OrangeLink closes.
    pub mcp_grant: ai_log::McpGrant,
    /// Slider value for UI scale; copied to the config when the drag ends.
    pub ui_scale_draft: f32,
    pub settings_search: String,
    pub show_shortcuts: bool,
    /// Server settings changed: when to apply them.
    pub settings_apply_at: Option<f64>,
    /// (library revision, count per smart folder id).
    /// Item counts per smart folder and the library revision they are for
    /// (`u64::MAX`: not counted yet).
    pub smart_counts: (u64, HashMap<String, usize>),
    /// The revision the counts are waiting to catch up with, and since when.
    smart_counts_due: (u64, f64),
    egui_ctx: egui::Context,
    /// A library being opened in the background.
    pub lib_loading: Option<(PathBuf, Receiver<LibOpened>)>,
    /// Keeps other OrangeLink windows from opening the same library.
    lib_lock: Option<LibraryLock>,
    /// Monotonically incremented whenever switching libraries so stale background tasks are dropped.
    pub(super) lib_epoch: u64,
    /// Imports requested before the library finished loading (command line):
    /// (the library they are for, the paths).
    pending_import: Option<(PathBuf, Vec<PathBuf>)>,
    /// The local servers and the launcher shortcut, each off, running or failed
    /// with the reason (see `state::Service`).
    pub mcp: Service<crate::mcp::McpServer>,
    pub web: Service<crate::webclip::WebServer>,
    /// The registered launcher shortcut and its spec.
    pub hotkey: Service<(String, crate::hotkey::Hotkey)>,
    /// The window came up through the shortcut: Enter / Esc in the search box send it back.
    pub summoned: bool,
    pub focus_search: bool,
    /// What files being imported are to be tied to.
    links: ImportLinks,
    pub player: Option<crate::player::Player>,
    /// Item under the cursor this frame (set while drawing).
    pub hover_now: Cell<Option<String>>,
    /// Minimum left width (with the search box at its minimum) and right width
    /// of the toolbar (last frame), used to decide whether they fit on one row.
    pub toolbar_w: (f32, f32),
    /// Width of the items to the right of the search box inside `toolbar_left`
    /// (last frame), used to size the search box without a hardcoded reserve.
    pub toolbar_after_search_w: f32,
    /// Drag-box selection: start point in content coordinates, and the selection
    /// kept underneath it (Ctrl/Shift add to the existing selection).
    pub marquee: Option<(egui::Pos2, HashSet<String>)>,
    /// Content-space rects of the cells drawn this frame (all frames of a drag-box).
    pub cell_rects: RefCell<HashMap<String, egui::Rect>>,
    /// Last measured height of the floating multi-selection action bar, so
    /// grid scrolling leaves enough room when it wraps onto multiple rows.
    pub action_bar_h: Cell<f32>,
    /// Screen position of the scrolled content's origin, set while drawing cells.
    pub cell_origin: Cell<egui::Pos2>,
    hover_since: (Option<String>, f64),
    pub preview: Option<HoverPreview>,
    /// System installed fonts browser state.
    pub installed_fonts: crate::ui::InstalledFontsState,
    /// Easter egg state inside Settings -> About.
    pub mystery_open: bool,
    pub mystery_joined: bool,
    /// Undo and redo.
    edits: undo::Edits,
    /// Similarity results: the view's label, the item compared to (if one), and
    /// the groups found.
    /// "Find similar" and "find exact duplicates" running in the background.
    dupes: DupSearch,
    /// Selected files being copied out, video frames being written.
    files: file_jobs::FileJobs,
    /// 「檢查資源庫」 comparing files.
    integrity: Option<integrity::IntegrityRun>,
    /// The last save error while it keeps failing (the status bar shows it).
    pub save_error: Option<String>,
    /// Largest thumbnail-hash distance (of 64 bits) for 可能重複 and for 相似.
    pub similar_dupes: u32,
    pub similar_near: u32,
    /// Resolved ffmpeg location (None = not available).
    pub ffmpeg_dir: Option<PathBuf>,
    /// Set when OS drag-and-drop ended, so egui's stuck button state can be released.
    release_pointer: bool,
    /// The release of a click that closed the palette is still to be eaten.
    palette_swallow: bool,
    /// Smooth scrolling: where the view took the wheel from last frame, the wheel
    /// taken since, and the glide under way.
    pub wheel_area: Option<(egui::Rect, egui::LayerId)>,
    pub wheel_pending: f32,
    pub glide: Option<crate::ui::Glide>,
    drag_out_pos: egui::Pos2,
    dragged_out: HashSet<PathBuf>,

    visible_key: Option<ViewKey>,
    watch: watch_folders::WatchState,
    subtitle_index: Option<subtitle_index::SubtitleIndex>,
    /// Time of the last slideshow advance; None = slideshow off.
    pub slideshow: Option<f64>,
    v_was_down: bool,
    /// In/out marks for the next clip in the viewer.
    pub mark: (Option<f64>, Option<f64>),
    /// Centre of the 9:16 frame shown over a landscape video, when shown.
    pub crop_frame: Option<f32>,
    /// The part of the timeline shown, and the item it belongs to.
    pub timeline: Option<(String, crate::ui::TimeView)>,
    /// Pictures shown side by side, over the library.
    pub compare: Option<crate::ui::Compare>,
    /// Always-on-top floating reference image viewports.
    pub pins: Vec<crate::ui::PinnedImage>,
    /// "+5s" and the like, shown briefly over the video after a key jump.
    pub seek_flash: Option<(String, f64)>,
    /// Clips played from the list start over at their out point.
    pub clip_loop: bool,
    pub subs: Option<Subtitles>,
    /// Selected audio stream index (`0:a:{n}`) for the item open in the viewer.
    pub audio_track: usize,
    /// Audio tracks discovered in the background for the item open in the viewer.
    pub audio_tracks: Vec<crate::media::AudioTrackInfo>,
    audio_tracks_rx: Option<state::LibraryTask<(String, Vec<crate::media::AudioTrackInfo>)>>,
    /// Chat and loudness curves of the item in the preview.
    pub signals: Option<highlights::Signals>,
    /// 整場處理.
    stream: highlights::StreamJobs,
    /// Extensions added in the settings, and their runs.
    pub ext: extensions::Extensions,
    /// A 影音 task from the item menu, run once the preview has loaded the item.
    pending_media: Option<(String, MediaTask)>,
    /// An item's name being edited in place: F2 on the grid, or a click on the
    /// inspector's name (`InlineEdit::in_inspector`).
    pub renaming: RefCell<Option<InlineEdit>>,
    scrub: scrub::Scrub,
    /// The previewed item still to load, and when.
    viewer_loading: Option<(String, f64)>,
    /// Where the item being opened should start playing (`OpenViewerAt`).
    viewer_start: Option<(String, f64)>,
    pub sub_overlay: bool,
    pub viewer_tab: ViewerTab,
    /// Marked clips being encoded, and the ones waiting.
    clips: ClipExports,
    /// The preview's clip list and timeline handles.
    pub clip_ui: ClipUi,
    pub yt: ytdlp_ui::YtState,
    whisper: whisper_ui::WhisperState,
    /// Checking for a newer release on GitHub (see `UpdateState`).
    pub update: UpdateState,
    /// Background one-click Premiere Pro CEP extension installation.
    cep_install_rx: Option<Receiver<Result<crate::nle::CepInstallReport, String>>>,
    /// Cached dry-run result for applying `auto_rules` in Settings: `(selected_only, plan)`.
    pub(crate) auto_rules_preview: Option<(bool, crate::library::AutoRulesPlan)>,
    /// Live non-destructive `.cube` LUT texture for the viewer: `(item_id, lut_id, tex)`.
    pub(crate) viewer_lut_tex: Option<(String, String, egui::TextureHandle)>,
    /// Background `.cube` LUT render for the viewer.
    pub(crate) viewer_lut_rx: Option<state::LibraryTask<(String, String, Option<egui::ColorImage>)>>,
    /// Cached list of `.cube` LUT items `(id, name)` keyed by `lib.revision`.
    pub(crate) lut_items_cache: (u64, Vec<(String, String)>),
    /// The user chose to close despite a failed save: let the close through.
    force_close: bool,
    /// New items not yet offered to the AI assistant.
    pub ai_hint: usize,
    /// What the window's title bar was last set to (dark or not).
    title_bar_dark: Option<bool>,
    /// Cached sidebar & inspector counts, keyed by `lib.revision`.
    pub sidebar_cache: RefCell<(Option<u64>, crate::ui::SidebarStats)>,
    /// Pre-lowercased text and field index, keyed by `lib.revision`.
    search_index: RefCell<filter::SearchIndex>,
    /// What the selected items have in common, for the multi-selection inspector
    /// and action bar; rebuilt when the library, selection or shown order changes.
    multi_summary: Option<std::rc::Rc<MultiSummary>>,
    /// Counts recomputations of `visible`, so caches can tell the order changed.
    pub(crate) visible_gen: u64,
    pub(crate) justified_cache: Option<std::rc::Rc<JustifiedLayout>>,
    /// Search syntax quick-reference popover open.
    pub syntax_open: bool,
    /// Studio header 🏷 整理 popover open.
    pub viewer_tags_open: bool,
    /// Cached downsampled chat/loudness curves for the timeline activity strip.
    pub signal_plot_cache: crate::ui::SignalPlotCache,
    /// Cached parsed cues when previewing a standalone `.srt` / `.vtt` file.
    pub text_cues_cache: Option<(String, Vec<crate::media::Cue>)>,
    /// Item snapshot captured when starting a 9:16 crop-box drag (for undo).
    pub crop_drag_before: Option<Item>,
    /// Editable draft for `config.chat_keywords` so trailing separators aren't eaten.
    pub chat_keywords_draft: Option<String>,
    /// Whether the currently open modal dialog's text input already received initial focus.
    pub dialog_focused: bool,
    /// A text box had the keyboard at the end of the last frame. egui drops that
    /// focus as soon as Esc arrives, before `handle_keys` can see it was typing.
    typing: bool,
    /// Temporary theme selection while hovering a preview card in Settings.
    pub theme_preview: Option<crate::ui::ThemeSelection>,
    /// Loaded user JSON themes from `%APPDATA%\OrangeLink\themes\*.json`.
    pub custom_themes: Vec<crate::ui::LoadedCustomTheme>,
    /// Active keyboard focus item (extends Shift+arrow range from `anchor`).
    caret: Option<String>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        crate::ui::apply_theme(&cc.egui_ctx, ThemePreset::default(), UiDensity::default(), None);
        crate::player::warm_up();
        let mut app = Self::with_config(&cc.egui_ctx, Config::load());
        app.reload_custom_themes();
        app.apply_settings(&cc.egui_ctx);
        app.ffmpeg_dir = media::find_ffmpeg_dir(app.config.ffmpeg_dir.as_deref());
        log_ffmpeg_choice(app.config.ffmpeg_dir.as_deref(), app.ffmpeg_dir.as_deref());
        app.ui_scale_draft = app.config.ui_scale;
        if let Some(p) = crate::config::load_problem() {
            app.toast_error(p.to_string());
        }
        app.sync_mcp();
        app.load_extensions();
        app.sync_webclip();
        app.sync_hotkey();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = cc.egui_ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(crate::update::newer_release());
            ctx.request_repaint();
        });
        app.update = UpdateState::Checking(rx);
        app.apply_settings(&cc.egui_ctx);
        // `orangelink [library] [files or folders to import...]`
        match Launch::from_args(std::env::args_os().skip(1).map(PathBuf::from).collect()) {
            Launch::Last => {
                app.open_last_library();
            }
            Launch::Open(path, imports) => {
                if !imports.is_empty() {
                    app.pending_import = Some((path.clone(), imports));
                }
                app.open_library(path);
            }
            Launch::Import(paths) => match app.open_last_library() {
                Some(lib) => app.pending_import = Some((lib, paths)),
                None => app.toast_error(t!("沒有開啟過的資源庫可以匯入：請先建立或開啟資源庫，再匯入這些檔案")),
            },
            Launch::AskCreate(path, imports) => {
                app.open_last_library();
                app.dialog = Some(Dialog::Confirm {
                    message: t!("要在「{n}」建立新的資源庫嗎？\n（這個位置還不存在或是空資料夾；按「取消」不會建立任何東西）", n = path.display()),
                    on_yes: Confirmed::CreateLibrary(path, imports),
                });
            }
        }
        app
    }

    /// The app's state with nothing started: no services, no update check, no
    /// library, FFmpeg not looked up. `new` starts those; tests use this alone.
    pub(crate) fn with_config(ctx: &egui::Context, config: Config) -> Self {
        Self {
            loader: Loader::new(ctx),
            config,
            lib: None,
            thumbs: ThumbCache::default(),
            job_clock: HashMap::new(),
            jobs_since: None,
            focus_tag: false,
            full: FullImage::Idle,
            frame: 0,
            now: 0.0,
            view: View::All,
            search: String::new(),
            tag_filter: Vec::new(),
            ext_filter: Vec::new(),
            filter_open: false,
            color_draft: None,
            format_cache: RefCell::new((None, Vec::new())),
            min_rating: 0,
            color_filter: None,
            orientation_filter: None,
            field_filter: None,
            field_filter_draft: (String::new(), String::new()),
            sort: SortKey::Added,
            sort_desc: true,
            selected: HashSet::new(),
            anchor: None,
            viewer: None,
            pdf: None,
            visible: Vec::new(),
            grid_cols: 1,
            grid_scroll: 0.0,
            grid_view_h: 0.0,
            zoom_anchor: None,
            scroll_to: None,
            restore_scroll: None,
            premiere_dialog: None,
            today: (f64::NEG_INFINITY, chrono::Local::now().date_naive()),
            smart_edit: None,
            history: Default::default(),
            import: None,
            import_queue: std::collections::VecDeque::new(),
            toast: Toasts::default(),
            dialog: None,
            tag_input: String::new(),
            tag_pick: None,
            tag_search: String::new(),
            folder_search: String::new(),
            palette: None,
            meta_clipboard: None,
            tools_check: Default::default(),
            field_drafts: HashMap::new(),
            last_flush: 0.0,
            acts: RefCell::new(Vec::new()),
            show_settings: false,
            ai_log: Vec::new(),
            show_ai_log: false,
            mcp_grant: Default::default(),
            ui_scale_draft: 1.0,
            settings_search: String::new(),
            show_shortcuts: false,
            settings_apply_at: None,
            smart_counts: (u64::MAX, HashMap::new()),
            smart_counts_due: (u64::MAX, 0.0),
            egui_ctx: ctx.clone(),
            lib_loading: None,
            lib_lock: None,
            lib_epoch: 0,
            pending_import: None,
            mcp: Service::Off,
            web: Service::Off,
            hotkey: Service::Off,
            summoned: false,
            focus_search: false,
            links: ImportLinks::default(),
            player: None,
            hover_now: Cell::new(None),
            toolbar_w: (0.0, 0.0),
            toolbar_after_search_w: 0.0,
            marquee: None,
            cell_rects: RefCell::new(HashMap::new()),
            action_bar_h: Cell::new(0.0),
            cell_origin: Cell::new(egui::Pos2::ZERO),
            hover_since: (None, 0.0),
            preview: None,
            installed_fonts: crate::ui::InstalledFontsState::default(),
            mystery_open: false,
            mystery_joined: false,
            edits: undo::Edits::default(),
            dupes: DupSearch::default(),
            files: file_jobs::FileJobs::default(),
            integrity: None,
            save_error: None,
            similar_dupes: crate::similarity::DUPES,
            similar_near: crate::similarity::NEAR,
            ffmpeg_dir: None,
            release_pointer: false,
            palette_swallow: false,
            wheel_area: None,
            wheel_pending: 0.0,
            glide: None,
            drag_out_pos: egui::Pos2::ZERO,
            dragged_out: HashSet::new(),
            visible_key: None,
            groups: Vec::new(),
            watch: watch_folders::WatchState::default(),
            subtitle_index: None,
            slideshow: None,
            v_was_down: false,
            mark: (None, None),
            crop_frame: None,
            seek_flash: None,
            clip_loop: false,
            subs: None,
            audio_track: 0,
            audio_tracks: Vec::new(),
            audio_tracks_rx: None,
            signals: None,
            stream: highlights::StreamJobs::default(),
            ext: Default::default(),
            pending_media: None,
            renaming: RefCell::new(None),
            scrub: Default::default(),
            viewer_loading: None,
            viewer_start: None,
            sub_overlay: true,
            viewer_tab: ViewerTab::Clips,
            clips: ClipExports::default(),
            clip_ui: ClipUi::default(),
            yt: Default::default(),
            whisper: Default::default(),
            update: UpdateState::Latest,
            cep_install_rx: None,
            auto_rules_preview: None,
            viewer_lut_tex: None,
            viewer_lut_rx: None,
            lut_items_cache: (u64::MAX, Vec::new()),
            force_close: false,
            ai_hint: 0,
            title_bar_dark: None,
            sidebar_cache: RefCell::new((None, crate::ui::SidebarStats::default())),
            search_index: RefCell::new(filter::SearchIndex::default()),
            multi_summary: None,
            visible_gen: 0,
            justified_cache: None,
            syntax_open: false,
            viewer_tags_open: false,
            signal_plot_cache: crate::ui::SignalPlotCache::default(),
            timeline: None,
            compare: None,
            pins: Vec::new(),
            text_cues_cache: None,
            crop_drag_before: None,
            chat_keywords_draft: None,
            dialog_focused: false,
            typing: false,
            theme_preview: None,
            custom_themes: Vec::new(),
            caret: None,
        }
    }

    pub fn act(&self, action: Action) {
        self.acts.borrow_mut().push(action);
    }

    /// A message; one that reads as a failure is shown as an error.
    /// A sidebar or inspector section is unfolded (they all start that way).
    pub fn section_open(&self, key: &str) -> bool {
        !self.config.collapsed_sections.iter().any(|k| k == key)
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        let error = looks_like_error(&msg);
        self.push_toast(msg, error, None);
    }

    pub fn toast_error(&mut self, msg: impl Into<String>) {
        self.push_toast(msg.into(), true, None);
    }

    /// A message with a button that runs `action`.
    pub fn toast_with(&mut self, msg: impl Into<String>, label: &str, action: Action) {
        self.push_toast(msg.into(), false, Some((label.to_string(), action)));
    }

    /// A message with 復原 for the change just made.
    pub fn toast_undo(&mut self, msg: impl Into<String>) {
        match self.edits.undo.last().map(|s| s.seq) {
            Some(seq) => self.toast_with(msg, t!("復原"), Action::UndoStep(seq)),
            None => self.toast(msg),
        }
    }

    fn push_toast(&mut self, msg: String, error: bool, action: Option<(String, Action)>) {
        self.toast.seq += 1;
        let secs = if error || action.is_some() { TOAST_SECS * 2.0 } else { TOAST_SECS };
        self.toast.list.push(Toast { id: self.toast.seq, msg, until: self.now + secs, error, action });
        if self.toast.list.len() > TOAST_MAX {
            self.toast.list.drain(..self.toast.list.len() - TOAST_MAX);
        }
    }

    pub fn toasts(&self) -> &[Toast] {
        &self.toast.list
    }

    /// Counts the toasts down, holding while the pointer is over them.
    fn tick_toasts(&mut self, ctx: &egui::Context) {
        let dt = (self.now - self.toast.clock).max(0.0);
        self.toast.clock = self.now;
        if self.toast.hovered.take() {
            for t in &mut self.toast.list {
                t.until += dt;
            }
        }
        let now = self.now;
        self.toast.list.retain(|t| t.until > now);
        if !self.toast.list.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    /// Selected ids in display order (selected items outside the current view last).
    /// The selection's shared rating, tags and field values, computed once per
    /// change instead of every frame (a select-all of a large library is slow to scan).
    pub fn multi_summary(&mut self) -> std::rc::Rc<MultiSummary> {
        let Some(lib) = &self.lib else { return Default::default() };
        let fresh = self.multi_summary.as_ref().is_some_and(|m| {
            m.revision == lib.revision && m.visible_gen == self.visible_gen && m.selected == self.selected
        });
        if !fresh {
            let ids = self.selected_ids();
            let lib = self.lib.as_ref().expect("checked");
            let mut sum = MultiSummary::compute(lib, ids);
            sum.revision = lib.revision;
            sum.visible_gen = self.visible_gen;
            sum.selected = self.selected.clone();
            self.multi_summary = Some(std::rc::Rc::new(sum));
        }
        self.multi_summary.clone().expect("set above")
    }

    pub fn selected_ids(&self) -> Vec<String> {
        let mut out: Vec<String> = self.visible.iter().filter(|id| self.selected.contains(*id)).cloned().collect();
        if out.len() < self.selected.len() {
            let shown: HashSet<&String> = out.iter().collect();
            let rest: Vec<String> = self.selected.iter().filter(|id| !shown.contains(id)).cloned().collect();
            out.extend(rest);
        }
        out
    }

    /// A search that ignores the selected folder and tags. The trash stays separate.
    pub fn searching_everywhere(&self) -> bool {
        self.config.search_all && !self.search.trim().is_empty() && self.view != View::Trash
    }

    /// The toolbar's current filters as a savable value.
    pub fn current_filter(&self) -> SavedFilter {
        let everywhere = self.searching_everywhere();
        SavedFilter {
            search: self.search.trim().to_string(),
            tags: if everywhere { Vec::new() } else { self.tag_filter.clone() },
            exts: self.ext_filter.clone(),
            min_rating: self.min_rating,
            color: self.color_filter,
            orientation: self.orientation_filter,
            field_filter: self.field_filter.clone(),
            kind: match &self.view {
                View::Kind(k) if !everywhere => Some(*k),
                _ => None,
            },
            ..Default::default()
        }
    }

    fn view_key(&self) -> ViewKey {
        ViewKey {
            everywhere: self.searching_everywhere(),
            revision: self.lib.as_ref().map(|l| l.revision).unwrap_or(0),
            view: self.view.clone(),
            search: self.search.clone(),
            tags: self.tag_filter.clone(),
            exts: self.ext_filter.clone(),
            min_rating: self.min_rating,
            color: self.color_filter,
            orientation: self.orientation_filter,
            field_filter: self.field_filter.clone(),
            summoned: self.summoned,
            sort: self.sort,
            sort_desc: self.sort_desc,
            group_by: self.config.group_by,
            today: self.today.1,
        }
    }

    /// Whether `k` still describes what the grid shows, compared in place so a
    /// frame where nothing changed copies nothing.
    fn view_key_holds(&self, k: &ViewKey) -> bool {
        k.everywhere == self.searching_everywhere()
            && k.revision == self.lib.as_ref().map(|l| l.revision).unwrap_or(0)
            && k.search == self.search
            && k.tags == self.tag_filter
            && k.exts == self.ext_filter
            && k.min_rating == self.min_rating
            && k.color == self.color_filter
            && k.orientation == self.orientation_filter
            && k.field_filter == self.field_filter
            && k.summoned == self.summoned
            && k.sort == self.sort
            && k.sort_desc == self.sort_desc
            && k.group_by == self.config.group_by
            && k.today == self.today.1
            && k.view == self.view
    }

    /// Recomputes the filtered, sorted list only when something it depends on changed.
    fn refresh_visible(&mut self) {
        // The date (for date groups) is looked up once a minute, not every frame.
        if self.now - self.today.0 >= 60.0 || self.now < self.today.0 {
            self.today = (self.now, chrono::Local::now().date_naive());
        }
        if !self.visible_key.as_ref().is_some_and(|k| self.view_key_holds(k)) {
            (self.visible, self.groups) = self.compute_visible();
            self.visible_key = Some(self.view_key());
            self.visible_gen += 1;
        }
        self.refresh_smart_counts();
    }

    /// Item counts per smart folder, recomputed when the library changes.
    ///
    /// Counting runs every smart folder over every item (and subtitles, for
    /// searches), so it waits until edits pause for `SMART_COUNT_DELAY`: a run
    /// of ratings is counted once. Folded away, the section is not counted at all.
    fn refresh_smart_counts(&mut self) {
        let Some(lib) = &self.lib else { return };
        let rev = lib.revision;
        if self.smart_counts.0 == rev || !self.section_open("sidebar:智慧資料夾") {
            return;
        }
        if self.smart_counts.0 != u64::MAX {
            if self.smart_counts_due.0 != rev {
                self.smart_counts_due = (rev, self.now);
            }
            let wait = SMART_COUNT_DELAY - (self.now - self.smart_counts_due.1);
            if wait > 0.0 {
                self.egui_ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
                return;
            }
        }
        let mut sidx = self.search_index.borrow_mut();
        sidx.sync(lib);
        let live: Vec<&Item> = lib.items.values().filter(|i| !i.deleted).collect();
        let counts = lib
            .meta
            .smart_folders
            .iter()
            .filter(|s| !s.group)
            .map(|s| {
                let c = Criteria::for_library(&s.filter, lib);
                (s.id.clone(), live.iter().filter(|it| c.matches_with_index(it, sidx.get(&it.id))).count())
            })
            .collect();
        drop(sidx);
        self.smart_counts = (rev, counts);
    }

    fn compute_visible(&self) -> (Vec<String>, Vec<crate::grouping::Group>) {
        let Some(lib) = &self.lib else { return Default::default() };
        // Summoned by the global shortcut: a plain search matches loosely
        // (letters in order), best match first, then the most recently used.
        let search = self.search.trim();
        if self.summoned && !search.is_empty() && filter::is_plain_search(search) {
            let rest = Criteria::new(&SavedFilter { search: String::new(), ..self.current_filter() });
            let everywhere = self.searching_everywhere();
            let mut v: Vec<(i32, &Item)> = lib
                .items
                .values()
                .filter(|it| in_view(&self.view, everywhere, it) && rest.matches(it))
                .filter_map(|it| filter::fuzzy_item_score(search, it).map(|s| (s, it)))
                .collect();
            v.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.last_used.cmp(&a.1.last_used)).then(a.1.id.cmp(&b.1.id)));
            return (v.into_iter().map(|(_, it)| it.id.clone()).collect(), Vec::new());
        }
        let mut sidx = self.search_index.borrow_mut();
        sidx.sync(lib);
        let toolbar = Criteria::new(&self.current_filter());
        let everywhere = self.searching_everywhere();
        let smart = match &self.view {
            View::Smart(id) if !everywhere => lib.smart_folder(id).map(|s| Criteria::for_library(&s.filter, lib)),
            _ => None,
        };
        if let (View::Ids { ids, groups, .. }, false) = (&self.view, everywhere) {
            // Keep the result order (most similar first / duplicates grouped).
            let shown = |id: &String| lib.items.get(id).is_some_and(|it| !it.deleted && toolbar.matches_with_index(it, sidx.get(&it.id)));
            if groups.is_empty() {
                return (ids.iter().filter(|id| shown(id)).cloned().collect(), Vec::new());
            }
            // A group left with one item (the others trashed or filtered out) is no longer a group.
            let (mut out, mut runs, mut at) = (Vec::new(), Vec::new(), 0);
            for len in groups {
                let run: Vec<String> = ids[at..(at + len).min(ids.len())].iter().filter(|id| shown(id)).cloned().collect();
                at += len;
                if run.len() > 1 {
                    runs.push(crate::grouping::Group { label: t!("第 {n} 組", n = runs.len() + 1).into(), start: out.len(), len: run.len() });
                    out.extend(run);
                }
            }
            return (out, runs);
        }
        let mut v: Vec<&Item> = lib
            .items
            .values()
            .filter(|it| {
                let idx = sidx.get(&it.id);
                in_view(&self.view, everywhere, it)
                    && toolbar.matches_with_index(it, idx)
                    && smart.as_ref().is_none_or(|s| s.matches_with_index(it, idx))
            })
            .collect();
        drop(sidx);
        // Tie-break on id: HashMap order is random, the grid must not reshuffle.
        match self.sort {
            SortKey::Added => v.sort_by(|a, b| a.added_at.cmp(&b.added_at).then(a.id.cmp(&b.id))),
            SortKey::Modified => v.sort_by(|a, b| a.modified_at.cmp(&b.modified_at).then(a.id.cmp(&b.id))),
            SortKey::Name => v.sort_by_cached_key(|it| (it.name.to_lowercase(), it.id.clone())),
            SortKey::FileSize => v.sort_by(|a, b| a.size.cmp(&b.size).then(a.id.cmp(&b.id))),
            SortKey::Dimensions => v.sort_by(|a, b| {
                (a.width as u64 * a.height as u64)
                    .cmp(&(b.width as u64 * b.height as u64))
                    .then(a.id.cmp(&b.id))
            }),
            SortKey::Rating => v.sort_by(|a, b| a.rating.cmp(&b.rating).then(a.added_at.cmp(&b.added_at))),
            SortKey::LastUsed => v.sort_by(|a, b| a.last_used.cmp(&b.last_used).then(a.id.cmp(&b.id))),
            SortKey::UseCount => v.sort_by(|a, b| a.use_count.cmp(&b.use_count).then(a.added_at.cmp(&b.added_at))),
        }
        if self.sort_desc {
            v.reverse();
        }
        let groups = crate::grouping::group_items(&mut v, self.config.group_by, chrono::Local::now().date_naive());
        (v.into_iter().map(|it| it.id.clone()).collect(), groups)
    }

    fn process_thumb_wants(&mut self) {
        let wants = std::mem::take(&mut *self.thumbs.wants.borrow_mut());
        if !wants.is_empty() {
            self.loader.mark_wanted(self.frame, &wants);
        }
        let Some(lib) = &self.lib else { return };
        for id in wants {
            if self.thumbs.pending.contains(&id) || self.thumbs.tex.contains_key(&id) {
                continue;
            }
            if let Some(it) = lib.items.get(&id) {
                self.loader.request_thumb(
                    id.clone(),
                    lib.thumb_path(&id),
                    lib.file_path(it),
                    it.kind,
                    self.ffmpeg_dir.clone(),
                );
                self.thumbs.pending.insert(id);
            }
        }
    }

    fn has_floating_window(&self) -> bool {
        self.show_shortcuts
            || self.palette.is_some()
            || self.show_settings
            || self.show_ai_log
            || self.smart_edit.is_some()
            || self.premiere_dialog.is_some()
            || self.yt.open
            || self.whisper.open
    }

    fn close_top_floating_window(&mut self) -> bool {
        if self.palette.take().is_some() {
            return true;
        }
        if self.smart_edit.take().is_some() {
            return true;
        }
        if self.premiere_dialog.take().is_some() {
            return true;
        }
        if self.whisper.open {
            self.whisper.open = false;
            return true;
        }
        if self.yt.open {
            self.yt.open = false;
            return true;
        }
        if self.show_shortcuts {
            self.show_shortcuts = false;
            return true;
        }
        if self.show_ai_log {
            self.show_ai_log = false;
            return true;
        }
        if self.show_settings {
            self.show_settings = false;
            self.chat_keywords_draft = None;
            self.config.save();
            return true;
        }
        false
    }

    /// Makes the first of `ids` in display order the anchor for Shift-click and arrow keys.
    pub fn anchor_to_first(&mut self, ids: &HashSet<String>) {
        if let Some(first) = self.visible.iter().find(|id| ids.contains(*id)) {
            self.anchor = Some(first.clone());
            self.caret = Some(first.clone());
        }
    }

    fn select_click(&mut self, id: String, mods: egui::Modifiers) {
        if mods.shift {
            let a = self.anchor.as_ref().and_then(|a| self.visible.iter().position(|x| x == a));
            let b = self.visible.iter().position(|x| *x == id);
            if let (Some(a), Some(b)) = (a, b) {
                if !mods.command {
                    self.selected.clear();
                }
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                self.selected.extend(self.visible[lo..=hi].iter().cloned());
                self.caret = Some(id);
                return;
            }
        }
        if mods.command {
            if !self.selected.remove(&id) {
                self.selected.insert(id.clone());
            }
        } else {
            self.selected.clear();
            self.selected.insert(id.clone());
        }
        self.anchor = Some(id.clone());
        self.caret = Some(id);
    }

    /// Applies `f` to items, recording the previous state for undo.
    /// Adds `copy`'s tags, folders and field values to these items (one undo
    /// step); what they already have stays. Returns how many changed.
    pub(super) fn paste_meta(&mut self, ids: &[String], copy: &MetaCopy) -> usize {
        let Some(lib) = &self.lib else { return 0 };
        // A folder deleted since the copy is left out.
        let folders: Vec<String> = copy.folders.iter().filter(|f| lib.folder_name(f).is_some()).cloned().collect();
        let changing: Vec<String> = ids.iter().filter(|id| lib.items.get(*id).is_some_and(|it| copy.adds_to(it, &folders))).cloned().collect();
        self.edit_items(&changing, |it| copy.apply(it, &folders));
        changing.len()
    }

    fn edit_items(&mut self, ids: &[String], mut f: impl FnMut(&mut Item)) {
        let Some(lib) = &self.lib else { return };
        let before: Vec<Item> = ids.iter().filter_map(|id| lib.items.get(id).cloned()).collect();
        self.record_undo(before, false);
        let Some(lib) = &mut self.lib else { return };
        for id in ids {
            if let Some(it) = lib.items.get_mut(id) {
                f(it);
                lib.touch(id);
            }
        }
    }

    /// Keeps the dialogue of a video or audio item searchable.
    fn index_subtitles(&mut self, id: &str, path: &std::path::Path) {
        let text = media::subtitle_search_text(path);
        let Some(lib) = &mut self.lib else { return };
        if let Some(it) = lib.items.get_mut(id).filter(|it| text.is_some() && it.text != text) {
            it.text = text;
            lib.touch(id);
        }
    }

    fn load_subtitles(&mut self, id: &str) {
        let Some(lib) = &self.lib else { return };
        let is_media = lib.items.get(id).is_some_and(|i| matches!(i.kind, MediaKind::Video | MediaKind::Audio));
        let path = if is_media { lib.find_subtitle(id) } else { None };
        let cues = path
            .as_deref()
            .and_then(|p| media::read_text(p, 16 << 20))
            .map(|t| media::parse_cues(&t))
            .unwrap_or_default();
        if let Some(p) = &path {
            self.index_subtitles(id, p);
        }
        self.subs = is_media.then(|| Subtitles { id: id.to_string(), path, cues, search: String::new(), last_cue: None, focus: None, scroll_to_focus: false, matches: None, hit: 0, edit: Default::default() });
    }

    pub(crate) fn process_actions(&mut self, ctx: &egui::Context) {
        let actions = std::mem::take(&mut *self.acts.borrow_mut());
        for action in actions {
            self.apply(ctx, action);
        }
    }

    fn selected_paths(&self) -> Vec<PathBuf> {
        let Some(lib) = &self.lib else { return Vec::new() };
        self.selected_ids()
            .iter()
            .filter_map(|id| lib.items.get(id))
            .map(|it| lib.file_path(it))
            .filter(|p| p.is_file())
            .collect()
    }

    /// Active theme selection (hovered preview in Settings, or saved config).
    pub fn effective_theme_selection(&self) -> crate::ui::ThemeSelection {
        if let Some(sel) = &self.theme_preview {
            return sel.clone();
        }
        if let Some(id) = &self.config.custom_theme_id {
            if self.custom_themes.iter().any(|t| t.id == *id) {
                return crate::ui::ThemeSelection::Custom(id.clone());
            }
        }
        crate::ui::ThemeSelection::BuiltIn(self.config.theme_preset)
    }

    /// Reloads custom JSON themes from `%APPDATA%\OrangeLink\themes` (no-op in tests).
    pub fn reload_custom_themes(&mut self) {
        let Some(dir) = crate::config::themes_dir() else { return };
        let (themes, warnings) = crate::ui::load_custom_themes_from(&dir);
        for w in warnings {
            crate::log::error("theme", &w);
        }
        self.custom_themes = themes;
    }

    /// Applies theme and UI scale from the config.
    pub fn apply_settings(&self, ctx: &egui::Context) {
        // Tests make apps with default settings and check Chinese text; the
        // language is set once for the whole process, so they leave it alone.
        if !cfg!(test) {
            crate::i18n::set(self.config.language.unwrap_or_else(crate::i18n::Lang::system));
        }
        ctx.set_theme(match self.config.theme {
            ThemeSetting::Dark => egui::ThemePreference::Dark,
            ThemeSetting::Light => egui::ThemePreference::Light,
            ThemeSetting::System => egui::ThemePreference::System,
        });
        let sel = self.effective_theme_selection();
        let (dark_tok, light_tok) = crate::ui::resolve_selection_tokens(
            &sel,
            &self.custom_themes,
            self.config.theme_preset,
            self.config.accent_override,
        );
        crate::ui::apply_theme_tokens(ctx, dark_tok, light_tok, self.config.ui_density);
        ctx.set_zoom_factor(self.config.ui_scale.clamp(0.6, 2.0));
    }

    pub fn set_ffmpeg_dir(&mut self, dir: Option<PathBuf>) {
        self.config.ffmpeg_dir = dir;
        self.ffmpeg_dir = media::find_ffmpeg_dir(self.config.ffmpeg_dir.as_deref());
        log_ffmpeg_choice(self.config.ffmpeg_dir.as_deref(), self.ffmpeg_dir.as_deref());
        self.thumbs.failed.clear();
    }

    fn item_path(&self, id: &str) -> Option<PathBuf> {
        let lib = self.lib.as_ref()?;
        lib.items.get(id).map(|it| lib.file_path(it))
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.take_wheel(ctx, raw);
        let rect = self.palette.as_ref().and_then(|p| p.rect);
        if palette::eat_outside_click(&mut raw.events, rect, &mut self.palette_swallow) {
            self.palette = None;
        }
        // OLE's drag loop swallowed the mouse-up; tell egui the button is released.
        if std::mem::take(&mut self.release_pointer) {
            raw.events.push(egui::Event::PointerButton {
                pos: self.drag_out_pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            });
            raw.events.push(egui::Event::PointerGone);
        }
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.frame += 1;
        let dark = ctx.style().visuals.dark_mode;
        let sel = self.effective_theme_selection();
        let (dark_tok, light_tok) = crate::ui::resolve_selection_tokens(
            &sel,
            &self.custom_themes,
            self.config.theme_preset,
            self.config.accent_override,
        );
        crate::ui::set_theme_state_resolved(dark_tok, light_tok, !dark);
        // The title bar follows, also when "system" flips with Windows' own setting.
        if self.title_bar_dark != Some(dark) {
            crate::ui::set_title_bar_dark(frame, dark);
            self.title_bar_dark = Some(dark);
        }
        self.now = ctx.input(|i| i.time);
        self.guard_close(ctx);
        self.track_window(ctx);
        self.poll_hotkey(ctx);
        self.poll_loader(ctx);
        self.poll_import();
        self.poll_library_loading();
        self.process_mcp_calls();
        self.poll_similarity();
        self.poll_exact_duplicates();
        self.poll_file_copy();
        self.poll_captures(ctx);
        self.poll_tools_check();
        self.poll_integrity();
        self.poll_clip_export(ctx);
        self.poll_ytdlp(ctx);
        self.poll_webclip();
        self.poll_whisper();
        self.poll_subtitle_index();
        self.finish_viewer_open();
        self.poll_audio_tracks();
        self.poll_viewer_lut(ctx);
        self.poll_pdf(ctx);
        self.poll_signals();
        self.poll_stream();
        self.poll_extension();
        self.poll_extension_check();
        self.run_pending_media();
        self.poll_scrub();
        self.poll_update_check();
        self.poll_cep_install();
        if let Some(p) = &mut self.player {
            p.looping = self.clip_loop;
            p.update(ctx);
        }

        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        // Our own drag-out released back over this window: not an import.
        let own = !dropped.is_empty() && dropped.iter().all(|p| self.dragged_out.contains(p));
        if !dropped.is_empty() {
            self.dragged_out.clear();
        }
        if !dropped.is_empty() && !own && self.lib.is_some() {
            self.act(Action::ImportPaths(dropped));
        }

        if let Some((path, _)) = &self.lib_loading {
            let name = path.display().to_string();
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(ui.available_height() * 0.4);
                        ui.spinner();
                        ui.label(t!("正在開啟資源庫…\n{name}", name));
                    });
                });
            });
        } else if self.lib.is_none() {
            self.welcome_ui(ctx);
        } else {
            self.refresh_visible();
            self.poll_watcher(ctx);
            // With events working, the full rescan is only a fallback for missed ones.
            let mut interval = self.config.watch_interval_min.max(0.25) as f64 * 60.0;
            if self.watch.watcher.is_some() {
                interval = interval.max(600.0);
            }
            if self.now - self.watch.last_scan > interval {
                self.act(Action::ScanWatchFolders);
            }
            if let (Some(last), Some(_)) = (self.slideshow, &self.viewer) {
                let secs = self.config.slideshow_secs.max(0.5) as f64;
                if self.now - last >= secs {
                    self.slideshow = Some(self.now);
                    self.act(Action::ViewerStep(1));
                }
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(secs));
            }
            self.close_viewer_if_hidden();
            self.handle_keys(ctx);
            if self.viewer.is_none() {
                self.top_bar(ctx);
            }
            self.status_bar(ctx);
            if self.compare.is_some() {
                egui::CentralPanel::default()
                    .frame(egui::Frame::none().fill(crate::ui::tokens().bg_viewer))
                    .show(ctx, |ui| crate::ui::in_dark_viewer(ui, |ui| self.compare_ui(ui)));
            } else if self.viewer.is_some() {
                egui::CentralPanel::default()
                    .frame(egui::Frame::none().fill(crate::ui::tokens().bg_viewer))
                    .show(ctx, |ui| crate::ui::in_dark_viewer(ui, |ui| self.viewer_ui(ui)));
            } else {
                self.sidebar(ctx);
                if self.view != View::InstalledFonts {
                    self.inspector(ctx);
                }
                let t = crate::ui::tokens();
                let center_outer = crate::ui::panel_outer_frame(&t, 3.0, if self.view == View::InstalledFonts { 6.0 } else { 3.0 });
                egui::CentralPanel::default().frame(center_outer).show(ctx, |ui| {
                    let inner = crate::ui::panel_frame(&t, true);
                    inner.show(ui, |ui| {
                        if self.view == View::InstalledFonts {
                            self.installed_fonts_ui(ui);
                        } else {
                            self.grid_ui(ui);
                        }
                    });
                });
            }
            self.drag_overlay(ctx);
        }
        self.update_hover_preview(ctx);
        self.palette_window(ctx);
        self.dialogs(ctx);
        self.settings_window(ctx);
        self.ai_log_window(ctx);
        self.shortcuts_window(ctx);
        self.ytdlp_window(ctx);
        self.whisper_window(ctx);
        self.premiere_window(ctx);
        self.smart_edit_window(ctx);
        self.show_pins(ctx);
        self.toasts_ui(ctx);

        self.process_actions(ctx);
        self.track_structure();
        self.track_history();
        self.typing = ctx.wants_keyboard_input();
        self.maybe_drag_out(ctx, frame);
        self.process_thumb_wants();
        self.evict_thumbs();
        self.tick_toasts(ctx);

        if self.now - self.last_flush > 2.0 {
            self.last_flush = self.now;
            if let Some(lib) = &mut self.lib {
                if lib.has_unsaved() {
                    match lib.flush() {
                        // Retried every 2 seconds: told once, then shown in the status bar.
                        Err(e) => {
                            let msg = format!("{e:#}");
                            if self.save_error.is_none() {
                                self.toast_error(t!("儲存失敗，會自動重試：{msg}", msg));
                            }
                            self.save_error = Some(msg);
                        }
                        Ok(()) => {
                            if self.save_error.take().is_some() {
                                self.toast(t!("之前沒存到的修改已經儲存"));
                            }
                        }
                    }
                } else {
                    self.save_error = None;
                }
            }
            // The day's newest backup follows the work (see `backup_if_changed`).
            if let (None, Some(lib)) = (&self.save_error, &mut self.lib) {
                lib.backup_if_changed(crate::library::BACKUP_EVERY);
                lib.maybe_spawn_items_cache_write(std::time::Duration::from_secs(30));
            }
            ctx.request_repaint_after(std::time::Duration::from_secs(2));
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.stop_programs(std::time::Duration::from_secs(3));
        if let Some(lib) = &mut self.lib {
            if let Err(e) = lib.flush() {
                crate::log::error("save", format!("關閉時儲存失敗：{e:#}"));
            } else {
                // The day's newest backup has everything done in this window.
                lib.backup_if_changed(std::time::Duration::ZERO);
                lib.flush_items_cache();
            }
        }
        self.config.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::types::ClipExported;
    use crate::model::Clip;

    #[test]
    fn up_down_and_brackets_go_through_clips_in_time_order() {
        let clip = |id: &str, start: f64| Clip { id: id.into(), name: id.into(), start, end: start + 10.0, ..Default::default() };
        // Listed out of order, as after sorting by score.
        let clips = [clip("c", 300.0), clip("a", 10.0), clip("b", 120.0)];
        let at = |n: Option<usize>| n.map(|n| clips[n].id.as_str());
        assert_eq!(at(neighbour_clip(&clips, 0.0, None, 1)), Some("a"));
        assert_eq!(at(neighbour_clip(&clips, 125.0, None, 1)), Some("c"), "from the playhead");
        assert_eq!(at(neighbour_clip(&clips, 125.0, None, -1)), Some("b"));
        assert_eq!(at(neighbour_clip(&clips, 120.2, None, -1)), Some("a"), "the one just started is passed");
        assert_eq!(at(neighbour_clip(&clips, 0.0, Some("b"), 1)), Some("c"), "from the selected clip");
        assert_eq!(at(neighbour_clip(&clips, 0.0, Some("b"), -1)), Some("a"));
        assert_eq!(neighbour_clip(&clips, 0.0, Some("c"), 1), None, "past the last");
        assert_eq!(neighbour_clip(&clips, 0.0, Some("a"), -1), None);
        assert_eq!(neighbour_clip(&[], 0.0, None, 1), None);
    }

    #[test]
    fn deleting_for_good_says_what_happens_to_originals() {
        let c = |linked, recycle| Config { delete_linked_originals: linked, originals_to_recycle_bin: recycle, ..Config::default() };
        assert!(originals_policy(&c(false, true)) == Originals::Keep, "kept unless asked");
        assert!(originals_policy(&c(false, false)) == Originals::Keep);
        assert!(originals_policy(&c(true, true)) == Originals::RecycleBin);
        assert!(originals_policy(&c(true, false)) == Originals::Erase);

        assert_eq!(delete_message(3, 0, Originals::Erase), "永久刪除 3 個項目？此動作無法復原。", "nothing about originals when none is linked");
        assert!(delete_message(3, 2, Originals::Keep).contains("原始檔案會保留"));
        assert!(delete_message(3, 2, Originals::RecycleBin).contains("資源回收筒"));
        let erase = delete_message(3, 2, Originals::Erase);
        assert!(erase.contains('⚠') && erase.contains("其中 2 個") && erase.contains("無法還原"), "{erase}");
    }

    /// A media folder or a typo on the command line doesn't become a library.
    #[test]
    fn the_command_line_never_makes_a_library_unasked() {
        let root = std::env::temp_dir().join(format!("orangelink-launch-{}", crate::model::new_id()));
        let lib = root.join("lib");
        Library::create(&lib).unwrap();
        let media = root.join("media");
        std::fs::create_dir_all(&media).unwrap();
        std::fs::write(media.join("clip.mp4"), "x").unwrap();
        let empty = root.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let typo = root.join("typo");
        let file = media.join("clip.mp4");

        assert_eq!(Launch::from_args(vec![]), Launch::Last);
        assert_eq!(Launch::from_args(vec![lib.clone(), file.clone()]), Launch::Open(lib.clone(), vec![file.clone()]));
        assert_eq!(Launch::from_args(vec![media.clone()]), Launch::Import(vec![media.clone()]));
        assert_eq!(Launch::from_args(vec![file.clone(), media.clone()]), Launch::Import(vec![file.clone(), media.clone()]));
        assert_eq!(Launch::from_args(vec![typo.clone(), file.clone()]), Launch::AskCreate(typo.clone(), vec![file]));
        assert_eq!(Launch::from_args(vec![empty.clone()]), Launch::AskCreate(empty, vec![]));
        assert!(!typo.exists() && !media.join("library.json").exists(), "nothing was made");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn split_by_contents_keeps_only_true_copies() {
        let dir = std::env::temp_dir().join(format!("orangelink-split-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, body) in [("a", "xx"), ("b", "xy"), ("c", "xx"), ("d", "xy"), ("e", "zz")] {
            std::fs::write(dir.join(name), body).unwrap();
        }
        let files = ["a", "b", "c", "d", "e", "gone"].iter().map(|n| (n.to_string(), dir.join(n))).collect();
        let mut groups = split_by_contents(files, &AtomicBool::new(false));
        groups.sort();
        assert_eq!(groups, vec![vec!["a".to_string(), "c".to_string()], vec!["b".to_string(), "d".to_string()]]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_clip_that_cannot_start_does_not_hold_up_the_export_queue() {
        let ctx = egui::Context::default();
        let mut app = App::with_config(&ctx, Config::default());
        let root = std::env::temp_dir().join(format!("orangelink-clipq-{}", crate::model::new_id()));
        app.lib = Some(Library::create(&root).unwrap());
        app.ffmpeg_dir = Some(root.clone());
        let preset = crate::config::default_export_presets().remove(0);
        app.clips.queue = [("deleted", "c1"), ("deleted too", "c2")].map(|(i, c)| (i.to_string(), c.to_string(), preset.clone(), None)).into();
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(Err("FFmpeg 失敗".to_string())).unwrap();
        app.clips.rx = Some(rx);
        app.poll_clip_export(&ctx);
        assert!(app.clips.queue.is_empty() && app.clips.rx.is_none(), "the rest of the queue was left waiting");
        drop(app);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_duplicate_search_is_a_job_that_can_be_cancelled() {
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = app.new_dup_search();
        app.dupes.exact_rx = Some(rx);
        assert!(app.background_jobs().iter().any(|j| j.kind == jobs::JobKind::Duplicates && j.can_cancel));
        app.cancel_job(jobs::JobKind::Duplicates);
        assert!(cancel.load(Ordering::Relaxed), "the thread is told to stop");
        let _ = tx.send(vec![vec!["a".into(), "b".into()]]);
        app.poll_exact_duplicates();
        assert!(!matches!(app.view, View::Ids { .. }), "a cancelled search shows no results");
        assert!(app.background_jobs().iter().all(|j| j.kind != jobs::JobKind::Duplicates));
    }

    #[test]
    fn closing_stops_a_clip_export_and_waits_for_it() {
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        let (tx, rx) = std::sync::mpsc::channel::<ClipExported>();
        let cancel = Arc::new(AtomicBool::new(false));
        app.clips.cancel = cancel.clone();
        app.clips.rx = Some(rx);
        let ended = Arc::new(AtomicBool::new(false));
        let ended2 = ended.clone();
        // Stands in for the export thread: it ends FFmpeg once told to, which takes a moment.
        std::thread::spawn(move || {
            while !cancel.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
            ended2.store(true, Ordering::Relaxed);
            drop(tx);
        });
        drop(app);
        assert!(ended.load(Ordering::Relaxed), "closed with FFmpeg still running");
    }

    #[test]
    fn arrow_keys_go_on_from_the_item_the_preview_paged_to() {
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        app.caret = Some("a".into());
        app.open_viewer_at("c".into());
        assert_eq!(app.caret.as_deref(), Some("c"));
        assert_eq!(app.anchor.as_deref(), Some("c"));
    }

    #[test]
    fn dialogs_check_folders_once_when_they_open() {
        let ctx = egui::Context::default();
        let mut app = App::with_config(&ctx, Config::default());
        let root = std::env::temp_dir().join(format!("orangelink-dlg-{}", crate::model::new_id()));
        let mut lib = Library::create(&root.join("lib")).unwrap();
        let (here, gone) = (root.join("here"), root.join("gone"));
        std::fs::create_dir_all(&here).unwrap();
        lib.add_watch_folder(here.clone(), true);
        lib.add_watch_folder(gone.clone(), true);
        app.lib = Some(lib);
        app.act(Action::WatchFoldersDialog);
        app.process_actions(&ctx);
        let Some(Dialog::WatchFolders { missing, .. }) = &app.dialog else { panic!("no dialog") };
        assert_eq!(missing.iter().collect::<Vec<_>>(), [&gone]);

        app.dialog = None;
        app.config.import_mode = crate::config::ImportMode::Ask;
        app.act(Action::ImportByMode(vec![here.clone(), root.join("file.png")]));
        app.process_actions(&ctx);
        assert!(matches!(&app.dialog, Some(Dialog::ImportMode { dirs: 1, .. })));
        drop(app);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn dragging_a_clip_edge_keeps_it_within_the_video() {
        let ctx = egui::Context::default();
        let mut app = App::with_config(&ctx, Config::default());
        let root = std::env::temp_dir().join(format!("orangelink-cliprange-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        let it: Item = serde_json::from_value(serde_json::json!({
            "id": "v", "name": "v", "file_name": "v.mp4", "ext": "mp4", "kind": "video", "size": 1, "width": 1, "height": 1, "duration": 10.0, "added_at": 0, "modified_at": 0,
            "clips": [{ "id": "c", "name": "c", "start": 0.0, "end": 0.06 }]
        }))
        .unwrap();
        lib.insert_item(it);
        app.lib = Some(lib);
        app.act(Action::SetClipRange("v".into(), "c".into(), -0.04, 0.06));
        app.act(Action::SetClipRange("v".into(), "c".into(), 9.0, 10.5));
        app.process_actions(&ctx);
        let c = &app.lib.as_ref().unwrap().items["v"].clips[0];
        assert_eq!((c.start, c.end), (9.0, 10.0));
        app.act(Action::SetClipRange("v".into(), "c".into(), -0.04, 0.06));
        app.process_actions(&ctx);
        let c = &app.lib.as_ref().unwrap().items["v"].clips[0];
        assert!(c.start >= 0.0, "{}", c.start);
        drop(app);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn marks_make_a_clip() {
        assert_eq!(clip_from_marks((Some(10.0), Some(20.0)), 50.0, 100.0), (10.0, 20.0));
        assert_eq!(clip_from_marks((Some(10.0), None), 15.0, 100.0), (10.0, 15.0), "to the playhead");
        assert_eq!(clip_from_marks((Some(10.0), None), 5.0, 100.0), (10.0, 100.0), "playhead before in: to the end");
        assert_eq!(clip_from_marks((None, Some(8.0)), 50.0, 100.0), (0.0, 8.0));
    }

    #[test]
    fn searching_everywhere_ignores_the_selected_folder() {
        let mut it: Item = serde_json::from_value(serde_json::json!({
            "id": "a", "name": "n", "file_name": "n.png", "ext": "png", "size": 1, "width": 1, "height": 1,
            "added_at": 0, "modified_at": 0
        }))
        .unwrap();
        let other = View::Folder("other".into());
        assert!(!in_view(&other, false, &it));
        assert!(in_view(&other, true, &it));
        it.deleted = true;
        assert!(!in_view(&other, true, &it));
        assert!(in_view(&View::Trash, false, &it));
    }

    #[test]
    fn switching_libraries_discards_background_results_from_the_previous_library() {
        let ctx = egui::Context::default();
        let mut app = App::with_config(&ctx, Config::default());
        let base = std::env::temp_dir().join(format!("orangelink-switch-iso-{}", crate::model::new_id()));
        let (lib_a, lib_b) = (base.join("libA"), base.join("libB"));
        let a = Library::create(&lib_a).unwrap();
        drop(Library::create(&lib_b).unwrap());
        app.lib = Some(a);

        // Simulate an in-flight import and an in-flight duplicate search started for Library A.
        let (imp_tx, imp_rx) = std::sync::mpsc::channel();
        let imp_cancel = Arc::new(AtomicBool::new(false));
        app.import = Some(ImportRun {
            rx: imp_rx,
            cancel: imp_cancel.clone(),
            silent: false,
            progress: Some((0, 1)),
            imported: 0,
            duplicates: 0,
            failed: 0,
            errors: Vec::new(),
            new: Vec::new(),
        });
        let (dup_tx, dup_rx) = std::sync::mpsc::channel();
        let dup_cancel = app.new_dup_search();
        app.dupes.exact_rx = Some(dup_rx);

        // Switch to Library B (confirming cancellation of Library A's jobs).
        app.apply_confirmed(Confirmed::SwitchLibrary(lib_b.clone()));
        assert!(imp_cancel.load(Ordering::Relaxed), "Library A's import must be cancelled");
        assert!(dup_cancel.load(Ordering::Relaxed), "Library A's duplicate search must be cancelled");

        // Late results arriving from Library A's threads must NOT land in Library B.
        let late_item: Item = serde_json::from_value(serde_json::json!({
            "id": "from_a", "name": "late", "file_name": "late.png", "ext": "png", "kind": "image",
            "size": 1, "width": 10, "height": 10, "added_at": 0, "modified_at": 0
        }))
        .unwrap();
        let _ = imp_tx.send(ImportEvent::Imported(late_item));
        let _ = imp_tx.send(ImportEvent::Finished);
        let _ = dup_tx.send(vec![vec!["from_a".into(), "from_a2".into()]]);

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while app.lib_loading.is_some() && std::time::Instant::now() < deadline {
            app.poll_library_loading();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        app.poll_import();
        app.poll_exact_duplicates();

        let opened_b = app.lib.as_ref().expect("Library B opened");
        assert_eq!(opened_b.root, lib_b);
        assert!(!opened_b.items.contains_key("from_a"), "Library A's late import must never enter Library B");
        assert!(!matches!(app.view, View::Ids { .. }), "Library A's duplicate results must not overwrite Library B's view");
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// `cargo test --release large_library_timing -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn large_library_timing() {
        use std::time::Instant;
        const N: usize = 20_000;
        let root = std::env::temp_dir().join(format!("orangelink-big-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        let words = ["角色", "場景", "背景", "教學", "直播", "精華", "音效", "BGM", "立繪", "Logo"];
        let subtitle: String = (0..400).map(|i| format!("第 {i} 句台詞，大家好歡迎收看。\n")).collect();
        let t = Instant::now();
        for i in 0..N {
            let mut it: Item = serde_json::from_value(serde_json::json!({
                "id": crate::model::new_id(), "name": format!("素材_{i:05}_{}", words[i % 10]),
                "file_name": format!("f{i}.png"), "ext": if i % 5 == 0 { "mp4" } else { "png" },
                "size": 1000 + i, "width": 1920, "height": if i % 3 == 0 { 1920 } else { 1080 },
                "added_at": i as i64 * 1000, "modified_at": 0, "rating": i % 6,
                "tags": [words[i % 10], words[(i / 10) % 10]],
                "palette": [{ "rgb": [i as u8, 100, 200], "ratio": 0.3 }, { "rgb": [20, 20, 20], "ratio": 0.2 }],
                "source": format!("Z:\\missing\\f{i}.png")
            }))
            .unwrap();
            if i % 10 == 0 {
                it.text = Some(subtitle.clone());
            }
            let id = it.id.clone();
            std::fs::create_dir_all(root.join("images").join(format!("{id}.info"))).unwrap();
            lib.insert_item(it);
            lib.touch(&id);
        }
        lib.flush().unwrap();
        println!("create + write {N} items: {:?}", t.elapsed());

        let t = Instant::now();
        let lib = Library::open(&root).unwrap();
        println!("open (read + parse + missing check): {:?}", t.elapsed());
        assert_eq!(lib.items.len(), N);

        let live: Vec<&Item> = lib.items.values().filter(|i| !i.deleted).collect();
        for q in ["", "角色", "台詞", "不存在的字", "授權:內部", "missing", "Été"] {
            let c = Criteria::new(&SavedFilter { search: q.into(), ..Default::default() });
            let t = Instant::now();
            let n = live.iter().filter(|it| c.matches(it)).count();
            println!("search {q:?}: {n} hits in {:?}", t.elapsed());
        }
        let t = Instant::now();
        let folders: Vec<Criteria> = lib.meta.smart_folders.iter().filter(|s| !s.group).map(|s| Criteria::new(&s.filter)).collect();
        let total: usize = folders.iter().map(|c| live.iter().filter(|it| c.matches(it)).count()).sum();
        println!("smart folder counts ({} folders, {total} matches): {:?}", folders.len(), t.elapsed());
        let t = Instant::now();
        let mut v = live.clone();
        v.sort_by_cached_key(|it| (it.name.to_lowercase(), it.id.clone()));
        println!("sort by name: {:?}", t.elapsed());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn thumbnail_textures_stay_under_the_limit() {
        let used = |n: u64| (0..n).map(|i| (format!("t{i}"), i, 100)).collect::<Vec<_>>();
        assert!(lru_victims(used(10), 10, 1000).is_empty());
        assert_eq!(lru_victims(used(12), 12, 1000), vec!["t0".to_string(), "t1".to_string()], "oldest go first");
        // Counted in bytes: one big tile weighs as much as many small ones.
        let mixed = vec![("big".into(), 1, 900), ("a".into(), 2, 100), ("b".into(), 3, 100)];
        assert_eq!(lru_victims(mixed, 9, 300), vec!["big".to_string()]);
        // On screen this frame: kept even over the limit.
        let mut on_screen = used(3);
        on_screen.iter_mut().for_each(|e| e.1 = 7);
        assert!(lru_victims(on_screen, 7, 200).is_empty());
    }

    #[test]
    fn vertical_crop_stays_inside_the_frame() {
        assert_eq!(crop_9x16(1920, 1080, 0.5), Some((608, 656)));
        assert_eq!(crop_9x16(1920, 1080, 0.0), Some((608, 0)));
        assert_eq!(crop_9x16(1920, 1080, 1.0), Some((608, 1312)));
        assert_eq!(crop_9x16(1080, 1920, 0.5), None, "already portrait");
        assert_eq!(crop_9x16(0, 0, 0.5), None);
    }

    #[test]
    fn search_finds_the_best_matching_line() {
        let cue = |t: f64, text: &str| crate::media::Cue { start: t, end: t + 1.0, text: text.into() };
        let subs = Subtitles {
            id: "a".into(),
            path: None,
            cues: vec![cue(0.0, "大家好"), cue(5.0, "不能拉我啊"), cue(9.0, "拉我 Center 位")],
            search: String::new(),
            last_cue: None,
            focus: None,
            scroll_to_focus: false,
            matches: None,
            hit: 0,
            edit: Default::default(),
        };
        assert_eq!(subs.find("拉我"), Some(1), "the first of equally good lines");
        assert_eq!(subs.find("拉我 center"), Some(2), "more words matched wins");
        assert_eq!(subs.find("授權:內部 大家"), Some(0), "field terms are ignored");
        assert_eq!(subs.find("不存在"), None);
        assert_eq!(subs.find(""), None);
    }

    #[test]
    fn failures_read_as_errors() {
        assert!(looks_like_error("匯出失敗：拒絕存取"));
        assert!(looks_like_error("無法開啟：找不到程式"));
        assert!(!looks_like_error("已匯出 3 個檔案"));
        // Only the first line counts: a finished import listing one failed file is not an error.
        assert!(!looks_like_error("匯入完成：5 個新項目\n無法讀取 a.png"));
    }

    #[test]
    fn filter_combinations() {
        let item = |id: &str, ext: &str, rating: u8, tags: &[&str], rgb: [u8; 3]| -> Item {
            let mut it: Item = serde_json::from_value(serde_json::json!({
                "id": id, "name": id, "file_name": format!("{id}.{ext}"), "ext": ext, "kind": "image", "size": 1,
                "width": 10, "height": 10, "added_at": 0, "modified_at": 0, "rating": rating, "tags": tags
            }))
            .unwrap();
            it.palette = vec![crate::model::PaletteColor { rgb, ratio: 0.5 }];
            it
        };
        let items = [
            item("red-png", "png", 5, &["貓"], [230, 60, 60]),
            item("blue-jpg", "jpg", 3, &["貓", "狗"], [60, 120, 230]),
            item("red-webp", "webp", 1, &[], [225, 70, 55]),
            item("blue-png", "png", 0, &["狗"], [50, 110, 240]),
        ];
        let hits = |f: SavedFilter| -> Vec<&str> {
            let c = Criteria::new(&f);
            items.iter().filter(|it| c.matches(it)).map(|it| it.id.as_str()).collect()
        };
        let exts = |e: &[&str]| e.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(hits(SavedFilter { exts: exts(&["png", "jpg"]), ..Default::default() }), ["red-png", "blue-jpg", "blue-png"], "any of the formats");
        assert_eq!(hits(SavedFilter { exts: exts(&["png"]), min_rating: 1, ..Default::default() }), ["red-png"]);
        assert_eq!(hits(SavedFilter { color: Some([230, 60, 60]), ..Default::default() }), ["red-png", "red-webp"]);
        assert_eq!(hits(SavedFilter { color: Some([60, 120, 230]), tags: vec!["貓".into()], ..Default::default() }), ["blue-jpg"]);
        assert_eq!(
            hits(SavedFilter { exts: exts(&["png", "webp"]), color: Some([230, 60, 60]), min_rating: 2, ..Default::default() }),
            ["red-png"],
            "all conditions together"
        );
        assert!(hits(SavedFilter { exts: exts(&["gif"]), ..Default::default() }).is_empty());
    }

    #[test]
    fn search_and_filters() {
        let mut it: Item = serde_json::from_value(serde_json::json!({
            "id": "a", "name": "直播精華", "file_name": "a.mp4", "ext": "mp4", "kind": "video", "size": 1,
            "width": 1920, "height": 1080, "added_at": 0, "modified_at": 0, "rating": 3,
            "tags": ["小橘", "遊戲"], "annotation": "第三場", "url": "https://example.com/v"
        }))
        .unwrap();
        it.text = Some("大家好\n不能拉我啊".into());
        let f = |search: &str| SavedFilter { search: search.into(), ..Default::default() };
        let hit = |it: &Item, filter: SavedFilter| Criteria::new(&filter).matches(it);

        // Every word must match something: name, tag, note, url, extension or dialogue.
        assert!(hit(&it, f("直播 小橘")) && hit(&it, f("第三場")) && hit(&it, f("example.com")));
        assert!(hit(&it, f("mp4")) && hit(&it, f("拉我")));
        assert!(!hit(&it, f("直播 不存在")));
        assert!(hit(&it, f("")), "no search matches everything");

        assert!(hit(&it, SavedFilter { tags: vec!["小橘".into(), "遊戲".into()], ..Default::default() }));
        assert!(!hit(&it, SavedFilter { tags: vec!["小橘".into(), "音樂".into()], ..Default::default() }));
        assert!(hit(&it, SavedFilter { min_rating: 3, ..Default::default() }));
        assert!(!hit(&it, SavedFilter { min_rating: 4, ..Default::default() }));
        assert!(hit(&it, SavedFilter { kind: Some(MediaKind::Video), ext: Some("mp4".into()), ..Default::default() }));
        assert!(!hit(&it, SavedFilter { kind: Some(MediaKind::Audio), ..Default::default() }));
        assert!(!hit(&it, SavedFilter { untagged: true, ..Default::default() }));
        assert!(hit(&it, SavedFilter { uncategorized: true, ..Default::default() }));
        it.folders.push("f".into());
        assert!(!hit(&it, SavedFilter { uncategorized: true, ..Default::default() }));
        assert!(hit(&it, SavedFilter { orientation: Some(crate::model::Orientation::Landscape), ..Default::default() }));
    }

    #[test]
    fn field_search_terms() {
        let mut it: Item = serde_json::from_value(serde_json::json!({
            "id": "a", "name": "訪談", "file_name": "a.mp4", "ext": "mp4", "size": 1,
            "width": 0, "height": 0, "added_at": 0, "modified_at": 0
        }))
        .unwrap();
        it.fields.insert("授權".into(), "內部使用".into());
        let hit_in = |it: &Item, q: &str| Criteria::new(&SavedFilter { search: q.into(), ..Default::default() }).matches(it);
        let hit = |q: &str| hit_in(&it, q);
        assert!(hit("授權:內部") && hit("授權：使用") && hit("授權:") && hit("內部"));
        assert!(!hit("授權:公開") && !hit("客戶:") && !hit("客戶:內部"));

        it.name = "Logo_Final ÉTÉ".into();
        let hit = |q: &str| hit_in(&it, q);
        assert!(hit("logo") && hit("LOGO_f") && hit("été") && hit("final") && !hit("logos"));
    }

    #[test]
    fn smart_folder_conditions() {
        let root = std::env::temp_dir().join(format!("orangelink-smart-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        let mk = |id: &str, name: &str, ext: &str, kind: &str, dur: Option<f64>| -> Item {
            serde_json::from_value(serde_json::json!({
                "id": id, "name": name, "file_name": format!("{name}.{ext}"), "ext": ext, "kind": kind, "size": 1,
                "width": 1920, "height": 1080, "added_at": 0, "modified_at": 0, "duration": dur
            }))
            .unwrap()
        };
        let mut stream = mk("s", "直播", "mp4", "video", Some(3.0 * 3600.0));
        let mut short = mk("c", "短片", "mp4", "video", Some(40.0));
        short.clips.push(crate::model::Clip { id: "k".into(), name: "候選 01".into(), start: 0.0, end: 5.0, ..Default::default() });
        short.use_count = 2;
        short.last_used = Some(crate::model::now_ms());
        stream.last_used = Some(crate::model::now_ms() - 40 * 86_400_000);
        let srt = mk("t", "短片", "srt", "other", None);
        let song = mk("a", "歌", "mp3", "audio", Some(200.0));
        for it in [stream, short, srt, song] {
            lib.insert_item(it);
        }
        lib.missing.insert("a".into());
        let ids = |f: SavedFilter| {
            let c = Criteria::for_library(&f, &lib);
            let mut v: Vec<&str> = lib.items.values().filter(|i| c.matches(i)).map(|i| i.id.as_str()).collect();
            v.sort();
            v
        };
        let d = SavedFilter::default;
        assert_eq!(ids(SavedFilter { kinds: vec![MediaKind::Video, MediaKind::Audio], ..d() }), ["a", "c", "s"]);
        assert_eq!(ids(SavedFilter { min_duration: Some(60.0), max_duration: Some(3600.0), ..d() }), ["a"]);
        assert_eq!(ids(SavedFilter { has_clips: Some(true), ..d() }), ["c"]);
        assert_eq!(ids(SavedFilter { has_candidates: true, ..d() }), ["c"]);
        assert_eq!(ids(SavedFilter { has_subtitle: Some(true), ..d() }), ["c"], "the library's 短片.srt");
        assert_eq!(ids(SavedFilter { has_subtitle: Some(false), ..d() }), ["a", "s"], "only video and audio");
        assert_eq!(ids(SavedFilter { missing: true, ..d() }), ["a"]);
        assert_eq!(ids(SavedFilter { never_used: true, kind: Some(MediaKind::Video), ..d() }), ["s"]);
        assert_eq!(ids(SavedFilter { used_days: Some(30), ..d() }), ["c"]);
        // The built-in 待處理的直播: long videos without clips.
        let todo = SavedFilter { kind: Some(MediaKind::Video), min_duration: Some(1800.0), has_clips: Some(false), ..d() };
        assert_eq!(ids(todo), ["s"]);
        // Seeding again adds only the groups not there.
        lib.seed_default_smart_folders();
        let n = lib.meta.smart_folders.len();
        // 依類型 repeated the sidebar's 類型 section, one for one.
        assert!(lib.meta.smart_folders.iter().all(|s| s.name != "依類型" && s.name != "圖片"));
        lib.seed_default_smart_folders();
        assert_eq!(lib.meta.smart_folders.len(), n);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn shift_arrows_extend_the_range_from_the_anchor_and_shrink_it_back() {
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        app.visible = ["a", "b", "c", "d", "e", "f"].into_iter().map(String::from).collect();
        app.grid_cols = 2;
        let shift = egui::Modifiers { shift: true, ..Default::default() };
        // The key handler queues a click; the frame applies it before the next key.
        let step = |app: &mut App, delta: i64, mods: egui::Modifiers| {
            app.arrow_step(delta, mods);
            let ctx = app.egui_ctx.clone();
            app.process_actions(&ctx);
        };
        let selected = |app: &App| {
            let mut sel: Vec<String> = app.selected.iter().cloned().collect();
            sel.sort();
            sel.join("")
        };

        // The first arrow with nothing selected picks the first item.
        step(&mut app, 1, egui::Modifiers::NONE);
        assert_eq!((app.anchor.as_deref(), app.caret.as_deref()), (Some("a"), Some("a")));

        // Shift+→ twice: the anchor stays, the caret moves, the range grows.
        step(&mut app, 1, shift);
        step(&mut app, 1, shift);
        assert_eq!((app.anchor.as_deref(), app.caret.as_deref()), (Some("a"), Some("c")));
        assert_eq!(selected(&app), "abc");

        // Shift+← shrinks it instead of getting stuck at the anchor's end.
        step(&mut app, -1, shift);
        assert_eq!(app.caret.as_deref(), Some("b"));
        assert_eq!(selected(&app), "ab");

        // Shift+↓ moves a whole row; past the end it stops at the last item.
        step(&mut app, 2, shift);
        assert_eq!(selected(&app), "abcd");
        step(&mut app, 10, shift);
        assert_eq!(app.caret.as_deref(), Some("f"));
        assert_eq!(selected(&app), "abcdef");

        // A plain arrow drops the range and starts again from where the caret is.
        step(&mut app, -1, egui::Modifiers::NONE);
        assert_eq!((app.anchor.as_deref(), app.caret.as_deref()), (Some("e"), Some("e")));
        assert_eq!(selected(&app), "e");
        assert_eq!(app.scroll_to.as_deref(), Some("e"));
    }

    #[test]
    fn batch_rename_is_undoable_and_skips_missing_ids_safely() {
        let root = std::env::temp_dir().join(format!("orangelink-rename-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        for (id, name) in [("a", "甲"), ("b", "乙")] {
            let it: Item = serde_json::from_value(serde_json::json!({
                "id": id, "name": name, "file_name": format!("{id}.png"), "ext": "png",
                "kind": "image", "size": 1, "width": 10, "height": 10, "added_at": 0, "modified_at": 0
            }))
            .unwrap();
            lib.insert_item(it);
        }
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        app.lib = Some(lib);

        // Missing ID in the middle must not shift names onto the wrong item.
        app.apply_batch_rename(vec!["a".into(), "gone".into(), "b".into()], "{name}_{n}".into(), 1, String::new(), String::new());
        let lib = app.lib.as_ref().unwrap();
        assert_eq!(lib.items["a"].name, "甲_01");
        assert_eq!(lib.items["b"].name, "乙_02");
        assert!(app.can_undo());

        app.restore_items(false);
        let lib = app.lib.as_ref().unwrap();
        assert_eq!(lib.items["a"].name, "甲");
        assert_eq!(lib.items["b"].name, "乙");

        // Placeholders {date}, {w}x{h}, {ext} and find/replace work together.
        {
            let lib = app.lib.as_mut().unwrap();
            let it = lib.items.get_mut("a").unwrap();
            it.name = "draft_hero".into();
            it.width = 1920;
            it.height = 1080;
            it.ext = "png".into();
            it.added_at = 1_700_000_000; // 2023-11-14 UTC
        }
        let preview = app.batch_rename_preview(&["a".into()], "{date}_{name}_{w}x{h}_{ext}_{n}", 1, "draft_", "final_");
        assert_eq!(preview[0].2, "20231114_final_hero_1920x1080_png_01");
        assert!(app.can_redo());

        app.restore_items(true);
        let lib = app.lib.as_ref().unwrap();
        assert_eq!(lib.items["a"].name, "甲_01");
        assert_eq!(lib.items["b"].name, "乙_02");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ungrouped_tag_rename_is_undoable() {
        let root = std::env::temp_dir().join(format!("orangelink-tagundo-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        let it: Item = serde_json::from_value(serde_json::json!({
            "id": "a", "name": "a", "file_name": "a.png", "ext": "png",
            "kind": "image", "size": 1, "width": 10, "height": 10,
            "added_at": 0, "modified_at": 0, "tags": ["舊標籤"]
        }))
        .unwrap();
        lib.insert_item(it);
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        app.lib = Some(lib);
        // Baseline frame captures initial LibraryMeta structure.
        app.track_structure();
        assert!(!app.can_undo());

        // Renaming a tag that belongs to no TagGroup still captures affected items.
        app.lib.as_mut().unwrap().rename_tag("舊標籤", "新標籤");
        app.track_structure();
        assert_eq!(app.lib.as_ref().unwrap().items["a"].tags, vec!["新標籤"]);
        assert!(app.can_undo());

        app.restore_items(false);
        assert_eq!(app.lib.as_ref().unwrap().items["a"].tags, vec!["舊標籤"]);
        app.restore_items(true);
        assert_eq!(app.lib.as_ref().unwrap().items["a"].tags, vec!["新標籤"]);

        let _ = std::fs::remove_dir_all(&root);
    }

    fn undo_test_app(name: &str) -> (App, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("orangelink-{name}-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        let it: Item = serde_json::from_value(serde_json::json!({
            "id": "a", "name": "a", "file_name": "a.png", "ext": "png",
            "kind": "image", "size": 1, "width": 10, "height": 10,
            "added_at": 0, "modified_at": 0
        }))
        .unwrap();
        lib.insert_item(it);
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        app.lib = Some(lib);
        app.track_structure();
        (app, root)
    }

    #[test]
    fn deleting_for_good_is_not_an_undo_step_and_undo_keeps_what_it_ignores() {
        let (mut app, root) = undo_test_app("ignoredundo");
        app.lib.as_mut().unwrap().meta.ignored_sources.push("gone-1".into());
        app.lib.as_mut().unwrap().touch_meta();
        app.track_structure();
        assert!(!app.can_undo(), "deleting for good made a step that undo would wipe the ignore list with");

        // A real structural step undone later must not take earlier ignores with it.
        app.lib.as_mut().unwrap().add_folder("F", None);
        app.track_structure();
        app.lib.as_mut().unwrap().meta.ignored_sources.push("gone-2".into());
        app.lib.as_mut().unwrap().touch_meta();
        app.restore_items(false);
        let lib = app.lib.as_ref().unwrap();
        assert!(lib.meta.folders.is_empty());
        assert_eq!(lib.meta.ignored_sources, ["gone-1", "gone-2"]);
        app.restore_items(true);
        assert_eq!(app.lib.as_ref().unwrap().meta.ignored_sources, ["gone-1", "gone-2"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn undoing_a_new_folder_takes_it_off_the_items_and_redo_puts_it_back() {
        let (mut app, root) = undo_test_app("folderundo");
        let f = app.lib.as_mut().unwrap().add_folder("F", None);
        app.track_structure();
        // Put the item in F without an item step of its own.
        let lib = app.lib.as_mut().unwrap();
        lib.items.get_mut("a").unwrap().folders = vec![f.clone()];
        lib.touch("a");
        app.restore_items(false);
        let lib = app.lib.as_ref().unwrap();
        assert!(lib.meta.folders.is_empty());
        assert!(lib.items["a"].folders.is_empty(), "the item still names a folder that is gone");
        assert_eq!(lib.missing_folder_refs(), 0);
        app.restore_items(true);
        let lib = app.lib.as_ref().unwrap();
        assert_eq!(lib.items["a"].folders, [f], "redo brought the folder back without its items");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn undoing_items_that_were_deleted_for_good_adds_no_empty_step() {
        let (mut app, root) = undo_test_app("deletedundo");
        app.edit_items(&["a".to_string()], |it| it.name = "b".into());
        app.lib.as_mut().unwrap().items.remove("a");
        assert!(app.can_undo());
        app.restore_items(false);
        assert!(!app.can_redo(), "an empty step was pushed to redo");
        assert!(!app.can_undo());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_new_field_and_its_value_are_undone_with_one_ctrl_z() {
        let (mut app, root) = undo_test_app("fieldundo");
        let ctx = egui::Context::default();
        app.apply(&ctx, Action::SetField(vec!["a".into()], "作者".into(), "我".into()));
        app.track_structure();
        let lib = app.lib.as_ref().unwrap();
        assert_eq!(lib.items["a"].fields.get("作者").map(String::as_str), Some("我"));
        assert!(lib.meta.fields.iter().any(|f| f == "作者"));

        app.restore_items(false);
        let lib = app.lib.as_ref().unwrap();
        assert!(lib.items["a"].fields.is_empty(), "the value outlived the undo");
        assert!(!lib.meta.fields.iter().any(|f| f == "作者"), "the field outlived the undo");
        assert!(!app.can_undo(), "setting a field took more than one step");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn undo_in_the_same_frame_as_a_structure_edit_undoes_that_edit() {
        let (mut app, root) = undo_test_app("frameundo");
        app.edit_items(&["a".to_string()], |it| it.name = "b".into());
        // A field added this frame, not yet seen by the end-of-frame tracking.
        app.lib.as_mut().unwrap().add_field("x");
        app.restore_items(false);
        let lib = app.lib.as_ref().unwrap();
        assert!(!lib.meta.fields.iter().any(|f| f == "x"), "the newest edit was not the one undone");
        assert_eq!(lib.items["a"].name, "b");
        app.track_structure();
        assert!(app.can_redo(), "the end of the frame cleared the redo");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_toasts_undo_does_not_take_back_a_newer_structure_edit_instead() {
        let (mut app, root) = undo_test_app("toastundo");
        app.edit_items(&["a".to_string()], |it| it.name = "b".into());
        let seq = app.edits.seq;
        app.lib.as_mut().unwrap().add_field("x");
        app.apply(&egui::Context::default(), Action::UndoStep(seq));
        let lib = app.lib.as_ref().unwrap();
        assert_eq!(lib.items["a"].name, "b", "an older step was undone past a newer one");
        assert!(lib.meta.fields.iter().any(|f| f == "x"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_item_sent_back_to_the_trash_by_undo_is_no_longer_selected() {
        let (mut app, root) = undo_test_app("trashundo");
        let mut trashed = app.lib.as_ref().unwrap().items["a"].clone();
        trashed.deleted = true;
        app.record_undo(vec![trashed], false);
        app.selected.insert("a".into());
        app.restore_items(false);
        assert!(app.lib.as_ref().unwrap().items["a"].deleted);
        assert!(app.selected.is_empty(), "a hidden trashed item stayed selected");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn floating_window_blocks_shortcuts_and_closes_topmost_first() {
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        assert!(!app.has_floating_window());
        assert!(!app.close_top_floating_window());

        app.show_ai_log = true;
        app.show_shortcuts = true;
        app.whisper.open = true;
        assert!(app.has_floating_window());

        // Closes topmost first without wiping underlying floating windows.
        assert!(app.close_top_floating_window());
        assert!(!app.whisper.open && app.show_shortcuts && app.show_ai_log);
        assert!(app.close_top_floating_window());
        assert!(!app.show_shortcuts && app.show_ai_log);
        assert!(app.close_top_floating_window());
        assert!(!app.has_floating_window());
    }

    #[test]
    fn focusing_the_search_box_leaves_the_preview() {
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        app.viewer = Some(Viewer::new("v1".into()));
        app.focus_search_box(true);
        assert!(app.viewer.is_none(), "the top bar with the search box is hidden while previewing");
        assert!(app.focus_search);
        assert_eq!(app.scroll_to.as_deref(), Some("v1"));
    }

    #[test]
    fn ctrl_k_and_ctrl_f_work_while_previewing() {
        let root = std::env::temp_dir().join(format!("orangelink-prevkeys-{}", crate::model::new_id()));
        let lib = Library::create(&root).unwrap();
        let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
        let press = |app: &mut App, ctx: &egui::Context, key| {
            let ev = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: ctrl };
            let _ = ctx.run(egui::RawInput { events: vec![ev], modifiers: ctrl, ..Default::default() }, |ctx| {
                app.handle_keys(ctx);
                app.process_actions(ctx);
            });
        };
        let ctx = egui::Context::default();
        let mut app = App::with_config(&ctx, Config::default());
        app.lib = Some(lib);
        app.viewer = Some(Viewer::new("v1".into()));
        press(&mut app, &ctx, egui::Key::K);
        assert!(app.palette.is_some(), "Ctrl+K opens the palette over the preview");
        assert!(app.viewer.is_some(), "and the preview stays");
        app.palette = None;
        press(&mut app, &ctx, egui::Key::F);
        assert!(app.viewer.is_none(), "Ctrl+F leaves the preview for the search box");
        assert!(app.focus_search);
        drop(app);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn close_viewer_clears_studio_state() {
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        app.viewer = Some(Viewer { zoom: 2.0, pan: egui::Vec2::new(10.0, 20.0), ..Viewer::new("v1".into()) });
        app.mark = (Some(1.0), Some(5.0));
        app.crop_frame = Some(0.5);
        app.viewer_tags_open = true;
        app.clip_ui.sel.insert("c1".into());
        app.text_cues_cache = Some(("v1".into(), vec![crate::media::Cue { start: 0.0, end: 1.0, text: "hi".into() }]));

        app.close_viewer(true);
        assert!(app.viewer.is_none());
        assert_eq!(app.scroll_to.as_deref(), Some("v1"));
        assert_eq!(app.mark, (None, None));
        assert_eq!(app.crop_frame, None);
        assert!(!app.viewer_tags_open);
        assert!(app.clip_ui.sel.is_empty());
        assert!(app.text_cues_cache.is_none());
    }

    #[test]
    fn the_subtitle_list_scrolls_to_a_found_line_once_and_then_scrolls_freely() {
        let cue = |t: f64| crate::media::Cue { start: t, end: t + 1.0, text: "x".into() };
        let mut subs = Subtitles {
            id: "a".into(),
            path: None,
            cues: vec![cue(0.0), cue(5.0), cue(9.0)],
            search: String::new(),
            last_cue: None,
            focus: None,
            scroll_to_focus: false,
            matches: None,
            hit: 0,
            edit: Default::default(),
        };
        assert!(subs.matching().is_empty(), "no search: no line is a hit");
        subs.search = "x".into();
        assert_eq!(*subs.matching(), vec![0, 1, 2]);
        subs.search = "y".into();
        assert!(subs.matching().is_empty());
        let found = subs.matching();
        assert!(std::rc::Rc::ptr_eq(&found, &subs.matching()), "searched again with the same words");
        subs.search.clear();
        subs.focus_on(Some(2));
        assert_eq!(subs.scroll_target(None), Some(2));
        // The playhead is not on the line yet: the line stays marked, the list is free.
        assert_eq!(subs.scroll_target(None), None, "the list was held on the found line");
        assert_eq!(subs.focus, Some(2));
        assert_eq!(subs.scroll_target(Some(1)), Some(1), "following playback still scrolls");
    }

    /// Searching the 字幕 tab hid every other line, so a found line had no
    /// context; now all lines stay and ‹ › go through the hits.
    #[test]
    fn subtitle_search_steps_through_the_hits_among_all_lines() {
        let cue = |t: f64, text: &str| crate::media::Cue { start: t, end: t + 1.0, text: text.into() };
        let mut subs = Subtitles {
            id: "a".into(),
            path: None,
            cues: vec![cue(0.0, "老闆好"), cue(5.0, "今天"), cue(9.0, "老闆再見"), cue(12.0, "掰")],
            search: "老闆".into(),
            last_cue: None,
            focus: None,
            scroll_to_focus: false,
            matches: None,
            hit: 0,
            edit: Default::default(),
        };
        assert_eq!(subs.step_hit(0), Some(0));
        assert_eq!(subs.step_hit(1), Some(2));
        assert_eq!(subs.step_hit(1), Some(0), "round from the last hit to the first");
        assert_eq!(subs.step_hit(-1), Some(2), "and back");
        assert_eq!(subs.focus, Some(2));
        subs.search = "沒有".into();
        assert_eq!(subs.step_hit(1), None);
    }

    #[test]
    fn the_multi_selection_summary_is_reused_until_the_selection_or_library_changes() {
        let root = std::env::temp_dir().join(format!("orangelink-multisum-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        for (id, rating, tags) in [("a", 3, vec!["x", "y", "z"]), ("b", 3, vec!["z", "x"]), ("c", 1, vec!["x"])] {
            let it: Item = serde_json::from_value(serde_json::json!({
                "id": id, "name": id, "file_name": "a.png", "ext": "png", "kind": "image", "size": 10,
                "width": 1, "height": 1, "added_at": 0, "modified_at": 0, "rating": rating, "tags": tags
            }))
            .unwrap();
            lib.insert_item(it);
        }
        lib.add_field("作者");
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        app.lib = Some(lib);
        app.visible = vec!["a".into(), "b".into(), "c".into()];
        app.selected.extend(["a".to_string(), "b".to_string()]);
        let first = app.multi_summary();
        assert_eq!(first.common_tags, vec!["x", "z"]);
        assert_eq!(first.rating, Some(3));
        assert_eq!(first.size, 20);
        assert_eq!(first.fields, vec![("作者".to_string(), Some(String::new()))]);
        assert!(std::rc::Rc::ptr_eq(&first, &app.multi_summary()), "recomputed with nothing changed");

        app.selected.insert("c".into());
        let more = app.multi_summary();
        assert_eq!(more.common_tags, vec!["x"]);
        assert_eq!(more.rating, None);

        let lib = app.lib.as_mut().unwrap();
        lib.items.get_mut("c").unwrap().fields.insert("作者".into(), "我".into());
        lib.touch("c");
        assert_eq!(app.multi_summary().fields[0].1, None, "a library edit was not picked up");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_cached_stats_count_items_in_missing_folders_and_an_all_trash_library_as_empty() {
        let (mut app, root) = undo_test_app("cachedstats");
        app.lib.as_mut().unwrap().items.get_mut("a").unwrap().folders.push("gone".into());
        app.lib.as_mut().unwrap().touch("a");
        assert_eq!(app.with_sidebar_stats(|s| (s.missing_folder_refs, s.total)), (1, 1));
        app.lib.as_mut().unwrap().items.get_mut("a").unwrap().deleted = true;
        app.lib.as_mut().unwrap().touch("a");
        assert_eq!(app.with_sidebar_stats(|s| s.total), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn paging_the_preview_drops_the_last_videos_9_16_frame() {
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        app.viewer = Some(Viewer::new("v1".into()));
        app.crop_frame = Some(0.25);
        app.mark = (Some(1.0), Some(5.0));
        app.clip_ui.sel.insert("c1".into());
        app.viewer_tags_open = true;
        app.open_viewer_at("v2".into());
        assert_eq!(app.crop_frame, None, "the next video inherited the 9:16 frame");
        assert_eq!(app.mark, (None, None));
        assert!(app.clip_ui.sel.is_empty());
        assert!(!app.viewer_tags_open);
    }

    #[test]
    fn sidebar_stats_counts_items_kinds_and_trash() {
        let root = std::env::temp_dir().join(format!("orangelink-stats-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        let mk = |id: &str, kind: &str, size: u64, deleted: bool, folders: &[&str], tags: &[&str]| -> Item {
            serde_json::from_value(serde_json::json!({
                "id": id, "name": id, "file_name": format!("{id}.bin"), "ext": "bin",
                "kind": kind, "size": size, "width": 0, "height": 0,
                "added_at": 0, "modified_at": 0, "deleted": deleted,
                "folders": folders, "tags": tags
            }))
            .unwrap()
        };
        lib.insert_item(mk("i1", "image", 100, false, &["f1"], &["t1"]));
        lib.insert_item(mk("v1", "video", 250, false, &[], &[]));
        lib.insert_item(mk("a1", "audio", 50, false, &[], &["t1"]));
        lib.insert_item(mk("d1", "other", 999, true, &[], &[]));
        if let Some(it) = lib.items.get_mut("a1") {
            it.source = Some(root.join("elsewhere.bin"));
        }

        let stats = crate::ui::SidebarStats::compute(&lib);
        assert_eq!(stats.total, 3);
        assert_eq!(stats.trash, 1);
        assert_eq!(stats.total_size, 400);
        assert_eq!(stats.uncategorized, 2);
        assert_eq!(stats.untagged, 1);
        assert_eq!(stats.by_kind, [1, 1, 1, 0]);
        assert_eq!(stats.linked, 1);
        assert!(stats.link_badge_tells(), "1 of 3 linked: 🔗 tells them apart");
        if let Some(it) = lib.items.get_mut("v1") {
            it.source = Some(root.join("elsewhere2.bin"));
        }
        let stats = crate::ui::SidebarStats::compute(&lib);
        assert!(!stats.link_badge_tells(), "2 of 3 linked: 🔗 would be on most cells");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn update_check_prompts_instead_of_auto_downloading() {
        let release = || crate::update::Release { tag: "v9.9.9".into() };

        // With auto_update enabled, detecting a newer release opens Dialog::UpdatePrompt.
        let mut app = App::with_config(&egui::Context::default(), Config { auto_update: true, ..Config::default() });
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(Some(release())).unwrap();
        app.update = UpdateState::Checking(rx);
        app.poll_update_check();
        assert_eq!(app.update.new_version(), Some("v9.9.9"));
        assert!(matches!(&app.dialog, Some(Dialog::UpdatePrompt { tag }) if tag == "v9.9.9"));

        // With auto_update disabled, the badge state updates without interrupting with a modal.
        let mut quiet = App::with_config(&egui::Context::default(), Config { auto_update: false, ..Config::default() });
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(Some(release())).unwrap();
        quiet.update = UpdateState::Checking(rx);
        quiet.poll_update_check();
        assert_eq!(quiet.update.new_version(), Some("v9.9.9"));
        assert!(quiet.dialog.is_none());
    }

    #[test]
    fn a_skipped_version_only_shows_the_badge_and_a_newer_one_prompts_again() {
        let check = |skipped: &str, found: &str| {
            let config = Config { auto_update: true, skipped_update: Some(skipped.into()), ..Config::default() };
            let mut app = App::with_config(&egui::Context::default(), config);
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(Some(crate::update::Release { tag: found.into() })).unwrap();
            app.update = UpdateState::Checking(rx);
            app.poll_update_check();
            assert_eq!(app.update.new_version(), Some(found), "the badge still shows");
            app.dialog.is_some()
        };
        assert!(!check("v9.9.9", "v9.9.9"), "the skipped version opens no window");
        assert!(check("v9.9.9", "v9.9.10"), "a newer one does");
    }

    /// Esc in the search box, a tag or note field, or a settings field.
    #[test]
    fn esc_in_a_text_box_leaves_the_box_and_keeps_the_selection() {
        let esc_after_typing = |typing_was_noted: bool| {
            let ctx = egui::Context::default();
            let mut app = App::with_config(&ctx, Config::default());
            app.visible = vec!["a".into()];
            app.selected.insert("a".into());
            let mut text = String::new();
            let frame = |events: Vec<egui::Event>| egui::RawInput { events, ..Default::default() };
            for _ in 0..2 {
                let _ = ctx.run(frame(Vec::new()), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| ui.text_edit_singleline(&mut text).request_focus());
                });
            }
            assert!(ctx.wants_keyboard_input(), "the box has the keyboard");
            if typing_was_noted {
                app.typing = ctx.wants_keyboard_input();
            }
            let esc = egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
            let _ = ctx.run(frame(vec![esc]), |ctx| {
                app.handle_keys(ctx);
                app.process_actions(ctx);
            });
            app.selected.contains("a")
        };
        assert!(esc_after_typing(true));
        // What happened before: egui has dropped the box's focus by the time the keys
        // are handled, so the Esc also cleared the selection.
        assert!(!esc_after_typing(false), "egui keeps the focus through Esc now: `typing` can go");
    }

    #[test]
    fn a_preview_opened_on_an_item_outside_the_grid_stays_open() {
        let root = std::env::temp_dir().join(format!("orangelink-goto-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        for (id, name) in [("v", "直播"), ("s", "直播字幕")] {
            let it: Item = serde_json::from_value(serde_json::json!({
                "id": id, "name": name, "file_name": format!("{id}.mp4"), "ext": "mp4",
                "kind": "video", "size": 1, "width": 10, "height": 10, "added_at": 0, "modified_at": 0
            }))
            .unwrap();
            lib.insert_item(it);
        }
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        app.lib = Some(lib);
        // A search that shows only the other item, as when a related item is opened.
        app.search = "字幕".into();
        app.refresh_visible();
        assert_eq!(app.visible, ["s"]);
        app.open_viewer_at("v".into());
        // The next frame.
        app.refresh_visible();
        app.close_viewer_if_hidden();
        assert_eq!(app.viewer.as_ref().map(|v| v.id.as_str()), Some("v"), "the preview stays open");
        assert!(app.visible.contains(&"v".to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// An import under way, fed by the test instead of an importer thread.
    fn fake_import(app: &mut App) -> std::sync::mpsc::Sender<ImportEvent> {
        let (tx, rx) = std::sync::mpsc::channel();
        app.import = Some(ImportRun {
            rx,
            cancel: Arc::new(AtomicBool::new(false)),
            silent: false,
            progress: Some((1, 4)),
            imported: 0,
            duplicates: 0,
            failed: 0,
            errors: Vec::new(),
            new: Vec::new(),
        });
        tx
    }

    fn queue_import(app: &mut App, root: &std::path::Path) {
        let ctx = app.egui_ctx.clone();
        app.start_import(&ctx, vec![root.join("missing.png")], false, None, Vec::new(), false);
    }

    #[test]
    fn queued_imports_show_in_the_jobs_list_and_are_cancelled_with_the_running_one() {
        let root = std::env::temp_dir().join(format!("orangelink-importq-{}", crate::model::new_id()));
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        app.lib = Some(Library::create(&root).unwrap());
        let tx = fake_import(&mut app);
        queue_import(&mut app, &root);
        queue_import(&mut app, &root);
        assert_eq!(app.import_queue.len(), 2, "a second import waits for the first");

        let list = app.background_jobs();
        let job = list.iter().find(|j| j.kind == jobs::JobKind::Import).expect("the import is listed");
        assert!(job.can_cancel);
        assert!(job.detail.contains("另有 2 批排隊"), "{}", job.detail);

        app.cancel_job(jobs::JobKind::Import);
        assert!(app.import.as_ref().unwrap().cancel.load(Ordering::Relaxed));
        assert!(app.import_queue.is_empty());
        // The cancelled importer still sends Finished; nothing queued starts after it.
        tx.send(ImportEvent::Finished).unwrap();
        app.poll_import();
        assert!(app.import.is_none(), "no queued import started after the cancel");
        assert!(app.background_jobs().iter().all(|j| j.kind != jobs::JobKind::Import));

        let _ = std::fs::remove_dir_all(&root);
    }

    /// Dropping files while an import ran was turned away (匯入進行中，請稍候):
    /// the files had to be dropped again later.
    #[test]
    fn files_dropped_during_an_import_wait_their_turn() {
        let root = std::env::temp_dir().join(format!("orangelink-importdrop-{}", crate::model::new_id()));
        let ctx = egui::Context::default();
        let mut app = App::with_config(&ctx, Config::default());
        app.config.import_mode = crate::config::ImportMode::Copy;
        app.lib = Some(Library::create(&root).unwrap());
        let _tx = fake_import(&mut app);
        app.act(Action::ImportPaths(vec![root.join("a.png")]));
        app.process_actions(&ctx);
        assert_eq!(app.import_queue.len(), 1, "queued, not turned away");
        assert!(app.toast.list.iter().any(|t| t.msg.contains("排在目前的匯入之後")));
        app.config.import_mode = crate::config::ImportMode::Ask;
        app.act(Action::ImportPaths(vec![root.join("b.png")]));
        app.process_actions(&ctx);
        assert!(matches!(&app.dialog, Some(Dialog::ImportMode { .. })), "still asks how to import");
        app.act(Action::ImportPaths(vec![root.join("c.png")]));
        app.process_actions(&ctx);
        assert!(matches!(&app.dialog, Some(Dialog::ImportMode { paths, .. }) if paths == &[root.join("b.png")]), "an open window isn't replaced");
        if let Some(run) = app.import.take() {
            run.cancel.store(true, Ordering::Relaxed);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn copied_tags_folders_and_fields_are_added_to_other_items() {
        let root = std::env::temp_dir().join(format!("orangelink-metacopy-{}", crate::model::new_id()));
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        let mut lib = Library::create(&root).unwrap();
        let folder = lib.add_folder("表情包", None);
        let mk = |id: &str, tags: &[&str]| -> Item {
            serde_json::from_value(serde_json::json!({
                "id": id, "name": id, "file_name": format!("{id}.png"), "ext": "png", "kind": "image", "size": 1,
                "width": 1, "height": 1, "added_at": 0, "modified_at": 0, "tags": tags
            }))
            .unwrap()
        };
        let mut src = mk("src", &["boss", "笑"]);
        src.folders.push(folder.clone());
        src.folders.push("deleted-folder".into());
        src.fields.insert("遊戲".into(), "艾爾登法環".into());
        lib.insert_item(src);
        lib.insert_item(mk("a", &["笑", "舊"]));
        lib.insert_item(mk("b", &[]));
        app.lib = Some(lib);
        let copy = MetaCopy::of(&app.lib.as_ref().unwrap().items["src"]);
        assert_eq!(app.paste_meta(&["a".into(), "b".into(), "src".into()], &copy), 2, "the source already has it all");
        let a = &app.lib.as_ref().unwrap().items["a"];
        assert_eq!(a.tags, ["笑", "舊", "boss"], "added, nothing taken away");
        assert_eq!(a.folders, vec![folder], "a deleted folder isn't given");
        assert_eq!(a.fields.get("遊戲").map(String::as_str), Some("艾爾登法環"));
        app.restore_items(false);
        assert!(app.lib.as_ref().unwrap().items["b"].tags.is_empty(), "one undo step");
        assert_eq!(app.lib.as_ref().unwrap().items["a"].tags, ["笑", "舊"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Nothing showed whether a clip had been exported, so the same Short
    /// was written twice. A finished export is noted on the clip.
    #[test]
    fn a_finished_clip_export_is_noted_on_the_clip() {
        let root = std::env::temp_dir().join(format!("orangelink-exported-{}", crate::model::new_id()));
        let ctx = egui::Context::default();
        let mut app = App::with_config(&ctx, Config::default());
        let mut lib = Library::create(&root).unwrap();
        let mut video: Item = serde_json::from_value(serde_json::json!({
            "id": "v", "name": "v", "file_name": "v.mp4", "ext": "mp4", "kind": "video", "size": 1,
            "width": 1920, "height": 1080, "added_at": 0, "modified_at": 0
        }))
        .unwrap();
        video.clips.push(Clip { id: "c".into(), name: "開場".into(), start: 0.0, end: 5.0, ..Default::default() });
        lib.insert_item(video);
        app.lib = Some(lib);
        let (tx, rx) = std::sync::mpsc::channel();
        app.clips.rx = Some(rx);
        app.clips.current = Some(("v".into(), "c".into(), "Shorts".into()));
        let out = root.join("v_開場_9x16.mp4");
        tx.send(Ok((out.clone(), false, "x264", ""))).unwrap();
        app.poll_clip_export(&ctx);
        let clip = &app.lib.as_ref().unwrap().items["v"].clips[0];
        assert_eq!(clip.exported.len(), 1);
        assert_eq!(clip.exported_with("Shorts").map(|e| &e.path), Some(&out));
        assert!(clip.exported_with("原比例").is_none());
        assert!(app.clips.current.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_finished_import_starts_the_next_queued_one() {
        let root = std::env::temp_dir().join(format!("orangelink-importnext-{}", crate::model::new_id()));
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        app.lib = Some(Library::create(&root).unwrap());
        let tx = fake_import(&mut app);
        queue_import(&mut app, &root);
        tx.send(ImportEvent::Finished).unwrap();
        app.poll_import();
        assert!(app.import.is_some(), "the queued import started");
        assert!(app.import_queue.is_empty());
        if let Some(run) = app.import.take() {
            run.cancel.store(true, Ordering::Relaxed);
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod fuzz_tests {
    use super::*;

    /// Names for exported files and captures: never empty, nothing Windows refuses.
    #[test]
    fn random_file_names() {
        for s in crate::fuzz::strings(4, 20_000) {
            let name = sanitize_file_name(&s);
            assert!(!name.is_empty(), "{s:?}");
            assert!(!name.chars().any(|c| c.is_control() || "<>:\"/\\|?*".contains(c)), "{s:?} -> {name:?}");
            assert!(!name.ends_with(['.', ' ']), "{s:?} -> {name:?}");
        }
    }
}
