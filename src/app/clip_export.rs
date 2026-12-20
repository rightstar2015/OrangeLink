//! Clip export, multi-clip merge export, and background export queue management.

use super::*;

struct TempFileGuard(Option<PathBuf>);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

impl App {
    /// Encodes a marked clip to `captures/` on a background thread; it is imported when done.
    /// The export preset at `index` in the settings.
    pub(super) fn export_preset(&self, index: usize) -> Option<crate::config::ExportPreset> {
        self.config.export_presets.get(index).cloned()
    }

    pub(super) fn remember_export_preset(&mut self, name: &str) {
        if self.config.last_export_preset.as_deref() != Some(name) {
            self.config.last_export_preset = Some(name.to_string());
            self.config.save();
        }
    }

    pub(super) fn selected_audio_track_for(&self, id: &str) -> Option<usize> {
        if self.viewer.as_ref().is_some_and(|v| v.id == id) && self.audio_tracks.len() > 1 {
            Some(self.audio_track)
        } else {
            None
        }
    }

    pub(super) fn export_clip(&mut self, id: &str, cid: &str, preset: crate::config::ExportPreset) {
        let track = self.selected_audio_track_for(id);
        self.export_clip_with_track(id, cid, preset, track);
    }

    pub(super) fn export_clip_with_track(&mut self, id: &str, cid: &str, preset: crate::config::ExportPreset, audio_track: Option<usize>) {
        if self.clips.rx.is_some() {
            self.clips.queue.push_back((id.to_string(), cid.to_string(), preset, audio_track));
            self.toast(t!("已加入輸出佇列（{n} 個等待中）", n = self.clips.queue.len()));
            return;
        }
        let (Some(lib), Some(ff)) = (&self.lib, self.ffmpeg_dir.clone()) else {
            self.toast(t!("需要 FFmpeg 才能輸出片段"));
            return;
        };
        let Some((it, c)) = lib.items.get(id).and_then(|it| Some((it, it.clips.iter().find(|c| c.id == cid)?))) else {
            return self.toast(t!("要輸出的片段已經被刪除"));
        };
        let dir = preset.folder.clone().unwrap_or_else(|| lib.root.join("captures"));
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return self.toast(t!("無法建立輸出資料夾 {dir}：{e}", dir = dir.display(), e));
        }
        let video = it.kind == MediaKind::Video;
        let vertical = preset.shape == crate::config::ExportShape::Vertical;
        let crop = (vertical && video).then(|| crop_9x16(it.width, it.height, c.crop_x.unwrap_or(0.5))).flatten();
        // Burnt-in subtitles and/or live-chat overlay are read, parsed, and written on the worker thread.
        let mut note = "";
        let need_overlay = (preset.subtitles || preset.chat_overlay) && video && matches!(preset.shape, crate::config::ExportShape::Original | crate::config::ExportShape::Vertical);
        let sub_path = (need_overlay && preset.subtitles).then(|| lib.find_subtitle(id)).flatten();
        let chat_path = (need_overlay && preset.chat_overlay).then(|| it.chat_file()).flatten();
        let overlay_res = if crop.is_some() || (vertical && preset.full_hd) { crate::export::SHORTS } else { (it.width, it.height) };
        let cfg = &self.config;
        let burn_style = crate::export::BurnStyle {
            font: cfg.burn_font.clone(),
            size: cfg.burn_size,
            margin: cfg.burn_margin,
            outline: cfg.burn_outline,
            preset: cfg.burn_preset,
        };
        let mut job = crate::export::Export {
            input: lib.file_path(it),
            start: c.start,
            end: c.end,
            video,
            src_ext: it.ext.clone(),
            crop,
            preset,
            subtitles: None,
            audio_track,
        };
        // Written before with this preset: said, and written again (a new name).
        if let Some(prev) = c.exported_with(&job.preset.name) {
            note = if prev.path.is_file() { t!("（這個片段之前已經用這個預設組輸出過，會另存一份）") } else { note };
        }
        self.clips.current = Some((id.to_string(), cid.to_string(), job.preset.name.clone()));
        let suffix = if job.vertical() { "_9x16" } else { "" };
        let out = unique_path(&dir.join(format!("{}_{}{suffix}.{}", sanitize_file_name(&it.name), sanitize_file_name(&c.name), job.ext())));
        let name = c.name.clone();
        if job.preset.import {
            self.links.clips.insert(out.clone(), id.to_string());
        }
        let encoder = self.config.video_encoder;
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.egui_ctx.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.clips.cancel = cancel.clone();
        let progress = Arc::new(std::sync::atomic::AtomicU32::new(0));
        self.clips.progress = progress.clone();
        std::thread::spawn(move || {
            let mut overlay_note: &'static str = "";
            let mut _temp_sub = TempFileGuard(None);
            if need_overlay {
                let cues = sub_path
                    .as_deref()
                    .and_then(|p| media::read_text(p, 16 << 20))
                    .map(|t| media::parse_cues(&t))
                    .unwrap_or_default();
                let chat_msgs = chat_path
                    .as_deref()
                    .map(|p| crate::ytdlp::chat_messages_in_range(p, job.start, job.end))
                    .unwrap_or_default();
                match crate::export::ass_with_chat(&cues, &chat_msgs, job.start, job.end, overlay_res, &burn_style) {
                    Some(text) => {
                        let file = std::env::temp_dir().join(format!("orangelink-sub-{}.ass", crate::model::new_id()));
                        match std::fs::write(&file, text) {
                            Ok(()) => {
                                _temp_sub = TempFileGuard(Some(file.clone()));
                                job.subtitles = Some(file);
                            }
                            Err(e) => {
                                let _ = tx.send(Err(t!("無法寫入暫存字幕檔：{e}", e)));
                                ctx.request_repaint();
                                return;
                            }
                        }
                    }
                    None if job.preset.subtitles && cues.is_empty() && !job.preset.chat_overlay => {
                        overlay_note = t!("（找不到字幕，輸出不含字幕的版本；可以先「產生字幕」）");
                    }
                    None if job.preset.subtitles => overlay_note = t!("（這段沒有字幕）"),
                    None => overlay_note = t!("（這段沒有聊天室訊息）"),
                }
            }
            let result = crate::export::run(&ff, encoder, &job, &out, &cancel, &progress).map(|enc| (out, job.preset.import, enc, overlay_note));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.clips.rx = Some(rx);
        self.toast(t!("正在輸出片段「{name}」…{note}", name, note));
    }

    pub(super) fn export_merged_clips(&mut self, id: &str, cids: Vec<String>, preset: crate::config::ExportPreset) {
        if self.clips.rx.is_some() {
            return self.toast(t!("另一個片段輸出正在進行中，請等完成後再合併輸出"));
        }
        let (Some(lib), Some(ff)) = (&self.lib, self.ffmpeg_dir.clone()) else {
            return self.toast(t!("需要 FFmpeg 才能輸出片段"));
        };
        let Some(it) = lib.items.get(id) else {
            return self.toast(t!("要輸出的片段已經被刪除"));
        };
        let mut chosen: Vec<&crate::model::Clip> = it.clips.iter().filter(|c| cids.contains(&c.id)).collect();
        chosen.sort_by(|a, b| a.start.total_cmp(&b.start));
        if chosen.len() < 2 {
            return self.toast(t!("至少需要 2 個片段才能合併輸出"));
        }
        let dir = preset.folder.clone().unwrap_or_else(|| lib.root.join("captures"));
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return self.toast(t!("無法建立輸出資料夾 {dir}：{e}", dir = dir.display(), e));
        }
        let video = it.kind == MediaKind::Video;
        let vertical = preset.shape == crate::config::ExportShape::Vertical;
        let segments: Vec<crate::export::MergeSegment> = chosen
            .iter()
            .map(|c| {
                let crop = (vertical && video).then(|| crop_9x16(it.width, it.height, c.crop_x.unwrap_or(0.5))).flatten();
                crate::export::MergeSegment { start: c.start, end: c.end, crop }
            })
            .collect();
        let n = segments.len();
        let audio_track = self.selected_audio_track_for(id);
        let job = crate::export::MergeExport {
            input: lib.file_path(it),
            segments,
            video,
            src_ext: it.ext.clone(),
            preset,
            audio_track,
        };
        let suffix = if video && vertical { "_9x16" } else { "" };
        let out = unique_path(&dir.join(format!("{}_merged_{n}clips{suffix}.{}", sanitize_file_name(&it.name), job.ext())));
        if job.preset.import {
            self.links.clips.insert(out.clone(), id.to_string());
        }
        let encoder = self.config.video_encoder;
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.egui_ctx.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.clips.cancel = cancel.clone();
        let progress = Arc::new(std::sync::atomic::AtomicU32::new(0));
        self.clips.progress = progress.clone();
        self.clips.current = None;
        std::thread::spawn(move || {
            let result = crate::export::run_merge(&ff, encoder, &job, &out, &cancel, &progress).map(|enc| (out, job.preset.import, enc, ""));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.clips.rx = Some(rx);
        self.toast(t!("正在合併輸出 {n} 個片段…", n));
    }

    pub(super) fn poll_clip_export(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.clips.rx else { return };
        let result = match state::poll(rx) {
            Reply::Pending => return,
            Reply::Done(result) => result,
            // The next clip in the queue still goes.
            Reply::Lost => Err(crate::i18n::tr(state::LOST).to_string()),
        };
        self.clips.rx = None;
        let current = self.clips.current.take();
        match result {
            Ok((path, import, encoder, overlay_note)) => {
                crate::log::info("clip", format!("{}（{encoder}）", path.display()));
                if let Some((id, cid, preset)) = current {
                    self.record_clip_export(&id, &cid, preset, path.clone());
                }
                if import {
                    // Related to the item it was cut from, once imported.
                    if let (Some(src), Some(key)) = (self.links.clips.remove(&path), importer::path_key(&path)) {
                        self.links.link_to.insert(key, LinkTo::Item(src));
                    }
                    let msg = if overlay_note.is_empty() {
                        t!("片段輸出完成，匯入中").to_string()
                    } else {
                        format!("{}{overlay_note}", t!("片段輸出完成，匯入中"))
                    };
                    self.toast_with(msg, t!("在檔案總管中顯示"), Action::RevealPath(path.clone()));
                    self.start_import(ctx, vec![path], false, None, Vec::new(), false);
                } else {
                    let msg = if overlay_note.is_empty() {
                        t!("片段輸出完成").to_string()
                    } else {
                        format!("{}{overlay_note}", t!("片段輸出完成"))
                    };
                    self.toast_with(msg, t!("在檔案總管中顯示"), Action::RevealPath(path));
                }
            }
            Err(e) if e == crate::export::CANCELLED => self.toast(t!("已取消輸出片段")),
            Err(e) => self.toast_error(t!("輸出片段失敗：{e}", e)),
        }
        // A clip that can't start (deleted, its folder can't be made) says so and
        // the next one goes; nothing else would start the rest of the queue.
        while self.clips.rx.is_none() {
            let Some((id, cid, preset, audio_track)) = self.clips.queue.pop_front() else { break };
            self.export_clip_with_track(&id, &cid, preset, audio_track);
        }
    }

    /// Notes on the clip that it was written to `path` (not an undo step: the
    /// file is there whatever is undone).
    pub(super) fn record_clip_export(&mut self, id: &str, cid: &str, preset: String, path: PathBuf) {
        let Some(lib) = &mut self.lib else { return };
        let Some(c) = lib.items.get_mut(id).and_then(|it| it.clips.iter_mut().find(|c| c.id == cid)) else { return };
        c.exported.push(crate::model::ClipExport { at: chrono::Utc::now().timestamp(), preset, path });
        // A clip exported many times keeps its last 20.
        if c.exported.len() > 20 {
            c.exported.remove(0);
        }
        lib.touch(id);
    }

    /// The clip export under way, for the status bar's jobs list.
    pub(super) fn clip_export_job(&self) -> Option<jobs::BgJob> {
        self.clips.rx.as_ref()?;
        let left = self.clips.queue.len();
        let detail = if left > 0 { t!("還有 {left} 個等待中", left) } else { t!("FFmpeg 處理中").to_string() };
        let done = f32::from_bits(self.clips.progress.load(Ordering::Relaxed));
        Some(jobs::BgJob::new(jobs::JobKind::ClipExport, t!("輸出片段"), detail, Some(done)))
    }

    /// Stops the clip being written and drops the ones waiting.
    /// On closing: cancels the jobs that run other programs (FFmpeg, curl,
    /// yt-dlp) and waits up to `within` for their threads to end them. A program
    /// left running would keep its files open after OrangeLink is gone.
    pub(super) fn stop_programs(&mut self, within: std::time::Duration) {
        self.cancel_imports();
        self.cancel_ytdlp();
        self.cancel_whisper();
        self.cancel_model_download();
        self.cancel_clip_queue();
        self.cancel_dup_search();
        self.cancel_file_jobs(jobs::JobKind::Capture);
        self.cancel_file_jobs(jobs::JobKind::FileCopy);
        let end = std::time::Instant::now() + within;
        while !(self.clips.rx.as_ref().is_none_or(state::ended) && self.whisper_programs_ended()) {
            if std::time::Instant::now() >= end {
                crate::log::error("exit", "背景工作沒有在時限內結束");
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    pub(super) fn cancel_clip_queue(&mut self) {
        self.clips.queue.clear();
        self.clips.cancel.store(true, Ordering::Relaxed);
    }

    pub fn clip_exporting(&self) -> bool {
        self.clips.rx.is_some()
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_audio_track_only_applies_to_open_multitrack_viewer_item() {
        let mut app = App::with_config(&egui::Context::default(), Config::default());
        assert_eq!(app.selected_audio_track_for("a"), None);
        app.viewer = Some(Viewer::new("a".into()));
        app.audio_track = 2;
        assert_eq!(app.selected_audio_track_for("a"), None, "single/unknown track count");
        app.audio_tracks = vec![
            crate::media::AudioTrackInfo { index: 0, codec: "aac".into(), channels: 2, title: String::new() },
            crate::media::AudioTrackInfo { index: 1, codec: "aac".into(), channels: 2, title: String::new() },
            crate::media::AudioTrackInfo { index: 2, codec: "aac".into(), channels: 2, title: String::new() },
        ];
        assert_eq!(app.selected_audio_track_for("a"), Some(2));
        assert_eq!(app.selected_audio_track_for("b"), None);
    }

    #[test]
    fn temp_file_guard_deletes_file_on_drop_and_panic() {
        let p1 = std::env::temp_dir().join(format!("orangelink-guard-drop-{}.ass", crate::model::new_id()));
        std::fs::write(&p1, "x").unwrap();
        {
            let _g = TempFileGuard(Some(p1.clone()));
            assert!(p1.exists());
        }
        assert!(!p1.exists());

        let p2 = std::env::temp_dir().join(format!("orangelink-guard-panic-{}.ass", crate::model::new_id()));
        std::fs::write(&p2, "y").unwrap();
        let p2_clone = p2.clone();
        let res = std::panic::catch_unwind(move || {
            let _g = TempFileGuard(Some(p2_clone));
            panic!("simulated export panic");
        });
        assert!(res.is_err());
        assert!(!p2.exists());
    }
}
