//! Timeline dock, activity strip, time-view math, image transforms, and preview helpers.

use super::*;

impl App {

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

        let audio_tracks = self.audio_tracks.clone();
        let mut selected_track = self.audio_track;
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
                        if ui
                            .button(t!("🎧 剪出區間"))
                            .on_hover_text(t!("快速剪出目前入出點區間並複製檔案到剪貼簿（可直接 Ctrl+V 貼入剪輯軟體）"))
                            .clicked()
                        {
                            self.acts.borrow_mut().push(Action::SliceRange { id: p.id.clone(), start, end });
                        }
                        if ui.small_button("✖").on_hover_text(t!("清除入點／出點")).clicked() {
                            self.mark = (None, None);
                        }
                    }
                    if let Some((_, s0, s1, path)) = self
                        .clip_ui
                        .last_slice
                        .as_ref()
                        .filter(|(sid, _, _, path)| *sid == p.id && path.is_file())
                    {
                        let chip_label = t!("📦 拖曳區間 ({dur}s)", dur = format!("{:.1}", (s1 - s0).max(0.0)));
                        let chip_btn = egui::Button::new(RichText::new(chip_label).color(info()))
                            .stroke(Stroke::new(1.0_f32, info().gamma_multiply(0.6)))
                            .sense(Sense::click_and_drag());
                        let r = ui
                            .add(chip_btn)
                            .on_hover_text(t!("拖曳到視窗外可直接丟進 Premiere／Resolve／剪映時間軸；點一下再次複製到剪貼簿"));
                        if r.drag_started() || r.dragged() {
                            egui::DragAndDrop::set_payload(ui.ctx(), crate::app::DragFiles(vec![path.clone()]));
                        }
                        if r.clicked() {
                            self.acts.borrow_mut().push(Action::CopySlicedPath(path.clone()));
                        }
                    }
                    if p.has_frames() && ui.button("📷").on_hover_text(t!("擷取目前畫面成圖片")).clicked() {
                        self.acts.borrow_mut().push(Action::CaptureFrame(p.id.clone(), pos));
                    }
                    if p.has_frames() && ui.button("🖼").on_hover_text(t!("把目前畫面設為這部影片的縮圖")).clicked() {
                        self.acts.borrow_mut().push(Action::FrameAsThumbnail(p.id.clone(), pos));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut volume = self.config.effective_volume();
                        ui.spacing_mut().slider_width = 80.0;
                        let vol_resp = ui.add(egui::Slider::new(&mut volume, 0.0..=1.0).show_value(false));
                        if vol_resp.changed() {
                            p.set_volume(volume);
                            self.config.volume = volume;
                            self.config.muted = volume <= 0.001;
                        }
                        if vol_resp.drag_stopped() || (vol_resp.changed() && !vol_resp.dragged()) {
                            self.config.save();
                        }
                        let muted = self.config.muted || self.config.volume <= 0.001;
                        let vol_icon = if muted { "🔇" } else if self.config.volume <= 0.5 { "🔉" } else { "🔊" };
                        if ui.add(egui::Button::new(RichText::new(vol_icon).color(tokens().text_muted)).frame(false)).clicked() {
                            if muted {
                                self.config.muted = false;
                                if self.config.volume <= 0.001 {
                                    self.config.volume = 0.5;
                                }
                            } else {
                                self.config.muted = true;
                            }
                            p.set_volume(self.config.effective_volume());
                            self.config.save();
                        }
                        if audio_tracks.len() >= 2 {
                            let track_label = t!("🔊 音軌 {n}/{total}", n = selected_track + 1, total = audio_tracks.len());
                            egui::ComboBox::from_id_salt("audio-track-select")
                                .width(110.0)
                                .selected_text(track_label)
                                .show_ui(ui, |ui| {
                                    for tr in &audio_tracks {
                                        let label = if !tr.title.is_empty() {
                                            format!("{} — {} ({}ch)", tr.index + 1, tr.title, tr.channels)
                                        } else {
                                            format!("{} ({}, {}ch)", tr.index + 1, tr.codec, tr.channels)
                                        };
                                        ui.selectable_value(&mut selected_track, tr.index, label);
                                    }
                                });
                        }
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
        if selected_track != self.audio_track {
            let switched = self.player.as_mut().is_some_and(|p| p.set_audio_track(selected_track));
            if switched {
                self.audio_track = selected_track;
            } else {
                self.toast(t!("需要 FFmpeg 才能切換多音軌"));
            }
        }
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
}

/// Whether the preview shows something worth zooming and paging through
/// as pictures: an image or a PDF page. Not text, nor the system icon of a
/// font or another file.
pub(super) fn viewer_zoomable(kind: MediaKind, as_text: bool, pdf: bool) -> bool {
    !as_text && (pdf || kind == MediaKind::Image)
}

/// How wide the info line beside the name may be: what is left once the
/// buttons after it have their room, or nothing when too little is left to
/// read. It never reaches into the buttons.
pub(super) fn header_info_width(available: f32, reserve: f32) -> f32 {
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
pub(super) fn audio_kbps(bytes: u64, secs: f64) -> Option<u64> {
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
pub(super) const DOCK_HEIGHT: &str = "viewer-dock-height";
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
pub(super) fn preset_menu(ui: &mut Ui, presets: &[crate::config::ExportPreset], video: bool) -> Option<usize> {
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
pub(super) fn dashed_rect(painter: &egui::Painter, rect: Rect, stroke: Stroke) {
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

pub(super) fn paint_transformed_image(painter: &egui::Painter, tex: egui::TextureId, draw: Rect, rotate_cw: u8, flip_h: bool) {
    let uvs = transformed_uvs(rotate_cw, flip_h);
    let corners = [draw.left_top(), draw.right_top(), draw.right_bottom(), draw.left_bottom()];
    let mut mesh = egui::Mesh::with_texture(tex);
    for (pos, uv) in corners.into_iter().zip(uvs) {
        mesh.vertices.push(egui::epaint::Vertex { pos, uv, color: Color32::WHITE });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}

pub(super) fn paint_checkerboard(painter: &egui::Painter, area: Rect) {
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
pub(super) fn subtitle_preview_layout(target: Rect, clip_to: Rect, burn_size_pct: f32, burn_margin_pct: f32, burn_outline_1080: f32) -> (f32, f32, f32, f32) {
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
