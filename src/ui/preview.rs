//! The full preview: images, the video and audio player, clips and subtitles.

mod side;
mod timeline;

use super::*;
pub use timeline::TimeView;
use timeline::*;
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
        painter.rect_stroke(wave.expand(1.0), 6.0, Stroke::new(1.0_f32, tokens().separator));
        painter.image(tex, wave, UV, Color32::WHITE);
        if dur > 0.0 {
            let mark_col = super::info();
            let x_of = |t: f64| wave.left() + ((t / dur).clamp(0.0, 1.0) as f32) * wave.width();
            let t_of = |px: f32| ((px - wave.left()) / wave.width().max(1.0)).clamp(0.0, 1.0) as f64 * dur;
            if let (Some(a), Some(b)) = self.mark {
                let (lo, hi) = (a.min(b), a.max(b));
                let band = Rect::from_x_y_ranges(x_of(lo)..=x_of(hi).max(x_of(lo) + 2.0), wave.y_range());
                painter.rect_filled(band, 0.0, mark_col.gamma_multiply(0.24));
                painter.rect_stroke(band, 0.0, Stroke::new(1.5_f32, mark_col));
                painter.text(
                    pos2(band.center().x, wave.top() - 6.0),
                    Align2::CENTER_BOTTOM,
                    format!("{} – {} ({:.1}s)", fmt_precise(lo), fmt_precise(hi), (hi - lo).max(0.0)),
                    FontId::monospace(12.0),
                    mark_col,
                );
            }
            for (m, label) in [(self.mark.0, "I"), (self.mark.1, "O")] {
                if let Some(t) = m {
                    let mx = x_of(t);
                    painter.line_segment([pos2(mx, wave.top()), pos2(mx, wave.bottom())], Stroke::new(2.0_f32, mark_col));
                    painter.text(pos2(mx + 4.0, wave.top() + 4.0), Align2::LEFT_TOP, label, FontId::proportional(11.0), mark_col);
                }
            }
            let x = x_of(pos);
            painter.rect_filled(Rect::from_x_y_ranges(wave.left()..=x, wave.y_range()), 0.0, accent().gamma_multiply(0.16));
            painter.line_segment([pos2(x, wave.top()), pos2(x, wave.bottom())], Stroke::new(2.0_f32, Color32::WHITE));
            if resp.drag_started() {
                if let Some(at) = resp.interact_pointer_pos().filter(|at| wave.contains(*at)) {
                    self.clip_ui.wave_drag_anchor = Some(t_of(at.x));
                }
            }
            if resp.dragged() {
                if let (Some(anchor), Some(at)) = (self.clip_ui.wave_drag_anchor, resp.interact_pointer_pos()) {
                    let cur = t_of(at.x);
                    if (cur - anchor).abs() >= 0.04 {
                        self.mark = (Some(anchor.min(cur)), Some(anchor.max(cur)));
                    }
                }
            }
            if resp.drag_stopped() {
                if let Some(anchor) = self.clip_ui.wave_drag_anchor.take() {
                    if let Some((Some(a), Some(b))) = Some(self.mark).filter(|(a, b)| a.is_some() && b.is_some()) {
                        let lo = a.min(b);
                        if (lo - anchor).abs() < dur {
                            p.seek(lo);
                        }
                    }
                }
            } else if let Some(at) = resp.interact_pointer_pos().filter(|at| resp.clicked() && wave.contains(*at)) {
                p.seek(t_of(at.x));
            }
            if resp.hovered() && ui.rect_contains_pointer(wave) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            painter.text(
                pos2(wave.right(), wave.bottom() + 8.0),
                Align2::RIGHT_TOP,
                t!("點一下跳轉　·　在波形上橫向拖曳可直接框選入出點區間"),
                FontId::proportional(12.0),
                tokens().text_muted,
            );
        }
    }

    pub fn viewer_ui(&mut self, ui: &mut Ui) {
        let Some(v) = &self.viewer else { return };
        let id = v.id.clone();
        let (mut zoom, mut pan, mut rotate_cw, mut flip_h, mut checkerboard) = (v.zoom, v.pan, v.rotate_cw, v.flip_h, v.checkerboard);
        let preview_lut = v.preview_lut.clone();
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
        let lut_tex = preview_lut
            .as_deref()
            .and_then(|lid| self.viewer_lut_tex.as_ref().filter(|(iid, l, _)| iid == &id && l == lid))
            .map(|(_, _, tex)| (tex.id(), tex.size_vec2()));
        let tex = match &pdf {
            // Page 1 can stand in with its thumbnail while it renders.
            Some((page, _, _, shown)) => shown.or_else(|| if *page == 0 { self.thumb_tex(&id) } else { None }),
            None => player_tex.or(lut_tex).or(full).or_else(|| self.thumb_tex(&id)),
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
                            if (kind == MediaKind::Image || ext == "cube")
                                && ui
                                    .button("📌")
                                    .on_hover_text(t!("釘選為置頂參考小窗（隨時浮在其他軟體上方對照）"))
                                    .clicked()
                            {
                                self.act(Action::PinReference(id.clone()));
                            }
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
                                    if kind == MediaKind::Image && decodable {
                                        let luts = self.library_lut_items().to_vec();
                                        if !luts.is_empty() || preview_lut.is_some() {
                                            let selected_label = preview_lut
                                                .as_deref()
                                                .and_then(|lid| luts.iter().find(|(id, _)| id == lid).map(|(_, n)| format!("🎨 {n}")))
                                                .unwrap_or_else(|| "🎨 LUT".to_string());
                                            let mut next_lut = preview_lut.clone();
                                            if self.viewer_lut_rx.is_some() {
                                                ui.spinner();
                                            }
                                            egui::ComboBox::from_id_salt("viewer-lut")
                                                .width(110.0)
                                                .selected_text(selected_label)
                                                .show_ui(ui, |ui| {
                                                    ui.selectable_value(&mut next_lut, None, t!("無（原圖）"));
                                                    for (lid, lname) in &luts {
                                                        ui.selectable_value(&mut next_lut, Some(lid.clone()), lname);
                                                    }
                                                })
                                                .response
                                                .on_hover_text(t!("套用資源庫內的 .cube LUT 即時預覽（僅預覽，不改原檔）"));
                                            if next_lut != preview_lut {
                                                self.set_viewer_lut(next_lut);
                                            }
                                        }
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
            let (text_col, outline_col, boxed, outline_scale) = match self.config.burn_preset {
                crate::config::SubtitleStylePreset::ClassicOutline => (Color32::WHITE, Color32::BLACK, false, 1.0_f32),
                crate::config::SubtitleStylePreset::BoxedPill => (Color32::WHITE, Color32::BLACK, true, 0.0_f32),
                crate::config::SubtitleStylePreset::VarietyPop => (Color32::from_rgb(255, 235, 56), Color32::from_rgb(10, 10, 10), false, 1.45_f32),
                crate::config::SubtitleStylePreset::CleanCyan => (Color32::from_rgb(216, 246, 255), Color32::from_rgb(14, 36, 56), false, 1.0_f32),
            };
            let galley = painter.layout(text.clone(), font.clone(), text_col, max_w);
            let at = pos2(target.center().x - galley.size().x / 2.0, bottom_y - galley.size().y);
            let eff_outline = outline_px * outline_scale;
            if boxed || eff_outline < 0.5 {
                painter.rect_filled(Rect::from_min_size(at, galley.size()).expand2(vec2(10.0, 5.0)), 6.0, PILL_BG);
            } else {
                let d = eff_outline;
                for (dx, dy) in [(-d, 0.0), (d, 0.0), (0.0, -d), (0.0, d), (-d, -d), (d, -d), (-d, d), (d, d)] {
                    let g = painter.layout(text.clone(), font.clone(), outline_col, max_w);
                    painter.galley(at + vec2(dx, dy), g, outline_col);
                }
            }
            painter.galley(at, galley, text_col);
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
}
