//! Similarity search, exact duplicate detection, and duplicate group resolution.

use super::*;

impl App {
    /// Finds items that look like `target` (or, with None, groups of near-duplicates)
    /// by comparing perceptual hashes of their thumbnails, on a background thread.
    pub(super) fn start_similarity(&mut self, target: Option<String>) {
        let Some(lib) = &self.lib else { return };
        // Videos are also compared by three frames (with FFmpeg); missing files can't be.
        let items: Vec<crate::similarity::Source> = lib
            .items
            .values()
            .filter(|i| !i.deleted)
            .map(|i| crate::similarity::Source {
                id: i.id.clone(),
                thumb: lib.thumb_path(&i.id),
                video: (i.kind == MediaKind::Video && !lib.missing.contains(&i.id)).then(|| i.duration.map(|d| (lib.file_path(i), d))).flatten(),
            })
            .collect();
        let root = lib.root.clone();
        let ff = self.ffmpeg_dir.clone();
        let label = match &target {
            Some(id) => t!("與「{i}」相似", i = lib.items.get(id).map(|i| i.name.as_str()).unwrap_or("?")),
            None => t!("可能重複的素材").to_string(),
        };
        let limit = if target.is_some() { self.similar_near } else { self.similar_dupes };
        let ctx = self.egui_ctx.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = self.new_dup_search();
        std::thread::spawn(move || {
            // Only thumbnails new or rebuilt (and videos changed) since the last search are read.
            let hashes = crate::similarity::hashes(&root, &items, ff.as_deref(), &cancel);
            let groups = match &target {
                Some(t) => crate::similarity::near(&hashes, t, limit, 300).into_iter().collect(),
                None => crate::similarity::groups(&hashes, limit),
            };
            let _ = tx.send((label, target, groups));
            ctx.request_repaint();
        });
        self.dupes.similar_rx = Some(rx);
        self.toast(t!("正在比對相似的素材…"));
    }

    pub(super) fn poll_similarity(&mut self) {
        let Some(rx) = &self.dupes.similar_rx else { return };
        let (label, target, groups) = match state::poll(rx) {
            Reply::Pending => return,
            Reply::Done(found) => found,
            Reply::Lost => {
                self.dupes.similar_rx = None;
                return self.toast_error(t!("比對相似的素材失敗：{state}", state = crate::i18n::tr(state::LOST)));
            }
        };
        self.dupes.similar_rx = None;
        let source = IdsSource::Similar(target.clone());
        // To one item: a plain list, closest first. Across the library: groups.
        if target.is_some() {
            let ids = groups.into_iter().next().unwrap_or_default();
            self.show_results(label, if ids.len() > 1 { vec![ids] } else { Vec::new() }, source, false);
        } else {
            self.show_results(label, groups, source, true);
        }
    }

    /// Items whose files are byte for byte the same, grouped. Grouped by the
    /// content hash taken on import; a large file's hash covers only its start
    /// and end, so those groups are confirmed by comparing the files on a
    /// background thread (files that can't be read are left out).
    pub(super) fn find_exact_duplicates(&mut self) {
        let Some(lib) = &self.lib else { return };
        let mut by_hash: HashMap<&str, Vec<&Item>> = HashMap::new();
        for it in lib.items.values().filter(|i| !i.deleted && !i.hash.is_empty()) {
            by_hash.entry(it.hash.as_str()).or_default().push(it);
        }
        let mut sure: Vec<Vec<String>> = Vec::new();
        let mut check: Vec<Vec<(String, PathBuf)>> = Vec::new();
        for (hash, g) in by_hash.into_iter().filter(|(_, g)| g.len() > 1) {
            if crate::imaging::is_partial_hash(hash) {
                check.push(g.iter().map(|it| (it.id.clone(), lib.file_path(it))).collect());
            } else {
                sure.push(g.iter().map(|it| it.id.clone()).collect());
            }
        }
        if check.is_empty() {
            return self.show_results(t!("完全相同的檔案").into(), sure, IdsSource::Exact, true);
        }
        let ctx = self.egui_ctx.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = self.new_dup_search();
        std::thread::spawn(move || {
            let mut groups = sure;
            for g in check {
                groups.extend(split_by_contents(g, &cancel));
            }
            let _ = tx.send(groups);
            ctx.request_repaint();
        });
        self.dupes.exact_rx = Some(rx);
        self.toast(t!("正在比對大檔案的內容…"));
    }

    /// A fresh cancel flag for a duplicate search; the one before it is stopped.
    pub(super) fn new_dup_search(&mut self) -> Arc<AtomicBool> {
        self.cancel_dup_search();
        self.dupes.cancel = Arc::default();
        self.dupes.cancel.clone()
    }

    /// The duplicate or similarity search under way, for the status bar's jobs list.
    pub(super) fn dup_search_job(&self) -> Option<jobs::BgJob> {
        let name = if self.dupes.similar_rx.is_some() {
            t!("比對相似的素材")
        } else if self.dupes.exact_rx.is_some() {
            t!("比對大檔案的內容")
        } else {
            return None;
        };
        Some(jobs::BgJob::new(jobs::JobKind::Duplicates, name, "", None))
    }

    /// Stops the search; its result is never shown.
    pub(super) fn cancel_dup_search(&mut self) {
        self.dupes.cancel.store(true, Ordering::Relaxed);
        self.dupes.similar_rx = None;
        self.dupes.exact_rx = None;
    }

    pub(super) fn poll_exact_duplicates(&mut self) {
        let Some(rx) = &self.dupes.exact_rx else { return };
        let groups = match state::poll(rx) {
            Reply::Pending => return,
            Reply::Done(groups) => groups,
            Reply::Lost => {
                self.dupes.exact_rx = None;
                return self.toast_error(t!("找出完全相同的檔案失敗：{state}", state = crate::i18n::tr(state::LOST)));
            }
        };
        self.dupes.exact_rx = None;
        self.show_results(t!("完全相同的檔案").into(), groups, IdsSource::Exact, true);
    }

    /// Shows result groups, each led by the item to keep (highest rating, then
    /// added first), the biggest groups first. `grouped` shows them as groups.
    pub(super) fn show_results(&mut self, label: String, mut groups: Vec<Vec<String>>, source: IdsSource, grouped: bool) {
        let Some(lib) = &self.lib else { return };
        groups.retain(|g| g.len() > 1);
        if groups.is_empty() {
            self.toast(t!("{label}：沒有找到", label));
            if matches!(&self.view, View::Ids { source: s, .. } if *s == source) {
                self.view = View::Ids { label, ids: Vec::new(), groups: Vec::new(), source };
            }
            return;
        }
        if grouped {
            for g in &mut groups {
                g.sort_by_key(|id| lib.items.get(id).map(|it| (std::cmp::Reverse(it.rating), it.added_at, it.id.clone())));
            }
            groups.sort_by_key(|g| (std::cmp::Reverse(g.len()), g[0].clone()));
        }
        let total: usize = groups.iter().map(Vec::len).sum();
        self.toast(if grouped { t!("{label}：{n} 組、{total} 個項目", label, n = groups.len(), total) } else { t!("{label}：{total} 個項目", label, total) });
        let lens = if grouped { groups.iter().map(Vec::len).collect() } else { Vec::new() };
        self.view = View::Ids { label, ids: groups.concat(), groups: lens, source };
        self.selected.clear();
        self.anchor = None;
        self.caret = None;
        self.close_viewer(false);
    }

    /// The groups shown now (after filters), as lists of ids.
    pub(crate) fn result_groups(&self) -> Vec<Vec<String>> {
        self.groups.iter().map(|g| self.visible[g.range()].to_vec()).collect()
    }

    /// Keeps one item of each group and moves the rest to the trash. In a group
    /// with a selected item that one is kept, otherwise the first. With
    /// `merge`, the kept item first takes on the others' tags, folders, notes,
    /// clips, fields and use. One undo step. `only_selected`: just the groups
    /// that have a selected item.
    pub(crate) fn resolve_duplicates(&mut self, merge: bool, only_selected: bool) {
        let Some(lib) = &self.lib else { return };
        let mut new: HashMap<String, Item> = HashMap::new();
        let (mut kept, mut trashed) = (0, 0);
        for g in self.result_groups() {
            let pick = g.iter().find(|id| self.selected.contains(*id)).cloned();
            if only_selected && pick.is_none() {
                continue;
            }
            let keep = pick.unwrap_or_else(|| g[0].clone());
            let Some(mut keeper) = lib.items.get(&keep).cloned() else { continue };
            for id in g.iter().filter(|id| **id != keep) {
                let Some(other) = lib.items.get(id) else { continue };
                if merge {
                    crate::model::merge_into(&mut keeper, other);
                }
                let mut gone = other.clone();
                gone.deleted = true;
                new.insert(id.clone(), gone);
                trashed += 1;
            }
            new.insert(keep, keeper);
            kept += 1;
        }
        if new.is_empty() {
            return self.toast(t!("先在要保留的項目上點一下（每組選一個）"));
        }
        let ids: Vec<String> = new.keys().cloned().collect();
        self.edit_items(&ids, |it| {
            if let Some(n) = new.get(&it.id) {
                *it = n.clone();
            }
        });
        self.selected.clear();
        let what = if merge { t!("合併") } else { t!("保留") };
        self.toast_undo(t!("{kept} 組各{what}一個，{trashed} 個移到垃圾桶", kept, what, trashed));
    }

    /// Runs the search the results came from again (after changing the threshold).
    pub(crate) fn rerun_results(&mut self) {
        match &self.view {
            View::Ids { source: IdsSource::Similar(t), .. } => self.start_similarity(t.clone()),
            View::Ids { source: IdsSource::Exact, .. } => self.find_exact_duplicates(),
            _ => {}
        }
    }

}
