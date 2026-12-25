//! Core UI/domain types, action & dialog enums, and lightweight view-model structs.

use super::import_loop::{LinkTo, WebSource};
use super::{file_jobs, filter, jobs, subtitle_edit, InlineEdit};
use crate::{
    config::{ThemePreset, UiDensity},
    library::{Library, LibraryLock},
    model::{Item, MediaKind},
};
use eframe::egui;
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        atomic::AtomicBool,
        mpsc::Receiver,
        Arc,
    },
};

/// Rows of the proportional (justified) view: cells as (index in `visible`,
/// width / height), row height, and the group index for a header row; with each row's top.
pub type JustifiedRow = (Vec<(usize, f32)>, f32, Option<usize>);

pub struct JustifiedLayout {
    /// (library revision, `visible_gen`, width bits, thumbnail size bits, show_card_overlays) it was made for.
    pub key: (u64, u64, u32, u32, bool),
    pub rows: Vec<JustifiedRow>,
    pub tops: Vec<f32>,
    pub total_h: f32,
}

/// See `App::multi_summary`.
#[derive(Default)]
pub struct MultiSummary {
    pub(super) revision: u64,
    pub(super) visible_gen: u64,
    pub(super) selected: HashSet<String>,
    /// Selected items that exist, in the order shown.
    pub ids: Vec<String>,
    pub size: u64,
    /// The rating when all items share it.
    pub rating: Option<u8>,
    /// Tags on every item, in the first item's order.
    pub common_tags: Vec<String>,
    /// Per custom field: the value all items share, or `None` when they differ.
    pub fields: Vec<(String, Option<String>)>,
    pub folders: HashSet<String>,
}

impl MultiSummary {
    pub fn compute(lib: &Library, ids: Vec<String>) -> Self {
        let items: Vec<&Item> = ids.iter().filter_map(|id| lib.items.get(id)).collect();
        let first = items.first();
        let rating = first.map(|f| f.rating).filter(|r| items.iter().all(|i| i.rating == *r));
        let mut tag_count: HashMap<&str, usize> = HashMap::new();
        for it in &items {
            let mut seen = HashSet::new();
            for t in &it.tags {
                if seen.insert(t.as_str()) {
                    *tag_count.entry(t.as_str()).or_default() += 1;
                }
            }
        }
        let common_tags = first
            .map(|f| f.tags.iter().filter(|t| tag_count.get(t.as_str()) == Some(&items.len())).cloned().collect())
            .unwrap_or_default();
        let fields = lib
            .meta
            .fields
            .iter()
            .map(|name| {
                let value = |i: &Item| i.fields.get(name).map_or("", String::as_str).to_string();
                let shared = first.map(|f| value(f)).filter(|v| items.iter().all(|i| value(i) == *v));
                (name.clone(), shared)
            })
            .collect();
        Self {
            size: items.iter().map(|i| i.size).sum(),
            rating,
            common_tags,
            fields,
            folders: items.iter().flat_map(|i| i.folders.iter().cloned()).collect(),
            ids: items.iter().map(|i| i.id.clone()).collect(),
            ..Default::default()
        }
    }
}

#[derive(Clone, PartialEq)]
pub enum View {
    All,
    Uncategorized,
    Untagged,
    Trash,
    Folder(String),
    Kind(MediaKind),
    /// Library items with font file extensions (.ttf, .otf, .ttc, .woff, .woff2, .fon).
    Fonts,
    /// Dedicated browser for fonts installed on this computer.
    InstalledFonts,
    Smart(String),
    /// A fixed, ordered list of items (similarity / duplicate results).
    /// `groups` are the lengths of consecutive runs shown as groups (empty:
    /// one plain list), each with the item to keep first.
    Ids { label: String, ids: Vec<String>, groups: Vec<usize>, source: IdsSource },
}

/// Where a list of items came from, for the results toolbar.
#[derive(Clone, Debug, PartialEq)]
pub enum IdsSource {
    Plain,
    /// Similar thumbnails: to one item, or grouped across the library.
    Similar(Option<String>),
    /// Byte-identical files.
    Exact,
}

#[derive(Clone, Copy, PartialEq)]
pub enum SortKey {
    Added,
    Modified,
    Name,
    FileSize,
    Dimensions,
    Rating,
    LastUsed,
    UseCount,
}

impl SortKey {
    pub const ALL: [SortKey; 8] = [
        SortKey::Added,
        SortKey::Modified,
        SortKey::Name,
        SortKey::FileSize,
        SortKey::Dimensions,
        SortKey::Rating,
        SortKey::LastUsed,
        SortKey::UseCount,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SortKey::Added => t!("加入時間"),
            SortKey::Modified => t!("修改時間"),
            SortKey::Name => t!("名稱"),
            SortKey::FileSize => t!("檔案大小"),
            SortKey::Dimensions => t!("尺寸"),
            SortKey::Rating => t!("評分"),
            SortKey::LastUsed => t!("最近使用"),
            SortKey::UseCount => t!("使用次數"),
        }
    }
}

/// Drag-and-drop payload when dragging thumbnails onto folders or tags.
pub struct DragIds(pub Vec<String>);

/// Drag-and-drop payload when dragging an exported/sliced file out to an NLE or Explorer.
pub struct DragFiles(pub Vec<PathBuf>);

/// Drag-and-drop payload when dragging a folder in the sidebar.
pub struct DragFolder(pub String);

/// Drag-and-drop payload when dragging a smart folder in the sidebar.
pub struct DragSmart(pub String);

/// Everything the grid contents depend on; see `refresh_visible`.
#[derive(Clone, PartialEq)]
pub(super) struct ViewKey {
    pub(super) everywhere: bool,
    pub(super) revision: u64,
    pub(super) view: View,
    pub(super) search: String,
    pub(super) tags: Vec<String>,
    pub(super) exts: Vec<String>,
    pub(super) min_rating: u8,
    pub(super) color: Option<[u8; 3]>,
    pub(super) orientation: Option<crate::model::Orientation>,
    pub(super) field_filter: Option<(String, String)>,
    /// The shortcut search matches loosely.
    pub(super) summoned: bool,
    pub(super) sort: SortKey,
    pub(super) sort_desc: bool,
    pub(super) group_by: crate::grouping::GroupBy,
    /// Date groups move at midnight.
    pub(super) today: chrono::NaiveDate,
}

/// Everything the UI wants to change goes through here, so drawing code can
/// stay on `&self` and mutations happen in one place after the frame is laid out.
pub enum Action {
    Click(String, egui::Modifiers),
    /// The Windows right-click menu for these items.
    ShellMenu(Vec<String>),
    /// Show this page of the previewed PDF.
    PdfPage(u32),
    /// Mouse wheel over a PDF page, in points.
    PdfWheel(f32),
    OpenViewer(String),
    /// Preview a video or audio starting at this time, on the subtitles tab.
    /// A subtitle item stands for the video it goes with (a line clicked in
    /// the subtitle file's preview).
    OpenViewerAt(String, f64),
    CloseViewer,
    ViewerStep(i32),
    SelectAll,
    ClearSelection,
    TrashSelected,
    RestoreSelected,
    ConfirmDeleteForever,
    ConfirmEmptyTrash,
    AddToFolder(Vec<String>, String),
    RemoveFromFolder(Vec<String>, String),
    AddTag(Vec<String>, String),
    RemoveTag(Vec<String>, String),
    SetRating(Vec<String>, u8),
    /// (items, field, value); an empty value clears the field.
    SetField(Vec<String>, String, String),
    /// Smart folder for items whose field contains the value (any value when empty).
    FieldSmartFolder(String, String),
    OpenExternal(String),
    ShowInExplorer(String),
    /// File paths of these items, one per line.
    CopyPaths(Vec<String>),
    /// The button on toast `id` was clicked.
    ToastButton(u64),
    /// Undo, if the newest change is still this step.
    UndoStep(u64),
    /// Undo what an AI tool call changed (its undo steps, first..=last seq).
    UndoAi { first: u64, last: u64 },
    /// Allow AI assistants to change the library (and with `files`, use files) until OrangeLink closes.
    GrantMcp { files: bool },
    OpenPath(PathBuf),
    RevealPath(PathBuf),
    /// Edit an item's name in place: in the grid (false) or the inspector (true).
    StartRename(String, bool),
    RenameItem(String, String),
    /// From the item menu: open the preview on the item and run this there, as its
    /// clips panel would.
    Media(String, MediaTask),
    ExportSelected,
    ImportFiles,
    ImportFolder,
    ImportPaths(Vec<PathBuf>),
    SetView(View),
    ToggleTagFilter(String),
    SetColorFilter(Option<[u8; 3]>),
    NewFolder(Option<String>),
    RenameFolder(String),
    ConfirmDeleteFolder(String),
    RenameTag(String),
    ConfirmDeleteTag(String),
    OpenLibraryDialog,
    CreateLibraryDialog,
    OpenLibrary(PathBuf),
    /// Double-click / Enter: preview, or open media files externally (per settings).
    Activate(String),
    StartImport { paths: Vec<PathBuf>, link: bool },
    /// Imports as the 匯入方式 setting says (asking, copying or linking).
    ImportByMode(Vec<PathBuf>),
    /// From the import preview: where the files go and their tags.
    StartImportWith { paths: Vec<PathBuf>, link: bool, folder: Option<String>, tags: Vec<String> },
    RefreshMissing,
    OpenSettings,
    /// The settings window on one category.
    OpenSettingsAt(crate::config::SettingsPage),
    /// FFmpeg through winget, as the download window does.
    InstallFfmpeg,
    /// The shortcuts window (? or F1).
    ShowShortcuts,
    SetThemePreset(ThemePreset),
    SetCustomTheme(String),
    ToggleDarkLight,
    SetUiDensity(UiDensity),
    SetViewMode(crate::config::ViewMode),
    ToggleCardOverlays,
    /// Open the prompt dialog offering the newer GitHub release link.
    ShowUpdatePrompt,
    /// Ctrl+C: selected files to the clipboard.
    CopyFiles,
    /// Ctrl+V: import files or an image from the clipboard.
    Paste,
    /// Open items with a program from settings (index into `external_apps`).
    OpenWith(usize, Vec<String>),
    RelinkItem(String),
    RelinkInFolder,
    WatchFoldersDialog,
    ScanWatchFolders,
    SaveSmartFolder,
    RenameSmartFolder(String),
    DeleteSmartFolder(String),
    SetFolderColor(String, Option<[u8; 3]>),
    ToggleFolder(String),
    MoveFolder(String, Option<String>),
    BatchRename(Vec<String>),
    OpenConvertImages(Vec<String>),
    ExportInventory { ids: Vec<String>, json: bool },
    ToggleSlideshow,
    ToggleSmart(String),
    MoveSmart(String, Option<String>),
    UpdateSmartFilter(String),
    /// Opens the conditions editor of a smart folder.
    EditSmartFilter(String),
    /// Relates these items to each other (undoable).
    LinkItems(Vec<String>),
    UnlinkItems(String, String),
    /// Shows an item: selected in the grid (everything shown if it is filtered
    /// out), or in the preview when one is open.
    GoToItem(String),
    /// Save the current filters as a smart folder inside a group (or as a new group).
    NewSmartIn { parent: Option<String>, group: bool },
    RestoreDefaultSmart,
    NewTagGroup(Option<String>),
    RenameTagGroup(String),
    DeleteTagGroup(String),
    ToggleTagGroup(String),
    SetTagGroup(String, Option<String>),
    ExportPremiereXml,
    /// Export exactly these items (right-click menu).
    ExportPremiereXmlFor(Vec<String>),
    /// Dispatch selected items (or marked clips) through the NLE compatibility layer.
    SendToNle { ids: Vec<String>, clips: Vec<(String, String)> },
    /// Generate & open the bundled Premiere Pro CEP bridge extension folder.
    InstallPremiereCep,
    /// Install the bundled Premiere Pro CEP bridge directly into Adobe's CEP folder & enable PlayerDebugMode.
    AutoInstallPremiereCep,
    /// Open the NLE bridge queue/outbox folder.
    OpenNleBridgeFolder,
    /// Compute dry-run preview for applying `auto_rules` to existing items.
    PreviewAutoRules { selected_only: bool },
    /// Apply `auto_rules` to existing items as one undoable step.
    ApplyAutoRules { selected_only: bool },
    RegenerateThumbnails(Vec<String>),
    VolumeChanged,
    Undo,
    Redo,
    /// Save the frame at `pos` seconds of a video as a new image item.
    CaptureFrame(String, f64),
    /// Show 2 to 4 pictures side by side.
    Compare(Vec<String>),
    /// Remember this item's tags, folders and field values…
    CopyMeta(String),
    /// …and add them to these items.
    PasteMeta(Vec<String>),
    /// Make the frame at `pos` seconds the video's thumbnail.
    FrameAsThumbnail(String, f64),
    BackupsDialog,
    FindSimilar(String),
    FindDuplicates,
    /// Byte-identical files, grouped.
    FindExactDuplicates,
    CheckIntegrity,
    /// In the duplicate results: keep one per group (merging the others into it
    /// or not) and trash the rest; only groups with a selected item, or all.
    ResolveDuplicates { merge: bool, only_selected: bool },
    /// Run the search behind the results again.
    RerunResults,
    OpenYtdlp,
    CancelJob(jobs::JobKind),
    /// Folds or unfolds a sidebar or inspector section.
    ToggleSection(String),
    /// The sidebar's tag ＋: focus the inspector's tag box.
    FocusTagInput,
    ShowJob(jobs::JobKind),
    OpenWhisper(Vec<String>),
    ClearAiHint,
    /// (item, start, end, name): mark a clip on a video/audio item.
    AddClip(String, f64, f64, Option<String>),
    /// Back and forward through the views visited.
    NavBack,
    NavForward,
    /// 整場處理: loudness, candidates and subtitles for each, in the background.
    ProcessStreams(Vec<String>),
    /// Run this action of the extension in this folder on these items.
    RunExtension { dir: PathBuf, action: String, ids: Vec<String> },
    /// Settings → 擴充套件.
    AddExtension(PathBuf),
    TrustExtensionAsk(PathBuf),
    RemoveExtension(PathBuf),
    CheckExtension(PathBuf),
    OpenExtensionUi(PathBuf),
    ReloadExtensions,
    /// Clips around the item's chat and loudness peaks.
    FindCandidates(String),
    /// Clips of an item, with a 復原 toast.
    DeleteClips(String, Vec<String>),
    /// Every candidate clip of an item not kept yet.
    DeleteCandidates(String),
    /// A candidate becomes an ordinary clip.
    KeepClip(String, String),
    /// Choose the live chat record of an item by hand.
    PickChat(String),
    RenameClip(String, String, String),
    /// (item, clip, start, end): new in and out points.
    SetClipRange(String, String, f64, f64),
    /// Several clips, one after another.
    /// Item id, clip ids, and the export preset (index in the settings).
    ExportClips(String, Vec<String>, usize),
    /// Concatenate multiple clips into one video/audio file.
    ExportMergedClips(String, Vec<String>, usize),
    /// Write a clip to its own file with an export preset (and import it,
    /// when the preset says so). Item id, clip id, preset index.
    ExportClip(String, String, usize),
    /// Fast sub-range slice of `[start..end]` to `captures/` + Windows file clipboard (`CF_HDROP`).
    SliceRange { id: String, start: f64, end: f64 },
    /// Re-copy an already-sliced sub-range file to the Windows file clipboard.
    CopySlicedPath(PathBuf),
    PickSubtitle(String),
    /// Export full styled `.ass` subtitles for an item using the active `BurnStyle` preset.
    ExportAssSubtitles(String),
    /// Export live-chat `.live_chat.json` as an ASS chat overlay (`.ass`).
    ExportChatAss(String),
    /// Pin an image (or `.cube` LUT) into an always-on-top floating reference viewport.
    PinReference(String),
    NewField,
    RenameField(String),
    ConfirmDeleteField(String),
}

pub enum Dialog {
    FolderName { parent: Option<String>, rename: Option<String>, name: String },
    TagRename { old: String, name: String },
    Confirm { message: String, on_yes: Confirmed },
    /// `dirs`: how many of `paths` are folders, counted once (not every frame:
    /// a disconnected network drive makes each check slow).
    ImportMode { paths: Vec<PathBuf>, dirs: usize, link: bool, remember: bool },
    /// A large drop: counts, and where the files go, before importing.
    ImportPreview { paths: Vec<PathBuf>, link: bool, folder: Option<String>, tags: String, scan: Arc<std::sync::Mutex<crate::importer::ImportScan>> },
    Backups(Vec<(PathBuf, usize)>),
    Unreadable,
    SmartFolderName { rename: Option<String>, name: String, parent: Option<String>, group: bool },
    TagGroupName { rename: Option<String>, name: String, tag: Option<String> },
    BatchRename { ids: Vec<String>, pattern: String, start: usize, find: String, replace: String },
    ConvertImages { ids: Vec<String>, format: file_jobs::ImageExportFormat, quality: u8, max_edge: u32 },
    /// `tags` holds the tag text being typed per watch folder.
    /// `missing`: watch folders not found when the dialog opened, checked then
    /// rather than every frame (an offline network drive stalls each check).
    WatchFolders { link: bool, tags: std::collections::HashMap<PathBuf, String>, missing: std::collections::HashSet<PathBuf> },
    FieldName { rename: Option<String>, name: String },
    /// What 「檢查資源庫」 found; fixes take their part out.
    Integrity(crate::library::Integrity),
    /// A newer release was found on GitHub; asks whether to open the download page.
    UpdatePrompt { tag: String },
}

/// Thumbnail textures and the bookkeeping around loading them.
#[derive(Default)]
pub struct ThumbCache {
    pub(super) tex: HashMap<String, Thumb>,
    pub(super) pending: HashSet<String>,
    /// When thumbnails started waiting, so a short wait is not shown as a job.
    pub(super) busy_since: Option<f64>,
    /// Items whose thumbnail could not be made; not asked for again.
    pub failed: HashSet<String>,
    /// Asked for while drawing (`&self`), loaded after the frame.
    pub(super) wants: RefCell<Vec<String>>,
}

/// The messages in the corner.
#[derive(Default)]
pub struct Toasts {
    pub(super) list: Vec<Toast>,
    pub(super) seq: u64,
    /// The pointer is over a toast: their countdown waits.
    pub hovered: Cell<bool>,
    pub(super) clock: f64,
}

/// What files being imported are to be tied to.
#[derive(Default)]
pub(super) struct ImportLinks {
    /// Files that came from the web, by `importer::path_key`.
    pub(super) web_sources: HashMap<String, WebSource>,
    /// Files about to be imported (by source key) and what to relate them to,
    pub(super) link_to: HashMap<String, LinkTo>,
    /// and the items imported so far per group.
    pub(super) groups: HashMap<String, Vec<String>>,
    /// Clip exports under way: the file being written and the item it is cut from.
    pub(super) clips: HashMap<PathBuf, String>,
}

/// The preview's clip list and timeline handles.
#[derive(Default)]
pub struct ClipUi {
    /// Clips selected in the list.
    pub sel: HashSet<String>,
    /// A clip end being dragged on the timeline: (clip, is the out point, time).
    pub drag: Option<(String, bool, f64)>,
    /// The clip a Shift+click counts from.
    pub anchor: Option<String>,
    /// A clip's name being edited in the list.
    pub renaming: Option<InlineEdit>,
    /// Start timestamp when dragging a sub-range directly across an audio waveform.
    pub wave_drag_anchor: Option<f64>,
    /// Most recently sliced `(item_id, start, end, file_path)` ready for clipboard paste or OLE drag-out.
    pub last_slice: Option<(String, f64, f64, PathBuf)>,
}

/// The background searches behind "find similar" and "find exact duplicates".
#[derive(Default)]
pub(super) struct DupSearch {
    pub(super) similar_rx: Option<Receiver<SimilarFound>>,
    /// Confirming large files by their contents.
    pub(super) exact_rx: Option<Receiver<Vec<Vec<String>>>>,
    /// Stops the search under way.
    pub(super) cancel: Arc<AtomicBool>,
}

/// Marked clips being encoded: the one in FFmpeg, and the ones waiting
/// An item's organising, copied to give to others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MetaCopy {
    pub tags: Vec<String>,
    pub folders: Vec<String>,
    pub fields: std::collections::BTreeMap<String, String>,
}

impl MetaCopy {
    pub fn of(it: &Item) -> Self {
        Self { tags: it.tags.clone(), folders: it.folders.clone(), fields: it.fields.clone() }
    }

    pub(super) fn adds_to(&self, it: &Item, folders: &[String]) -> bool {
        self.tags.iter().any(|t| !it.tags.contains(t)) || folders.iter().any(|f| !it.folders.contains(f)) || self.fields.iter().any(|(k, v)| it.fields.get(k) != Some(v))
    }

    pub(super) fn apply(&self, it: &mut Item, folders: &[String]) {
        for t in &self.tags {
            if !it.tags.contains(t) {
                it.tags.push(t.clone());
            }
        }
        for f in folders {
            if !it.folders.contains(f) {
                it.folders.push(f.clone());
            }
        }
        for (k, v) in &self.fields {
            it.fields.insert(k.clone(), v.clone());
        }
    }
}

/// (item, clip, preset).
#[derive(Default)]
pub(super) struct ClipExports {
    pub(super) rx: Option<Receiver<ClipExported>>,
    /// Stops the clip being written (FFmpeg is ended, the partial file removed).
    pub(super) cancel: Arc<AtomicBool>,
    /// How far the clip being written is, 0..=1 as `f32` bits.
    pub(super) progress: Arc<std::sync::atomic::AtomicU32>,
    pub(super) queue: std::collections::VecDeque<(String, String, crate::config::ExportPreset, Option<usize>)>,
    /// The clip being written: item, clip and preset name, for its export record.
    pub(super) current: Option<(String, String, String)>,
}

pub enum Confirmed {
    DeleteForever(Vec<String>),
    EmptyTrash,
    DeleteFolder(String),
    DeleteTag(String),
    DeleteField(String),
    /// Open another library although the current one has changes that could not be saved.
    SwitchLibrary(PathBuf),
    /// Close although changes could not be saved (no update is installed then).
    CloseUnsaved,
    /// An import an AI assistant asked for (MCP `import_files`).
    AiImport { paths: Vec<PathBuf>, link: bool },
    /// Undo an AI change and the changes made after it.
    UndoAi { first: u64, last: u64 },
    /// Create a library where the command line named one, then import the rest.
    CreateLibrary(PathBuf, Vec<PathBuf>),
    /// Trust the extension in this folder with the manifest of this hash.
    TrustExtension(PathBuf, String),
}

/// What the command line (`orangelink [library] [files or folders...]`) asks for.
#[derive(Debug, PartialEq)]
pub(super) enum Launch {
    /// No arguments: the last library.
    Last,
    /// A library, and what to import into it.
    Open(PathBuf, Vec<PathBuf>),
    /// Files or folders that aren't a library (the first one too): imported into
    /// the last library. A library is never made inside someone's media folder.
    Import(Vec<PathBuf>),
    /// A path that doesn't exist yet, or an empty folder: a new library there,
    /// after the user says yes (a typo shouldn't make folders).
    AskCreate(PathBuf, Vec<PathBuf>),
}

impl Launch {
    pub(super) fn from_args(args: Vec<PathBuf>) -> Self {
        let mut args = args.into_iter();
        let Some(first) = args.next() else { return Self::Last };
        let rest: Vec<PathBuf> = args.collect();
        let empty_dir = first.is_dir() && std::fs::read_dir(&first).is_ok_and(|mut d| d.next().is_none());
        if Library::is_library(&first) {
            Self::Open(first, rest)
        } else if !first.exists() || empty_dir {
            Self::AskCreate(first, rest)
        } else {
            Self::Import(std::iter::once(first).chain(rest).collect())
        }
    }
}

/// Playing preview of the hovered item: GIF frames or a small player.
pub struct HoverPreview {
    pub id: String,
    pub frames: Vec<(egui::TextureHandle, f32)>,
    pub start: f64,
    pub player: Option<crate::player::Player>,
    pub(super) gif_rx: Option<Receiver<Vec<(egui::ColorImage, f32)>>>,
}

/// Subtitles of the item open in the viewer.
pub struct Subtitles {
    pub id: String,
    pub path: Option<PathBuf>,
    pub cues: Vec<crate::media::Cue>,
    pub search: String,
    /// Cue shown last frame, to scroll the list along with playback.
    pub last_cue: Option<usize>,
    /// Cue to mark until playback reaches it, e.g. the line a search found.
    pub focus: Option<usize>,
    /// The list still has to scroll to `focus`; it does so once, then scrolls freely.
    pub scroll_to_focus: bool,
    /// The lines matching `search`, and the search they were found for.
    pub matches: Option<(String, std::rc::Rc<Vec<usize>>)>,
    /// Which of the matching lines ‹ › and Enter are on.
    pub hit: usize,
    /// Proofreading: the lines picked, the text being edited, 復原.
    pub edit: subtitle_edit::SubEdit,
}

impl Subtitles {
    /// The lines (indexes into `cues`) that contain the search, none for an
    /// empty search; looked for again only when the search changes, not every frame.
    pub fn matching(&mut self) -> std::rc::Rc<Vec<usize>> {
        if let Some((q, found)) = &self.matches {
            if *q == self.search {
                return found.clone();
            }
        }
        let q = self.search.trim().to_lowercase();
        let found: Vec<usize> = if q.is_empty() {
            Vec::new()
        } else {
            self.cues.iter().enumerate().filter(|(_, c)| c.text.to_lowercase().contains(&q)).map(|(i, _)| i).collect()
        };
        let found = std::rc::Rc::new(found);
        self.matches = Some((self.search.clone(), found.clone()));
        found
    }

    /// Goes `by` matching lines on from the current one (0: back to the
    /// first, after a new search), round the ends; marks it and scrolls there.
    pub fn step_hit(&mut self, by: i64) -> Option<usize> {
        let hits = self.matching();
        if hits.is_empty() {
            return None;
        }
        self.hit = if by == 0 { 0 } else { (self.hit as i64 + by).rem_euclid(hits.len() as i64) as usize };
        let line = hits[self.hit.min(hits.len() - 1)];
        self.focus_on(Some(line));
        Some(line)
    }

    /// Marks `i` and scrolls the list to it once.
    pub fn focus_on(&mut self, i: Option<usize>) {
        self.focus = i;
        self.scroll_to_focus = i.is_some();
    }

    /// Where the list scrolls this frame: the focused line once, otherwise the
    /// playing line when following playback.
    pub fn scroll_target(&mut self, follow: Option<usize>) -> Option<usize> {
        if std::mem::take(&mut self.scroll_to_focus) {
            return self.focus.or(follow);
        }
        follow
    }

    /// The first cue with the most words of `search` in it (`欄位:值` words are skipped).
    pub fn find(&self, search: &str) -> Option<usize> {
        let words = filter::search_words(search);
        let score = |c: &crate::media::Cue| {
            let text = c.text.to_lowercase();
            words.iter().filter(|w| text.contains(w.as_str())).count()
        };
        let best = self.cues.iter().map(score).max().filter(|n| *n > 0)?;
        self.cues.iter().position(|c| score(c) == best)
    }

    /// Index of the cue on screen at `pos`.
    pub fn at(&self, pos: f64) -> Option<usize> {
        let i = self.cues.partition_point(|c| c.start <= pos);
        (i > 0 && pos < self.cues[i - 1].end).then(|| i - 1)
    }
}

/// What the item menu's 影音 submenu can start in the preview.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaTask {
    Loudness,
    Candidates,
    /// Just show the item's clips.
    Open,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ViewerTab {
    Clips,
    Subtitles,
    /// Highlight detection (chat activity, loudness analysis, auto-candidates).
    Highlights,
}

/// A message in the bottom right corner, maybe with a button.
pub struct Toast {
    pub id: u64,
    pub msg: String,
    pub until: f64,
    /// Drawn with a red border, and stays twice as long.
    pub error: bool,
    /// The button's label and what it does.
    pub action: Option<(String, Action)>,
}

/// A message that reports something going wrong. The words are translated to
/// what the messages of each language use ("fail", "could not", "できません"…).
pub fn looks_like_error(msg: &str) -> bool {
    let first = msg.lines().next().unwrap_or_default().to_lowercase();
    [t!("失敗"), t!("錯誤"), t!("無法"), t!("找不到")].iter().any(|w| first.contains(&w.to_lowercase()))
}

/// Seconds a toast stays, doubled for errors and toasts with a button.
pub(super) const TOAST_SECS: f64 = 4.0;
/// Toasts shown at once; older ones go first.
pub(super) const TOAST_MAX: usize = 4;

pub struct Viewer {
    pub id: String,
    /// Multiplier on top of "fit to window".
    pub zoom: f32,
    pub pan: egui::Vec2,
    /// Quarter-turns clockwise (0..4), view-only (does not touch the file).
    pub rotate_cw: u8,
    /// Horizontal flip, view-only.
    pub flip_h: bool,
    /// Draw a checkerboard behind transparent images.
    pub checkerboard: bool,
    /// Optional library item ID of a `.cube` LUT applied non-destructively in the viewer.
    pub preview_lut: Option<String>,
}

impl Viewer {
    pub fn new(id: String) -> Self {
        Self { id, zoom: 1.0, pan: egui::Vec2::ZERO, rotate_cw: 0, flip_h: false, checkerboard: false, preview_lut: None }
    }
}

pub(super) struct Thumb {
    pub(super) tex: egui::TextureHandle,
    /// Its RGBA size, counted against `THUMB_BYTES`.
    pub(super) bytes: usize,
    pub(super) last_used: Cell<u64>,
}

/// Thumbnail pixels kept in memory, as RGBA bytes (each also has a copy on the GPU).
/// A screen of the largest tiles is about 100 of them, 50 MB, so this keeps several.
pub(super) const THUMB_BYTES: usize = 256 << 20;
/// Seconds an item must stay selected in the preview before it is loaded.
pub(super) const VIEWER_SETTLE: f64 = 0.035;

/// A finished clip export: the written file, whether to import it, and the
/// encoder used; or FFmpeg's error.
pub(super) type ClipExported = Result<(PathBuf, bool, &'static str, &'static str), String>;

/// Similarity results: the view's label, the item compared to (if one), and
/// the groups found.
pub(super) type SimilarFound = (String, Option<String>, Vec<Vec<String>>);
/// A library opened on a background thread, with its lock when one could be made.
pub(super) type LibOpened = anyhow::Result<(Library, Option<LibraryLock>)>;

/// Seconds of no edits before the smart folder counts are redone.
pub(super) const SMART_COUNT_DELAY: f64 = 0.3;
