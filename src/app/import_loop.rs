//! Background import event polling, automatic rule application, and duplicate handling.

use super::*;

/// An import under way. `App::import` is None when nothing is importing.
///
/// ```text
///   None ──start_import──▶ Some(ImportRun) ──Imported / Duplicate / Failed / Progress──▶ (counts)
///     ▲                         │ cancel: the importer stops early, still sends Finished
///     └──── Finished: toast (查看 the new items), or switching library: dropped ────┘
/// ```
/// A queued import waiting for the active `ImportRun` to finish.
pub(super) struct ImportRequest {
    pub(super) paths: Vec<PathBuf>,
    pub(super) link: bool,
    pub(super) folder: Option<String>,
    pub(super) tags: Vec<String>,
    pub(super) silent: bool,
}

pub(super) struct ImportRun {
    pub(super) rx: Receiver<ImportEvent>,
    pub(super) cancel: Arc<AtomicBool>,
    /// A watch-folder scan: reports only when something new arrived, and its
    /// progress shows only once the importer reports some.
    pub(super) silent: bool,
    /// (done, total); total 0 while the files are still being counted.
    pub(super) progress: Option<(usize, usize)>,
    pub(super) imported: usize,
    pub(super) duplicates: usize,
    pub(super) failed: usize,
    pub(super) errors: Vec<String>,
    /// Items added, for the finished toast's 查看 (not kept for watch scans).
    pub(super) new: Vec<String>,
}

/// What a file about to be imported gets related to.
pub(super) enum LinkTo {
    Item(String),
    /// Every other file imported with the same group (one download).
    Group(String),
}

pub(super) struct WebSource {
    pub(super) url: String,
    /// Library folder chosen in the browser menu.
    pub(super) folder: Option<String>,
    /// The received copy in the inbox, removed once imported.
    pub(super) temp: Option<PathBuf>,
}

impl App {
    pub fn import_running(&self) -> bool {
        self.import.is_some()
    }

    /// The import running is a watch-folder scan (it reports only what arrived).
    pub fn import_is_watch_scan(&self) -> bool {
        self.import.as_ref().is_some_and(|r| r.silent)
    }

    pub(super) fn poll_import(&mut self) {
        let Some(run) = &self.import else { return };
        let mut events: Vec<ImportEvent> = Vec::new();
        let mut lost = false;
        loop {
            match state::poll(&run.rx) {
                Reply::Pending => break,
                Reply::Done(ev) => events.push(ev),
                Reply::Lost => {
                    lost = true;
                    break;
                }
            }
        }
        let mut finished = false;
        for ev in events {
            // Events are handled one by one (`self` is needed in between), so the
            // run is looked up again for each.
            let Some(run) = self.import.as_mut() else { break };
            match ev {
                ImportEvent::Imported(mut item) => {
                    run.imported += 1;
                    if !run.silent {
                        run.new.push(item.id.clone());
                    }
                    let from = item.source.as_ref().or(item.origin.as_ref()).map(|p| importer::source_key(p));
                    let web = from.as_ref().and_then(|k| self.links.web_sources.get(k));
                    let id = web.is_some().then(|| item.id.clone());
                    if let Some(web) = web {
                        item.url = web.url.clone();
                        item.folders.extend(web.folder.clone());
                        if web.temp.is_some() {
                            item.origin = None; // only a temp file, gone after the import
                        }
                    }
                    let new_id = item.id.clone();
                    let link = from.as_ref().and_then(|k| self.links.link_to.remove(k));
                    let mut dirty = id.is_some();
                    if let Some(lib) = &mut self.lib {
                        for rule in &self.config.auto_rules {
                            if !rule.matches(&item) {
                                continue;
                            }
                            let target_folder = rule.folder_name.trim();
                            if !target_folder.is_empty() {
                                let fid = lib
                                    .meta
                                    .folders
                                    .iter()
                                    .find(|f| f.name.eq_ignore_ascii_case(target_folder))
                                    .map(|f| f.id.clone())
                                    .unwrap_or_else(|| lib.add_folder(target_folder, None));
                                if !item.folders.contains(&fid) {
                                    item.folders.push(fid);
                                    dirty = true;
                                }
                            }
                            for tag in rule.parsed_tags() {
                                if !item.tags.contains(&tag) {
                                    item.tags.push(tag);
                                    dirty = true;
                                }
                            }
                        }
                        lib.insert_item(item);
                        if dirty {
                            lib.touch(&new_id);
                        }
                        match link {
                            Some(LinkTo::Item(other)) => {
                                lib.link_items(&new_id, &other);
                            }
                            Some(LinkTo::Group(g)) => {
                                let members = self.links.groups.entry(g).or_default();
                                for m in members.iter() {
                                    lib.link_items(&new_id, m);
                                }
                                members.push(new_id);
                            }
                            None => {}
                        }
                    }
                }
                ImportEvent::Duplicate(path) => {
                    run.duplicates += 1;
                    self.file_duplicate(&path);
                }
                ImportEvent::Failed(path, err) => {
                    crate::log::error("import", format!("{}：{err}", path.display()));
                    run.failed += 1;
                    run.errors.push(format!("{}: {err}", path.display()));
                }
                ImportEvent::Progress { done, total } => run.progress = Some((done, total)),
                ImportEvent::Finished => finished = true,
            }
        }
        // The importer ended without Finished (a panic): end the import with what
        // arrived, instead of blocking every later import.
        if lost && !finished {
            crate::log::error("import", state::LOST);
            if let Some(run) = self.import.as_mut() {
                run.failed += 1;
                run.errors.push(crate::i18n::tr(state::LOST).to_string());
            }
            finished = true;
        }
        if finished {
            let Some(run) = self.import.take() else { return };
            self.links.groups.clear();
            let (ok, dup, fail) = (run.imported, run.duplicates, run.failed);
            if self.mcp.is_running() && self.config.ai_import_hint {
                self.ai_hint += ok;
            }
            if run.silent {
                if ok > 0 {
                    self.toast(t!("監看資料夾：新增 {ok} 個項目", ok));
                }
            } else {
                let cancelled = run.cancel.load(Ordering::Relaxed);
                let mut msg = t!("{cancelled}：{ok} 個新項目", cancelled = if cancelled { t!("匯入已取消") } else { t!("匯入完成") }, ok);
                if dup > 0 {
                    msg += &t!("，略過 {dup} 個重複", dup);
                }
                if fail > 0 {
                    msg += &t!("，{fail} 個失敗", fail);
                    if let Some(first) = run.errors.first() {
                        msg += &format!("\n{first}");
                    }
                }
                if ok > 0 {
                    let ids = run.new;
                    self.toast_with(
                        msg,
                        t!("查看"),
                        Action::SetView(View::Ids { label: t!("剛匯入的項目").into(), ids, groups: Vec::new(), source: IdsSource::Plain }),
                    );
                } else {
                    self.toast(msg);
                }
            }
            if let Some(next) = self.import_queue.pop_front() {
                let ctx = self.egui_ctx.clone();
                self.start_import(&ctx, next.paths, next.link, next.folder, next.tags, next.silent);
            }
        }
    }

    /// A web file already in the library still goes into the folder the user picked.
    fn file_duplicate(&mut self, path: &std::path::Path) {
        let source = importer::path_key(path).and_then(|k| self.links.web_sources.get(&k));
        let Some(folder) = source.and_then(|s| s.folder.clone()) else { return };
        let Some(lib) = &self.lib else { return };
        let Ok(hash) = crate::imaging::quick_hash(path) else { return };
        let same = |it: &Item| !crate::imaging::is_partial_hash(&hash) || crate::imaging::same_contents(&lib.file_path(it), path).unwrap_or(false);
        let found = lib.items.values().find(|it| !it.deleted && it.hash == hash && same(it)).map(|it| it.id.clone());
        if let Some(id) = found {
            self.edit_items(&[id], |it| {
                if !it.folders.contains(&folder) {
                    it.folders.push(folder.clone());
                }
            });
        }
    }
}
