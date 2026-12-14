//! The full preview: images, the video and audio player, clips and subtitles.

use super::*;
use crate::media::CueEdit;

/// How long "+5s" stays over the video after a key jump.
const FLASH_SECS: f32 = 0.6;

/// Cached downsampled chat & loudness columns for the timeline activity strip,
/// so video playback at 60fps doesn't clone or rescan thousands of samples per frame.
#[derive(Default)]
pub struct SignalPlotCache {
    key: (String, usize, usize, usize),
    chat: Vec<f32>,
    loud: Vec<f32>,
}

impl SignalPlotCache {
    pub fn clear(&mut self) {
        self.key = (String::new(), 0, 0, 0);
        self.chat.clear();
        self.loud.clear();
    }

    /// Downsamples the part of the curves `view` shows (of a `dur`-second
    /// video) to `cols` columns, when any of those changed.
    fn update(&mut self, id: &str, cols: usize, view: TimeView, dur: f64, chat: Option<&[f32]>, loud: Option<&[f32]>) {
        let key = (format!("{id}\u{1f}{}\u{1f}{}", view.t0.to_bits(), view.t1.to_bits()), cols, chat.map_or(0, <[f32]>::len), loud.map_or(0, <[f32]>::len));
        if self.key == key {
            return;
        }
        self.key = key;
        self.chat.clear();
        self.loud.clear();
        let (from, to) = ((view.t0 / dur).clamp(0.0, 1.0), (view.t1 / dur).clamp(0.0, 1.0));
        let column = |values: &[f32], c: usize, empty: f32| {
            let n = values.len() as f64;
            let per = n * (to - from) / cols as f64;
            let a = (n * from + c as f64 * per) as usize;
            let b = ((n * from + (c + 1) as f64 * per).ceil() as usize).min(values.len());
            values.get(a.min(values.len())..b.max(a + 1).min(values.len())).map_or(empty, |s| s.iter().copied().fold(empty, f32::max))
        };
        if let Some(chat) = chat.filter(|c| !c.is_empty()) {
            let raw: Vec<f32> = (0..cols).map(|c| column(chat, c, 0.0)).collect();
            // Scaled to the whole stream's peak, so zooming in doesn't make a
            // quiet stretch look busy.
            let top = chat.iter().copied().fold(0.0f32, f32::max).max(1.0);
            self.chat = raw.into_iter().map(|v| (v / top).clamp(0.0, 1.0)).collect();
        }
        if let Some(loud) = loud.filter(|l| !l.is_empty()) {
            let floor = -60.0f32;
            let top = loud.iter().copied().fold(floor, f32::max).max(floor + 1.0);
            self.loud = (0..cols)
                .map(|c| {
                    let v = column(loud, c, floor).max(floor);
                    ((v - floor) / (top - floor)).clamp(0.0, 1.0)
                })
                .collect();
        }
    }
}

impl App {
    /// An audio file in the viewer: its name and format over a full-width
    /// waveform that shows what has played and seeks where clicked; or its
    /// cover art beside the name, when it has one.
    fn audio_face(&mut self, ui: &Ui, resp: &egui::Response, rect: Rect, id: &str, (tex, size): (egui::TextureId, egui::Vec2)) {
        let Some((name, ext, bytes, cover)) = self.lib.as_ref().and_then(|l| l.items.get(id)).map(|it| (it.name.clone(), it.ext.clone(), it.size, !it.palette.is_empty())) else { return };
        let Some(p) = self.player.as_mut().filter(|p| p.id == id) else { return };
        let (pos, dur) = (p.position(), p.duration);
        let painter = ui.painter_at(rect);
        let area = rect.shrink2(vec2((rect.width() * 0.06).max(24.0), 24.0));
        let mut info = vec![ext.to_uppercase()];
        if dur > 0.0 {
            info.push(fmt_duration(dur));
        }
        info.push(super::human_size(bytes));
        if let Some(kbps) = audio_kbps(bytes, dur) {
            info.push(format!("{kbps} kbps"));
        }
        let info = info.join("  ·  ");
        let text_w = if cover { area.width() * 0.55 } else { area.width() };
        let title = |at: egui::Pos2, align: Align2| {
            let mut job = egui::text::LayoutJob::simple(name.clone(), FontId::proportional(24.0), tokens().text, text_w);
            job.wrap.max_rows = 2;
            let g = painter.layout_job(job);
            let r = align.anchor_size(at, g.size());
            painter.galley(r.min, g, tokens().text);
            painter.text(pos2(r.left(), r.bottom() + 8.0), Align2::LEFT_TOP, &info, FontId::proportional(14.0), tokens().text_muted);
        };
        if cover {
            let side = area.height().min(area.width() * 0.4).min(360.0);
            let art = Rect::from_min_size(pos2(area.left(), area.center().y - side / 2.0), vec2(side, side));
            painter.image(tex, fit_rect(art, size), UV, Color32::WHITE);
            title(pos2(art.right() + 28.0, area.center().y - 20.0), Align2::LEFT_BOTTOM);
            return;
        }
        let wave_h = (area.height() * 0.45).clamp(60.0, 240.0);
        let wave = Rect::from_center_size(area.center() + vec2(0.0, 30.0), vec2(area.width(), wave_h));
        title(pos2(wave.left(), wave.top() - 44.0), Align2::LEFT_BOTTOM);
        painter.image(tex, wave, UV, Color32::WHITE);
        if dur > 0.0 {
            let x = wave.left() + ((pos / dur).clamp(0.0, 1.0) as f32) * wave.width();
            painter.rect_filled(Rect::from_x_y_ranges(wave.left()..=x, wave.y_range()), 0.0, accent().gamma_multiply(0.18));
            painter.line_segment([pos2(x, wave.top()), pos2(x, wave.bottom())], Stroke::new(2.0_f32, Color32::WHITE));
            if let Some(at) = resp.interact_pointer_pos().filter(|at| resp.clicked() && wave.contains(*at)) {
                p.seek(((at.x - wave.left()) / wave.width()).clamp(0.0, 1.0) as f64 * dur);
            }
            if resp.hovered() && ui.rect_contains_pointer(wave) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
    }

    pub fn viewer_ui(&mut self, ui: &mut Ui) {
        let Some(v) = &self.viewer else { return };
        let id = v.id.clone();
        let (mut zoom, mut pan, mut rotate_cw, mut flip_h, mut checkerboard) = (v.zoom, v.pan, v.rotate_cw, v.flip_h, v.checkerboard);
        let has_player = self.player.as_ref().is_some_and(|p| p.id == id);
        if has_player {
            egui::SidePanel::right("viewer-side")
                .resizable(true)
                .default_width(310.0)
                .width_range(240.0..=560.0)
                .frame(egui::Frame::side_top_panel(ui.style()))
                .show_inside(ui, |ui| self.viewer_side(ui, &id));
        } else if self.config.viewer_info && self.selected.len() == 1 && self.selected.contains(&id) {
            // A picture gets the same info panel as in the library: tags,
            // rating, notes, folders, file info. ⓘ hides it.
            egui::SidePanel::right("viewer-info")
                .resizable(true)
                .default_width(300.0)
                .width_range(240.0..=520.0)
                .frame(egui::Frame::side_top_panel(ui.style()))
                .show_inside(ui, |ui| {
                    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        ui.add_space(8.0);
                        self.inspector_single(ui);
                    });
                });
        }

        // Snapshot metadata before mutable UI calls so we can borrow `self` cleanly.
        let Some((name, kind, ext, width, height, duration, text_len, as_text, decodable, is_landscape)) =
            self.lib.as_ref().and_then(|l| l.items.get(&id)).map(|it| {
                let decodable = crate::imaging::SUPPORTED_EXTS.contains(&it.ext.as_str());
                let pdf_open = self.pdf.as_ref().is_some_and(|p| p.id == id);
                let as_text = it.kind == MediaKind::Other && it.text.is_some() && !pdf_open;
                let is_landscape = it.kind == MediaKind::Video && it.width > it.height;
                (
                    it.name.clone(),
                    it.kind,
                    it.ext.clone(),
                    it.width,
                    it.height,
                    it.duration,
                    it.text.as_ref().map_or(0, String::len),
                    as_text,
                    decodable,
                    is_landscape,
                )
            })
        else {
            return;
        };
        let idx = self.visible.iter().position(|x| *x == id).unwrap_or(0);
        let engine_name = self.player.as_ref().filter(|p| p.id == id).map(|p| (p.engine_short_name(), p.engine_name().to_string()));
        let has_frames = self.player.as_ref().filter(|p| p.id == id).is_some_and(|p| p.has_frames());

        // An animated GIF gives the frame for the current time and when the next is due.
        let full = self.full.frame_at(&id, self.now).map(|(tex, next_in)| {
            if let Some(next_in) = next_in {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f32(next_in.max(0.01)));
            }
            (tex.id(), tex.size_vec2())
        });
        let player_tex = self
            .player
            .as_ref()
            .filter(|p| p.id == id)
            .and_then(|p| p.texture.as_ref())
            .map(|t| (t.id(), t.size_vec2()));
        let pdf = self.pdf.as_ref().filter(|p| p.id == id).map(|p| (p.page, p.total, p.error.clone(), p.pages.get(&p.page).map(|t| (t.id(), t.size_vec2()))));
        let tex = match &pdf {
            // Page 1 can stand in with its thumbnail while it renders.
            Some((page, _, _, shown)) => shown.or_else(|| if *page == 0 { self.thumb_tex(&id) } else { None }),
            None => player_tex.or(full).or_else(|| self.thumb_tex(&id)),
        };
        let raw_img_size = match (width, tex) {
            (_, Some((_, size))) if pdf.is_some() => size,
            (w, _) if w > 0 => vec2(w as f32, height.max(1) as f32),
            (_, Some((_, size))) => size,
            _ => vec2(1.0, 1.0),
        };
        let img_size = if !has_player && pdf.is_none() && rotate_cw % 2 == 1 {
            vec2(raw_img_size.y, raw_img_size.x)
        } else {
            raw_img_size
        };
        let no_preview = tex.is_none() && self.thumbs.failed.contains(&id);
        let zoomable = viewer_zoomable(kind, as_text, pdf.is_some());

        // Immersive Studio Header (replaces the main library toolbar while preview is open).
        let mut tags_anchor: Option<Rect> = None;
        egui::Frame::none()
            .fill(tokens().bg_panel)
            .stroke(Stroke::new(1.0_f32, tokens().separator))
            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(t!("← 返回")).on_hover_text(t!("回到素材庫（Esc）")).clicked() {
                        self.act(Action::CloseViewer);
                    }
                    // The buttons on the right (and a PDF's page controls) are as
                    // wide as they were last frame: the name and the info line
                    // get what is left, so neither runs into them.
                    let trail_id = ui.id().with("viewer-header-trail");
                    let trail: [f32; 2] = ui.data(|d| d.get_temp(trail_id)).unwrap_or([if has_player { 430.0 } else { 370.0 }, 0.0]);
                    let right_reserve = trail[0] + trail[1] + ui.spacing().item_spacing.x * 2.0;
                    let name_max = (ui.available_width() - right_reserve).clamp(110.0, 360.0);
                    ui.allocate_ui_with_layout(vec2(name_max, 20.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(&name).strong().color(tokens().text)).truncate())
                            .on_hover_text(&name);
                    });
                    let mut info = format!("{} / {}", idx + 1, self.visible.len());
                    if width > 0 {
                        info += &format!("  ·  {width} × {height}");
                    }
                    if let Some(d) = duration {
                        info += &format!("  ·  {}", fmt_duration(d));
                    }
                    if let Some((short, _)) = &engine_name {
                        info += &format!("  ·  {short}");
                    }
                    let info_w = header_info_width(ui.available_width(), right_reserve);
                    if info_w > 0.0 {
                        let r = ui
                            .allocate_ui_with_layout(vec2(info_w, 20.0), Layout::left_to_right(Align::Center), |ui| {
                                ui.add(egui::Label::new(RichText::new(&info).small().weak()).truncate())
                            })
                            .inner;
                        if let Some((_, full)) = &engine_name {
                            r.on_hover_text(format!("{info}\n{full}"));
                        }
                    }
                    let mut pdf_w = 0.0;
                    if let Some((page, total, error, _)) = &pdf {
                        let pdf_start = ui.cursor().left();
                        ui.separator();
                        if ui.add_enabled(*page > 0, egui::Button::new("▲")).on_hover_text(t!("上一頁 (← / PageUp)")).clicked() {
                            self.act(Action::PdfPage(page - 1));
                        }
                        match total {
                            Some(t) => ui.label(t!("第 {page} / {t} 頁", page = page + 1, t)),
                            None => ui.label(t!("讀取頁數…")),
                        };
                        if ui.add_enabled(total.is_some_and(|t| page + 1 < t), egui::Button::new("▼")).on_hover_text(t!("下一頁 (→ / PageDown)")).clicked() {
                            self.act(Action::PdfPage(page + 1));
                        }
                        if let Some(e) = error {
                            ui.label(RichText::new(t!("無法讀取 PDF：{e}", e)).color(danger()));
                        }
                        pdf_w = ui.cursor().left() - pdf_start;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let right_start = ui.cursor().right();
                        let (next_tip, prev_tip) = if has_player {
                            (t!("下一個 (Ctrl+→ / PageDown)"), t!("上一個 (Ctrl+← / PageUp)"))
                        } else {
                            (t!("下一張 (→)"), t!("上一張 (←)"))
                        };
                        if ui.button("›").on_hover_text(next_tip).clicked() {
                            self.act(Action::ViewerStep(1));
                        }
                        if ui.button("‹").on_hover_text(prev_tip).clicked() {
                            self.act(Action::ViewerStep(-1));
                        }
                        let tags_btn = ui
                            .selectable_label(self.viewer_tags_open, t!("🏷 整理"))
                            .on_hover_text(t!("為目前素材評分與編輯標籤"));
                        if tags_btn.clicked() {
                            self.viewer_tags_open = !self.viewer_tags_open;
                        }
                        tags_anchor = Some(tags_btn.rect);
                        if !has_player && ui.selectable_label(self.config.viewer_info, "ⓘ").on_hover_text(t!("顯示或隱藏資訊面板")).clicked() {
                            self.config.viewer_info = !self.config.viewer_info;
                        }
                        ui.separator();

                        if has_player {
                            // A plain button: the last step of the work (and an
                            // experimental one) shouldn't be the loudest thing here.
                            if ui.button(t!("匯出 Premiere XML")).on_hover_text(t!("將目前素材與片段匯出為 Premiere Pro XML")).clicked() {
                                self.act(Action::ExportPremiereXmlFor(vec![id.clone()]));
                            }
                            if has_frames && is_landscape {
                                let on = self.crop_frame.is_some();
                                if ui
                                    .selectable_label(on, "9:16 (V)")
                                    .on_hover_text(t!("顯示直式 Shorts 裁切框（V），可左右拖曳；拖曳支援 Ctrl+Z 復原"))
                                    .clicked()
                                {
                                    self.crop_frame = if on { None } else { Some(0.5) };
                                }
                            }
                            if ui
                                .add_enabled(self.can_undo(), egui::Button::new("↩"))
                                .on_hover_text(self.undo_tip())
                                .on_disabled_hover_text(t!("沒有可以復原的操作（Ctrl+Z）"))
                                .clicked()
                            {
                                self.act(Action::Undo);
                            }
                        } else {
                            let slideshow_label = if self.slideshow.is_some() { t!("⏸ 停止播放") } else { t!("▶ 幻燈片") };
                            // Slideshow and zoom are for pictures: a font's or a
                            // document's system icon only shows them as noise.
                            if zoomable && ui.button(slideshow_label).on_hover_text(t!("每 {slideshow_secs} 秒換下一張", slideshow_secs = format!("{:.0}", self.config.slideshow_secs))).clicked() {
                                self.act(Action::ToggleSlideshow);
                            }
                            if zoomable {
                                ui.separator();
                                if pdf.is_none() {
                                    if ui.button("⟳").on_hover_text(t!("順時針旋轉 90°（僅預覽，不改原檔）")).clicked() {
                                        rotate_cw = (rotate_cw + 1) % 4;
                                    }
                                    if ui.selectable_label(flip_h, "⇆").on_hover_text(t!("水平翻轉（僅預覽，不改原檔）")).clicked() {
                                        flip_h = !flip_h;
                                    }
                                    if kind == MediaKind::Image && ui.selectable_label(checkerboard, "▦").on_hover_text(t!("顯示透明底棋盤格")).clicked() {
                                        checkerboard = !checkerboard;
                                    }
                                    ui.separator();
                                }
                                if ui.button(t!("適合視窗")).clicked() {
                                    zoom = 1.0;
                                    pan = egui::Vec2::ZERO;
                                }
                                if ui.button("100%").clicked() {
                                    zoom = -1.0; // resolved below once the canvas size is known
                                    pan = egui::Vec2::ZERO;
                                }
                            }
                            if ui
                                .add_enabled(self.can_undo(), egui::Button::new("↩"))
                                .on_hover_text(self.undo_tip())
                                .on_disabled_hover_text(t!("沒有可以復原的操作（Ctrl+Z）"))
                                .clicked()
                            {
                                self.act(Action::Undo);
                            }
                            if !decodable {
                                let label = if kind == MediaKind::Image { t!("以預設程式開啟") } else { t!("▶ 以預設程式開啟") };
                                if ui.button(label).clicked() {
                                    self.act(Action::OpenExternal(id.clone()));
                                }
                            } else if full.is_none() {
                                if self.full.is_failed(&id) {
                                    ui.label(RichText::new(t!("無法載入原圖")).color(danger()));
                                } else {
                                    ui.spinner();
                                }
                            }
                        }
                        let right_w = right_start - ui.cursor().right();
                        ui.ctx().data_mut(|d| d.insert_temp(trail_id, [right_w, pdf_w]));
                    });
                });
            });

        if self.viewer_tags_open {
            if let Some(anchor) = tags_anchor {
                self.viewer_tags_popover(ui.ctx(), anchor, &id);
            }
        }

        let has_curves = self.signals.as_ref().is_some_and(|s| s.id == id && (s.chat.is_some() || s.loud.is_some()));
        // The dock below is as tall as it was last frame (its rows change with
        // curves, clips and zoom); a guess before it has been drawn.
        let controls_h = if has_player {
            ui.ctx().data(|d| d.get_temp::<f32>(egui::Id::new(DOCK_HEIGHT))).unwrap_or(if has_curves { 170.0 } else { 120.0 })
        } else {
            0.0
        };
        let avail = ui.available_size();
        let canvas_size = vec2(avail.x.max(1.0), (avail.y - controls_h).max(1.0));
        let (rect, resp) = ui.allocate_exact_size(canvas_size, Sense::click_and_drag());
        let mut fit = (rect.width() / img_size.x.max(1.0)).min(rect.height() / img_size.y.max(1.0));
        // PDF pages always fill the height: page 1 first shows as its small thumbnail.
        if !self.config.viewer_upscale && pdf.is_none() {
            fit = fit.min(1.0);
        }
        fit = fit.max(0.01);
        if zoom < 0.0 {
            zoom = 1.0 / fit;
        }

        if resp.hovered() {
            let (mut scroll, pinch, pointer) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta(), i.pointer.hover_pos()));
            if pdf.is_some() {
                // The wheel turns pages; Ctrl+wheel still zooms.
                let notch = ui.input(|i| i.raw_scroll_delta.y);
                if notch != 0.0 && !ui.input(|i| i.modifiers.command) {
                    self.act(Action::PdfWheel(notch));
                }
                scroll = 0.0;
            }
            let factor = pinch * (scroll * 0.0015).exp();
            if (factor - 1.0).abs() > 1e-4 {
                let new_zoom = (zoom * factor).clamp(0.05, 64.0);
                let real = new_zoom / zoom;
                // Keep the point under the cursor fixed while zooming.
                if let Some(p) = pointer {
                    let c = rect.center() + pan;
                    pan = (p - (p - c) * real) - rect.center();
                }
                zoom = new_zoom;
            }
        }
        if resp.dragged() {
            pan += resp.drag_delta();
        }
        if resp.double_clicked() {
            if (zoom - 1.0).abs() < 1e-3 {
                // If already 100% (small image with upscale off), zoom in to 200% instead of a no-op.
                zoom = if (1.0 / fit - 1.0).abs() < 0.05 { 2.0 } else { 1.0 / fit };
                pan = egui::Vec2::ZERO;
            } else {
                zoom = 1.0;
                pan = egui::Vec2::ZERO;
            }
        }

        let scale = fit * zoom;
        let draw = Rect::from_center_size(rect.center() + pan, img_size * scale);
        let painter = ui.painter_at(rect);

        // Cache parsed cues when viewing standalone .srt / .vtt files so we don't re-parse every frame.
        let is_cue_file = as_text && matches!(ext.as_str(), "srt" | "vtt");
        if is_cue_file && self.text_cues_cache.as_ref().is_none_or(|(cid, _)| *cid != id) {
            let text = self.lib.as_ref().and_then(|l| l.items.get(&id)).and_then(|it| it.text.as_deref()).unwrap_or_default();
            self.text_cues_cache = Some((id.clone(), crate::media::parse_cues(text)));
        }
        let has_text_cues = is_cue_file && self.text_cues_cache.as_ref().is_some_and(|(cid, cues)| *cid == id && !cues.is_empty());

        match tex {
            _ if has_text_cues => {
                // Virtualized standalone subtitle lines; a click plays that line in the video.
                let area = rect.shrink2(vec2((rect.width() - 760.0).max(40.0) / 2.0, 20.0));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
                let cut = text_len >= 60 * 1024;
                let note = if cut { t!("點一句在同名的影片中從那裡播放（只列出檔案開頭的部分）") } else { t!("點一句在同名的影片中從那裡播放") };
                let total_cues = self.text_cues_cache.as_ref().map_or(0, |(_, c)| c.len());
                child.label(RichText::new(t!("{total_cues} 句　·　{note}", total_cues, note)).small().color(tokens().text_muted));
                child.add_space(4.0);
                let mut open_at: Option<f64> = None;
                let row_h = 26.0;
                ScrollArea::vertical().id_salt("viewer-cues").auto_shrink([false, false]).show_rows(&mut child, row_h, total_cues, |ui, range| {
                    if let Some((_, cues)) = &self.text_cues_cache {
                        for c in &cues[range] {
                            let line = format!("{}   {}", fmt_duration(c.start), c.text.replace('\n', " "));
                            let text = RichText::new(line).size(14.5).color(tokens().text);
                            if ui.add_sized([ui.available_width(), row_h], egui::SelectableLabel::new(false, text)).on_hover_text(t!("在影片中播放這句")).clicked() {
                                open_at = Some(c.start);
                            }
                        }
                    }
                });
                if let Some(t) = open_at {
                    self.act(Action::OpenViewerAt(id.clone(), t));
                }
            }
            _ if as_text => {
                let text = self.lib.as_ref().and_then(|l| l.items.get(&id)).and_then(|it| it.text.as_deref()).unwrap_or_default();
                let shown = if matches!(ext.as_str(), "srt" | "vtt" | "ass" | "ssa" | "lrc") {
                    crate::media::subtitle_lines(text)
                } else {
                    text.to_string()
                };
                let area = rect.shrink2(vec2((rect.width() - 760.0).max(40.0) / 2.0, 30.0));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
                ScrollArea::vertical().id_salt("viewer-text").show(&mut child, |ui| {
                    ui.add(egui::Label::new(RichText::new(shown).size(15.0).color(tokens().text)).wrap());
                });
            }
            Some((t, size)) if kind == MediaKind::Audio && has_player && !has_frames => {
                self.audio_face(ui, &resp, rect, &id, (t, size));
            }
            Some((t, _)) => {
                if !has_player && pdf.is_none() && kind == MediaKind::Image && checkerboard {
                    paint_checkerboard(&painter, draw.intersect(rect));
                }
                if !has_player && pdf.is_none() && (rotate_cw != 0 || flip_h) {
                    paint_transformed_image(&painter, t, draw, rotate_cw, flip_h);
                } else {
                    painter.image(t, draw, UV, Color32::WHITE);
                }
            }
            None if no_preview => {
                painter.text(rect.center(), Align2::CENTER_CENTER, kind.icon(), FontId::proportional(96.0), tokens().text_muted);
                painter.text(
                    rect.center() + vec2(0.0, 72.0),
                    Align2::CENTER_TOP,
                    t!("{to_uppercase}  ·  沒有預覽，可用右上角按鈕以預設程式開啟", to_uppercase = ext.to_uppercase()),
                    FontId::proportional(14.0),
                    tokens().text_muted,
                );
            }
            None => {
                painter.text(rect.center(), Align2::CENTER_CENTER, t!("載入中…"), FontId::proportional(16.0), tokens().text_muted);
            }
        }
        let crop_rect = if has_player && is_landscape && tex.is_some() {
            self.crop_overlay(ui, &id, draw, rect)
        } else {
            None
        };
        let cue = self
            .subs
            .as_ref()
            .filter(|s| self.sub_overlay && s.id == id)
            .zip(self.player.as_ref().filter(|p| p.id == id))
            .and_then(|(s, p)| s.at(p.position()).map(|i| s.cues[i].text.clone()));
        if let Some(text) = cue {
            let target = crop_rect.unwrap_or(draw);
            let (font_px, bottom_y, max_w, outline_px) = subtitle_preview_layout(
                target,
                rect,
                self.config.burn_size,
                self.config.burn_margin,
                self.config.burn_outline,
            );
            let font = FontId::proportional(font_px);
            let galley = painter.layout(text.clone(), font.clone(), Color32::WHITE, max_w);
            let at = pos2(target.center().x - galley.size().x / 2.0, bottom_y - galley.size().y);
            if outline_px >= 0.5 {
                let d = outline_px;
                for (dx, dy) in [(-d, 0.0), (d, 0.0), (0.0, -d), (0.0, d), (-d, -d), (d, -d), (-d, d), (d, d)] {
                    let g = painter.layout(text.clone(), font.clone(), Color32::BLACK, max_w);
                    painter.galley(at + vec2(dx, dy), g, Color32::BLACK);
                }
            } else {
                painter.rect_filled(Rect::from_min_size(at, galley.size()).expand(6.0), 4.0, PILL_BG);
            }
            painter.galley(at, galley, Color32::WHITE);
        }
        if let Some((text, at)) = &self.seek_flash {
            let age = (self.now - at) as f32;
            if age < FLASH_SECS {
                let alpha = (1.0 - age / FLASH_SECS).clamp(0.0, 1.0);
                let galley = painter.layout_no_wrap(text.clone(), FontId::proportional(28.0), Color32::WHITE.gamma_multiply(alpha));
                let at = rect.center() - galley.size() / 2.0;
                painter.rect_filled(Rect::from_min_size(at, galley.size()).expand2(vec2(14.0, 8.0)), 8.0, Color32::from_black_alpha((150.0 * alpha) as u8));
                painter.galley(at, galley, Color32::WHITE);
                ui.ctx().request_repaint();
            }
        }
        if zoomable || has_frames {
            painter.text(
                rect.right_bottom() - vec2(12.0, 10.0),
                Align2::RIGHT_BOTTOM,
                format!("{:.0}%", scale * 100.0),
                FontId::proportional(12.0),
                tokens().text_muted,
            );
        }

        if let Some(v) = &mut self.viewer {
            v.zoom = zoom;
            v.pan = pan;
            v.rotate_cw = rotate_cw;
            v.flip_h = flip_h;
            v.checkerboard = checkerboard;
        }
        if has_player {
            self.player_controls(ui);
        }
    }

    /// Popover anchored under the studio header's 🏷 整理 button for quick rating & tagging.
    fn viewer_tags_popover(&mut self, ctx: &egui::Context, anchor: Rect, id: &str) {
        let stats = self.cached_sidebar_stats();
        let Some((name, rating, tags)) = self.lib.as_ref().and_then(|l| l.items.get(id)).map(|it| (it.name.clone(), it.rating, it.tags.clone())) else {
            self.viewer_tags_open = false;
            return;
        };
        let ids = vec![id.to_string()];
        let area = egui::Area::new(egui::Id::new("viewer-tags-popover"))
            .order(egui::Order::Foreground)
            .pivot(Align2::RIGHT_TOP)
            .fixed_pos(anchor.right_bottom() + vec2(0.0, 4.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(280.0);
                    ui.add(egui::Label::new(RichText::new(&name).strong()).truncate());
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for i in 1..=5u8 {
                            let filled = rating >= i;
                            let star_text = RichText::new(if filled { "★" } else { "☆" })
                                .size(20.0)
                                .color(if filled { star() } else { ui.visuals().weak_text_color() });
                            if ui.add(egui::Label::new(star_text).sense(Sense::click())).on_hover_text(t!("{i} 星（數字鍵 {i}）", i)).clicked() {
                                self.act(Action::SetRating(ids.clone(), if rating == i { 0 } else { i }));
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.label(RichText::new(t!("標籤")).small().weak());
                    ui.horizontal_wrapped(|ui| {
                        if tags.is_empty() {
                            ui.label(RichText::new(t!("無")).small().weak());
                        }
                        for t in &tags {
                            if chip(ui, t) {
                                self.act(Action::RemoveTag(ids.clone(), t.clone()));
                            }
                        }
                    });
                    for t in inspector::tag_box(ui, &mut self.tag_input, &mut self.tag_pick, &stats.tag_counts, &tags, t!("輸入標籤後按 Enter"), false) {
                        self.act(Action::AddTag(ids.clone(), t));
                    }
                });
            });
        let clicked_out = ctx.input(|i| i.pointer.any_pressed())
            && !ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| area.response.rect.contains(p) || anchor.contains(p));
        let escaped = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
        if clicked_out || escaped {
            self.viewer_tags_open = false;
        }
    }

    /// The 9:16 frame over a landscape video. It follows the clip being played when that
    /// clip has one; dragging it moves the frame and saves it on that clip (undoable).
    pub(super) fn crop_overlay(&mut self, ui: &mut Ui, id: &str, draw: Rect, clip_to: Rect) -> Option<Rect> {
        let shown = self.crop_frame?;
        let pos = self.player.as_ref().map_or(0.0, |p| p.position());
        let it = self.lib.as_ref().and_then(|l| l.items.get(id))?;
        let active = it.clips.iter().find(|c| pos >= c.start && pos < c.end).map(|c| (c.id.clone(), c.crop_x));
        let centre = active.as_ref().and_then(|(_, x)| *x).unwrap_or(shown);
        let w = draw.height() * 9.0 / 16.0;
        if w >= draw.width() || draw.width() <= 1.0 {
            return None;
        }
        let half = w / 2.0 / draw.width();
        let centre = centre.clamp(half, 1.0 - half);
        let frame = Rect::from_center_size(pos2(draw.left() + centre * draw.width(), draw.center().y), vec2(w, draw.height()));
        let painter = ui.painter_at(clip_to);
        let dim = Color32::from_black_alpha(140);
        painter.rect_filled(Rect::from_x_y_ranges(draw.left()..=frame.left(), draw.y_range()), 0.0, dim);
        painter.rect_filled(Rect::from_x_y_ranges(frame.right()..=draw.right(), draw.y_range()), 0.0, dim);
        painter.rect_stroke(frame, 0.0, Stroke::new(2.0_f32, accent()));
        let r = ui.interact(frame, ui.id().with("crop-frame"), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        if r.dragged() {
            let moved = (centre + r.drag_delta().x / draw.width()).clamp(half, 1.0 - half);
            self.crop_frame = Some(moved);
            if let Some((cid, _)) = &active {
                if let Some(it) = self.lib.as_mut().and_then(|lib| lib.items.get_mut(id)) {
                    // Taken when a clip is first changed, not when the drag began:
                    // a drag started before the playhead reached the clip saves too.
                    if self.crop_drag_before.is_none() {
                        self.crop_drag_before = Some(it.clone());
                    }
                    if let Some(c) = it.clips.iter_mut().find(|c| c.id == *cid) {
                        c.crop_x = Some(moved);
                    }
                }
            }
        }
        if r.drag_stopped() {
            if let Some(before) = self.crop_drag_before.take() {
                if let Some(lib) = &mut self.lib {
                    lib.touch(id);
                }
                self.record_undo(vec![before], false);
            }
        }
        Some(frame)
    }

    /// Integrated timeline dock: dual-track chat/loudness activity strip, seek slider,
    /// clip blocks, transport + keycap I/O controls, and volume.
    pub(super) fn player_controls(&mut self, ui: &mut Ui) {
        let Some(p) = &self.player else { return };
        let item_id = p.id.clone();
        let dur = p.duration.max(0.1);
        let pos = p.position();
        let has_curves = self.signals.as_ref().is_some_and(|s| s.id == item_id && (s.chat.is_some() || s.loud.is_some()));
        // The part of the video the timeline shows; a new item starts whole.
        let mut view = match &self.timeline {
            Some((tid, v)) if *tid == item_id => v.clamped(dur),
            _ => TimeView::whole(dur),
        };
        if self.player.as_ref().is_some_and(|p| p.is_playing()) {
            view = view.follow(dur, pos);
        }
        // Update downsampled curve cache before borrowing `self.player` mutably.
        let plot_cols = (ui.available_width() - 32.0).max(1.0) as usize;
        if has_curves {
            if let Some(s) = self.signals.as_ref().filter(|s| s.id == item_id) {
                self.signal_plot_cache.update(&item_id, plot_cols, view, dur, s.chat.as_deref(), s.loud.as_deref());
            }
        }

        let Some(p) = &mut self.player else { return };
        let clips: Vec<crate::model::Clip> = self.lib.as_ref().and_then(|l| l.items.get(&p.id)).map(|i| i.clips.clone()).unwrap_or_default();
        let selected: std::collections::HashSet<String> = self.clip_ui.sel.clone();
        let mut drag = self.clip_ui.drag.clone();
        let mut picked: Option<String> = None;
        let mut range_done: Option<(String, f64, f64)> = None;
        let mark = self.mark;
        let mark_color = info();
        let mut hover = None;

        let mut view_to: Option<TimeView> = None;
        let dock = egui::Frame::none()
            .fill(tokens().bg_panel)
            .stroke(Stroke::new(1.0_f32, tokens().separator))
            .inner_margin(egui::Margin::symmetric(12.0, 8.0))
            .show(ui, |ui| {
                let width = ui.available_width().max(1.0);
                // Every row maps time to x the same way, so a clip, a peak and
                // the playhead line up at any zoom.
                let map = TimeMap { left: ui.cursor().left() + TRACK_INSET, width: (width - 2.0 * TRACK_INSET).max(1.0), view };
                let top = ui.cursor().top();
                if has_curves {
                    if let Some(t) = activity_strip(ui, &self.signal_plot_cache, &map, pos, mark) {
                        p.seek(t);
                    }
                }
                ruler(ui, &map);
                let (bar, r) = ui.allocate_exact_size(vec2(width, 16.0), Sense::click_and_drag());
                {
                    let painter = ui.painter();
                    let track = Rect::from_x_y_ranges(map.left..=map.left + map.width, bar.center().y - 2.0..=bar.center().y + 2.0);
                    painter.rect_filled(track, 2.0, ui.visuals().extreme_bg_color);
                    let played = Rect::from_x_y_ranges(map.left..=map.x(pos), track.y_range());
                    painter.rect_filled(played, 2.0, accent().gamma_multiply(0.7));
                    if map.shows(pos) {
                        painter.circle_filled(pos2(map.x(pos), bar.center().y), 6.0, Color32::WHITE);
                    }
                }
                // Media Foundation follows the drag (nearest keyframe); restarting
                // ffmpeg on every step would stutter, so it seeks on release.
                if let Some(at) = r.interact_pointer_pos() {
                    let t = map.t(at.x);
                    if r.dragged() {
                        p.scrub(t);
                    }
                    if r.drag_stopped() || r.clicked() {
                        p.seek(t);
                    }
                }
                if let (true, Some(at)) = (p.has_frames(), r.hover_pos()) {
                    hover = Some((map.t(at.x), r.id, ui.layer_id(), p.id.clone(), dur));
                }
                let (strip, _) = ui.allocate_exact_size(vec2(width, if clips.is_empty() { 6.0 } else { 13.0 }), Sense::hover());
                let x = |t: f64| map.x(t);
                let t_at = |px: f32| map.t(px);
                ui.painter().rect_filled(strip, 2.0, ui.visuals().extreme_bg_color);
                // Clips on the timeline: click one to select it and jump to its start;
                // drag either end to move its in or out point (one undo step).
                const EDGE: f32 = 5.0;
                for c in &clips {
                    let (mut a, mut b) = (c.start, c.end);
                    if let Some((cid, end, t)) = &drag {
                        if *cid == c.id {
                            if *end {
                                b = *t;
                            } else {
                                a = *t;
                            }
                        }
                    }
                    // Off the stretch shown, unless an end is being dragged
                    // (its release must still arrive).
                    let dragged = drag.as_ref().is_some_and(|(cid, _, _)| *cid == c.id);
                    if (b < view.t0 || a > view.t1) && !dragged {
                        continue;
                    }
                    let block = Rect::from_x_y_ranges(x(a)..=x(b).max(x(a) + 2.0), strip.y_range());
                    let candidate = crate::app::is_candidate(&c.name);
                    let color = if selected.contains(&c.id) { Color32::WHITE } else { accent() };
                    let grips = [(false, x(a)), (true, x(b))].map(|(end, px)| (end, Rect::from_x_y_ranges(px - EDGE..=px + EDGE, strip.y_range())));
                    let (body, edges) = clip_block(ui, block, grips, ui.id().with(&c.id));
                    if candidate {
                        ui.painter().rect_filled(block, 2.0, color.gamma_multiply(0.25));
                        dashed_rect(ui.painter(), block.shrink(0.5), Stroke::new(1.0_f32, color));
                    } else {
                        ui.painter().rect_filled(block, 2.0, if body.hovered() { color.gamma_multiply(1.2) } else { color });
                    }
                    let body = body.on_hover_text(t!("{name}（{start} – {end}）\n點一下選取並跳到開頭；拖曳左右邊緣調整入點／出點", name = c.name, start = fmt_precise(c.start), end = fmt_precise(c.end)));
                    if body.clicked() {
                        picked = Some(c.id.clone());
                        p.seek(c.start);
                    }
                    for (end, g) in edges {
                        let g = g.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                        if g.dragged() {
                            if let Some(pos) = g.interact_pointer_pos() {
                                // At least 0.1 s long; the other end stays put.
                                let t = t_at(pos.x);
                                let t = if end { t.max(c.start + 0.1) } else { t.min(c.end - 0.1) };
                                drag = Some((c.id.clone(), end, t));
                                if !p.is_playing() {
                                    p.scrub(t);
                                }
                            }
                        }
                        if g.drag_stopped() {
                            if let Some((_, _, t)) = drag.take().filter(|(cid, e, _)| *cid == c.id && *e == end) {
                                let (s, e) = if end { (c.start, t) } else { (t, c.end) };
                                range_done = Some((c.id.clone(), s, e));
                                p.seek(if end { e } else { s });
                            }
                        }
                    }
                }
                let painter = ui.painter();
                if let (Some(a), Some(b)) = mark {
                    let band = Rect::from_x_y_ranges(x(a.min(b))..=x(a.max(b)), strip.y_range());
                    painter.rect_filled(band, 2.0, mark_color.gamma_multiply(0.6));
                }
                for (m, label) in [(mark.0, "I"), (mark.1, "O")] {
                    if let Some(t) = m.filter(|t| map.shows(*t)) {
                        let px = x(t);
                        painter.line_segment([pos2(px, bar.top()), pos2(px, strip.bottom())], Stroke::new(2.0_f32, mark_color));
                        painter.text(pos2(px + 3.0, bar.top()), Align2::LEFT_TOP, label, FontId::proportional(11.0), mark_color);
                    }
                }
                // The whole video in a thin bar, with the part shown framed:
                // drag or click it to move there.
                if view.span() < dur - 1e-6 {
                    ui.add_space(2.0);
                    let (mini, mr) = ui.allocate_exact_size(vec2(width, 7.0), Sense::click_and_drag());
                    let whole = TimeMap { left: map.left, width: map.width, view: TimeView::whole(dur) };
                    let painter = ui.painter();
                    painter.rect_filled(mini, 2.0, ui.visuals().extreme_bg_color);
                    let frame = Rect::from_x_y_ranges(whole.x(view.t0)..=whole.x(view.t1).max(whole.x(view.t0) + 3.0), mini.y_range());
                    painter.rect_filled(frame, 2.0, accent().gamma_multiply(0.45));
                    painter.circle_filled(pos2(whole.x(pos), mini.center().y), 2.0, Color32::WHITE);
                    if let Some(at) = mr.interact_pointer_pos().filter(|_| mr.dragged() || mr.clicked()) {
                        view_to = Some(TimeView::around(dur, whole.t(at.x), view.span() / 2.0));
                    }
                    mr.on_hover_text(t!("整場；框起來的是時間軸上顯示的部分，拖曳移動"));
                }
                // Ctrl+wheel zooms around the pointer, the wheel moves along.
                let area = Rect::from_x_y_ranges(bar.left()..=bar.right(), top..=ui.cursor().top());
                if ui.rect_contains_pointer(area) {
                    let (scroll, ctrl, pointer) = ui.input(|i| (i.raw_scroll_delta, i.modifiers.command, i.pointer.hover_pos()));
                    let along = if scroll.x != 0.0 { scroll.x } else { scroll.y };
                    if ctrl && scroll.y != 0.0 {
                        let at = pointer.map_or(pos, |p| map.t(p.x));
                        view_to = Some(view.zoom(dur, at, if scroll.y > 0.0 { 0.8 } else { 1.25 }));
                    } else if along != 0.0 && view.span() < dur - 1e-6 {
                        view_to = Some(view.pan(dur, -(along as f64) / map.width as f64 * view.span()));
                    }
                }

                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    let label = if p.is_playing() { "⏸" } else { "▶" };
                    let play_btn = egui::Button::new(RichText::new(label).size(15.0).color(Color32::WHITE))
                        .fill(tokens().selection_bg);
                    if ui.add_sized([36.0, 26.0], play_btn).on_hover_text(t!("播放／暫停（空白鍵；K 暫停並回到 1×）\nL 播放，再按 2×、4×；J 倒播，再按加快\n← → 跳 5 秒、Shift+← → 跳 1 秒、, . 逐格、Home / End 開頭 / 結尾")).clicked() {
                        p.toggle();
                    }
                    let rate = p.rate();
                    if rate != 1.0 {
                        let text = if rate < 0.0 { format!("◀◀ {}×", -rate) } else { format!("{rate}×") };
                        ui.label(RichText::new(text).strong().color(accent())).on_hover_text(t!("播放速度；按 K 回到正常速度"));
                    }
                    ui.label(RichText::new(format!("{} / {}", fmt_precise(pos), fmt_duration(p.duration))).monospace().color(tokens().text))
                        .on_hover_text(t!("播放引擎：{engine_name}（可在設定 →「預覽與播放」更改）", engine_name = p.engine_name()));
                    ui.separator();
                    if ui.button(t!("入點 (I)")).on_hover_text(t!("把目前位置設為片段開頭（快速鍵 I）")).clicked() {
                        self.mark.0 = Some(pos);
                    }
                    if ui.button(t!("出點 (O)")).on_hover_text(t!("把目前位置設為片段結尾（快速鍵 O）")).clicked() {
                        self.mark.1 = Some(pos);
                    }
                    if mark.0.is_some() || mark.1.is_some() {
                        let (start, end) = crate::app::clip_from_marks(mark, pos, p.duration);
                        let add_btn = egui::Button::new(RichText::new(t!("＋ 加入片段 (Enter)")).color(accent()))
                            .fill(tokens().accent_soft)
                            .stroke(Stroke::new(1.0_f32, accent().gamma_multiply(0.6)));
                        if ui.add(add_btn).on_hover_text(t!("加入片段（快速鍵 Enter）")).clicked() {
                            self.acts.borrow_mut().push(Action::AddClip(p.id.clone(), start, end, None));
                        }
                        if ui.small_button("✖").on_hover_text(t!("清除入點／出點")).clicked() {
                            self.mark = (None, None);
                        }
                    }
                    if p.has_frames() && ui.button("📷").on_hover_text(t!("擷取目前畫面成圖片")).clicked() {
                        self.acts.borrow_mut().push(Action::CaptureFrame(p.id.clone(), pos));
                    }
                    if p.has_frames() && ui.button("🖼").on_hover_text(t!("把目前畫面設為這部影片的縮圖")).clicked() {
                        self.acts.borrow_mut().push(Action::FrameAsThumbnail(p.id.clone(), pos));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut volume = p.volume;
                        ui.spacing_mut().slider_width = 80.0;
                        if ui.add(egui::Slider::new(&mut volume, 0.0..=1.0).show_value(false)).changed() {
                            p.set_volume(volume);
                            self.config.volume = volume;
                        }
                        ui.label(RichText::new("🔊").color(tokens().text_muted));
                        ui.separator();
                        let whole = view.span() >= dur - 1e-6;
                        if ui.add_enabled(!whole, egui::Button::new(RichText::new(t!("整場")).small())).on_hover_text(t!("時間軸顯示整場")).clicked() {
                            view_to = Some(TimeView::whole(dur));
                        }
                        if ui.small_button("＋").on_hover_text(t!("放大時間軸（Ctrl＋滾輪，以游標為中心）")).clicked() {
                            view_to = Some(view.zoom(dur, pos, 0.5));
                        }
                        if ui.add_enabled(!whole, egui::Button::new(RichText::new("－").small())).on_hover_text(t!("縮小時間軸")).clicked() {
                            view_to = Some(view.zoom(dur, pos, 2.0));
                        }
                        if !whole {
                            ui.label(RichText::new(format!("{} – {}", fmt_duration(view.t0), fmt_duration(view.t1))).small().monospace().weak());
                        }
                    });
                });
                if let Some(e) = &p.error {
                    ui.label(RichText::new(e).small().color(danger()));
                }
            });
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(DOCK_HEIGHT), dock.response.rect.height()));
        self.timeline = Some((item_id.clone(), view_to.unwrap_or(view)));
        self.clip_ui.drag = drag;
        if let Some(cid) = picked {
            self.clip_ui.sel = std::collections::HashSet::from([cid]);
        }
        if let Some((cid, start, end)) = range_done {
            self.acts.borrow_mut().push(Action::SetClipRange(item_id, cid, start, end));
        }
        // The frame at the hovered time, above the pointer.
        if let Some((t, widget, layer, id, dur)) = hover {
            let frame = self.scrub_frame(&id, t, dur);
            egui::show_tooltip_at_pointer(ui.ctx(), layer, widget.with("scrub"), |ui| {
                match frame {
                    Some(tex) => {
                        ui.image(tex);
                    }
                    None => {
                        ui.spinner();
                    }
                }
                ui.label(RichText::new(fmt_precise(t)).small());
            });
        }
    }

    /// Three spacious studio tabs beside the player: Clips, Subtitles, Highlights.
    /// (Rating & tags live in the studio header's 🏷 整理 popover.)
    pub(super) fn viewer_side(&mut self, ui: &mut Ui, id: &str) {
        let clip_count = self.lib.as_ref().and_then(|l| l.items.get(id)).map_or(0, |i| i.clips.len());
        let cue_count = self.subs.as_ref().map_or(0, |s| s.cues.len());
        ui.add_space(4.0);
        ui.columns(3, |cols| {
            cols[0].vertical_centered_justified(|ui| {
                ui.selectable_value(&mut self.viewer_tab, ViewerTab::Clips, t!("✂ 片段 ({clip_count})", clip_count));
            });
            cols[1].vertical_centered_justified(|ui| {
                ui.selectable_value(&mut self.viewer_tab, ViewerTab::Subtitles, t!("💬 字幕 ({cue_count})", cue_count));
            });
            cols[2].vertical_centered_justified(|ui| {
                ui.selectable_value(&mut self.viewer_tab, ViewerTab::Highlights, t!("⚡ 精華"));
            });
        });
        ui.separator();
        match self.viewer_tab {
            ViewerTab::Clips => self.clips_panel(ui, id),
            ViewerTab::Subtitles => self.subtitles_panel(ui, id),
            ViewerTab::Highlights => crate::app::candidates_ui(self, ui, id),
        }
    }

    pub(super) fn clips_panel(&mut self, ui: &mut Ui, id: &str) {
        let pos = self.player.as_ref().map_or(0.0, |p| p.position());
        if self.mark.0.is_some() || self.mark.1.is_some() {
            let show = |m: Option<f64>| m.map(fmt_precise).unwrap_or_else(|| "—".to_string());
            egui::Frame::none()
                .fill(tokens().accent_soft)
                .rounding(rounding())
                .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                .show(ui, |ui| {
                    ui.label(RichText::new(t!("入點 {mark_in}   →   出點 {mark_out}", mark_in = show(self.mark.0), mark_out = show(self.mark.1))).small().color(accent()));
                });
            ui.add_space(4.0);
        }

        let mut pending = Vec::new();
        let (mut play, mut seek) = (None, None);
        let Some(it) = self.lib.as_ref().and_then(|l| l.items.get(id)) else { return };
        let landscape = it.kind == MediaKind::Video && it.width > it.height;
        let video = it.kind == MediaKind::Video;
        let presets = self.config.export_presets.clone();
        let mut clips = it.clips.clone();

        ui.horizontal(|ui| {
            ui.checkbox(&mut self.clip_loop, t!("循環播放")).on_hover_text(t!("按片段的 ▶ 播放時，到出點就回到入點重播"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = match self.config.clip_sort {
                    ClipSort::Start => t!("依時間"),
                    ClipSort::Name => t!("依名稱"),
                    ClipSort::Score => t!("依分數"),
                };
                egui::ComboBox::from_id_salt("clip-sort").width(86.0).selected_text(RichText::new(label).small()).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.config.clip_sort, ClipSort::Start, t!("依開始時間"));
                    ui.selectable_value(&mut self.config.clip_sort, ClipSort::Name, t!("依名稱"));
                    ui.selectable_value(&mut self.config.clip_sort, ClipSort::Score, t!("依精華分數")).on_hover_text(t!("自動找到的候選依聊天和音量的突出程度排列，最突出的在前"));
                });
            });
        });

        if clips.is_empty() {
            ui.add_space(12.0);
            egui::Frame::none()
                .fill(tokens().bg_elevated)
                .stroke(Stroke::new(1.0_f32, tokens().separator))
                .rounding(rounding())
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(t!("尚無片段")).strong());
                    ui.add_space(4.0);
                    ui.label(RichText::new(t!("播放時按 I 設入點、O 設出點，再按 Enter 加入片段；或到「⚡ 精華」分頁自動偵測直播高峰。")).small().weak());
                });
            return;
        }
        self.clip_ui.sel.retain(|c| clips.iter().any(|x| x.id == *c));
        match self.config.clip_sort {
            ClipSort::Start => {}
            ClipSort::Name => clips.sort_by(|a, b| a.name.cmp(&b.name).then(a.start.total_cmp(&b.start))),
            ClipSort::Score => clips.sort_by(|a, b| b.score.unwrap_or(f32::MIN).total_cmp(&a.score.unwrap_or(f32::MIN)).then(a.start.total_cmp(&b.start))),
        }
        let candidates = clips.iter().filter(|c| is_candidate(&c.name)).count();
        let mods = ui.input(|i| i.modifiers);

        if candidates > 0 && ui.small_button(t!("刪除所有未保留的候選（{candidates}）", candidates)).clicked() {
            pending.push(Action::DeleteCandidates(id.to_string()));
        }
        // Kept clips (not candidates) as YouTube chapters, for the video's description.
        let kept: Vec<(f64, String)> = clips.iter().filter(|c| !is_candidate(&c.name)).map(|c| (c.start, c.name.clone())).collect();
        if !kept.is_empty() && ui.small_button(t!("📋 複製為 YouTube 章節")).on_hover_text(t!("把保留的片段依開始時間寫成章節（第一個是 0:00），貼到影片說明")).clicked() {
            let (text, ok) = crate::media::youtube_chapters(&kept, t!("開頭"));
            ui.ctx().copy_text(text);
            if ok {
                self.toast(t!("已複製 YouTube 章節"));
            } else {
                self.toast(t!("已複製，但 YouTube 需要至少 3 個章節、每段至少 10 秒才會顯示"));
            }
        }
        // Always there, so selecting does not move the list under the pointer.
        let sel: Vec<String> = clips.iter().filter(|c| self.clip_ui.sel.contains(&c.id)).map(|c| c.id.clone()).collect();
        let any = !sel.is_empty();
        ui.horizontal_wrapped(|ui| {
            let label = if any { RichText::new(t!("已選取 {n}", n = sel.len())).small().color(accent()) } else { RichText::new(t!("Ctrl／Shift＋點選多選")).small().weak() };
            ui.label(label);
            ui.add_enabled_ui(any, |ui| {
                ui.menu_button(RichText::new(t!("輸出 ▼")).small(), |ui| {
                    if let Some(p) = preset_menu(ui, &presets, video) {
                        pending.push(Action::ExportClips(id.to_string(), sel.clone(), p));
                    }
                })
                .response
                .on_hover_text(t!("用輸出預設組寫成檔案；預設組在設定 →「直播精華」"));
            });
            if sel.len() >= 2 {
                ui.menu_button(RichText::new(t!("合併輸出 ▼")).small(), |ui| {
                    for (i, p) in presets.iter().enumerate() {
                        if p.shape == crate::config::ExportShape::Copy {
                            continue;
                        }
                        if !video && p.shape == crate::config::ExportShape::Vertical {
                            continue;
                        }
                        if ui.button(&p.name).clicked() {
                            pending.push(Action::ExportMergedClips(id.to_string(), sel.clone(), i));
                            ui.close_menu();
                        }
                    }
                })
                .response
                .on_hover_text(t!("將選取的片段依時間順序合併成單一影片輸出"));
            }
            if ui.add_enabled(any, egui::Button::new(RichText::new(t!("刪除")).small())).on_hover_text("Delete").clicked() {
                pending.push(Action::DeleteClips(id.to_string(), sel.clone()));
            }
            if any && ui.small_button(t!("取消")).clicked() {
                self.clip_ui.sel.clear();
            }
        });
        ui.add_space(2.0);

        let quick = crate::config::last_preset_index(&presets, self.config.last_export_preset.as_deref(), video);
        let mut click: Option<(usize, bool)> = None;
        ScrollArea::vertical().id_salt("clips").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            for (n, c) in clips.iter().enumerate() {
                let active = pos >= c.start && pos < c.end;
                let selected = self.clip_ui.sel.contains(&c.id);
                let candidate = is_candidate(&c.name);
                let (rect, row) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
                let fill = if selected {
                    tokens().accent_soft
                } else if active {
                    accent().gamma_multiply(0.14)
                } else if row.hovered() {
                    ui.visuals().widgets.hovered.weak_bg_fill
                } else {
                    tokens().bg_elevated
                };
                ui.painter().rect_filled(rect, rounding(), fill);
                if selected {
                    ui.painter().rect_stroke(rect, rounding(), Stroke::new(1.0_f32, accent().gamma_multiply(0.8)));
                } else if candidate {
                    dashed_rect(ui.painter(), rect.shrink(0.5), Stroke::new(1.0_f32, ui.visuals().weak_text_color()));
                } else {
                    ui.painter().rect_stroke(rect, rounding(), Stroke::new(1.0_f32, tokens().separator));
                }
                if selected || active {
                    let bar = Rect::from_min_max(rect.min + vec2(0.0, 5.0), pos2(rect.min.x + 2.5, rect.max.y - 5.0));
                    ui.painter().rect_filled(bar, 1.5, accent());
                }
                if row.clicked() {
                    click = Some((n, false));
                }
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(8.0, 5.0))), |ui| {
                    ui.horizontal(|ui| {
                        if ui.small_button("▶").on_hover_text(t!("播放這個片段，到出點停止")).clicked() {
                            play = Some((c.start, c.end));
                        }
                        let len = RichText::new(fmt_duration(c.end - c.start)).small().monospace().color(accent());
                        let editing = self.clip_ui.renaming.as_ref().is_some_and(|e| e.id == c.id);
                        let w = (ui.available_width() - 78.0).max(40.0);
                        if editing {
                            let Some(InlineEdit { id: cid, draft, focused, .. }) = self.clip_ui.renaming.as_mut() else { return };
                            let r = ui.add(TextEdit::singleline(draft).desired_width(w));
                            if !*focused {
                                r.request_focus();
                                *focused = true;
                            } else if r.lost_focus() {
                                if !ui.input(|i| i.key_pressed(Key::Escape)) {
                                    pending.push(Action::RenameClip(id.to_string(), cid.clone(), draft.clone()));
                                }
                                self.clip_ui.renaming = None;
                            }
                        } else {
                            // A candidate an extension named shows the name it gets once kept.
                            let shown = match (&c.title, candidate) {
                                (Some(title), true) => format!("{} · {title}", c.name),
                                _ => c.name.clone(),
                            };
                            let text = if candidate { RichText::new(shown).italics().weak() } else { RichText::new(shown).strong() };
                            let r = ui.allocate_ui_with_layout(vec2(w, 18.0), Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(text).truncate().sense(Sense::click()))).inner;
                            if r.on_hover_text(t!("點一下重新命名；Ctrl／Shift＋點一下多選")).clicked() {
                                click = Some((n, true));
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.menu_button("…", |ui| {
                                ui.menu_button(t!("輸出"), |ui| {
                                    if landscape && c.crop_x.is_none() {
                                        ui.label(RichText::new(t!("還沒設定 9:16 框，直式會裁切畫面中央")).small().weak());
                                    }
                                    if let Some(p) = preset_menu(ui, &presets, video) {
                                        pending.push(Action::ExportClip(id.to_string(), c.id.clone(), p));
                                    }
                                });
                                if ui.button(t!("重新命名")).clicked() {
                                    self.clip_ui.renaming = Some(InlineEdit::new(c.id.clone(), c.name.clone(), false));
                                    ui.close_menu();
                                }
                                if ui.button(t!("刪除片段")).clicked() {
                                    pending.push(Action::DeleteClips(id.to_string(), vec![c.id.clone()]));
                                    ui.close_menu();
                                }
                            });
                            if let Some(p) = quick {
                                let tip = t!("用「{name}」輸出（上次用的預設組；其他預設組在「…」→「輸出」）", name = presets[p].name);
                                if ui.small_button("⇩").on_hover_text(tip).clicked() {
                                    pending.push(Action::ExportClip(id.to_string(), c.id.clone(), p));
                                }
                            }
                            ui.label(len).on_hover_text(t!("片段長度"));
                            if let Some(last) = c.exported.last() {
                                let list = c.exported.iter().rev().map(|e| format!("{}  {}  {}", fmt_time(e.at), e.preset, e.path.display())).collect::<Vec<_>>().join("\n");
                                ui.label(RichText::new("✓").small().color(good())).on_hover_text(t!("已輸出 {n} 次，最近一次：{preset}\n\n{list}", n = c.exported.len(), preset = last.preset, list));
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        let range = format!("{} → {}", fmt_precise(c.start), fmt_precise(c.end));
                        let r = ui.add(egui::Label::new(RichText::new(range).small().monospace().weak()).sense(Sense::click()));
                        let tip = match &c.note {
                            Some(note) => t!("跳到片段開頭\n\n為什麼選這段：{note}{s}", note, s = c.score.map_or(String::new(), |s| t!("\n分數 {s}", s = format!("{:.1}", s)))),
                            None => t!("跳到片段開頭").to_string(),
                        };
                        if c.note.is_some() {
                            ui.label(RichText::new("ⓘ").small().weak()).on_hover_text(&tip);
                        }
                        if r.on_hover_text(tip).clicked() {
                            seek = Some(c.start);
                        }
                        if candidate {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button(t!("刪除")).on_hover_text(t!("刪除這個候選")).clicked() {
                                    pending.push(Action::DeleteClips(id.to_string(), vec![c.id.clone()]));
                                }
                                if ui.small_button(t!("保留")).on_hover_text(t!("改成一般片段")).clicked() {
                                    pending.push(Action::KeepClip(id.to_string(), c.id.clone()));
                                }
                            });
                        }
                    });
                });
            }
        });

        // Ctrl toggles, Shift selects the run from the last clicked; a plain click
        // on the name edits it, elsewhere on the row selects that clip alone.
        if let Some((n, on_name)) = click {
            let cid = clips[n].id.clone();
            if mods.command {
                if !self.clip_ui.sel.remove(&cid) {
                    self.clip_ui.sel.insert(cid.clone());
                }
                self.clip_ui.anchor = Some(cid);
            } else if mods.shift {
                let from = self.clip_ui.anchor.as_ref().and_then(|a| clips.iter().position(|c| c.id == *a)).unwrap_or(n);
                let (lo, hi) = (from.min(n), from.max(n));
                self.clip_ui.sel = clips[lo..=hi].iter().map(|c| c.id.clone()).collect();
            } else {
                self.clip_ui.sel = std::iter::once(cid.clone()).collect();
                self.clip_ui.anchor = Some(cid.clone());
                if on_name {
                    self.clip_ui.renaming = Some(InlineEdit::new(cid, clips[n].name.clone(), false));
                }
            }
        }
        if let Some(p) = &mut self.player {
            if let Some((a, b)) = play {
                p.play_range(a, b);
            } else if let Some(t) = seek {
                p.seek(t);
            }
        }
        if self.clip_exporting() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(t!("正在輸出片段…")).small());
            });
        }
        for a in pending {
            self.act(a);
        }
    }

    pub(super) fn subtitles_panel(&mut self, ui: &mut Ui, id: &str) {
        let pos = self.player.as_ref().map_or(0.0, |p| p.position());
        let playing = self.player.as_ref().is_some_and(|p| p.is_playing());
        let mut pending = Vec::new();
        let (mut seek, mut clip) = (None, None);
        let mut edits: Vec<CueEdit> = Vec::new();
        let mut undo_subs = false;
        let Some(subs) = self.subs.as_mut().filter(|s| s.id == id) else { return };
        match &subs.path {
            None => {
                ui.add_space(8.0);
                egui::Frame::none()
                    .fill(tokens().bg_elevated)
                    .stroke(Stroke::new(1.0_f32, tokens().separator))
                    .rounding(rounding())
                    .inner_margin(12.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(t!("找不到同名的字幕檔（.srt / .vtt）")).strong());
                        ui.add_space(4.0);
                        ui.label(RichText::new(t!("可以直接用本機 Whisper 產生繁體中文字幕，或手動選擇既有的字幕檔。")).small().weak());
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            let whisper_btn = egui::Button::new(RichText::new(t!("🎤 用 Whisper 產生字幕…")).color(Color32::WHITE))
                                .fill(tokens().selection_bg);
                            if ui.add(whisper_btn).clicked() {
                                pending.push(Action::OpenWhisper(vec![id.to_string()]));
                            }
                            if ui.button(t!("選擇字幕檔…")).clicked() {
                                pending.push(Action::PickSubtitle(id.to_string()));
                            }
                        });
                    });
            }
            Some(path) => {
                ui.horizontal(|ui| {
                    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    ui.add(egui::Label::new(RichText::new(format!("📄 {name}")).small()).truncate()).on_hover_text(path.display().to_string());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button(t!("更換…")).clicked() {
                            pending.push(Action::PickSubtitle(id.to_string()));
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.sub_overlay, t!("在畫面上顯示字幕"));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !subs.edit.undo.is_empty() && ui.small_button(t!("↩ 復原")).on_hover_text(t!("復原上一個字幕修改（已寫回字幕檔）")).clicked() {
                            undo_subs = true;
                        }
                        ui.toggle_value(&mut subs.edit.tools_open, RichText::new(t!("校對工具")).small());
                    });
                });
                if subs.edit.tools_open {
                    proofreading_tools(ui, &mut subs.edit, &mut edits);
                }
                // Every line stays listed: the hits are marked, and ‹ › or
                // Enter go through them.
                let hits = subs.matching();
                ui.horizontal(|ui| {
                    let nav_w = if subs.search.trim().is_empty() { 0.0 } else { 110.0 };
                    let r = ui.add(TextEdit::singleline(&mut subs.search).hint_text(t!("🔍 搜尋台詞…")).desired_width(ui.available_width() - nav_w));
                    if r.changed() {
                        subs.step_hit(0);
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        let back = ui.input(|i| i.modifiers.shift);
                        subs.step_hit(if back { -1 } else { 1 });
                        r.request_focus();
                    }
                    if nav_w > 0.0 {
                        let hits = subs.matching();
                        if hits.is_empty() {
                            ui.label(RichText::new(t!("沒有符合的台詞")).small().weak());
                        } else {
                            ui.label(RichText::new(format!("{}／{}", subs.hit.min(hits.len() - 1) + 1, hits.len())).small().monospace());
                            if ui.small_button("‹").on_hover_text(t!("上一個（Shift＋Enter）")).clicked() {
                                subs.step_hit(-1);
                            }
                            if ui.small_button("›").on_hover_text(t!("下一個（Enter）")).clicked() {
                                subs.step_hit(1);
                            }
                        }
                    }
                });
                if subs.cues.is_empty() {
                    ui.label(RichText::new(t!("字幕檔中沒有可讀取的內容")).weak());
                }
                if let Some((a, b)) = subs.edit.picked().filter(|(_, b)| *b < subs.cues.len()) {
                    picked_lines_editor(ui, subs, (a, b), pos, &mut edits, &mut clip);
                }
                let current = subs.at(pos);
                let follow = playing && current.is_some() && current != subs.last_cue && subs.search.is_empty();
                subs.last_cue = current;
                ui.label(RichText::new(t!("點一句跳到該時間並選取（可校對）；Shift＋點一下選一段，可建立片段")).small().weak());
                let row_h = 26.0;
                let mut scroll = ScrollArea::vertical().id_salt("cues").auto_shrink([false, false]);
                let scroll_target = subs.scroll_target(if follow { current } else { None });
                if let Some(target_idx) = scroll_target {
                    let view_h = ui.available_height().max(row_h);
                    let target_y = (target_idx as f32 * row_h - view_h * 0.4).max(0.0);
                    scroll = scroll.vertical_scroll_offset(target_y);
                }
                let picked = subs.edit.picked();
                let mut pick = None;
                scroll.show_rows(ui, row_h, subs.cues.len(), |ui, range| {
                    for i in range {
                        let c = &subs.cues[i];
                        let is_curr = current == Some(i);
                        let is_hit = hits.binary_search(&i).is_ok();
                        let single_line = c.text.replace('\n', " ");
                        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                        let fill = if is_curr {
                            tokens().accent_soft
                        } else if is_hit {
                            star().gamma_multiply(0.18)
                        } else if r.hovered() {
                            ui.visuals().widgets.hovered.weak_bg_fill
                        } else {
                            Color32::TRANSPARENT
                        };
                        ui.painter().rect_filled(rect, 3.0, fill);
                        if is_curr {
                            let bar = Rect::from_min_max(rect.min + vec2(0.0, 3.0), pos2(rect.min.x + 2.0, rect.max.y - 3.0));
                            ui.painter().rect_filled(bar, 1.0, accent());
                        }
                        let picked = picked.is_some_and(|(a, b)| (a..=b).contains(&i));
                        if (subs.focus == Some(i) && !is_curr) || picked {
                            ui.painter().rect_stroke(rect, 3.0, egui::Stroke::new(if picked { 1.5_f32 } else { 1.0_f32 }, accent()));
                        }
                        let ts = fmt_duration(c.start);
                        let ts_w = 46.0;
                        ui.painter().text(rect.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, &ts, FontId::monospace(11.0), accent());
                        let text_rect = Rect::from_min_max(rect.min + vec2(6.0 + ts_w, 0.0), rect.max - vec2(4.0, 0.0));
                        ui.painter().with_clip_rect(text_rect.intersect(ui.clip_rect())).text(
                            text_rect.left_center(),
                            Align2::LEFT_CENTER,
                            &single_line,
                            FontId::proportional(12.0),
                            tokens().text,
                        );
                        if r.clicked() {
                            let extend = ui.input(|i| i.modifiers.shift);
                            pick = Some((i, extend));
                            if !extend {
                                seek = Some(c.start);
                            }
                        }
                        r.on_hover_text(format!("{ts}  {}", c.text)).context_menu(|ui| {
                            if ui.button(t!("從這句建立片段")).clicked() {
                                clip = Some((c.start, c.end, single_line.chars().take(40).collect::<String>()));
                                ui.close_menu();
                            }
                        });
                    }
                });
                if subs.focus.is_some_and(|f| current == Some(f) || seek.is_some()) {
                    subs.focus = None;
                }
                if let Some((i, extend)) = pick {
                    subs.edit.pick(i, extend);
                }
            }
        }
        if let (Some(t), Some(p)) = (seek, &mut self.player) {
            p.seek(t);
            p.play();
        }
        if let Some((a, b, name)) = clip {
            pending.push(Action::AddClip(id.to_string(), a, b, Some(name)));
        }
        for e in edits {
            self.edit_subtitles(e);
        }
        if undo_subs {
            self.undo_subtitles();
        }
        for a in pending {
            self.act(a);
        }
    }
}

/// 尋找與取代 and moving every line earlier or later.
fn proofreading_tools(ui: &mut Ui, e: &mut crate::app::subtitle_edit::SubEdit, edits: &mut Vec<CueEdit>) {
    egui::Frame::none().fill(tokens().bg_elevated).rounding(rounding()).inner_margin(8.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::Grid::new("sub-tools").num_columns(2).spacing([6.0, 4.0]).show(ui, |ui| {
            ui.label(RichText::new(t!("尋找")).small());
            ui.add(TextEdit::singleline(&mut e.find).desired_width(f32::INFINITY));
            ui.end_row();
            ui.label(RichText::new(t!("取代為")).small());
            ui.horizontal(|ui| {
                ui.add(TextEdit::singleline(&mut e.replace).desired_width(ui.available_width() - 80.0));
                if ui.add_enabled(!e.find.is_empty(), egui::Button::new(RichText::new(t!("全部取代")).small())).clicked() {
                    edits.push(CueEdit::Replace(e.find.clone(), e.replace.clone()));
                }
            });
            ui.end_row();
            ui.label(RichText::new(t!("時間位移")).small());
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut e.shift).speed(0.05).range(-600.0..=600.0).fixed_decimals(2).suffix(t!(" 秒")));
                if ui
                    .add_enabled(e.shift != 0.0, egui::Button::new(RichText::new(t!("套用到全部")).small()))
                    .on_hover_text(t!("所有台詞提早（負數）或延後（正數），字幕整體和聲音對不上時用"))
                    .clicked()
                {
                    edits.push(CueEdit::Shift(e.shift));
                    e.shift = 0.0;
                }
            });
            ui.end_row();
        });
    });
}

/// The picked line's text and times, or what to do with a run of lines.
fn picked_lines_editor(ui: &mut Ui, subs: &mut crate::app::Subtitles, (a, b): (usize, usize), pos: f64, edits: &mut Vec<CueEdit>, clip: &mut Option<(f64, f64, String)>) {
    egui::Frame::none()
        .fill(tokens().bg_elevated)
        .stroke(Stroke::new(1.0_f32, accent()))
        .rounding(rounding())
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if a != b {
                let (start, end) = (subs.cues[a].start, subs.cues[b].end);
                ui.label(RichText::new(t!("已選 {n} 句（{from} → {to}）", n = b - a + 1, from = fmt_precise(start), to = fmt_precise(end))).small());
                ui.horizontal_wrapped(|ui| {
                    if ui.button(t!("建立片段")).on_hover_text(t!("從第一句開始到最後一句結束")).clicked() {
                        let name: String = subs.cues[a].text.replace('\n', " ").chars().filter(|c| !c.is_control()).take(40).collect();
                        *clip = Some((start, end, name));
                    }
                    if ui.button(t!("刪除這些台詞")).clicked() {
                        edits.push(CueEdit::Delete((a..=b).collect()));
                    }
                });
                return;
            }
            if subs.edit.draft_for != Some(a) {
                subs.edit.draft = subs.cues[a].text.clone();
                subs.edit.draft_for = Some(a);
            }
            let c = subs.cues[a].clone();
            let r = ui.add(TextEdit::multiline(&mut subs.edit.draft).desired_rows(2).desired_width(f32::INFINITY));
            // Written when the box is left (Esc puts the text back instead).
            if r.lost_focus() {
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    subs.edit.draft = c.text.clone();
                } else if subs.edit.draft.trim() != c.text {
                    edits.push(CueEdit::Text(a, subs.edit.draft.clone()));
                }
            }
            for (label, at, is_end) in [(t!("開始"), c.start, false), (t!("結束"), c.end, true)] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{label} {}", fmt_precise(at))).small().monospace());
                    let set = |t: f64| if is_end { CueEdit::End(a, t) } else { CueEdit::Start(a, t) };
                    if ui.small_button("−0.1").clicked() {
                        edits.push(set(at - 0.1));
                    }
                    if ui.small_button("+0.1").clicked() {
                        edits.push(set(at + 0.1));
                    }
                    if ui.small_button(t!("設為播放位置")).clicked() {
                        edits.push(set(pos));
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                if ui.small_button(t!("合併下一句")).clicked() {
                    edits.push(CueEdit::MergeNext(a));
                }
                if ui.small_button(t!("在播放位置拆開")).on_hover_text(t!("播放位置不在這句裡時，從中間拆開")).clicked() {
                    edits.push(CueEdit::Split(a, pos));
                }
                if ui.small_button(t!("刪除這句")).clicked() {
                    edits.push(CueEdit::Delete(vec![a]));
                }
            });
        });
}

/// Whether the preview shows something worth zooming and paging through
/// as pictures: an image or a PDF page. Not text, nor the system icon of a
/// font or another file.
fn viewer_zoomable(kind: MediaKind, as_text: bool, pdf: bool) -> bool {
    !as_text && (pdf || kind == MediaKind::Image)
}

/// How wide the info line beside the name may be: what is left once the
/// buttons after it have their room, or nothing when too little is left to
/// read. It never reaches into the buttons.
fn header_info_width(available: f32, reserve: f32) -> f32 {
    let left = available - reserve;
    if left < 80.0 {
        0.0
    } else {
        left
    }
}

/// Chat activity (bars) and loudness (line) over the part of the video the
/// timeline shows, lined up with the bar below, with the I/O range. Returns
/// the time clicked.
fn activity_strip(ui: &mut Ui, cache: &SignalPlotCache, map: &TimeMap, pos: f64, mark: (Option<f64>, Option<f64>)) -> Option<f64> {
    let width = ui.available_width().max(1.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 40.0), Sense::click());
    let inner = Rect::from_x_y_ranges(map.left..=map.left + map.width, rect.y_range());
    let inner_w = map.width;
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, tokens().bg_sunken);
    painter.rect_stroke(rect, 4.0, Stroke::new(1.0_f32, tokens().separator));

    // Selected I/O range band across the activity strip.
    if let (Some(a), Some(b)) = mark {
        let (xa, xb) = (map.x(a.min(b)), map.x(a.max(b)));
        let band = Rect::from_x_y_ranges(xa..=xb, rect.y_range());
        painter.rect_filled(band, 0.0, tokens().accent_soft);
    }

    if !cache.chat.is_empty() {
        let step = inner_w / cache.chat.len() as f32;
        for (c, &norm) in cache.chat.iter().enumerate() {
            if norm <= 0.005 {
                continue;
            }
            let h = norm * (inner.height() - 2.0);
            let x = inner.left() + (c as f32 + 0.5) * step;
            painter.line_segment([pos2(x, inner.bottom()), pos2(x, inner.bottom() - h)], Stroke::new(step.max(1.0), accent().gamma_multiply(0.72)));
        }
    }
    if !cache.loud.is_empty() {
        let step = inner_w / cache.loud.len() as f32;
        let points: Vec<egui::Pos2> = cache
            .loud
            .iter()
            .enumerate()
            .map(|(c, &norm)| pos2(inner.left() + (c as f32 + 0.5) * step, inner.bottom() - norm * (inner.height() - 2.0)))
            .collect();
        painter.add(egui::Shape::line(points, Stroke::new(1.1_f32, info())));
    }
    if map.shows(pos) {
        let x = map.x(pos);
        painter.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(1.5_f32, Color32::WHITE));
    }
    let resp = resp.on_hover_text(t!("橘色：聊天熱度　藍色：音量（點一下跳到該時間）"));
    resp.clicked().then(|| resp.interact_pointer_pos()).flatten().map(|p| map.t(p.x))
}

/// An audio file's average bitrate, from its size and length.
fn audio_kbps(bytes: u64, secs: f64) -> Option<u64> {
    (secs.is_finite() && secs >= 1.0 && bytes > 0).then(|| (bytes as f64 * 8.0 / secs / 1000.0).round() as u64)
}

/// Time marks over the bar, as far apart as the zoom allows.
fn ruler(ui: &mut Ui, map: &TimeMap) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(1.0), 14.0), Sense::hover());
    let painter = ui.painter_at(rect.expand2(vec2(30.0, 0.0)));
    let step = tick_step(map.view.span(), map.width);
    let mut t = (map.view.t0 / step).ceil() * step;
    while t <= map.view.t1 + 1e-9 {
        let x = map.x(t);
        painter.line_segment([pos2(x, rect.bottom() - 4.0), pos2(x, rect.bottom())], Stroke::new(1.0_f32, tokens().text_muted));
        painter.text(pos2(x + 2.0, rect.bottom() - 3.0), Align2::LEFT_BOTTOM, fmt_duration(t), FontId::monospace(10.0), tokens().text_muted);
        t += step;
    }
}

/// The marks' spacing in seconds: the first round step that leaves room for a label.
fn tick_step(span: f64, width: f32) -> f64 {
    const STEPS: [f64; 16] = [1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0, 7200.0, 10800.0, 21600.0];
    let per_px = span / width.max(1.0) as f64;
    STEPS.iter().copied().find(|s| s / per_px >= 70.0).unwrap_or(STEPS[STEPS.len() - 1])
}

/// The timeline dock's height last frame, so the picture above leaves it room.
const DOCK_HEIGHT: &str = "viewer-dock-height";
/// Space at each end of the timeline rows, so the playhead dot fits.
const TRACK_INSET: f32 = 7.0;
/// The shortest stretch the timeline zooms in to.
const MIN_SPAN: f64 = 2.0;

/// The stretch of a video the timeline shows, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeView {
    pub t0: f64,
    pub t1: f64,
}

impl TimeView {
    pub fn whole(dur: f64) -> Self {
        Self { t0: 0.0, t1: dur.max(MIN_SPAN.min(dur)).max(0.001) }
    }

    pub fn span(&self) -> f64 {
        self.t1 - self.t0
    }

    /// `half` seconds each side of `center`, moved inside the video.
    pub fn around(dur: f64, center: f64, half: f64) -> Self {
        Self { t0: center - half, t1: center + half }.clamped(dur)
    }

    /// Inside 0..=dur and at least `MIN_SPAN` long (or the whole of a shorter video).
    pub fn clamped(self, dur: f64) -> Self {
        let whole = Self::whole(dur);
        let span = self.span().clamp(MIN_SPAN.min(whole.span()), whole.span());
        if !span.is_finite() || !self.t0.is_finite() {
            return whole;
        }
        let t0 = self.t0.clamp(0.0, whole.t1 - span);
        Self { t0, t1: t0 + span }
    }

    /// `factor` times as long (below 1 zooms in), keeping `at` where it is on screen.
    pub fn zoom(self, dur: f64, at: f64, factor: f64) -> Self {
        let at = at.clamp(self.t0, self.t1);
        let share = if self.span() > 0.0 { (at - self.t0) / self.span() } else { 0.5 };
        let span = (self.span() * factor).clamp(MIN_SPAN.min(dur), Self::whole(dur).span());
        Self { t0: at - span * share, t1: at - span * share + span }.clamped(dur)
    }

    pub fn pan(self, dur: f64, by: f64) -> Self {
        Self { t0: self.t0 + by, t1: self.t1 + by }.clamped(dur)
    }

    /// While playing: when the playhead leaves the stretch shown, the next
    /// stretch starts just before it.
    pub fn follow(self, dur: f64, pos: f64) -> Self {
        if pos >= self.t0 && pos <= self.t1 {
            return self;
        }
        Self { t0: pos - self.span() * 0.1, t1: pos + self.span() * 0.9 }.clamped(dur)
    }
}

/// Time ↔ x for one row of the timeline.
pub struct TimeMap {
    pub left: f32,
    pub width: f32,
    pub view: TimeView,
}

impl TimeMap {
    pub fn x(&self, t: f64) -> f32 {
        let share = ((t - self.view.t0) / self.view.span().max(1e-9)).clamp(0.0, 1.0);
        self.left + share as f32 * self.width
    }

    pub fn t(&self, x: f32) -> f64 {
        let share = ((x - self.left) / self.width.max(1.0)).clamp(0.0, 1.0) as f64;
        self.view.t0 + share * self.view.span()
    }

    pub fn shows(&self, t: f64) -> bool {
        t >= self.view.t0 && t <= self.view.t1
    }
}

/// The export presets that fit the item, as menu buttons; returns the index clicked.
/// Vertical presets need a video: a landscape one is cropped, a portrait one scaled.
fn preset_menu(ui: &mut Ui, presets: &[crate::config::ExportPreset], video: bool) -> Option<usize> {
    use crate::config::ExportShape;
    let mut picked = None;
    for (i, p) in presets.iter().enumerate() {
        let mut what = vec![p.shape.label().to_string()];
        if p.shape == ExportShape::Vertical && p.full_hd {
            what.push("1080×1920".into());
        }
        if p.loudnorm && p.shape != ExportShape::Copy {
            what.push("-14 LUFS".into());
        }
        if p.subtitles && video && matches!(p.shape, ExportShape::Original | ExportShape::Vertical) {
            what.push(t!("燒入字幕").into());
        }
        if !video && p.shape == ExportShape::Vertical {
            continue;
        }
        what.push(match &p.folder {
            Some(f) => t!("存到 {f}", f = f.display()),
            None => t!("存到資源庫的 captures").into(),
        });
        if p.import {
            what.push(t!("加入資源庫").into());
        }
        if ui.button(&p.name).on_hover_text(what.join(t!("・"))).clicked() {
            picked = Some(i);
            ui.close_menu();
        }
    }
    picked
}

/// A rectangle outlined with dashes: a candidate clip not kept yet.
fn dashed_rect(painter: &egui::Painter, rect: Rect, stroke: Stroke) {
    let pts = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()];
    painter.extend(egui::Shape::dashed_line(&pts, stroke, 4.0, 3.0));
}

/// A clip's block on the timeline and the grips on its two ends (`grips`: whether
/// it is the out point, and its area). The block's response also reports clicks on
/// the grips: a short clip on a long video is narrower than its two grips, and
/// with drag-only grips no click on it would get through (see `hits`).
fn clip_block(ui: &Ui, block: Rect, grips: [(bool, Rect); 2], id: egui::Id) -> (egui::Response, [(bool, egui::Response); 2]) {
    let body = ui.interact(block, id.with("clip-block"), Sense::click());
    let (body, start) = super::hits::with_handle(ui, body, grips[0].1, id.with(("clip-edge", grips[0].0)));
    let (body, end) = super::hits::with_handle(ui, body, grips[1].1, id.with(("clip-edge", grips[1].0)));
    (body, [(grips[0].0, start), (grips[1].0, end)])
}

/// UV coordinates for the four corners (TL, TR, BR, BL) after `rotate_cw` quarter-turns and optional horizontal flip.
fn transformed_uvs(rotate_cw: u8, flip_h: bool) -> [egui::Pos2; 4] {
    let mut uv = match rotate_cw % 4 {
        0 => [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)],
        1 => [pos2(0.0, 1.0), pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0)],
        2 => [pos2(1.0, 1.0), pos2(0.0, 1.0), pos2(0.0, 0.0), pos2(1.0, 0.0)],
        _ => [pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0), pos2(0.0, 0.0)],
    };
    if flip_h {
        uv.swap(0, 1);
        uv.swap(2, 3);
    }
    uv
}

fn paint_transformed_image(painter: &egui::Painter, tex: egui::TextureId, draw: Rect, rotate_cw: u8, flip_h: bool) {
    let uvs = transformed_uvs(rotate_cw, flip_h);
    let corners = [draw.left_top(), draw.right_top(), draw.right_bottom(), draw.left_bottom()];
    let mut mesh = egui::Mesh::with_texture(tex);
    for (pos, uv) in corners.into_iter().zip(uvs) {
        mesh.vertices.push(egui::epaint::Vertex { pos, uv, color: Color32::WHITE });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}

fn paint_checkerboard(painter: &egui::Painter, area: Rect) {
    if area.width() <= 0.0 || area.height() <= 0.0 {
        return;
    }
    let tile = 12.0_f32;
    let light = Color32::from_gray(204);
    let dark = Color32::from_gray(152);
    let clipped = painter.with_clip_rect(area);
    clipped.rect_filled(area, 0.0, light);
    let cols = (area.width() / tile).ceil() as usize;
    let rows = (area.height() / tile).ceil() as usize;
    // Cap tile count so extreme zoom-out doesn't emit tens of thousands of rects.
    let step = ((cols * rows) as f32 / 4000.0).sqrt().ceil().max(1.0);
    let cell = tile * step;
    let cols = (area.width() / cell).ceil() as usize;
    let rows = (area.height() / cell).ceil() as usize;
    for r in 0..rows {
        for c in 0..cols {
            if (r + c) % 2 == 1 {
                let min = pos2(area.left() + c as f32 * cell, area.top() + r as f32 * cell);
                clipped.rect_filled(Rect::from_min_size(min, vec2(cell, cell)), 0.0, dark);
            }
        }
    }
}

/// Computes on-screen subtitle preview metrics `(font_px, bottom_y, max_w, outline_px)`
/// matching the configured burned-in subtitle style inside `target` (the video or active 9:16 crop rect).
fn subtitle_preview_layout(target: Rect, clip_to: Rect, burn_size_pct: f32, burn_margin_pct: f32, burn_outline_1080: f32) -> (f32, f32, f32, f32) {
    let h = target.height().max(1.0);
    let font_px = (h * burn_size_pct / 100.0).clamp(11.0, 64.0);
    let margin_px = h * burn_margin_pct.clamp(0.0, 45.0) / 100.0;
    let bottom_y = (target.bottom() - margin_px).min(clip_to.bottom() - 8.0).max(clip_to.top() + font_px + 8.0);
    let max_w = (target.width() * 0.88).max(40.0);
    let outline_px = (burn_outline_1080 * h / 1080.0).clamp(0.0, 4.0);
    (font_px, bottom_y, max_w, outline_px)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font's preview offered 100%, 適合視窗 and 幻燈片 for its system icon.
    #[test]
    fn zoom_buttons_are_only_for_images_and_pdf_pages() {
        assert!(viewer_zoomable(MediaKind::Image, false, false));
        assert!(viewer_zoomable(MediaKind::Other, false, true), "a PDF");
        assert!(!viewer_zoomable(MediaKind::Other, false, false), "a font or another file");
        assert!(!viewer_zoomable(MediaKind::Other, true, false), "a text file");
        assert!(!viewer_zoomable(MediaKind::Audio, false, false));
    }

    /// The info line (`1 / 2028 · 1920 × 1080 · 9:49:32 · …`) once ran into
    /// the ↩ button: it took all the width the name left.
    #[test]
    fn the_viewer_info_line_stops_before_the_buttons() {
        for (available, reserve) in [(900.0, 520.0), (600.0, 520.0), (1400.0, 300.0)] {
            let w = header_info_width(available, reserve);
            assert!(w + reserve <= available, "{available} {reserve} → {w}");
        }
        assert_eq!(header_info_width(560.0, 520.0), 0.0, "too narrow to read: left out");
    }

    /// A 30-second highlight on a 2-hour stream is a few pixels wide, all of it
    /// under the grips.
    #[test]
    fn a_clip_narrower_than_its_grips_can_still_be_clicked() {
        let (left, right) = (100.0, 106.0);
        let block = Rect::from_x_y_ranges(left..=right, 10.0..=23.0);
        let grip = |px: f32| Rect::from_x_y_ranges(px - 5.0..=px + 5.0, 10.0..=23.0);
        let clicks = super::super::hits::pointer::click(pos2(103.0, 16.0), |ui| {
            let (body, edges) = clip_block(ui, block, [(false, grip(left)), (true, grip(right))], egui::Id::new("clip"));
            (body.clicked(), edges.iter().any(|(_, e)| e.dragged()))
        });
        assert!(clicks.iter().any(|(clicked, _)| *clicked), "the click selects the clip");
        assert!(clicks.iter().all(|(_, dragged)| !dragged), "and doesn't move its ends");
    }

    /// A 9-hour stream's timeline showed the whole stream in 900 pixels: a
    /// 30-second clip was a few pixels wide. Zooming keeps the time under the
    /// cursor where it is, and never leaves the video.
    #[test]
    fn the_timeline_zooms_around_the_cursor_and_stays_inside_the_video() {
        let dur = 9.0 * 3600.0;
        let whole = TimeView::whole(dur);
        assert_eq!(whole, TimeView { t0: 0.0, t1: dur });
        let at = 3600.0;
        let share = |v: TimeView| (at - v.t0) / v.span();
        let mut v = whole;
        for _ in 0..40 {
            let before = share(v);
            v = v.zoom(dur, at, 0.5);
            assert!((share(v) - before).abs() < 1e-6, "{v:?}");
        }
        assert!((v.span() - MIN_SPAN).abs() < 1e-6, "zooms in no further than {MIN_SPAN} s: {v:?}");
        let out = v.zoom(dur, at, 1e9);
        assert!(out.t0 == 0.0 && (out.t1 - dur).abs() < 1e-6, "and out no further than the whole: {out:?}");
        let end = TimeView::around(dur, dur, 60.0);
        assert_eq!((end.t0, end.t1), (dur - 120.0, dur), "a stretch past the end is moved back");
        assert_eq!(end.pan(dur, 1e6), end, "panning stops at the end");
        assert_eq!(end.pan(dur, -1e9).t0, 0.0, "and at the start");
        let short = TimeView::whole(1.0);
        assert_eq!(short.zoom(1.0, 0.5, 0.1), short, "a 1-second sound can't zoom in further");
        assert_eq!(TimeView { t0: f64::NAN, t1: 3.0 }.clamped(dur), whole);
    }

    #[test]
    fn the_timeline_follows_the_playhead_out_of_the_stretch_shown() {
        let v = TimeView { t0: 100.0, t1: 200.0 };
        assert_eq!(v.follow(1000.0, 150.0), v);
        assert_eq!(v.follow(1000.0, 201.0), TimeView { t0: 191.0, t1: 291.0 });
        assert_eq!(v.follow(1000.0, 990.0), TimeView { t0: 900.0, t1: 1000.0 });
    }

    #[test]
    fn an_audio_files_bitrate_comes_from_its_size_and_length() {
        assert_eq!(audio_kbps(4_000_000, 100.0), Some(320), "a 320 kbps MP3");
        assert_eq!(audio_kbps(1_000, 0.2), None, "too short to say");
        assert_eq!(audio_kbps(0, 10.0), None);
        assert_eq!(audio_kbps(1_000, f64::NAN), None);
    }

    #[test]
    fn timeline_marks_leave_room_for_their_labels() {
        for (span, width) in [(10.0, 900.0), (600.0, 900.0), (9.0 * 3600.0, 900.0), (9.0 * 3600.0, 300.0), (3.0, 2000.0)] {
            let step = tick_step(span, width);
            assert!(step / (span / width as f64) >= 70.0, "{span} s in {width} px: every {step} s");
        }
        assert_eq!(tick_step(9.0 * 3600.0, 900.0), 3600.0);
        assert_eq!(tick_step(60.0, 900.0), 5.0);
    }

    #[test]
    fn the_time_map_puts_the_stretch_shown_across_the_row() {
        let map = TimeMap { left: 10.0, width: 100.0, view: TimeView { t0: 50.0, t1: 150.0 } };
        assert_eq!(map.x(50.0), 10.0);
        assert_eq!(map.x(100.0), 60.0);
        assert_eq!(map.x(9999.0), 110.0, "times off the stretch go to its ends");
        assert_eq!(map.t(60.0), 100.0);
        assert!(map.shows(150.0) && !map.shows(151.0));
    }

    #[test]
    fn image_preview_uv_transforms_rotate_clockwise_and_flip_horizontally() {
        assert_eq!(transformed_uvs(0, false), [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)]);
        // 90 deg CW: original bottom-left moves to top-left.
        assert_eq!(transformed_uvs(1, false), [pos2(0.0, 1.0), pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0)]);
        // 4 quarter-turns returns to identity.
        assert_eq!(transformed_uvs(4, false), transformed_uvs(0, false));
        // Horizontal flip mirrors left and right corners.
        assert_eq!(transformed_uvs(0, true), [pos2(1.0, 0.0), pos2(0.0, 0.0), pos2(0.0, 1.0), pos2(1.0, 1.0)]);
    }

    #[test]
    fn subtitle_preview_layout_follows_burn_style_and_9_16_crop_rect() {
        let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0));
        let crop = Rect::from_min_size(pos2(437.5, 0.0), vec2(405.0, 720.0));
        let (font_px, bottom_y, max_w, outline_px) = subtitle_preview_layout(crop, canvas, 5.0, 15.0, 3.0);
        assert!((font_px - 36.0).abs() < 0.1, "5% of 720px height = 36px, got {font_px}");
        assert!((bottom_y - (720.0 - 108.0)).abs() < 0.1, "15% margin from bottom, got {bottom_y}");
        assert!(max_w < crop.width(), "wraps inside 9:16 crop width");
        assert!((outline_px - 2.0).abs() < 0.1, "3px at 1080p scales to 2px at 720p, got {outline_px}");
    }
}
