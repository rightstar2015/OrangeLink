use super::Config;
use std::path::{Path, PathBuf};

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

/// Directory storing user-imported / custom JSON theme files (`%APPDATA%\OrangeLink\themes`).
pub fn themes_dir() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("OrangeLink").join("themes"))
}

pub(super) const CONFIG_VERSION: u32 = 4;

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
    pub(super) fn load_from(path: &Path) -> (Self, Option<String>) {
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

    pub(super) fn loaded(mut config: Self) -> Self {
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
    pub(super) fn save_to(&mut self, path: &Path) -> anyhow::Result<bool> {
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
}
