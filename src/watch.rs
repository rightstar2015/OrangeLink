//! Watch folders through file system events: a new file is handed over for import once
//! it has stopped changing, so half-copied or still-downloading files are left alone.
//! The periodic rescan in the app stays as a fallback for missed events.

use crate::model::{MediaKind, WatchFolder};
use eframe::egui;
use notify::{EventKind, RecursiveMode, Watcher as _};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

/// Known non-executable creator document/subtitle/LUT formats permitted in strict whitelist mode
/// alongside all image, video, audio, and font formats.
const WHITELIST_OTHER_EXTS: &[&str] = &[
    "pdf", "svg", "psd", "ai", "eps", "srt", "vtt", "ass", "ssa", "lrc", "txt", "md", "cube", "3dl",
];

fn lexical_clean(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn norm_lower(p: &Path) -> String {
    let cleaned = lexical_clean(p);
    let resolved = crate::path_norm::dunce_abs(&cleaned).unwrap_or_else(|_| {
        // Resolve the parent when the leaf file does not exist yet so 8.3 short
        // path components (e.g. `RUNNER~1` on Windows CI) match the canonical root.
        match (cleaned.parent(), cleaned.file_name()) {
            (Some(parent), Some(name)) => crate::path_norm::dunce_abs(parent)
                .map(|abs_parent| abs_parent.join(name))
                .unwrap_or(cleaned),
            _ => cleaned,
        }
    });
    let raw = resolved.to_string_lossy();
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    stripped.trim_end_matches(['\\', '/']).to_lowercase()
}

/// Normalized case-insensitive containment check (resolves `..`, `\\?\`, and 8.3 short paths).
pub fn path_is_within(child: &Path, root: &Path) -> bool {
    let c = norm_lower(child);
    let r = norm_lower(root);
    c == r || c.starts_with(&format!("{r}\\")) || c.starts_with(&format!("{r}/"))
}

/// Validates that `candidate` is safe to register and monitor as a watch folder.
/// Blocks drive roots, OS system directories (via environment variables + standard paths),
/// user home root, AppData, and any ancestor/descendant overlap with `library_root`.
pub fn validate_watch_folder(candidate: &Path, library_root: &Path) -> Result<PathBuf, String> {
    let abs = crate::path_norm::dunce_abs(candidate).map_err(|_| t!("找不到指定的資料夾").to_string())?;
    if !abs.is_dir() {
        return Err(t!("找不到指定的資料夾").to_string());
    }
    // Drive root (e.g. C:\) or UNC root: has no parent.
    if abs.parent().is_none() {
        return Err(t!("為了安全起見，不能監看整個磁碟根目錄").to_string());
    }
    let norm = norm_lower(&abs);
    let lib_norm = norm_lower(library_root);

    let same_or_inside = |a: &str, b: &str| !b.is_empty() && (a == b || a.starts_with(&format!("{b}\\")) || a.starts_with(&format!("{b}/")));
    if same_or_inside(&norm, &lib_norm) || same_or_inside(&lib_norm, &norm) {
        return Err(t!("不能監看資源庫本身或其上層／子資料夾，以免造成無限重複匯入").to_string());
    }

    // Block OS system directories across non-C: installs as well as standard fallbacks.
    let mut blocked_trees = vec![
        PathBuf::from(r"C:\Windows"),
        PathBuf::from(r"C:\Program Files"),
        PathBuf::from(r"C:\Program Files (x86)"),
        PathBuf::from(r"C:\ProgramData"),
    ];
    for key in ["SystemRoot", "windir", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "ProgramData"] {
        if let Ok(val) = std::env::var(key) {
            if !val.trim().is_empty() {
                blocked_trees.push(PathBuf::from(val));
            }
        }
    }
    for sys in &blocked_trees {
        let s = norm_lower(sys);
        if same_or_inside(&norm, &s) {
            return Err(t!("為了安全起見，不能監看系統資料夾").to_string());
        }
    }

    // Block exact user profile root and AppData roots (subfolders like Downloads/Videos are allowed).
    for env_key in ["USERPROFILE", "HOME"] {
        if let Ok(home) = std::env::var(env_key) {
            if norm == norm_lower(Path::new(&home)) {
                return Err(t!("不能監看整個使用者家目錄，請改選裡面的特定子資料夾（例如下載或影片）").to_string());
            }
        }
    }
    for env_key in ["APPDATA", "LOCALAPPDATA"] {
        if let Ok(appd) = std::env::var(env_key) {
            let a = norm_lower(Path::new(&appd));
            if norm == a {
                return Err(t!("為了安全起見，不能監看整個系統設定資料夾（AppData）").to_string());
            }
            let self_dir = norm_lower(&Path::new(&appd).join("OrangeLink"));
            if same_or_inside(&norm, &self_dir) {
                return Err(t!("不能監看 OrangeLink 自身的設定資料夾").to_string());
            }
        }
    }

    Ok(abs)
}

/// Whether `path` has a recognized media, font, subtitle, document, or LUT extension.
pub fn is_known_creator_asset(path: &Path) -> bool {
    if crate::media::kind_of(path) != MediaKind::Other {
        return true;
    }
    let ext = crate::media::ext_of(path);
    crate::font_sample::is_any_font_ext(&ext) || WHITELIST_OTHER_EXTS.contains(&ext.as_str())
}

/// Returns true when `path` is safe to auto-import from `watch_root`:
/// not junk, not a dangerous executable/script/disk-image extension, optionally
/// restricted to known creator formats (`whitelist_only`), and stays inside `watch_root`.
pub fn is_safe_watch_file_mode(path: &Path, watch_root: &Path, whitelist_only: bool) -> bool {
    if crate::media::is_junk(path) {
        return false;
    }
    let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    if crate::webclip::is_dangerous_executable_name(&name) {
        return false;
    }
    if whitelist_only && !is_known_creator_asset(path) {
        return false;
    }
    path_is_within(path, watch_root)
}

#[cfg(test)]
pub fn is_safe_watch_file(path: &Path, watch_root: &Path) -> bool {
    is_safe_watch_file_mode(path, watch_root, false)
}

/// How long a path must stay unchanged before it is imported.
const QUIET: Duration = Duration::from_secs(2);
/// How often the files waiting to settle are checked.
const TICK: Duration = Duration::from_millis(500);

pub struct Watcher {
    _watcher: notify::RecommendedWatcher,
    pub folders: Vec<WatchFolder>,
    pub whitelist_only: bool,
    /// Settled paths, with whether their watch folder links instead of copying.
    pub rx: Receiver<(PathBuf, bool)>,
}

impl Watcher {
    /// Watches the folders that exist; None when the system refuses every one of them.
    pub fn start(folders: Vec<WatchFolder>, whitelist_only: bool, ctx: egui::Context) -> Option<Self> {
        let (event_tx, event_rx) = channel::<PathBuf>();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res {
                if matches!(ev.kind, EventKind::Create(_) | EventKind::Modify(_)) {
                    for p in ev.paths {
                        let _ = event_tx.send(p);
                    }
                }
            }
        })
        .ok()?;
        let watched = folders.iter().filter(|w| watcher.watch(&w.path, RecursiveMode::Recursive).is_ok()).count();
        if watched == 0 {
            return None;
        }
        let (tx, rx) = channel();
        let roots = folders.clone();
        // Ends when the watcher is dropped, which drops the event sender.
        thread::spawn(move || settle(&event_rx, &roots, whitelist_only, &tx, &ctx));
        Some(Self { _watcher: watcher, folders, whitelist_only, rx })
    }
}

/// Hands each path from `events` to `tx` once it has stayed unchanged for QUIET,
/// with whether its watch folder (in `roots`) links. Ends when `events` closes.
fn settle(
    events: &Receiver<PathBuf>,
    roots: &[WatchFolder],
    whitelist_only: bool,
    tx: &Sender<(PathBuf, bool)>,
    ctx: &egui::Context,
) {
    // path -> (last change seen, size at that time)
    let mut pending: HashMap<PathBuf, (Instant, Option<u64>)> = HashMap::new();
    let mut next_check = Instant::now() + TICK;
    loop {
        match events.recv_timeout(next_check.saturating_duration_since(Instant::now())) {
            Ok(p) => {
                if !crate::media::is_junk(&p) {
                    pending.insert(p, (Instant::now(), None));
                }
                if Instant::now() < next_check {
                    continue;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        next_check = Instant::now() + TICK;
        let mut ready = Vec::new();
        pending.retain(|p, (since, size)| {
            if since.elapsed() < QUIET {
                return true;
            }
            let Ok(meta) = std::fs::metadata(p) else { return false }; // gone again
            let now = (!meta.is_dir()).then_some(meta.len());
            if meta.is_dir() || (*size == now && std::fs::File::open(p).is_ok()) {
                ready.push(p.clone());
                return false;
            }
            (*since, *size) = (Instant::now(), now);
            true
        });
        for p in ready {
            let matched = roots
                .iter()
                .filter(|w| path_is_within(&p, &w.path))
                .max_by_key(|w| norm_lower(&w.path).len());
            if let Some(w) = matched {
                if !is_safe_watch_file_mode(&p, &w.path, whitelist_only) {
                    crate::log::info("watch", format!("安全檢查略過檔案：{}", p.display()));
                    continue;
                }
                if tx.send((p, w.link)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_file_is_handed_over_once_it_stops_growing() {
        let dir = std::env::temp_dir().join(format!("orangelink-watch-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let w = Watcher::start(
            vec![WatchFolder { path: dir.clone(), link: true, folder: None, tags: Vec::new() }],
            false,
            egui::Context::default(),
        )
        .unwrap();
        let start = Instant::now();
        let file = dir.join("new.png");
        let mut f = std::fs::File::create(&file).unwrap();
        for _ in 0..6 {
            f.write_all(&[0u8; 1000]).unwrap();
            f.flush().unwrap();
            thread::sleep(Duration::from_millis(400));
        }
        assert!(w.rx.try_recv().is_err(), "not while it is still growing");
        drop(f);
        std::fs::write(dir.join("download.crdownload"), b"x").unwrap();
        let (path, link) = w.rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(start.elapsed() >= QUIET);
        assert_eq!((path.file_name().unwrap().to_str().unwrap(), link), ("new.png", true));
        assert!(w.rx.recv_timeout(Duration::from_secs(4)).is_err(), "once, and no partial downloads");
        drop(w);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_recording_being_written_does_not_hold_back_other_files() {
        let dir = std::env::temp_dir().join(format!("orangelink-watch-rec-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (recording, cover) = (dir.join("recording.mkv"), dir.join("cover.png"));
        std::fs::write(&recording, b"mkv").unwrap();
        std::fs::write(&cover, b"png").unwrap();
        let (events, event_rx) = channel();
        let (tx, rx) = channel();
        let roots = vec![WatchFolder { path: dir.clone(), link: false, folder: None, tags: Vec::new() }];
        let settler = thread::spawn(move || settle(&event_rx, &roots, false, &tx, &egui::Context::default()));
        events.send(cover.clone()).unwrap();
        let start = Instant::now();
        let got = loop {
            events.send(recording.clone()).unwrap();
            if let Ok(got) = rx.recv_timeout(Duration::from_millis(100)) {
                break Some(got);
            }
            if start.elapsed() > Duration::from_secs(8) {
                break None;
            }
        };
        assert_eq!(got, Some((cover, false)), "the finished file arrives while the recording goes on");
        drop(events);
        settler.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_drive_root_system_dirs_and_library_overlap() {
        let base = std::env::temp_dir().join(format!("orangelink-watch-sec-{}", crate::model::new_id()));
        let lib = base.join("library");
        let lib_sub = lib.join("images");
        let safe = base.join("inbox");
        std::fs::create_dir_all(&lib_sub).unwrap();
        std::fs::create_dir_all(&safe).unwrap();

        assert!(validate_watch_folder(&lib, &lib).is_err(), "library root itself must be blocked");
        assert!(validate_watch_folder(&lib_sub, &lib).is_err(), "subfolder inside library must be blocked");
        assert!(validate_watch_folder(&base, &lib).is_err(), "ancestor of library must be blocked");
        assert!(validate_watch_folder(Path::new(r"C:\"), &lib).is_err(), "drive root must be blocked");
        assert!(validate_watch_folder(Path::new(r"C:\Windows"), &lib).is_err(), "Windows dir must be blocked");
        if let Ok(pf) = std::env::var("ProgramFiles") {
            let p = Path::new(&pf);
            if p.is_dir() {
                assert!(validate_watch_folder(p, &lib).is_err(), "ProgramFiles env dir must be blocked");
            }
        }
        assert!(validate_watch_folder(&safe, &lib).is_ok(), "sibling inbox folder should be allowed");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn rejects_dangerous_executables_and_supports_creator_whitelist_mode() {
        let dir = std::env::temp_dir().join(format!("orangelink-watch-ext-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        for bad in [
            "malware.exe",
            "run.bat",
            "script.ps1",
            "setup.msi",
            "link.lnk",
            "disk.iso",
            "drop.vbs",
            "click.appref-ms",
            "cfg.settingcontent-ms",
            "archive.cab",
            ".exe",
        ] {
            assert!(!is_safe_watch_file(&dir.join(bad), &dir), "{bad} must be rejected");
        }
        for ok in ["clip.mp4", "cover.png", "bgm.mp3", "font.ttf", "grade.cube", "sub.srt"] {
            assert!(is_safe_watch_file_mode(&dir.join(ok), &dir, true), "{ok} should pass whitelist");
        }
        // Arbitrary unknown binary extension passes blacklist mode, rejected in strict whitelist mode.
        assert!(is_safe_watch_file_mode(&dir.join("data.bin"), &dir, false));
        assert!(!is_safe_watch_file_mode(&dir.join("data.bin"), &dir, true));
        assert!(!is_safe_watch_file(&dir.join("..").join("escape.png"), &dir), "traversal outside root must be rejected");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
