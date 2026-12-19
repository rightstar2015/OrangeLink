//! Preview right-hand studio tabs: Clips, Subtitles (with proofreading), and Highlights.

use super::*;
use crate::media::CueEdit;

impl App {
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
            if any {
                let nle_btn = egui::Button::new(RichText::new(t!("🎬 傳送到 {nle}", nle = self.config.nle_target.label())).small());
                if ui.add(nle_btn).on_hover_text(t!("將選取的片段依目前順序批次傳送到剪輯軟體時間軸")).clicked() {
                    let pairs: Vec<(String, String)> = sel.iter().map(|cid| (id.to_string(), cid.clone())).collect();
                    pending.push(Action::SendToNle { ids: vec![id.to_string()], clips: pairs });
                }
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
                                let nle_label = t!("🎬 傳送到 {nle}", nle = self.config.nle_target.label());
                                if ui.button(nle_label).clicked() {
                                    pending.push(Action::SendToNle { ids: vec![id.to_string()], clips: vec![(id.to_string(), c.id.clone())] });
                                    ui.close_menu();
                                }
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
                        if !subs.cues.is_empty()
                            && ui
                                .small_button(t!("匯出 ASS 樣式字幕…"))
                                .on_hover_text(t!("套用目前的燒入字幕樣式模板，匯出完整 .ass 字幕檔"))
                                .clicked()
                        {
                            pending.push(Action::ExportAssSubtitles(id.to_string()));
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
