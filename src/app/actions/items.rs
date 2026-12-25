//! Item selection, metadata, folders, tags, fields, undo, clipboard, and view-filter actions.

use crate::app::*;

impl App {
    pub(super) fn apply_items(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::Click(id, mods) => self.select_click(id, mods),
            Action::SelectAll => {
                self.selected = self.visible.iter().cloned().collect();
            }
            Action::ClearSelection => {
                self.selected.clear();
                self.anchor = None;
                self.caret = None;
            }
            Action::TrashSelected => {
                let ids = self.selected_ids();
                self.edit_items(&ids, |it| it.deleted = true);
                self.selected.clear();
                self.toast_undo(t!("已將 {n} 個項目移到垃圾桶", n = ids.len()));
            }
            Action::RestoreSelected => {
                let ids = self.selected_ids();
                self.edit_items(&ids, |it| it.deleted = false);
                self.selected.clear();
                self.toast(t!("已還原 {n} 個項目", n = ids.len()));
            }
            Action::ConfirmDeleteForever => {
                let ids = self.selected_ids();
                if !ids.is_empty() {
                    self.dialog = Some(Dialog::Confirm {
                        message: self.delete_message(&ids),
                        on_yes: Confirmed::DeleteForever(ids),
                    });
                }
            }
            Action::ConfirmEmptyTrash => {
                let n = self.lib.as_ref().map(|l| l.items.values().filter(|i| i.deleted).count()).unwrap_or(0);
                if n > 0 {
                    self.dialog = Some(Dialog::Confirm {
                        message: t!("清空垃圾桶？{n} 個項目將被永久刪除，無法復原。", n),
                        on_yes: Confirmed::EmptyTrash,
                    });
                }
            }
            Action::AddToFolder(ids, folder) => {
                let name = self.lib.as_ref().and_then(|l| l.folder_name(&folder)).unwrap_or_default().to_string();
                self.edit_items(&ids, |it| {
                    if !it.folders.contains(&folder) {
                        it.folders.push(folder.clone());
                    }
                });
                self.toast_undo(t!("已將 {n} 個項目加入「{name}」", n = ids.len(), name));
            }
            Action::RemoveFromFolder(ids, folder) => {
                let name = self.lib.as_ref().and_then(|l| l.folder_name(&folder)).unwrap_or_default().to_string();
                self.edit_items(&ids, |it| it.folders.retain(|f| *f != folder));
                self.toast_undo(t!("已將 {n} 個項目移出「{name}」", n = ids.len(), name));
            }
            Action::AddTag(ids, tag) => {
                let tag = tag.trim().to_string();
                if tag.is_empty() {
                    return;
                }
                self.edit_items(&ids, |it| {
                    if !it.tags.contains(&tag) {
                        it.tags.push(tag.clone());
                    }
                });
                if ids.len() > 1 {
                    self.toast_undo(t!("已為 {n} 個項目加上標籤「{tag}」", n = ids.len(), tag));
                }
            }
            Action::RemoveTag(ids, tag) => {
                self.edit_items(&ids, |it| it.tags.retain(|t| *t != tag));
            }
            Action::SetRating(ids, rating) => {
                self.edit_items(&ids, |it| it.rating = rating);
                if ids.len() > 1 {
                    let what = if rating == 0 { t!("清除了評分").to_string() } else { t!("評為 {stars}", stars = "★".repeat(rating as usize)) };
                    self.toast_undo(t!("已將 {n} 個項目{what}", n = ids.len(), what));
                }
            }
            Action::ToastButton(id) => {
                if let Some(i) = self.toast.list.iter().position(|t| t.id == id) {
                    let toast = self.toast.list.remove(i);
                    if let Some((_, action)) = toast.action {
                        self.apply(ctx, action);
                    }
                }
            }
            Action::UndoAi { first, last } => self.undo_ai(first, last, false),
            Action::UndoStep(seq) => {
                // A structural edit this frame is a later change than `seq`.
                self.track_structure();
                if self.edits.undo.last().is_some_and(|s| s.seq == seq) {
                    self.restore_items(false);
                } else {
                    self.toast(t!("之後又有其他修改；請用 Ctrl+Z 逐步復原"));
                }
            }
            Action::CopyPaths(ids) => {
                let paths: Vec<String> = ids.iter().filter_map(|id| self.item_path(id)).map(|p| p.display().to_string()).collect();
                if !paths.is_empty() {
                    ctx.copy_text(paths.join("\r\n"));
                    self.toast(if paths.len() > 1 { t!("已複製 {n} 個檔案路徑", n = paths.len()) } else { t!("已複製檔案路徑").to_string() });
                }
            }
            Action::StartRename(id, in_inspector) => {
                if let Some(it) = self.lib.as_ref().and_then(|l| l.items.get(&id)) {
                    *self.renaming.borrow_mut() = Some(InlineEdit::new(id.clone(), it.name.clone(), in_inspector));
                    if !in_inspector {
                        self.scroll_to = Some(id);
                    }
                }
            }
            Action::RenameItem(id, name) => {
                let name = name.trim().to_string();
                let changed = self.lib.as_ref().and_then(|l| l.items.get(&id)).is_some_and(|it| it.name != name);
                if !name.is_empty() && changed {
                    self.edit_items(&[id], |it| it.name = name.clone());
                }
            }
            Action::CopyFiles => {
                let paths = self.selected_paths();
                if crate::clipboard::copy_files(&paths) {
                    self.mark_used(&self.selected_ids());
                    self.toast(t!("已複製 {n} 個檔案，可在檔案總管或其他程式貼上", n = paths.len()));
                }
            }
            Action::Paste => {
                let files = crate::clipboard::read_files();
                if !files.is_empty() {
                    self.apply(ctx, Action::ImportPaths(files));
                } else if let Some(lib) = &self.lib {
                    // Pasted images live in the library's inbox and are copied in like any file.
                    let inbox = lib.root.join("pasted");
                    match crate::clipboard::save_clipboard_image(&inbox) {
                        Some(path) => self.apply(ctx, Action::StartImport { paths: vec![path], link: false }),
                        None => self.toast(t!("剪貼簿裡沒有檔案或圖片")),
                    }
                }
            }
            Action::LinkItems(ids) => {
                let n = ids.len();
                if n < 2 {
                    return;
                }
                self.edit_items(&ids, |it| {
                    for other in &ids {
                        if *other != it.id && !it.links.contains(other) {
                            it.links.push(other.clone());
                        }
                    }
                });
                self.toast(t!("已將 {n} 個素材互相關聯", n));
            }
            Action::UnlinkItems(a, b) => {
                self.edit_items(&[a.clone(), b.clone()], |it| it.links.retain(|l| *l != a && *l != b));
            }
            Action::GoToItem(id) => {
                if self.viewer.is_some() {
                    self.open_viewer_at(id);
                    return;
                }
                self.show_in_grid(&id);
                self.selected = [id.clone()].into_iter().collect();
                self.anchor = Some(id.clone());
                self.scroll_to = Some(id);
            }
            Action::NewTagGroup(tag) => {
                self.dialog = Some(Dialog::TagGroupName { rename: None, name: String::new(), tag });
            }
            Action::RenameTagGroup(id) => {
                let name = self
                    .lib
                    .as_ref()
                    .and_then(|l| l.meta.tag_groups.iter().find(|g| g.id == id))
                    .map(|g| g.name.clone())
                    .unwrap_or_default();
                self.dialog = Some(Dialog::TagGroupName { rename: Some(id), name, tag: None });
            }
            Action::DeleteTagGroup(id) => {
                if let Some(lib) = &mut self.lib {
                    lib.delete_tag_group(&id);
                }
            }
            Action::ToggleTagGroup(id) => {
                if let Some(lib) = &mut self.lib {
                    lib.toggle_tag_group(&id);
                }
            }
            Action::SetTagGroup(tag, group) => {
                if let Some(lib) = &mut self.lib {
                    lib.set_tag_group(&tag, group.as_deref());
                }
            }
            Action::Undo => self.restore_items(false),
            Action::Redo => self.restore_items(true),
            Action::ClearAiHint => self.ai_hint = 0,
            Action::ToggleSection(key) => {
                let list = &mut self.config.collapsed_sections;
                match list.iter().position(|k| *k == key) {
                    Some(i) => {
                        list.remove(i);
                    }
                    None => list.push(key),
                }
                self.config.save();
            }
            Action::FocusTagInput => self.focus_tag = true,
            Action::CopyMeta(id) => {
                let Some(it) = self.lib.as_ref().and_then(|l| l.items.get(&id)) else { return };
                let copy = MetaCopy::of(it);
                let msg = t!("已複製 {tags} 個標籤、{folders} 個資料夾、{fields} 個欄位", tags = copy.tags.len(), folders = copy.folders.len(), fields = copy.fields.len());
                self.meta_clipboard = Some(copy);
                self.toast(msg);
            }
            Action::PasteMeta(ids) => {
                let Some(copy) = self.meta_clipboard.clone() else { return };
                let n = self.paste_meta(&ids, &copy);
                self.toast(t!("已套用到 {n} 個項目", n));
            }
            Action::NavBack => self.go_back(),
            Action::NavForward => self.go_forward(),
            Action::SetField(ids, name, value) => {
                let value = value.trim().to_string();
                // A new field and its values are one undo step: a single Ctrl+Z
                // takes both back, values first, never the field before its values.
                self.track_structure();
                let Some(lib) = &mut self.lib else { return };
                let meta_before = lib.meta.clone();
                let before: Vec<Item> = ids.iter().filter_map(|id| lib.items.get(id).cloned()).collect();
                lib.add_field(&name);
                for id in &ids {
                    if let Some(it) = lib.items.get_mut(id) {
                        if value.is_empty() {
                            it.fields.remove(&name);
                        } else {
                            it.fields.insert(name.clone(), value.clone());
                        }
                        lib.touch(id);
                    }
                }
                let meta = (!meta_before.same_structure(&lib.meta)).then_some(meta_before);
                self.edits.meta_seen = Some((lib.meta_rev, lib.meta.clone()));
                if !before.is_empty() || meta.is_some() {
                    self.push_undo(super::undo::UndoStep { seq: 0, time: self.now, items: before, meta });
                }
            }
            Action::FieldSmartFolder(name, value) => {
                let Some(lib) = &mut self.lib else { return };
                let key = name.replace(char::is_whitespace, "");
                // Search terms split on spaces, so match the first word of the value.
                let word = value.split_whitespace().next().unwrap_or_default();
                let filter = SavedFilter { search: format!("{key}:{word}"), ..Default::default() };
                let label = if word.is_empty() { t!("{name}：已填寫", name) } else { t!("{name}：{value}", name, value) };
                let id = lib.add_smart_folder(&label, filter, None, false);
                self.view = View::Smart(id);
                self.toast(t!("已建立智慧資料夾「{label}」", label));
            }
            Action::NewField => self.dialog = Some(Dialog::FieldName { rename: None, name: String::new() }),
            Action::RenameField(name) => self.dialog = Some(Dialog::FieldName { rename: Some(name.clone()), name }),
            Action::ConfirmDeleteField(name) => {
                let used = self.lib.as_ref().map_or(0, |l| l.items.values().filter(|i| i.fields.contains_key(&name)).count());
                self.dialog = Some(Dialog::Confirm {
                    message: t!("刪除欄位「{name}」？{used} 個項目上的這個欄位內容會一併清除。", name, used),
                    on_yes: Confirmed::DeleteField(name),
                });
            }
            Action::SetFolderColor(id, color) => {
                if let Some(lib) = &mut self.lib {
                    lib.set_folder_color(&id, color);
                }
            }
            Action::ToggleFolder(id) => {
                if let Some(lib) = &mut self.lib {
                    lib.toggle_folder_collapsed(&id);
                }
            }
            Action::MoveFolder(id, parent) => {
                if let Some(lib) = &mut self.lib {
                    if !lib.move_folder(&id, parent) {
                        self.toast(t!("不能把資料夾移到它自己的子資料夾裡"));
                    }
                }
            }
            Action::BatchRename(ids) => {
                if !ids.is_empty() {
                    self.dialog = Some(Dialog::BatchRename {
                        ids,
                        pattern: "{name}_{n}".into(),
                        start: 1,
                        find: String::new(),
                        replace: String::new(),
                    });
                }
            }
            Action::SetView(view) => {
                self.view = view;
                self.selected.clear();
                self.anchor = None;
                self.caret = None;
                self.close_viewer(false);
            }
            Action::ToggleTagFilter(tag) => {
                if let Some(i) = self.tag_filter.iter().position(|t| *t == tag) {
                    self.tag_filter.remove(i);
                } else {
                    self.tag_filter.push(tag);
                }
            }
            Action::SetColorFilter(c) => self.color_filter = c,
            Action::NewFolder(parent) => {
                self.dialog = Some(Dialog::FolderName { parent, rename: None, name: String::new() });
            }
            Action::RenameFolder(id) => {
                let name = self.lib.as_ref().and_then(|l| l.folder_name(&id)).unwrap_or_default().to_string();
                self.dialog = Some(Dialog::FolderName { parent: None, rename: Some(id), name });
            }
            Action::ConfirmDeleteFolder(id) => {
                let name = self.lib.as_ref().and_then(|l| l.folder_name(&id)).unwrap_or_default().to_string();
                self.dialog = Some(Dialog::Confirm {
                    message: t!("刪除資料夾「{name}」及其子資料夾？裡面的圖片仍會保留在資源庫中。", name),
                    on_yes: Confirmed::DeleteFolder(id),
                });
            }
            Action::RenameTag(tag) => {
                self.dialog = Some(Dialog::TagRename { name: tag.clone(), old: tag });
            }
            Action::ConfirmDeleteTag(tag) => {
                self.dialog = Some(Dialog::Confirm {
                    message: t!("從所有項目移除標籤「{tag}」？", tag),
                    on_yes: Confirmed::DeleteTag(tag),
                });
            }
            _ => unreachable!("routed to wrong actions handler"),
        }
    }
}
