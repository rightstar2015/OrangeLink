//! Viewer navigation, PDF, media tasks, clips, subtitles, and chat ASS export actions.

use crate::app::*;

impl App {
    pub(super) fn apply_viewer_clips(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::OpenViewer(id) => self.open_viewer_at(id),
            Action::OpenViewerAt(id, t) => {
                // A subtitle file's line plays in the video it goes with.
                let media = self.lib.as_ref().and_then(|l| match l.items.get(&id) {
                    Some(it) if matches!(it.kind, MediaKind::Video | MediaKind::Audio) => Some(id.clone()),
                    Some(_) => l.media_for_subtitle(&id),
                    None => None,
                });
                match media {
                    Some(m) => {
                        self.viewer_start = Some((m.clone(), t));
                        self.open_viewer_at(m);
                    }
                    None => self.toast(t!("找不到和這個字幕同名的影片或音訊")),
                }
            }
            Action::CloseViewer => self.close_viewer(true),
            Action::ViewerStep(delta) => {
                let Some(v) = &self.viewer else { return };
                let n = self.visible.len() as i64;
                if n == 0 {
                    return;
                }
                let i = self.visible.iter().position(|x| *x == v.id).unwrap_or(0) as i64;
                let next = (i + delta as i64).rem_euclid(n) as usize;
                self.open_viewer_at(self.visible[next].clone());
            }
            Action::PdfPage(page) => self.pdf_go(page),
            Action::PdfWheel(delta) => self.pdf_wheel(delta),
            Action::Media(id, task) => {
                if self.viewer.as_ref().is_none_or(|v| v.id != id) {
                    self.open_viewer_at(id.clone());
                }
                self.viewer_tab = ViewerTab::Clips;
                self.pending_media = Some((id, task));
            }
            Action::Activate(id) => {
                let kind = self.lib.as_ref().and_then(|l| l.items.get(&id)).map(|i| i.kind);
                if kind.is_some_and(|k| k != MediaKind::Image) && self.config.media_dblclick_external {
                    self.apply(ctx, Action::OpenExternal(id));
                } else {
                    self.open_viewer_at(id);
                }
            }
            Action::VolumeChanged => self.apply_volume(),
            Action::CaptureFrame(id, pos) => {
                let _ = self.capture_frame(&id, pos);
            }
            Action::FrameAsThumbnail(id, pos) => self.frame_as_thumbnail(&id, pos),
            Action::Compare(ids) => {
                let Some(lib) = &self.lib else { return };
                if !crate::ui::comparable(lib, &ids) {
                    return self.toast(t!("並排比較需要選 2～4 張圖片"));
                }
                for id in &ids {
                    if let Some(it) = lib.items.get(id) {
                        self.loader.request_compare(id.clone(), lib.file_path(it));
                    }
                }
                self.compare = Some(crate::ui::Compare::new(ids));
            }
            Action::FindCandidates(id) => self.find_candidates(&id),
            Action::ProcessStreams(ids) => self.process_streams(ids),
            Action::AddClip(id, a, b, name) => {
                let Some(it) = self.lib.as_ref().and_then(|l| l.items.get(&id)) else { return };
                let max = it.duration.unwrap_or(f64::MAX);
                let (start, end) = (a.min(b).clamp(0.0, max), a.max(b).clamp(0.0, max));
                if end - start < 0.05 {
                    self.toast(t!("片段太短：請先設定入點 (I) 和出點 (O)"));
                    return;
                }
                let clip = crate::model::Clip {
                    id: crate::model::new_id(),
                    name: name.unwrap_or_else(|| t!("片段 {n}", n = it.clips.len() + 1)),
                    start,
                    end,
                    crop_x: self.crop_frame,
                    ..Default::default()
                };
                self.edit_items(&[id], |it| {
                    it.clips.push(clip.clone());
                    it.clips.sort_by(|a, b| a.start.total_cmp(&b.start));
                });
                self.mark = (None, None);
                self.viewer_tab = ViewerTab::Clips;
            }
            Action::DeleteClips(id, cids) => {
                self.edit_items(std::slice::from_ref(&id), |it| it.clips.retain(|c| !cids.contains(&c.id)));
                self.clip_ui.sel.retain(|c| !cids.contains(c));
                self.toast_undo(t!("已刪除 {n} 個片段", n = cids.len()));
            }
            Action::DeleteCandidates(id) => {
                let n = self.lib.as_ref().and_then(|l| l.items.get(&id)).map_or(0, |it| it.clips.iter().filter(|c| super::highlights::is_candidate(&c.name)).count());
                if n > 0 {
                    self.edit_items(std::slice::from_ref(&id), |it| it.clips.retain(|c| !super::highlights::is_candidate(&c.name)));
                    self.toast_undo(t!("已刪除 {n} 個未保留的候選", n));
                }
            }
            Action::KeepClip(id, cid) => self.edit_items(&[id], |it| {
                if let Some(c) = it.clips.iter_mut().find(|c| c.id == cid) {
                    super::highlights::keep(c);
                }
            }),
            Action::SetClipRange(id, cid, start, end) => {
                // A drag keeps clips 0.1 s long, which near either end of a short
                // clip can reach past the video: kept within it.
                let length = self.lib.as_ref().and_then(|l| l.items.get(&id)).and_then(|it| it.duration).filter(|d| d.is_finite() && *d > 0.0);
                let (start, end) = (start.max(0.0), length.map_or(end, |d| end.min(d)));
                let changed = self.lib.as_ref().and_then(|l| l.items.get(&id)).and_then(|it| it.clips.iter().find(|c| c.id == cid)).is_some_and(|c| (c.start, c.end) != (start, end));
                if changed && end > start {
                    self.edit_items(&[id], |it| {
                        if let Some(c) = it.clips.iter_mut().find(|c| c.id == cid) {
                            (c.start, c.end) = (start, end);
                        }
                        it.clips.sort_by(|a, b| a.start.total_cmp(&b.start));
                    });
                }
            }
            Action::RenameClip(id, cid, name) => {
                let name = name.trim().to_string();
                let changed = self.lib.as_ref().and_then(|l| l.items.get(&id)).and_then(|it| it.clips.iter().find(|c| c.id == cid)).is_some_and(|c| c.name != name);
                if changed && !name.is_empty() {
                    self.edit_items(&[id], |it| {
                        if let Some(c) = it.clips.iter_mut().find(|c| c.id == cid) {
                            c.name = name.clone();
                        }
                    });
                }
            }
            Action::ExportClip(id, cid, preset) => {
                if let Some(preset) = self.export_preset(preset) {
                    self.remember_export_preset(&preset.name);
                    self.export_clip(&id, &cid, preset);
                }
            }
            Action::SliceRange { id, start, end } => {
                self.slice_range_to_clipboard(&id, start, end);
            }
            Action::CopySlicedPath(path) => {
                if path.is_file() && crate::clipboard::copy_files(std::slice::from_ref(&path)) {
                    self.toast(t!("已再次複製區間檔案到剪貼簿"));
                } else {
                    self.toast_error(t!("無法複製檔案到剪貼簿"));
                }
            }
            Action::ExportClips(id, cids, preset) => {
                let Some(preset) = self.export_preset(preset) else { return };
                self.remember_export_preset(&preset.name);
                let n = cids.len();
                let mut cids = cids.into_iter();
                let audio_track = self.selected_audio_track_for(&id);
                // In list order: the first starts now unless an export is running.
                if self.clips.rx.is_none() {
                    let Some(first) = cids.next() else { return };
                    self.clips.queue.extend(cids.map(|c| (id.clone(), c, preset.clone(), audio_track)));
                    self.export_clip_with_track(&id, &first, preset, audio_track);
                } else {
                    self.clips.queue.extend(cids.map(|c| (id.clone(), c, preset.clone(), audio_track)));
                }
                self.toast(t!("{n} 個片段排入輸出，進度在狀態列的背景工作裡", n));
            }
            Action::ExportMergedClips(id, cids, preset) => {
                if let Some(preset) = self.export_preset(preset) {
                    self.remember_export_preset(&preset.name);
                    self.export_merged_clips(&id, cids, preset);
                }
            }
            Action::PickChat(id) => {
                let Some(path) = rfd::FileDialog::new().set_title(t!("選擇聊天室檔…")).add_filter(t!("聊天室紀錄"), &["json"]).pick_file() else { return };
                self.edit_items(std::slice::from_ref(&id), |it| it.chat = Some(path.clone()));
                self.load_signals(&id);
            }
            Action::PickSubtitle(id) => {
                let Some(path) = rfd::FileDialog::new().add_filter(t!("字幕"), &["srt", "vtt"]).pick_file() else { return };
                self.edit_items(std::slice::from_ref(&id), |it| it.subtitle = Some(path.clone()));
                self.load_subtitles(&id);
                self.viewer_tab = ViewerTab::Subtitles;
            }
            Action::ExportAssSubtitles(id) => {
                let Some(lib) = &self.lib else { return };
                let Some(it) = lib.items.get(&id) else { return };
                let cues = self
                    .subs
                    .as_ref()
                    .filter(|s| s.id == id && !s.cues.is_empty())
                    .map(|s| s.cues.clone())
                    .or_else(|| lib.find_subtitle(&id).and_then(|p| media::read_text(&p, 16 << 20)).map(|t| media::parse_cues(&t)))
                    .unwrap_or_default();
                let end = it.duration.filter(|d| *d > 0.0).unwrap_or_else(|| cues.iter().map(|c| c.end).fold(0.0_f64, f64::max)).max(1.0);
                let res = if it.width > 0 && it.height > 0 { (it.width, it.height) } else { (1920, 1080) };
                let cfg = &self.config;
                let style = crate::export::BurnStyle {
                    font: cfg.burn_font.clone(),
                    size: cfg.burn_size,
                    margin: cfg.burn_margin,
                    outline: cfg.burn_outline,
                    preset: cfg.burn_preset,
                };
                let Some(content) = crate::export::ass(&cues, 0.0, end, res, &style) else {
                    return self.toast(t!("沒有可匯出的字幕內容"));
                };
                let default_name = format!("{}.ass", sanitize_file_name(&it.name));
                let Some(dest) = rfd::FileDialog::new()
                    .set_title(t!("匯出 ASS 樣式字幕…"))
                    .set_file_name(&default_name)
                    .add_filter("ASS", &["ass"])
                    .save_file()
                else {
                    return;
                };
                match std::fs::write(&dest, content) {
                    Ok(()) => self.toast_with(t!("已匯出 ASS 樣式字幕"), t!("在檔案總管中顯示"), Action::RevealPath(dest)),
                    Err(e) => self.toast_error(t!("無法寫入字幕檔：{e}", e)),
                }
            }
            Action::ExportChatAss(id) => {
                let Some(lib) = &self.lib else { return };
                let Some(it) = lib.items.get(&id) else { return };
                let Some(chat_path) = it.chat_file() else {
                    return self.toast(t!("找不到聊天室紀錄檔"));
                };
                let end = it.duration.filter(|d| *d > 0.0).unwrap_or(24.0 * 3600.0);
                let res = if it.width > 0 && it.height > 0 { (it.width, it.height) } else { (1920, 1080) };
                let Some(content) = crate::export::chat_to_ass_overlay(&chat_path, 0.0, end, res) else {
                    return self.toast(t!("聊天室紀錄中沒有可匯出的訊息"));
                };
                let default_name = format!("{}_chat.ass", sanitize_file_name(&it.name));
                let Some(dest) = rfd::FileDialog::new()
                    .set_title(t!("匯出聊天室彈幕 (.ass)…"))
                    .set_file_name(&default_name)
                    .add_filter("ASS", &["ass"])
                    .save_file()
                else {
                    return;
                };
                match std::fs::write(&dest, content) {
                    Ok(()) => self.toast_with(t!("已匯出聊天室彈幕字幕"), t!("在檔案總管中顯示"), Action::RevealPath(dest)),
                    Err(e) => self.toast_error(t!("無法寫入字幕檔：{e}", e)),
                }
            }
            Action::PinReference(id) => self.pin_reference(&id, ctx),
            Action::ToggleSlideshow => {
                self.slideshow = if self.slideshow.is_some() { None } else { Some(self.now) };
            }
            _ => unreachable!("routed to wrong actions handler"),
        }
    }
}
