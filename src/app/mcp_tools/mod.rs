//! MCP tool definitions and their implementations on the UI thread.

mod handlers_files;
mod handlers_read;
mod handlers_write;
mod registry;
mod validate;

pub use registry::tool_defs;
use registry::{access_of, Access};
#[cfg(test)]
use registry::registry;
#[cfg(test)]
use validate::*;

use super::{App, UpdateState};
use crate::mcp::ToolOutput;
#[cfg(test)]
use crate::library::Library;
#[cfg(test)]
use crate::model::{is_bidi_control, Item};
#[cfg(test)]
use eframe::egui;
use serde_json::{json, Value};

impl App {
    /// Runs one MCP tool call against the open library.
    pub(crate) fn mcp_call(&mut self, name: &str, args: &Value) -> ToolOutput {
        // Read-only and useful before a library is open: answered first.
        if name == "get_status" {
            return ToolOutput::json(self.status_json());
        }
        if self.lib.is_none() {
            return ToolOutput::error(match &self.lib_loading {
                Some((path, _)) => format!("OrangeLink 正在開啟資源庫 {}，請稍候再試（可用 get_status 查看）", path.display()),
                None => "OrangeLink 目前沒有開啟資源庫".to_string(),
            });
        }
        let access = access_of(name).unwrap_or(Access::Read);
        // Not allowed: the user is offered 「本次允許」 in OrangeLink, and the
        // assistant is told to try again once they have.
        if access == Access::Write && !self.can_write() {
            self.ask_grant(false, name);
            return ToolOutput::error("使用者沒有允許 AI 修改資源庫。OrangeLink 已詢問使用者；使用者按「本次允許」後再試一次，或請使用者在設定中開啟「允許 AI 修改資源庫」");
        }
        if access == Access::Files && !self.can_use_files() {
            self.ask_grant(true, name);
            return ToolOutput::error(format!("使用者沒有允許 AI 存取檔案，{name} 無法使用。OrangeLink 已詢問使用者；使用者按「本次允許」後再試一次"));
        }
        let seq = self.edits.seq;
        let result = self.mcp_dispatch(name, args);
        if result.is_error {
            let text = result.content.first().and_then(|c| c.get("text")).and_then(Value::as_str).unwrap_or_default();
            crate::log::error("mcp", format!("{name} 失敗：{text}"));
        }
        if access != Access::Read && !result.is_error {
            let text = match result.content.first().and_then(|c| c.get("text")) {
                Some(Value::String(text)) => text.clone(),
                _ => name.to_string(),
            };
            self.log_ai(name, &text, seq);
        }
        result
    }

    fn mcp_dispatch(&mut self, name: &str, args: &Value) -> ToolOutput {
        if self.lib.is_none() {
            return ToolOutput::error("尚未開啟資源庫");
        }
        match access_of(name) {
            Some(Access::Read) => self.mcp_dispatch_read(name, args),
            Some(Access::Write) => self.mcp_dispatch_write(name, args),
            Some(Access::Files) => self.mcp_dispatch_files(name, args),
            None => None,
        }
        .unwrap_or_else(|| ToolOutput::error(format!("未知的工具：{name}")))
    }
}

impl App {
    /// What `get_status` reports: the explicit states of the library, the
    /// background jobs, the preview and the update, for an AI assistant to wait on.
    pub(crate) fn status_json(&mut self) -> Value {
        let library = match (&self.lib, &self.lib_loading) {
            (Some(lib), _) => json!({ "state": "open", "name": lib.name(), "path": lib.root }),
            (None, Some((path, _))) => json!({ "state": "loading", "path": path }),
            (None, None) => json!({ "state": "none" }),
        };
        let jobs: Vec<Value> = self
            .background_jobs()
            .into_iter()
            .map(|j| {
                json!({
                    "kind": j.kind.key(), "name": j.name, "detail": j.detail,
                    "progress": j.progress.map(|p| (p * 1000.0).round() / 1000.0),
                    "eta_seconds": j.eta.map(f64::round), "can_cancel": j.can_cancel,
                })
            })
            .collect();
        let update = match &self.update {
            UpdateState::Checking(_) => json!({ "state": "checking" }),
            UpdateState::Latest => json!({ "state": "latest" }),
            UpdateState::Available { release } => json!({ "state": "available", "version": release.tag }),
        };
        const SHOWN: usize = 50;
        let selected = self.selected_ids();
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "library": library,
            "busy": !jobs.is_empty(),
            "jobs": jobs,
            "preview": self.viewer.as_ref().map(|v| v.id.clone()),
            "selected_count": selected.len(),
            "selected": selected.into_iter().take(SHOWN).collect::<Vec<_>>(),
            "allow_write": self.can_write(),
            "allow_files": self.can_use_files(),
            // Allowed by the user for this run only (「本次允許」), not in the settings.
            "allowed_for_session": self.mcp_grant.write,
            "update": update,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratings_are_whole_numbers_from_0_to_5() {
        for (v, want) in [(json!(0), Some(0)), (json!(5), Some(5)), (json!(3.0), Some(3))] {
            assert_eq!(rating_arg(Some(&v)).ok(), want, "{v}");
        }
        for v in [json!("5"), json!(-1), json!(9), json!(2.5), json!(null), json!(true)] {
            assert!(rating_arg(Some(&v)).is_err(), "{v}");
        }
        assert!(rating_arg(None).is_err());
    }

    #[test]
    fn annotations_lose_control_characters_but_keep_their_lines() {
        assert_eq!(clean_note("a\u{0}\u{202E}b\nc\td\r"), "ab\nc\td");
    }

    #[test]
    fn tags_and_names_are_cleaned() {
        assert_eq!(clean_text("a\u{0}b", TAG_MAX).as_deref(), Some("ab"));
        assert_eq!(clean_text("\u{202E}evil", TAG_MAX).as_deref(), Some("evil"));
        assert_eq!(clean_text("\u{2067}x\u{2069}\u{200F}", TAG_MAX).as_deref(), Some("x"));
        assert_eq!(clean_text("直播\t精華\n", TAG_MAX).as_deref(), Some("直播 精華"));
        assert_eq!(clean_text(&"x".repeat(5000), TAG_MAX).map(|t| t.chars().count()), Some(128));
        assert_eq!(clean_text(&"貓".repeat(300), NAME_MAX).map(|t| t.chars().count()), Some(255));
        // Cut where a space was: no space left at the end.
        assert_eq!(clean_text(&format!("{} b", "a".repeat(127)), TAG_MAX), Some("a".repeat(127)));
        for blank in ["   ", "\t\n", "\u{202E}", "\u{0}\u{1}", ""] {
            assert_eq!(clean_text(blank, NAME_MAX), None, "{blank:?}");
        }
        // Ordinary text, emoji and joiners stay.
        assert_eq!(clean_text("直播 精華 🎉 👨‍👩‍👧", TAG_MAX).as_deref(), Some("直播 精華 🎉 👨‍👩‍👧"));
    }

    #[test]
    fn overlong_annotations_and_folder_moves_of_no_items_are_errors() {
        let root = std::env::temp_dir().join(format!("orangelink-mcp-note-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        let it: Item = serde_json::from_value(json!({
            "id": "a", "name": "a", "file_name": "a.png", "ext": "png", "kind": "image", "size": 1, "width": 1, "height": 1, "added_at": 0, "modified_at": 0
        }))
        .unwrap();
        lib.insert_item(it);
        let folder = lib.add_folder("f", None);
        let config = crate::config::Config { mcp_allow_write: true, ..Default::default() };
        let mut app = App::with_config(&eframe::egui::Context::default(), config);
        app.lib = Some(lib);
        assert!(!app.mcp_call("set_annotation", &json!({ "id": "a", "text": "x".repeat(ANNOTATION_MAX) })).is_error);
        assert!(app.mcp_call("set_annotation", &json!({ "id": "a", "text": "y", "append": true })).is_error, "grew past the limit");
        assert_eq!(app.lib.as_ref().unwrap().items["a"].annotation.len(), ANNOTATION_MAX);
        assert!(app.mcp_call("add_to_folder", &json!({ "ids": [], "folder_id": folder })).is_error);
        assert!(app.mcp_call("add_to_folder", &json!({ "ids": ["nope"], "folder_id": folder })).is_error);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn batch_update_items_validates_all_entries_before_mutating_and_applies_atomically() {
        let root = std::env::temp_dir().join(format!("orangelink-mcp-batch-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        for id in ["a", "b"] {
            let it: Item = serde_json::from_value(json!({
                "id": id, "name": id, "file_name": format!("{id}.png"), "ext": "png", "kind": "image", "size": 1, "width": 1, "height": 1, "added_at": 0, "modified_at": 0
            }))
            .unwrap();
            lib.insert_item(it);
        }
        let config = crate::config::Config { mcp_allow_write: true, ..Default::default() };
        let mut app = App::with_config(&eframe::egui::Context::default(), config);
        app.lib = Some(lib);

        // Second item has invalid rating -> neither item is modified.
        let bad = app.mcp_call("batch_update_items", &json!({
            "updates": [
                { "id": "a", "rating": 4, "add_tags": ["ok"] },
                { "id": "b", "rating": 9 }
            ]
        }));
        assert!(bad.is_error);
        assert_eq!(app.lib.as_ref().unwrap().items["a"].rating, 0);
        assert!(app.lib.as_ref().unwrap().items["a"].tags.is_empty());

        // Valid batch updates both items cleanly in one step.
        let ok = app.mcp_call("batch_update_items", &json!({
            "updates": [
                { "id": "a", "name": "Alpha", "rating": 5, "add_tags": ["hero"], "fields": { "授權": "商用" } },
                { "id": "b", "rating": 3, "annotation": "備註" }
            ]
        }));
        assert!(!ok.is_error);
        let lib = app.lib.as_ref().unwrap();
        assert_eq!(lib.items["a"].name, "Alpha");
        assert_eq!(lib.items["a"].rating, 5);
        assert_eq!(lib.items["a"].tags, vec!["hero"]);
        assert_eq!(lib.items["a"].fields.get("授權").map(String::as_str), Some("商用"));
        assert_eq!(lib.items["b"].rating, 3);
        assert_eq!(lib.items["b"].annotation, "備註");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn send_to_nle_validates_targets_and_dispatches_clips() {
        let root = std::env::temp_dir().join(format!("orangelink-mcp-nle-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        let media_path = root.join("stream.mp4");
        std::fs::write(&media_path, b"mp4").unwrap();
        let it: Item = serde_json::from_value(json!({
            "id": "v1", "name": "Stream", "file_name": "stream.mp4", "ext": "mp4", "kind": "video",
            "source": media_path, "size": 3, "width": 1920, "height": 1080, "duration": 30.0,
            "added_at": 0, "modified_at": 0,
            "clips": [{ "id": "c1", "name": "高光", "start": 2.0, "end": 8.0 }]
        }))
        .unwrap();
        lib.insert_item(it);
        let config = crate::config::Config { mcp_allow_write: true, mcp_allow_files: true, ..Default::default() };
        let mut app = App::with_config(&eframe::egui::Context::default(), config);
        app.lib = Some(lib);

        assert!(app.mcp_call("send_to_nle", &json!({})).is_error, "empty request must error");
        assert!(app.mcp_call("send_to_nle", &json!({ "target": "unknown", "ids": ["v1"] })).is_error, "bad target must error");
        assert!(app.mcp_call("send_to_nle", &json!({ "clips": [{ "id": "v1", "clip_id": "missing" }] })).is_error);

        let ok = app.mcp_call("send_to_nle", &json!({
            "target": "capcut",
            "mode": "append",
            "sequence_name": "AI 精華",
            "clips": [{ "id": "v1", "clip_id": "c1" }]
        }));
        assert!(!ok.is_error, "{:?}", ok.content);
        assert_eq!(app.lib.as_ref().unwrap().items["v1"].use_count, 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn clips_and_frames_on_an_item_with_a_damaged_length_do_not_panic() {
        let root = std::env::temp_dir().join(format!("orangelink-mcp-len-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        let it: Item = serde_json::from_value(json!({
            "id": "v", "name": "v", "file_name": "v.mp4", "ext": "mp4", "kind": "video", "size": 1, "width": 1, "height": 1, "duration": -1.0, "added_at": 0, "modified_at": 0
        }))
        .unwrap();
        lib.insert_item(it);
        let config = crate::config::Config { mcp_allow_write: true, mcp_allow_files: true, ..Default::default() };
        let mut app = App::with_config(&eframe::egui::Context::default(), config);
        app.lib = Some(lib);
        app.mcp_call("add_clip", &json!({ "id": "v", "start": 1, "end": 5 }));
        app.mcp_call("capture_frame", &json!({ "id": "v", "time": 1 }));

        // A time missing or out of range is an error, not frame 0 or the end.
        app.lib.as_mut().unwrap().items.get_mut("v").unwrap().duration = Some(60.0);
        for (tool, args) in [
            ("capture_frame", json!({ "id": "v" })),
            ("capture_frame", json!({ "id": "v", "time": "10" })),
            ("capture_frame", json!({ "id": "v", "time": 61 })),
            ("capture_frame", json!({ "id": "v", "time": -1 })),
            ("add_clip", json!({ "id": "v", "start": 50, "end": 90 })),
            ("add_clip", json!({ "id": "v", "start": -5, "end": 10 })),
        ] {
            let out = app.mcp_call(tool, &args);
            assert!(out.is_error, "{tool} {args}");
        }
        drop(app);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn add_clip_with_start_after_end_is_an_error_not_a_swap() {
        let root = std::env::temp_dir().join(format!("orangelink-mcp-swap-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        let it: Item = serde_json::from_value(json!({
            "id": "v", "name": "v", "file_name": "v.mp4", "ext": "mp4", "kind": "video", "size": 1, "width": 1, "height": 1, "duration": 60.0, "added_at": 0, "modified_at": 0
        }))
        .unwrap();
        lib.insert_item(it);
        let config = crate::config::Config { mcp_allow_write: true, ..Default::default() };
        let mut app = App::with_config(&eframe::egui::Context::default(), config);
        app.lib = Some(lib);
        let out = app.mcp_call("add_clip", &json!({ "id": "v", "start": 9, "end": 3 }));
        assert!(out.is_error);
        assert!(app.lib.as_ref().unwrap().items["v"].clips.is_empty());
        assert!(!app.mcp_call("add_clip", &json!({ "id": "v", "start": 3, "end": 9 })).is_error);
        drop(app);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn hex_colors() {
        assert_eq!(parse_hex("#FF8800"), Some([255, 136, 0]));
        assert_eq!(parse_hex(" ff8800 "), Some([255, 136, 0]));
        assert_eq!(parse_hex("#aébbb"), None, "six bytes, but not six hex digits: no panic");
        assert_eq!(parse_hex("#紅色"), None);
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(parse_hex("#GG0000"), None);
    }

    #[test]
    fn every_tool_is_listed_once_with_its_access() {
        let defs = tool_defs();
        let names: Vec<&str> = defs.as_array().unwrap().iter().map(|d| d["name"].as_str().unwrap()).collect();
        let unique: std::collections::HashSet<&&str> = names.iter().collect();
        assert_eq!(unique.len(), names.len(), "a tool is listed twice");
        for n in ["get_status", "list_smart_folders", "get_signals", "find_highlight_candidates", "export_clip", "generate_subtitles"] {
            assert!(names.contains(&n), "{n}");
        }
        for d in defs.as_array().unwrap() {
            assert_eq!(d["inputSchema"]["type"], "object", "{}", d["name"]);
            let read_only = access_of(d["name"].as_str().unwrap()) == Some(Access::Read);
            assert_eq!(d["annotations"]["readOnlyHint"], read_only, "{}", d["name"]);
        }
        assert_eq!(access_of("get_status"), Some(Access::Read), "get_status only reads");
        assert_eq!(access_of("search_items"), Some(Access::Read));
        assert_eq!(access_of("add_tags"), Some(Access::Write));
        assert_eq!(access_of("delete_clip"), Some(Access::Write));
        let mut files: Vec<&str> = names.iter().copied().filter(|n| access_of(n) == Some(Access::Files)).collect();
        files.sort_unstable();
        assert_eq!(files, ["capture_frame", "export_clip", "find_highlight_candidates", "generate_subtitles", "import_files", "run_extension", "send_to_nle"]);
        assert_eq!(access_of("no_such_tool"), None);
    }

    #[test]
    fn ai_imports_of_whole_drives_or_home_are_refused() {
        use std::path::Path;
        let home = Some(Path::new(r"C:\Users\me"));
        for p in [r"C:\", r"D:\", r"C:\Users", r"C:\Users\", r"c:\users\ME"] {
            assert!(too_broad(Path::new(p), home), "{p}");
        }
        for p in [r"C:\Users\me\Pictures", r"D:\Footage", r"C:\Users\meg"] {
            assert!(!too_broad(Path::new(p), home), "{p}");
        }
    }

    /// Other spellings of the user's folder don't get past the check,
    /// and the paths shown and imported are the resolved ones.
    #[test]
    fn other_spellings_of_home_are_too_broad() {
        let home = std::env::temp_dir().join(format!("orangelink-home-{}", crate::model::new_id()));
        let docs = home.join("Documents");
        std::fs::create_dir_all(docs.join("clips")).unwrap();
        let h = home.to_string_lossy().to_string();
        for p in [format!(r"{h}\Documents\.."), format!(r"\\?\{h}"), format!(r"{h}\Documents\clips\..\.."), format!(r"{h}\.\")] {
            let e = resolve_import_paths(vec![p.clone()], Some(&home)).unwrap_err();
            assert!(e.contains("範圍太大"), "{p}: {e}");
        }
        let ok = resolve_import_paths(vec![format!(r"{h}\Documents\clips\..")], Some(&home)).unwrap();
        assert_eq!(ok, [crate::path_norm::dunce_abs(&docs).unwrap()]);
        assert!(!ok[0].to_string_lossy().contains(".."));
        assert_eq!(resolve_import_paths(vec![format!(r"{h}\nope")], Some(&home)).unwrap_err(), "沒有存在的路徑");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn every_job_kind_has_its_own_key_for_get_status() {
        use super::super::jobs::JobKind as K;
        let kinds = [K::Import, K::Ytdlp, K::Whisper, K::SubtitleIndex, K::Loudness, K::Thumbnails, K::ClipExport, K::Stream, K::Extension, K::FileCopy, K::Capture, K::Integrity];
        let keys: std::collections::HashSet<&str> = kinds.iter().map(|k| k.key()).collect();
        assert_eq!(keys.len(), kinds.len());
    }

    #[test]
    fn every_registered_tool_routes_to_its_access_handler() {
        let ctx = egui::Context::default();
        let mut app = App::with_config(&ctx, crate::config::Config::default());
        let dir = std::env::temp_dir().join(format!("orangelink-mcp-route-{}", crate::model::new_id()));
        app.lib = Some(Library::create(&dir).unwrap());
        for (_access, def) in registry() {
            let name = def["name"].as_str().unwrap();
            if name == "get_status" {
                continue;
            }
            let out = app.mcp_dispatch(name, &json!({}));
            let text = out.content.first().and_then(|c| c.get("text")).and_then(Value::as_str).unwrap_or_default();
            assert!(!text.starts_with("未知的工具"), "tool {name} did not match its access-tier handler");
        }
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod fuzz_tests {
    use super::*;

    /// Colors from AI tool calls: never a panic, and what parses writes back the same.
    #[test]
    fn random_colors() {
        for s in crate::fuzz::strings_with(3, 20_000, &["#", "ff", "0a", "FF00", "字字"]) {
            if let Some(c) = parse_hex(&s) {
                assert_eq!(parse_hex(&hex(c)), Some(c), "{s:?}");
            }
        }
        assert_eq!(parse_hex(" #ff8000 "), Some([255, 128, 0]));
    }

    /// What any tool call may leave in the library: names and tags an AI could
    /// set stay within the limits `clean_text` keeps, ratings within 0 to 5.
    fn check_limits(lib: &Library, tool: &str, args: &Value) {
        let clean = |s: &str, max: usize| !s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(|c| c.is_control() || is_bidi_control(c));
        for it in lib.items.values() {
            assert!(clean(&it.name, NAME_MAX), "{tool} {args}: name {:?}", it.name);
            assert!(it.rating <= 5, "{tool} {args}: rating {}", it.rating);
            for t in &it.tags {
                assert!(clean(t, TAG_MAX), "{tool} {args}: tag {t:?}");
            }
            for c in &it.clips {
                assert!(clean(&c.name, NAME_MAX), "{tool} {args}: clip name {:?}", c.name);
            }
            for (k, v) in &it.fields {
                assert!(clean(k, TAG_MAX), "{tool} {args}: field key {k:?}");
                assert!(clean(v, NAME_MAX), "{tool} {args}: field value {v:?}");
            }
        }
        for f in &lib.meta.folders {
            assert!(clean(&f.name, NAME_MAX), "{tool} {args}: folder {:?}", f.name);
        }
        for s in &lib.meta.smart_folders {
            assert!(clean(&s.name, NAME_MAX), "{tool} {args}: smart folder {:?}", s.name);
        }
        for k in &lib.meta.fields {
            assert!(clean(k, TAG_MAX), "{tool} {args}: meta field {k:?}");
        }
    }

    /// Every tool in the registry gets wrong types, odd numbers, hostile text and
    /// random strings in each argument, alone and on top of usable arguments.
    /// None may panic; a call that answers with an error leaves the library as
    /// it was; and the library stays within its limits after every call. A new
    /// tool is covered by being in the registry.
    #[test]
    fn every_tool_survives_bad_arguments() {
        let root = std::env::temp_dir().join(format!("orangelink-mcp-fuzz-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        let mut ids = Vec::new();
        for (kind, ext) in [("image", "png"), ("video", "mp4")] {
            let it: Item = serde_json::from_value(json!({
                "id": crate::model::new_id(), "name": format!("{kind} 素材"), "file_name": format!("a.{ext}"), "ext": ext,
                "kind": kind, "size": 1000, "width": 1920, "height": 1080, "duration": 60.0,
                "added_at": 0, "modified_at": 0, "tags": ["直播"],
                "clips": [{ "id": "c1", "name": "片段", "start": 1.0, "end": 5.0 }]
            }))
            .unwrap();
            std::fs::create_dir_all(root.join("images").join(format!("{}.info", it.id))).unwrap();
            ids.push(it.id.clone());
            lib.insert_item(it);
        }
        let config = crate::config::Config { mcp_allow_write: true, mcp_allow_files: true, ..Default::default() };
        let mut app = App::with_config(&eframe::egui::Context::default(), config);
        app.lib = Some(lib);

        // Usable values, so a bad one in another argument gets past the first checks.
        let (image, video) = (ids[0].clone(), ids[1].clone());
        let usable = |name: &str, ty: &str| -> Value {
            match (name, ty) {
                ("id", _) => json!(video),
                ("ids", _) => json!([image, video]),
                ("clip_id", _) => json!("c1"),
                (_, "string") => json!("精華"),
                (_, "integer" | "number") => json!(1),
                (_, "boolean") => json!(true),
                (_, "array") => json!(["精華"]),
                (_, "object") => json!({ "授權": "內部" }),
                _ => Value::Null,
            }
        };
        let mut bad: Vec<Value> = vec![
            json!(null), json!(true), json!(-1), json!(9), json!(2.5), json!(1e308), json!(-1e308), json!(u64::MAX),
            json!(""), json!("   "), json!("\u{202e}x\u{0}"), json!("x".repeat(5000)), json!(image),
            json!([]), json!([null, 1, {}]), json!({}), json!({ "a": [1] }), json!({ "": "\u{0}" }),
            json!(["", "  ", "\u{0}"]), json!(["..", r"\\?\C:\", r"C:\"]),
        ];
        bad.extend(crate::fuzz::strings_with(11, 40, &["#", "..", "ext:", "dur>", "c1", "★"]).map(Value::String));
        bad.push(Value::Array(crate::fuzz::strings(12, 20).map(Value::String).collect()));

        let snapshot = |app: &App| {
            let lib = app.lib.as_ref().unwrap();
            (serde_json::to_value(&lib.items).unwrap(), serde_json::to_value(&lib.meta).unwrap())
        };
        let start = app.lib.as_ref().map(|l| (l.items.clone(), l.meta.clone())).unwrap();
        let mut calls = 0;
        for def in tool_defs().as_array().unwrap() {
            let name = def["name"].as_str().unwrap();
            // Each tool starts from the same library (hundreds of smart folders
            // left by create_smart_folder would slow every later call).
            let lib = app.lib.as_mut().unwrap();
            (lib.items, lib.meta) = start.clone();
            let props = def["inputSchema"]["properties"].as_object().cloned().unwrap_or_default();
            let full: serde_json::Map<String, Value> = props.iter().map(|(k, s)| (k.clone(), usable(k, s["type"].as_str().unwrap_or("")))).collect();
            let mut cases = vec![json!({}), json!(null), json!([1]), Value::Object(full.clone())];
            for key in props.keys() {
                for v in &bad {
                    cases.push(json!({ key: v }));
                    let mut over = full.clone();
                    over.insert(key.clone(), v.clone());
                    cases.push(Value::Object(over));
                }
            }
            for args in cases {
                // An import's confirmation would make the next import answer "a dialog is open".
                app.dialog = None;
                let before = snapshot(&app);
                let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.mcp_call(name, &args)))
                    .unwrap_or_else(|_| panic!("{name} panicked on {args}"));
                calls += 1;
                if out.is_error {
                    assert!(snapshot(&app) == before, "{name} answered with an error on {args} but changed the library");
                }
                check_limits(app.lib.as_ref().unwrap(), name, &args);
            }
        }
        assert!(calls > 1000, "only {calls} calls");
        drop(app);
        let _ = std::fs::remove_dir_all(&root);
    }
}
