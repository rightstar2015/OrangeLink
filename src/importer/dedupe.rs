//! Duplicate detection index, lock-free partial-hash claiming, and reserved item file names.

use crate::{
    library::{META_FILE, THUMB_FILE},
    lock,
};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Mutex,
};

/// What is already there, for duplicate detection on import: content hashes and
/// linked source keys, and for a large file's partial hash the files it was taken
/// from, since that hash alone doesn't prove two large files are the same.
#[derive(Clone, Debug, Default)]
pub struct Known {
    pub keys: HashSet<String>,
    pub files: HashMap<String, Vec<PathBuf>>,
}

impl From<HashSet<String>> for Known {
    fn from(keys: HashSet<String>) -> Self {
        Self { keys, files: HashMap::new() }
    }
}

impl Known {
    /// A file with exactly these bytes is known. A partial hash is confirmed by
    /// comparing contents; with nothing to compare against, the hash is trusted.
    pub fn has_copy(&self, hash: &str, path: &Path) -> bool {
        if !self.keys.contains(hash) {
            return false;
        }
        if !crate::imaging::is_partial_hash(hash) {
            return true;
        }
        match self.files.get(hash) {
            Some(files) if !files.is_empty() => files.iter().any(|f| crate::imaging::same_contents(f, path).unwrap_or(false)),
            _ => true,
        }
    }

    pub(super) fn add(&mut self, hash: &str, key: &str, path: &Path) {
        if crate::imaging::is_partial_hash(hash) {
            self.files.entry(hash.to_string()).or_default().push(path.to_path_buf());
        }
        self.keys.insert(hash.to_string());
        self.keys.insert(key.to_string());
    }

    /// Undoes `add` for a file that failed to import.
    pub(super) fn forget(&mut self, hash: &str, key: &str, path: &Path) {
        self.keys.remove(key);
        if let Some(files) = self.files.get_mut(hash) {
            files.retain(|f| f != path);
            if !files.is_empty() {
                return; // another file still has this hash
            }
            self.files.remove(hash);
        }
        self.keys.remove(hash);
    }
}

/// Claims `(hash, key, abs)` in `seen` if no duplicate exists yet.
///
/// Large files share a partial hash, and comparing their bytes can take
/// minutes: that happens outside the lock, a few new candidates at a time,
/// and the file is added under the lock once no candidate is left unchecked.
pub(super) fn claim_if_unique(seen: &Mutex<Known>, hash: &str, key: &str, abs: &Path, path: &Path) -> bool {
    let mut checked = 0;
    loop {
        let todo: Vec<PathBuf> = {
            let mut s = lock(seen);
            if !s.keys.contains(hash) {
                s.add(hash, key, abs);
                return true;
            }
            if !crate::imaging::is_partial_hash(hash) {
                return false;
            }
            // Known from the library only, without a path to compare: as before, a copy.
            let files = s.files.get(hash).map(Vec::as_slice).unwrap_or_default();
            if files.is_empty() {
                return false;
            }
            if files.len() <= checked {
                s.add(hash, key, abs);
                return true;
            }
            files[checked..].to_vec()
        };
        if todo.iter().any(|f| crate::imaging::same_contents(f, path).unwrap_or(false)) {
            return false;
        }
        checked += todo.len();
    }
}

/// Names the library uses in an item's folder: metadata.json and what is written
/// beside it (metadata.json.tmp, .broken copies), and the thumbnail.
pub(super) fn is_reserved_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [META_FILE, THUMB_FILE].iter().any(|own| {
        // The file itself or a temp/backup next to it ("metadata.json.tmp"),
        // but not another name that merely starts the same ("metadata.jsonl").
        lower.strip_prefix(own).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_names_match_library_files_and_sidecars_only() {
        assert!(is_reserved_name("metadata.json"));
        assert!(is_reserved_name("METADATA.JSON.tmp"));
        assert!(is_reserved_name("_thumbnail.png.broken"));
        assert!(!is_reserved_name("metadata.jsonl"));
        assert!(!is_reserved_name("my_thumbnail.png"));
    }

    #[test]
    fn known_forget_keeps_partial_hash_until_last_file_is_removed() {
        let partial = "p:1024:deadbeef";
        assert!(crate::imaging::is_partial_hash(partial));
        let mut known = Known::default();
        let a = PathBuf::from(r"C:\a.bin");
        let b = PathBuf::from(r"C:\b.bin");
        known.add(partial, "src:a", &a);
        known.add(partial, "src:b", &b);

        known.forget(partial, "src:a", &a);
        assert!(known.keys.contains(partial), "second file still owns this partial hash");
        assert!(!known.keys.contains("src:a"));
        assert!(known.keys.contains("src:b"));

        known.forget(partial, "src:b", &b);
        assert!(!known.keys.contains(partial), "removed once no file references it");
        assert!(!known.files.contains_key(partial));
    }
}
