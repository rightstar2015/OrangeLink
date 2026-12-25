//! Import, library lifecycle, relink, watch folders, smart folders, backups, and duplicate actions.

use crate::app::*;

impl App {
    pub(super) fn apply_library_import(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::ExportSelected => self.export_selected(),
            Action::ImportFiles => {
                let mut dialog = rfd::FileDialog::new().set_title(t!("匯入檔案"));
                for (name, exts) in crate::media::import_dialog_filters() {
                    dialog = dialog.add_filter(crate::i18n::tr(name), &exts);
                }
                if let Some(files) = dialog.pick_files() {
                    self.apply(ctx, Action::ImportPaths(files));
                }
            }
            Action::ImportFolder => {
                if let Some(dir) = rfd::FileDialog::new().set_title(t!("匯入資料夾")).pick_folder() {
                    self.apply(ctx, Action::ImportPaths(vec![dir]));
                }
            }
            Action::ImportPaths(paths) => {
                // While an import runs, more files wait their turn (see
                // `start_import`); only a window already open can't ask now.
                let running = self.import_running();
                if running && self.dialog.is_some() {
                    self.toast(if self.import_is_watch_scan() { t!("正在掃描監看資料夾，請稍候再試") } else { t!("匯入進行中，請稍候") });
                    return;
                }
                // A large drop (or a folder, until counted) gets the preview first.
                let min = self.config.import_preview_min;
                if !running && min > 0 && (paths.len() > min || paths.iter().any(|p| p.is_dir())) {
                    self.preview_import(paths);
                } else {
                    self.apply(ctx, Action::ImportByMode(paths));
                }
            }
            Action::ImportByMode(paths) => match self.config.import_mode {
                ImportMode::Ask => {
                    let dirs = paths.iter().filter(|p| p.is_dir()).count();
                    self.dialog = Some(Dialog::ImportMode { paths, dirs, link: false, remember: false });
                }
                ImportMode::Copy => self.apply(ctx, Action::StartImport { paths, link: false }),
                ImportMode::Link => self.apply(ctx, Action::StartImport { paths, link: true }),
            },
            Action::StartImportWith { paths, link, folder, tags } => self.start_import(ctx, paths, link, folder, tags, false),
            Action::StartImport { paths, link } => {
                let folder = match &self.view {
                    View::Folder(f) if self.config.import_into_current_folder => Some(f.clone()),
                    _ => None,
                };
                self.start_import(ctx, paths, link, folder, Vec::new(), false);
            }
            Action::RefreshMissing => {
                if let Some(lib) = &mut self.lib {
                    lib.refresh_missing();
                    let n = lib.missing.len();
                    self.thumbs.failed.clear();
                    self.toast(if n == 0 { t!("所有檔案都在").to_string() } else { t!("有 {n} 個項目找不到原始檔案", n) });
                }
            }
            Action::RelinkItem(id) => {
                let Some(file) = rfd::FileDialog::new().set_title(t!("選擇這個項目的新位置")).pick_file() else { return };
                if let Some(lib) = &mut self.lib {
                    lib.relink(&id, file);
                    self.thumbs.tex.remove(&id);
                    self.thumbs.failed.remove(&id);
                    self.toast(t!("已重新連結"));
                }
            }
            Action::RelinkInFolder => {
                let missing = self.lib.as_ref().map(|l| l.missing.len()).unwrap_or(0);
                if missing == 0 {
                    self.toast(t!("沒有遺失的檔案"));
                    return;
                }
                let Some(dir) = rfd::FileDialog::new().set_title(t!("在哪個資料夾尋找遺失的檔案？")).pick_folder() else { return };
                if let Some(lib) = &mut self.lib {
                    let fixed = lib.relink_in(&dir);
                    self.thumbs.failed.clear();
                    self.toast(t!("已重新連結 {fixed} / {missing} 個遺失的項目", fixed, missing));
                }
            }
            Action::WatchFoldersDialog => {
                let folders = self.lib.as_ref().map(|l| l.meta.watch_folders.as_slice()).unwrap_or_default();
                let missing = folders.iter().map(|w| w.path.clone()).filter(|p| !p.is_dir()).collect();
                self.dialog = Some(Dialog::WatchFolders { link: true, tags: Default::default(), missing });
            }
            Action::ScanWatchFolders => self.scan_watch_folders(ctx),
            Action::SaveSmartFolder => self.apply(ctx, Action::NewSmartIn { parent: None, group: false }),
            Action::NewSmartIn { parent, group } => {
                if !group && self.current_filter().is_empty() {
                    self.toast(t!("先設定搜尋或篩選條件，再儲存為智慧資料夾"));
                } else {
                    self.dialog = Some(Dialog::SmartFolderName { rename: None, name: String::new(), parent, group });
                }
            }
            Action::RenameSmartFolder(id) => {
                let name = self.lib.as_ref().and_then(|l| l.smart_folder(&id)).map(|s| s.name.clone()).unwrap_or_default();
                self.dialog = Some(Dialog::SmartFolderName { rename: Some(id), name, parent: None, group: false });
            }
            Action::ToggleSmart(id) => {
                if let Some(lib) = &mut self.lib {
                    lib.toggle_smart_collapsed(&id);
                }
            }
            Action::MoveSmart(id, parent) => {
                if let Some(lib) = &mut self.lib {
                    if !lib.move_smart_folder(&id, parent) {
                        self.toast(t!("不能把群組移到它自己裡面"));
                    }
                }
            }
            Action::UpdateSmartFilter(id) => {
                let filter = self.current_filter();
                if filter.is_empty() {
                    self.toast(t!("目前沒有任何篩選條件"));
                } else if let Some(lib) = &mut self.lib {
                    lib.update_smart_filter(&id, filter);
                    self.toast(t!("已更新智慧資料夾的條件"));
                }
            }
            Action::EditSmartFilter(id) => {
                if let Some(s) = self.lib.as_ref().and_then(|l| l.smart_folder(&id)) {
                    self.smart_edit = Some((id, s.filter.clone()));
                }
            }
            Action::RestoreDefaultSmart => {
                if let Some(lib) = &mut self.lib {
                    lib.seed_default_smart_folders();
                    self.toast(t!("已加入預設的智慧資料夾（已經有的群組不會重複加入）"));
                }
            }
            Action::PreviewAutoRules { selected_only } => {
                let ids = selected_only.then(|| self.selected_ids());
                if let Some(lib) = &self.lib {
                    let plan = lib.preview_auto_rules(&self.config.auto_rules, ids.as_deref());
                    self.auto_rules_preview = Some((selected_only, plan));
                }
            }
            Action::ApplyAutoRules { selected_only } => {
                let ids = selected_only.then(|| self.selected_ids());
                let updated = self.lib.as_mut().map_or(0, |lib| lib.apply_auto_rules(&self.config.auto_rules, ids.as_deref()));
                self.auto_rules_preview = None;
                if updated > 0 {
                    self.toast(t!("已依自動規則更新 {n} 個項目（可按 Ctrl+Z 復原）", n = updated));
                } else {
                    self.toast(t!("沒有需要更新的項目（可能都已套用過這些規則）"));
                }
            }
            Action::BackupsDialog => {
                let list = self.lib.as_ref().map(|l| l.list_backups()).unwrap_or_default();
                self.dialog = Some(Dialog::Backups(list));
            }
            Action::FindSimilar(id) => self.start_similarity(Some(id)),
            Action::FindDuplicates => self.start_similarity(None),
            Action::FindExactDuplicates => self.find_exact_duplicates(),
            Action::CheckIntegrity => self.start_integrity_check(),
            Action::ResolveDuplicates { merge, only_selected } => self.resolve_duplicates(merge, only_selected),
            Action::RerunResults => self.rerun_results(),
            Action::RegenerateThumbnails(ids) => {
                let Some(lib) = &self.lib else { return };
                // Removing the cached file makes the loader rebuild it from the original.
                let mut texts = Vec::new();
                for id in &ids {
                    let _ = std::fs::remove_file(lib.thumb_path(id));
                    self.thumbs.tex.remove(id);
                    self.thumbs.failed.remove(id);
                    // Re-read text excerpts too (fixes subtitles imported before Big5 support).
                    // Media items pick up the dialogue of their subtitles for search.
                    let text = lib.items.get(id).and_then(|it| match it.kind {
                        MediaKind::Video | MediaKind::Audio => lib.find_subtitle(id).and_then(|p| media::subtitle_search_text(&p)),
                        _ if it.text.is_some() => media::text_excerpt(&lib.file_path(it)),
                        _ => None,
                    });
                    if let Some(text) = text {
                        texts.push((id.clone(), text));
                    }
                }
                if let Some(lib) = &mut self.lib {
                    for (id, text) in texts {
                        if let Some(it) = lib.items.get_mut(&id) {
                            it.text = Some(text);
                        }
                        lib.touch(&id);
                    }
                }
                self.toast(t!("正在重新產生 {n} 個縮圖", n = ids.len()));
            }
            Action::DeleteSmartFolder(id) => {
                if let Some(lib) = &mut self.lib {
                    lib.delete_smart_folder(&id);
                }
                if self.view == View::Smart(id) {
                    self.view = View::All;
                }
            }
            Action::OpenConvertImages(ids) => {
                if !ids.is_empty() {
                    self.dialog = Some(Dialog::ConvertImages {
                        ids,
                        format: file_jobs::ImageExportFormat::WebP,
                        quality: 88,
                        max_edge: 0,
                    });
                }
            }
            Action::ExportInventory { ids, json } => self.export_inventory(ids, json),
            Action::OpenLibraryDialog => {
                if let Some(dir) = rfd::FileDialog::new().set_title(t!("開啟資源庫")).pick_folder() {
                    if Library::is_library(&dir) {
                        self.open_library(dir);
                    } else {
                        self.toast(t!("這個資料夾不是 OrangeLink 資源庫（找不到 library.json）"));
                    }
                }
            }
            Action::CreateLibraryDialog => {
                let Some(dir) = rfd::FileDialog::new().set_title(t!("選擇存放新資源庫的位置")).pick_folder() else {
                    return;
                };
                if Library::is_library(&dir) {
                    self.open_library(dir);
                    return;
                }
                // Use the chosen folder if empty; otherwise create a subfolder in it.
                let empty = std::fs::read_dir(&dir).map(|mut d| d.next().is_none()).unwrap_or(false);
                let root = if empty { dir } else { unique_path(&dir.join(t!("OrangeLink 資源庫"))) };
                match Library::create(&root) {
                    Ok(_) => {
                        self.open_library(root.clone());
                        self.toast(t!("已建立資源庫：{root}", root = root.display()));
                    }
                    Err(e) => self.toast(t!("建立資源庫失敗：{e}", e = format!("{:#}", e))),
                }
            }
            Action::OpenLibrary(path) => {
                if Library::is_library(&path) {
                    self.open_library(path);
                } else {
                    self.toast(t!("找不到資源庫：{n}", n = path.display()));
                    self.config.recent.retain(|p| *p != path);
                }
            }
            _ => unreachable!("routed to wrong actions handler"),
        }
    }
}
