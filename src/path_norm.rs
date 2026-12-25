//! Windows-aware path normalization, source identity keys, and safe file naming.

use anyhow::Result;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Key used to recognise an already-linked original.
pub fn source_key(path: &Path) -> String {
    format!("src:{}", path.to_string_lossy().to_lowercase())
}

/// `source_key` for a file not imported yet, matching the key of its imported item.
pub fn path_key(path: &Path) -> Option<String> {
    dunce_abs(path).ok().map(|abs| source_key(&abs))
}

/// Absolute path without the `\\?\` prefix that `canonicalize` adds on Windows
/// (other apps such as Premiere don't understand it), when the path means the
/// same without it.
pub(crate) fn dunce_abs(path: &Path) -> Result<PathBuf> {
    let abs = fs::canonicalize(path)?;
    Ok(match strip_verbatim(&abs.to_string_lossy()) {
        Some(plain) => PathBuf::from(plain),
        None => abs,
    })
}

/// `\\?\C:\…` or `\\?\UNC\server\…` as an ordinary path, or None when the
/// ordinary spelling would name something else or nothing: a volume GUID path, a
/// name Windows trims (ending in a dot or space), a device name such as `CON`,
/// or a path too long without the prefix.
fn strip_verbatim(s: &str) -> Option<String> {
    let rest = s.strip_prefix(r"\\?\")?;
    let plain = match rest.strip_prefix(r"UNC\") {
        Some(unc) => format!(r"\\{unc}"),
        None => {
            let b = rest.as_bytes();
            if !(b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\') {
                return None;
            }
            rest.to_string()
        }
    };
    let parts = plain.trim_start_matches('\\').split('\\').skip(1);
    let ok = |p: &str| {
        let device = p.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
        let reserved = matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (device.len() == 4 && (device.starts_with("COM") || device.starts_with("LPT")) && device.as_bytes()[3].is_ascii_digit());
        !p.ends_with(['.', ' ']) && !reserved
    };
    (plain.chars().count() < 260 && parts.into_iter().all(|p| p.is_empty() || ok(p))).then_some(plain)
}

pub(crate) fn sanitize_file_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c })
        .collect();
    // Windows drops trailing dots and spaces, so "a ." would become "a ".
    let s = s.trim().trim_end_matches(['.', ' ']).to_string();
    if s.is_empty() { "image".into() } else { s }
}

/// `a.png` -> `a (2).png` -> `a (3).png` ... until the path is free.
pub(crate) fn unique_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_verbatim_prefix_goes_only_where_the_path_means_the_same_without_it() {
        assert_eq!(strip_verbatim(r"\\?\C:\Users\me\a.png").as_deref(), Some(r"C:\Users\me\a.png"));
        assert_eq!(strip_verbatim(r"\\?\C:\").as_deref(), Some(r"C:\"));
        assert_eq!(strip_verbatim(r"\\?\UNC\nas\share\v.mp4").as_deref(), Some(r"\\nas\share\v.mp4"));
        assert_eq!(strip_verbatim(r"C:\plain"), None, "no prefix");
        for kept in [
            r"\\?\Volume{0c1e2b3a-0000-0000-0000-100000000000}\clips",
            r"\\?\C:\clips\trailing.",
            r"\\?\C:\clips\trailing \a.png",
            r"\\?\C:\clips\CON",
            r"\\?\C:\clips\aux.txt",
            r"\\?\C:\clips\com1 .png",
            r"\\?\C:\clips\lpt9",
            r"\\?\UNC\nas\share\nul",
        ] {
            assert_eq!(strip_verbatim(kept), None, "{kept}");
        }
        let long = format!(r"\\?\C:\{}", "a\\".repeat(140));
        assert_eq!(strip_verbatim(&long), None, "too long without the prefix");
    }

    #[test]
    fn dunce_abs_resolves_parent_segments_and_verbatim_prefix() {
        let root = std::env::temp_dir().join(format!("orangelink-test-{}", crate::model::new_id()));
        let nested = root.join("sub").join("deep");
        fs::create_dir_all(&nested).unwrap();
        let file = root.join("sample.png");
        fs::write(&file, b"ok").unwrap();

        let with_dots = nested.join("..").join("..").join("sample.png");
        let resolved = dunce_abs(&with_dots).unwrap();
        let expected = dunce_abs(&file).unwrap();
        assert_eq!(resolved, expected);
        assert!(!resolved.to_string_lossy().starts_with(r"\\?\"), "ordinary path drops verbatim prefix");

        if cfg!(windows) {
            let verbatim = PathBuf::from(format!(r"\\?\{}", expected.to_string_lossy()));
            assert_eq!(dunce_abs(&verbatim).unwrap(), expected);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn source_key_is_case_insensitive_and_path_key_normalizes() {
        let root = std::env::temp_dir().join(format!("orangelink-test-{}", crate::model::new_id()));
        fs::create_dir_all(&root).unwrap();
        let file = root.join("CaseTest.PNG");
        fs::write(&file, b"data").unwrap();
        assert_eq!(source_key(Path::new(r"C:\Dir\Foo.PNG")), source_key(Path::new(r"c:\dir\foo.png")));

        let sub = root.join("child");
        fs::create_dir_all(&sub).unwrap();
        let dotted = sub.join("..").join("casetest.png");
        if cfg!(windows) {
            assert_eq!(path_key(&dotted), path_key(&file));
        } else {
            assert!(path_key(&file).is_some());
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn sanitize_file_name_cleans_forbidden_chars_and_trailing_dots() {
        assert_eq!(sanitize_file_name("a<b>c:d\"e/f\\g|h?i*j\x07"), "a_b_c_d_e_f_g_h_i_j_");
        assert_eq!(sanitize_file_name("  trailing. .  "), "trailing");
        assert_eq!(sanitize_file_name("...   "), "image");
        assert_eq!(sanitize_file_name(""), "image");
        assert_eq!(sanitize_file_name("正常檔名 01"), "正常檔名 01");
    }

    #[test]
    fn unique_path_appends_numbers_when_occupied() {
        let root = std::env::temp_dir().join(format!("orangelink-test-{}", crate::model::new_id()));
        fs::create_dir_all(&root).unwrap();
        let p = root.join("clip.mp4");
        assert_eq!(unique_path(&p), p);
        fs::write(&p, b"1").unwrap();
        let p2 = root.join("clip (2).mp4");
        assert_eq!(unique_path(&p), p2);
        fs::write(&p2, b"2").unwrap();
        assert_eq!(unique_path(&p), root.join("clip (3).mp4"));
        let _ = fs::remove_dir_all(&root);
    }
}
