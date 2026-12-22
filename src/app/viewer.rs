//! Preview lifecycle, media player creation, hover preview, and volume sync.

use super::*;

impl App {
    /// Counts items handed to another app (not an undoable edit).
    pub(super) fn mark_used(&mut self, ids: &[String]) {
        let Some(lib) = &mut self.lib else { return };
        let now = crate::model::now_ms();
        for id in ids {
            if let Some(it) = lib.items.get_mut(id) {
                it.use_count += 1;
                it.last_used = Some(now);
                lib.touch(id);
            }
        }
    }

    /// The preview's item left the grid (deleted, or edited out of the folder shown).
    pub(super) fn close_viewer_if_hidden(&mut self) {
        if self.viewer.as_ref().is_some_and(|v| !self.visible.contains(&v.id)) {
            self.close_viewer(false);
        }
    }

    /// Clears the folder, search and filters when `id` is not among the items shown,
    /// so it is.
    pub(super) fn show_in_grid(&mut self, id: &str) {
        if !self.visible.iter().any(|v| v == id) {
            // What was shown is a step back at once (not after the usual
            // pause for typing), and the way back is said.
            self.history_step_now();
            let filtered = !matches!(self.view, View::All) || !self.search.trim().is_empty() || self.has_filters();
            if filtered && self.lib.is_some() {
                self.toast(t!("已清除篩選以顯示這個項目；Alt+← 回到原本的畫面"));
            }
            self.view = View::All;
            self.search.clear();
            self.clear_filters();
        }
    }

    pub(super) fn open_viewer_at(&mut self, id: String) {
        // The preview closes when its item is not among those shown (a related
        // item, the video of a subtitle line, a finished stream's 查看).
        self.show_in_grid(&id);
        self.selected.clear();
        self.selected.insert(id.clone());
        // Both: arrow keys after the preview go on from the item paged to.
        self.anchor = Some(id.clone());
        self.caret = Some(id.clone());
        self.preview = None;
        self.player = None;
        self.subs = None;
        self.signals = None;
        self.pdf = None;
        // The last video's 9:16 frame would otherwise be given to the next one's clips.
        self.clear_studio();
        self.viewer = Some(Viewer::new(id.clone()));
        self.viewer_lut_tex = None;
        self.viewer_lut_rx = None;
        // Holding an arrow key steps through many items: load only where it stops.
        self.viewer_loading = Some((id, self.now + VIEWER_SETTLE));
        self.egui_ctx.request_repaint_after(std::time::Duration::from_secs_f64(VIEWER_SETTLE));
    }

    /// The expensive part of opening the preview (full image, player, subtitles, curves),
    /// once the item has stayed selected for `VIEWER_SETTLE`.
    pub(super) fn finish_viewer_open(&mut self) {
        let Some((id, due)) = self.viewer_loading.clone() else { return };
        if self.viewer.as_ref().is_none_or(|v| v.id != id) {
            self.viewer_loading = None;
            return;
        }
        if self.now < due {
            self.egui_ctx.request_repaint_after(std::time::Duration::from_secs_f64(due - self.now));
            return;
        }
        self.viewer_loading = None;
        self.request_full(&id);
        self.player = self.make_player(&id, crate::player::VIEWER_MAX_WIDTH, self.config.effective_volume());
        self.probe_viewer_audio_tracks(&id);
        self.load_subtitles(&id);
        self.load_signals(&id);
        self.open_pdf(&id);
        // Opened from a line of its subtitle file: start there.
        if let Some((_, t)) = self.viewer_start.take_if(|(s, _)| *s == id) {
            if let Some(p) = &mut self.player {
                p.seek(t);
            }
            if let Some(subs) = self.subs.as_mut().filter(|s| s.id == id) {
                subs.focus_on(subs.at(t + 0.001));
                self.viewer_tab = ViewerTab::Subtitles;
            }
            return;
        }
        // Opened from a search that matched the dialogue: start at that line.
        if let Some(subs) = self.subs.as_mut().filter(|s| s.id == id) {
            if let Some(i) = subs.find(&self.search) {
                subs.focus_on(Some(i));
                self.viewer_tab = ViewerTab::Subtitles;
                if let Some(p) = &mut self.player {
                    p.seek(subs.cues[i].start);
                }
            }
        }
    }

    /// Probes the item's audio streams on a background thread so OBS multi-track
    /// recordings can switch audio tracks without blocking the UI thread.
    fn probe_viewer_audio_tracks(&mut self, id: &str) {
        self.audio_track = 0;
        self.audio_tracks.clear();
        self.audio_tracks_rx = None;
        let (Some(lib), Some(ff)) = (&self.lib, self.ffmpeg_dir.clone()) else { return };
        let Some(it) = lib.items.get(id).filter(|i| matches!(i.kind, MediaKind::Video | MediaKind::Audio)) else { return };
        let path = lib.file_path(it);
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.egui_ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(crate::media::probe_audio_tracks(&ff, &path));
            ctx.request_repaint();
        });
        self.audio_tracks_rx = Some((id.to_string(), rx));
    }

    pub(super) fn poll_audio_tracks(&mut self) {
        let Some((id, rx)) = &self.audio_tracks_rx else { return };
        match state::poll(rx) {
            Reply::Pending => {}
            Reply::Done(tracks) => {
                let id = id.clone();
                self.audio_tracks_rx = None;
                if self.viewer.as_ref().is_some_and(|v| v.id == id) {
                    self.audio_tracks = tracks;
                }
            }
            Reply::Lost => self.audio_tracks_rx = None,
        }
    }

    /// Returns cached `(id, name)` entries for `.cube` LUT files in the open library,
    /// rebuilt only when `lib.revision` changes.
    pub(crate) fn library_lut_items(&mut self) -> &[(String, String)] {
        let Some(lib) = &self.lib else {
            self.lut_items_cache = (u64::MAX, Vec::new());
            return &self.lut_items_cache.1;
        };
        if self.lut_items_cache.0 != lib.revision {
            let mut items: Vec<(String, String)> = lib
                .items
                .values()
                .filter(|it| !it.deleted && it.ext.eq_ignore_ascii_case("cube"))
                .map(|it| (it.id.clone(), it.name.clone()))
                .collect();
            items.sort_by_key(|a| a.1.to_lowercase());
            self.lut_items_cache = (lib.revision, items);
        }
        &self.lut_items_cache.1
    }

    /// Applies (or clears) a non-destructive `.cube` LUT preview on the current viewer image
    /// using a background worker thread.
    pub(crate) fn set_viewer_lut(&mut self, lut_id: Option<String>) {
        let Some(v) = &mut self.viewer else { return };
        if v.preview_lut == lut_id {
            return;
        }
        v.preview_lut = lut_id.clone();
        let item_id = v.id.clone();
        self.viewer_lut_tex = None;
        self.viewer_lut_rx = None;
        let Some(lid) = lut_id else { return };
        let Some(lib) = &self.lib else { return };
        let (Some(it), Some(lut_it)) = (lib.items.get(&item_id), lib.items.get(&lid)) else { return };
        let img_path = lib.file_path(it);
        let lut_path = lib.file_path(lut_it);
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.egui_ctx.clone();
        std::thread::spawn(move || {
            let out = crate::imaging::render_image_with_cube_lut(&img_path, &lut_path, 2560).map(|rgba| {
                let (w, h) = rgba.dimensions();
                egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw())
            });
            let _ = tx.send(out);
            ctx.request_repaint();
        });
        self.viewer_lut_rx = Some((item_id, lid, rx));
    }

    pub(super) fn poll_viewer_lut(&mut self, ctx: &egui::Context) {
        let Some((item_id, lut_id, rx)) = &self.viewer_lut_rx else { return };
        match state::poll(rx) {
            Reply::Pending => {}
            Reply::Done(img) => {
                let (item_id, lut_id) = (item_id.clone(), lut_id.clone());
                self.viewer_lut_rx = None;
                let still_wanted = self
                    .viewer
                    .as_ref()
                    .is_some_and(|v| v.id == item_id && v.preview_lut.as_deref() == Some(lut_id.as_str()));
                if still_wanted {
                    if let Some(color_img) = img {
                        let tex = ctx.load_texture(format!("viewer-lut-{item_id}-{lut_id}"), color_img, egui::TextureOptions::LINEAR);
                        self.viewer_lut_tex = Some((item_id, lut_id, tex));
                    } else {
                        self.toast(t!("無法套用這個 .cube LUT 預覽"));
                    }
                }
            }
            Reply::Lost => {
                self.viewer_lut_rx = None;
            }
        }
    }

    /// A started player for a video/audio item: Media Foundation, or FFmpeg if
    /// it is picked (and found).
    pub(super) fn make_player(&self, id: &str, max_width: u32, volume: f32) -> Option<crate::player::Player> {
        let lib = self.lib.as_ref()?;
        let it = lib.items.get(id).filter(|i| matches!(i.kind, MediaKind::Video | MediaKind::Audio))?;
        let mut p = crate::player::Player::new(
            id.to_string(),
            self.config.play_engine,
            self.ffmpeg_dir.clone(),
            lib.file_path(it),
            it.duration.unwrap_or(0.0),
            it.fps,
            (it.width, it.height),
            it.kind == MediaKind::Video,
            max_width,
        )?;
        p.set_volume(volume);
        p.play();
        Some(p)
    }

    /// Starts/stops the hover preview for the item under the cursor.
    pub(super) fn update_hover_preview(&mut self, ctx: &egui::Context) {
        let hovered = self.hover_now.take();
        let dragging = egui::DragAndDrop::has_any_payload(ctx);
        if !self.config.hover_preview || self.viewer.is_some() || dragging || hovered.is_none() {
            self.preview = None;
            self.hover_since = (None, 0.0);
            return;
        }
        let id = hovered.expect("checked");
        if self.hover_since.0.as_deref() != Some(id.as_str()) {
            self.hover_since = (Some(id.clone()), self.now);
        }
        if let Some(p) = &mut self.preview {
            if p.id == id {
                if p.gif_rx.is_some() {
                    // A decoder that died leaves the still thumbnail, not a wait forever.
                    if let Some(Ok(frames)) = state::take(&mut p.gif_rx).finished() {
                        p.frames = frames
                            .into_iter()
                            .enumerate()
                            .map(|(i, (img, d))| (ctx.load_texture(format!("hover-{i}"), img, egui::TextureOptions::LINEAR), d))
                            .collect();
                        p.start = self.now;
                    }
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                }
                if let Some(player) = &mut p.player {
                    player.update(ctx);
                }
                if !p.frames.is_empty() {
                    ctx.request_repaint_after(std::time::Duration::from_millis(30));
                }
                return;
            }
        }
        self.preview = None;
        // Short delay so sweeping the mouse across the grid doesn't start everything.
        let wait = 0.35 - (self.now - self.hover_since.1);
        if wait > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            return;
        }
        let Some(lib) = &self.lib else { return };
        let Some(it) = lib.items.get(&id) else { return };
        let mut preview = HoverPreview { id: id.clone(), frames: Vec::new(), start: self.now, player: None, gif_rx: None };
        if matches!(it.ext.as_str(), "gif" | "webp" | "png" | "apng") {
            let path = lib.file_path(it);
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(crate::loader::load_animation_frames(&path, Some(360)));
                ctx2.request_repaint();
            });
            preview.gif_rx = Some(rx);
        } else if matches!(it.kind, MediaKind::Video | MediaKind::Audio) {
            let volume = self.config.effective_hover_volume();
            preview.player = self.make_player(&id, crate::player::PREVIEW_MAX_WIDTH, volume);
        } else {
            return;
        }
        self.preview = Some(preview);
        ctx.request_repaint();
    }

    /// Texture to show for `id` while it is being hover-previewed.
    pub fn preview_tex(&self, id: &str) -> Option<(egui::TextureId, egui::Vec2)> {
        let p = self.preview.as_ref().filter(|p| p.id == id)?;
        if let Some((tex, _)) = state::animation_frame(&p.frames, self.now - p.start) {
            return Some((tex.id(), tex.size_vec2()));
        }
        p.player.as_ref()?.texture.as_ref().map(|t| (t.id(), t.size_vec2()))
    }

    /// Playback progress 0..1 of a hover-previewed video/audio item.
    pub fn preview_progress(&self, id: &str) -> Option<f32> {
        let p = self.preview.as_ref().filter(|p| p.id == id)?.player.as_ref()?;
        (p.duration > 0.0).then(|| (p.position() / p.duration) as f32)
    }

    pub fn apply_volume(&mut self) {
        let player_v = self.config.effective_volume();
        if let Some(p) = &mut self.player {
            p.set_volume(player_v);
        }
        let hover_v = self.config.effective_hover_volume();
        if let Some(p) = self.preview.as_mut().and_then(|p| p.player.as_mut()) {
            p.set_volume(hover_v);
        }
    }

}
