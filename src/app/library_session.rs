//! Library opening, switching, background job teardown, and viewer reset helpers.

use super::*;

impl App {
    /// `poll_library_loading` finishes the switch.
    /// Saves the current library first. If that fails, or background work for
    /// it is still running, the switch waits for the user to choose between
    /// staying and switching anyway.
    pub(super) fn open_library(&mut self, path: PathBuf) {
        let mut parts = Vec::new();
        if let Some(lib) = &mut self.lib {
            if let Err(e) = lib.flush() {
                crate::log::error("save", format!("切換資源庫前儲存失敗：{e:#}"));
                parts.push(t!("目前資源庫有修改沒能儲存：\n{e}\n切換後沒存到的修改會遺失；留下來的話程式會繼續自動重試儲存。", e = format!("{:#}", e)));
            } else {
                lib.backup_if_changed(std::time::Duration::ZERO);
                lib.flush_items_cache();
            }
            if self.lib_loading.is_none() {
                let jobs = self.library_jobs();
                if !jobs.is_empty() {
                    let list: String = jobs.iter().map(|j| t!("\n・{job}", job = j)).collect();
                    parts.push(t!("這個資源庫還有工作在進行：{list}\n切換會取消這些工作，結果不會寫進另一個資源庫。", list));
                }
            }
        }
        if parts.is_empty() {
            return self.switch_library(path);
        }
        self.dialog = Some(Dialog::Confirm {
            message: t!("{n}\n\n按「確定」仍要開啟另一個資源庫，按「取消」留在目前的資源庫。", n = parts.join("\n\n")),
            on_yes: Confirmed::SwitchLibrary(path),
        });
    }

    /// Work started for the open library whose result would be written back
    /// into it, named for the switch prompt.
    pub(super) fn library_jobs(&self) -> Vec<String> {
        let mut jobs = Vec::new();
        if self.import.is_some() {
            jobs.push(t!("匯入").to_string());
        }
        if let Some(job) = self.ytdlp_job() {
            jobs.push(job.name);
        } else if !self.yt.pending_import.is_empty() {
            jobs.push(t!("匯入 yt-dlp 下載的檔案").to_string());
        }
        if let Some(job) = self.whisper_job() {
            jobs.push(job.name);
        }
        if let Some(job) = self.loudness_job() {
            jobs.push(job.name);
        }
        if let Some(job) = self.stream_job() {
            let left = self.stream.queue.len();
            jobs.push(if left > 0 { t!("{job}（還有 {left} 個）", job = job.name, left) } else { job.name });
        }
        if let Some(job) = self.extension_job() {
            jobs.push(job.name);
        }
        if self.clips.rx.is_some() {
            let left = self.clips.queue.len();
            jobs.push(if left > 0 { t!("輸出片段（還有 {left} 個等待中）", left) } else { t!("輸出片段").to_string() });
        }
        if !self.files.captures.is_empty() {
            jobs.push(t!("擷取畫面").to_string());
        }
        if self.integrity.is_some() {
            jobs.push(t!("檢查資源庫").to_string());
        }
        if self.dupes.similar_rx.is_some() || self.dupes.exact_rx.is_some() {
            jobs.push(t!("找出重複／相似").to_string());
        }
        jobs
    }

    /// Stops the work tied to the library being closed and drops its results,
    /// so nothing finished later lands in the next library by id. Files already
    /// written stay in the old library's folder. The subtitle index restarts
    /// for the new library once it is open.
    pub(super) fn stop_library_jobs(&mut self) {
        self.lib_epoch = self.lib_epoch.wrapping_add(1);
        let mut stopped = self.library_jobs();
        if let Some(run) = self.import.take() {
            run.cancel.store(true, Ordering::Relaxed);
        }
        self.import_queue.clear();
        self.cancel_ytdlp();
        self.yt.pending_import.clear();
        self.drop_whisper();
        self.cancel_loudness();
        self.cancel_stream();
        self.cancel_extensions();
        self.signals = None;
        self.pending_media = None;
        self.cancel_clip_queue();
        self.clips.rx = None;
        self.clips.current = None;
        self.cancel_dup_search();
        // A frame for this library must not be imported into the next one.
        self.cancel_file_jobs(jobs::JobKind::Capture);
        self.files.captures.clear();
        self.compare = None;
        self.cancel_integrity();
        if let Some(job) = self.subtitle_index.take() {
            job.cancel.store(true, Ordering::Relaxed);
        }
        if !stopped.is_empty() {
            stopped.dedup();
            crate::log::info("library", format!("切換資源庫，已取消：{}", stopped.join("、")));
        }
    }

    /// Opens the library used last, if it is still there; returns its path.
    pub(super) fn open_last_library(&mut self) -> Option<PathBuf> {
        let path = self.config.last_library.clone().filter(|p| Library::is_library(p))?;
        self.open_library(path.clone());
        Some(path)
    }

    /// Opens `path` without saving the current library.
    pub(super) fn switch_library(&mut self, path: PathBuf) {
        self.stop_library_jobs();
        self.auto_rules_preview = None;
        self.viewer_lut_tex = None;
        self.viewer_lut_rx = None;
        self.lut_items_cache = (u64::MAX, Vec::new());
        self.lib = None;
        self.lib_lock = None;
        let (tx, rx) = std::sync::mpsc::channel();
        let p = path.clone();
        let ctx = self.egui_ctx.clone();
        std::thread::spawn(move || {
            let opened = LibraryLock::acquire(&p).and_then(|lock| Ok((Library::open(&p)?, lock)));
            let _ = tx.send(opened);
            ctx.request_repaint();
        });
        self.lib_loading = Some((path, rx));
    }

    /// Tears down the active preview/studio cleanly so Media Foundation / PDF
    /// background threads exit, textures are released, and no stale audio plays.
    pub(super) fn close_viewer(&mut self, scroll_back: bool) {
        if let Some(v) = self.viewer.take() {
            if scroll_back {
                self.scroll_to = Some(v.id);
            }
        }
        self.full.close();
        self.pdf = None;
        self.slideshow = None;
        self.player = None;
        self.subs = None;
        self.signals = None;
        self.viewer_loading = None;
        self.viewer_start = None;
        self.viewer_lut_tex = None;
        self.viewer_lut_rx = None;
        self.clear_studio();
    }

    /// Workbench state that belongs to the item in the preview: the in/out
    /// marks, the 9:16 frame, the clip list's selection, the timeline thumbnails.
    pub(super) fn clear_studio(&mut self) {
        self.mark = (None, None);
        self.crop_frame = None;
        self.crop_drag_before = None;
        self.seek_flash = None;
        self.clip_ui = ClipUi::default();
        self.viewer_tags_open = false;
        self.text_cues_cache = None;
        self.signal_plot_cache.clear();
        self.scrub.clear();
        self.audio_track = 0;
        self.audio_tracks.clear();
        self.audio_tracks_rx = None;
    }

    pub(super) fn poll_library_loading(&mut self) {
        let Some((_, rx)) = &self.lib_loading else { return };
        let result = match state::poll(rx) {
            Reply::Pending => return,
            Reply::Done(result) => result,
            // Opening panicked: say so instead of showing 正在開啟 forever.
            Reply::Lost => Err(anyhow::anyhow!(crate::i18n::tr(state::LOST))),
        };
        let Some((path, _)) = self.lib_loading.take() else { return };
        match result {
            Ok((lib, lock)) => {
                self.close_viewer(false);
                self.lib = Some(lib);
                self.lib_lock = lock;
                // Step numbers keep counting: a 復原 on a toast or in the AI log
                // from the last library must not match a step made in this one.
                self.edits = undo::Edits { seq: self.edits.seq, ..Default::default() };
                self.ai_log.clear();
                self.visible_key = None;
                self.smart_counts = (u64::MAX, HashMap::new());
                self.sidebar_cache.borrow_mut().0 = None;
                self.format_cache.borrow_mut().0 = None;
                *self.search_index.borrow_mut() = filter::SearchIndex::default();
                self.clear_history();
                self.watch.last_scan = f64::NEG_INFINITY;
                self.watch.scan_queue.clear();
                self.watch.ready.clear();
                self.thumbs.tex.clear();
                self.thumbs.pending.clear();
                self.thumbs.failed.clear();
                self.full.clear();
                self.pins.clear();
                self.view = View::All;
                self.selected.clear();
                self.anchor = None;
                self.caret = None;
                self.search.clear();
                self.tag_filter.clear();
                self.ext_filter.clear();
                self.min_rating = 0;
                self.color_filter = None;
                self.orientation_filter = None;
                self.field_filter = None;
                self.field_filter_draft = (String::new(), String::new());
                self.filter_open = false;
                self.syntax_open = false;
                self.field_drafts.clear();
                *self.renaming.borrow_mut() = None;
                self.save_error = None;
                self.config.remember(&path);
                self.config.save();
                let unreadable = self.lib.as_ref().map_or(0, |l| l.unreadable.len());
                if unreadable > 0 {
                    self.toast(t!("有 {unreadable} 個素材讀取失敗，可在狀態列查看或從備份還原", unreadable));
                }
                if let Some(note) = self.lib.as_mut().and_then(|l| l.recovered.take()) {
                    self.toast_error(note);
                }
                self.start_subtitle_index();
                if let Some((_, paths)) = self.pending_import.take_if(|(lib, _)| *lib == path) {
                    self.act(Action::ImportPaths(paths));
                }
            }
            Err(e) => {
                crate::log::error("library", format!("無法開啟資源庫 {}：{e:#}", path.display()));
                self.toast(t!("無法開啟資源庫：{e}", e = format!("{:#}", e)));
            }
        }
    }
}
