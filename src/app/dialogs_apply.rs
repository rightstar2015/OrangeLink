//! Applying modal dialog commits (folder/tag/field/smart-folder creation & renaming,
//! batch rename, permanent deletion confirmations, and Premiere XML export dialog).

use super::*;

/// What deleting a linked item for good does to its original, by the settings.
pub(super) fn originals_policy(config: &Config) -> Originals {
    match (config.delete_linked_originals, config.originals_to_recycle_bin) {
        (false, _) => Originals::Keep,
        (true, true) => Originals::RecycleBin,
        (true, false) => Originals::Erase,
    }
}

/// The question before deleting `count` items for good, `linked` of them kept
/// in place: it says what happens to those originals.
pub(super) fn delete_message(count: usize, linked: usize, policy: Originals) -> String {
    let mut msg = t!("永久刪除 {count} 個項目？此動作無法復原。", count);
    if linked > 0 {
        msg += &match policy {
            Originals::Keep => t!("\n\n其中 {linked} 個是「保留在原位置」的檔案：只會從資源庫移除，硬碟上的原始檔案會保留。", linked),
            Originals::RecycleBin => t!("\n\n⚠ 其中 {linked} 個是「保留在原位置」的檔案：原始檔案會被移到 Windows 資源回收筒。", linked),
            Originals::Erase => t!("\n\n⚠ 其中 {linked} 個是「保留在原位置」的檔案：原始檔案會從硬碟上直接刪除，無法還原！", linked),
        };
    }
    msg
}

impl App {
    pub fn apply_field_dialog(&mut self, rename: Option<String>, name: String) {
        let Some(lib) = &mut self.lib else { return };
        match rename {
            Some(old) => lib.rename_field(&old, &name),
            None => {
                lib.add_field(&name);
            }
        }
    }

    pub fn apply_tag_group_dialog(&mut self, rename: Option<String>, name: String, tag: Option<String>) {
        let name = name.trim().to_string();
        let Some(lib) = &mut self.lib else { return };
        if name.is_empty() {
            return;
        }
        match rename {
            Some(id) => lib.rename_tag_group(&id, &name),
            None => {
                let id = lib.add_tag_group(&name);
                if let Some(t) = tag {
                    lib.set_tag_group(&t, Some(&id));
                }
            }
        }
    }

    pub fn apply_smart_folder_dialog(&mut self, rename: Option<String>, name: String, parent: Option<String>, group: bool) {
        let name = name.trim().to_string();
        if name.is_empty() {
            return;
        }
        let filter = if group { SavedFilter::default() } else { self.current_filter() };
        let Some(lib) = &mut self.lib else { return };
        match rename {
            Some(id) => lib.rename_smart_folder(&id, &name),
            None if group => {
                lib.add_smart_folder(&name, filter, parent, true);
            }
            None => {
                let id = lib.add_smart_folder(&name, filter, parent, false);
                // Show the new smart folder with a clean toolbar.
                self.search.clear();
                self.clear_filters();
                self.view = View::Smart(id);
            }
        }
    }

    /// Applies a rename pattern: `{name}` original name (after optional find/replace),
    /// `{n}` running number, `{date}` YYYYMMDD, `{w}x{h}` dimensions, `{ext}` extension.
    /// Returns `(id, old_name, new_name)` for each existing item.
    pub fn batch_rename_preview(&self, ids: &[String], pattern: &str, start: usize, find: &str, replace: &str) -> Vec<(String, String, String)> {
        let Some(lib) = &self.lib else { return Vec::new() };
        let width = (start + ids.len()).to_string().len().max(2);
        ids.iter()
            .filter_map(|id| lib.items.get(id))
            .enumerate()
            .map(|(i, it)| {
                let n = format!("{:0width$}", start + i);
                let base = if find.is_empty() { it.name.clone() } else { it.name.replace(find, replace) };
                let date = chrono::DateTime::from_timestamp(it.added_at, 0)
                    .map(|dt| dt.format("%Y%m%d").to_string())
                    .unwrap_or_default();
                let dim = if it.width > 0 && it.height > 0 { format!("{}x{}", it.width, it.height) } else { String::new() };
                let out = pattern
                    .replace("{name}", &base)
                    .replace("{n}", &n)
                    .replace("{date}", &date)
                    .replace("{w}x{h}", &dim)
                    .replace("{ext}", &it.ext);
                (it.id.clone(), it.name.clone(), out)
            })
            .collect()
    }

    pub fn apply_batch_rename(&mut self, ids: Vec<String>, pattern: String, start: usize, find: String, replace: String) {
        let names = self.batch_rename_preview(&ids, &pattern, start, &find, &replace);
        if names.is_empty() {
            return;
        }
        let before: Vec<Item> = match &self.lib {
            Some(lib) => names.iter().filter_map(|(id, _, _)| lib.items.get(id).cloned()).collect(),
            None => return,
        };
        self.record_undo(before, false);
        let Some(lib) = &mut self.lib else { return };
        let mut count = 0;
        for (id, _, new) in names {
            if let Some(it) = lib.items.get_mut(&id) {
                it.name = new;
                lib.touch(&id);
                count += 1;
            }
        }
        self.toast_undo(t!("已重新命名 {count} 個項目", count));
    }

    pub(super) fn delete_message(&self, ids: &[String]) -> String {
        let linked = self
            .lib
            .as_ref()
            .map(|l| ids.iter().filter(|id| l.items.get(*id).is_some_and(|i| i.source.is_some())).count())
            .unwrap_or(0);
        delete_message(ids.len(), linked, self.originals_policy())
    }

    pub fn originals_policy(&self) -> Originals {
        originals_policy(&self.config)
    }

    /// Items `delete_forever` left because their metadata.json couldn't go.
    fn report_kept_items(&mut self, kept: usize) {
        if kept > 0 {
            self.toast_error(t!("{kept} 個項目無法刪除（檔案可能正被其他程式使用），仍留在原處；關閉那個程式後再試一次", kept));
        }
    }

    fn report_delete_failures(&mut self, failed: Vec<PathBuf>) {
        if let Some(first) = failed.first() {
            self.toast(t!("{n} 個原始檔案無法刪除（可能正被其他程式使用）：\n{path}", n = failed.len(), path = first.display()));
        }
    }

    pub fn apply_confirmed(&mut self, c: Confirmed) {
        match c {
            Confirmed::SwitchLibrary(path) => {
                if self.lib.as_ref().is_some_and(|l| l.has_unsaved()) {
                    crate::log::error("save", "使用者選擇不儲存，直接切換資源庫");
                }
                return self.switch_library(path);
            }
            Confirmed::CreateLibrary(path, imports) => {
                if let Err(e) = Library::create(&path) {
                    return self.toast_error(t!("建立資源庫失敗：{e}", e = format!("{:#}", e)));
                }
                if !imports.is_empty() {
                    self.pending_import = Some((path.clone(), imports));
                }
                return self.open_library(path);
            }
            Confirmed::AiImport { paths, link } => {
                if self.import_running() {
                    self.toast(t!("目前有匯入正在進行，請稍後再請 AI 匯入"));
                } else {
                    self.act(Action::StartImport { paths, link });
                }
                return;
            }
            Confirmed::UndoAi { first, last } => return self.undo_ai(first, last, true),
            Confirmed::TrustExtension(dir, hash) => return self.trust_extension(dir, hash),
            Confirmed::CloseUnsaved => {
                crate::log::error("save", "使用者選擇不儲存，直接關閉");
                self.force_close = true;
                self.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            _ => {}
        }
        let policy = self.originals_policy();
        let Some(lib) = &mut self.lib else { return };
        match c {
            Confirmed::DeleteForever(ids) => {
                let failed = lib.delete_forever(&ids, policy);
                let kept = ids.iter().filter(|id| lib.items.contains_key(*id)).count();
                for id in &ids {
                    self.thumbs.tex.remove(id);
                    self.selected.remove(id);
                }
                self.toast(t!("已永久刪除 {n} 個項目", n = ids.len() - kept));
                self.report_delete_failures(failed);
                self.report_kept_items(kept);
            }
            Confirmed::EmptyTrash => {
                let ids: Vec<String> = lib.items.values().filter(|i| i.deleted).map(|i| i.id.clone()).collect();
                let failed = lib.delete_forever(&ids, policy);
                let kept = ids.iter().filter(|id| lib.items.contains_key(*id)).count();
                self.report_delete_failures(failed);
                for id in &ids {
                    self.thumbs.tex.remove(id);
                }
                self.selected.clear();
                self.toast(t!("已清空垃圾桶（{n} 個項目）", n = ids.len() - kept));
                self.report_kept_items(kept);
            }
            Confirmed::DeleteFolder(id) => {
                lib.delete_folder(&id);
                if self.view == View::Folder(id) {
                    self.view = View::All;
                }
            }
            Confirmed::DeleteTag(tag) => {
                lib.delete_tag(&tag);
                self.tag_filter.retain(|t| *t != tag);
            }
            Confirmed::SwitchLibrary(_)
            | Confirmed::CloseUnsaved
            | Confirmed::AiImport { .. }
            | Confirmed::UndoAi { .. }
            | Confirmed::CreateLibrary(..)
            | Confirmed::TrustExtension(..) => {}
            Confirmed::DeleteField(name) => {
                lib.delete_field(&name);
                self.toast(t!("已刪除欄位「{name}」", name));
            }
        }
    }

    pub fn apply_folder_dialog(&mut self, parent: Option<String>, rename: Option<String>, name: String) {
        let name = name.trim();
        let Some(lib) = &mut self.lib else { return };
        if name.is_empty() {
            return;
        }
        match rename {
            Some(id) => lib.rename_folder(&id, name),
            None => {
                lib.add_folder(name, parent);
            }
        }
    }

    pub fn apply_tag_rename(&mut self, old: String, name: String) {
        let name = name.trim().to_string();
        let Some(lib) = &mut self.lib else { return };
        if name.is_empty() || name == old {
            return;
        }
        lib.rename_tag(&old, &name);
        for t in &mut self.tag_filter {
            if *t == old {
                *t = name.clone();
            }
        }
    }

    /// Asks how to export the selection as Premiere-importable XML.
    pub(super) fn export_premiere_xml(&mut self, ids: Vec<String>) {
        let Some(lib) = &self.lib else { return };
        if !ids.iter().any(|id| lib.items.get(id).is_some_and(|it| crate::premiere::is_exportable(lib, it))) {
            self.toast(t!("沒有可匯出的項目：Premiere 只能使用圖片、影片和音訊（字幕、XML 等其他檔案會略過）"));
            return;
        }
        self.premiere_dialog = Some(ids);
    }

    /// The options for 匯出 Premiere XML: sequences of the clips or not.
    pub(super) fn premiere_window(&mut self, ctx: &egui::Context) {
        let Some(ids) = &self.premiere_dialog else { return };
        let Some(lib) = &self.lib else { return };
        let (clips, vertical, count) = (crate::premiere::clip_count(lib, ids, false), crate::premiere::clip_count(lib, ids, true), ids.len());
        let mut cancel = false;
        let mut open = true;
        let mut go = false;
        let c = &mut self.config;
        egui::Window::new(t!("匯出 Premiere 用 XML"))
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(t!("{count} 個項目會放進素材箱（依資源庫資料夾分組），片段是子剪輯。", count));
                ui.add_space(4.0);
                ui.add_enabled(clips > 0, egui::Checkbox::new(&mut c.premiere_sequence, t!("同時建立序列：{clips} 個片段依序排在時間軸上", clips)))
                    .on_hover_text(t!("每段開頭有 marker，名稱是片段名稱，註解是精華候選的原因"));
                ui.add_enabled(vertical > 0, egui::Checkbox::new(&mut c.premiere_vertical, t!("另建 1080×1920 直式序列（{vertical} 個影片片段，套用 9:16 框的位置）", vertical)));
                ui.add_enabled_ui(clips > 0 && (c.premiere_sequence || c.premiere_vertical), |ui| {
                    ui.horizontal(|ui| {
                        ui.label(t!("片段間隔"));
                        ui.selectable_value(&mut c.premiere_gap, 0.0, t!("無"));
                        ui.selectable_value(&mut c.premiere_gap, 1.0, t!("1 秒"));
                    });
                });
                if clips == 0 {
                    ui.label(egui::RichText::new(t!("選取的項目沒有片段，所以不能建立序列。")).small().weak());
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    go = ui.button(t!("匯出…")).clicked();
                    cancel = ui.button(t!("取消")).clicked();
                });
            });
        if !open || cancel {
            self.premiere_dialog = None;
        }
        if go {
            if let Some(ids) = self.premiere_dialog.take() {
                let c = &self.config;
                let seq = crate::premiere::Sequences { sequence: c.premiere_sequence && clips > 0, gap: c.premiere_gap as f64, vertical: c.premiere_vertical && vertical > 0 };
                self.write_premiere_xml(ids, seq);
            }
        }
    }

    fn write_premiere_xml(&mut self, ids: Vec<String>, seq: crate::premiere::Sequences) {
        let Some(lib) = &self.lib else { return };
        let usable = ids
            .iter()
            .filter(|id| lib.items.get(*id).is_some_and(|it| crate::premiere::is_exportable(lib, it)))
            .count();
        let skipped = ids.len() - usable;
        if usable == 0 {
            self.toast(t!("沒有可匯出的項目：Premiere 只能使用圖片、影片和音訊（字幕、XML 等其他檔案會略過）"));
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .set_title(t!("匯出 Premiere 用 XML"))
            .add_filter("Final Cut Pro XML", &["xml"])
            .set_file_name(format!("{}.xml", lib.name()))
            .save_file()
        else {
            return;
        };
        let xml = crate::premiere::build_xml(lib, &ids, &lib.name(), seq);
        self.mark_used(&ids);
        match std::fs::write(&path, xml) {
            Ok(_) => {
                let mut msg = t!("已匯出 {usable} 個項目。在 Premiere 選「檔案 → 匯入」並選這個 XML", usable);
                if seq.sequence || seq.vertical {
                    msg += t!("；序列在專案面板的最下面");
                }
                if skipped > 0 {
                    msg += &t!("\n略過 {skipped} 個 Premiere 無法使用的檔案（字幕、文件或遺失的檔案）", skipped);
                }
                self.toast_with(msg, t!("在檔案總管中顯示"), Action::RevealPath(path.clone()));
            }
            Err(e) => self.toast(t!("匯出失敗：{e}", e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_rename_preview_and_apply_substitutes_tokens_and_records_undo() {
        let root = std::env::temp_dir().join(format!("orangelink-rename-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        let it: Item = serde_json::from_value(serde_json::json!({
            "id": "i1", "name": "raw_clip", "file_name": "raw_clip.mp4", "ext": "mp4",
            "kind": "video", "size": 100, "width": 1920, "height": 1080, "added_at": 0, "modified_at": 0
        }))
        .unwrap();
        lib.insert_item(it);
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        app.lib = Some(lib);
        let preview = app.batch_rename_preview(&["i1".into()], "{name}_{n}_{w}x{h}.{ext}", 1, "raw", "cut");
        assert_eq!(preview, vec![("i1".into(), "raw_clip".into(), "cut_clip_01_1920x1080.mp4".into())]);
        app.apply_batch_rename(vec!["i1".into()], "{name}_{n}".into(), 3, "raw".into(), "fin".into());
        assert_eq!(app.lib.as_ref().unwrap().items["i1"].name, "fin_clip_03");
        app.restore_items(false);
        assert_eq!(app.lib.as_ref().unwrap().items["i1"].name, "raw_clip");
        drop(app);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn originals_policy_maps_config_flags() {
        let mut cfg = Config { delete_linked_originals: false, originals_to_recycle_bin: true, ..Default::default() };
        assert!(matches!(originals_policy(&cfg), Originals::Keep));
        cfg.delete_linked_originals = true;
        assert!(matches!(originals_policy(&cfg), Originals::RecycleBin));
        cfg.originals_to_recycle_bin = false;
        assert!(matches!(originals_policy(&cfg), Originals::Erase));
    }
}
